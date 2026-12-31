//! A battle that goes as badly as it can, to see how long the rules take: many ships
//! close together that blow up one after another. `nominal --stress` runs it without a
//! window. Nothing in the game uses this.
use crate::{
    encounter::SHIPS,
    parts::{Design, HULLS},
    sim::Sim,
    torpedo::noise,
    watch,
};
use glam::{Quat, Vec3};
use std::time::Instant;
/// Ticks before the first ship goes, between one and the next, and after the last.
const CALM: usize = 120;
const APART: usize = 45;
const AFTER: usize = 900;
/// `ships` in all, the crew's own among them, about 45 m from each other.
pub fn scene(ships: usize) -> Sim {
    let plan = |n: usize| Design::from_text(HULLS[n % HULLS.len()].1).expect("a ship");
    let mut s = Sim::from_design(&plan(1));
    s.autopilot = true;
    for slot in 1..ships.clamp(2, SHIPS) {
        let mut o = Sim::from_design(&plan(slot));
        o.name = "TARGET";
        o.mine = false;
        o.slot = slot;
        o.autopilot = true;
        let k = slot as f32;
        o.flight.pos = Vec3::new((slot % 3) as f32 - 1., (slot / 3 % 2) as f32, -(k / 3.).floor() - 1.) * 45.;
        o.flight.attitude = Quat::from_rotation_y(k * 1.3) * Quat::from_rotation_x(k * 0.4);
        s.admit(o.into());
    }
    s
}
impl Sim {
    /// Blow up everything aboard one of the other ships.
    pub fn destroy(&mut self, slot: usize) {
        self.aboard(slot, |s| {
            for p in &mut s.ship.pods {
                p.doomed = true;
            }
            s.crack();
        });
    }
}
/// Pieces of a few sizes drifting about, `n` of them, as in an old battlefield.
fn strew(s: &mut Sim, n: usize) {
    for k in 0..n as u32 {
        let r = |j: u32| noise(k * 16 + j) - 0.5;
        let half = 3 + (noise(k * 16 + 7) * 9.) as i32;
        let at = Vec3::new(r(0) * 160., r(1) * 110., r(2) * 160. - 60.);
        let drift = Vec3::new(r(3), r(4), r(5)) * 4.;
        s.debris.strew(half, at, drift, Vec3::new(r(4), r(5), r(3)) * 2.);
    }
}
struct Phase {
    name: &'static str,
    all: Vec<f32>,
    parts: watch::Spent,
    /// The slowest tick, how long it took, and what for.
    worst: Option<(usize, f32, watch::Spent)>,
}
impl Phase {
    fn new(name: &'static str) -> Self {
        watch::take();
        Self { name, all: Vec::new(), parts: Default::default(), worst: None }
    }
    fn run(&mut self, s: &mut Sim, ticks: usize) {
        for _ in 0..ticks {
            let begun = Instant::now();
            s.step(Default::default());
            let took = begun.elapsed().as_secs_f32() * 1e3;
            let parts = watch::take();
            for (sum, ms) in self.parts.iter_mut().zip(parts) {
                *sum += ms;
            }
            if self.worst.as_ref().is_none_or(|w| took > w.1) {
                self.worst = Some((self.all.len(), took, parts));
            }
            self.all.push(took);
        }
    }
    fn report(mut self, s: &Sim) {
        let n = self.all.len();
        let mean = self.all.iter().sum::<f32>() / n as f32;
        self.all.sort_by(f32::total_cmp);
        let late = self.all.iter().filter(|t| **t > 1000. / 60.).count();
        let parts: Vec<String> = watch::NAMES
            .iter()
            .zip(self.parts)
            .map(|(name, ms)| format!("{name} {:.2}", ms / n as f32))
            .collect();
        println!(
            "{:<9} {mean:6.2} ms avg {:6.2} p99 {:6.1} most {late:4} late of {n:4} | {} | {} pieces {:.1} MB",
            self.name,
            self.all[n * 99 / 100],
            self.all[n - 1],
            parts.join("  "),
            s.debris.bodies.len(),
            s.debris.packed.len() as f32 / 1048576.,
        );
        if let Some((tick, took, parts)) = self.worst {
            let parts: Vec<String> = watch::NAMES.iter().zip(parts).map(|(n, ms)| format!("{n} {ms:.1}")).collect();
            println!("          slowest was tick {tick}, {took:.1} ms: {}", parts.join("  "));
        }
    }
}
/// Run it and print how long everything took. `field` pieces are there from the start.
pub fn run(ships: usize, field: usize) {
    let mut s = scene(ships);
    strew(&mut s, field);
    println!("{} ships, {} pieces to begin with", 1 + s.others().count(), s.debris.bodies.len());
    let mut p = Phase::new("calm");
    p.run(&mut s, CALM);
    p.report(&s);
    let mut p = Phase::new("battle");
    for slot in s.slots_beside() {
        s.destroy(slot);
        p.run(&mut s, APART);
    }
    p.report(&s);
    let mut p = Phase::new("aftermath");
    p.run(&mut s, AFTER);
    p.report(&s);
    println!("digest {:016x}", s.digest());
}
