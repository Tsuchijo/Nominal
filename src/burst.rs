//! What there is to see where something is fired, hits or blows up. The rules only say
//! what it was and where. effects.toml says what that looks like, and the window makes it
//! up from there, so nothing here changes anything in the game.
//!
//! The name of an effect is what happened and what did it, such as "muzzle" and
//! "CHAIN_GUN". Something that has no effect of its own gets that of what happened.
use crate::sim::Sim;
use glam::Vec3;
use std::collections::VecDeque;
#[derive(Clone, Copy, Debug)]
pub struct Burst {
    pub what: &'static str,
    /// The module it is from, or what sort of thing it is. May be empty.
    pub by: &'static str,
    /// In space, in metres, and the way that sparks go from there.
    pub at: Vec3,
    pub dir: Vec3,
    /// How fast the place itself moves.
    pub drift: Vec3,
    pub size: f32,
    /// Sim::timer when it happened, and a number that only goes up.
    pub time: f32,
    pub number: u32,
}
/// The last few. The window has long seen those before.
const KEPT: usize = 256;
#[derive(Default)]
pub struct Bursts {
    pub all: VecDeque<Burst>,
    count: u32,
}
impl Sim {
    /// Something to see at a place in space.
    pub(crate) fn burst(&mut self, what: &'static str, by: &'static str, at: Vec3, dir: Vec3, drift: Vec3, size: f32) {
        let b = &mut self.ordnance.bursts;
        b.count = b.count.wrapping_add(1);
        if b.all.len() == KEPT {
            b.all.pop_front();
        }
        b.all.push_back(Burst { what, by, at, dir, drift, size, time: self.timer, number: b.count });
    }
    /// The same on this ship, at a cell of it.
    pub(crate) fn burst_here(&mut self, what: &'static str, by: &'static str, cell: Vec3, dir: Vec3, size: f32) {
        let at = self.global(cell);
        self.burst(what, by, at, self.flight.attitude * dir, self.drift(at), size);
    }
    /// At the end of a barrel.
    pub(crate) fn muzzle_burst(&mut self, k: usize, at: Vec3, dir: Vec3) {
        let by = self.gun_id(k);
        self.burst("muzzle", by, at, dir, self.drift(at), 1.);
    }
    /// The module that a gun is.
    pub(crate) fn gun_id(&self, k: usize) -> &'static str {
        let g = &self.guns[k];
        let name = self.ship.pods.get(g.pod).map_or("", |p| p.spec.name);
        let fits = || crate::modules::catalog().specs.iter().filter(|s| s.system == g.kind && s.mount.is_some() == g.outside);
        fits().find(|s| s.name == name).or_else(|| fits().next()).map_or("", |s| s.id)
    }
}
