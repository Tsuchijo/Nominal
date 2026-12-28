//! The crafter in a hangar turns metal into something of use: energy plugs out of
//! radioactives, sealing foam out of aluminum, hull plates out of iron, ship
//! fuel out of ice, and railgun slugs out of tungsten, which takes a great deal of power. The metal that goes in decides what comes out.
use crate::{
    asteroid::{Metals, ALUMINUM, ICE, IRON, KINDS, RADIOACTIVE, TUNGSTEN},
    items::Item,
    modules::{self, Stat, System},
    press::Tray,
    ship::{Device, Pod},
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Vec3};
const REACH: f32 = 60.;
/// One thing that it makes.
pub struct Recipe {
    /// The metal for it, and the tonnes for one piece.
    pub ore: usize,
    pub need: f32,
    /// The most tonnes it holds.
    pub most: f32,
    /// Seconds for one piece, and the share of its full power that takes.
    pub time: f32,
    pub effort: f32,
    /// Ship fuel is no item. It runs into the tanks.
    pub item: Option<&'static str>,
    pub name: &'static str,
}
/// The first one that there is enough metal for is next. They go from the least power
/// to the most, so a ship that is short of it can always make plugs.
pub const RECIPES: [Recipe; 5] = [
    Recipe {
        ore: RADIOACTIVE,
        need: 0.25,
        most: 2.,
        time: 10.,
        effort: 0.15,
        item: Some("ENERGY_PLUG"),
        name: "ENERGY PLUG",
    },
    // These are as heavy as what comes out. The powder in the foam that keeps it from
    // burning is made of aluminum. The silicone around it is not worth counting.
    Recipe {
        ore: ALUMINUM,
        need: 0.06,
        most: 2.,
        time: 5.,
        effort: 0.2,
        item: Some("FOAM"),
        name: "FOAM CANISTER",
    },
    Recipe {
        ore: IRON,
        need: 0.2,
        most: 3.,
        time: 6.,
        effort: 0.3,
        item: Some("PLATES"),
        name: "HULL PLATES",
    },
    // Water split into hydrogen and oxygen, so all of it burns.
    Recipe {
        ore: ICE,
        need: 0.25,
        most: 3.,
        time: 5.,
        effort: 0.6,
        item: None,
        name: "SHIP FUEL",
    },
    Recipe {
        ore: TUNGSTEN,
        need: 0.6,
        most: 3.,
        time: 20.,
        effort: 1.,
        item: Some("SLUGS"),
        name: "SLUG CASE",
    },
];
/// What is in the crafter for one recipe: tonnes of metal, and seconds spent on the
/// next piece.
#[derive(Clone, Copy, Default, Debug)]
pub struct Vat {
    pub held: f32,
    pub work: f32,
}
/// How the crafter is doing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    Empty,
    NoPower,
    /// Its tray has to be cleared, or the tanks are full.
    Full,
    /// Seconds left for this piece.
    Busy(f32),
}
/// All of the metal in it.
pub(crate) fn held(vats: &[Vat; RECIPES.len()]) -> Metals {
    let mut m = [0.; KINDS];
    for (r, v) in RECIPES.iter().zip(vats) {
        m[r.ore] += v.held;
    }
    m
}
impl Sim {
    /// The crafter under the crosshair, within reach.
    pub fn aimed_crafter(&self) -> Option<usize> {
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
        let on = |p: &Pod| p.system == System::Crafter && p.terminal && p.bounds.is_some_and(on);
        self.ship.pods.iter().position(on)
    }
    /// The first crafter that is whole and on the trunk.
    fn crafter(&self) -> Option<usize> {
        let on = |p: &Pod| p.system == System::Crafter && p.connected && p.running();
        self.ship.pods.iter().position(on)
    }
    /// The recipe it is on. What there is no room for is passed over, if there is
    /// anything else.
    pub fn job(&self) -> Option<usize> {
        // The last crumbs of several small cubes count as well.
        let enough = |k: &usize| self.press.vats[*k].held >= RECIPES[*k].need - 1e-4;
        let mut all = (0..RECIPES.len()).filter(enough);
        let first = all.clone().next();
        all.find(|k| self.room_for(*k)).or(first)
    }
    /// Whether there is somewhere to put the next piece.
    fn room_for(&self, k: usize) -> bool {
        match RECIPES[k].item {
            Some(_) => self.free_tray(Tray::Made).is_some(),
            None => self.ship.tankage() - self.ship.fuel() >= RECIPES[k].need,
        }
    }
    pub fn craft_state(&self) -> State {
        let Some(k) = self.job() else {
            return State::Empty;
        };
        let (r, v) = (&RECIPES[k], &self.press.vats[k]);
        let live = |p: usize| {
            self.ship
                .live_at(Device::Crafter, self.ship.pods[p].spec.id)
        };
        if !self.crafter().is_some_and(live) {
            State::NoPower
        } else if !self.room_for(k) {
            State::Full
        } else {
            State::Busy(r.time - v.work)
        }
    }
    /// Which recipe the thing in hand is for, if the crafter is ahead and has room.
    pub(crate) fn crafter_wants(&self, item: &Item) -> Option<usize> {
        self.aimed_crafter()?;
        let metals = &item.worth.as_ref()?.metals;
        let mut all = RECIPES.iter().zip(&self.press.vats);
        all.position(|(r, v)| metals[r.ore] > 0. && v.held + metals[r.ore] <= r.most + 1e-3)
    }
    pub(crate) fn feed(&mut self, i: usize, k: usize) {
        let item = self.remove_item(i);
        let (r, v) = (&RECIPES[k], &mut self.press.vats[k]);
        v.held += item.worth.map_or(0., |w| w.metals[r.ore]);
        let held = v.held;
        let n = (held / r.need + 1e-3) as u32;
        self.notify(match n {
            _ if r.item.is_none() => format!("{:.1} T OF ICE IN THE CRAFTER", held),
            0 => format!("NOT ENOUGH FOR ONE {} YET", r.name),
            _ => format!("{}   /   {n} ON THE WAY", r.name),
        });
    }
    /// One tick of the crafter.
    pub(crate) fn step_craft(&mut self) {
        let (state, at) = (self.craft_state(), self.crafter());
        // It only draws power while it is at work.
        let job = self.job().filter(|_| state != State::Full);
        for i in 0..self.ship.pods.len() {
            let p = &self.ship.pods[i];
            if p.system == System::Crafter {
                let effort = job
                    .filter(|_| at == Some(i))
                    .map_or(0., |k| RECIPES[k].effort);
                let (id, mw) = (p.spec.id, effort * p.stats.get(Stat::Draw));
                self.ship.set_load(Device::Crafter, id, mw);
            }
        }
        if !matches!(state, State::Busy(_)) {
            return;
        }
        let Some(k) = self.job() else {
            return;
        };
        let r = &RECIPES[k];
        let v = &mut self.press.vats[k];
        v.work = (v.work + DT).min(r.time);
        if v.work < r.time {
            return;
        }
        match r.item {
            None if !self.ship.pour(r.need) => return,
            None => {}
            Some(id) => {
                let (tray, kind) = (self.free_tray(Tray::Made), modules::item(id));
                let (Some((pile, i)), Some(kind)) = (tray, kind) else {
                    return;
                };
                self.place_item(pile, i, Item::new(kind, Vec3::ZERO));
                self.announce(format!("{} READY", r.name));
            }
        }
        let v = &mut self.press.vats[k];
        v.held = (v.held - r.need).max(0.);
        v.work = 0.;
    }
}
