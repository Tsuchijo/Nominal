//! Seeing oneself from behind, and a camera that flies about by itself. Only the computer
//! it is on knows about it. Nothing in the game depends on it, so a friend never notices.
use crate::{editor::LENS, encounter::Link, sim::Mode, sim::Sim};
use glam::{Quat, Vec3};
/// How far behind the eyes, to the right of them and above them, in cells.
const BACK: f32 = 44.;
const SIDE: f32 = 10.;
const ABOVE: f32 = 4.;
/// The same past the back of a seat.
const SEATED: [f32; 2] = [24., 15.];
/// Room to leave in front of a wall.
const GAP: f32 = 3.;
/// Farthest that the free camera gets from the body.
const LEASH: f32 = 2400.;
#[derive(Clone, Copy, Debug, Default)]
pub struct Onlook {
    /// Right, up and back from the eyes, as far as walls let it.
    off: Vec3,
    free: Option<Free>,
}
#[derive(Clone, Copy, Debug)]
struct Free {
    /// The ship whose cells it is in.
    slot: usize,
    eye: Vec3,
    turn: Quat,
    velocity: Vec3,
    pace: f32,
}
impl Sim {
    /// Go to the view from behind, or back from it.
    pub fn toggle_onlook(&mut self) {
        if self.mirror.is_some() {
            return;
        }
        self.onlook = match self.onlook {
            Some(_) => None,
            None => Some(Onlook::default()),
        };
    }
    /// Let go of the camera behind the body, or bring it back there.
    pub fn toggle_free(&mut self) {
        if self.mirror.is_some() {
            return;
        }
        if self.onlook.is_none() {
            self.notify("THIRD PERSON FIRST   /   O");
            return;
        }
        let (eye, turn) = self.eye();
        let slot = self.slot;
        let Some(o) = &mut self.onlook else { return };
        o.free = match o.free {
            Some(_) => None,
            None => Some(Free { slot, eye, turn, velocity: Vec3::ZERO, pace: 60. }),
        };
    }
    /// Whether the camera is on its own, and the keys are for that.
    pub fn flying_free(&self) -> bool {
        self.mirror.is_none() && self.onlook.is_some_and(|o| o.free.is_some())
    }
    /// Whether one's own body is in view from behind.
    pub fn onlooking(&self) -> bool {
        self.mirror.is_none() && self.onlook.is_some()
    }
    /// Whether a wall keeps the camera so close that their head would fill the picture.
    pub fn onlook_close(&self) -> bool {
        let close = |o: Onlook| o.free.is_none() && o.off.z < 14.;
        self.mode == Mode::Suit && self.onlook.is_some_and(close)
    }
    /// Where the camera is and which way it looks.
    pub(crate) fn onlook_view(&self) -> Option<(Vec3, Quat)> {
        let o = self.onlook?;
        Some(match o.free {
            Some(f) => (f.eye, f.turn),
            None => (self.pos + self.head * o.off, self.head),
        })
    }
    /// What they aim at themselves. That is not in the middle for a camera behind them.
    pub fn onlook_aim(&self) -> Vec3 {
        let way = self.aim();
        let eye = self.viewpoint();
        eye + way * self.unblocked(eye, way, 400.)
    }
    /// How far it is to the first wall of any ship, or `far`.
    fn unblocked(&self, from: Vec3, way: Vec3, far: f32) -> f32 {
        let own = self.hull.pick_within(from, way, far).map(|p| p.distance(from));
        let others = self.others().filter_map(|o| {
            let l = Link::new(&self.flight, &o.flight);
            let at = l.point(from);
            Some(o.hull.pick_within(at, l.turn * way, far)?.distance(at))
        });
        own.into_iter().chain(others).fold(far, f32::min)
    }
    /// Keep the camera behind the body, and out of walls. Without a time it is there at once.
    pub fn follow(&mut self, dt: Option<f32>) {
        let Some(mut o) = self.onlook else { return };
        let ease = |rate: f32| dt.map_or(1., |t| 1. - (-rate * t).exp());
        let [d, r, u] = self.basis();
        let clear = |from, way, far: f32| (self.unblocked(from, way, far + GAP) - GAP).max(0.);
        // The corners of the picture have to be out of the wall as well.
        let edges = [(0., 0.), (2., 2.), (-2., 2.), (2., -2.), (-2., -2.)];
        let place = |aside: f32, lift: f32| {
            let up = clear(self.pos, u, lift);
            let side = clear(self.pos + u * up, r * aside.signum(), aside.abs()) * aside.signum();
            let from = self.pos + u * up + r * side;
            let rays = edges.map(|(x, y)| clear(from + r * x + u * y, -d, BACK));
            Vec3::new(side, up, rays.into_iter().fold(BACK, f32::min))
        };
        let goal = match self.mode {
            Mode::Suit => place(SIDE, ABOVE),
            // On the side of the seat with more room, but not the other one for a little.
            _ => {
                let [aside, lift] = SEATED;
                let (a, b) = (place(aside, lift), place(-aside, lift));
                let last = if o.off.x < 0. { -8. } else { 8. };
                if b.z > a.z + last { b } else { a }
            }
        };
        for k in 0..3 {
            // Never behind a wall for a moment, and back out from it slowly.
            let rate = if goal[k] < o.off[k] { 40. } else { 6. };
            o.off[k] += (goal[k] - o.off[k]) * ease(rate);
            if (goal[k] - o.off[k]).abs() < 0.02 {
                o.off[k] = goal[k];
            }
        }
        if let Some(f) = &mut o.free {
            if f.slot != self.slot {
                // The body went aboard another ship. The camera stays where it is.
                match self.links().into_iter().find(|l| l.0 == f.slot) {
                    Some((_, l)) => {
                        f.eye = l.back(f.eye);
                        f.turn = (l.turn.inverse() * f.turn).normalize();
                        f.slot = self.slot;
                    }
                    None => o.free = None,
                }
            }
        }
        if let Some(f) = &mut o.free {
            f.eye = self.pos + (f.eye - self.pos).clamp_length_max(LEASH);
        }
        self.onlook = Some(o);
    }
    /// Move the free camera. It goes through walls.
    pub fn fly_free(&mut self, dt: f32, axes: Vec3, roll: f32, fast: bool, turn: [f32; 2]) {
        let Some(f) = self.onlook.as_mut().and_then(|o| o.free.as_mut()) else { return };
        // About the deck's up, so that it stays level unless it is rolled.
        let side = if (f.turn * Vec3::Y).y < 0. { -1. } else { 1. };
        let yaw = Quat::from_rotation_y(-turn[0] * side);
        let rest = Quat::from_rotation_x(-turn[1]) * Quat::from_rotation_z(roll * dt * 1.2);
        f.turn = (yaw * f.turn * rest).normalize();
        let pace = f.pace * if fast { 4. } else { 1. };
        let goal = f.turn * axes.clamp_length_max(1.) * pace;
        f.velocity += (goal - f.velocity) * (1. - (-10. * dt).exp());
        if goal == Vec3::ZERO && f.velocity.length() < 0.5 {
            f.velocity = Vec3::ZERO;
        }
        f.eye += f.velocity * dt;
    }
    /// Make the free camera faster or slower.
    pub fn pace_free(&mut self, by: f32) {
        if let Some(f) = self.onlook.as_mut().and_then(|o| o.free.as_mut()) {
            f.pace = (f.pace * (by * 0.15).clamp(-1., 1.).exp()).clamp(8., 1200.);
        }
    }
    /// Put the free camera somewhere, for test pictures.
    pub fn place_free(&mut self, eye: Vec3, turn: Quat) {
        let free = Free { slot: self.slot, eye, turn, velocity: Vec3::ZERO, pace: 60. };
        self.onlook = Some(Onlook { free: Some(free), ..Default::default() });
    }
    /// Zoom is for one's own eyes.
    pub(crate) fn free_lens(&self) -> Option<f32> {
        self.flying_free().then_some(LENS)
    }
}
