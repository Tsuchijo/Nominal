//! Putting on a suit, and what happens without one when the air is gone. Gloves
//! are too clumsy for the ship's controls, so nobody can wear one all the time.
//! Tools work either way.
use crate::{
    ship::Mount,
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Vec3};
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
/// Pressure needed to stay awake without a suit, in atmospheres.
pub const THIN: f32 = 0.1;
/// Getting your breath back is this much quicker than losing it.
const RECOVER: f32 = 3.;
/// Farthest from the locker while changing, in cells.
const REACH: f32 = 50.;
#[derive(Clone)]
pub struct Crew {
    pub suited: bool,
    /// Seconds of oxygen left in the suit.
    pub tank: f32,
    /// Seconds spent changing, and the locker being used.
    pub changing: Option<(f32, Vec3)>,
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
            changing: None,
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
    /// Middle of the suit locker under the crosshair, within reach.
    pub fn aimed_locker(&self) -> Option<Vec3> {
        let (_, (lo, hi)) = self.aimed_box(|m| m.lockers)?;
        Some((lo + hi + 1).as_vec3() * 0.5)
    }
    /// Whether somebody without a suit could breathe here.
    pub fn breathable(&self) -> bool {
        match self.pressure() {
            Some(p) => p >= THIN,
            // The stock ship has no air model. Indoors is good enough.
            None => self.bay().is_some(),
        }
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
        let plant = pods.any(|p| p.system == crate::modules::System::LifeSupport);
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
    pub(crate) fn step_crew(&mut self, ship: &crate::flight::Motion) {
        if let Some((t, at)) = self.crew.changing {
            if self.mode != Mode::Suit || self.pos.distance(at) > REACH {
                self.crew.changing = None;
                self.notify("TOO FAR FROM THE LOCKER");
            } else if t + DT < CHANGE {
                self.crew.changing = Some((t + DT, at));
            } else {
                self.crew.changing = None;
                self.crew.suited = !self.crew.suited;
                self.notify(if self.crew.suited {
                    "SUIT ON"
                } else {
                    "SUIT OFF"
                });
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
        if self.on_station_deck() {
            self.crew.health.rest();
        }
        if self.crew.health.dead() {
            self.crew.lost = true;
            return;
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
