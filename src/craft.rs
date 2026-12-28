//! Machines in a hangar that turn metal into something of use. The refinery makes
//! energy plugs out of radioactives, and the crafter rolls railgun slugs out of
//! tungsten, which takes a great deal of power.
use crate::{
    asteroid::{Metals, KINDS, RADIOACTIVE, TUNGSTEN},
    items::Item,
    modules::{self, Stat, System},
    press::Tray,
    ship::{Device, Pod},
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Vec3};
const REACH: f32 = 60.;
/// What a machine does.
pub struct Recipe {
    pub system: System,
    /// The metal it takes, the cubes that come in, and the tonnes for one piece.
    pub ore: usize,
    pub cubes: &'static str,
    pub need: f32,
    /// The most tonnes it holds.
    pub most: f32,
    /// Seconds for one piece, which item that is, and its tray.
    pub time: f32,
    pub item: &'static str,
    pub name: &'static str,
    pub tray: Tray,
}
pub const RECIPES: [Recipe; 2] = [
    Recipe {
        system: System::Refinery,
        ore: RADIOACTIVE,
        cubes: "RADIOACTIVE CUBES",
        need: 0.25,
        most: 2.,
        time: 10.,
        item: "ENERGY_PLUG",
        name: "ENERGY PLUG",
        tray: Tray::Plugs,
    },
    // As heavy as the case that comes out.
    Recipe {
        system: System::Crafter,
        ore: TUNGSTEN,
        cubes: "TUNGSTEN CUBES",
        need: 0.6,
        most: 3.,
        time: 20.,
        item: "SLUGS",
        name: "SLUG CASE",
        tray: Tray::Slugs,
    },
];
/// What is in a machine: tonnes of its metal, and seconds spent on the next piece.
#[derive(Clone, Copy, Default, Debug)]
pub struct Vat {
    pub held: f32,
    pub work: f32,
}
/// How a machine is doing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Empty,
    NoPower,
    /// Its tray has to be cleared.
    Full,
    /// Seconds left for this piece.
    Busy(f32),
}
/// Metal in all of the machines together.
pub(crate) fn held(vats: &[Vat; RECIPES.len()]) -> Metals {
    let mut m = [0.; KINDS];
    for (r, v) in RECIPES.iter().zip(vats) {
        m[r.ore] += v.held;
    }
    m
}
impl Sim {
    /// The machine under the crosshair, within reach: its recipe and its pod.
    pub fn aimed_machine(&self) -> Option<(usize, usize)> {
        if self.mode != Mode::Suit {
            return None;
        }
        let hit = self.hull.pick(self.pos, self.basis()[0])?;
        if self.pos.distance(hit) > REACH {
            return None;
        }
        let on = |(a, b): (IVec3, IVec3)| {
            hit.cmpge(a.as_vec3() - 0.5).all() && hit.cmple(b.as_vec3() + 1.5).all()
        };
        self.ship.pods.iter().enumerate().find_map(|(i, p)| {
            let k = RECIPES.iter().position(|r| r.system == p.system)?;
            (p.terminal && p.bounds.is_some_and(on)).then_some((k, i))
        })
    }
    /// The first machine of this kind that is whole and on the trunk.
    fn machine(&self, k: usize) -> Option<usize> {
        let on = |p: &Pod| p.system == RECIPES[k].system && p.connected && p.running();
        self.ship.pods.iter().position(on)
    }
    fn powered(&self, pod: usize) -> bool {
        let p = &self.ship.pods[pod];
        match p.system {
            System::Crafter => self.ship.live_at(Device::Crafter, p.spec.id),
            _ => self.ship.supply && !self.ship.tripped,
        }
    }
    pub fn craft_state(&self, k: usize) -> State {
        let (r, v) = (&RECIPES[k], &self.press.vats[k]);
        // The last crumbs of several small cubes count as well.
        if v.held < r.need - 1e-4 {
            State::Empty
        } else if !self.machine(k).is_some_and(|p| self.powered(p)) {
            State::NoPower
        } else if v.work >= r.time {
            State::Full
        } else {
            State::Busy(r.time - v.work)
        }
    }
    /// Which machine ahead takes the thing in hand.
    pub(crate) fn machine_wants(&self, item: &Item) -> Option<usize> {
        let (k, _) = self.aimed_machine()?;
        let has = item.worth.as_ref()?.metals[RECIPES[k].ore];
        let room = self.press.vats[k].held + has <= RECIPES[k].most + 1e-3;
        (has > 0. && room).then_some(k)
    }
    pub(crate) fn feed(&mut self, i: usize, k: usize) {
        let item = self.remove_item(i);
        let (r, v) = (&RECIPES[k], &mut self.press.vats[k]);
        v.held += item.worth.map_or(0., |w| w.metals[r.ore]);
        let n = (v.held / r.need + 1e-3) as u32;
        self.notify(match n {
            0 => format!("NOT ENOUGH FOR ONE {} YET", r.name),
            _ => format!("{}   /   {n} ON THE WAY", r.name),
        });
    }
    /// One tick of every machine.
    pub(crate) fn step_craft(&mut self) {
        for (k, r) in RECIPES.iter().enumerate() {
            let v = self.press.vats[k];
            let busy = v.held >= r.need - 1e-4 && v.work < r.time;
            let at = self.machine(k);
            // It only draws power while it is at work.
            for i in 0..self.ship.pods.len() {
                let p = &self.ship.pods[i];
                if p.system == r.system && r.system == System::Crafter {
                    let on = busy && at == Some(i);
                    let mw = if on { p.stats.get(Stat::Draw) } else { 0. };
                    let id = p.spec.id;
                    self.ship.set_load(Device::Crafter, id, mw);
                }
            }
            if v.held < r.need - 1e-4 || !at.is_some_and(|p| self.powered(p)) {
                continue;
            }
            let v = &mut self.press.vats[k];
            v.work = (v.work + DT).min(r.time);
            if v.work < r.time {
                continue;
            }
            // It waits for room on its tray.
            let Some((pile, i)) = self.free_tray(r.tray) else {
                continue;
            };
            let Some(kind) = modules::item(r.item) else {
                continue;
            };
            let v = &mut self.press.vats[k];
            v.held = (v.held - r.need).max(0.);
            v.work = 0.;
            self.place_item(pile, i, Item::new(kind, Vec3::ZERO));
            self.announce(format!("{} READY", r.name));
        }
    }
}
