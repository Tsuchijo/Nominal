//! The ring that opens a wormhole to the next system, at every station with a warp gate, and
//! the way through it. works.rs builds it of blocks, and trace.wgsl bends light around the
//! wormhole and lets it out in the system on the other side, whose station and sky are really
//! there.
//!
//! All of it is as large as the largest ship asks for: the throat has room for THROAT_ROOM of
//! them side by side, and everything else follows from the size of the throat. So whoever
//! makes DIM larger gets a larger ring.
//!
//! Space around the wormhole is round. `l` is how far something is from the middle of the
//! throat along the way through, below 0 on the other side, and radius() is how large the sphere
//! around the wormhole is there. Farther out than EDGE space is flat.
use crate::{
    sim::{Mode, Sim, DT},
    station::Place,
    DIM,
};
use glam::{IVec3, Quat, Vec3};
/// How many times the largest ship fits across the throat, whichever way it is turned.
pub const THROAT_ROOM: f32 = 3.;
/// Shares of half the width that the ring is built in: the throat, where space gets flat
/// again, and the middle and half the thickness of the ring itself.
pub const THROAT: f32 = 0.38;
const EDGE: f32 = 0.64;
pub const RIM: (f32, f32) = (0.835, 0.07);
/// From the middle of the station to that of the ring, in widths of the ring.
const FAR: f32 = 1.28;
const WAY: Vec3 = Vec3::new(-0.42, 0.12, -0.9);
/// Seconds to open and to close.
const OPENS: f32 = 7.;
const SHUTS: f32 = 3.;
/// Metres per second squared on the way in, on average.
const PULL: f32 = 8.5;
/// Seconds in which a ship that comes drifting in is caught.
const CATCH: f32 = 1.1;
/// Metres in front of the wormhole at which it takes a ship, and how far from the ring one
/// comes to rest on the other side, in widths of the ring.
const REACH: f32 = 30.;
const REST: f32 = 0.72;
/// Metres from a ship within which there may be a camera of its own, that is still inside
/// when the ship is not.
const AROUND: f32 = 90.;
/// Half the width that it is built in, in blocks.
pub fn half() -> f32 {
    DIM.x.min(DIM.y) as f32 * 0.5
}
/// Cells of a ship along each side of a block.
pub fn block() -> f32 {
    let ship = DIM.as_vec3().length() * 0.5;
    (THROAT_ROOM * ship / (THROAT * half())).ceil()
}
/// The throat, where space gets flat, and how far that is from the middle along the way
/// through, all in metres.
pub fn sizes() -> (f32, f32, f32) {
    let m = half() * block() * 0.05;
    (THROAT * m, EDGE * m, 2. * (EDGE - THROAT) * m)
}
pub fn radius(l: f32) -> f32 {
    let (throat, edge, long) = sizes();
    let u = l.abs() / long;
    if u >= 1. { edge + l.abs() - long } else { throat + long * u * u * u * (1. - 0.5 * u) }
}
/// The other way around, on this side.
pub fn depth(r: f32) -> f32 {
    let (_, edge, long) = sizes();
    if r >= edge {
        return long + r - edge;
    }
    let (mut a, mut b) = (0., long);
    for _ in 0..24 {
        let m = (a + b) * 0.5;
        if radius(m) < r { a = m } else { b = m }
    }
    (a + b) * 0.5
}
/// Its middle in cells of the station, and its axes: to one side, up, and out of the ring
/// toward the station.
pub fn frame() -> (Vec3, [Vec3; 3]) {
    let way = WAY.normalize();
    let out = -way;
    let side = Vec3::Y.cross(out).normalize();
    let far = 2. * half() * block() * FAR;
    (DIM.as_vec3() * 0.5 + way * far, [side, out.cross(side), out])
}
/// A place in cells of the station, in blocks of the ring.
pub fn blocks(p: Vec3) -> Vec3 {
    let (mid, axes) = frame();
    let d = p - mid;
    Vec3::from(axes.map(|a| d.dot(a))) / block() + DIM.as_vec3() * 0.5
}
/// The wormhole of the station where the crew is.
#[derive(Clone, Copy, Debug, Default)]
pub struct Wormhole {
    /// From 0 to 1.
    pub open: f32,
    /// The system on the other side, and which of the places in it.
    pub to: (usize, usize),
}
/// A way through: from which side of the axis, how far, and for how long.
#[derive(Clone, Copy, Debug)]
pub struct Pass {
    from: Vec3,
    far: f32,
    pub time: f32,
    rest: f32,
    pub slow: f32,
    /// Metres per second that the ship came with.
    drift: Vec3,
}
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
impl Pass {
    /// Metres per second in the throat.
    pub fn speed(&self) -> f32 {
        2. * self.far / self.time
    }
    /// The same at any time on the way in and on the way out. The pull comes and goes
    /// softly, and there is none in the middle of the throat.
    pub fn speed_in(&self, t: f32) -> f32 {
        self.speed() * smooth(t / self.time)
    }
    pub fn speed_out(&self, t: f32) -> f32 {
        self.speed() * (1. - smooth(t / self.slow))
    }
    /// How far it still drifts before that, and how fast.
    pub fn caught(&self, t: f32) -> Vec3 {
        self.drift * CATCH * (1. - (-t / CATCH).exp())
    }
    pub fn drifting(&self, t: f32) -> f32 {
        self.drift.length() * (-t / CATCH).exp()
    }
    /// How far from the middle, on the way in and on the way out.
    pub fn inward(&self, t: f32) -> f32 {
        let u = (t / self.time).clamp(0., 1.);
        self.far * (1. - u * u * u * (2. - u))
    }
    pub fn outward(&self, t: f32) -> f32 {
        let u = (t / self.slow).clamp(0., 1.);
        self.rest * u * (2. - u * u * (2. - u))
    }
    fn side(&self, t: f32) -> Vec3 {
        let (_, [_, _, out]) = frame();
        self.from.lerp(out, smooth(t / self.time * 1.25)).normalize()
    }
}
impl Sim {
    /// Whether the station here has a ring.
    pub fn has_wormhole(&self) -> bool {
        let gate = |d: &Option<crate::parts::Design>| d.as_ref().is_some_and(|d| crate::works::warps(d.works));
        self.at_station() && (gate(&self.design) || self.others().any(|o| gate(&o.design)))
    }
    /// Its middle, in metres.
    pub fn wormhole_at(&self) -> Vec3 {
        let own = (self.slot == 1).then_some(&self.flight);
        let f = own.or_else(|| self.others().find(|o| o.slot == 1).map(|o| &o.flight));
        let pivot = f.map_or(DIM.as_vec3() * 0.5, |f| f.pivot);
        (frame().0 - pivot) * 0.05
    }
    pub fn wormhole(&self) -> Option<Wormhole> {
        self.job.as_ref().map(|j| j.wormhole).filter(|w| w.open > 0.)
    }
    /// Whether the ship is close enough in front for it.
    pub fn at_wormhole(&self) -> bool {
        let to = self.ship_at() - self.wormhole_at();
        to.length() < sizes().1 + REACH && to.normalize_or_zero().dot(frame().1[2]) > 0.35
    }
    pub(crate) fn ship_at(&self) -> Vec3 {
        if self.slot == 0 { self.flight.pos } else { self.vessel(0).map_or(Vec3::ZERO, |o| o.flight.pos) }
    }
    /// It opens once the crew has chosen to go, and shuts behind them.
    pub(crate) fn step_wormhole(&mut self) {
        let here = self.has_wormhole();
        let passing = self.trip().is_some_and(|t| t.pass.is_some());
        let ahead = self.gate_ahead().filter(|_| here && self.run().is_some_and(|r| r.warp));
        let paid = ahead.is_some() && self.held_up().is_ok();
        // Nobody drifts in who is not strapped in, with the ship or without.
        let mid = self.wormhole_at();
        let close = |(slot, _, p): (usize, Mode, Vec3)| {
            let f = if slot == self.slot { Some(&self.flight) } else { self.vessel(slot).map(|o| &o.flight) };
            f.is_some_and(|f| (f.pos + f.attitude * ((p - f.pivot) * 0.05)).distance(mid) < sizes().1 + REACH)
        };
        let near = !passing && (self.at_wormhole() || self.everyone().any(close));
        let ready = !near || self.departure().is_ok();
        let job = self.job.as_mut().unwrap();
        let hush = job.hush > 0.;
        let w = &mut job.wormhole;
        if !here {
            *w = Wormhole::default();
            return;
        }
        if let Some(to) = ahead.filter(|_| w.open == 0.) {
            w.to = (to, 0);
        }
        let starts = w.open == 0.;
        let stays = passing || paid && ready && !(near && hush) && w.to.0 == ahead.unwrap_or(usize::MAX);
        w.open = (w.open + if stays { DT / OPENS } else { -DT / SHUTS }).clamp(0., 1.);
        if starts && stays && !passing {
            let (to, _) = w.to;
            crate::station::build_ahead(job.run.place_in(to));
        }
    }
    /// The way through from where the ship is now.
    pub(crate) fn way_through(&self) -> Pass {
        let to = self.ship_at() - self.wormhole_at();
        let far = depth(to.length());
        let time = (2. * far / PULL).sqrt();
        let rest = depth(2. * half() * block() * 0.05 * REST);
        let from = to.normalize_or(frame().1[2]);
        // Whatever it does sideways ends soon, since the ring is not far.
        let v = if self.slot == 0 { self.flight.velocity } else { self.vessel(0).map_or(Vec3::ZERO, |o| o.flight.velocity) };
        let along = v.dot(from);
        let drift = from * along.clamp(-20., 4.) + (v - from * along).clamp_length_max(4.);
        Pass { from, far, time, rest, slow: rest * time / far, drift }
    }
    /// Put the ship where it is `l` from the middle of the throat.
    pub(crate) fn place_in_wormhole(&mut self, side: Vec3, l: f32, turn: Quat) {
        let at = self.wormhole_at();
        self.place_ship(at + side * radius(l), turn);
    }
    pub(crate) fn go_in(&mut self, pass: &Pass, t: f32, turn: Quat) {
        self.place_in_wormhole(pass.side(t), pass.inward(t), turn);
    }
    pub(crate) fn come_out(&mut self, pass: &Pass, t: f32, turn: Quat) {
        self.place_in_wormhole(frame().1[2], pass.outward(t), turn);
    }
    /// The ship points the other way as seen from the station there.
    pub(crate) fn turned_through(turn: Quat) -> Quat {
        let up = frame().1[1];
        (Quat::from_axis_angle(up, std::f32::consts::PI) * turn).normalize()
    }
    /// How far the ship is from the middle of the throat, and on which side of it, while it
    /// goes through or is about to. In there places do not say enough.
    pub fn in_wormhole(&self) -> Option<(f32, Vec3)> {
        use crate::station::Leg;
        let t = self.trip()?;
        let p = t.pass.as_ref()?;
        match t.leg {
            Leg::Burn => Some((p.inward(t.t), p.side(t.t))),
            Leg::Brake => Some((p.outward(t.t), frame().1[2])),
            _ => None,
        }
        .filter(|w| w.0 < sizes().2 + AROUND && self.job.as_ref().is_some_and(|j| j.place == Place::Station))
    }
}
/// Whether there is a ring at this place, so that nobody looks at its blocks for nothing.
pub(crate) fn near(q: Vec3, r: f32) -> bool {
    let d = q - DIM.as_vec3() * 0.5;
    d.z.abs() < RIM.1 * half() + 80. + r && d.truncate().length() < half() + r && d.truncate().length() > EDGE * half() - r && IVec3::ZERO.as_vec3().cmple(q + r).all()
}
