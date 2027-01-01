//! Emergency lights, one in every tile that people can enter, the loudspeakers beside them,
//! and the power ports
//! that can be put on inner walls. The lights run on cells of their own, so they work in a dead
//! ship until they are shot away.
use crate::{
    life::{Supply, LOW},
    modules::System,
    sim::{Mode, Sim},
};
use glam::{IVec3, Vec3};
/// Material of the lights.
pub const LAMP: u8 = 12;
/// And of the loudspeakers.
pub const GRILLE: u8 = 4;
/// Arm's length to a port, in cells.
const REACH: f32 = 60.;
impl Sim {
    /// Which pods have something wrong with them. Fire, a tripped breaker and the
    /// loss of life support concern everyone, and thin air only that room.
    pub fn alerts(&self) -> Vec<bool> {
        let ship = &self.ship;
        if self.derelict {
            return vec![false; ship.pods.len()];
        }
        let all = self.alarm().is_some() || ship.tripped || !self.fires.is_empty();
        let mut on = vec![all; ship.pods.len()];
        for v in self.valves() {
            let thin = v.air < LOW && v.supply != Supply::Pumped;
            on[v.pod] |= thin || matches!(v.supply, Supply::Leaking | Supply::Vented);
        }
        on
    }
    /// Tiles whose emergency light is lit right now. They flash once a second.
    pub fn flashing(&self) -> Vec<usize> {
        if self.timer.rem_euclid(1.) >= 0.5 {
            return Vec::new();
        }
        let on = self.alerts();
        let lit = |(tile, cell): &(usize, IVec3)| {
            let pod = self.ship.tiles[*tile] as usize;
            on.get(pod) == Some(&true) && self.hull.get(*cell) == LAMP
        };
        let all = self.ship.beacons.iter().filter(|b| lit(b));
        all.map(|b| b.0).collect()
    }
    /// Loudspeakers of the ship in front that still work, in its cells. They have the same
    /// cells as the lights, so they go on without power.
    pub fn speakers(&self) -> impl Iterator<Item = Vec3> + '_ {
        let whole = |s: &&(IVec3, u8)| !self.derelict && self.hull.get(s.0) == s.1;
        self.ship.speakers.iter().filter(whole).map(|s| s.0.as_vec3() + 0.5)
    }
    /// Power port under the crosshair, within reach.
    pub fn aimed_socket(&self) -> Option<usize> {
        let hit = self.hull.pick(self.pos, self.basis()[0])?;
        if self.mode != Mode::Suit || self.pos.distance(hit) > REACH {
            return None;
        }
        self.ship.pods.iter().position(|p| {
            let on = |(a, b): (IVec3, IVec3)| {
                hit.cmpge(a.as_vec3() - 0.5).all() && hit.cmple(b.as_vec3() + 1.5).all()
            };
            p.system == System::Socket && p.terminal && p.bounds.is_some_and(on)
        })
    }
    /// Whether something plugged into a port would run, off the trunk or the
    /// battery of its room.
    pub fn socket_live(&self, port: usize) -> bool {
        let (ship, p) = (&self.ship, &self.ship.pods[port]);
        let main = ship.supply && !ship.tripped && p.connected;
        let pack = p.host.map(|h| &ship.pods[h]);
        p.terminal && p.wired && (main || pack.is_some_and(|h| h.pack && h.charge > 0.))
    }
}
