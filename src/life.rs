//! Life support. A plant makes oxygen from the ship's fuel and refills every pod
//! it can reach. A pipe runs along the ceiling of the ship from pod to pod, as
//! the copper trunk does along the floor, and passes through the frame of every
//! docked door. A valve on the plant's panel shuts off each pod.
use crate::{
    breach::Cabin,
    modules::System,
    ship::{cells, spread, Device, Pod, Ship},
    sim::{Sim, DT},
    systems::Fault,
    Volume,
};
/// Below this a pod gives a warning, in atmospheres.
pub const LOW: f32 = 0.15;
/// Valves on one page of the panel, and the row they start on.
pub const PAGE: usize = 17;
pub const TOP: usize = 5;
/// Materials of the air pipes: plain, and the band around them.
pub const PIPE: u8 = 30;
pub const BAND: u8 = 31;
/// How one pod is doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Supply {
    Good,
    Filling,
    Leaking,
    /// Little or no air.
    Fault,
    /// A plant is working, but no whole pipe leads here.
    Cut,
    /// Most of a wall is gone.
    Open,
    /// Emergency life support keeps it up.
    Backup,
    /// Airless on purpose.
    Pumped,
    /// Being emptied into space by the sensor station.
    Vented,
}
impl Supply {
    pub fn label(self) -> &'static str {
        match self {
            Supply::Good => "GOOD",
            Supply::Filling => "FILL",
            Supply::Leaking => "LEAK",
            Supply::Fault => "FAULT",
            Supply::Cut => "CUT",
            Supply::Open => "OPEN",
            Supply::Backup => "SPARE",
            Supply::Pumped => "PUMPED",
            Supply::Vented => "VENTED",
        }
    }
}
/// One line on the panel.
#[derive(Clone, Copy, Debug)]
pub struct Valve {
    pub pod: usize,
    pub open: bool,
    pub air: f32,
    pub supply: Supply,
}
impl Cabin {
    /// Follow the pipes from every plant after damage.
    pub(crate) fn check_pipes(&mut self, hull: &Volume, ship: &Ship) {
        self.hosed = vec![false; ship.pods.len()];
        let hosed = &mut self.hosed;
        self.piped = ship
            .pods
            .iter()
            .map(|plant| {
                if plant.system != System::LifeSupport {
                    return Vec::new();
                }
                let net = spread(plant.mount.air, |p| matches!(hull.get(p), PIPE | BAND));
                for (p, h) in ship.pods.iter().zip(hosed.iter_mut()) {
                    let hose = p.mount.hose.into_iter().flat_map(cells);
                    *h |= hose.into_iter().any(|c| net.contains(&c));
                }
                let joined = |p: &Pod| cells(p.mount.air).any(|c| net.contains(&c));
                ship.pods.iter().map(joined).collect()
            })
            .collect();
    }
}
/// Why a plant is not working, if it is not.
fn trouble(ship: &Ship, plant: usize) -> Option<&'static str> {
    let p = &ship.pods[plant];
    if !p.terminal {
        return Some("DAMAGED");
    }
    if p.fault == Some(Fault::Hot) {
        return Some("TOO HOT");
    }
    if !ship.live_at(Device::LifeSupport, p.spec.id) {
        let off = |c: &&crate::ship::Circuit| {
            c.device == Device::LifeSupport && c.pod == p.spec.id && !c.requested
        };
        let off = ship.circuits.iter().any(|c| off(&c));
        return Some(if off { "SWITCHED OFF" } else { "NO POWER" });
    }
    let fuel = p.fuel + if p.connected { ship.fuel() } else { 0. };
    (fuel <= 1e-6).then_some("NO FUEL")
}
impl Sim {
    /// One tick of every plant aboard.
    pub(crate) fn replenish(&mut self, cabin: &mut Cabin) {
        let plants: Vec<usize> = (0..self.ship.pods.len())
            .filter(|&i| self.ship.pods[i].system == System::LifeSupport)
            .collect();
        cabin.fed.fill(false);
        let mut down = None;
        let mut working = 0;
        for &plant in &plants {
            if let Some(why) = trouble(&self.ship, plant) {
                down = down.or(Some(why));
                continue;
            }
            working += 1;
            let mut reach = cabin.piped[plant].clone();
            // It breathes its own air whatever became of the pipes.
            reach[plant] = true;
            for (fed, r) in cabin.fed.iter_mut().zip(&reach) {
                *fed |= r;
            }
            // No use blowing air out of an open outer hatch.
            let rooms: Vec<usize> = (0..reach.len())
                .filter(|&i| reach[i] && cabin.valves[i] && !cabin.held(i) && !cabin.ajar(i).1)
                .collect();
            let gone: Vec<bool> = rooms.iter().map(|&i| cabin.open(i)).collect();
            let used = cabin.air.fill(DT, &rooms, &gone);
            if used > 0. {
                let tonnes = cabin.air.settings.weight(used);
                self.ship.drink(plant, tonnes);
            }
        }
        self.step_units(cabin);
        let alarm = down.filter(|_| working == 0);
        if alarm != cabin.alarm {
            match alarm {
                Some(why) => self.announce(format!("LIFE SUPPORT DOWN   /   {why}")),
                None => self.announce("LIFE SUPPORT BACK ONLINE"),
            }
            cabin.alarm = alarm;
        }
    }
    /// Why there is no life support, on a ship that should have it.
    pub fn alarm(&self) -> Option<&'static str> {
        self.cabin.as_ref()?.alarm
    }
    /// Every pod that holds air, in the order they were built.
    pub fn valves(&self) -> Vec<Valve> {
        let Some(c) = &self.cabin else {
            return Vec::new();
        };
        (0..c.valves.len())
            .filter(|&i| c.air.holds(i))
            .map(|pod| {
                let air = c.air.pressure(pod);
                let supply = if c.open(pod) {
                    Supply::Open
                } else if c.dump[pod] {
                    Supply::Vented
                } else if c.held(pod) {
                    Supply::Pumped
                } else if c.backup[pod] && air >= LOW && c.holes.iter().all(|h| h.pod != pod) {
                    Supply::Backup
                } else if !c.fed[pod] && c.alarm.is_none() {
                    Supply::Cut
                } else if air < LOW {
                    Supply::Fault
                } else if c.holes.iter().any(|h| h.pod == pod) {
                    Supply::Leaking
                } else if air < c.air.settings.full * 0.995 {
                    Supply::Filling
                } else {
                    Supply::Good
                };
                Valve {
                    pod,
                    open: c.valves[pod],
                    air,
                    supply,
                }
            })
            .collect()
    }
    /// Page of the panel being shown, and how many there are.
    pub fn valve_page(&self) -> (usize, usize) {
        let pages = self.valves().len().div_ceil(PAGE).max(1);
        (self.cabin.as_ref().map_or(0, |c| c.page) % pages, pages)
    }
    /// Touch a row of the panel.
    pub(crate) fn touch_valve(&mut self, row: usize) {
        let (page, pages) = self.valve_page();
        let valves = self.valves();
        let pick = row
            .checked_sub(TOP)
            .filter(|n| *n < PAGE)
            .and_then(|n| valves.get(page * PAGE + n));
        let Some(cabin) = &mut self.cabin else { return };
        if let Some(v) = pick {
            cabin.valves[v.pod] = !v.open;
            let name = self.ship.pods[v.pod].spec.name;
            let now = if v.open { "SHUT" } else { "OPEN" };
            self.notify(format!("{name} VALVE {now}"));
        } else if row >= TOP + PAGE && pages > 1 {
            cabin.page = (page + 1) % pages;
        }
    }
}
