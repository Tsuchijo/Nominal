//! What goes in the log about a game: how smoothly it runs, and what happens in
//! it. This only looks, and changes nothing.
use crate::diagnostics::{note, note_memory};
use nominal::{sim::Sim, station::Place, watch};
use std::time::Instant;
/// Seconds between summaries, and summaries between looks at the memory.
const EVERY: f32 = 10.;
const MEMORY: u32 = 6;
/// A picture that took this many milliseconds is a stutter. So many of them are
/// written down between two summaries, and the rest are only counted.
const STUTTER: f32 = 34.;
const LISTED: u32 = 4;
/// One picture, in milliseconds.
#[derive(Clone, Copy, Default)]
pub struct Work {
    pub ticks: u32,
    pub step: f32,
    pub draw: f32,
    /// Waiting for the screen, which is part of drawing.
    pub screen: f32,
    /// The controls of the other player were late.
    pub waited: bool,
}
#[derive(PartialEq)]
struct Scene {
    round: u32,
    place: Option<Place>,
    contact: Option<&'static str>,
    enemies: usize,
    pieces: usize,
    dead: bool,
    mate_dead: bool,
}
impl Scene {
    fn of(s: &Sim) -> Self {
        Self {
            round: s.job.as_ref().map_or(0, |j| j.round),
            place: s.job.as_ref().map(|j| j.place),
            contact: s.subject().map(|_| s.other_name()),
            enemies: s.enemies(),
            pieces: s.debris.bodies.len(),
            dead: s.crew.lost,
            mate_dead: s.mate.as_ref().is_some_and(|m| m.crew.lost),
        }
    }
}
pub struct Record {
    begun: Instant,
    last: Option<Instant>,
    sum: Work,
    slowest: Work,
    longest: f32,
    frames: u32,
    late: u32,
    stutters: u32,
    parts: watch::Spent,
    summaries: u32,
    scene: Option<Scene>,
    crew: Option<(Instant, u32)>,
}
impl Default for Record {
    fn default() -> Self {
        Self {
            begun: Instant::now(),
            last: None,
            sum: Work::default(),
            slowest: Work::default(),
            longest: 0.,
            frames: 0,
            late: 0,
            stutters: 0,
            parts: Default::default(),
            summaries: 0,
            scene: None,
            crew: None,
        }
    }
}
fn split(parts: watch::Spent) -> String {
    let all = watch::NAMES.iter().zip(parts);
    all.map(|(n, ms)| format!(" {n} {ms:.1}")).collect()
}
impl Record {
    /// Pictures have stopped for a good reason, so the gap is not a stutter.
    pub fn pause(&mut self) {
        self.last = None;
    }
    /// How the two games keep up, whether or not there are pictures.
    pub fn crew(&mut self, (tick, waiting): (u32, usize), behind: usize, hidden: bool) {
        let (since, from) = *self.crew.get_or_insert((Instant::now(), tick));
        let gone = since.elapsed().as_secs_f32();
        if gone < EVERY {
            return;
        }
        self.crew = Some((Instant::now(), tick));
        let pace = tick.saturating_sub(from) as f32 / gone;
        let seen = if hidden { ", window hidden" } else { "" };
        note(&format!(
            "Crew: tick {tick}, {pace:.1} a second, {waiting} controls and {behind} ticks waiting{seen}"
        ));
    }
    /// Another picture is done.
    pub fn frame(&mut self, w: Work, s: &Sim, lag: Option<(u32, usize)>) {
        let now = Instant::now();
        let parts = watch::take();
        if let Some(last) = self.last {
            let gap = (now - last).as_secs_f32() * 1e3;
            self.longest = self.longest.max(gap);
            if gap > STUTTER {
                self.stutters += 1;
                if self.stutters <= LISTED {
                    note(&format!(
                        "Stutter {gap:.0} ms: {} steps {:.1} ({}), draw {:.1}, screen {:.1}{}",
                        w.ticks,
                        w.step,
                        split(parts).trim_start(),
                        w.draw - w.screen,
                        w.screen,
                        if w.waited {
                            ", waiting for the friend"
                        } else {
                            ""
                        },
                    ));
                }
            }
        }
        self.last = Some(now);
        self.frames += 1;
        self.late += w.waited as u32;
        for (a, b) in self.parts.iter_mut().zip(parts) {
            *a += b;
        }
        let (a, b) = (&mut self.sum, &mut self.slowest);
        a.ticks += w.ticks;
        for (sum, most, x) in [
            (&mut a.step, &mut b.step, w.step),
            (&mut a.draw, &mut b.draw, w.draw - w.screen),
            (&mut a.screen, &mut b.screen, w.screen),
        ] {
            *sum += x;
            *most = most.max(x);
        }
        self.events(s);
        let time = self.begun.elapsed().as_secs_f32();
        if time >= EVERY {
            self.summary(time, s, lag);
        }
    }
    fn events(&mut self, s: &Sim) {
        let now = Scene::of(s);
        if self.scene.as_ref() == Some(&now) {
            return;
        }
        if let Some(old) = &self.scene {
            if (old.round, old.place) != (now.round, now.place) {
                note(&format!("Job {}: at {:?}", now.round, now.place));
            }
            if old.contact != now.contact {
                note(&format!("Contact: {}", now.contact.unwrap_or("none")));
            }
            if old.enemies != now.enemies {
                note(&format!("Enemies {} to {}", old.enemies, now.enemies));
            }
            // Small change comes and goes all the time.
            if now.pieces >= old.pieces + 3 {
                note(&format!("Pieces {} to {}", old.pieces, now.pieces));
            }
            if now.dead && !old.dead {
                note(&format!("Killed by {}", s.crew.health.cause));
            }
            if now.mate_dead && !old.mate_dead {
                note("Friend killed");
            }
        }
        self.scene = Some(now);
    }
    fn summary(&mut self, time: f32, s: &Sim, lag: Option<(u32, usize)>) {
        let n = self.frames.max(1) as f32;
        let ticks = self.sum.ticks.max(1) as f32;
        let (a, b) = (self.sum, self.slowest);
        let friend = lag.map_or(String::new(), |(tick, delay)| {
            format!(" | tick {tick}, delay {delay}, late {}", self.late)
        });
        note(&format!(
            "{:.0} fps, longest {:.0} ms, {} stutters | step {:.2} avg, {:.1} most ({}) | draw {:.2} avg, {:.1} most, screen {:.1} | {:.0} m out, {} pieces {:.1} MB, {} enemies, {} fires{friend}",
            n / time,
            self.longest,
            self.stutters,
            a.step / ticks,
            b.step,
            split(self.parts).trim_start(),
            a.draw / n,
            b.draw,
            a.screen / n,
            s.flight.pos.length(),
            s.debris.bodies.len(),
            s.debris.packed.len() as f32 / 1048576.,
            s.enemies(),
            s.fires.len(),
        ));
        if self.summaries % MEMORY == 0 {
            note_memory();
        }
        *self = Self {
            last: self.last,
            summaries: self.summaries + 1,
            scene: self.scene.take(),
            ..Default::default()
        };
    }
}
