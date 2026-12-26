//! Sealing foam. The sprayer throws globs that fly like anything else that is
//! loose, so escaping air drags them along. A glob that touches the edge of a
//! hole sticks, swells into a lump and stays for good. Lumps pile up across the
//! hole and over the wall around it, whatever shape the hull had there. Foam is
//! weak, so it only reaches so far from solid hull. A glob that lands away from
//! any damage shrivels up and is gone.
use crate::{
    flight::{Input, Motion},
    index,
    sim::{Mode, Sim, Tool, DT, RADIUS},
};
use glam::{IVec3, Vec3};
use std::collections::{HashMap, HashSet};
/// Globs in a full sprayer.
pub const FULL: u32 = 120;
/// Cells in the lump that one glob makes.
pub const SWELL: u32 = 55;
/// Farthest foam can hang from solid hull, in cells. Limits the size of hole it
/// can close to about twice this.
const SPAN: u8 = 7;
/// Largest radius of one lump, in cells.
const BULGE: f32 = 5.;
/// Globs per second.
const RATE: f32 = 20.;
/// Muzzle speed, in cells per second, and how far globs stray from the aim.
const SPEED: f32 = 170.;
const SPREAD: f32 = 0.035;
/// Cells a glob fills each tick while it swells.
const PACE: u32 = 4;
/// How close to a hole a glob must land to run into it, in cells.
const CREEP: i32 = 8;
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
    seed: u32,
    edge: Vec<IVec3>,
}
pub struct Foam {
    /// Globs left in the sprayer.
    pub left: u32,
    pub globs: Vec<Glob>,
    swells: Vec<Swell>,
    /// Steps from each foam cell to the nearest solid hull.
    hang: HashMap<IVec3, u8>,
    wait: f32,
    shots: u32,
}
impl Default for Foam {
    fn default() -> Self {
        Self {
            left: FULL,
            globs: Vec::new(),
            swells: Vec::new(),
            hang: HashMap::new(),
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
    /// Debug shortcut.
    pub fn refill(&mut self) {
        self.foam.left = FULL;
        self.notify("DEBUG   /   FOAM REFILLED");
    }
    fn missing(&self, c: IVec3) -> bool {
        // Grips swing through their own cells, and are not damage.
        crate::inside(c)
            && self.hull.get(c) == 0
            && !matches!(self.blueprint[index(c)], 0 | 19..=21)
    }
    /// Space that foam may take without burying anybody or jamming anything.
    fn free(&self, c: IVec3) -> bool {
        if !crate::inside(c) || self.hull.get(c) != 0 {
            return false;
        }
        let p = c.as_vec3() + 0.5;
        p.distance(self.pos) > RADIUS + 1.
            && !self
                .items
                .iter()
                .any(|i| (p - i.pos).abs().max_element() < i.half() + 1.)
            && !self.hatches.iter().any(|h| {
                let d = (c - h.center).abs();
                d[h.axis] <= 1 && d.max_element() <= 20
            })
            // Keep screens and grips clear.
            && !SIDES
                .iter()
                .any(|d| matches!(self.hull.get(c + *d), 15..=21))
    }
    /// How far a lump at `c` would hang from solid hull. None if nothing there
    /// could hold it.
    fn hang(&self, c: IVec3) -> Option<u8> {
        let mut sides = 0;
        let mut least = None;
        for d in SIDES {
            let n = match self.hull.get(c + d) {
                0 => continue,
                14 => self.foam.hang.get(&(c + d)).map(|n| n.saturating_add(1)),
                _ => Some(0),
            };
            sides += 1;
            least = [least, n].into_iter().flatten().min();
        }
        // A pit with foam nearly all round closes even at full stretch.
        least.filter(|n| *n <= SPAN || sides >= 4)
    }
    /// The nearest damage a glob at `p` can creep to through open space, and
    /// whether there was some that foam cannot hold on to.
    fn foothold(&self, p: Vec3) -> (Option<IVec3>, bool) {
        let start = p.floor().as_ivec3();
        let mut queue = vec![start];
        let mut seen = HashSet::from([start]);
        let mut next = 0;
        let mut beyond = false;
        while next < queue.len() {
            let c = queue[next];
            next += 1;
            if self.missing(c) {
                if self.hang(c).is_some() {
                    if self.free(c) {
                        return (Some(c), false);
                    }
                } else {
                    beyond = true;
                }
            }
            for d in SIDES {
                let q = c + d;
                if (q - start).abs().element_sum() <= CREEP
                    && self.hull.get(q) == 0
                    && seen.insert(q)
                {
                    queue.push(q);
                }
            }
        }
        (None, beyond)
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
                let (hold, beyond) = self.foothold(g.pos);
                if let Some(c) = hold {
                    self.foam.shots += 1;
                    self.foam.swells.push(Swell {
                        at: c.as_vec3() + 0.5,
                        left: SWELL,
                        seed: self.foam.shots,
                        edge: vec![c],
                    });
                    return false;
                }
                if beyond && self.remaining <= 0. {
                    self.notify("HOLE TOO WIDE FOR FOAM");
                }
                g.missed = true;
                g.life = CLING;
                return true;
            }
        }
        true
    }
    /// Add a few more cells, nearest first. False when done.
    fn grow(&mut self, s: &mut Swell, fresh: &mut Vec<IVec3>) -> bool {
        for _ in 0..PACE {
            // The nearest cell that can still take foam. Others may have been
            // filled since, or be too far out to hold.
            let mut c = None;
            while c.is_none() {
                let near = |c: &IVec3| self.reluctance(s, *c);
                let Some(k) = (0..s.edge.len())
                    .min_by(|a, b| near(&s.edge[*a]).total_cmp(&near(&s.edge[*b])))
                else {
                    return false;
                };
                let q = s.edge.swap_remove(k);
                c = self.free(q).then(|| self.hang(q)).flatten().map(|n| (q, n));
            }
            let (c, n) = c.unwrap();
            self.hull.set(c, 14);
            self.foam.hang.insert(c, n);
            fresh.push(c);
            s.left -= 1;
            if s.left == 0 {
                return false;
            }
            for d in SIDES {
                let q = c + d;
                let far = (q.as_vec3() + 0.5).distance(s.at) > BULGE;
                if !far && !s.edge.contains(&q) && self.free(q) {
                    s.edge.push(q);
                }
            }
        }
        true
    }
    /// Order in which a lump takes cells. Roughly round, with a rough skin, and
    /// a little keener to close a gap than to spread over the wall.
    fn reluctance(&self, s: &Swell, c: IVec3) -> f32 {
        let q = c.as_uvec3() / 2;
        let mix = (q.x * 73 + q.y * 179 + q.z * 283 + s.seed * 97).wrapping_mul(0x9E37_79B9);
        let rough = (mix >> 24) as f32 / 255.;
        let gap = self.missing(c) as u8 as f32;
        (c.as_vec3() + 0.5).distance(s.at) + 1.6 * rough - 1.2 * gap
    }
}
