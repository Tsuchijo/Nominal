//! The grapple that people wear on their left wrist: a hook on a line. H shoots it the way
//! they look. Once it has caught something, the line pulls both of them together, each the
//! more the lighter it is: a tool comes to them, they go to a ship, and with a rock as heavy
//! as they are they meet in the middle. It holds them there until they move. H lets go.
use crate::{
    encounter::Link,
    sim::{Mode, Sim, Tool, DT},
};
use glam::Vec3;
/// Cells of line, and cells per second that the hook flies.
pub const LINE: f32 = 1000.;
const FLIGHT: f32 = 1400.;
/// Cells per second that it reels in, how hard it pulls for that, and how near it gets.
const REEL: f32 = 160.;
const PULL: f32 = 900.;
const NEAR: f32 = 13.;
/// How fast it takes the swing out of somebody who was flying past.
const SWAY: f32 = 240.;
/// Slower than this, the line does not get them anywhere.
const SLOW: f32 = 20.;
/// Tonnes of somebody in a suit.
const BODY: f32 = 0.15;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hook {
    /// On its way: where in space, in metres, how fast, and cells of line that are left.
    Out(Vec3, Vec3, f32),
    /// In a hull, at a place in its cells.
    Hull(usize, Vec3),
    /// In a loose piece, by its id and a place in its cells.
    Piece(u32, Vec3),
    /// In something that lies about, by its id.
    Item(u32),
}
impl Sim {
    /// Where the hook of somebody is, in cells of the ship in front.
    pub fn hook_at(&self, h: Hook) -> Option<Vec3> {
        match h {
            Hook::Out(at, ..) => Some(self.local(at)),
            Hook::Hull(slot, at) => self.from_ship(slot, at),
            Hook::Piece(id, at) => {
                let b = &self.debris.bodies[self.debris.find(id)?];
                let (center, turn) = b.relative(&self.flight);
                Some(center + turn * (at - b.middle()))
            }
            Hook::Item(id) => Some(self.items[self.afloat(id)?].pos),
        }
    }
    /// An item that is neither put away nor in the hands of anybody.
    fn afloat(&self, id: u32) -> Option<usize> {
        let i = self.items.iter().position(|i| i.id == id)?;
        let held = self.carry == Some(i) || self.mate.as_ref().is_some_and(|m| m.slot == self.slot && m.carry == Some(i));
        (!held && self.items[i].slot.is_none()).then_some(i)
    }
    /// The first thing on a line that the hook would catch, and how far that is.
    fn catch(&self, from: Vec3, way: Vec3, most: f32) -> Option<(f32, Hook)> {
        let hit = self.reach(from, way, most);
        let far = hit.map_or(most, |h| h.range);
        let near = |i: &crate::items::Item| {
            let to = i.pos - from;
            let along = to.dot(way);
            // It is hard to hit something that small.
            let on = along > 0. && along - i.half() < far && (to - way * along).length() < i.half() + 3.;
            (on && self.afloat(i.id).is_some()).then_some((along, Hook::Item(i.id)))
        };
        let item = self.items.iter().filter_map(near).min_by(|a, b| a.0.total_cmp(&b.0));
        item.or_else(|| hit.map(|h| {
            // A little way in, so that there is something around it.
            let at = h.at + h.dir * 0.4;
            (h.range, h.body.map_or(Hook::Hull(h.ship, at), |id| Hook::Piece(id, at)))
        }))
    }
    /// How heavy the thing is that a hook is in, in tonnes. Nothing moves a station, or what
    /// the magnets of a hold have.
    fn weight(&self, h: Hook) -> f32 {
        match h {
            Hook::Out(..) => f32::INFINITY,
            Hook::Hull(slot, _) if slot == self.slot => f32::INFINITY,
            Hook::Hull(slot, _) => match self.vessel(slot) {
                Some(o) if !(slot == 1 && (self.at_station() || self.at_depot())) => {
                    (o.hull.counts.iter().sum::<u32>() as f32 / crate::systems::DENSITY).max(BODY)
                }
                _ => f32::INFINITY,
            },
            Hook::Piece(id, _) => match self.debris.find(id).map(|i| &self.debris.bodies[i]) {
                Some(b) if b.rest.is_none() => b.mass().max(0.01),
                _ => f32::INFINITY,
            },
            Hook::Item(id) => self.afloat(id).map_or(f32::INFINITY, |i| self.items[i].mass().max(0.002)),
        }
    }
    /// The share of a pull that moves whoever holds the line. The rest moves what it is in.
    fn share(&self, h: Hook) -> f32 {
        let m = self.weight(h);
        // With their feet on a floor, or a grip on something, they stand against what is
        // lighter.
        if m < BODY && (self.gravity().is_some() || self.gripping()) {
            return 0.;
        }
        if m.is_finite() { m / (m + BODY) } else { 1. }
    }
    /// Whether a line moves them right now.
    pub(crate) fn towed(&self) -> bool {
        self.footing.reeled.is_none() && self.hook.is_some_and(|h| !matches!(h, Hook::Out(..)) && self.share(h) > 0.02)
    }
    /// Change the speed between the two by so much, in cells per second.
    fn tug(&mut self, h: Hook, change: Vec3) {
        let own = self.share(h);
        self.velocity += change * own;
        let theirs = -change * (1. - own);
        let space = self.flight.attitude * theirs * 0.05;
        match h {
            Hook::Item(id) => {
                if let Some(i) = self.afloat(id) {
                    self.items[i].velocity += theirs;
                }
            }
            Hook::Piece(id, _) => {
                let at = self.hook_at(h).map(|p| self.global(p));
                if let (Some(i), Some(at), true) = (self.debris.find(id), at, own < 1.) {
                    let b = &mut self.debris.bodies[i];
                    let kick = space * b.mass();
                    // The line gives, so that it does not spin up much.
                    b.push(kick, (at - b.pos).cross(kick) * 0.15);
                }
            }
            Hook::Hull(slot, _) if own < 1. => {
                if let Some(o) = self.others_mut().find(|o| o.slot == slot) {
                    o.flight.velocity += space;
                }
            }
            _ => {}
        }
    }
    /// H: shoot the hook, or let go of the line.
    pub(crate) fn grapple(&mut self) {
        if self.hook.take().is_some() {
            return self.notify("LINE LET GO");
        }
        if self.maimed() || self.crew.lost || self.on_station_deck() {
            return;
        }
        if !self.wears(crate::gear::Gear::Grapple) {
            return self.notify("NO GRAPPLE ON YOUR WRIST");
        }
        let from = self.global(self.pos);
        let f = &self.flight;
        let speed = f.attitude * (self.basis()[0] * FLIGHT + self.velocity) * 0.05;
        self.hook = Some(Hook::Out(from, self.drift(from) + speed, LINE));
    }
    /// Whether the line has got them there, and the next step lets go of it.
    pub fn reeled(&self) -> bool {
        self.hook.is_some() && self.footing.reeled.is_some()
    }
    /// Whether there is any use for it: outside, or in a rush of air.
    pub fn wants_line(&self) -> bool {
        self.wears(crate::gear::Gear::Grapple) && self.mode == Mode::Suit && (self.bay().is_none() || self.draft() > 40.)
    }
    /// Cells to whatever the hook would catch.
    pub fn hook_range(&self) -> Option<f32> {
        Some(self.catch(self.pos, self.basis()[0], LINE)?.0)
    }
    /// Move the hook along, and see whether it still holds.
    pub(crate) fn step_hook(&mut self) {
        let Some(h) = self.hook else { return };
        if self.mode != Mode::Suit || self.crew.lost || self.crew.health.out() || self.on_station_deck() {
            self.hook = None;
            return;
        }
        if let Hook::Out(at, speed, left) = h {
            (self.footing.stuck, self.footing.reeled) = (0., None);
            let from = self.local(at);
            // Against the ship in front, which moves as well.
            let to = self.local(at + (speed - self.flight.velocity) * DT);
            let far = from.distance(to);
            if let Some((_, h)) = self.catch(from, (to - from).normalize_or_zero(), far + 1.) {
                self.hook = Some(h);
                let m = self.weight(h);
                return self.notify(match m < BODY * 0.7 {
                    true => "HOOKED   /   PULLING IT IN",
                    false => "HOOKED   /   H   LET GO",
                });
            }
            self.hook = (left > far).then_some(Hook::Out(at + speed * DT, speed, left - far));
            if self.hook.is_none() {
                self.notify("THE HOOK CAUGHT NOTHING");
            }
            return;
        }
        let holds = match h {
            Hook::Hull(slot, at) if slot == self.slot => self.hull.solid_at(at, 1.5),
            Hook::Hull(slot, at) => self.vessel(slot).is_some_and(|o| o.hull.solid_at(at, 1.5)),
            _ => true,
        };
        let far = self.hook_at(h).map(|p| p.distance(self.pos));
        if !holds || far.is_none_or(|d| d > LINE * 1.3) {
            self.hook = None;
            return self.notify("THE HOOK CAME LOOSE");
        }
        // There, or as near as it gets with something in the way. They stay with whatever
        // that is, unless they came in much faster.
        let rest = self.pace_of(h).unwrap_or_default() - self.velocity;
        self.footing.stuck = if rest.length() < SLOW { self.footing.stuck + DT } else { 0. };
        if let Some(free) = self.footing.reeled {
            // A key that was down all along does not count.
            let moves = self.input.axes != Vec3::ZERO;
            if free && moves {
                self.hook = None;
                return;
            }
            self.footing.reeled = Some(free || !moves);
            self.tug(h, rest.clamp_length_max(PULL * DT));
        } else if far.is_some_and(|d| d < NEAR + 3.) || self.footing.stuck > 0.5 {
            self.footing.reeled = Some(false);
            self.tug(h, rest.clamp_length_max(REEL * 1.2));
            match h {
                // Into the hand, if that is free. Otherwise it floats within reach.
                Hook::Item(id) => {
                    self.hook = None;
                    let near = far.is_some_and(|d| d < NEAR + 8.);
                    let free = self.tool == Tool::Hands && self.carry.is_none() && self.grab.is_none();
                    if let Some(i) = self.afloat(id).filter(|_| near && free) {
                        self.carry = Some(i);
                        self.notify(self.items[i].spec().name.as_str());
                    }
                }
                _ => {}
            }
        }
    }
    /// How fast what a hook is in goes by itself, past this ship.
    fn pace_of(&self, h: Hook) -> Option<Vec3> {
        let theirs = match h {
            Hook::Hull(slot, at) if slot != self.slot => {
                let o = self.vessel(slot)?;
                let at = Link::new(&self.flight, &o.flight).back(at);
                let at = self.global(at);
                o.flight.velocity + o.flight.omega.cross(at - o.flight.pos) - self.drift(at)
            }
            Hook::Piece(id, _) => {
                let b = &self.debris.bodies[self.debris.find(id)?];
                b.velocity - self.drift(b.pos)
            }
            Hook::Item(id) => return Some(self.items[self.afloat(id)?].velocity),
            _ => Vec3::ZERO,
        };
        Some(self.flight.attitude.inverse() * theirs * 20.)
    }
    /// The way that the line pulls, and how much faster the two come together in one tick.
    fn reel(&self) -> Option<(Vec3, f32)> {
        let h = self.hook.filter(|h| !matches!(h, Hook::Out(..)))?;
        let to = self.hook_at(h)? - self.pos;
        let far = to.length();
        let way = to.normalize_or_zero();
        let theirs = self.pace_of(h)?;
        let goal = ((far - NEAR) * 4.).clamp(0., REEL) + theirs.dot(way);
        // A line can only pull.
        let pull = (goal - self.velocity.dot(way)).clamp(0., PULL * DT);
        (far > NEAR).then_some((way, pull))
    }
    /// Pull somebody along their line.
    pub(crate) fn haul_in(&mut self) {
        let (Some(h), Some((way, pull))) = (self.hook, self.reel()) else { return };
        let own = self.share(h);
        self.tug(h, way * pull);
        let past = self.pace_of(h).map_or(Vec3::ZERO, |v| self.velocity - v);
        self.tug(h, -past.reject_from(way).clamp_length_max(SWAY * DT));
        if own > 0.3 {
            self.footing.float();
        }
    }
}
