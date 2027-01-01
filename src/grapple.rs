//! The grapple that everybody has on their left wrist: a hook on a line. H shoots it the
//! way they look. Where it catches a hull or a piece of one, the line reels them in, against
//! any rush of air, and holds them there until they move. H lets go at any time.
use crate::{
    encounter::Link,
    sim::{Mode, Sim, DT},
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
        self.mode == Mode::Suit && (self.bay().is_none() || self.draft() > 40.)
    }
    /// Cells to whatever the hook would catch.
    pub fn hook_range(&self) -> Option<f32> {
        Some(self.reach(self.pos, self.basis()[0], LINE)?.range)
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
            if let Some(hit) = self.reach(from, (to - from).normalize_or_zero(), far + 1.) {
                // A little way in, so that there is something around it.
                let at = hit.at + hit.dir * 0.4;
                self.hook = Some(match hit.body {
                    Some(id) => Hook::Piece(id, at),
                    None => Hook::Hull(hit.ship, at),
                });
                return self.notify("HOOKED   /   H   LET GO");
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
        // Pieces come along, the lighter the more.
        if let (Hook::Piece(id, _), Some((way, pull))) = (h, self.reel()) {
            let kick = -(self.flight.attitude * way) * pull * 0.05 * BODY;
            if let Some(i) = self.debris.find(id) {
                self.debris.bodies[i].push(kick, Vec3::ZERO);
            }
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
            self.velocity += rest.clamp_length_max(PULL * DT);
        } else if far.is_some_and(|d| d < NEAR + 3.) || self.footing.stuck > 0.5 {
            self.footing.reeled = Some(false);
            self.velocity += rest.clamp_length_max(REEL * 1.2);
            // Pieces are in hand by then.
            if matches!(h, Hook::Piece(..)) {
                self.hook = None;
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
            _ => Vec3::ZERO,
        };
        Some(self.flight.attitude.inverse() * theirs * 20.)
    }
    /// The way that the line pulls, and how much faster that makes somebody in one tick.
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
        if let Some((way, pull)) = self.reel() {
            self.velocity += way * pull;
            let past = self.hook.and_then(|h| self.pace_of(h)).map_or(Vec3::ZERO, |v| self.velocity - v);
            self.velocity -= past.reject_from(way).clamp_length_max(SWAY * DT);
            self.footing.float();
        }
    }
}
