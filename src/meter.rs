//! What each kind of equipment has drawn lately, for the graph on the reactor screen, and
//! how fast fuel burns, for the screen at the engine.
use crate::{
    modules::{Stat, System},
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
/// What burns fuel, each with its place in KINDS for the color.
pub const BURNERS: [(&str, usize); 4] = [("ENGINES", 0), ("THRUSTERS", 2), ("EVAPORATOR", 5), ("LIFE SUPP", 4)];
/// Seconds over which the burn rate settles, so that it can be read.
const SETTLE: f32 = 0.5;
fn burner(system: System) -> usize {
    match system {
        System::Engine => 0,
        System::Rcs => 1,
        System::Evaporator => 2,
        _ => 3,
    }
}
/// Columns of the tabs along the foot of the screen: the graph, and then every panel.
pub fn tabs(panels: usize) -> Vec<std::ops::Range<usize>> {
    let wide = (24 / panels.max(1)).clamp(2, 12);
    let panel = |k: usize| 8 + k * wide..8 + (k + 1) * wide;
    std::iter::once(0..8).chain((0..panels).map(panel)).collect()
}
#[derive(Default)]
pub struct Meter {
    /// What the screens of all reactors show: the graph, or the panel with this number,
    /// from 1.
    pub page: usize,
    /// Averages over one second each, the latest last.
    pub past: VecDeque<Draw>,
    sum: Draw,
    ticks: u32,
    /// Kilograms a second for each of BURNERS.
    pub burn: [f32; BURNERS.len()],
    /// Tonnes since the last tick.
    sips: [f32; BURNERS.len()],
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
            Device::Arm | Device::Crafter | Device::Refinery | Device::Drones | Device::Bots => 6,
            Device::Guidance => 7,
        }
    }
}
impl Ship {
    /// Whether the graph is up. The classic look has switches where it goes.
    pub fn graphed(&self) -> bool {
        crate::crt::on() && self.meter.page == 0
    }
    /// What is drawn right now, without what is switched off or gets nothing.
    pub fn drawn(&self) -> Draw {
        let mut all = Draw::default();
        for c in self.circuits.iter().filter(|c| c.live) {
            all[c.device.kind()] += c.mw;
        }
        all
    }
    /// Fuel that pod `i` took.
    pub(crate) fn sip(&mut self, i: usize, tonnes: f32) {
        self.meter.sips[burner(self.pods[i].system)] += tonnes;
    }
    /// The most that each of BURNERS takes, in kilograms a second. Life support has no limit
    /// of its own.
    pub fn full_burn(&self) -> [f32; BURNERS.len()] {
        let mut all = [0.; BURNERS.len()];
        for p in self.pods.iter().filter(|p| p.connected) {
            let boost = p.system == System::Engine && self.live_at(Device::Boost, p.spec.id);
            all[burner(p.system)] += p.stats.get(Stat::Burn) * if boost { crate::systems::BOOST } else { 1. };
        }
        all
    }
    /// One tick, after the load is known.
    pub(crate) fn step_meter(&mut self) {
        let now = self.drawn();
        let m = &mut self.meter;
        for (burn, sip) in m.burn.iter_mut().zip(std::mem::take(&mut m.sips)) {
            *burn += (sip * 1000. / DT - *burn) * DT / SETTLE;
        }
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
