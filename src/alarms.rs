//! What is wrong, as the alarms tell it. Each condition has a name, and each name has a
//! sound of its own in sounds.toml, so that somebody who knows them can tell what is going
//! on with their eyes shut. Only to be listened to: nothing in the game depends on it.
use crate::{
    body::Part,
    encounter::Vessel,
    life::{Air, LOW},
    locker::RESERVE,
    modules::{Stat, System},
    pressure::Breach,
    ship::{Device, Ship},
    sim::Sim,
    systems::{Fault, COOL},
};
use glam::Vec3;
/// Share of the fuel at which it counts as low, and seconds of battery that do.
const FUEL: f32 = 0.15;
const PACKS: f32 = 20.;
/// Metres at which a torpedo counts, and seconds until it is almost there.
const INBOUND: f32 = 1500.;
const CLOSE: f32 = 4.;
/// Seconds before two ships meet, and the slowest approach that is no docking, in m/s.
const AHEAD: f32 = 6.;
const APPROACH: f32 = 4.;
/// Seconds of emergency oxygen that count as nearly gone, and what is left of a head or a
/// torso that does.
const MASK: f32 = 15.;
const FAINT: f32 = 0.35;
/// The parts of a ship that alarms are about, whether it is the one in front or not.
struct Deck<'a> {
    slot: usize,
    derelict: bool,
    ship: &'a Ship,
    cabin: Option<&'a crate::breach::Cabin>,
    fires: usize,
    flight: &'a crate::flight::Flight,
    girth: (Vec3, Vec3),
    reeling: f32,
}
macro_rules! deck {
    ($s:expr) => {
        Deck {
            slot: $s.slot,
            derelict: $s.derelict,
            ship: &$s.ship,
            cabin: $s.cabin.as_ref(),
            fires: $s.fires.len(),
            flight: &$s.flight,
            girth: $s.girth,
            reeling: $s.reeling,
        }
    };
}
impl Sim {
    fn deck(&self, slot: usize) -> Option<Deck<'_>> {
        if slot == self.slot {
            return Some(deck!(self));
        }
        self.vessel(slot).map(|o: &Vessel| deck!(o))
    }
    /// What sets off the alarms of a ship.
    pub fn ship_alarms(&self, slot: usize) -> Vec<&'static str> {
        let Some(d) = self.deck(slot).filter(|d| !d.derelict) else {
            return Vec::new();
        };
        let mut on = Vec::new();
        let mut when = |wrong: bool, name: &'static str| {
            if wrong {
                on.push(name);
            }
        };
        let ship = d.ship;
        let has = |s: System| ship.pods.iter().any(|p| p.system == s);
        when(d.fires > 0, "alarm_fire");
        when(d.reeling > 0., "alarm_structure");
        // Air.
        if let Some(c) = d.cabin {
            let mut worst = None;
            let (mut thin, mut dead) = (false, false);
            for i in (0..ship.pods.len()).filter(|i| c.air.holds(*i) && !c.held(*i)) {
                let p = c.air.pressure(i);
                let area = c.holes.iter().filter(|h| h.pod == i).map(|h| h.area).sum();
                // A room that has nothing left to lose is past this.
                if p > 0.004 {
                    worst = worst.max(c.air.settings.classify(area));
                }
                let there = !c.open(i) && !ship.pods[i].wrecked;
                thin |= there && Air::of(p) == Air::Bad;
                dead |= there && Air::of(p) == Air::Critical;
            }
            when(worst == Some(Breach::Small), "alarm_leak_small");
            when(worst == Some(Breach::Medium), "alarm_leak_medium");
            when(worst >= Some(Breach::Large), "alarm_breach");
            when(dead, "alarm_no_air");
            when(thin && !dead, "alarm_air_low");
            when(c.alarm.is_some(), "alarm_life_support");
            when(c.vented().next().is_some(), "alarm_venting");
        }
        // Power.
        let packs = || ship.pods.iter().filter(|p| p.connected && p.pack && p.charge > 0.);
        let over = ship.load - ship.capacity;
        when(ship.tripped, "alarm_breaker");
        when(!ship.supply && has(System::Reactor), "alarm_reactor");
        if ship.supply && !ship.tripped && over > 0.01 {
            let left = packs().map(|p| p.charge).sum::<f32>() / over;
            when(left >= PACKS, "alarm_on_battery");
            when(left < PACKS, "alarm_battery_low");
        }
        // Heat and fuel.
        let matters = |p: &&crate::ship::Pod| p.stats.get(Stat::Heat) > 0. && !p.wrecked;
        let hot = |p: &crate::ship::Pod| p.fault == Some(Fault::Hot);
        let shut = ship.pods.iter().filter(matters).any(hot);
        when(shut, "alarm_overheat");
        when(!shut && ship.pods.iter().filter(matters).any(|p| p.temp > COOL), "alarm_hot");
        let dry = ship.pods.iter().any(|p| p.fault == Some(Fault::Dry) && !p.wrecked);
        let tanks = ship.tankage();
        when(dry, "alarm_fuel_out");
        when(!dry && tanks > 0. && ship.fuel() < tanks * FUEL, "alarm_fuel_low");
        // What it flies with. Something that somebody turned off is no fault.
        let lost = |s: System, dev: Device| {
            let off = |id: u16| ship.circuits.iter().any(|c| c.pod == id && c.device == dev && !c.requested);
            let mut all = ship.pods.iter().filter(|p| p.system == s).peekable();
            all.peek().is_some() && all.all(|p| !off(p.spec.id) && (p.wrecked || !p.terminal || !p.connected))
        };
        when(lost(System::Engine, Device::Propulsion), "alarm_engine");
        when(lost(System::Helm, Device::Guidance), "alarm_guidance");
        let guards = || ship.pods.iter().filter(|p| p.system == System::PointDefense && p.terminal);
        when(guards().next().is_some() && guards().all(|p| p.rounds < 1.), "alarm_guard_empty");
        // Whoever is after it.
        let soon = self.ordnance.torpedoes.iter().filter(|t| t.owner != slot && !self.peace_between(slot, t.owner));
        let soon = soon.filter_map(|t| {
            let to = d.flight.pos - t.pos;
            let closing = (t.velocity - d.flight.velocity).dot(to.normalize_or_zero());
            (to.length() < INBOUND && closing > 5.).then(|| to.length() / closing)
        });
        if let Some(t) = soon.reduce(f32::min) {
            when(t < CLOSE, "alarm_torpedo_close");
            when(t >= CLOSE, "alarm_torpedo");
        }
        let stranger = |f: &crate::foe::Foe| {
            f.person.slot == slot && f.home != slot && f.able() && !f.friend && !self.peace_between(slot, f.home)
        };
        when(self.foes.iter().any(stranger), "alarm_intruder");
        let after = |o: Option<usize>, stand: usize| o == Some(slot) && stand > 0;
        let hunted = self.others().any(|o| o.slot != slot && after(o.prey, self.enemies_of(o.slot)))
            || self.slot != slot && after(self.prey, self.enemies_of(self.slot));
        when(hunted, "alarm_hostile");
        when(self.about_to_hit(&d), "alarm_collision");
        on
    }
    /// Whether somebody from one ship has nothing to fear from another.
    fn peace_between(&self, a: usize, b: usize) -> bool {
        // The players are not at war with whoever is not at war with them.
        a == b || self.peace_of(if a == 0 { b } else { a })
    }
    fn about_to_hit(&self, d: &Deck) -> bool {
        if d.slot == 0 && self.guided() || self.joined().contains(&d.slot) {
            return false;
        }
        let wide = |g: (Vec3, Vec3)| (g.1 - g.0).max(Vec3::ZERO).element_sum() * 0.05 / 3. * 0.5;
        let meet = |f: &crate::flight::Flight, g: (Vec3, Vec3)| {
            let (to, rush) = (f.pos - d.flight.pos, f.velocity - d.flight.velocity);
            let speed = rush.length();
            let when = -to.dot(rush) / rush.length_squared().max(1e-6);
            let near = wide(g) + wide(d.girth);
            speed > APPROACH && (0. ..AHEAD + near / speed).contains(&when) && (to + rush * when).length() < near
        };
        // The station is far bigger than its hull says, and brings ships in by itself.
        let built = |o: &Option<crate::parts::Design>| o.as_ref().is_some_and(|d| d.works > 0);
        let own = self.slot != d.slot && !built(&self.design) && meet(&self.flight, self.girth);
        own || self.others().any(|o| o.slot != d.slot && !built(&o.design) && meet(&o.flight, o.girth))
    }
    /// What the suit of whoever looks has to say, or what a synth has built in.
    pub fn suit_alarms(&self) -> Vec<&'static str> {
        let c = &self.crew;
        let synth = self.synth();
        let mut on = Vec::new();
        if c.lost {
            return on;
        }
        let mut when = |wrong: bool, name: &'static str| {
            if wrong {
                on.push(name);
            }
        };
        // An oxygen pack has a whistle of its own.
        when(!c.suited && !synth && c.mask > 0. && c.mask < MASK, "suit_mask_low");
        if !c.suited && !synth {
            return on;
        }
        if synth {
            when(c.gasping > 0., "suit_battery_out");
            when(c.gasping <= 0. && c.charge <= RESERVE, "suit_battery_low");
        } else {
            when(c.gasping > 0., "suit_oxygen_out");
            when(c.gasping <= 0. && c.tank <= RESERVE && !self.breathable(), "suit_oxygen_low");
        }
        let b = &c.health;
        let open = b.open.contains(&true);
        when(open, "suit_bleeding_heavy");
        when(!open && b.bleed > 0.0004, "suit_bleeding");
        when(b.part(Part::Head).min(b.part(Part::Torso)) < FAINT, "suit_vitals");
        when(b.strain > 0.25, "suit_g_force");
        when(b.burning, "suit_heat");
        let air = self.pressure().unwrap_or(0.2);
        when(c.suited && air < LOW && self.bay().is_some() && self.draft() > 1., "suit_pressure");
        on
    }
}
