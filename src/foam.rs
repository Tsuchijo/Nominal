//! Sealing foam. The sprayer throws globs that fly like anything else that is
//! loose, so escaping air drags them along. A glob that touches the edge of a
//! hole sticks and swells into the missing material, and stays for good. One
//! that lands anywhere else shrivels up and is gone.
use crate::{
    flight::{Input, Motion},
    index,
    sim::{Mode, Sim, Tool, DT, RADIUS},
};
use glam::{IVec3, Vec3};
/// Globs in a full sprayer.
pub const FULL: u32 = 120;
/// Cells of hull that one glob can fill.
pub const SWELL: u32 = 40;
/// Globs per second.
const RATE: f32 = 20.;
/// Muzzle speed, in cells per second, and how far globs stray from the aim.
const SPEED: f32 = 170.;
const SPREAD: f32 = 0.035;
/// Cells a glob fills each tick while it swells.
const PACE: u32 = 3;
/// How close to a hole a glob must land to run into it, in cells.
const CREEP: i32 = 4;
/// How far foam with nowhere left to go creeps to the next gap.
const SEEK: i32 = 8;
/// Seconds before a glob in flight dries up, and how long a miss clings.
const LIFE: f32 = 4.;
const CLING: f32 = 0.6;
const SIDES: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];
pub struct Glob {
    pub pos: Vec3,
    /// Cells per second relative to the ship.
    pub velocity: Vec3,
    /// Seconds left.
    life: f32,
    pub missed: bool,
}
impl Glob {
    /// Half width in cells, for drawing.
    pub fn half(&self) -> f32 {
        // Small at the nozzle, and smaller again as it dries up.
        let age = (LIFE - self.life) * 6.;
        0.4 + 0.7 * age.min(self.life / CLING).clamp(0., 1.)
    }
}
/// A glob that caught on something and is still growing.
struct Swell {
    at: Vec3,
    left: u32,
    edge: Vec<IVec3>,
}
pub struct Foam {
    /// Globs left in the sprayer.
    pub left: u32,
    pub globs: Vec<Glob>,
    swells: Vec<Swell>,
    wait: f32,
    shots: u32,
}
impl Default for Foam {
    fn default() -> Self {
        Self {
            left: FULL,
            globs: Vec::new(),
            swells: Vec::new(),
            wait: 0.,
            shots: 0,
        }
    }
}
impl Foam {
    pub fn percent(&self) -> u32 {
        (self.left * 100).div_ceil(FULL)
    }
}
impl Sim {
    /// Missing hull that foam may fill without burying anybody.
    fn gap(&self, c: IVec3) -> bool {
        // Grips swing through their own cells, and are not damage.
        if !crate::inside(c)
            || matches!(self.blueprint[index(c)], 0 | 19..=21)
            || self.hull.get(c) != 0
        {
            return false;
        }
        let p = c.as_vec3() + 0.5;
        p.distance(self.pos) > RADIUS + 1.
            && !self
                .items
                .iter()
                .any(|i| i.slot.is_none() && (p - i.pos).abs().max_element() < i.half() + 1.)
    }
    /// The nearest gap to `p` that has something solid beside it.
    fn foothold(&self, p: Vec3, reach: i32) -> Option<IVec3> {
        let c = p.floor().as_ivec3();
        let span = -reach..=reach;
        let mut best = None;
        for z in span.clone() {
            for y in span.clone() {
                for x in span.clone() {
                    let q = c + IVec3::new(x, y, z);
                    let d = p.distance_squared(q.as_vec3() + 0.5);
                    if d <= (reach * reach) as f32
                        && best.is_none_or(|b: (f32, IVec3)| d < b.0)
                        && self.gap(q)
                        && SIDES.iter().any(|s| self.hull.get(q + *s) != 0)
                    {
                        best = Some((d, q));
                    }
                }
            }
        }
        best.map(|b| b.1)
    }
    fn spray(&mut self, i: Input) {
        self.foam.wait = (self.foam.wait - DT).max(0.);
        if !i.trigger || self.mode != Mode::Suit || self.tool != Tool::Foam || self.foam.wait > 0. {
            return;
        }
        if self.foam.left == 0 {
            if self.remaining <= 0. {
                self.notify("FOAM EMPTY   /   FIND A CANISTER");
            }
            return;
        }
        let [ahead, right, up] = self.basis();
        // The nozzle sits low and to the right, and points where the eyes do.
        let muzzle = self.pos + ahead * 4. + right * 1.5 - up * 2.5;
        let target = self
            .hull
            .pick(self.pos, ahead)
            .map_or(60., |p| p.distance(self.pos).min(60.));
        let ahead = (self.pos + ahead * target - muzzle).normalize_or(ahead);
        let f = &mut self.foam;
        f.left -= 1;
        f.wait += 1. / RATE;
        f.shots += 1;
        // An even spiral, so the same aim always gives the same spray.
        let angle = f.shots as f32 * 2.4;
        let off = SPREAD * ((f.shots * 7 % 16) as f32 / 16.).sqrt();
        let aim = ahead + (right * angle.cos() + up * angle.sin()) * off;
        f.globs.push(Glob {
            pos: muzzle,
            velocity: self.velocity + aim * SPEED,
            life: LIFE,
            missed: false,
        });
    }
    pub(crate) fn step_foam(&mut self, i: Input, ship: &Motion) {
        self.spray(i);
        let mut globs = std::mem::take(&mut self.foam.globs);
        globs.retain_mut(|g| self.fly(g, ship));
        self.foam.globs = globs;
        if self.foam.swells.is_empty() {
            return;
        }
        let mut fresh = Vec::new();
        let mut swells = std::mem::take(&mut self.foam.swells);
        swells.retain_mut(|s| self.grow(s, &mut fresh));
        self.foam.swells = swells;
        let bodies = self.debris.bodies.len();
        if bodies > 0 {
            self.debris.tack(&mut self.hull, &self.flight, &fresh);
        }
        let caught = self.debris.bodies.len() < bodies;
        // Leaks are measured every tick. Wiring and mass can wait for the end.
        self.damaged = true;
        if caught || self.foam.swells.is_empty() {
            self.survey();
        }
        if caught {
            self.notify("SECTION CAUGHT   /   FILL THE SEAM");
        }
    }
    /// Move one glob. False once it is used up.
    fn fly(&mut self, g: &mut Glob, ship: &Motion) -> bool {
        g.life -= DT;
        if g.life <= 0. {
            return false;
        }
        if g.missed {
            return true;
        }
        let (travel, velocity) = ship.carry(g.pos - self.flight.pivot, g.velocity, DT);
        g.velocity = velocity;
        let n = (travel.length() / 0.7).ceil().max(1.);
        for _ in 0..n as usize {
            g.pos += travel / n;
            // A section adrift counts too, so foam can catch it.
            if self.hull.solid_at(g.pos, 1.5) || self.debris.blocks(&self.flight, g.pos, 1.5) {
                if let Some(c) = self.foothold(g.pos, CREEP) {
                    self.foam.swells.push(Swell {
                        at: c.as_vec3() + 0.5,
                        left: SWELL,
                        edge: vec![c],
                    });
                    return false;
                }
                g.missed = true;
                g.life = CLING;
                return true;
            }
        }
        true
    }
    /// Fill a few more cells, nearest first. False when done.
    fn grow(&mut self, s: &mut Swell, fresh: &mut Vec<IVec3>) -> bool {
        for _ in 0..PACE {
            if s.left == 0 {
                return false;
            }
            loop {
                let near = |c: &IVec3| (c.as_vec3() + 0.5).distance_squared(s.at);
                let Some(k) = (0..s.edge.len())
                    .min_by(|a, b| near(&s.edge[*a]).total_cmp(&near(&s.edge[*b])))
                else {
                    // Look for pinholes the spray missed.
                    match self.foothold(s.at, SEEK) {
                        Some(c) => s.edge.push(c),
                        None => return false,
                    }
                    continue;
                };
                let c = s.edge.swap_remove(k);
                // Another glob may have got here first. Grow on past it.
                let taken = self.hull.get(c) == 14;
                if !taken && !self.gap(c) {
                    continue;
                }
                if !taken {
                    self.hull.set(c, 14);
                    fresh.push(c);
                    s.left -= 1;
                }
                for d in SIDES {
                    let q = c + d;
                    if !s.edge.contains(&q) && self.gap(q) {
                        s.edge.push(q);
                    }
                }
                if !taken {
                    break;
                }
            }
        }
        true
    }
}
