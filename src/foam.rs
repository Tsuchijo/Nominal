//! Sealing foam. The sprayer throws globs that fly like anything else that is
//! loose, so escaping air drags them along. A glob that lands near a hole, or flies
//! through one near its rim, sticks there, swells into a lump and stays for good. Lumps pile up across the
//! hole and over the wall around it, whatever shape the hull had there. Nothing
//! limits the size of a patch except the foam it takes. A glob that lands far
//! from any damage shrivels up and is gone.
use crate::{
    flight::{Input, Motion},
    index,
    maths::{cos, sin},
    sim::{Mode, Sim, Tool, DT, RADIUS},
    tune::*,
};
use glam::{IVec3, Vec3};
use std::collections::HashSet;
/// Globs in a full sprayer, and in a full canister.
pub const FULL: u32 = 240;
/// Largest radius of one lump, in cells.
const BULGE: f32 = 5.;
/// Cells a glob fills each tick while it swells.
const PACE: u32 = 4;
/// How close to a hole a glob must land to run into it, in cells, and how close to
/// the rim it must be to catch there on its way through.
const CREEP: i32 = 16;
const RIM: i32 = 8;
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
    /// The hole a bot threw it at, and how far around that it looks for a gap.
    pub(crate) aim: Option<(Vec3, i32)>,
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
    /// Debug shortcut.
    pub fn refill(&mut self) {
        self.foam.left = FULL;
        if self.back.is_none_or(|p| p.spec().plate) {
            self.back = Some(crate::pack::Pack::plate());
        }
        self.weld.wire = crate::weld::SPOOL;
        self.notify("DEBUG   /   FOAM AND HULL PLATE REFILLED");
    }
    /// The canister in view, on a shelf or anywhere else, if the sprayer has room for
    /// what is in it.
    pub fn aimed_canister(&self) -> Option<usize> {
        let short = self.has(Tool::Foam) && self.foam.left < FULL;
        let near = self.mode == Mode::Suit && short;
        near.then(|| self.aimed_item()).flatten().filter(|i| self.items[*i].spec().foam)
    }
    /// Fill the sprayer from canister `i`, which keeps what does not fit. True if that
    /// is empty now, and gone.
    pub(crate) fn top_up_foam(&mut self, i: usize) -> bool {
        let has = self.items[i].fill.unwrap_or(FULL);
        let used = has.min(FULL - self.foam.left);
        self.foam.left += used;
        let left = has - used;
        self.items[i].fill = Some(left);
        if left == 0 {
            self.remove_item(i);
        }
        let rest = (left * 100).div_ceil(FULL);
        let sprayer = self.foam.percent();
        self.notify(match left {
            0 => format!("SPRAYER AT {sprayer} %   /   CANISTER EMPTY"),
            _ => format!("SPRAYER AT {sprayer} %   /   {rest} % LEFT IN THE CANISTER"),
        });
        left == 0
    }
    /// Fill the sprayer from the canister in view without taking either in hand. False
    /// if there is nothing to fill.
    pub(crate) fn tap_canister(&mut self) -> bool {
        let Some(i) = self.aimed_canister() else { return false };
        if !self.maimed() {
            self.top_up_foam(i);
        }
        true
    }
    fn missing(&self, c: IVec3) -> bool {
        if !crate::inside(c) || self.hull.get(c) != 0 {
            return false;
        }
        match self.blueprint[index(c)] {
            // A doorway without a door is a hole like any other.
            0 => self.hatches.iter().any(|h| h.dead && h.covers(c, 0)),
            // Grips swing through their own cells, and are not damage.
            plan => !matches!(plan, 19..=21),
        }
    }
    /// Space that foam may take without burying anybody or jamming anything.
    fn free(&self, c: IVec3) -> bool {
        if !crate::inside(c) || self.hull.get(c) != 0 {
            return false;
        }
        let p = c.as_vec3() + 0.5;
        self.crowd().all(|c| p.distance(c) > RADIUS + 1.)
            && !self
                .items
                .iter()
                .any(|i| (p - i.pos).abs().max_element() < i.half() + 1.)
            // In a door that works it has to stay flush with the leaf, which takes it along.
            && !self.hatches.iter().any(|h| {
                !h.dead && !h.sealed() && h.covers(c, 6) && !(h.shut_now() && h.covers(c, 0))
            })
            // Keep screens and grips clear.
            && !SIDES
                .iter()
                .any(|d| matches!(self.hull.get(c + *d), 15..=21 | 26 | 27))
    }
    fn supported(&self, c: IVec3) -> bool {
        SIDES.iter().any(|d| self.hull.get(c + *d) != 0)
    }
    /// The nearest damage a glob at `p` can creep to through open space.
    fn foothold(&self, p: Vec3, reach: i32) -> Option<IVec3> {
        let start = p.floor().as_ivec3();
        let mut queue = vec![start];
        let mut seen = HashSet::from([start]);
        let mut next = 0;
        while next < queue.len() {
            let c = queue[next];
            next += 1;
            if self.missing(c) && self.supported(c) && self.free(c) {
                return Some(c);
            }
            for d in SIDES {
                let q = c + d;
                if (q - start).abs().element_sum() <= reach
                    && self.hull.get(q) == 0
                    && seen.insert(q)
                {
                    queue.push(q);
                }
            }
        }
        None
    }
    /// Throw one glob from `from` at the nearest gap around `hole`. False if there is
    /// none that foam could hold on to.
    pub(crate) fn puff(&mut self, from: Vec3, hole: Vec3, reach: i32) -> bool {
        let Some(c) = self.foothold(hole, reach) else { return false };
        let way = (c.as_vec3() + 0.5 - from).normalize_or(Vec3::Y);
        self.foam.globs.push(Glob {
            pos: from,
            velocity: way * FOAM_SPEED.get(),
            life: LIFE,
            missed: false,
            aim: Some((hole, reach)),
        });
        true
    }
    pub(crate) fn spray(&mut self, i: Input) {
        if !i.trigger || self.mode != Mode::Suit || self.tool != Tool::Foam || self.foam.wait > 0. {
            return;
        }
        if self.foam.left == 0 {
            if self.remaining <= 0. {
                self.notify("FOAM EMPTY   /   RIGHT CLICK A CANISTER");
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
        f.wait += 1. / FOAM_RATE.get();
        f.shots += 1;
        // An even spiral, so the same aim always gives the same spray.
        let angle = f.shots as f32 * 2.4;
        let off = FOAM_SPREAD.get() * ((f.shots * 7 % 16) as f32 / 16.).sqrt();
        let aim = ahead + (right * cos(angle) + up * sin(angle)) * off;
        f.globs.push(Glob {
            pos: muzzle,
            velocity: self.velocity + aim * FOAM_SPEED.get(),
            life: LIFE,
            missed: false,
            aim: None,
        });
    }
    pub(crate) fn step_foam(&mut self, ship: &Motion) {
        self.foam.wait = (self.foam.wait - DT).max(0.);
        self.all_aboard(|s| s.spray(s.input));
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
            self.debris
                .tack(&mut self.hull, &self.flight, &fresh, self.slot);
        }
        let caught = self.debris.bodies.len() < bodies;
        // Leaks are measured as it lands. Wiring and mass can wait for the end.
        self.patched();
        if caught || self.foam.swells.is_empty() {
            self.survey();
        }
        if caught {
            self.announce("SECTION CAUGHT   /   FILL THE SEAM");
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
            let hit =
                self.hull.solid_at(g.pos, 1.5) || self.debris.blocks(&self.flight, g.pos, 1.5);
            let through = !hit && self.missing(g.pos.floor().as_ivec3());
            if hit || through {
                let reach = if hit { CREEP } else { RIM };
                // That of a bot creeps on over foam in front of the gap it is meant for.
                let near = |c: &IVec3| c.as_vec3().distance(g.pos) < 30.;
                let on = || g.aim.filter(|_| hit).and_then(|a| self.foothold(a.0, a.1)).filter(near);
                if let Some(c) = self.foothold(g.pos, reach).or_else(on) {
                    self.foam.shots += 1;
                    self.din("foam", g.pos, 1.);
                    self.foam.swells.push(Swell {
                        at: c.as_vec3() + 0.5,
                        left: FOAM_SWELL.count() as u32,
                        seed: self.foam.shots,
                        edge: vec![c],
                    });
                    return false;
                }
                if through {
                    continue;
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
            // The nearest cell nobody else has filled since.
            let c = loop {
                let near = |c: &IVec3| self.reluctance(s, *c);
                let Some(k) = (0..s.edge.len())
                    .min_by(|a, b| near(&s.edge[*a]).total_cmp(&near(&s.edge[*b])))
                else {
                    return false;
                };
                let c = s.edge.swap_remove(k);
                if self.free(c) && self.supported(c) {
                    break c;
                }
            };
            self.hull.set(c, 14);
            fresh.push(c);
            self.ooze(c, fresh);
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
    /// Close pits and channels one cell wide beside new foam at `c`. Nobody could
    /// see or reach a leak that small under a patch.
    fn ooze(&mut self, c: IVec3, fresh: &mut Vec<IVec3>) {
        let mut check: Vec<IVec3> = SIDES.iter().map(|d| c + *d).collect();
        while let Some(q) = check.pop() {
            let sides = SIDES.iter().filter(|d| self.hull.get(q + **d) != 0);
            if sides.count() >= 4 && self.missing(q) && self.free(q) {
                self.hull.set(q, 14);
                fresh.push(q);
                check.extend(SIDES.iter().map(|d| q + *d));
            }
        }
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
