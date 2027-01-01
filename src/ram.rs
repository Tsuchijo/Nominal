//! Ships that run into each other. Below a certain speed they only bump, which is in
//! encounter.rs. Above it they tear into each other where they touch: a few bites out of
//! both for every tick, larger out of the softer one. That takes the speed away bit by bit,
//! so a heavy ship plows on and a light one stops at the skin. Equipment with `ram` is made
//! for this. Its own ship feels little of it, and it breaks asteroids too.
use crate::{
    asteroid::{ICE, ROCK},
    body::FOE,
    modules::Stat,
    sim::{Sim, DT},
    torpedo::noise,
    tune::*,
};
use glam::Vec3;
/// Cells of two hulls in the same place for each bite, and the most bites in a tick.
const MOUTHFUL: usize = 150;
const BITES: usize = 8;
/// How hard the cells of an asteroid are next to those of a hull, and whatever nothing can
/// push: a station, or a place dug into rock.
const STONE: f32 = 3.;
const SOLID: f32 = 5.;
const FAST: f32 = 8.;
/// The largest bites out of an asteroid, in cells.
const CRUMBS: f32 = 8.;
/// What a contact is like on one side.
#[derive(Clone, Copy)]
struct Front {
    hard: f32,
    /// What equipment for ramming adds to that, or 1.
    ram: f32,
    /// Nothing breaks here.
    firm: bool,
    /// What the asteroid is made of, if it is one.
    stone: Option<u8>,
}
impl Front {
    fn all(self) -> f32 {
        self.hard * self.ram
    }
}
impl Sim {
    fn front(&self, at: Vec3) -> Front {
        let p = self.local(at);
        let cell = p.floor().as_ivec3();
        if self.slot != 0 && self.fixed() {
            return Front { hard: FAST, ram: 1., firm: true, stone: None };
        }
        let stuff = if crate::inside(cell) { self.hull.get(cell) } else { 0 };
        // Nobody has built anything on an asteroid. A prow is of metal too.
        let (hard, stone) = match crate::asteroid::ore_of(stuff) {
            _ if !self.ship.pods.is_empty() => (self.ship.toughness(p), None),
            Some(ICE) => (0.7, Some(stuff)),
            Some(_) => (SOLID, Some(stuff)),
            None => (STONE, Some(ROCK)),
        };
        let gear = self.ship.gear_at(cell).map(|i| &self.ship.pods[i]).filter(|p| p.connected && !p.wrecked);
        Front { hard, ram: gear.map_or(1., |p| p.stats.get(Stat::Ram).max(1.)), firm: false, stone }
    }
    /// This ship and another one meet at some speed. `met` has the cells of the other that
    /// both are in, `out` is the way back out for this one and `rush` how it moves past the
    /// other, in space. `mass` is what the blow has to stop, in tonnes. Gives how much of the
    /// speed that took, or None if they only bump.
    pub(crate) fn ram(&mut self, slot: usize, met: &[Vec3], out: Vec3, rush: Vec3, mass: f32, fresh: bool) -> Option<f32> {
        let hit = -rush.dot(out);
        if hit < RAM_LEAST.get() || met.is_empty() {
            return None;
        }
        let way = rush.normalize_or(-out);
        let other = &self.vessel(slot)?.flight;
        let (pos, turn, pivot, speed) = (other.pos, other.attitude, other.pivot, other.velocity);
        // Whoever flew into the other one is to blame.
        let (ours, theirs) = (self.flight.velocity.dot(-out), speed.dot(out));
        let guilty = match (self.slot, slot) {
            (0, _) => ours >= theirs,
            (_, 0) => theirs >= ours,
            _ => false,
        };
        let before = std::mem::replace(&mut self.doer, if guilty { 0 } else { FOE });
        let deep = hit * DT * 20. + 2.;
        let (mut spent, mut torn) = (0., 0);
        for k in 0..met.len().div_ceil(MOUTHFUL).clamp(2, BITES) {
            let q = met[(noise(self.ordnance.roll()) * met.len() as f32) as usize % met.len()];
            let at = pos + turn * ((q - pivot) * 0.05);
            let a = self.front(at);
            let b = self.aboard(slot, |s| s.front(at));
            let sum = a.all() + b.all();
            for (own, foe, n, d) in [(a, b, self.slot, way), (b, a, slot, -way)] {
                let r = RAM_BITE.get() * (2. * foe.all() / sum * foe.ram).sqrt();
                if own.firm || r < 1.2 {
                    continue;
                }
                let first = fresh && k == 0;
                let n = self.aboard_any(n, |s| s.bitten(at, d, deep, r, first.then_some(hit), own, foe));
                spent += n as f32 * own.hard * RAM_GRIT.get() / foe.ram;
                torn += n;
            }
        }
        self.doer = before;
        if torn == 0 {
            return None;
        }
        // What tears takes its share, and all of it grinds to a halt in the end.
        let left = (hit * hit - 2. * spent / mass).max(0.).sqrt().min(hit * 0.97 - 0.05);
        Some(hit - left)
    }
    /// The same for the ship in front or another one.
    fn aboard_any<R>(&mut self, slot: usize, f: impl FnOnce(&mut Self) -> R) -> R {
        if slot == self.slot {
            return f(self);
        }
        self.aboard(slot, f)
    }
    /// One bite out of this ship, from something that comes along `-way` in space. `first` is
    /// how fast, for the first bite of all. Gives how many cells are gone.
    fn bitten(&mut self, at: Vec3, way: Vec3, deep: f32, r: f32, first: Option<f32>, own: Front, foe: Front) -> usize {
        let p = self.local(at);
        let d = self.flight.attitude.inverse() * -way;
        let (a, b) = (p - d, p + d * deep);
        if let Some(hit) = first {
            self.burst("hit", "RAM", at, way, self.drift(at), (hit / 12.).clamp(0.6, 2.));
            if own.ram <= 1. {
                let force = RAM_SHOCK.get() * (hit / 20.).min(1.5);
                self.concuss(p, RAM_SHOCK_REACH.get(), force, "A RAMMING");
            }
        }
        // An asteroid cracks more than it crumbles, and one good crack is worth more than one
        // from every bite.
        if let Some(of) = own.stone {
            let n = self.hull.cut(a, b, r.min(CRUMBS));
            if let Some(hit) = first {
                self.break_up(None, p, d, RAM_CRACK.get() * hit * own.hard * foe.ram.sqrt(), of);
            }
            if n > 0 {
                self.din("damage", p, n as f32);
                self.crack();
            }
            return n;
        }
        let n = self.gouge(a, b, r);
        if n > 0 {
            self.crack();
            for (who, part, _) in self.people_on(a, b, r) {
                self.wound(who, part, RAM_CRUSH.get(), true, "A RAMMING");
            }
        }
        n
    }
}
