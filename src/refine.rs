//! The ice refinery melts ice, splits the water and runs what comes out into the tanks,
//! so that a ship with a comet nearby never has to pay for fuel. It takes cubes by hand
//! and loose pieces of ice as they come off the drill, and works for as long as there is
//! ice in it, power for it and room in the tanks. All refineries of a ship share what was
//! put in. How well one works is up to its stats.
use crate::{
    asteroid::ICE,
    items::Item,
    modules::{Stat, System},
    salvage::Worth,
    ship::{Device, Pod},
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Vec3};
const REACH: f32 = 60.;
/// The largest piece that goes in, in cells.
pub const INTAKE: i32 = 44;
/// Share of its power that it draws while it only keeps warm.
const IDLE: f32 = 0.05;
/// How a refinery is doing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum State {
    NoPower,
    /// Out of ice.
    Empty,
    /// The tanks are full.
    Full,
    /// Tonnes of fuel a minute.
    Runs(f32),
}
impl Sim {
    fn refineries(&self) -> impl Iterator<Item = (usize, &Pod)> + '_ {
        self.ship.pods.iter().enumerate().filter(|(_, p)| p.system == System::Refinery && p.terminal && p.connected)
    }
    /// Tonnes of ice waiting to be melted, and the most there is room for.
    pub fn icebox(&self) -> (f32, f32) {
        (self.press.ice, self.refineries().map(|(_, p)| p.stats.get(Stat::Icebox)).sum())
    }
    fn refines(&self, p: &Pod) -> bool {
        p.running() && self.ship.live_at(Device::Refinery, p.spec.id)
    }
    /// What all of them together are doing.
    pub fn refining(&self) -> State {
        if !self.refineries().any(|(_, p)| self.refines(p)) {
            return State::NoPower;
        }
        if self.press.ice <= 1e-4 {
            return State::Empty;
        }
        if self.ship.tankage() - self.ship.fuel() < 0.01 {
            return State::Full;
        }
        let makes = |p: &Pod| p.stats.get(Stat::Melt) * p.stats.get(Stat::Yield) * 0.01;
        State::Runs(self.refineries().filter(|(_, p)| self.refines(p)).map(|(_, p)| makes(p)).sum())
    }
    /// Whether there is one that will turn ice into fuel before long.
    pub(crate) fn brewing(&self) -> bool {
        matches!(self.refining(), State::Runs(_)) && self.press.ice > 0.2
    }
    /// The refinery under the crosshair, within reach.
    pub fn aimed_refinery(&self) -> Option<usize> {
        if self.mode != Mode::Suit {
            return None;
        }
        let hit = self.hull.pick(self.pos, self.basis()[0])?;
        if self.pos.distance(hit) > REACH {
            return None;
        }
        let on = |(a, b): (IVec3, IVec3)| hit.cmpge(a.as_vec3() - 0.5).all() && hit.cmple(b.as_vec3() + 1.5).all();
        let shown = |p: &Pod| p.mount.display.is_some_and(|q| q.locate(hit).is_some());
        self.ship.pods.iter().position(|p| p.system == System::Refinery && p.terminal && (p.bounds.is_some_and(on) || shown(p)))
    }
    /// Whether it would take the item in hand.
    pub(crate) fn refinery_wants(&self, item: &Item) -> bool {
        let ice = item.worth.as_ref().map_or(0., |w| w.metals[ICE]);
        let (now, most) = self.icebox();
        ice > 0. && self.aimed_refinery().is_some() && now + ice <= most + 1e-3
    }
    pub(crate) fn feed_refinery(&mut self, i: usize) {
        if let Some(w) = self.remove_item(i).worth {
            self.melt(&w);
        }
    }
    /// Whether it would take a loose piece, and why not.
    pub(crate) fn refinery_takes(&self, b: &crate::fracture::Body) -> Result<(), &'static str> {
        let ice = b.worth.as_ref().map_or(0., |w| w.metals[ICE]);
        let (now, most) = self.icebox();
        if ice <= 0. {
            return Err("THE REFINERY ONLY TAKES ICE");
        }
        if b.size.max_element() > INTAKE {
            return Err("TOO BIG FOR THE REFINERY   /   BREAK IT UP WITH A DRILL");
        }
        if now + ice > most {
            return Err("THE REFINERY IS FULL OF ICE   /   GIVE IT A MOMENT");
        }
        Ok(())
    }
    pub(crate) fn melt(&mut self, w: &Worth) {
        self.press.ice += w.metals[ICE];
        let (now, most) = self.icebox();
        self.notify(match self.refining() {
            State::NoPower => "THE REFINERY HAS NO POWER".to_owned(),
            State::Full => format!("{now:.1} OF {most:.0} T OF ICE   /   THE TANKS ARE FULL"),
            _ => format!("{now:.1} OF {most:.0} T OF ICE   /   MAKING FUEL"),
        });
    }
    /// One tick of all of them.
    pub(crate) fn step_refine(&mut self) {
        let runs = matches!(self.refining(), State::Runs(_));
        let mut made = 0.;
        for i in 0..self.ship.pods.len() {
            let p = &self.ship.pods[i];
            if p.system != System::Refinery {
                continue;
            }
            let works = runs && p.terminal && p.connected && self.refines(p);
            let (id, draw) = (p.spec.id, p.stats.get(Stat::Draw));
            if works {
                let ice = (p.stats.get(Stat::Melt) / 60. * DT).min(self.press.ice);
                let room = self.ship.tankage() - self.ship.fuel();
                let fuel = (ice * p.stats.get(Stat::Yield) * 0.01).min(room);
                if self.ship.pour(fuel) {
                    self.press.ice = (self.press.ice - ice).max(0.);
                    made += fuel;
                }
            }
            self.ship.set_load(Device::Refinery, id, draw * if works { 1. } else { IDLE });
        }
        if made > 0. && self.ship.tankage() - self.ship.fuel() < 0.01 {
            self.announce("REFINERY   /   THE TANKS ARE FULL");
        } else if made > 0. && self.press.ice <= 1e-4 {
            self.announce("REFINERY   /   OUT OF ICE");
        }
    }
    /// Where the ice in them weighs down the ship.
    pub(crate) fn iced(&self) -> Option<(f32, Vec3)> {
        self.refineries().next().map(|(_, p)| (self.press.ice, p.center)).filter(|b| b.0 > 0.)
    }
}
