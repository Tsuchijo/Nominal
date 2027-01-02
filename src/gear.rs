//! What people wear besides the things they hold: a grapple on the left wrist, better jets on
//! the suit, or a frame that lifts for them. There is one place for all of them, so they
//! have to choose. Each is an item in modules/items.toml, with `gear`.
use crate::{
    items::Item,
    modules::catalog,
    sim::{Mode, Sim, Tool},
    tune::{EXO_FORCE, JETS_FORCE, JETS_SPEED},
};
use glam::Vec3;
use serde::Deserialize;
/// The key of the place.
pub const KEY: usize = 7;
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Gear {
    Grapple,
    Jets,
    Exo,
}
/// What somebody has on, by the number of the item.
pub type Worn = Option<usize>;
pub fn kind(g: Gear) -> Worn {
    catalog().items.iter().position(|i| i.gear == Some(g))
}
/// What it is that somebody has on.
pub fn what(worn: Worn) -> Option<Gear> {
    catalog().items[worn?].gear
}
/// Everybody begins with a grapple.
pub fn issue() -> Worn {
    kind(Gear::Grapple)
}
impl Sim {
    pub fn wears(&self, g: Gear) -> bool {
        what(self.gear) == Some(g)
    }
    /// How much stronger the jets are, and how much faster they go.
    pub(crate) fn jets(&self) -> (f32, f32) {
        if self.wears(Gear::Jets) { (JETS_FORCE.get(), JETS_SPEED.get()) } else { (1., 1.) }
    }
    /// How much stronger somebody is.
    pub(crate) fn strength(&self) -> f32 {
        let worn = if self.wears(Gear::Exo) { EXO_FORCE.get() } else { 1. };
        worn * self.crew.health.force()
    }
    /// Put on item `i`. What they wore before is in their hand after that.
    pub(crate) fn put_on(&mut self, i: usize) {
        let item = self.remove_item(i);
        let Some(g) = item.spec().gear else { return };
        let old = self.take_gear();
        self.gear = Some(item.kind);
        let how = match g {
            Gear::Grapple => "H SHOOTS IT",
            Gear::Jets => "YOUR SUIT FLIES FASTER",
            Gear::Exo => "LARGE PIECES ARE EASIER TO MOVE",
        };
        self.notify(format!("{} ON   /   {how}   /   {KEY} TAKES IT OFF", item.spec().name));
        if let Some(old) = old {
            self.to_hand(old);
        }
    }
    pub(crate) fn to_hand(&mut self, item: Item) {
        self.tool = Tool::Hands;
        self.items.push(Item { velocity: self.velocity, spin: Vec3::ZERO, ..item });
        self.carry = Some(self.items.len() - 1);
    }
    /// Take off what they wear.
    pub(crate) fn take_gear(&mut self) -> Option<Item> {
        self.hook = None;
        Some(Item::new(self.gear.take()?, self.pos))
    }
    /// The key of the place: take off what is there, or put on what is in hand.
    pub(crate) fn work_gear(&mut self) {
        if self.mode != Mode::Suit || self.maimed() {
            return;
        }
        let hand = self.carry.filter(|_| self.tool == Tool::Hands);
        if let Some(i) = hand.filter(|i| self.items[*i].spec().gear.is_some()) {
            self.carry = None;
            return self.put_on(i);
        }
        if self.grab.is_some() || self.carry.is_some() {
            return self.notify("YOUR HANDS ARE FULL");
        }
        let Some(item) = self.take_gear() else {
            return self.notify("NO EQUIPMENT ON   /   WEAR A GRAPPLE, A THRUSTER PACK OR AN EXOSKELETON");
        };
        self.notify(format!("{} OFF   /   {KEY} PUTS IT BACK ON", item.spec().name));
        self.to_hand(item);
    }
}
