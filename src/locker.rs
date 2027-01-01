//! Suits on their racks, putting one on, and what happens without one when the air is gone. Gloves
//! are too clumsy for the ship's controls, so nobody can wear one all the time.
//! Tools work either way.
use crate::{
    ship::Mount,
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Quat, Vec3};
/// Seconds to put a suit on or take it off.
pub const CHANGE: f32 = 5.;
/// Seconds without air before the crew member blacks out for good.
pub const BREATH: f32 = 30.;
/// Seconds of oxygen in a full suit, and how much quicker it fills up again
/// where there is air.
pub const TANK: f32 = 240.;
const TOPUP: f32 = 24.;
/// The same beside an oxygen station, and how near that is, in cells.
const STATION: f32 = 60.;
const NEAR: f32 = 60.;
/// Seconds left when the suit gives a warning.
pub const RESERVE: f32 = 60.;
/// Seconds that a synth runs on its battery, and how much quicker that fills up again
/// where there is power.
pub const CHARGE: f32 = 300.;
const PLUGGED: f32 = 15.;
/// Pressure needed to stay awake without a suit, in atmospheres.
pub const THIN: f32 = 0.1;
/// Getting your breath back is this much quicker than losing it.
const RECOVER: f32 = 3.;
/// Farthest from the rack while changing, in cells.
const REACH: f32 = 50.;
/// A place for one suit.
#[derive(Clone, Copy, Debug)]
pub struct Rack {
    /// A cell of its back. The rack is gone when that is.
    pub root: IVec3,
    /// Where the eyes of the suit are, and which way it looks.
    pub eye: Vec3,
    pub turn: Quat,
}
impl Rack {
    /// The middle of the suit.
    pub fn middle(&self) -> Vec3 {
        self.eye - Vec3::Y * 8.
    }
}
/// Size in fine cells of the outline that an empty rack shows, where a suit goes.
pub const OUTLINE: IVec3 = IVec3::new(48, 98, 2);
impl Rack {
    /// The middle of that outline, just in front of what the rack is bolted to.
    pub fn outline(&self) -> Vec3 {
        self.eye + self.turn * Vec3::new(0., 6.8 - OUTLINE.y as f32 / crate::arms::FINE as f32 * 0.5, 3.6)
    }
}
/// The outline of a suit for the atlas of small models. It glows.
pub fn outline() -> Vec<u8> {
    let inside = |x: i32, y: i32| {
        let fine = crate::arms::FINE as f32;
        let x = ((x as f32 + 0.5 - OUTLINE.x as f32 * 0.5) / fine).abs();
        // From the eyes up.
        let y = (y as f32 + 0.5 - OUTLINE.y as f32) / fine + 6.8;
        let part = |a: f32, b: f32, lo: f32, hi: f32| (a..b).contains(&x) && (lo..hi).contains(&y);
        x * x + (y - 0.4) * (y - 0.4) < 5.9 * 5.9
            || part(0., 4.8, -16.5, -5.)
            || part(4., 7.4, -18.5, -6.2)
            || part(0.7, 4.8, -23., -15.5)
            || part(0.7, 5.4, -25.4, -22.)
    };
    let mut out = Vec::new();
    for _ in 0..OUTLINE.z {
        for y in 0..OUTLINE.y {
            for x in 0..OUTLINE.x {
                let mut near = (0..25).map(|k| (k % 5 - 2, k / 5 - 2));
                let edge = inside(x, y) && near.any(|(a, b)| !inside(x + a, y + b));
                out.push(if edge { 11 } else { 0 });
            }
        }
    }
    out.resize(out.len().next_multiple_of(4), 0);
    out
}
/// One that nobody wears.
#[derive(Clone, Copy, Debug)]
pub struct Suit {
    /// Its color, counted as in wardrobe.rs.
    pub color: u8,
    /// Seconds of oxygen in it.
    pub tank: f32,
    /// The kind of whoever wore it last, if that was a machine. It is still the shape of
    /// them: without a helmet.
    pub shape: u8,
}
impl Default for Suit {
    fn default() -> Self {
        Self { color: 0, tank: TANK, shape: 0 }
    }
}
#[derive(Clone)]
pub struct Crew {
    pub suited: bool,
    /// Seconds of oxygen left in the suit.
    pub tank: f32,
    /// Seconds left in the battery of a synth.
    pub charge: f32,
    /// Seconds spent changing, and the middle of the rack being used.
    pub changing: Option<(f32, Vec3)>,
    /// The doorway they are boarding up.
    pub sealing: Option<crate::seal::Work>,
    /// Seconds without air.
    pub gasping: f32,
    /// Blacked out. The scene should start over.
    pub lost: bool,
    /// Seconds since then.
    pub out: f32,
    /// Seconds left in an emergency oxygen pack. It is air to breathe, and
    /// no help against open space.
    pub mask: f32,
    /// Push of the ship on them, in g.
    pub load: f32,
    pub health: crate::body::Health,
    pub posture: crate::body::Posture,
}
impl Default for Crew {
    fn default() -> Self {
        Self {
            suited: false,
            tank: TANK,
            charge: CHARGE,
            changing: None,
            sealing: None,
            gasping: 0.,
            lost: false,
            out: 0.,
            mask: 0.,
            load: 0.,
            health: Default::default(),
            posture: Default::default(),
        }
    }
}
impl Crew {
    /// Seconds left before blacking out, while short of air.
    pub fn left(&self) -> Option<f32> {
        (self.gasping > 0.).then(|| (BREATH - self.gasping).max(0.))
    }
}
impl Sim {
    /// Pod with a fitting under the crosshair within reach, and its corner cells.
    pub(crate) fn aimed_box(
        &self,
        parts: impl Fn(&Mount) -> [Option<(IVec3, IVec3)>; 4],
    ) -> Option<(usize, (IVec3, IVec3))> {
        let hit = self.hull.pick(self.pos, self.basis()[0])?;
        if self.pos.distance(hit) > 44. {
            return None;
        }
        let c = hit.floor().as_ivec3();
        let pods = self.ship.pods.iter().enumerate();
        pods.flat_map(|(i, p)| parts(&p.mount).into_iter().flatten().map(move |b| (i, b)))
            .find(|(_, (lo, hi))| c.cmpge(*lo).all() && c.cmple(*hi).all())
    }
    /// Every rack that is still there: its pod, its number in that, and itself.
    pub fn racks(&self) -> impl Iterator<Item = (usize, usize, Rack)> + '_ {
        let pods = self.ship.pods.iter().enumerate();
        let all = pods.flat_map(|(i, p)| {
            p.mount.racks.into_iter().enumerate().filter_map(move |(k, r)| Some((i, k, r?)))
        });
        all.filter(|(_, _, r)| !matches!(self.hull.get(r.root), 0 | 14))
    }
    /// The rack under the crosshair, within reach, with or without a suit.
    pub fn aimed_rack(&self) -> Option<(usize, usize, Rack)> {
        let d = self.basis()[0];
        let wall = self.hull.pick(self.pos, d).map_or(44., |p| p.distance(self.pos).min(44.));
        let inv = d.map(|v| 1. / if v.abs() < 1e-6 { 1e-6 } else { v });
        let near = |r: &Rack| {
            let to = r.middle() - self.pos;
            let half = Vec3::new(5.6, 18., 5.6);
            let (a, b) = ((to - half) * inv, (to + half) * inv);
            let (from, end) = (a.min(b).max_element(), a.max(b).min_element());
            (from < end && end > 0. && from < wall).then_some(from.max(0.))
        };
        let all = self.racks().filter_map(|r| Some((near(&r.2)?, r)));
        all.min_by(|a, b| a.0.total_cmp(&b.0)).map(|r| r.1)
    }
    /// Whether a rack is of use now, or else why not. A suit goes on an empty one. When
    /// there is none left aboard, a full one takes it as well, so that nobody has to stay
    /// in theirs.
    pub fn rack_ready(&self, pod: usize, k: usize) -> Result<(), &'static str> {
        let full = self.ship.pods[pod].suits[k].is_some();
        match (self.crew.suited, full) {
            (false, false) => Err("NO SUIT ON THIS RACK"),
            (true, true) if self.racks().any(|(i, k, _)| self.ship.pods[i].suits[k].is_none()) => {
                Err("ONE SUIT TO A RACK   /   USE AN EMPTY ONE")
            }
            _ => Ok(()),
        }
    }
    /// Start changing at the rack in view, or stop. False if there is none.
    pub(crate) fn use_rack(&mut self) -> bool {
        let Some((pod, k, rack)) = self.aimed_rack() else { return false };
        if self.crew.changing.take().is_some() {
            return true;
        }
        match self.rack_ready(pod, k) {
            Ok(()) => self.crew.changing = Some((0., rack.middle())),
            Err(why) => self.notify(why),
        }
        true
    }
    /// The suit goes from the rack at `at` onto them, or back. Those who bring their own,
    /// as raiders do, change where they are.
    fn swap_suit(&mut self, at: Vec3) {
        let rack = self.racks().find(|r| r.2.middle() == at);
        if let Some((pod, k, _)) = rack {
            // Somebody else may have been quicker.
            if let Err(why) = self.rack_ready(pod, k) {
                return self.notify(why);
            }
            let color = self.look.map_or(self.id as u8 % 2, |l| l.suit);
            let place = &mut self.ship.pods[pod].suits[k];
            if self.crew.suited {
                *place = Some(Suit { color, tank: self.crew.tank, shape: self.look.filter(|l| l.machine()).map_or(0, |l| l.kind) });
            } else if let Some(suit) = place.take() {
                self.crew.tank = suit.tank;
            }
        }
        self.crew.suited = !self.crew.suited;
        self.notify(if self.crew.suited { "SUIT ON" } else { "SUIT OFF" });
    }
    /// Somebody else fetched them one, from the first rack that has any.
    pub(crate) fn spend_suit(&mut self) {
        let full = |r: &(usize, usize, Rack)| self.ship.pods[r.0].suits[r.1].is_some();
        let first = self.racks().find(full);
        if let Some((pod, k, _)) = first {
            self.ship.pods[pod].suits[k] = None;
        }
    }
    /// New suits for those that were lost, but none for those that somebody wears.
    pub(crate) fn restock_suits(&mut self) {
        let mut worn = self.crew.suited as usize;
        worn += self.mate.as_ref().is_some_and(|m| m.crew.suited) as usize;
        for p in &mut self.ship.pods {
            for (rack, suit) in p.mount.racks.iter().zip(&mut p.suits) {
                match suit {
                    Some(s) => s.tank = TANK,
                    None if rack.is_none() => {}
                    None if worn > 0 => worn -= 1,
                    None => *suit = Some(Suit::default()),
                }
            }
        }
    }
    /// Whether somebody without a suit could breathe here.
    pub fn breathable(&self) -> bool {
        match self.pressure() {
            Some(p) => p >= THIN,
            // The stock ship has no air model. Indoors is good enough.
            None => self.bay().is_some(),
        }
    }
    /// Whether whoever is in front runs on power, and does not breathe: a synth or a robot.
    pub fn synth(&self) -> bool {
        self.look.is_some_and(|l| l.machine())
    }
    /// Whether a synth charges here: in any room with power, or beside an oxygen station
    /// that has some.
    pub fn powered(&self) -> bool {
        let live = |i: usize| {
            let p = &self.ship.pods[i];
            self.ship.supply && !self.ship.tripped && p.connected || p.pack && p.charge > 0.
        };
        self.on_station_deck() || self.bay().is_some_and(live) || self.near_oxygen().is_some_and(live)
    }
    /// Whether somebody is inside their own ship, or on the way from it to whatever it is
    /// docked to. The battery of a synth does not run down there, power or not.
    fn at_ease(&self) -> bool {
        self.slot == 0 && self.bay().is_some() || self.on_bridge()
    }
    /// Near enough to an oxygen station for its hose. Suits fill up there by
    /// themselves.
    pub fn at_oxygen(&self) -> bool {
        self.near_oxygen().is_some_and(|p| !self.hose_cut(p))
    }
    /// Whether the station has lost its pipe to life support. On a ship without
    /// any it runs on what it holds.
    pub fn hose_cut(&self, pod: usize) -> bool {
        let mut pods = self.ship.pods.iter();
        let plant = pods.any(|p| p.plant().is_some());
        let cabin = self.cabin.as_ref().filter(|_| plant);
        cabin.is_some_and(|c| c.hosed.get(pod) == Some(&false))
    }
    /// Pod of a whole oxygen station within reach, piped or not.
    pub fn near_oxygen(&self) -> Option<usize> {
        let mut pods = self.ship.pods.iter();
        let near = pods.position(|p| {
            let near = p.mount.oxygen.filter(|_| p.connected);
            near.is_some_and(|(lo, hi)| {
                let at = self.pos.clamp(lo.as_vec3(), hi.as_vec3() + 1.);
                let there = !matches!(self.hull.get((lo + hi) / 2), 0 | 14);
                there && self.pos.distance(at) < NEAR
            })
        });
        near.filter(|_| self.mode == Mode::Suit)
    }
    /// Refuse to work the ship's controls in a suit.
    pub(crate) fn clumsy(&mut self) -> bool {
        if self.crew.suited {
            self.notify("TAKE OFF YOUR SUIT TO USE CONTROLS");
        }
        self.crew.suited
    }
    /// Push of the ship on somebody who is held in place, in g.
    fn push(&self, ship: &crate::flight::Motion) -> f32 {
        if self.mode == Mode::Suit && !self.footing.grounded {
            return 0.;
        }
        let v = if self.mode == Mode::Suit {
            self.velocity
        } else {
            Vec3::ZERO
        };
        let r = self.pos - self.flight.pivot;
        ((v - ship.carry(r, v, DT).1) / DT).length() / 196.2
    }
    /// What a synth has in place of breath.
    fn step_charge(&mut self) {
        let old = self.crew.charge;
        let ease = self.at_ease();
        let gain = match self.powered() {
            true => PLUGGED,
            false if ease => 0.,
            false => -1.,
        };
        self.crew.charge = (old + DT * gain).clamp(0., CHARGE);
        if old > RESERVE && self.crew.charge <= RESERVE {
            self.notify("BATTERY LOW   /   FIND A ROOM WITH POWER");
        }
        if self.crew.charge > 0. || ease {
            self.crew.gasping = (self.crew.gasping - DT * RECOVER).max(0.);
        } else {
            self.crew.gasping += DT;
            if self.crew.gasping >= BREATH {
                self.crew.lost = true;
                self.crew.health.cause = "BATTERY EMPTY";
            }
        }
    }
    pub(crate) fn step_crew(&mut self, ship: &crate::flight::Motion) {
        self.step_seal();
        if let Some((t, at)) = self.crew.changing {
            if self.mode != Mode::Suit || self.pos.distance(at) > REACH {
                self.crew.changing = None;
                self.notify("TOO FAR FROM THE RACK");
            } else if t + DT < CHANGE {
                self.crew.changing = Some((t + DT, at));
            } else {
                self.crew.changing = None;
                self.swap_suit(at);
            }
        }
        if self.crew.lost {
            return;
        }
        let push = self.push(ship);
        // A knock is over before it can hurt.
        self.crew.load += (push - self.crew.load) * (DT / 0.25);
        let around = self.around(self.pos, self.crew.load);
        let suited = self.crew.suited;
        self.crew.health.suffer(around, suited);
        self.drip();
        if self.on_station_deck() {
            self.crew.health.rest();
        }
        if self.crew.health.dead() {
            self.crew.lost = true;
            return;
        }
        if self.synth() {
            return self.step_charge();
        }
        let air = self.breathable();
        if air {
            self.crew.tank = (self.crew.tank + DT * TOPUP).min(TANK);
        } else if self.crew.suited {
            let old = self.crew.tank;
            let gain = if self.at_oxygen() { STATION } else { -1. };
            self.crew.tank = (old + DT * gain).clamp(0., TANK);
            if old > RESERVE && self.crew.tank <= RESERVE {
                self.notify("SUIT OXYGEN LOW   /   ONE MINUTE LEFT");
            }
        }
        let mut fed = air || self.crew.suited && self.crew.tank > 0.;
        if !fed && self.crew.mask > 0. {
            self.crew.mask = (self.crew.mask - DT).max(0.);
            fed = true;
            if self.crew.mask == 0. {
                self.notify("EMERGENCY OXYGEN SPENT");
            }
        }
        if fed {
            self.crew.gasping = (self.crew.gasping - DT * RECOVER).max(0.);
        } else {
            self.crew.gasping += DT;
            if self.crew.gasping >= BREATH {
                self.crew.lost = true;
                self.crew.health.cause = "NO OXYGEN";
            }
        }
    }
}
