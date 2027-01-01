//! What the load on the trunk does to the cabin lights. They dim while a gun draws
//! its power, and flicker when the ship runs close to all it can deliver.
use crate::{
    ship::{Device, Ship},
    sim::DT,
};
/// How much of the light goes when a gun takes as much as the reactors make.
const SAG: f32 = 0.7;
/// Seconds a battery has to last to count in full. The lights give this much
/// warning before one runs out.
const RESERVE: f32 = 5.;
/// Seconds for most of a change in brightness, on the way down and back up.
const DROP: f32 = 0.04;
const RISE: f32 = 0.25;
/// How sharply the flicker sets in. Below 95 % there is next to none.
const SHARP: i32 = 70;
/// Longest time between flickers at the limit, in seconds. No more than three a
/// second, since faster flashing can cause seizures.
const BEAT: f32 = 1. / 3.;
/// Chance of a flicker in each beat, for a load as a share of the limit.
pub fn chance(strain: f32) -> f32 {
    let c = strain.clamp(0., 1.).powi(SHARP);
    if c < 1e-3 {
        0.
    } else {
        c
    }
}
/// Brightness at a time, from flicker alone.
pub fn flicker(strain: f32, time: f32) -> f32 {
    let beat = (time / BEAT).floor();
    let roll = |salt: u32| {
        let mut h = (beat as i64 as u32)
            .wrapping_add(salt.wrapping_mul(0x5bd1_e995))
            .wrapping_mul(0x9e37_79b1);
        h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
        h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
        (h ^ (h >> 16)) as f32 / u32::MAX as f32
    };
    // Each one is a dip of its own length and depth.
    let long = 0.05 + 0.1 * roll(7);
    if time - beat * BEAT > long || roll(1) >= chance(strain) {
        return 1.;
    }
    0.15 + 0.45 * roll(3)
}
impl Ship {
    /// Most the trunk can keep up for a few seconds, batteries included. The breaker
    /// trips above it, or once the batteries are down.
    pub fn limit(&self) -> f32 {
        if !self.supply || self.tripped {
            return 0.;
        }
        let packs = self.pods.iter().filter(|p| p.connected && p.pack);
        let spare = packs.map(|p| p.spec.discharge.min(p.charge / RESERVE));
        self.capacity + spare.sum::<f32>()
    }
    /// Load as a share of the limit.
    pub fn strain(&self) -> f32 {
        let limit = self.limit();
        if limit > 0. {
            self.load / limit
        } else {
            0.
        }
    }
    /// One tick of the lights, after the load is known.
    pub(crate) fn step_lights(&mut self) {
        let most = match self.supply && !self.tripped {
            true => self.capacity,
            false => 0.,
        };
        let on = |id: u16| self.pods.iter().any(|p| p.spec.id == id && p.connected);
        let guns = self.circuits.iter().filter(|c| {
            matches!(
                c.device,
                Device::Rail | Device::Beam | Device::Pulse | Device::Crafter | Device::Refinery
            )
                && c.live
                && c.mw > 0.
                && on(c.pod)
        });
        let share = if most > 0. {
            (guns.map(|c| c.mw).sum::<f32>() / most).min(1.)
        } else {
            0.
        };
        let time = if share > self.sag { DROP } else { RISE };
        self.sag += (share - self.sag) * (DT / time).min(1.);
        if self.sag < 1e-3 {
            self.sag = 0.;
        }
    }
    /// Brightness of the cabin lights on the trunk. In steps, because each change
    /// restarts the image.
    pub fn brightness(&self, time: f32) -> f32 {
        let level = (1. - SAG * self.sag) * flicker(self.strain(), time);
        (level * 20.).round() / 20.
    }
}
