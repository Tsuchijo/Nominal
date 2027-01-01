//! What gives a ship away. The sensors see a ship by its heat: what the radiators get rid
//! of, its reactors, engines and guns. It goes both ways, so a cold ship neither finds
//! trouble nor is found. Whoever means no harm says where they are, and so does a wreck
//! that is on the map.
use crate::{
    encounter::Vessel,
    gunnery::Turret,
    modules::System,
    ship::{Device, Ship},
    sim::{Sim, DT},
    systems::BOOST,
    thrust::Rig,
    track::{Target, RANGE},
};
use glam::Vec3;
/// Metres from which a hull can be made out without any heat.
pub const SKIN: f32 = 100.;
/// What is added to that: for each degree of coolant over the lowest that counts while
/// radiators work, for reactors that idle and that work, for an engine at full thrust, and
/// for guns that have power or that fire.
const COOLANT: (f32, f32) = (12., 25.);
const REACTOR: (f32, f32) = (100., 300.);
const PLUME: f32 = 500.;
const GUNS: f32 = 150.;
const SHOTS: f32 = 300.;
/// Seconds that it lags behind, and how much farther off something has to be to get lost
/// again than to be found.
const LAG: f32 = 1.5;
const KEEP: f32 = 1.25;
/// Seconds after which a crew stops looking for somebody they have lost, and those for
/// which its gunners shoot at where they ought to be.
const SEARCH: f32 = 40.;
const BLIND: f32 = 3.;
const GUNPORTS: [Device; 6] = [Device::Rail, Device::Chain, Device::Beam, Device::Pulse, Device::Cannon, Device::Tube];
/// Where a crew last saw the ship that they are after, in metres among the stars.
#[derive(Clone, Copy, Debug)]
pub struct Trace {
    pos: Vec3,
    velocity: Vec3,
    age: f32,
}
impl Trace {
    /// Where it is if it has not changed course.
    pub(crate) fn guess(&self) -> Vec3 {
        self.pos + self.velocity * self.age
    }
}
fn glow(ship: &Ship, rig: &Rig, guns: &[Turret], coolant: f32, rejecting: f32, derelict: bool) -> f32 {
    if derelict {
        return SKIN;
    }
    let mut out = SKIN;
    if rejecting > 0. {
        out += COOLANT.0 * (coolant - COOLANT.1).max(0.);
    }
    if ship.supply && !ship.tripped {
        out += REACTOR.0 + REACTOR.1 * (ship.load / ship.capacity.max(0.1)).min(1.);
    }
    let engines = ship.pods.iter().enumerate().filter(|(_, p)| p.system == System::Engine && p.lit);
    let push = engines.map(|(i, p)| rig.work(i) * if ship.live_at(Device::Boost, p.spec.id) { BOOST } else { 1. });
    out += PLUME * push.fold(0., f32::max);
    if !ship.disarmed() {
        out += GUNS;
    }
    if guns.iter().any(|g| g.pulse > 0. || g.cooldown > 0.) {
        out += SHOTS;
    }
    out.min(RANGE)
}
impl Ship {
    /// Whether no gun on it has any power, not even to start.
    pub fn disarmed(&self) -> bool {
        !self.circuits.iter().any(|c| c.fed && GUNPORTS.contains(&c.device))
    }
}
impl Vessel {
    /// How far off others can make it out, in metres.
    pub fn glow(&self) -> f32 {
        let now = || glow(&self.ship, &self.rig, &self.guns, self.coolant, self.rejecting, self.derelict);
        self.nav.glow.unwrap_or_else(now)
    }
}
impl Sim {
    /// How far off others can make out the ship in front, in metres.
    pub fn glow(&self) -> f32 {
        self.nav.glow.unwrap_or_else(|| self.glow_now())
    }
    fn glow_now(&self) -> f32 {
        glow(&self.ship, &self.rig, &self.guns, self.coolant, self.rejecting, self.derelict)
    }
    /// Whether the ship in front can make out another.
    pub(crate) fn makes_out(&self, o: &Vessel) -> bool {
        // Nobody hides at a station, on the gun range or outside of a job.
        let open = self.job.is_none() || self.range.is_some() || self.at_station();
        if open || o.derelict || o.stone || o.slot != 0 && o.peace {
            return true;
        }
        let keep = if self.nav.sees[o.slot] == Some(true) { KEEP } else { 1. };
        o.flight.pos.distance(self.flight.pos) <= o.glow() * keep
    }
    /// Whether a ship shows up for whoever plays. Their own always does.
    pub fn shows(&self, o: &Vessel) -> bool {
        o.mine || self.makes_out(o)
    }
    /// One tick of what the ship in front gives off, and of what it can see.
    pub(crate) fn step_heat(&mut self) {
        let now = self.glow_now();
        let last = self.nav.glow.unwrap_or(now);
        self.nav.glow = Some(last + (now - last) * (DT / LAG));
        let all: Vec<_> = self.others().map(|o| (o.slot, self.makes_out(o))).collect();
        for (slot, sees) in all {
            let before = self.nav.sees[slot].replace(sees);
            if !self.mine || slot == 0 || before.is_none_or(|b| b == sees) {
                continue;
            }
            let Some(o) = self.vessel(slot) else { continue };
            // Everybody knows about the others.
            if o.peace || o.derelict {
                continue;
            }
            let (name, far) = (self.name_for(o), o.flight.pos.distance(self.flight.pos));
            if sees {
                self.announce(format!("HEAT SOURCE   /   {name}   /   {far:.0} M"));
                continue;
            }
            if self.lock == Some(Target::Ship(slot)) {
                (self.lock, self.follow) = (None, false);
            }
            self.announce(format!("CONTACT LOST   /   {name} HAS GONE COLD"));
        }
    }
    /// What the crew of a hostile ship knows of the one they are after. As long as that is
    /// nothing they lie in wait, with their engines and guns off.
    pub(crate) fn look_out(&mut self) {
        let prey = self.prey.and_then(|n| self.vessel(n));
        let seen = prey.filter(|o| self.makes_out(o)).map(|o| Trace { pos: o.flight.pos, velocity: o.flight.velocity, age: 0. });
        let old = self.nav.notice.map(|t| Trace { age: t.age + DT, ..t });
        self.nav.notice = seen.or(old.filter(|t| prey.is_some() && t.age < SEARCH));
        let dark = self.nav.notice.is_none() && !self.peace && !self.stone;
        if self.nav.dark != dark {
            self.lie_low(dark);
        }
    }
    /// Take the power off the guns and engines of a crew that waits for somebody, or put it
    /// back on.
    pub(crate) fn lie_low(&mut self, dark: bool) {
        self.nav.dark = dark;
        for c in &mut self.ship.circuits {
            if c.device == Device::Propulsion || GUNPORTS.contains(&c.device) {
                c.requested = !dark;
            }
        }
    }
    /// A hostile ship that has been waiting for a while already.
    pub(crate) fn lurk(&mut self) {
        if self.stone {
            return;
        }
        self.lie_low(true);
        self.ship.circuits.iter_mut().filter(|c| !c.requested).for_each(|c| c.up = 0.);
        self.ship.pods.iter_mut().for_each(|p| (p.start, p.lit) = (0., false));
        self.ship.solve(0.);
    }
    /// They have just been talking to the crew, so they know where those are.
    pub(crate) fn notice(&mut self) {
        let at = self.vessel(0).map(|o| Trace { pos: o.flight.pos, velocity: o.flight.velocity, age: 0. });
        self.nav.notice = at;
    }
    /// Where the pilot and the gunners of a hostile ship think that the one they are after
    /// is, if they have any idea.
    pub(crate) fn hunch(&self) -> Option<Vec3> {
        self.nav.notice.map(|t| t.guess())
    }
    /// Whether it is worth shooting there.
    pub(crate) fn sure_enough(&self) -> bool {
        self.nav.notice.is_some_and(|t| t.age < BLIND)
    }
}
