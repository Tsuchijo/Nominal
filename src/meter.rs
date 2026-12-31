//! What each kind of equipment has drawn lately, for the graph on the reactor screen.
use crate::{
    ship::{Device, Ship},
    sim::DT,
};
use std::collections::VecDeque;
/// Equipment that shares a color, in the order it is stacked in.
pub const KINDS: [&str; 8] = ["DRIVE", "WEAPONS", "THRUSTERS", "LIGHTS", "LIFE", "COOLING", "TOOLS", "GUIDANCE"];
/// Seconds that the graph goes back, with a column for each.
pub const SPAN: usize = 60;
/// Megawatts of every kind.
pub type Draw = [f32; KINDS.len()];
#[derive(Default)]
pub struct Meter {
    /// The screen shows the graph instead of the circuits.
    pub graph: bool,
    /// Averages over one second each, the latest last.
    pub past: VecDeque<Draw>,
    sum: Draw,
    ticks: u32,
}
impl Device {
    /// Its place in KINDS.
    pub fn kind(self) -> usize {
        match self {
            Device::Propulsion | Device::Boost => 0,
            Device::Rail | Device::Chain | Device::Beam | Device::Pulse => 1,
            Device::Cannon | Device::Tube | Device::PointDefense => 1,
            Device::Rcs => 2,
            Device::Light(_) | Device::Floodlight => 3,
            Device::LifeSupport | Device::Medbay => 4,
            Device::Radiator | Device::Evaporator => 5,
            Device::Arm | Device::Crafter | Device::Drones | Device::Bots => 6,
            Device::Guidance => 7,
        }
    }
}
impl Ship {
    /// What is drawn right now, without what is switched off or gets nothing.
    pub fn drawn(&self) -> Draw {
        let mut all = Draw::default();
        for c in self.circuits.iter().filter(|c| c.live) {
            all[c.device.kind()] += c.mw;
        }
        all
    }
    /// One tick, after the load is known.
    pub(crate) fn step_meter(&mut self) {
        let now = self.drawn();
        let m = &mut self.meter;
        for (sum, mw) in m.sum.iter_mut().zip(now) {
            *sum += mw;
        }
        m.ticks += 1;
        if m.ticks as f32 * DT < 1. {
            return;
        }
        let mean = m.sum.map(|v| v / m.ticks as f32);
        m.past.push_back(mean);
        if m.past.len() > SPAN {
            m.past.pop_front();
        }
        (m.sum, m.ticks) = Default::default();
    }
}
