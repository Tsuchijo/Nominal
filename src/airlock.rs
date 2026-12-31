//! The pressure switch inside airlocks and loading bays, and those outside their
//! hatches. It pumps the air into a tank and lets it back in later. Nobody has to use it: the hatches open at any
//! pressure, and then the air simply rushes out.
use crate::{
    breach::Cabin,
    hatch::LAMP,
    life::{Air, LOW},
    sim::{Sim, DT},
    switches::Work,
};
/// Most air the tank holds, in rooms full.
const TANK: f32 = 2.;
/// Cells that a door moves in one tick with the pressure of a lock behind it.
pub(crate) const FLING: usize = 5;
/// Share of full pressure at which the lamps say that there is air.
const TELLS: f32 = 0.05;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    /// An ordinary room, supplied by life support.
    Normal,
    Emptying,
    /// Kept empty. Life support leaves it alone.
    Empty,
    Filling,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lock {
    phase: Phase,
    /// Air in the tank, in rooms full.
    tank: f32,
    /// A bot works it, which nobody has to hear of.
    quiet: bool,
}
impl Default for Lock {
    fn default() -> Self {
        Self {
            phase: Phase::Normal,
            tank: 1.,
            quiet: false,
        }
    }
}
impl Cabin {
    /// How the air in a pod is. With most of a wall gone it is as good as lost.
    pub(crate) fn grade(&self, pod: usize) -> Air {
        match self.open(pod) {
            true => Air::Critical,
            false => Air::of(self.air.pressure(pod)),
        }
    }
    /// Whether there is enough air in a pod for its lamps to say so.
    pub(crate) fn airy(&self, pod: usize) -> bool {
        self.air.pressure(pod) > self.air.settings.full * TELLS
    }
    /// Whether the pressure switch or the sensor station is keeping life support
    /// out of a pod.
    pub(crate) fn held(&self, pod: usize) -> bool {
        self.dump[pod] || self.locks[pod].is_some_and(|l| l.phase != Phase::Normal)
    }
    pub(crate) fn phase(&self, pod: usize) -> Option<Phase> {
        Some(self.locks.get(pod).copied()??.phase)
    }
    /// Whether the switch of a pod would let air in rather than pump it out.
    pub(crate) fn fills(&self, pod: usize) -> bool {
        match self.phase(pod) {
            Some(Phase::Emptying | Phase::Empty) => true,
            Some(Phase::Filling) | None => false,
            Some(Phase::Normal) => self.air.pressure(pod) < LOW,
        }
    }
    /// Hand the room behind a hatch back to life support.
    pub(crate) fn free_lock(&mut self, hatch: usize) {
        let pod = self.behind(hatch);
        if let Some(lock) = pod.and_then(|p| self.locks[p].as_mut()) {
            lock.phase = Phase::Normal;
        }
    }
    /// Seconds until a change of pressure is done.
    fn wait(&self, pod: usize) -> f32 {
        let s = &self.air.settings;
        let part = self.air.pressure(pod) / s.full;
        match self.locks[pod].map(|l| l.phase) {
            Some(Phase::Emptying) => part * s.pump,
            Some(Phase::Filling) => (1. - part) * s.vent,
            _ => 0.,
        }
    }
}
impl Sim {
    /// Whether a door out of a lock is being opened with air behind it.
    pub(crate) fn blown(&self, hatch: usize) -> bool {
        let c = self.cabin.as_ref();
        !self.hatches[hatch].closing && c.is_some_and(|c| c.loaded(hatch))
    }
    /// The light on every door, which shows on each side how the air is on the other.
    pub(crate) fn step_lamps(&mut self, cabin: &Cabin) {
        for h in 0..self.hatches.len() {
            let grade = |k: f32| {
                let d = &self.hatches[h];
                let at = d.center.as_vec3() + 0.5 + glam::IVec3::AXES[d.axis].as_vec3() * k;
                let air = match self.ship.tile_pod(at) {
                    Some(p) => cabin.grade(p),
                    // An airbridge is as good as a room.
                    None => Air::of(cabin.bridge.filter(|b| b.0 == h).map_or(0., |b| b.1)),
                };
                air as u8
            };
            let color = LAMP + grade(-16.) + 3 * grade(16.);
            self.hatches[h].signal(color, &mut self.hull, &mut self.blueprint);
        }
    }
    fn pump_power(&self) -> bool {
        self.ship.supply && !self.ship.tripped
    }
    /// One tick of every pressure switch aboard.
    pub(crate) fn step_locks(&mut self, cabin: &mut Cabin) {
        for pod in 0..cabin.locks.len() {
            let Some(mut lock) = cabin.locks[pod] else {
                continue;
            };
            let (inner, outer) = cabin.ajar(pod);
            let full = cabin.air.settings.full;
            let mut say = None;
            match lock.phase {
                Phase::Normal => continue,
                // The room is part of the ship again.
                _ if inner => {
                    if lock.phase != Phase::Empty {
                        say = Some("INNER HATCH OPEN   /   PRESSURE SWITCH OFF");
                    }
                    lock.phase = Phase::Normal;
                }
                Phase::Emptying if !self.pump_power() => {
                    say = Some("AIR PUMP STOPPED   /   NO POWER");
                    lock.phase = Phase::Normal;
                }
                Phase::Emptying => {
                    let rate = full * DT / cabin.air.settings.pump.max(DT);
                    lock.tank = (lock.tank - cabin.air.add(pod, -rate) / full).min(TANK);
                    if cabin.air.pressure(pod) <= 0. {
                        say = Some("AIR PUMPED OUT   /   OUTER HATCH READY");
                        lock.phase = Phase::Empty;
                    }
                }
                Phase::Empty => {}
                Phase::Filling if outer => {
                    say = Some("OUTER HATCH OPEN   /   FILLING STOPPED");
                    lock.phase = Phase::Empty;
                }
                Phase::Filling => {
                    let rate = full * DT / cabin.air.settings.vent.max(DT);
                    lock.tank -= cabin.air.add(pod, rate.min(lock.tank * full)) / full;
                    if cabin.air.pressure(pod) >= full * 0.999 {
                        say = Some("PRESSURE RESTORED   /   INNER HATCH READY");
                        lock.phase = Phase::Normal;
                    } else if lock.tank <= 1e-5 {
                        // Life support has to do the rest.
                        let supplied = cabin.fed[pod] && cabin.valves[pod];
                        say = (!supplied).then_some("AIR TANK EMPTY   /   NO LIFE SUPPORT");
                        lock.phase = Phase::Normal;
                    }
                }
            }
            cabin.locks[pod] = Some(lock);
            if let Some(text) = say.filter(|_| !lock.quiet) {
                self.announce(text);
            }
        }
    }
    /// Pod whose pressure switch is under the crosshair, within reach.
    pub fn aimed_switch(&self) -> Option<usize> {
        let aimed = self.aimed_handle();
        let pod = aimed.filter(|w| w.work == Work::Airlock)?.pod;
        self.cabin.as_ref()?.locks[pod].map(|_| pod)
    }
    /// What the pressure switch in a pod is doing, the seconds it has left, and how much of
    /// that is done.
    pub fn airlock(&self, pod: usize) -> Option<(Phase, f32, f32)> {
        let c = self.cabin.as_ref()?;
        let (phase, air) = (c.phase(pod)?, c.air.pressure(pod) / c.air.settings.full);
        Some((phase, c.wait(pod), if phase == Phase::Emptying { 1. - air } else { air }))
    }
    /// Whether the switch would let air in rather than pump it out.
    pub fn switch_fills(&self, pod: usize) -> bool {
        self.cabin.as_ref().is_some_and(|c| c.fills(pod))
    }
    /// Pump a room out or fill it again, from a desk. False without power.
    pub(crate) fn pump(&mut self, pod: usize, out: bool) -> bool {
        let power = self.pump_power();
        let lock = self.cabin.as_mut().and_then(|c| c.locks[pod].as_mut());
        let Some(lock) = lock else { return true };
        lock.quiet = false;
        match (out, lock.phase) {
            (true, _) if !power => return false,
            (true, Phase::Normal | Phase::Filling) => lock.phase = Phase::Emptying,
            (false, Phase::Emptying | Phase::Empty) => lock.phase = Phase::Filling,
            _ => {}
        }
        true
    }
    /// The same for a bot on its way through.
    pub(crate) fn pump_quietly(&mut self, pod: usize, out: bool) {
        self.pump(pod, out);
        if let Some(lock) = self.cabin.as_mut().and_then(|c| c.locks[pod].as_mut()) {
            lock.quiet = true;
        }
    }
    pub(crate) fn touch_switch(&mut self, pod: usize) {
        let fills = self.switch_fills(pod);
        let power = self.pump_power();
        let within = self.bay() == Some(pod);
        let Some(cabin) = &mut self.cabin else { return };
        let (inner, outer) = cabin.ajar(pod);
        let Some(lock) = &mut cabin.locks[pod] else {
            return;
        };
        lock.quiet = false;
        let text = if inner {
            "SHUT THE INNER HATCH FIRST"
        } else if fills && outer {
            "SHUT THE OUTER HATCH FIRST"
        } else if fills {
            lock.phase = Phase::Filling;
            "LETTING AIR IN"
        } else if !power {
            "AIR PUMP HAS NO POWER"
        } else {
            lock.phase = Phase::Emptying;
            if self.crew.suited || !within {
                "PUMPING AIR OUT"
            } else {
                "PUMPING AIR OUT   /   YOU HAVE NO SUIT ON"
            }
        };
        self.notify(text);
    }
}
