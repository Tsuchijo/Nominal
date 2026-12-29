//! Who the doors of a ship open for. A locked door knows its own crew, opens for
//! them and shuts behind them. Anybody else has to break it, cut its power, or
//! take the doors over at the sensor station.
use crate::{
    body::FOE,
    sim::{Sim, DT},
};
use glam::{IVec3, Vec3};
/// Seconds that a locked door stays open with nobody near, and how near that is.
const SHUT: f32 = 4.;
const NEAR: f32 = 64.;
/// Whose orders the doors take.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Side {
    #[default]
    Players,
    Hostile,
}
impl Sim {
    /// The side of whoever is in front.
    pub fn side(&self) -> Side {
        if self.id < FOE {
            Side::Players
        } else {
            Side::Hostile
        }
    }
    /// Whether the doors of this ship know whoever is in front.
    pub fn known(&self) -> bool {
        self.keys == self.side()
    }
    /// The rooms on both sides of a door.
    pub fn beside(&self, hatch: usize) -> Vec<usize> {
        let h = &self.hatches[hatch];
        let (c, d) = (h.center.as_vec3() + 0.5, IVec3::AXES[h.axis].as_vec3());
        let pods = [-16., 16.].map(|k: f32| self.ship.tile_pod(c + d * k));
        pods.into_iter().flatten().collect()
    }
    /// Whether orders along the trunk get to a door.
    pub(crate) fn wired(&self, hatch: usize) -> bool {
        let mut near = self.beside(hatch).into_iter();
        near.any(|p| self.ship.pods[p].connected)
    }
    /// Whether its lock has power, from the room on either side.
    fn energized(&self, hatch: usize) -> bool {
        let on = self.ship.supply && !self.ship.tripped;
        self.beside(hatch).into_iter().any(|p| {
            let p = &self.ship.pods[p];
            on && p.connected || p.pack && p.charge > 0.
        })
    }
    /// Whether a door is locked and its lock still holds.
    pub fn bolted(&self, hatch: usize) -> bool {
        let h = &self.hatches[hatch];
        h.locked && !h.dead && self.energized(hatch) && !h.broken(&self.hull)
    }
    /// Whether a door does not open for whoever is in front.
    pub fn barred(&self, hatch: usize) -> bool {
        !self.known() && !self.guest && self.bolted(hatch)
    }
    /// Lock every door and give the keys to one side.
    pub(crate) fn lock_up(&mut self, side: Side) {
        self.keys = side;
        for h in self.hatches.iter_mut().filter(|h| !h.dead) {
            (h.locked, h.closing) = (true, true);
        }
    }
    /// Locked doors shut by themselves, and the strip on each shows its lock.
    pub(crate) fn step_doors(&mut self, crowd: &[Vec3]) {
        // Drones have to find the way back open.
        let bays: Vec<usize> = (0..self.hatches.len())
            .filter(|h| {
                let mut near = self.beside(*h).into_iter();
                near.any(|p| self.ship.pods[p].mount.cradle.is_some())
            })
            .collect();
        for i in 0..self.hatches.len() {
            let lit = self.hatches[i].locked && self.energized(i);
            let h = &mut self.hatches[i];
            h.show(lit, &mut self.hull, &mut self.blueprint);
            let c = h.center.as_vec3() + 0.5;
            let near = crowd.iter().any(|p| p.distance(c) < NEAR);
            let joined = self.cabin.as_ref().and_then(|c| c.bridge);
            let near = near || joined.is_some_and(|b| b.0 == i);
            if !lit || h.closing || near || h.outer && bays.contains(&i) {
                h.idle = 0.;
                continue;
            }
            h.idle += DT;
            if h.idle > SHUT && self.bolted(i) {
                self.hatches[i].closing = true;
            }
        }
    }
}
