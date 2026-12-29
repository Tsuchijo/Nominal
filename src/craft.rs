//! The crafter in a hangar turns metal and ice into something of use. Metal goes in
//! as it is, and ice melts into water. What it makes is up to the crew: empty hands
//! on the crafter switch it to the next thing on its list.
use crate::{
    asteroid::{ICE, METAL},
    items::Item,
    modules::{self, Stat, System},
    press::Tray,
    ship::{Device, Pod},
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Vec3};
const REACH: f32 = 60.;
/// The most tonnes of each that it holds.
pub const MOST: f32 = 4.;
/// One thing that it makes.
pub struct Recipe {
    /// Metal or ice, and the tonnes for one piece.
    pub ore: usize,
    pub need: f32,
    /// Seconds for one piece, and the share of its full power that takes.
    pub time: f32,
    pub effort: f32,
    /// Ship fuel is no item. It runs into the tanks.
    pub item: Option<&'static str>,
    pub name: &'static str,
}
const fn made(
    ore: usize,
    need: f32,
    time: f32,
    effort: f32,
    item: Option<&'static str>,
    name: &'static str,
) -> Recipe {
    Recipe {
        ore,
        need,
        time,
        effort,
        item,
        name,
    }
}
/// Everything weighs as much as what goes into it. Water is split into hydrogen and
/// oxygen for fuel, so all of it burns.
#[rustfmt::skip]
pub const RECIPES: [Recipe; 9] = [
    made(METAL, 0.2, 6., 0.3, Some("PLATES"), "HULL PLATES"),
    made(METAL, 0.1, 5., 0.3, Some("DOOR_SEAL"), "DOOR SEAL"),
    made(METAL, 0.6, 20., 1., Some("SLUGS"), "SLUG CASE"),
    made(METAL, 0.5, 15., 0.6, Some("SHELLS"), "SHELL CASE"),
    made(METAL, 0.4, 20., 0.6, Some("TORPEDO"), "TORPEDO CASE"),
    made(METAL, 0.4, 20., 0.6, Some("HEAVY_SHELL"), "HEAVY SHELL"),
    made(ICE, 0.25, 5., 0.6, None, "SHIP FUEL"),
    made(ICE, 0.06, 5., 0.2, Some("FOAM"), "FOAM CANISTER"),
    made(ICE, 0.01, 5., 0.2, Some("OXYGEN_PACK"), "OXYGEN PACK"),
];
/// What people call it once it is inside.
pub fn stuff(ore: usize) -> &'static str {
    if ore == ICE {
        "WATER"
    } else {
        "METAL"
    }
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
    /// What it is set to.
    pub fn recipe(&self) -> &'static Recipe {
        &RECIPES[self.press.product % RECIPES.len()]
    }
    /// Whether it holds enough for one piece of something.
    fn stocked(&self, r: &Recipe) -> bool {
        self.press.stock[r.ore] >= r.need - 1e-4
    }
    /// Whether there is somewhere to put the next piece.
    fn room_for(&self, r: &Recipe) -> bool {
        match r.item {
            Some(_) => self.free_tray(Tray::Made).is_some(),
            None => self.ship.tankage() - self.ship.fuel() >= r.need,
        }
    }
    pub fn craft_state(&self) -> State {
        let r = self.recipe();
        let live = |p: usize| {
            self.ship
                .live_at(Device::Crafter, self.ship.pods[p].spec.id)
        };
        if !self.stocked(r) {
            State::Empty
        } else if !self.crafter().is_some_and(live) {
            State::NoPower
        } else if !self.room_for(r) {
            State::Full
        } else {
            State::Busy(r.time - self.press.work)
        }
    }
    /// Empty hands on the crafter: the next thing on its list. False without one ahead.
    pub(crate) fn next_product(&mut self) -> bool {
        if self.aimed_crafter().is_none() {
            return false;
        }
        self.set_product((self.press.product + 1) % RECIPES.len());
        let r = self.recipe();
        let kilos = r.need * 1000.;
        let text = format!("{}   /   {kilos:.0} KG OF {} EACH", r.name, stuff(r.ore));
        self.notify(text);
        true
    }
    pub fn set_product(&mut self, k: usize) {
        if self.press.product != k {
            self.press.product = k;
            self.press.work = 0.;
        }
    }
    /// What the crafter ahead would take out of the thing in hand, if it has room.
    pub(crate) fn crafter_wants(&self, item: &Item) -> Option<usize> {
        self.aimed_crafter()?;
        let metals = &item.worth.as_ref()?.metals;
        [METAL, ICE]
            .into_iter()
            .find(|&k| metals[k] > 0. && self.press.stock[k] + metals[k] <= MOST + 1e-3)
    }
    pub(crate) fn feed(&mut self, i: usize, ore: usize) {
        let item = self.remove_item(i);
        self.press.stock[ore] += item.worth.map_or(0., |w| w.metals[ore]);
        let r = self.recipe();
        if r.ore != ore && !self.stocked(r) {
            // It has nothing better to do.
            let k = RECIPES.iter().position(|r| r.ore == ore);
            self.set_product(k.expect("a use for it"));
        }
        let (held, r) = (self.press.stock[ore], self.recipe());
        let stuff = stuff(ore);
        self.notify(format!(
            "{held:.1} T OF {stuff} IN THE CRAFTER   /   MAKING {}",
            r.name
        ));
    }
    /// One tick of the crafter.
    pub(crate) fn step_craft(&mut self) {
        let (state, at) = (self.craft_state(), self.crafter());
        let r = self.recipe();
        // It only draws power while it is at work.
        let idle = matches!(state, State::Full | State::Empty);
        for i in 0..self.ship.pods.len() {
            let p = &self.ship.pods[i];
            if p.system == System::Crafter {
                let on = at == Some(i) && !idle;
                let effort = if on { r.effort } else { 0. };
                let (id, mw) = (p.spec.id, effort * p.stats.get(Stat::Draw));
                self.ship.set_load(Device::Crafter, id, mw);
            }
        }
        if !matches!(state, State::Busy(_)) {
            return;
        }
        self.press.work = (self.press.work + DT).min(r.time);
        if self.press.work < r.time {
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
        let held = &mut self.press.stock[r.ore];
        *held = (*held - r.need).max(0.);
        self.press.work = 0.;
    }
}
