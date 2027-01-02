//! The station between jobs, and the trips to a wreck and back. The station is
//! the second ship while the crew is there, as a wreck is on the job. The crew's
//! own ship stays the same one throughout, with whatever is in it.
use crate::{
    bridge::Side,
    encounter::Vessel,
    flight::Flight,
    items::Item,
    modules::Stat,
    parts::{Basis, Design, HULLS},
    salvage::{Job, Worth, WRECKS},
    ship::Role,
    sim::{Mode, Sim, DT},
    journey::Kind,
    story::Goal,
};
use glam::{IVec3, Quat, Vec3};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    Station,
    Wreck,
}
/// A wreck on offer.
#[derive(Clone, Copy, Debug)]
pub struct Contract {
    pub number: u32,
    /// The kind of ship it was.
    pub name: &'static str,
    /// Parts that would fetch extra if they still worked, and how much.
    pub parts: usize,
    pub value: f32,
    /// Paid for beating the crew of a hostile ship. Nothing for a wreck.
    pub bounty: f32,
    /// What the gold in her storeroom would fetch.
    pub loot: f32,
    /// Containers to deliver. Nothing for anything else.
    pub freight: usize,
    /// Tonnes of each metal in an asteroid. Nothing for a ship.
    pub metals: crate::asteroid::Metals,
}
impl Contract {
    /// Whether it is an asteroid.
    pub fn rock(&self) -> bool {
        crate::asteroid::mined(self.number)
    }
    /// What it is about, in a few words.
    pub fn title(&self) -> String {
        if self.bounty > 0. {
            format!("BOUNTY ON A {}", self.name)
        } else if self.freight > 0 {
            format!("DELIVERY OF {}", self.name)
        } else if self.rock() {
            self.name.to_owned()
        } else {
            format!("WRECK OF A {}", self.name)
        }
    }
}
/// What hangs on the board of a station.
#[derive(Clone, Copy, Debug)]
pub enum Post {
    Job(Contract),
    /// A scenario, by number.
    Task(usize),
}
/// How the crew's ship is tied up.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Dock {
    Held,
    /// Let go, but not yet out of the way.
    Free,
    Away,
    /// Clamps bring it in: share of the way done, and where from.
    Pull(f32, Vec3, Quat),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leg {
    /// Counting down with the nose coming around.
    Spool,
    Burn,
    Transit,
    Brake,
}
/// On the way from one place to the other.
#[derive(Clone, Copy, Debug)]
pub struct Trip {
    pub leg: Leg,
    /// Seconds into it.
    pub t: f32,
    /// Where it was meant to go, whatever happens on the way.
    pub goal: crate::story::Goal,
    /// Where this leg begins, or for the last one where it ends.
    at: (Vec3, Quat),
    aim: Quat,
    pub arrived: bool,
    /// Through a wormhole, and not by burning fuel.
    pub pass: Option<crate::wormhole::Pass>,
}
/// How many contracts the board shows, the first row of the first, and how many
/// rows each takes.
pub const OFFERS: usize = 5;
pub const BOARD: (usize, usize) = (2, 3);
/// How close to the exit counts as there, and the radius of the ring around it on the screens.
const REACH: f32 = 30.;
pub const RING: f32 = 22.;
/// Metres to the ring from where a ship arrives, at least, and where somebody is in the way.
const OUT: f32 = 120.;
const PAST: f32 = 400.;
/// Seconds that it takes to leave while those who are in the way are after the crew, and
/// how close they have to be for that.
const JAMMED: f32 = 20.;
const JAM: f32 = 500.;
/// Clear space around a ring, and how large a station is.
const CLEAR: f32 = 40.;
const WORKS: f32 = 95.;
/// The ring from the berth, and from where a ship arrives at a wreck, as long as nobody has
/// picked where it leads.
const EXIT: Vec3 = Vec3::new(0., 0., -150.);
const WAY_HOME: Vec3 = Vec3::new(-105., 12., 45.);
/// Where a ship arrives, from its berth.
const ARRIVAL: Vec3 = Vec3::new(0., 0., -80.);
/// Clear space between a berthed ship and the station.
const GAP: f32 = 2.5;
/// Metres from the berth at which a ship has left, and the size of the area
/// beside it from which the clamps bring it in.
const LEFT: f32 = 60.;
const NEAR: f32 = 30.;
pub(crate) const ASIDE: Vec3 = Vec3::new(14., 0., 0.);
const SLOW: f32 = 12.;
const PULL: f32 = 6.;
/// Seconds that each leg takes, and the seconds before a trip that was called
/// off can start again.
pub const SPOOL: f32 = 4.;
const BURN: f32 = 4.;
const TRANSIT: f32 = 3.;
const BRAKE: f32 = 6.;
const AGAIN: f32 = 6.;
/// Metres per second squared on the way out, and the speed on arrival.
const PUSH: f32 = 60.;
const RUSH: f32 = 260.;
/// The largest ship design that can be ordered, in bytes.
const PAPER: usize = 1 << 14;
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// Level, with the nose pointing along `way`.
fn heading(way: Vec3) -> Quat {
    let right = way.cross(Vec3::Y).normalize_or(Vec3::X);
    let up = right.cross(way);
    Quat::from_mat3(&glam::Mat3::from_cols(right, up, -way)).normalize()
}
/// Where a ship lies beside the station, with its airlock toward the station's
/// if it has one.
fn berth(port: Side, own: Side) -> (Vec3, Quat) {
    let ours = port.door().expect("an airlock").at;
    let ours = (ours - port.pivot) * 0.05;
    let edge = port.shell.iter().map(|b| b.x + 8).max().unwrap_or(0) as f32;
    let edge = (edge - port.pivot.x) * 0.05;
    let hatch = own.door();
    let turn = match hatch.map(|h| h.out) {
        // On its side, with the roof or the belly toward the station.
        Some(out) if out.y != 0 => {
            let half = std::f32::consts::FRAC_1_SQRT_2;
            Quat::from_xyzw(0., 0., half * out.y as f32, half)
        }
        Some(out) => (0..4)
            .map(Basis::of)
            .find(|b| b.apply(out) == IVec3::NEG_X)
            .map_or(Quat::IDENTITY, |b| b.quat()),
        None => Quat::IDENTITY,
    };
    let from = |p: Vec3| turn * (p - own.pivot) * 0.05;
    let near = |b: &IVec3| from(b.as_vec3() + 4.).x - 0.2;
    let side = own.shell.iter().map(near).fold(f32::INFINITY, f32::min);
    let off = hatch.map_or(Vec3::ZERO, |h| from(h.at));
    let pos = Vec3::new(edge + GAP - side, ours.y - off.y, ours.z - off.z);
    (pos, turn)
}
/// The station behind a wormhole, which takes too long to build to do that on the way
/// through. It is the same whoever builds it.
static AHEAD: std::sync::Mutex<Option<(u32, std::thread::JoinHandle<Sim>)>> = std::sync::Mutex::new(None);
const GATE: (&str, &str) = (include_str!("../ships/station.txt"), "WARP GATE STATION");
/// The smaller ones on the way, and those that only have fuel.
const WAY: &str = include_str!("../ships/waystation.txt");
const PUMP: &str = include_str!("../ships/fuel_depot.txt");
pub(crate) fn build_ahead(seed: u32) {
    let mut ahead = AHEAD.lock().unwrap();
    if ahead.as_ref().is_none_or(|a| a.0 != seed) {
        *ahead = Some((seed, std::thread::spawn(move || {
            let s = gate_installation(GATE.0, seed);
            // Kept for whoever asks next.
            s.design.as_ref().map(crate::works::of);
            s
        })));
    }
}
fn gate_station(seed: u32) -> Sim {
    let ahead = AHEAD.lock().unwrap().take_if(|a| a.0 == seed);
    let built = ahead.and_then(|a| a.1.join().ok());
    built.unwrap_or_else(|| gate_installation(GATE.0, seed))
}
/// The one where every run begins. Only there the miners' guild has an office, in the first
/// unit that it fits in.
fn first_station(seed: u32) -> Sim {
    gate_installation(&GATE.0.replacen("LOT_MEDIUM", "GUILD_OFFICE", 1), seed)
}
fn gate_installation(text: &str, seed: u32) -> Sim {
    let mut s = installation(text, GATE.1, seed);
    s.plan_rooms();
    s
}
/// A place that stays where it is, with everything running.
pub(crate) fn installation(text: &str, name: &'static str, seed: u32) -> Sim {
    let mut design = Design::read(text).expect("a place to build");
    crate::lots::let_out(&mut design, seed);
    let mut s = Sim::furnish(&design, false);
    s.name = name;
    s.mine = false;
    s.slot = 1;
    for p in &mut s.ship.pods {
        let power = p.stats.get(Stat::Power);
        p.stats.set(Stat::Power, power * 20.);
        p.stats.set(Stat::Heat, 0.);
        p.stats.set(Stat::Burn, 0.);
    }
    s.flight.pos = Vec3::ZERO;
    s
}
pub(crate) fn wreck_offer(round: u32, k: u32) -> Contract {
    let n = WRECKS.len() as u32;
    // A smaller and a larger one each time.
    let kind = (round + k * n / 2) % n;
    let name = WRECKS[kind as usize];
    let text = HULLS.iter().find(|p| p.0 == name).expect("a wreck").1;
    let design = Design::from_text(text).expect("a wreck");
    let prices: Vec<f32> = design.modules().map(|m| m.price).collect();
    Contract {
        number: 1 + kind + n * round,
        name,
        parts: prices.iter().filter(|p| **p > 0.).count(),
        value: prices.iter().sum(),
        bounty: 0.,
        loot: 0.,
        freight: 0,
        metals: Default::default(),
    }
}
/// Bays of the station, by module.
pub const BUYER: &str = "TRADE_BAY";
const YARD: &str = "SHIPYARD_BAY";
impl Sim {
    /// The beginning of a run: a crew in the hall of a station, with their ship
    /// outside.
    pub fn station(design: &Design, seed: u32, two: bool) -> Self {
        let mut a = Self::with_crew(design, two);
        for p in &mut a.ship.pods {
            p.fuel = p.stats.get(Stat::Fuel);
        }
        a.job = Some(Job::new(seed));
        a.moor();
        a.exchange(1);
        a.velocity = Vec3::ZERO;
        a.head = Quat::IDENTITY;
        a.pos = a.ship.pods[0].mount.spawn.unwrap_or(a.pos);
        let run = a.run().expect("a run");
        let last = run.systems[run.goal_system()].name;
        let text = format!("MAKE YOUR WAY TO {last}   /   PICK THE NEXT PLACE ON THE MAP OF YOUR SHIP");
        a.message = text.clone();
        a.remaining = 9.;
        if let Some(m) = &mut a.mate {
            m.slot = a.slot;
            m.pos = a.pos + Vec3::X * 16.;
            m.head = a.head;
            m.message = text;
            m.remaining = 9.;
        }
        a
    }
    pub fn at_station(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.place == Place::Station)
    }
    /// Whether that is only a place with fuel, and nobody there.
    pub fn at_pump(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.place == Place::Station && j.run.stops[j.run.at].kind == Kind::Fuel)
    }
    /// Whether this crew member is on the station itself.
    pub fn on_station_deck(&self) -> bool {
        self.at_station() && self.slot == 1
    }
    pub fn trip(&self) -> Option<&Trip> {
        self.job.as_ref()?.trip.as_ref()
    }
    /// Under way, with nothing for anyone to do but hold on.
    pub fn under_way(&self) -> bool {
        self.trip().is_some_and(|t| t.leg != Leg::Spool)
    }
    /// Whether something other than the helm moves the ship.
    pub(crate) fn guided(&self) -> bool {
        let pulled = |j: &Job| j.place == Place::Station && matches!(j.dock, Dock::Pull(..));
        self.trip().is_some() || self.job.as_ref().is_some_and(pulled)
    }
    /// Whether nothing can push the ship in front: the station itself, and the
    /// crew's ship while the clamps have it or a trip carries it along.
    pub(crate) fn fixed(&self) -> bool {
        let held = |j: &Job| j.place == Place::Station && j.dock == Dock::Held;
        match self.slot {
            0 => self.guided() || self.job.as_ref().is_some_and(held),
            _ => self.at_station() || self.at_depot() || self.stone,
        }
    }
    /// Metres per second, for show.
    pub fn trip_speed(&self) -> f32 {
        self.trip().map_or(0., |t| match t.leg {
            Leg::Burn if t.pass.is_some() => t.pass.map_or(0., |p| p.speed_in(t.t)),
            Leg::Brake if t.pass.is_some() => t.pass.map_or(0., |p| p.speed_out(t.t)),
            Leg::Spool => t.pass.map_or(0., |p| p.drifting(t.t)),
            Leg::Burn => PUSH * t.t,
            Leg::Transit => PUSH * BURN,
            Leg::Brake => {
                let left = 1. - t.t / BRAKE;
                RUSH * left * left
            }
        })
    }
    /// Direction of travel among the stars.
    pub fn trip_way(&self) -> Vec3 {
        self.trip().map_or(Vec3::NEG_Z, |t| t.aim * Vec3::NEG_Z)
    }
    /// Metres still to go while braking.
    pub fn trip_left(&self) -> f32 {
        let left = |t: &Trip| {
            let u = 1. - t.t / BRAKE;
            match t.pass {
                Some(p) => p.outward(p.slow) - p.outward(t.t),
                None => RUSH * BRAKE / 3. * u * u * u,
            }
        };
        self.trip().map_or(0., left)
    }
    /// Flight of the crew's own ship, from wherever this crew member is.
    fn own_flight(&mut self) -> Option<&mut Flight> {
        if self.slot == 0 {
            return Some(&mut self.flight);
        }
        self.other.as_mut().map(|o| &mut o.flight)
    }
    /// Pieces that go where the crew's ship goes: clamped or adrift in a hold, or
    /// in the grip of the arm.
    pub(crate) fn pieces_aboard(&self) -> Vec<u32> {
        let (flight, ship, arm) = match &self.other {
            Some(o) if self.slot != 0 => (&o.flight, &o.ship, &o.arm),
            _ => (&self.flight, &self.ship, &self.arm),
        };
        let gripped = arm.as_ref().and_then(|a| match a.hold?.what {
            crate::arm::Held::Piece(id) => Some(id),
            _ => None,
        });
        let holds: Vec<_> = ship.pods.iter().filter_map(|p| p.hold).collect();
        let all = self.debris.bodies.iter().filter(|b| match b.rest {
            Some((slot, ..)) => slot == 0,
            None => {
                let c = b.relative(flight).0;
                let within = |(a, z): &(IVec3, IVec3)| {
                    c.cmpge(a.as_vec3()).all() && c.cmple(z.as_vec3() + 1.).all()
                };
                gripped == Some(b.id)
                    || holds.iter().any(within)
                    || b.drone && ship.tile_pod(c).is_some()
            }
        });
        all.map(|b| b.id).collect()
    }
    /// Put the crew's ship somewhere, at rest, along with what is in it. Whatever
    /// moves about in there keeps doing so.
    pub(crate) fn place_ship(&mut self, pos: Vec3, attitude: Quat) {
        let Some(f) = self.own_flight() else { return };
        let old = (f.pos, f.attitude);
        let (velocity, omega) = (f.velocity, f.omega);
        if (old, velocity, omega) == ((pos, attitude), Vec3::ZERO, Vec3::ZERO) {
            return;
        }
        let load = self.pieces_aboard();
        let f = self.own_flight().unwrap();
        (f.pos, f.attitude) = (pos, attitude);
        f.velocity = Vec3::ZERO;
        f.omega = Vec3::ZERO;
        let turn = (attitude * old.1.inverse()).normalize();
        let bodies = self.debris.bodies.iter_mut();
        for b in bodies.filter(|b| load.contains(&b.id)) {
            let from = b.pos - old.0;
            b.velocity = turn * (b.velocity - velocity - omega.cross(from));
            b.spin = turn * (b.spin - omega);
            b.pos = pos + turn * from;
            b.rotation = (turn * b.rotation).normalize();
        }
    }
    /// Everything nearby makes way for another ship, which is number 1. The crew has to
    /// be on its own.
    pub(crate) fn meet(&mut self, next: Vessel) {
        for slot in self.slots_beside() {
            self.dismiss(slot);
            self.nav.forget(slot);
        }
        self.join(next);
        // Nobody has looked at this one yet.
        self.nav.scan = None;
    }
    /// One more ship is here, in the place of whatever had its number.
    pub(crate) fn join(&mut self, next: Vessel) {
        let slot = next.slot;
        self.admit(next);
        self.nav.forget(slot);
        for o in self.others_mut() {
            o.nav.forget(slot);
        }
    }
    /// Swap whatever is nearby for the station, and find a berth. The crew has to
    /// be on their own ship.
    pub(crate) fn moor(&mut self) {
        let job = self.job.as_mut().expect("a job");
        // Only those at the gates have a yard.
        let seed = job.run.place();
        let mut next = Vessel::from(match job.run.stops[job.run.at].kind {
            Kind::Gate if (job.run.here, job.run.at) == (0, 0) => first_station(seed),
            Kind::Gate => gate_station(seed),
            Kind::Fuel => installation(PUMP, "FUEL DEPOT", seed),
            _ => installation(WAY, "STATION", seed),
        });
        if let Some(items) = job.locker.take() {
            next.items = items;
        }
        job.place = Place::Station;
        job.offers.clear();
        job.mounts.clear();
        job.dock = Dock::Held;
        job.bridge = Default::default();
        let pump = self.at_pump();
        if !pump {
            let job = self.job.as_mut().unwrap();
            job.offers = job.run.board().into_iter().map(Post::Job).collect();
            self.post_tasks();
        }
        self.meet(next);
        self.find_berth();
        self.visit(|s| {
            s.service();
            s.peace = true;
        });
        self.begin_always();
        let (pos, turn) = self.job.as_ref().unwrap().berth;
        self.place_ship(pos, turn);
        // There is nothing but fuel to be had there. Carts and crates are at the next station.
        if !pump {
            self.service();
            self.fit_cart();
            self.receive_crates();
        }
    }
    pub fn find_berth(&mut self) {
        let Some((port, own)) = self.sides() else {
            return;
        };
        let middles = (port.pivot, own.pivot);
        let place = berth(port, own);
        let job = self.job.as_mut().expect("a job");
        (job.berth, job.middles) = (place, middles);
        (job.gate, job.ringed) = (place.0 + EXIT, None);
    }
    /// Charge and cooling from the station.
    fn service(&mut self) {
        // New drones for old.
        self.fleet.fitted = false;
        // The crew pays for its own.
        let sold = self.slot == 0;
        for p in &mut self.ship.pods {
            if !sold || p.system == crate::modules::System::Reactor {
                p.fuel = p.stats.get(Stat::Fuel);
            }
            p.charge = p.spec.capacity;
            p.temp = 20.;
        }
        self.restock_suits();
        self.coolant = 20.;
        self.fires.clear();
        self.soot.clear();
        for i in &mut self.items {
            (i.fill, i.wire) = (None, None);
        }
        for u in &mut self.units {
            u.left = u.full();
        }
    }
    /// One tick of the station or the trip. Runs last, so that nothing else has
    /// moved the ship since.
    pub(crate) fn step_voyage(&mut self) {
        let Some(job) = &mut self.job else { return };
        job.hush = (job.hush - DT).max(0.);
        let place = job.place;
        if place == Place::Station {
            // Whatever bumps into it, the station stays where it is.
            let f = if self.slot == 1 {
                Some(&mut self.flight)
            } else {
                self.other.as_mut().map(|o| &mut o.flight)
            };
            if let Some(f) = f {
                f.pos = Vec3::ZERO;
                f.attitude = Quat::IDENTITY;
                f.velocity = Vec3::ZERO;
                f.omega = Vec3::ZERO;
            }
        }
        self.step_wormhole();
        if self.job.as_ref().unwrap().trip.is_some() {
            self.step_trip();
            return;
        }
        if place == Place::Station {
            self.step_dock();
        }
        let through = place == Place::Station && self.leaves_through();
        self.place_ring();
        let near = match through {
            true => self.at_wormhole() && self.wormhole().is_some_and(|w| w.open >= 1.),
            false => self.ship_at().distance(self.job.as_ref().unwrap().gate) < REACH,
        };
        if near && self.job.as_ref().unwrap().hush <= 0. && self.departure().is_ok() {
            self.depart();
        }
    }
    /// Put the ring on the side that the next place is really on, beyond whatever is there.
    /// It stays where it is until the crew picks another one.
    pub(crate) fn place_ring(&mut self) {
        let Some(job) = &self.job else { return };
        let (goal, station) = (self.goal(), job.place == Place::Station);
        if self.leaves_through() {
            let at = self.wormhole_at();
            let job = self.job.as_mut().unwrap();
            (job.gate, job.ringed) = (at, None);
            return;
        }
        if job.trip.is_some() || goal.is_some() && job.ringed == goal {
            return;
        }
        let Some(k) = self.next_stop() else {
            if station {
                let job = self.job.as_mut().unwrap();
                (job.gate, job.ringed) = (job.berth.0 + EXIT, None);
            }
            return;
        };
        let way = job.run.way_to(k);
        let mut big: Vec<(Vec3, f32)> = Vec::new();
        if station {
            big.push((Vec3::ZERO, WORKS));
            if self.has_wormhole() {
                big.push((self.wormhole_at(), crate::wormhole::sizes().1));
            }
        } else {
            let all = self.others().filter(|o| o.slot != 0).map(|o| o.flight.pos);
            big.extend(all.chain((self.slot != 0).then_some(self.flight.pos)).map(|p| (p, 25.)));
        }
        let mut far = if self.stopped() { PAST } else { OUT };
        for (p, r) in big {
            let along = p.dot(way);
            if along + r > 0. && (p - way * along).length() < r + RING + CLEAR {
                far = far.max(along + r + RING + CLEAR);
            }
        }
        let job = self.job.as_mut().unwrap();
        (job.gate, job.ringed) = (way * far, goal);
    }
    /// Whether an enemy who has stopped the crew on its way is close enough to keep the drive
    /// from charging as fast as it should.
    pub fn jammed(&self) -> bool {
        let at = |n: usize| if n == self.slot { Some(self.flight.pos) } else { self.vessel(n).map(|o| o.flight.pos) };
        let near = |n: usize| at(n).is_some_and(|p| p.distance(self.ship_at()) < JAM) && !self.crippled(n);
        self.stopped() && self.fights().any(|f| !f.won && near(f.slot))
    }
    /// Seconds until the ship leaves, once it is about to.
    pub fn leaves_in(&self) -> Option<f32> {
        let t = self.trip().filter(|t| t.leg == Leg::Spool)?;
        Some((SPOOL - t.t) * if self.jammed() { JAMMED / SPOOL } else { 1. })
    }
    /// How the ship is turned that somebody has stopped on its way: toward where it was
    /// going, with them in between. They count places from there.
    pub(crate) fn onward(&self) -> Quat {
        let Some(job) = &self.job else { return Quat::IDENTITY };
        match job.story.next {
            Some(Goal::Stop(k)) if k < job.run.stops.len() => heading(job.run.way_to(k)),
            _ => Quat::IDENTITY,
        }
    }
    /// Whether the way on from here is a wormhole, rather than a jump.
    pub fn leaves_through(&self) -> bool {
        matches!(self.goal(), Some(Goal::Warp(_))) && self.has_wormhole()
    }
    /// Everybody's ship, mode, and place in it.
    pub(crate) fn everyone(&self) -> impl Iterator<Item = (usize, Mode, Vec3)> + '_ {
        // Nobody waits for the dead.
        let mate = self.mate.iter().filter(|m| !m.crew.lost);
        let mate = mate.map(|m| (m.slot, m.mode, m.pos));
        let own = (!self.crew.lost).then_some((self.slot, self.mode, self.pos));
        own.into_iter().chain(mate)
    }
    /// Fuel and cargo move the middle of a ship, but its airlock has to stay where it is.
    fn keep_berth(&mut self) {
        let Some((port, own)) = self.sides() else { return };
        let now = (port.pivot, own.pivot);
        let job = self.job.as_mut().unwrap();
        let (port, own) = (now.0 - job.middles.0, now.1 - job.middles.1);
        job.berth.0 += (job.berth.1 * own - port) * 0.05;
        job.middles = now;
    }
    fn step_dock(&mut self) {
        self.keep_berth();
        let mut pushed = false;
        self.each_crew(|s| {
            if s.slot == 0 && s.mode == Mode::Console(Role::Bridge) {
                pushed |= s.input.axes != Vec3::ZERO;
            }
        });
        let clear = self.step_bridge();
        let job = self.job.as_mut().unwrap();
        let (berth, dock) = (job.berth, job.dock);
        if dock == Dock::Held && pushed && !clear && !job.bridge.leaving {
            let taken = self.bridge_taken();
            self.job.as_mut().unwrap().bridge.leaving = !taken;
            let text = if taken {
                "SOMEBODY IS IN THE AIRBRIDGE"
            } else {
                "AIRBRIDGE COMING IN   /   CLAMPS LET GO IN A MOMENT"
            };
            if !self.at_pump() {
                self.each_crew(|s| s.notify(text));
            }
        }
        let Some(f) = self.own_flight() else { return };
        let (pos, attitude, speed) = (f.pos, f.attitude, f.velocity.length());
        let off = berth.0 + ASIDE - pos;
        if dock == Dock::Away && off.length() < NEAR && speed >= SLOW {
            self.each_crew(|s| {
                if s.remaining <= 0. {
                    s.notify(format!("TOO FAST FOR THE CLAMPS   /   SLOW DOWN TO {SLOW:.0} M/S"));
                }
            });
        }
        let next = match dock {
            Dock::Held if clear => {
                self.each_crew(|s| s.notify("CLAMPS RELEASED   /   FLY OUT TO THE EXIT"));
                Dock::Free
            }
            Dock::Held => {
                self.place_ship(berth.0, berth.1);
                Dock::Held
            }
            // They only take hold again once it has really been away.
            Dock::Free if pos.distance(berth.0) > LEFT => Dock::Away,
            Dock::Away if off.length() < NEAR && speed < SLOW => {
                // Another airlock may be the best one by now.
                self.find_berth();
                self.aboard(0, |s| s.shut_out());
                self.each_crew(|s| s.notify("THE CLAMPS HAVE YOU   /   BRINGING YOU IN"));
                Dock::Pull(0., pos, attitude)
            }
            Dock::Pull(t, from, turn) => {
                let t = t + DT / PULL;
                // Around to the side first, and then straight in.
                let wait = berth.0 + ASIDE;
                let aside = from.distance(berth.0) > 6.;
                let at = match aside {
                    true if t < 0.6 => from.lerp(wait, smooth(t / 0.6)),
                    true => wait.lerp(berth.0, smooth((t - 0.6) / 0.4)),
                    false => from.lerp(berth.0, smooth(t)),
                };
                self.place_ship(at, turn.slerp(berth.1, smooth(t / 0.6)).normalize());
                if t < 1. {
                    Dock::Pull(t, from, turn)
                } else {
                    self.place_ship(berth.0, berth.1);
                    let pump = self.at_pump();
                    self.aboard(0, |s| {
                        s.shut_out();
                        if !pump {
                            s.service();
                        }
                    });
                    let before = self.tanks().0;
                    let bill = self.refuel();
                    let tonnes = self.tanks().0 - before;
                    if pump {
                        self.job.as_mut().unwrap().dock = Dock::Held;
                        return self.each_crew(|s| {
                            s.notify(format!("{tonnes:.1} T OF FUEL FOR {bill:.0} CR   /   FLY FORWARD TO LEAVE"));
                            s.remaining = 6.;
                        });
                    }
                    let new = self.job.as_mut().unwrap().run.listen();
                    let found = match new {
                        0 => String::new(),
                        1 => "   /   ITS BEACONS SHOW 1 NEW PLACE".into(),
                        n => format!("   /   ITS BEACONS SHOW {n} NEW PLACES"),
                    };
                    self.each_crew(|s| {
                        s.notify(format!("DOCKED   /   {tonnes:.1} T OF FUEL FOR {bill:.0} CR{found}"));
                        s.remaining = if new > 0 { 9. } else { 6. };
                    });
                    self.regenerate();
                    Dock::Held
                }
            }
            other => other,
        };
        self.job.as_mut().unwrap().dock = next;
    }
    /// What still keeps the crew from leaving through the ring.
    pub fn departure(&self) -> Result<(), &'static str> {
        if self.job.is_none() {
            return Err("NOWHERE TO GO");
        }
        if self.goal().is_none() {
            return Err("PICK THE NEXT PLACE ON THE MAP AT THE SENSOR STATION");
        }
        self.held_up()?;
        let ship = match &self.other {
            Some(o) if self.slot != 0 => &o.ship,
            _ => &self.ship,
        };
        let aboard = |p: Vec3| ship.tile_pod(p).is_some();
        if !self.everyone().all(|(slot, _, p)| slot == 0 && aboard(p)) {
            return Err("SOMEBODY IS NOT ABOARD");
        }
        let at = |r: Role| self.everyone().any(|c| c.1 == Mode::Console(r));
        if !at(Role::Bridge) {
            return Err("SOMEBODY HAS TO BE AT THE HELM");
        }
        // Small ships may not have a chair for everyone.
        let strap = |r: Role| {
            matches!(
                r,
                Role::Bridge
                    | Role::Nav
                    | Role::Arm
                    | Role::Weapons
                    | Role::Drone
                    | Role::Passenger
            )
        };
        let pods = ship.pods.iter().filter(|p| p.terminal);
        let chairs: usize = pods
            .map(|p| {
                let more = p.mount.seats.iter().flatten().count();
                if more > 0 {
                    return more;
                }
                let seat = strap(p.spec.role);
                seat as usize + p.mount.nav.is_some() as usize
            })
            .sum();
        let seated = self.everyone().filter(|c| match c.1 {
            Mode::Console(r) => strap(r),
            Mode::Suit => false,
        });
        if seated.count() < chairs.min(self.everyone().count()) {
            return Err("EVERYBODY HAS TO BE SEATED AND STRAPPED IN");
        }
        Ok(())
    }
    fn depart(&mut self) {
        let job = self.job.as_ref().unwrap();
        let way = match job.place {
            Place::Station => self.next_stop().map_or(EXIT, |k| job.run.way_to(k)),
            Place::Wreck => job.gate,
        };
        let Some(goal) = self.goal() else { return };
        let pass = self.leaves_through().then(|| self.way_through());
        let aim = heading(if pass.is_some() { -crate::wormhole::frame().1[2] } else { way.normalize() });
        let Some(f) = self.own_flight() else { return };
        let at = (f.pos, f.attitude);
        f.goal = None;
        self.job.as_mut().unwrap().trip = Some(Trip {
            leg: Leg::Spool,
            goal,
            t: 0.,
            at,
            aim,
            arrived: false,
            pass,
        });
        self.each_crew(|s| s.notify("STRAPPED IN   /   STAND UP TO CALL IT OFF"));
    }
    fn step_trip(&mut self) {
        let Some(mut trip) = self.job.as_mut().and_then(|j| j.trip.take()) else {
            return;
        };
        let slow = trip.leg == Leg::Spool && self.jammed();
        trip.t += if slow { DT * SPOOL / JAMMED } else { DT };
        let way = trip.aim * Vec3::NEG_Z;
        let mut next = None;
        match trip.leg {
            Leg::Spool => {
                if self.departure().is_err() {
                    self.job.as_mut().unwrap().hush = AGAIN;
                    self.each_crew(|s| s.notify("DEPARTURE CALLED OFF"));
                    return;
                }
                let turn = trip.at.1.slerp(trip.aim, smooth(trip.t / SPOOL * 1.2));
                let drift = trip.pass.map_or(Vec3::ZERO, |p| p.caught(trip.t));
                self.place_ship(trip.at.0 + drift, turn.normalize());
                if trip.t >= SPOOL {
                    next = Some(Leg::Burn);
                    match trip.pass {
                        Some(_) => trip.pass = Some(self.way_through()),
                        None => self.burn_jump(),
                    }
                    // It would come along otherwise.
                    let arm = self.arm.as_mut();
                    if let Some(a) = arm {
                        if a.hold.is_some_and(|h| matches!(h.what, crate::arm::Held::Ship(_))) {
                            a.hold = None;
                        }
                    }
                }
            }
            Leg::Burn if trip.pass.is_some() => {
                let pass = trip.pass.unwrap();
                self.go_in(&pass, trip.t, trip.aim);
                if trip.t >= pass.time {
                    // In the middle of the throat the places are traded. What is seen stays
                    // as it was, since both sides were there all along.
                    let run = self.run().expect("a run");
                    let back = (run.here, run.at);
                    self.arrive(trip.goal);
                    trip.arrived = true;
                    trip.aim = Self::turned_through(trip.aim);
                    self.job.as_mut().unwrap().wormhole = crate::wormhole::Wormhole { open: 1., to: back };
                    self.come_out(&pass, 0., trip.aim);
                    next = Some(Leg::Brake);
                }
            }
            Leg::Burn => {
                let far = 0.5 * PUSH * trip.t * trip.t;
                self.place_ship(trip.at.0 + way * far, trip.aim);
                if trip.t >= BURN {
                    next = Some(Leg::Transit);
                }
            }
            Leg::Transit => {
                // The screen goes dark first, since this takes a moment.
                if !trip.arrived && trip.t > 0.4 {
                    trip.arrived = true;
                    let goal = self.arrive(trip.goal);
                    trip.at = goal;
                    trip.aim = trip.at.1;
                    let far = RUSH * BRAKE / 3.;
                    self.place_ship(trip.at.0 - trip.aim * Vec3::NEG_Z * far, trip.aim);
                }
                if trip.t >= TRANSIT {
                    next = Some(Leg::Brake);
                }
            }
            Leg::Brake => {
                let u = (1. - trip.t / BRAKE).max(0.);
                let far = RUSH * BRAKE / 3. * u * u * u;
                match trip.pass {
                    Some(p) => self.come_out(&p, trip.t, trip.aim),
                    None => self.place_ship(trip.at.0 - way * far, trip.aim),
                }
                if trip.t >= trip.pass.map_or(BRAKE, |p| p.slow) {
                    let place = self.job.as_ref().unwrap().place;
                    let foes = self.fights().filter(|f| !f.won).count();
                    let rock = self.mining_here();
                    let haul = self.haul().filter(|h| h.here).map(|h| h.unloading);
                    let pump = self.at_pump();
                    let loads = self.haul().is_some_and(|h| h.crates.len() > h.had);
                    let (empty, nothing) = (self.carrying() == 0, self.others().next().is_none());
                    self.place_ring();
                    let story = self.arrival();
                    self.each_crew(|s| {
                        s.notify(match place {
                            _ if story.is_some() => story.unwrap(),
                            Place::Station if pump => "FUEL DEPOT AHEAD   /   FLY IN BESIDE IT TO FILL UP",
                            Place::Station => "STATION AHEAD   /   FLY IN BESIDE IT TO DOCK",
                            Place::Wreck if foes > 1 => "HOSTILE SHIPS AHEAD   /   MAN THE GUNS",
                            Place::Wreck if foes > 0 => "HOSTILE SHIP AHEAD   /   MAN THE GUNS",
                            Place::Wreck if nothing => "NOTHING LEFT HERE   /   PICK THE NEXT PLACE ON THE MAP",
                            Place::Wreck if haul == Some(true) && empty => "OUTPOST AHEAD",
                            Place::Wreck if haul == Some(false) && !loads => "FREIGHT DEPOT AHEAD   /   ITS RACKS ARE EMPTY",
                            Place::Wreck if haul == Some(false) => {
                                "FREIGHT DEPOT AHEAD   /   LOAD THE CONTAINERS WITH AN ARM OR A DRONE"
                            }
                            Place::Wreck if haul == Some(true) => {
                                "OUTPOST AHEAD   /   PUT THE CONTAINERS ON ITS RACKS"
                            }
                            Place::Wreck if rock => "ASTEROID AHEAD   /   BRING HER IN CLOSE",
                            Place::Wreck => "WRECK AHEAD   /   BRING HER IN CLOSE",
                        });
                        s.remaining = 7.;
                    });
                    return;
                }
            }
        }
        if let Some(leg) = next {
            trip.leg = leg;
            trip.t = 0.;
        }
        self.job.as_mut().unwrap().trip = Some(trip);
    }
    /// The crew is away from the station, and what lies about there waits.
    pub(crate) fn quit_station(&mut self) {
        self.keep_spares();
        self.forward_crates();
        // Whatever else was left lying about there stays.
        let items = self.other.as_mut().map(|o| std::mem::take(&mut o.items));
        self.job.as_mut().unwrap().locker = items;
        self.park_cart();
        self.foes.retain(|f| f.rides);
    }
    /// Trade one place for the other. Returns where the ship comes to rest.
    fn arrive(&mut self, goal: Goal) -> (Vec3, Quat) {
        self.carry_dead();
        let load = self.pieces_aboard();
        self.debris.bodies.retain(|b| load.contains(&b.id));
        self.ordnance.clear();
        // Freight that was left floating outside.
        while let Some(i) = (0..self.items.len()).find(|&i| {
            let held = self.carry == Some(i)
                || self.mate.as_ref().is_some_and(|m| m.carry == Some(i))
                || self.arm.as_ref().is_some_and(|a| {
                    let own = crate::arm::Held::Item(self.items[i].id);
                    a.hold.is_some_and(|h| h.what == own)
                });
            let adrift = self.items[i].slot.is_none();
            adrift && !held && self.ship.tile_pod(self.items[i].pos).is_none()
        }) {
            self.remove_item(i);
        }
        self.lock = None;
        self.follow = false;
        self.flight.goal = None;
        match self.job.as_ref().expect("a job").place {
            Place::Station => self.quit_station(),
            Place::Wreck => self.leave_wreck(),
        }
        let rest = (Vec3::ZERO, Quat::IDENTITY);
        // Somebody may be waiting for them on the way.
        let stop = match goal {
            Goal::Site(..) => {
                self.tale().trips += 1;
                None
            }
            Goal::Warp(_) => None,
            Goal::Stop(k) if self.run().is_some_and(|r| r.stops[k].kind == Kind::Signal) => None,
            Goal::Stop(k) => self.waylaid(self.run().map_or(0., |r| r.far(r.at, k))),
        };
        self.tale().next = stop.map(|_| goal);
        let goal = stop.unwrap_or(goal);
        let map = self.run().expect("a run");
        let task = |u: u32| map.stops.iter().position(|s| s.task.is_some_and(|t| t.0 == u));
        let mut stop = match goal {
            Goal::Stop(k) => Some(k),
            Goal::Site(uid, _) => task(uid),
            Goal::Warp(_) => None,
        };
        // What they left behind there last time is gone.
        let again = stop.is_some_and(|k| map.stops[k].seen);
        if let Some(k) = stop {
            self.come_to(k);
        }
        match goal {
            Goal::Warp(system) => {
                self.warp_to(system);
                return self.come_home();
            }
            Goal::Site(uid, site) => {
                // It may have ended when the crew left, or somebody else got there first.
                if self.tale().task(uid).is_some() {
                    self.find_site(uid, site);
                    return (rest.0, self.onward());
                }
                stop = None;
            }
            Goal::Stop(_) => {}
        }
        let kind = stop.map(|k| self.run().unwrap().stops[k].kind);
        if kind.is_some_and(Kind::fuels) {
            return self.come_home();
        }
        if kind == Some(Kind::Outpost) {
            self.find_outpost();
            return rest;
        }
        if kind == Some(Kind::Signal) && !again {
            if let Some((uid, site)) = self.encounter() {
                self.find_site(uid, site);
                return rest;
            }
        }
        if again && kind != Some(Kind::Freight) {
            self.find_nothing();
            return rest;
        }
        let job = self.job.as_mut().unwrap();
        let offer = stop.and_then(|k| job.run.stops[k].offer);
        let number = offer.unwrap_or_else(|| job.run.surprise()).number;
        if crate::freight::booked(number) {
            self.find_depot(number, !again);
            return rest;
        } else if crate::bounty::hunted(number) {
            self.find_enemy(number);
        } else if crate::asteroid::mined(number) {
            self.find_asteroid(number);
        } else {
            self.find_wreck(number);
        }
        self.strew();
        rest
    }
    fn come_home(&mut self) -> (Vec3, Quat) {
        self.moor();
        let job = self.job.as_mut().unwrap();
        job.dock = Dock::Away;
        (
            job.berth.0 + ARRIVAL,
            Quat::from_rotation_y(std::f32::consts::PI),
        )
    }
    /// The ring at a wreck.
    pub(crate) fn way_home() -> Vec3 {
        WAY_HOME
    }
    /// Something on one of the station's screens was touched.
    pub(crate) fn touch_station(&mut self, m: u8, p: Vec3) {
        let spot = self.panel_at(m, p).and_then(|q| q.locate(p));
        match m {
            15 => match self.berthed() {
                Ok(()) => self.desk = true,
                Err(why) => self.notify(why),
            },
            17 => {
                let row = spot.map_or(0., |s| s.1.max(0.)) as usize;
                let pick = row.checked_sub(BOARD.0).map(|r| r / BOARD.1);
                match pick {
                    Some(k) if k < OFFERS => self.choose(k),
                    Some(_) => self.set_warp(),
                    None => {}
                }
            }
            18 => self.sell(),
            26 => self.touch_shop(spot.map_or(0., |s| s.1.max(0.)) as usize),
            _ => self.notify("FOR STATION STAFF ONLY"),
        }
    }
    /// Everything of worth that lies in the buyer's bay, on the station.
    pub(crate) fn offered(&self) -> Vec<Worth> {
        self.lying(BUYER)
    }
    /// The same in one of its bays, by the id of the module.
    fn lying(&self, bay: &str) -> Vec<Worth> {
        let (piles, items, ship, flight) = match &self.other {
            Some(o) if self.slot == 0 => (&o.piles, &o.items, &o.ship, &o.flight),
            _ => (&self.piles, &self.items, &self.ship, &self.flight),
        };
        let within = |c: Vec3| ship.in_hold(bay, c);
        let piled = piles.iter().filter(|p| within(p.middle(0)));
        let piled = piled.flat_map(|p| p.cubes.iter().flatten()).filter_map(|s| s.item.worth.clone());
        let loose = items.iter().filter(|i| within(i.pos));
        let loose = loose.filter_map(|i| i.worth.clone());
        let bodies = self.debris.bodies.iter().filter(|b| b.rest.is_none_or(|r| r.0 == 1) && within(b.relative(flight).0));
        let bodies = bodies.filter_map(|b| b.worth.clone().filter(|w| w.tonnes > 0.));
        let carted = self.carted_in(bay).iter().filter_map(|i| i.worth.clone());
        piled.chain(loose).chain(bodies).chain(carted).collect()
    }
    /// Take away what lies in a bay of the station that somebody is on, if it is wanted.
    fn clear_bay(&mut self, bay: &str, wanted: impl Fn(&Worth) -> bool) {
        let take = |i: &Item| i.worth.as_ref().is_some_and(&wanted);
        if !self.carted_in(bay).is_empty() {
            self.clear_cart(take);
        }
        for pile in 0..self.piles.len() {
            if !self.ship.in_hold(bay, self.piles[pile].middle(0)) {
                continue;
            }
            for i in 0..self.piles[pile].cubes.len() {
                if self.piles[pile].cubes[i].as_ref().is_some_and(|c| take(&c.item)) {
                    self.take_stored(pile, i);
                }
            }
        }
        self.survey();
        while let Some(i) = self.items.iter().position(|i| take(i) && self.ship.in_hold(bay, i.pos)) {
            self.remove_item(i);
        }
        let (flight, ship) = (&self.flight, &self.ship);
        self.debris.bodies.retain(|b| {
            let here = b.rest.is_none_or(|r| r.0 == 1) && ship.in_hold(bay, b.relative(flight).0);
            !here || b.worth.as_ref().is_none_or(|w| w.tonnes <= 0. || !wanted(w))
        });
    }
    /// Modules that are in working order in something, cut free and of use to the yard.
    fn usable(&self, w: &Worth) -> Vec<&'static str> {
        let Some(job) = &self.job else { return Vec::new() };
        let free = w.parts.iter().filter(|p| p.1).map(|p| job.finds[p.0].id);
        free.filter(|id| crate::modules::find(id).is_some_and(|m| !m.retired)).collect()
    }
    /// Parts that the yard can put into the crew's ship for nothing, by module: those that
    /// it keeps for them, and those in its bay.
    pub fn spares(&self) -> std::collections::BTreeMap<&'static str, u32> {
        let Some(job) = &self.job else { return Default::default() };
        let mut out = job.spares.clone();
        if job.place == Place::Station {
            for id in self.lying(YARD).iter().flat_map(|w| self.usable(w)) {
                *out.entry(id).or_default() += 1;
            }
        }
        out
    }
    /// The yard puts away the parts in its bay.
    fn keep_spares(&mut self) {
        let all = self.spares();
        self.try_aboard(1, |s| {
            let job = s.job.as_ref().expect("a job");
            // Told by number, since the bay is cleared by what is in things.
            let good: Vec<bool> = job.finds.iter().map(|f| crate::modules::find(f.id).is_some_and(|m| !m.retired)).collect();
            s.clear_bay(YARD, |w| w.parts.iter().any(|p| p.1 && good[p.0]));
        });
        self.job.as_mut().expect("a job").spares = all;
    }
    /// What the buyer would pay for now, in tonnes and credits.
    pub fn on_offer(&self) -> (f32, f32) {
        let all = self.offered();
        let sum = |f: &dyn Fn(&Worth) -> f32| all.iter().map(f).fold(0., |a, b| a + b);
        (sum(&|w| w.tonnes), sum(&|w| self.price(w)))
    }
    /// Sell everything in the buyer's bay. From the station.
    pub fn sell(&mut self) {
        if !self.on_station_deck() {
            return;
        }
        let all = self.offered();
        if all.is_empty() {
            self.notify("NOTHING TO SELL   /   BRING SCRAP TO THE BAY HERE");
            return;
        }
        let Some(r) = self.tally(&all) else { return };
        self.clear_bay(BUYER, |_| true);
        let total = r.total;
        let job = self.job.as_mut().unwrap();
        job.bank += total;
        job.report = Some(r);
        let bill = self.top_up();
        self.each_crew(|s| {
            s.notify(match bill > 0. {
                true => format!("SOLD FOR {total:.0} CR   /   FUEL FOR {bill:.0} CR"),
                false => format!("SOLD FOR {total:.0} CR"),
            })
        });
    }
    /// Whether the ship is in its berth, unloaded, with nobody in it.
    pub fn berthed(&self) -> Result<(), &'static str> {
        let Some(job) = self.job.as_ref().filter(|j| j.place == Place::Station) else {
            return Err("ONLY AT THE STATION");
        };
        if job.dock != Dock::Held {
            return Err("YOUR SHIP IS NOT IN ITS BERTH");
        }
        if self.everyone().any(|c| c.0 == 0) {
            return Err("SOMEBODY IS STILL ABOARD YOUR SHIP");
        }
        if self.laden() {
            return Err("UNLOAD YOUR SCRAP FIRST");
        }
        let inside = |p: Vec3| self.tube().is_some_and(|t| t.within(p, 12.));
        if self.everyone().any(|c| inside(c.2)) {
            return Err("SOMEBODY IS IN THE AIRBRIDGE");
        }
        Ok(())
    }
    /// Trade the crew's ship for a new one, fuelled and stocked.
    pub fn refit(&mut self, design: &Design) -> Result<(), &'static str> {
        self.berthed()?;
        design.ready()?;
        if self.other.is_none() {
            return Err("ONLY AT THE STATION");
        }
        let (changes, spares) = (self.changes(design), self.spares());
        let more = |id: &str, n: i32| n > spares.get(id).map_or(0, |k| *k as i32);
        if changes.iter().any(|(id, c)| more(id, c.0) && crate::modules::find(id).is_some_and(|m| !self.cleared(m))) {
            return Err("THE MINING GUILD HAS NOT CLEARED YOU FOR SOME OF THAT");
        }
        let bill = self.quote(design).total();
        if bill > self.job.as_ref().map_or(0., |j| j.bank) {
            return Err("YOU CANNOT PAY FOR THAT");
        }
        self.keep_spares();
        let changes = self.changes(design);
        for (id, n) in &mut self.job.as_mut().unwrap().spares {
            let used = changes.get(id).map_or(0, |c| c.0.max(0) as u32);
            *n -= used.min(*n);
        }
        self.job.as_mut().unwrap().spares.retain(|_, n| *n > 0);
        self.drop_bridge();
        self.save_cart();
        // What is stuck in her machines goes into the new ones, or is sold without them.
        let paid = self.aboard(0, |s| {
            let (rest, product) = (s.press.rest(), s.press.product);
            s.replace_ship(design);
            let mut left = crate::salvage::Worth::default();
            if s.ship.pods.iter().any(|p| p.mount.hopper.is_some()) {
                s.press.scrap = rest.scrap();
            } else {
                left.tonnes += rest.scrap();
            }
            if s.ship.pods.iter().any(|p| p.system == crate::modules::System::Crafter) {
                (s.press.stock, s.press.product) = (rest.metals, product);
            } else {
                left.tonnes += crate::asteroid::tonnes(&rest.metals);
                left.metals = rest.metals;
            }
            s.price(&left)
        });
        // Pieces of the old one.
        let load = self.pieces_aboard();
        self.debris.bodies.retain(|b| !load.contains(&b.id));
        self.fit_cart();
        self.find_berth();
        let (pos, turn) = self.job.as_ref().unwrap().berth;
        self.place_ship(pos, turn);
        self.job.as_mut().unwrap().bank += paid - bill;
        // Full tanks were on the bill.
        self.aboard(0, |s| {
            for p in &mut s.ship.pods {
                p.fuel = p.stats.get(Stat::Fuel);
            }
        });
        self.each_crew(|s| {
            s.notify(format!("YOUR SHIP IS FITTED OUT AND IN ITS BERTH   /   {bill:.0} CR"));
        });
        Ok(())
    }
    /// Trade the ship in front for a new one of the crew's.
    pub(crate) fn replace_ship(&mut self, design: &Design) {
        let mut next = Vessel::from(Self::from_design(design));
        next.autopilot = true;
        next.hull.succeed(&self.hull);
        // What the crew asked for at the depot, and what the new plans change about that.
        let old = self.design.as_ref().map(Design::goods).unwrap_or_default();
        next.depot.keep.clone_from(&self.depot.keep);
        for ((keep, new), old) in next.depot.keep.iter_mut().zip(design.goods()).zip(old) {
            *keep = (*keep + new).saturating_sub(old);
        }
        if let Some(home) = next.ship.pods.iter().find(|p| p.system == crate::modules::System::Helm).map(|p| p.center) {
            self.hand_down(&next.slots, home, &mut next.depot.labels);
        }
        next.depot.keep_labelled();
        self.trade(&mut next);
    }
    /// Another piece of a design that is on its way to the yard.
    pub(crate) fn order_part(&mut self, bytes: [u8; 4]) {
        if self.order.len() < PAPER {
            self.order.extend(bytes);
        }
    }
    /// All of it is there.
    pub(crate) fn order_done(&mut self) {
        let paper = std::mem::take(&mut self.order);
        let text = String::from_utf8(paper).unwrap_or_default();
        let design = Design::from_text(text.trim_end_matches('\0'));
        let done = match design {
            Some(d) => self.refit(&d),
            None => Err("THE YARD COULD NOT READ THAT"),
        };
        if let Err(why) = done {
            self.notify(why);
        }
    }
    /// What to do next, in a few words.
    pub fn task(&self) -> Option<&'static str> {
        let job = self.job.as_ref()?;
        if job.trip.is_some() {
            return None;
        }
        if let Some(task) = self.current_task() {
            return Some(task);
        }
        if job.place == Place::Wreck {
            let idle = self.goal().is_none();
            let next = idle.then_some("WHEN YOU ARE DONE, PICK THE NEXT PLACE ON THE MAP");
            let to = idle.then_some("PICK AN OUTPOST ON THE MAP FOR YOUR CONTAINERS");
            let Some(h) = job.haul.as_ref().filter(|_| !self.at_site()) else {
                return next;
            };
            let left = h.crates.len() - h.paid.len();
            return match (h.unloading, self.stowed()) {
                _ if !h.here => to,
                (true, _) if left == 0 => next.or(Some("FLY TO THE EXIT MARK")),
                (true, _) => Some("PUT THE CONTAINERS ON THE RACKS, WITH AN ARM OR A DRONE"),
                (_, 0) => Some("LOAD THE CONTAINERS WITH AN ARM OR A DRONE"),
                (_, n) if n < h.crates.len() => Some("LOAD THE REST, OR GO ON. THE OUTPOST IS ON YOUR MAP"),
                _ => to.or(Some("FLY TO THE EXIT MARK")),
            };
        }
        Some(if self.laden() || self.on_offer().0 > 0. {
            "SELL YOUR SCRAP TO THE BUYER"
        } else if self.goal().is_none() && self.slot == 1 {
            "LOOK AT THE CONTRACTS, OR BOARD YOUR SHIP AND PICK THE NEXT PLACE"
        } else if self.goal().is_none() {
            "PICK THE NEXT PLACE ON THE MAP AT THE SENSOR STATION"
        } else if self.slot == 1 && job.bridge.fits() {
            "BOARD YOUR SHIP   /   THROUGH THE AIRBRIDGE AT THE AIRLOCK"
        } else if self.slot == 1 {
            "BOARD YOUR SHIP   /   SUIT UP AND GO OUT THE AIRLOCK"
        } else {
            if self.leaves_through() { "FLY INTO THE WORMHOLE" } else { "FLY OUT TO THE EXIT MARK" }
        })
    }
    /// The rooms worth finding on the station, in its cells, or things worth finding
    /// on a ship.
    pub fn signs(&self) -> Vec<(&'static str, Vec3)> {
        if !self.on_station_deck() {
            return self.beacons();
        }
        let here = self.bay();
        let pods = self.ship.pods.iter().enumerate();
        let named = pods.filter(|(i, p)| {
            let doors = ["SCRAP BUYER", "SHIPYARD BAY", "AIRLOCK"];
            let offices = ["CONTRACTS", "SHIPYARD", "MEDBAY", crate::shop::ROOM];
            // A tenant that has something in it to use.
            let shop = |p: &crate::ship::Pod| p.mount.console.is_some() && crate::lots::tenant(p.spec.name);
            let known =
                doors.contains(&p.spec.name) || here.is_some() && (offices.contains(&p.spec.name) || shop(p));
            let known = known || here.is_some() && p.spec.name == crate::quarry::OFFICE;
            // The surgeon itself has the same name as its room.
            Some(*i) != here && known && p.mount.surgeon.is_none()
        });
        named.map(|(_, p)| (p.spec.name, p.center)).collect()
    }
}
