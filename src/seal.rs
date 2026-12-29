//! A door seal: panels that board up a doorway when the door, or the whole room behind it, is
//! gone. It is airtight, stays until somebody takes it down or cuts through, and can be used again.
use crate::{
    hatch::Hatch,
    items::Item,
    modules::catalog,
    pack::Pack,
    sim::{Mode, Sim, DT, RADIUS},
    Volume,
};
use glam::IVec3;
/// Seconds to put one up or take it down.
pub const TIME: f32 = 2.;
/// Farthest from the doorway to begin, and to go on, in cells.
const REACH: f32 = 60.;
const LEASH: f32 = 80.;
/// The part of a seal that has to be left to use it again.
const WHOLE: f32 = 0.8;
/// Work on a doorway.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Work {
    /// Seconds so far.
    pub t: f32,
    /// The ship, and which of its hatches.
    pub slot: usize,
    pub hatch: usize,
    /// Taking it down.
    pub down: bool,
}
impl Hatch {
    pub fn sealed(&self) -> bool {
        !self.boards.is_empty()
    }
    /// Whether there is a gap in the doorway.
    fn gaping(&self, hull: &Volume) -> bool {
        self.plane(self.class()).any(|p| hull.get(p) == 0)
    }
    /// Fill the doorway. The panels reach into the frame on both sides, since either half may be
    /// all that is left of it, and close whatever is missing from the frame as well.
    fn board(&mut self, hull: &mut Volume, plan: &[u8]) {
        for y in -27i32..=27 {
            for x in -27i32..=27 {
                let within = crate::hatch::opening(self.class(), x, y);
                for t in -7i32..=7 {
                    let p = self.center + Self::map(self.axis, x, y) + IVec3::AXES[self.axis] * t;
                    if !crate::inside(p) || hull.get(p) != 0 {
                        continue;
                    }
                    if !within {
                        if plan[crate::index(p)] != 0 {
                            hull.set(p, 2);
                        }
                        continue;
                    }
                    // Planks with seams between them, and braces across both faces.
                    let rim = !crate::hatch::opening(self.class(), x.abs() + 3, y.abs() + 3);
                    let brace = rim || (x - y).abs() <= 2 || (x + y).abs() <= 2;
                    let m = match t.abs() {
                        0 | 1 if y.rem_euclid(8) == 0 => 4,
                        0 | 1 => 2,
                        2 if brace => 5,
                        _ => continue,
                    };
                    hull.set(p, m);
                    self.boards.push(p);
                }
            }
        }
    }
    /// Take the panels away again. Returns how much of them was left.
    pub(crate) fn unboard(&mut self, hull: &mut Volume) -> f32 {
        let boards = std::mem::take(&mut self.boards);
        let all = boards.len().max(1) as f32;
        let mut left = 0;
        for p in boards {
            left += (hull.get(p) != 0) as u32;
            hull.set(p, 0);
        }
        left as f32 / all
    }
}
impl Sim {
    /// The doorway in view and in reach.
    pub fn aimed_doorway(&self) -> Option<usize> {
        if self.mode != Mode::Suit || self.at_station() {
            return None;
        }
        let ahead = self.basis()[0];
        let wall = self.hull.pick(self.pos, ahead);
        let wall = wall.map_or(f32::MAX, |p| p.distance(self.pos));
        let far = |h: &Hatch| {
            let to = h.center.as_vec3() + 0.5 - self.pos;
            let t = to[h.axis] / ahead[h.axis];
            let off = (ahead * t - to).abs().max_element();
            (t > 0. && t < REACH && off < 24. && wall > t - 12.).then_some(t)
        };
        (self.hatches.iter().enumerate())
            .filter_map(|(i, h)| Some((i, far(h)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    /// Whether a seal can go up there, or why not.
    pub fn sealable(&self, hatch: usize) -> Result<(), &'static str> {
        let h = &self.hatches[hatch];
        if !h.gaping(&self.hull) {
            return Err("NOTHING TO SEAL   /   THE DOORWAY IS SHUT");
        }
        let blocked = self.crowd().any(|p| {
            let d = (p - h.center.as_vec3() - 0.5).abs();
            d[h.axis] < RADIUS + 4. && d.max_element() < 26.
        });
        if blocked {
            return Err("SOMEBODY IS IN THE DOORWAY");
        }
        Ok(())
    }
    /// A seal in hand comes before one on the back.
    fn has_seal(&self) -> bool {
        let held = self.carry.is_some_and(|i| self.items[i].spec().seal);
        held || self.back.is_some_and(|p| p.spec().seal)
    }
    /// Begin to seal the doorway ahead, or stop. False if there is none.
    pub(crate) fn seal(&mut self) -> bool {
        if self.crew.sealing.take().is_some() {
            return true;
        }
        let Some(hatch) = self.aimed_doorway() else {
            return false;
        };
        match self.sealable(hatch) {
            Ok(()) => self.start_seal(hatch, false),
            Err(why) => self.notify(why),
        }
        true
    }
    /// Begin to take one down, or stop.
    pub(crate) fn unseal(&mut self, hatch: usize) {
        if self.crew.sealing.take().is_none() && !self.maimed() {
            self.start_seal(hatch, true);
        }
    }
    fn start_seal(&mut self, hatch: usize, down: bool) {
        let slot = self.slot;
        self.crew.sealing = Some(Work { t: 0., slot, hatch, down });
    }
    pub(crate) fn step_seal(&mut self) {
        let Some(mut w) = self.crew.sealing.take() else {
            return;
        };
        let Some(h) = self.hatches.get(w.hatch).filter(|_| w.slot == self.slot) else {
            return;
        };
        if self.mode != Mode::Suit || self.crew.health.dead() {
            return;
        }
        if (h.center.as_vec3() + 0.5).distance(self.pos) > LEASH {
            return self.notify("TOO FAR FROM THE DOORWAY");
        }
        // Somebody else may have been quicker, or dropped it.
        if w.down && !h.sealed() || !w.down && !self.has_seal() {
            return;
        }
        w.t += DT;
        if w.t < TIME {
            self.crew.sealing = Some(w);
            return;
        }
        if w.down {
            return self.take_seal(w.hatch);
        }
        if let Err(why) = self.sealable(w.hatch) {
            return self.notify(why);
        }
        match self.carry.filter(|i| self.items[*i].spec().seal) {
            Some(i) => {
                self.carry = None;
                self.remove_item(i);
            }
            None => self.back = None,
        }
        self.hatches[w.hatch].board(&mut self.hull, &self.blueprint);
        self.patched();
        self.survey();
        self.notify("DOORWAY SEALED");
    }
    fn take_seal(&mut self, hatch: usize) {
        let h = &mut self.hatches[hatch];
        let (at, axis) = (h.center.as_vec3() + 0.5, h.axis);
        let left = h.unboard(&mut self.hull);
        self.patched();
        self.survey();
        if left < WHOLE {
            return self.notify("SEAL TAKEN DOWN   /   TOO DAMAGED TO USE AGAIN");
        }
        let kind = catalog().items.iter().position(|i| i.seal);
        let kind = kind.expect("door seals");
        if self.back.is_none() {
            self.back = Some(Pack { kind, left: 0 });
            return self.notify("SEAL TAKEN DOWN   /   IT IS ON YOUR BACK");
        }
        // On the near side of the doorway.
        let side = IVec3::AXES[axis].as_vec3() * (self.pos - at)[axis].signum();
        let mut item = Item::new(kind, at + side * 14.);
        item.velocity = self.velocity;
        self.items.push(item);
        self.notify("SEAL TAKEN DOWN");
    }
}
