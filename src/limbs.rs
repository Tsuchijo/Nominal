//! Arms and legs that were blown off. They tumble about the ship they came off on, like
//! any loose thing, until they have been there for long enough.
use crate::{
    body::{Frame, Part, HIPS},
    figure,
    flight::Motion,
    sim::{Sim, DT},
};
use glam::{Quat, Vec3};
/// Most of them on one ship, and seconds until one is gone.
const MOST: usize = 10;
const LASTS: f32 = 300.;
/// Half the size of the box that walls stop.
const HALF: f32 = 1.8;
/// Seconds between drops.
const DRIP: f32 = 0.09;
#[derive(Clone, Debug)]
pub struct Limb {
    /// Whose it was.
    pub who: usize,
    pub part: Part,
    pub made: crate::body::Make,
    pub suited: bool,
    /// The middle of it, in cells, with the end it came off at along +Y.
    pub pos: Vec3,
    pub velocity: Vec3,
    pub rotation: Quat,
    pub spin: Vec3,
    pub age: f32,
}
/// Where an arm or a leg ends when the rest of it is gone, and the way out of there.
fn stump(f: &Frame, part: Part) -> (Vec3, Vec3) {
    let side = if matches!(part, Part::LeftArm | Part::LeftLeg) { -1. } else { 1. };
    let (from, turn) = match part {
        Part::LeftArm | Part::RightArm => {
            let s = figure::SHOULDER;
            (f.eye + f.trunk * Vec3::new((s.x + 0.6) * side, s.y - 5., s.z), f.trunk)
        }
        _ => (f.hips() + f.legs * Vec3::new(1.8 * side, -4.5, 0.), f.legs),
    };
    (from, turn * Vec3::NEG_Y)
}
impl Sim {
    /// Whether somebody no longer has that part.
    pub fn lacks(&self, who: usize, part: Part) -> bool {
        let mut all = self.mate.as_deref().into_iter().chain(self.foes.iter().map(|f| &f.person));
        match who == self.id {
            true => self.crew.health.gone(part),
            false => all.find(|m| m.id == who).is_some_and(|m| m.crew.health.gone(part)),
        }
    }
    /// An arm or a leg of somebody comes off and flies away. Of a head or torso only blood is
    /// left.
    pub(crate) fn sever(&mut self, who: usize, part: Part) {
        let mut all = self.mate.as_deref().into_iter().chain(self.foes.iter().map(|f| &f.person));
        let (slot, frame, velocity, suited, made) = match who == self.id {
            true => {
                let f = Frame::new(self.pos, self.head, self.crew.posture);
                (self.slot, f, self.velocity, self.crew.suited, self.crew.health.made[part as usize])
            }
            false => {
                let Some(m) = all.find(|m| m.id == who) else { return };
                (m.slot, Frame::new(m.pos, m.head, m.crew.posture), m.velocity, m.crew.suited, m.crew.health.made[part as usize])
            }
        };
        drop(all);
        if !part.limb() {
            let (at, up) = (frame.middle(part), frame.trunk * Vec3::Y);
            let bleed = |s: &mut Self| s.burst_here("wound", "LIMB", at, up, 1.);
            return match slot == self.slot {
                true => bleed(self),
                false => self.aboard(slot, bleed),
            };
        }
        let (at, way) = stump(&frame, part);
        // Not the same way for everybody, but the same on both computers.
        let roll = |k: u32| crate::torpedo::noise(self.timer.to_bits() ^ (who as u32 * 31 + part as u32 * 7 + k)) * 2. - 1.;
        let side = frame.trunk * Vec3::X * if matches!(part, Part::LeftArm | Part::LeftLeg) { -1. } else { 1. };
        let limb = Limb {
            who,
            part,
            made,
            suited,
            pos: at + way * 3.,
            velocity: velocity + side * (26. + 10. * roll(1)) + way * 8. + frame.trunk * Vec3::new(0., 14. * roll(2), 16. * roll(3)),
            rotation: Quat::from_rotation_arc(Vec3::NEG_Y, way),
            spin: Vec3::new(roll(4), roll(5), roll(6)) * 5.,
            age: 0.,
        };
        if slot == self.slot && made == crate::body::Make::Own {
            self.burst_here("wound", "LIMB", at, side, 1.);
        }
        let other = slot != self.slot;
        let limbs = match other {
            false => Some(&mut self.limbs),
            true => self.others_mut().find(|v| v.slot == slot).map(|o| &mut o.limbs),
        };
        if let Some(all) = limbs {
            if all.len() >= MOST {
                all.remove(0);
            }
            all.push(limb);
        }
    }
    /// Blood out of every open stump of whoever is in front.
    pub(crate) fn drip(&mut self) {
        if (self.timer / DRIP).floor() == ((self.timer - DT) / DRIP).floor() {
            return;
        }
        let f = Frame::new(self.pos, self.head, self.crew.posture);
        for part in crate::body::PARTS {
            if self.crew.health.gushing(part) {
                let (at, way) = stump(&f, part);
                self.burst_here("wound", "DRIP", at, way, 1.);
            }
        }
    }
    pub(crate) fn step_limbs(&mut self, ship: &Motion) {
        if self.limbs.is_empty() {
            return;
        }
        let mut all = std::mem::take(&mut self.limbs);
        let pivot = self.flight.pivot;
        for l in &mut all {
            l.age += DT;
            if self.ship.tile_pod(l.pos).is_some() {
                l.velocity *= 1. - 0.1 * DT;
            }
            l.spin = ship.turn() * l.spin;
            l.rotation = (Quat::from_scaled_axis(l.spin * DT) * ship.turn() * l.rotation).normalize();
            let mut travel;
            (travel, l.velocity) = ship.carry(l.pos - pivot, l.velocity, DT);
            let n = (travel.abs().max_element() / 0.9).ceil().clamp(1., 40.);
            for _ in 0..n as usize {
                for axis in 0..3 {
                    let step = travel[axis] / n;
                    let mut p = l.pos;
                    p[axis] += step;
                    if step != 0. && crate::items::bump(&self.hull, p, HALF, axis, step > 0.) {
                        let hit = l.velocity[axis].abs();
                        l.velocity[axis] *= -0.3;
                        travel[axis] = 0.;
                        l.velocity -= l.velocity.clamp_length_max(hit * 0.3);
                        l.spin *= 0.7;
                    } else {
                        l.pos = p;
                    }
                }
            }
        }
        all.retain(|l| l.age < LASTS && l.pos.distance(pivot) < 3000.);
        self.limbs = all;
    }
}
/// How far down the hips are, for those who look for the legs of somebody.
pub const LEGLESS: f32 = HIPS + 4.;
