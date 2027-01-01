//! Everything that burns, sparks and drifts for a moment: what effects.toml makes of the
//! bursts of burst.rs, and the streaks behind whatever is in flight. Only for the eye, so
//! none of it is part of the simulation.
//!
//! Sparks are drawn by sparks.wgsl as thin quads on top of the picture, in the pixels of
//! the window. Clouds, shock waves and jets of air are marched through by fog.wgsl, and
//! light up the ship by lights that the tracer treats like any other lamp.
use glam::Vec3;
use nominal::{burst::Burst, encounter::Link, sim::Sim, torpedo::noise, Volume};
use serde::Deserialize;
use std::{collections::HashMap, sync::LazyLock};
const TEXT: &str = include_str!("../effects.toml");
/// The most there are of each. The oldest go first.
const MOTES: usize = 9000;
const PUFFS: usize = 220;
/// Streaks for the GPU, and rows of each.
pub const QUADS: usize = 12000;
pub const QUAD_ROWS: usize = 3;
/// Lights, clouds and so on for the GPU: a row with the counts, the lights, and then the
/// clouds. fog.wgsl has the same numbers.
pub const LIGHTS: usize = 4;
pub const CLOUDS: usize = 96;
pub const AIR_ROWS: usize = 1 + 2 * LIGHTS + 4 * CLOUDS;
/// How far the flames, smoke and soot of a fire reach at most, in cells, and how many
/// seconds embers glow after it.
const BLAZE: f32 = 26.;
const EMBERS: f32 = 30.;
/// How long the tail of a comet is, for the size of what it comes from.
const TAIL: f32 = 26.;
/// Size of several fires that are drawn as one, at most.
const LARGEST: f32 = 1.7;
/// Seconds that a streak is behind whatever makes it: how long an eye sees it.
const SHUTTER: f32 = 1. / 36.;
type Span = [f32; 2];
type Color = [f32; 3];
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Sparks {
    /// Less than one is a chance.
    count: f32,
    speed: Span,
    #[serde(default)]
    cone: f32,
    life: Span,
    width: f32,
    #[serde(default)]
    heat: f32,
    #[serde(default = "one")]
    cool: f32,
    #[serde(default)]
    drag: f32,
    color: Option<Color>,
}
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Puffs {
    count: f32,
    size: Span,
    speed: Span,
    #[serde(default)]
    cone: f32,
    life: Span,
    heat: f32,
    thick: f32,
    color: Option<Color>,
    #[serde(default)]
    sun: f32,
}
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Shock {
    size: f32,
    life: f32,
    power: f32,
}
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Glare {
    size: f32,
    life: f32,
    color: Color,
}
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Light {
    color: Color,
    reach: f32,
    life: f32,
}
#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
struct Line {
    color: Color,
    width: f32,
    long: f32,
}
#[derive(Deserialize, Clone, Debug, Default)]
struct Effect {
    like: Option<String>,
    scale: Option<f32>,
    sparks: Option<Vec<Sparks>>,
    puffs: Option<Vec<Puffs>>,
    shock: Option<Shock>,
    flash: Option<Glare>,
    light: Option<Light>,
    line: Option<Line>,
}
const LAYERS: [&str; 8] = ["like", "scale", "sparks", "puffs", "shock", "flash", "light", "line"];
fn one() -> f32 {
    1.
}
impl Effect {
    /// What this has, and for the rest what it is like, larger or smaller.
    fn over(self, base: &Effect) -> Self {
        let k = self.scale.unwrap_or(1.);
        let mut b = base.clone();
        // Twice as large means four times the area and as much more to see.
        for s in b.sparks.iter_mut().flatten() {
            s.count *= k;
            s.speed = s.speed.map(|v| v * k.sqrt());
            s.width *= k.sqrt();
        }
        for p in b.puffs.iter_mut().flatten() {
            p.size = p.size.map(|v| v * k);
            p.speed = p.speed.map(|v| v * k);
        }
        if let Some(s) = &mut b.shock {
            s.size *= k;
        }
        if let Some(f) = &mut b.flash {
            f.size *= k;
        }
        if let Some(l) = &mut b.light {
            l.color = l.color.map(|c| c * k);
            l.reach *= k.sqrt();
        }
        if let Some(l) = &mut b.line {
            l.width *= k;
        }
        Effect {
            like: None,
            scale: None,
            sparks: self.sparks.or(b.sparks),
            puffs: self.puffs.or(b.puffs),
            shock: self.shock.or(b.shock),
            flash: self.flash.or(b.flash),
            light: self.light.or(b.light),
            line: self.line.or(b.line),
        }
    }
}
type Table = HashMap<String, Effect>;
fn read(text: &str) -> Result<Table, String> {
    let file: toml::Table = toml::from_str(text).map_err(|e| e.to_string())?;
    // By full name, such as "hit" and "hit.ROCK".
    let mut raw: Vec<(String, Effect)> = Vec::new();
    let mut take = |name: String, t: toml::Table| -> Result<(), String> {
        let e: Effect = t.try_into().map_err(|e| format!("{name}: {e}"))?;
        raw.push((name, e));
        Ok(())
    };
    for (what, t) in file {
        let toml::Value::Table(t) = t else { return Err(format!("{what} has to be a table")) };
        let (own, more): (toml::Table, toml::Table) = t.into_iter().partition(|(k, _)| LAYERS.contains(&k.as_str()));
        take(what.clone(), own)?;
        for (by, t) in more {
            let toml::Value::Table(t) = t else { return Err(format!("{what} has no layer called {by}")) };
            if let Some(k) = t.keys().find(|k| !LAYERS.contains(&k.as_str())) {
                return Err(format!("{what}.{by} has no layer called {k}"));
            }
            take(format!("{what}.{by}"), t)?;
        }
    }
    let mut done = Table::new();
    while !raw.is_empty() {
        let ready = raw.iter().position(|(_, e)| e.like.as_ref().is_none_or(|l| done.contains_key(l)));
        let Some(k) = ready else {
            return Err(format!("{} is like something that is not there", raw[0].0));
        };
        let (name, e) = raw.swap_remove(k);
        let base = e.like.as_ref().map(|l| done[l].clone()).unwrap_or_default();
        done.insert(name, e.over(&base));
    }
    Ok(done)
}
static EFFECTS: LazyLock<Table> = LazyLock::new(|| read(TEXT).unwrap_or_else(|e| panic!("effects.toml: {e}")));
/// Before the window opens, so that a mistake in the file shows at once.
pub fn check() {
    LazyLock::force(&EFFECTS);
}
fn effect(what: &str, by: &str) -> Option<&'static Effect> {
    let own = if by.is_empty() { None } else { EFFECTS.get(&format!("{what}.{by}")) };
    own.or_else(|| EFFECTS.get(what))
}
struct Mote {
    at: Vec3,
    velocity: Vec3,
    age: f32,
    life: f32,
    width: f32,
    heat: f32,
    cool: f32,
    drag: f32,
    color: Option<Color>,
}
struct Puff {
    at: Vec3,
    velocity: Vec3,
    age: f32,
    life: f32,
    size: Span,
    heat: f32,
    thick: f32,
    color: Color,
    sun: f32,
    seed: f32,
}
struct Wave {
    at: Vec3,
    velocity: Vec3,
    age: f32,
    size: f32,
    life: f32,
    power: f32,
}
struct Lit {
    at: Vec3,
    velocity: Vec3,
    age: f32,
    size: f32,
    life: f32,
    color: Color,
}
/// Colors of hot metal and fire in linear light, from a dull red to white.
fn ember(heat: f32) -> Vec3 {
    let h = heat.max(0.);
    Vec3::new(3.4 * h.powf(1.5), 1.9 * h.powf(3.2), 1.1 * h.powf(6.))
}
#[derive(Default)]
pub struct Fx {
    motes: Vec<Mote>,
    puffs: Vec<Puff>,
    waves: Vec<Wave>,
    flares: Vec<Lit>,
    lamps: Vec<Lit>,
    seen: u32,
    clock: f32,
    seed: u32,
}
/// Rows for the GPU.
pub struct Rows {
    pub quads: Vec<[f32; 4]>,
    pub air: Vec<[f32; 4]>,
}
impl Fx {
    fn roll(&mut self) -> f32 {
        self.seed = self.seed.wrapping_add(1);
        noise(self.seed.wrapping_mul(7919))
    }
    fn between(&mut self, [a, b]: Span) -> f32 {
        a + (b - a) * self.roll()
    }
    /// Somewhere around `dir`: 0 is straight on, 1 any way on that side, 2 any at all.
    fn way(&mut self, dir: Vec3, cone: f32) -> Vec3 {
        let least = 1. - cone.min(2.);
        let z = 1. - (1. - least) * self.roll();
        let turn = self.roll() * std::f32::consts::TAU;
        let (x, y) = dir.any_orthonormal_pair();
        let r = (1. - z * z).max(0.).sqrt();
        dir * z + (x * turn.cos() + y * turn.sin()) * r
    }
    fn many(&mut self, count: f32) -> usize {
        (count + self.roll()) as usize
    }
    fn begin(&mut self, b: &Burst) {
        let Some(e) = effect(b.what, b.by) else { return };
        let dir = b.dir.normalize_or(Vec3::Y);
        let k = b.size;
        for s in e.sparks.iter().flatten() {
            for _ in 0..self.many(s.count * k.max(0.3)) {
                let way = self.way(dir, s.cone);
                // Most are slow and a few are fast.
                let t = self.roll();
                let speed = s.speed[0] + (s.speed[1] - s.speed[0]) * t * t;
                let life = self.between(s.life);
                let width = s.width * (0.6 + 0.8 * self.roll());
                let heat = s.heat * (0.8 + 0.3 * self.roll());
                self.motes.push(Mote {
                    at: b.at + dir * 0.06,
                    velocity: b.drift + way * speed,
                    age: 0.,
                    life,
                    width,
                    heat,
                    cool: s.cool,
                    drag: s.drag,
                    color: s.color,
                });
            }
        }
        for p in e.puffs.iter().flatten() {
            for _ in 0..self.many(p.count) {
                let way = self.way(dir, p.cone);
                let speed = self.between(p.speed) * k;
                let life = self.between(p.life);
                let much = k * (0.75 + 0.5 * self.roll());
                let seed = self.roll() * 200.;
                self.puffs.push(Puff {
                    at: b.at + (dir * 0.6 + way * 0.5) * p.size[0] * k,
                    velocity: b.drift + way * speed,
                    age: 0.,
                    life,
                    size: p.size.map(|s| s * much),
                    heat: p.heat,
                    thick: p.thick,
                    color: p.color.unwrap_or([0.62, 0.64, 0.68]),
                    sun: p.sun,
                    seed,
                });
            }
        }
        let lit = |size: f32, life: f32, color: Color| Lit { at: b.at + dir * 0.05, velocity: b.drift, age: 0., size: size * k, life, color };
        if let Some(s) = &e.shock {
            self.waves.push(Wave { at: b.at, velocity: b.drift, age: 0., size: s.size * k, life: s.life, power: s.power });
        }
        if let Some(f) = &e.flash {
            self.flares.push(lit(f.size, f.life, f.color));
        }
        if let Some(l) = &e.light {
            self.lamps.push(Lit { at: b.at + dir * 0.35, ..lit(l.reach, l.life, l.color.map(|c| c * k)) });
        }
        let extra = self.motes.len().saturating_sub(MOTES);
        self.motes.drain(..extra);
        let extra = self.puffs.len().saturating_sub(PUFFS);
        self.puffs.drain(..extra);
    }
    /// Keep up with the game. `still` is for a picture that nothing moves in: what led up
    /// to it is gone through again.
    pub fn step(&mut self, s: &Sim, still: bool) {
        let all = &s.ordnance.bursts.all;
        let newest = all.back().map_or(0, |b| b.number);
        if still || newest < self.seen || s.timer < self.clock - 1. {
            // From the start, or in another game.
            *self = Self { seen: if still { 0 } else { newest }, clock: s.timer, ..Default::default() };
        }
        if still {
            let from = all.iter().map(|b| b.time).fold(s.timer, f32::min).max(s.timer - 6.);
            let mut now = from;
            let mut all: Vec<Burst> = all.iter().copied().collect();
            all.sort_by(|a, b| a.time.total_cmp(&b.time));
            let mut k = 0;
            loop {
                while k < all.len() && all[k].time <= now + 1e-4 {
                    if all[k].time >= from {
                        self.begin(&all[k]);
                    }
                    k += 1;
                }
                if now >= s.timer {
                    break;
                }
                self.tick(s, 1. / 60.);
                now += 1. / 60.;
            }
            return;
        }
        let dt = (s.timer - self.clock).clamp(0., 0.1);
        self.clock = s.timer;
        if dt > 0. {
            self.tick(s, dt);
        }
        let fresh: Vec<Burst> = all.iter().filter(|b| b.number > self.seen).copied().collect();
        self.seen = newest;
        for b in &fresh {
            self.begin(b);
        }
    }
    fn tick(&mut self, s: &Sim, dt: f32) {
        // Sparks bounce off every ship that is near.
        let hulls: Vec<(&Volume, &nominal::flight::Flight)> =
            std::iter::once((&s.hull, &s.flight)).chain(s.others().map(|o| (&o.hull, &o.flight))).collect();
        for p in &mut self.motes {
            p.age += dt;
            if p.age >= p.life {
                continue;
            }
            let mut next = p.at + p.velocity * dt;
            for (hull, f) in &hulls {
                if next.distance_squared(f.pos) > 900. {
                    continue;
                }
                let back = f.attitude.inverse();
                let cell = |w: Vec3| f.pivot + back * (w - f.pos) * 20.;
                // One that is still in the wall it came from has to get out first.
                if hull.get(cell(next).floor().as_ivec3()) == 0 || hull.get(cell(p.at).floor().as_ivec3()) != 0 {
                    continue;
                }
                // Off whichever way it cannot go, as seen from the ship.
                let own = f.velocity + f.omega.cross(p.at - f.pos);
                let mut v = back * (p.velocity - own);
                let at = cell(p.at);
                let mut met = false;
                for k in 0..3 {
                    let mut to = at;
                    to[k] += v[k] * dt * 20.;
                    if hull.get(to.floor().as_ivec3()) != 0 {
                        v[k] *= -0.45;
                        met = true;
                    }
                }
                if !met {
                    v *= -0.3;
                }
                p.velocity = own + f.attitude * v * 0.75;
                p.age += 0.03;
                next = p.at;
            }
            p.at = next;
            if p.drag > 0. {
                p.velocity *= 1. - (p.drag * dt).min(0.9);
            }
        }
        self.motes.retain(|p| p.age < p.life);
        for p in &mut self.puffs {
            p.age += dt;
            p.at += p.velocity * dt;
        }
        self.puffs.retain(|p| p.age < p.life);
        for w in &mut self.waves {
            w.age += dt;
            w.at += w.velocity * dt;
        }
        self.waves.retain(|w| w.age < w.life);
        for l in self.flares.iter_mut().chain(&mut self.lamps) {
            l.age += dt;
            l.at += l.velocity * dt;
        }
        self.flares.retain(|l| l.age < l.life);
        self.lamps.retain(|l| l.age < l.life);
    }
    /// `jets` are streams of air as in Game::jets, and `coarse` is as in pace.rs.
    pub fn rows(&self, s: &Sim, jets: &[[[f32; 4]; 3]], coarse: f32) -> Rows {
        let (eye, _) = s.eye();
        let own = s.flight.velocity;
        let turn = s.flight.attitude.inverse();
        let mut quads: Vec<[f32; 4]> = Vec::new();
        // Both ends in cells of this ship, the width in cells, how soft it is, and its
        // color. Softness 0 is a streak with a hot middle, and 1 a round glare.
        let mut add = |a: Vec3, b: Vec3, width: f32, soft: f32, color: Vec3| {
            if quads.len() < QUADS * QUAD_ROWS && color.max_element() > 0.004 {
                quads.push(a.extend(width * 20.).into());
                quads.push(b.extend(soft).into());
                quads.push(color.extend(0.).into());
            }
        };
        let trail = |what: &str, by: &str| effect(what, by).and_then(|e| e.line.as_ref());
        for f in &s.ordnance.flashes {
            if let Some(l) = trail("beam", f.by) {
                let fade = (1. - f.age / f.life).max(0.);
                add(s.local(f.a), s.local(f.b), l.width.max(f.size * 0.5), 0., Vec3::from(l.color) * fade);
            }
        }
        // Behind something that moves, as it is seen from here.
        let mut streak = |l: &Line, at: Vec3, velocity: Vec3, k: f32, most: f32| {
            let from = at - velocity * l.long.min(most);
            add(s.local(at), s.local(from), l.width, 0., Vec3::from(l.color) * k);
        };
        for r in &s.ordnance.shots {
            let by = if r.spent { "SPENT" } else { r.by };
            // No farther back than the barrel, where the camera is.
            let age = if r.slug { 1. } else { nominal::gunnery::SHELL_LIFE - r.life };
            if let Some(l) = trail("trail", by) {
                let k = if r.spent { (r.life * 3.).min(1.) } else { 1. };
                streak(l, r.pos, r.velocity - own, k, if r.harm.is_some() || r.quiet { 1. } else { age.max(0.) });
            }
        }
        for f in &s.ordnance.frags {
            if let Some(l) = trail("trail", if f.splinter { "SPLINTER" } else { "FRAGMENT" }) {
                streak(l, f.pos, f.velocity - own, (f.life * 4.).min(1.), 1.);
            }
        }
        for p in &self.motes {
            let t = p.age / p.life;
            let left = (1. - t).max(0.);
            let color = match p.color {
                Some(c) => Vec3::from(c) * left.min(0.25) * 4.,
                None => ember(p.heat * (1. - t * p.cool * 0.75)) * (left * 5.).min(1.),
            };
            let long = SHUTTER.min(p.age + 0.004);
            add(s.local(p.at), s.local(p.at - (p.velocity - own) * long), p.width, 0., color);
        }
        for f in &self.flares {
            let t = f.age / f.life;
            let at = s.local(f.at);
            add(at, at, f.size * (0.6 + 0.4 * t), 1., Vec3::from(f.color) * 3. * (1. - t));
        }
        for t in s.ordnance.torpedoes.iter().filter(|t| !s.riding(t)) {
            let back = t.rotation * Vec3::Z;
            if t.shell {
                add(s.local(t.pos), s.local(t.pos + back * 3.), 0.1, 0., Vec3::new(4., 1.3, 0.3));
            } else if t.age < nominal::tune::TORPEDO_MOTOR.get() {
                let tail = s.local(t.pos + back * 0.7);
                add(tail, tail, 0.6, 1., Vec3::new(2.6, 1.7, 0.9));
            }
        }
        for c in &s.charges {
            if (c.left * (1. + 6. / c.left.max(0.4))).fract() < 0.4 {
                if let Some(at) = s.from_ship(c.slot, c.at - c.dir * 3.) {
                    add(at, at, 0.09, 1., Vec3::new(5., 0.5, 0.2));
                }
            }
        }
        let mut air = vec![[0.; 4]; AIR_ROWS];
        // The brightest here. A blast lights up more than a spark next to it.
        let glare = |l: &Lit| {
            let far = s.local(l.at).distance(eye) * 0.05;
            Vec3::from(l.color).max_element() * (1. - l.age / l.life) / (1. + far * far * 0.002)
        };
        let mut lamps: Vec<&Lit> = self.lamps.iter().collect();
        lamps.sort_by(|a, b| glare(b).total_cmp(&glare(a)));
        let mut n = 0;
        let mut lamp = |at: Vec3, reach: f32, color: Vec3| {
            if n < LIGHTS {
                air[1 + 2 * n] = at.extend(reach * 20.).into();
                air[2 + 2 * n] = color.extend(0.).into();
                n += 1;
            }
        };
        for l in lamps {
            let fade = (1. - l.age / l.life).powi(2);
            lamp(s.local(l.at), l.size, Vec3::from(l.color) * fade);
        }
        for t in s.ordnance.torpedoes.iter().filter(|t| !t.shell && t.age < nominal::tune::TORPEDO_MOTOR.get()) {
            lamp(s.local(t.pos + t.rotation * Vec3::Z * 1.5), 14., Vec3::new(5., 3.4, 1.8));
        }
        // Fires flicker, as often as their flames change.
        let beat = (s.timer * 12.).floor() / 12.;
        let flames = flames(s);
        for f in flames.iter().filter(|f| f.pos.distance(eye) < 500.) {
            let k = 0.75 + 0.25 * (beat * 11. + f.seed).sin() * (beat * 7.3 + f.seed * 3.).cos();
            // Red and then blue as the air runs out.
            let dim = Vec3::new(1.3, 0.3, 0.05).lerp(Vec3::new(2.4, 1.05, 0.3), ((f.air - 0.35) / 0.4).clamp(0., 1.));
            let hue = Vec3::new(0.06, 0.16, 0.6).lerp(dim, ((f.air - 0.08) / 0.17).clamp(0., 1.));
            lamp(f.pos - f.seat * 3., 7., hue * f.size * k);
        }
        // How far each is, and its rows: the middle and how large; what it is, how thick,
        // how hot and a number of its own; an axis and more; color and how much sun.
        let mut clouds: Vec<(f32, [[f32; 4]; 4])> = Vec::new();
        for p in &self.puffs {
            let t = p.age / p.life;
            // Fast at first.
            let size = p.size[0] + (p.size[1] - p.size[0]) * (1. - (1. - t) * (1. - t));
            let at = s.local(p.at);
            let heat = p.heat * (1. - t).powf(0.8);
            // The same gas in more and more space.
            let thin = (1. - t) * (p.age * 40.).min(1.) * (p.size[0] / size.max(p.size[0] * 0.5)).min(1.).powf(0.9) * 2.;
            clouds.push((
                at.distance(eye) - size * 20.,
                [at.extend(size * 20.).into(), [0., p.thick * thin, heat, p.seed], [0., 0., 0., p.age], Vec3::from(p.color).extend(p.sun).into()],
            ));
        }
        for w in &self.waves {
            let t = w.age / w.life;
            let size = w.size * (1. - (1. - t).powi(2)).max(0.02);
            let at = s.local(w.at);
            clouds.push((
                at.distance(eye) - size * 20.,
                [at.extend(size * 20.).into(), [1., w.power * (1. - t).powf(1.5), 0., 0.], [0.; 4], [0.7, 0.8, 1., 0.]],
            ));
        }
        for [a, b, c] in jets {
            let at = Vec3::new(a[0], a[1], a[2]);
            clouds.push((at.distance(eye), [*a, [2., b[3], c[0], c[1]], [b[0], b[1], b[2], 0.], [0.85, 0.92, 1., 1.]]));
        }
        for t in s.ordnance.torpedoes.iter().filter(|t| !t.shell && !s.riding(t) && t.age < nominal::tune::TORPEDO_MOTOR.get()) {
            let tail = s.local(t.pos + t.rotation * Vec3::Z * 0.7);
            let back = turn * t.rotation * Vec3::Z;
            clouds.push((tail.distance(eye), [tail.extend(3.).into(), [3., 1.6, 110., s.timer % 600.], back.extend(0.).into(), [1., 0.62, 0.3, 0.]]));
        }
        for f in crowds(flames, eye, coarse).iter().filter(|f| f.pos.distance(eye) < 700.) {
            let grid = if f.own { 1. } else { 0. };
            clouds.push((
                f.pos.distance(eye),
                [f.pos.extend(BLAZE).into(), [4., f.size, f.air, f.seed], f.seat.extend(beat % 600.).into(), f.tilt.extend(grid).into()],
            ));
        }
        for (at, size) in s.comets() {
            // Away from the star. The dust lags behind to one side.
            let (at, away) = (s.local(at), turn * -nominal::space::sunward());
            let side = turn * Vec3::Y.reject_from_normalized(nominal::space::sunward()).normalize();
            let (core, long) = (size * 20., size * 20. * TAIL);
            let near = at + away * (eye - at).dot(away).clamp(0., long);
            clouds.push((
                near.distance(eye),
                [at.extend(core).into(), [6., long, 0.1, s.timer % 600.], away.extend(seed(Vec3::splat(size))).into(), side.extend(0.).into()],
            ));
        }
        // On the surfaces behind all of those.
        for m in s.soot.iter().filter(|m| m.pos.distance(eye) < 400.) {
            let glow = (1. - m.age / EMBERS).max(0.);
            clouds.push((
                1e5 + m.pos.distance(eye),
                [m.pos.extend(BLAZE).into(), [5., m.size, glow, seed(m.pos)], m.seat.extend(beat % 600.).into(), [0.; 4]],
            ));
        }
        // The nearest matter most. They are drawn from the front to the back.
        clouds.sort_by(|a, b| a.0.total_cmp(&b.0));
        clouds.truncate(CLOUDS);
        for (k, (_, rows)) in clouds.iter().enumerate() {
            let at = 1 + 2 * LIGHTS + 4 * k;
            air[at..at + 4].copy_from_slice(rows);
        }
        air[0] = [clouds.len() as f32, n as f32, s.timer % 600., coarse];
        if s.arms.spraying {
            let [d, r, u] = s.basis();
            for k in 0..60 {
                // All over the cone, from the nozzle on.
                let t = (s.timer * 3. + noise(k) * 7.).fract();
                let a = noise(k + 100) * std::f32::consts::TAU;
                let wide = nominal::tune::SPRAY_WIDTH.get().min(1.2).tan() * noise(k + 200).sqrt() * 0.8;
                let way = (d + (r * a.cos() + u * a.sin()) * wide).normalize();
                let at = s.pos + (r * 3. - u * 3.) * (1. - t) + d * 8. + way * 60. * t;
                quads.push(at.extend((0.05 + 0.3 * t) * 20.).into());
                quads.push(at.extend(1.).into());
                quads.push((Vec3::new(0.5, 0.56, 0.6) * 0.3 * (1. - t)).extend(0.).into());
            }
        }
        for (n, u) in s.units.iter().enumerate() {
            // From the nozzle on the wall to each fire.
            let from = s.nozzle(u);
            for (m, to) in s.sprayed(u).into_iter().take(4).enumerate() {
                let far = from.distance(to);
                for k in 0..30 {
                    let k = k + 40 * (n as u32 * 4 + m as u32);
                    let t = (s.timer * 2.2 + noise(k) * 7.).fract();
                    let off = Vec3::new(noise(k + 100), noise(k + 200), noise(k + 300)) * 2. - 1.;
                    let at = from.lerp(to, t) + off * (0.5 + 0.13 * far.min(70.) * t);
                    quads.push(at.extend((0.05 + 0.3 * t) * 20.).into());
                    quads.push(at.extend(1.).into());
                    quads.push((Vec3::new(0.5, 0.56, 0.6) * 0.3 * (1.1 - t)).extend(0.).into());
                }
            }
        }
        quads.truncate(QUADS * QUAD_ROWS);
        Rows { quads, air }
    }
}
/// Cells after which the noise in flames repeats. A power of two.
pub const GRAIN: usize = 64;
/// That noise: one for flames, in 1023 steps, and a coarser one for smoke behind the point.
pub fn grain() -> Vec<f32> {
    let hash = |x: u32| {
        let x = (x ^ (x >> 16)).wrapping_mul(0x7feb_352d);
        let x = (x ^ (x >> 15)).wrapping_mul(0x846c_a68b);
        x ^ (x >> 16)
    };
    // `n` bumps along each side, so that the ends meet.
    let bumps = |n: u32| {
        let each: Vec<f32> = (0..n * n * n).map(|k| (hash(k * 31 + n) & 255) as f32 / 255.).collect();
        let axis: Vec<(u32, u32, f32)> = (0..GRAIN).map(|k| {
            let at = (k as f32 + 0.5) * n as f32 / GRAIN as f32;
            let f = at.fract();
            (at as u32 % n, (at as u32 + 1) % n, f * f * (3. - 2. * f))
        }).collect();
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let mut all = Vec::with_capacity(GRAIN * GRAIN * GRAIN);
        for z in &axis {
            for y in &axis {
                let row = |x: u32| {
                    let at = |y: u32, z: u32| each[(x + n * (y + n * z)) as usize];
                    mix(mix(at(y.0, z.0), at(y.1, z.0), y.2), mix(at(y.0, z.1), at(y.1, z.1), y.2), z.2)
                };
                all.extend(axis.iter().map(|x| mix(row(x.0), row(x.1), x.2)));
            }
        }
        all
    };
    let noise = |n: [u32; 3]| {
        let [a, b, c] = n.map(bumps);
        a.into_iter().zip(b).zip(c).map(|((a, b), c)| 0.62 * a + 0.26 * b + 0.12 * c).collect::<Vec<f32>>()
    };
    noise([13, 30, 63]).into_iter().zip(noise([8, 19, 42])).map(|(f, s)| (f * 1023.).floor() + s.min(0.99)).collect()
}
/// A fire as fog.wgsl wants it, in cells and axes of the ship in front.
struct Flame {
    pos: Vec3,
    seat: Vec3,
    size: f32,
    air: f32,
    tilt: Vec3,
    seed: f32,
    /// Its cubes are cells of this ship.
    own: bool,
}
/// A number of its own for a place, which stays the same while others come and go.
fn seed(at: Vec3) -> f32 {
    (at.x * 0.731 + at.y * 1.317 + at.z * 0.519).rem_euclid(97.)
}
/// Fires next to each other become one large one, unless somebody is close enough to tell.
fn crowds(all: Vec<Flame>, eye: Vec3, coarse: f32) -> Vec<Flame> {
    // The more there are, the less one can tell them apart.
    let near = 100. / (1.5 * coarse).exp2() * (10. / all.len().max(1) as f32).min(1.);
    let mut out: Vec<(Flame, f32)> = Vec::new();
    for f in all {
        let alike = |g: &&mut (Flame, f32)| {
            let g = &g.0;
            g.own == f.own && g.pos.distance(f.pos) < 17. && g.seat.dot(f.seat) > 0.6 && g.size < LARGEST && (g.air - f.air).abs() < 0.3
        };
        let far = f.pos.distance(eye) > near;
        match out.iter_mut().filter(|_| far).find(alike) {
            Some((g, n)) => {
                g.pos = (g.pos * *n + f.pos) / (*n + 1.);
                g.size = g.size.hypot(f.size).min(LARGEST);
                *n += 1.;
            }
            None => out.push((f, 1.)),
        }
    }
    out.into_iter().map(|f| f.0).collect()
}
/// Fires on every ship.
fn flames(s: &Sim) -> Vec<Flame> {
    let flame = |f: &nominal::fire::Fire, tilt: Vec3| Flame { pos: f.pos, seat: f.seat.normalize_or(Vec3::NEG_Y), size: f.size, air: f.air, tilt, seed: seed(f.pos), own: true };
    let theirs = s.others().flat_map(|o| {
        let link = Link::new(&s.flight, &o.flight);
        let turned = |d: Vec3| link.back(d) - link.back(Vec3::ZERO);
        o.fires.iter().map(|f| Flame { pos: link.back(f.pos), seat: turned(f.seat).normalize_or(Vec3::NEG_Y), tilt: turned(o.tilt), own: false, ..flame(f, Vec3::ZERO) }).collect::<Vec<_>>()
    });
    s.fires.iter().map(|f| flame(f, s.tilt)).chain(theirs).collect()
}
