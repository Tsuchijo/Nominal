//! Fuel, heat and maneuvering for yard-built ships. Everything here is driven
//! by module stats, so new modules rarely need changes in this file.
use crate::{
    gunnery::{Shot, SHELL},
    modules::{Stat, System},
    ship::{Device, Ship},
    sim::{Sim, DT},
    thrust::{Kind, Nozzle},
};
use glam::{IVec3, Mat3, Vec3};
/// Cells to one tonne of hull.
pub const DENSITY: f32 = 8000.;
/// Equipment shuts down above HOT and recovers below COOL, in Celsius.
pub const HOT: f32 = 120.;
pub const COOL: f32 = 95.;
/// Overdrive multiplies thrust, fuel use and heat.
pub const BOOST: f32 = 2.5;
/// Heat capacity of a tonne of anything, MJ/K. Well below steel, so that a
/// ship without radiators overheats in a minute or two.
const SPECIFIC: f32 = 0.12;
/// How well the coolant loop reaches each module, MW/K.
const LOOP: f32 = 0.25;
const LOOP_CAPACITY: f32 = 10.;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    Hot,
    Dry,
}
/// Mass, and its first and second moments about the corner of the hull volume,
/// in tonnes and metres.
#[derive(Clone, Copy, Default, Debug)]
pub struct Bulk {
    pub mass: f32,
    moment: Vec3,
    spread: Mat3,
}
fn outer(a: Vec3) -> Mat3 {
    Mat3::from_cols(a * a.x, a * a.y, a * a.z)
}
impl Bulk {
    /// `at` is in cells.
    pub fn add(&mut self, mass: f32, at: Vec3) {
        let p = at * 0.05;
        self.mass += mass;
        self.moment += mass * p;
        self.spread += outer(p) * mass;
    }
    /// Center of mass in cells.
    pub fn center(&self) -> Vec3 {
        self.moment / self.mass.max(1e-3) * 20.
    }
    /// Inertia about the center of mass.
    pub fn inertia(&self) -> Mat3 {
        let c = self.center() * 0.05;
        let s = self.spread - outer(c) * self.mass;
        let trace = s.x_axis.x + s.y_axis.y + s.z_axis.z;
        // Never quite zero, so it can be inverted.
        Mat3::from_diagonal(Vec3::splat(trace + 1.)) - s
    }
}
impl Ship {
    /// Fuel that engines and thrusters can reach. Reactors keep their own.
    pub fn fuel(&self) -> f32 {
        self.shared().map(|p| p.fuel).sum()
    }
    pub fn tankage(&self) -> f32 {
        self.shared().map(|p| p.stats.get(Stat::Fuel)).sum()
    }
    fn shared(&self) -> impl Iterator<Item = &crate::ship::Pod> {
        self.pods
            .iter()
            .filter(|p| p.connected && p.system != System::Reactor)
    }
    /// Share fuel out among the tanks, by how much room they have. False if it does not
    /// all fit, and then nothing is taken.
    pub(crate) fn pour(&mut self, tonnes: f32) -> bool {
        let room = self.tankage() - self.fuel();
        if room < tonnes {
            return false;
        }
        for p in &mut self.pods {
            if p.connected && p.system != System::Reactor {
                p.fuel += (p.stats.get(Stat::Fuel) - p.fuel) * tonnes / room.max(1e-6);
            }
        }
        true
    }
    /// Take fuel for pod `i`, from the shared supply and then its own tank.
    pub(crate) fn drink(&mut self, i: usize, tonnes: f32) {
        let mut need = tonnes;
        if self.pods[i].connected {
            let pool = self.fuel();
            if pool > 0. {
                let part = (need / pool).min(1.);
                for p in &mut self.pods {
                    if p.connected && p.system != System::Reactor {
                        p.fuel -= p.fuel * part;
                    }
                }
                need -= pool * part;
            }
        }
        let p = &mut self.pods[i];
        p.fuel = (p.fuel - need.max(0.)).max(0.);
    }
    /// Megawatts from reactors, sunlight and engines right now.
    pub fn generate(&mut self, sun: Vec3) {
        let mut total = 0.;
        for p in self.pods.iter().filter(|p| p.connected && p.running()) {
            let exposure = match p.system {
                System::Reactor => 1.,
                System::Solar => sun.dot(p.normal.as_vec3()).max(0.),
                System::Engine => p.spin,
                _ => 0.,
            };
            total += exposure * p.stats.get(Stat::Power);
        }
        self.supply = total > 0.01;
        if self.supply {
            self.capacity = total;
        }
    }
    /// Hottest module and its temperature.
    pub fn hottest(&self) -> Option<(&'static str, f32)> {
        self.pods
            .iter()
            .max_by(|a, b| a.temp.total_cmp(&b.temp))
            .map(|p| (p.spec.name, p.temp))
    }
    /// Heat made and heat rejected at the 80 C rating, flat out, in MW.
    pub fn heat_budget(&self) -> (f32, f32) {
        let busy = (self.load / self.capacity.max(0.1)).min(1.);
        let mut out = (0., 0.);
        // Engines that face each other are never both working.
        let mut ways = [0f32; 6];
        for p in self.pods.iter().filter(|p| p.connected) {
            let h = p.stats.get(Stat::Heat);
            out.0 += match p.system {
                System::Reactor => h * (0.15 + 0.85 * busy),
                // Guns only heat up while firing.
                System::Railgun | System::Chaingun | System::Beam | System::Crafter => 0.,
                System::Engine => {
                    let k = (0..3).find(|&k| p.facing[k] != 0).unwrap_or(2);
                    ways[2 * k + (p.facing[k] > 0) as usize] += h;
                    0.
                }
                _ => h,
            };
            if p.system == System::Radiator {
                out.1 += p.stats.get(Stat::Cooling);
            }
        }
        out.0 += ways.chunks(2).map(|w| w[0].max(w[1])).sum::<f32>();
        out
    }
}
/// Point defense: how fast the turret swings in radians per second, how closely
/// it must bear before it counts as on target, and how long it then takes to
/// open fire.
const SWING: f32 = 1.1;
const BEARING: f32 = 0.05;
const SETTLE: f32 = 0.6;
/// Seconds it has to follow each torpedo before it may fire. At this many, one
/// launched from within about 50 m gets there first, and one from 60 m does not.
const LOCK_ON: f32 = 1.4;
/// Turrets on one ship follow torpedoes together. Each other one that works takes
/// this much off, down to the least it can be.
const SHARED: f32 = 0.07;
const QUICKEST: f32 = 0.3;
/// Seconds it takes to notice a change of course. Weaving stays ahead of it.
const NOTICE: f32 = 0.6;
/// How much wider it shoots, in radians, for each metre per second sideways by
/// which its guess is out.
const DODGE: f32 = 0.01;
/// Seconds between shots, and how far off one may go in radians.
const GUARD_CYCLE: f32 = 0.08;
const GUARD_SPREAD: f32 = 0.014;
impl Sim {
    /// Direction of the sun in ship axes.
    pub fn sun(&self) -> Vec3 {
        self.flight.attitude.inverse() * Vec3::new(1., 0.95, 0.35).normalize()
    }
    /// Weigh what is left of the ship. Needed only after the hull changes.
    pub fn weigh(&mut self) {
        let mut bulk = Bulk::default();
        for p in &mut self.ship.pods {
            p.mass = 0.1;
            if p.connected || p.terminal {
                let m = p.stats.get(Stat::Mass);
                p.mass += m;
                bulk.add(m, p.center);
            }
        }
        for b in 0..crate::BRICKS {
            if self.hull.counts[b] > 0 {
                let at = crate::brick_origin(b).as_vec3() + 4.;
                let m = self.hull.counts[b] as f32 / DENSITY;
                bulk.add(m, at);
                if let Some(i) = self.ship.tile_pod(at) {
                    self.ship.pods[i].mass += m;
                }
            }
        }
        self.bulk = bulk;
        self.muster();
    }
    /// Middle of the hull and half its size, to a few cells.
    pub fn extent(&self) -> (Vec3, Vec3) {
        let all = (0..crate::BRICKS).filter(|b| self.hull.counts[*b] > 0);
        let ends = all.map(crate::brick_origin).fold(None, |e, at| {
            let (lo, hi) = e.unwrap_or((at, at));
            Some((at.min(lo), at.max(hi)))
        });
        let (lo, hi) = ends.map_or((Vec3::ZERO, Vec3::ZERO), |(a, b)| (a.as_vec3(), b.as_vec3() + 8.));
        ((lo + hi) * 0.5, (hi - lo) * 0.5)
    }
    /// Find the center of mass and everything able to push around it.
    pub fn muster(&mut self) {
        let mut bulk = self.bulk;
        for p in self.ship.pods.iter().filter(|p| p.connected) {
            bulk.add(p.fuel, p.center);
        }
        for i in &self.items {
            // Whatever drifts free is not being pushed by the ship.
            if i.slot.is_some() {
                bulk.add(i.mass(), i.pos);
            }
        }
        for (mass, at) in self.cargo() {
            bulk.add(mass, at);
        }
        self.mass = bulk.mass;
        let (center, inertia) = (bulk.center(), bulk.inertia());
        self.flight.track(center);
        self.flight.inertia = inertia;
        let mut nozzles = Vec::new();
        for (pod, p) in self.ship.pods.iter().enumerate() {
            let id = p.spec.id;
            let arm = (p.center - center) * 0.05;
            let mut add = |kind, force: Vec3| {
                nozzles.push(Nozzle {
                    pod,
                    kind,
                    force,
                    torque: arm.cross(force),
                })
            };
            match p.system {
                System::Engine if p.lit && self.ship.live_at(Device::Propulsion, id) => {
                    let boost = self.ship.live_at(Device::Boost, id);
                    let force = p.stats.get(Stat::Thrust) * if boost { BOOST } else { 1. };
                    add(Kind::Engine, p.facing.as_vec3() * force);
                }
                System::Rcs if self.ship.live_at(Device::Rcs, id) => {
                    // A cluster pushes along its mounting face, never into it.
                    let force = p.stats.get(Stat::Rcs);
                    for axis in IVec3::AXES {
                        if axis.dot(p.normal) == 0 {
                            add(Kind::Thruster, axis.as_vec3() * force);
                            add(Kind::Thruster, axis.as_vec3() * -force);
                        }
                    }
                }
                System::Helm if self.ship.live_at(Device::Guidance, id) => {
                    for axis in Vec3::AXES {
                        for torque in [axis, -axis] {
                            nozzles.push(Nozzle {
                                pod,
                                kind: Kind::Wheel,
                                force: Vec3::ZERO,
                                torque: torque * p.stats.get(Stat::Gyro),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        self.rig.update(nozzles, bulk.mass.max(1.), inertia);
    }
    /// One tick of fuel flow and heat, given how hard everything is working.
    pub fn run_systems(&mut self) {
        let ship = &mut self.ship;
        let busy = if ship.supply && !ship.tripped {
            (ship.load / ship.capacity).min(1.)
        } else {
            0.
        };
        let live = |ship: &Ship, d, i: usize| ship.live_at(d, ship.pods[i].spec.id);
        let mut boil = 0.;
        let mut reject = 0.;
        for i in 0..ship.pods.len() {
            let p = &ship.pods[i];
            let (heat, burn) = (p.stats.get(Stat::Heat), p.stats.get(Stat::Burn));
            let work = match p.system {
                System::Reactor if p.running() => {
                    if p.connected && ship.supply {
                        busy
                    } else {
                        0.
                    }
                }
                System::Engine if live(ship, Device::Propulsion, i) => {
                    let boost = live(ship, Device::Boost, i);
                    self.rig.work(i) * if boost { BOOST } else { 1. }
                }
                System::Rcs if live(ship, Device::Rcs, i) => self.rig.work(i),
                System::Evaporator if live(ship, Device::Evaporator, i) => {
                    // No point in boiling fuel to chill a cold ship.
                    let work = ((self.coolant - 25.) / 10.).clamp(0., 1.);
                    boil += work * p.stats.get(Stat::Cooling);
                    work
                }
                System::Radiator if live(ship, Device::Radiator, i) => {
                    reject += p.stats.get(Stat::Cooling) * (self.coolant / 80.).clamp(0., 1.6);
                    0.
                }
                System::Railgun | System::Chaingun | System::Beam => {
                    (self.guns.iter().any(|g| g.pod == i && g.pulse > 0.)) as u8 as f32
                }
                System::Battery => (-p.net).max(0.) / p.stats.get(Stat::Discharge).max(0.1),
                System::Helm if live(ship, Device::Guidance, i) => 1.,
                System::PointDefense if live(ship, Device::PointDefense, i) => 1.,
                System::LifeSupport if live(ship, Device::LifeSupport, i) => 1.,
                System::Crafter => {
                    let own = |c: &&crate::ship::Circuit| {
                        c.device == Device::Crafter && c.pod == p.spec.id && c.live
                    };
                    let mw = ship.circuits.iter().find(own).map_or(0., |c| c.mw);
                    mw / p.stats.get(Stat::Draw).max(0.1)
                }
                System::Torpedo if live(ship, Device::Tube, i) => 1.,
                System::Arm if live(ship, Device::Arm, i) => 1.,
                _ => 0.,
            };
            let idle = if p.system == System::Reactor && p.running() {
                0.15
            } else {
                0.
            };
            ship.drink(i, burn * work * 0.001 * DT);
            let gain = heat * (idle + (1. - idle) * work);
            let p = &mut ship.pods[i];
            let flow = if p.connected {
                LOOP * (p.temp - self.coolant)
            } else {
                0.
            };
            // Bare skin radiates a little by itself.
            let skin = 0.002 * (p.temp - 10.);
            p.temp += (gain - flow - skin) * DT / (SPECIFIC * p.mass.max(0.4));
            self.coolant += flow * DT / LOOP_CAPACITY;
        }
        self.coolant -= (reject + boil) * DT / LOOP_CAPACITY;
        self.rejecting = reject + boil;
        self.faults();
    }
    fn faults(&mut self) {
        let pool = self.ship.fuel();
        let mut news = None;
        for p in &mut self.ship.pods {
            let thirsty = p.stats.get(Stat::Burn) > 0.;
            let reach = p.fuel + if p.connected { pool } else { 0. };
            let next = if p.temp > HOT || (p.fault == Some(Fault::Hot) && p.temp > COOL) {
                Some(Fault::Hot)
            } else if thirsty && reach <= 1e-4 {
                Some(Fault::Dry)
            } else {
                None
            };
            if next != p.fault {
                // Storage and hallways have nothing to shut down.
                if !matches!(p.system, System::None | System::Tank | System::Magazine) {
                    news = Some(match next {
                        Some(Fault::Hot) => format!("{} TOO HOT / SHUT DOWN", p.spec.name),
                        Some(Fault::Dry) => format!("{} OUT OF FUEL", p.spec.name),
                        None => format!("{} BACK ONLINE", p.spec.name),
                    });
                }
                p.fault = next;
            }
        }
        if let Some(n) = news {
            self.announce(n);
        }
    }
    /// Point defense fires at torpedoes from other ships while its circuit is
    /// on. The turret has to come round and settle first, and it aims by a guess
    /// at the course that lags behind the real one. Turrets on the same ship share
    /// the torpedoes out, and stay on the one they have.
    pub fn defend(&mut self) {
        let mut taken: Vec<u32> = Vec::new();
        let pods = self.ship.pods.iter();
        let others = pods.filter(|p| {
            p.system == System::PointDefense
                && p.rounds >= 1.
                && self.ship.live_at(Device::PointDefense, p.spec.id)
        });
        let others = others.count().saturating_sub(1);
        let lock_on = (LOCK_ON - SHARED * others as f32).max(QUICKEST);
        for i in 0..self.ship.pods.len() {
            let p = &self.ship.pods[i];
            if p.system != System::PointDefense {
                continue;
            }
            let (id, normal, muzzle) = (p.spec.id, p.normal.as_vec3(), p.muzzle());
            let target = (!self.ordnance.torpedoes.is_empty()
                && p.rounds >= 1.
                && self.ship.live_at(Device::PointDefense, id))
            .then(|| self.threat(muzzle, normal, p.mark.map(|m| m.0), &taken))
            .flatten();
            let swing = |aim: Vec3, to: Vec3| {
                let d = to - aim;
                (aim + d.clamp_length_max(SWING * DT)).normalize_or(to)
            };
            let Some(j) = target else {
                let p = &mut self.ship.pods[i];
                p.timer = SETTLE;
                p.mark = None;
                p.aim = swing(p.aim, normal);
                continue;
            };
            let from = self.global(muzzle);
            let own = self.drift(from);
            let turn = self.flight.attitude;
            let t = &self.ordnance.torpedoes[j];
            let (serial, seen, to) = (t.id, t.velocity, t.pos - from);
            taken.push(serial);
            let p = &mut self.ship.pods[i];
            let course = match p.mark {
                Some((n, v)) if n == serial => v + (seen - v) * (DT / NOTICE),
                _ => seen,
            };
            if p.mark.is_none_or(|m| m.0 != serial) {
                p.lock = lock_on;
            }
            p.lock -= DT;
            p.mark = Some((serial, course));
            let mut lead = to;
            for _ in 0..2 {
                lead = to + (course - own) * (lead.length() / SHELL);
            }
            let way = turn.inverse() * lead.normalize_or_zero();
            p.aim = swing(p.aim, way);
            if p.aim.distance(way) > BEARING {
                p.timer = SETTLE;
                continue;
            }
            let fooled = (seen - course).reject_from(to).length();
            p.timer = (p.timer - DT).max(0.);
            if p.timer > 0. || p.lock > 0. {
                continue;
            }
            p.timer += GUARD_CYCLE;
            p.rounds -= 1.;
            let dry = p.rounds < 1.;
            let aim = turn * p.aim;
            let aim = self.scatter(aim, GUARD_SPREAD + DODGE * fooled);
            let mut shot = Shot::shell(from, own + aim * SHELL, self.slot);
            shot.quiet = true;
            // Shells burst just past the target, so strays do not travel on.
            shot.life = lead.length() / SHELL * 1.1 + 2. * DT;
            self.ordnance.shots.push(shot);
            self.announce(if dry {
                "POINT DEFENSE EMPTY"
            } else {
                "POINT DEFENSE FIRING"
            });
        }
    }
}
