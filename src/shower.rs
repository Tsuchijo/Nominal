//! What welding looks like: a glare at the arc, sparks that fly off it, and metal that
//! still glows where it was just laid. Only for the eye, so it is not part of the
//! simulation. Everything is hidden by walls that are in the way.
use crate::radar::project;
use glam::{Vec2, Vec3};
use nominal::{sim::Sim, torpedo::noise, weld::COOLING};
pub const ARCS: usize = 4;
pub const SPARKS: usize = 56;
pub const SEAMS: usize = 40;
/// Rows for display.wgsl: counts, the box all of it is in, then the arcs, two for each
/// spark and one for each bit of hot metal.
pub const ROWS: usize = 2 + ARCS + 2 * SPARKS + SEAMS;
/// Sparks a second from one arc.
const RATE: f32 = 75.;
/// Nothing is drawn farther away than this.
const FAR: f32 = 900.;
struct Glow {
    who: usize,
    at: Vec3,
    /// From the work to the tool.
    out: Vec3,
    lit: bool,
    power: f32,
    due: f32,
}
struct Spark {
    at: Vec3,
    velocity: Vec3,
    age: f32,
    life: f32,
}
#[derive(Default)]
pub struct Shower {
    glows: Vec<Glow>,
    sparks: Vec<Spark>,
    seed: u32,
    clock: f32,
    slot: usize,
}
/// Whether nothing but glass is between two places.
pub fn clear(s: &Sim, mut from: Vec3, to: Vec3) -> bool {
    let way = (to - from).normalize_or_zero();
    for _ in 0..24 {
        let Some(hit) = s.hull.pick_within(from, way, (to.distance(from) - 0.6).max(0.)) else {
            return true;
        };
        if s.hull.get(hit.floor().as_ivec3()) != nominal::hatch::GLASS {
            return false;
        }
        // On from behind that cell.
        from += way * ((hit - from).dot(way) + 0.9).max(0.1);
        if (to - from).dot(way) <= 0. {
            return true;
        }
    }
    false
}
impl Shower {
    fn roll(&mut self) -> f32 {
        self.seed = self.seed.wrapping_add(1);
        noise(self.seed.wrapping_mul(7919))
    }
    /// Keep up with the ship. `still` is for a picture that nothing moves in.
    pub fn step(&mut self, s: &Sim, still: bool) {
        if still {
            *self = Self { slot: s.slot, ..Default::default() };
            for _ in 0..40 {
                self.tick(s, 1. / 60.);
            }
            return;
        }
        if self.slot != s.slot {
            *self = Self { slot: s.slot, ..Default::default() };
        }
        let dt = s.timer - std::mem::replace(&mut self.clock, s.timer);
        if dt > 0. {
            self.tick(s, dt.min(0.05));
        }
    }
    fn tick(&mut self, s: &Sim, dt: f32) {
        let eye = s.eye().0;
        let own = s.weld.arc.map(|a| (0, a, s.pos));
        let mate = s.mate.as_ref().filter(|m| m.slot == s.slot);
        let mate = mate.and_then(|m| Some((1, m.weld.arc?, m.pos)));
        let bots = s.bots.all.iter().enumerate().filter_map(|(k, b)| Some((2 + k, b.arc?, b.pos)));
        for g in &mut self.glows {
            g.lit = false;
        }
        for (who, at, tool) in own.into_iter().chain(mate).chain(bots) {
            let out = (tool - at).normalize_or(Vec3::Y);
            // On whatever is in front, such as foam in the hole.
            let front = s.hull.pick_within(tool, -out, tool.distance(at));
            let at = front.map_or(at, |p| tool - out * (tool.distance(p) - 0.5).max(0.));
            match self.glows.iter_mut().find(|g| g.who == who) {
                Some(g) => {
                    (g.at, g.out, g.lit) = (g.at.lerp(at, 0.5), out, true);
                    // Somewhere else altogether.
                    if g.at.distance(at) > 8. {
                        g.at = at;
                    }
                }
                None => self.glows.push(Glow { who, at, out, lit: true, power: 0., due: 0. }),
            }
        }
        let mut glows = std::mem::take(&mut self.glows);
        for g in &mut glows {
            // How much of the light gets here, from right at the work to a bit off it.
            let seen = [1.2, 3., 5.].iter().filter(|r| clear(s, eye, g.at + g.out * **r)).count();
            let want = if g.lit { seen as f32 / 3. } else { 0. };
            g.power += (want - g.power) * (dt * 16.).min(1.);
            if !g.lit || g.at.distance(eye) > FAR {
                continue;
            }
            // In fits and starts.
            g.due += dt * RATE * 2. * self.roll();
            while g.due >= 1. {
                g.due -= 1.;
                if self.sparks.len() >= SPARKS {
                    continue;
                }
                let (side, up) = g.out.any_orthonormal_pair();
                let turn = self.roll() * std::f32::consts::TAU;
                let wide = 0.25 + 1.3 * self.roll();
                let way = (g.out + (side * turn.cos() + up * turn.sin()) * wide).normalize();
                let speed = 25. + 95. * self.roll() * self.roll();
                let life = 0.22 + 0.6 * self.roll();
                self.sparks.push(Spark { at: g.at + g.out * 1.2, velocity: way * speed, age: 0., life });
            }
        }
        glows.retain(|g| g.lit || g.power > 0.02);
        self.glows = glows;
        for p in &mut self.sparks {
            p.age += dt;
            p.velocity *= 1. - (1.6 * dt).min(1.);
            let next = p.at + p.velocity * dt;
            if s.hull.get(next.floor().as_ivec3()) == 0 {
                p.at = next;
                continue;
            }
            // Off whichever way it cannot go.
            for k in 0..3 {
                let mut to = p.at;
                to[k] = next[k];
                if s.hull.get(to.floor().as_ivec3()) != 0 {
                    p.velocity[k] *= -0.6;
                }
            }
            p.velocity *= 0.7;
            p.age += 0.04;
        }
        self.sparks.retain(|p| p.age < p.life);
    }
    pub fn rows(&self, s: &Sim) -> [[f32; 4]; ROWS] {
        let mut a = [[0.; 4]; ROWS];
        let (eye, turn) = s.eye();
        let see = |p: Vec3| project(s.lens(), turn, p - eye).map(|p| s.on_visor(p));
        // Size of one cell there.
        let scale = |p: Vec3| 1. / ((turn.inverse() * (p - eye)).z.abs().max(1.) * s.lens());
        let (mut lo, mut hi) = (Vec2::splat(1e3), Vec2::splat(-1e3));
        let mut cover = |p: Vec2, r: f32| (lo, hi) = (lo.min(p - r), hi.max(p + r));
        let mut near: Vec<&Glow> = self.glows.iter().filter(|g| g.power > 0.02 && g.at.distance(eye) < FAR).collect();
        near.sort_by(|a, b| a.at.distance(eye).total_cmp(&b.at.distance(eye)));
        let mut n = [0; 3];
        for g in near {
            let at = g.at + g.out * 0.8;
            if let Some(p) = see(at).filter(|_| n[0] < ARCS) {
                let size = scale(at).max(0.003);
                a[2 + n[0]] = [p.x, p.y, size, g.power];
                cover(p, size * 22.);
                n[0] += 1;
            }
        }
        for k in &self.sparks {
            // No longer than it has flown.
            let tail = k.at - k.velocity * k.age.min(0.035);
            if !clear(s, eye, k.at) {
                continue;
            }
            if let (Some(p), Some(q)) = (see(k.at), see(tail)) {
                let heat = 1. - k.age / k.life;
                let wide = (scale(k.at) * (0.06 + 0.05 * heat)).clamp(0.0012, 0.005);
                let row = 2 + ARCS + 2 * n[1];
                (a[row], a[row + 1]) = ([p.x, p.y, q.x, q.y], [wide, heat, 0., 0.]);
                cover(p, wide * 5.);
                cover(q, wide * 5.);
                n[1] += 1;
            }
        }
        // The newest are the brightest.
        for &(c, age) in s.seams.iter().rev() {
            let middle = c.as_vec3() + 0.5;
            // The side that faces the eye.
            let at = middle + (eye - middle).normalize_or_zero() * 0.9;
            if n[2] == SEAMS || at.distance(eye) > FAR || !clear(s, eye, at) {
                continue;
            }
            if let Some(p) = see(middle) {
                let size = scale(middle) * 0.75;
                a[2 + ARCS + 2 * SPARKS + n[2]] = [p.x, p.y, size, 1. - age / COOLING];
                cover(p, size * 3.);
                n[2] += 1;
            }
        }
        a[0] = [n[0] as f32, n[1] as f32, n[2] as f32, 0.];
        a[1] = [lo.x, lo.y, hi.x, hi.y];
        a
    }
}
