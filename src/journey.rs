//! A run through the galaxy. Every system has a map with places on it: small
//! stations for fuel, wrecks and other things to look into, and warp gates, which
//! lead on to other systems for a toll. A jump burns fuel by its length and the
//! weight of the ship, and the gates are too far apart for one jump, so a course goes
//! from station to station. All the ways through the galaxy end in the same system.
//! Contracts from the board of a station and tasks put more places on the map.
//! Whoever dies is back at the next station. The run ends in the last system, when
//! nobody is left alive, or without a ship.
use crate::{
    parts::Design,
    ship::Ship,
    sim::{Sim, DT},
    station::{Contract, Dock, Place},
    story::Goal,
    torpedo::noise,
    tune::{
        HULL_RUIN, RUN_EMERGENCY, RUN_FITTING, RUN_FUEL, RUN_JUMP, RUN_REPAIR, RUN_STEP,
        RUN_TOLL, RUN_TRADE,
    },
};
use glam::Vec2;
/// Seconds from the end of the last one alive, or of the ship, to that of the run.
const DEAD: f32 = 4.;
const SUNK: f32 = 6.;
/// Share of the tanks below which a tanker comes, and what it leaves.
const DRY: f32 = 0.02;
const RATION: f32 = 0.25;
/// Share of the tanks that counts as full.
const FULL: f32 = 0.85;
/// How large the map of a system is, in AU. The same as the characters on the glass.
pub const SIZE: Vec2 = Vec2::new(32., 12.);
/// The farthest that two stations on the way to a gate are from each other, and how
/// close together two places can be.
const HOP: f32 = 8.5;
const APART: f32 = 2.4;
/// How many systems there are in each step toward the last one.
const LAYERS: [usize; 5] = [1, 2, 3, 2, 1];
const SYSTEMS: [&str; 12] = [
    "TALLOW", "VESPER", "CINDER", "ORRERY", "BRINE", "SOLACE", "ANVIL", "HALDEN", "MERROW", "KITE",
    "PERCH", "LUMEN",
];
const STATIONS: [&str; 12] = [
    "KETTLE REST", "LOW TIDE", "HARROW DOCK", "PILGRIM", "SECOND WIND", "OLD ROPE", "MILLSTONE",
    "FAIR COPY", "DRY WELL", "TIN CUP", "LONG WAIT", "BRASS BELL",
];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Fuel, supplies, a buyer and a board with contracts.
    Station,
    /// The same with a shipyard, and the way to another system. Its number is in the
    /// stop, unless it is the one the crew came through.
    Gate,
    Wreck,
    Rock,
    /// Nobody knows before they are there.
    Signal,
    Bounty,
    Freight,
    /// Where the freight goes.
    Outpost,
    /// A place of a scenario.
    Task,
}
impl Kind {
    pub fn port(self) -> bool {
        matches!(self, Self::Station | Self::Gate)
    }
}
/// A place on the map of a system.
#[derive(Clone, Debug)]
pub struct Stop {
    pub kind: Kind,
    pub pos: Vec2,
    pub name: &'static str,
    /// What there is to earn.
    pub offer: Option<Contract>,
    /// The crew was there. Only stations are worth a second visit.
    pub seen: bool,
    /// The system that a gate leads to, or the outpost of a depot.
    pub on: Option<usize>,
    /// Task and site.
    pub task: Option<(u32, usize)>,
}
#[derive(Clone, Debug)]
pub struct System {
    pub name: &'static str,
    /// On the map of the galaxy, which is as large as that of a system.
    pub pos: Vec2,
    /// How many warps it takes to get there.
    pub depth: usize,
    /// Where its gates lead.
    pub next: Vec<usize>,
    pub seen: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// In the last system.
    Won,
    Died,
    Sunk,
}
#[derive(Clone, Debug)]
pub struct Run {
    pub systems: Vec<System>,
    /// The system that the crew is in.
    pub here: usize,
    /// The places in it.
    pub stops: Vec<Stop>,
    /// Where the crew is, or was last.
    pub at: usize,
    /// Where the course leads, in the end. Only the crew sets it, on the map.
    pub dest: Option<usize>,
    /// Through the gate they are at.
    pub warp: bool,
    pub over: Option<End>,
    /// Jobs taken so far.
    pub jobs: u32,
    seed: u32,
    /// Counts everything that was made up, so that no two are the same.
    made: u32,
    /// Containers are aboard, which any outpost takes.
    loaded: bool,
    /// Seconds since nobody was alive any more, and since the ship was lost.
    dead: f32,
    sunk: f32,
}
fn stop(kind: Kind, pos: Vec2, name: &'static str) -> Stop {
    Stop { kind, pos, name, offer: None, seen: false, on: None, task: None }
}
impl Run {
    /// A number for the place where the crew is, the same on every visit.
    pub(crate) fn place(&self) -> u32 {
        let mix = |h: u32, n: usize| (h ^ n as u32).wrapping_mul(0x0100_0193).rotate_left(13);
        mix(mix(self.seed, self.here), self.at)
    }
    /// A galaxy and the first system in it. The same number always gives the same.
    pub(crate) fn new(seed: u32) -> Self {
        let mut run = Self {
            systems: Vec::new(),
            here: 0,
            stops: Vec::new(),
            at: 0,
            dest: None,
            warp: false,
            over: None,
            jobs: 0,
            seed: seed.wrapping_mul(0x9e37_79b1),
            made: 0,
            loaded: false,
            dead: 0.,
            sunk: 0.,
        };
        let first = run.pick(SYSTEMS.len());
        for (depth, &n) in LAYERS.iter().enumerate() {
            for k in 0..n {
                let high = if n == 1 { 0.5 } else { k as f32 / (n - 1) as f32 };
                let x = 3. + depth as f32 * (SIZE.x - 6.) / (LAYERS.len() - 1) as f32;
                let off = Vec2::new(run.roll() - 0.5, run.roll() - 0.5);
                run.systems.push(System {
                    name: SYSTEMS[(first + run.systems.len()) % SYSTEMS.len()],
                    pos: Vec2::new(x, 2. + high * (SIZE.y - 5.)) + off,
                    depth,
                    next: Vec::new(),
                    seen: false,
                });
            }
        }
        // To those that are not on the far side.
        let begins = |d: usize| LAYERS[..d].iter().sum::<usize>();
        for (d, w) in LAYERS.windows(2).enumerate() {
            for a in 0..w[0] {
                for b in 0..w[1] {
                    let high = |k: usize, n: usize| if n == 1 { 0.5 } else { k as f32 / (n - 1) as f32 };
                    if (high(a, w[0]) - high(b, w[1])).abs() < 0.6 {
                        run.systems[begins(d) + a].next.push(begins(d + 1) + b);
                    }
                }
            }
        }
        run.enter(0);
        run
    }
    /// From 0 to 1.
    fn roll(&mut self) -> f32 {
        self.made += 1;
        noise(self.seed.wrapping_add(self.made.wrapping_mul(0x51ed_270b)))
    }
    fn pick(&mut self, most: usize) -> usize {
        ((self.roll() * most as f32) as usize).min(most - 1)
    }
    pub fn goal_system(&self) -> usize {
        self.systems.len() - 1
    }
    /// What the gates of this system want.
    pub fn toll(&self) -> f32 {
        RUN_TOLL.get() + RUN_STEP.get() * self.systems[self.here].depth as f32
    }
    /// Come out of the gate of another system.
    fn enter(&mut self, system: usize) {
        (self.here, self.at, self.dest, self.warp) = (system, 0, None, false);
        self.systems[system].seen = true;
        let ways = self.systems[system].next.clone();
        // Again until every gate can be reached.
        for t in 0..60 {
            self.lay_out(&ways, if t < 59 { 1. } else { 0. });
            if (1..=ways.len()).all(|g| self.joined(0, g)) {
                break;
            }
        }
        // Things to look into, each within reach of some station.
        let ports = self.stops.len();
        use Kind::*;
        for kind in [Wreck, Rock, Signal, Wreck, Rock, Signal, Wreck] {
            let by = self.pick(ports);
            let pos = self.spot(self.stops[by].pos);
            let mut s = stop(kind, pos, "UNKNOWN SIGNAL");
            s.offer = self.job(kind);
            self.stops.push(s);
        }
        self.stops[0].seen = true;
    }
    /// The gates, the way in first, and the stations between them.
    fn lay_out(&mut self, ways: &[usize], loose: f32) {
        self.stops.clear();
        let middle = SIZE.y * 0.5;
        let mut home = stop(Kind::Gate, Vec2::new(2.5, middle + (self.roll() - 0.5) * 4. * loose), "WARP GATE");
        home.seen = true;
        self.stops.push(home);
        for (k, &to) in ways.iter().enumerate() {
            let high = if ways.len() == 1 { 0.5 } else { k as f32 / (ways.len() - 1) as f32 };
            let mut g = stop(Kind::Gate, Vec2::new(SIZE.x - 3., 2. + high * (SIZE.y - 5.)), "WARP GATE");
            g.on = Some(to);
            self.stops.push(g);
        }
        let first = self.pick(STATIONS.len());
        for x in [9., 15.5, 22.] {
            let n = 1 + self.pick(2);
            for k in 0..n {
                let y = if n == 1 { middle } else { 2.5 + k as f32 * (SIZE.y - 5.) };
                let off = Vec2::new(self.roll() - 0.5, self.roll() - 0.5) * 2.4 * loose;
                let name = STATIONS[(first + self.stops.len()) % STATIONS.len()];
                self.stops.push(stop(Kind::Station, Vec2::new(x, y) + off, name));
            }
        }
    }
    /// Whether hops from station to station lead from one place to another.
    fn joined(&self, from: usize, to: usize) -> bool {
        self.path(from, to, HOP, HOP).is_some()
    }
    /// The shortest way through stations, without the place it begins at. The first
    /// jump and the others can only be so long.
    fn path(&self, from: usize, to: usize, first: f32, then: f32) -> Option<Vec<usize>> {
        let n = self.stops.len();
        let mut best = vec![(f32::INFINITY, from); n];
        let mut open: Vec<usize> = (0..n).collect();
        best[from].0 = 0.;
        while !open.is_empty() {
            let i = (0..open.len()).min_by(|a, b| best[open[*a]].0.total_cmp(&best[open[*b]].0))?;
            let a = open.swap_remove(i);
            if best[a].0.is_infinite() {
                return None;
            }
            if a == to {
                let mut way = vec![to];
                while best[*way.last()?].1 != from {
                    way.push(best[*way.last()?].1);
                }
                way.reverse();
                return Some(way);
            }
            if a != from && !self.stops[a].kind.port() {
                continue;
            }
            let most = if a == from { first } else { then };
            for &b in &open {
                let far = self.far(a, b);
                if far <= most && best[a].0 + far < best[b].0 {
                    best[b] = (best[a].0 + far, a);
                }
            }
        }
        None
    }
    /// AU from one place to another.
    pub fn far(&self, a: usize, b: usize) -> f32 {
        self.stops[a].pos.distance(self.stops[b].pos)
    }
    /// The nearest station to a place, other than that itself.
    pub fn nearest(&self, from: usize) -> Option<usize> {
        let all = (0..self.stops.len()).filter(|k| *k != from && self.stops[*k].kind.port());
        all.min_by(|a, b| self.far(from, *a).total_cmp(&self.far(from, *b)))
    }
    /// Somewhere with nothing else close by, a short jump from another place.
    fn spot(&mut self, by: Vec2) -> Vec2 {
        let mut best = (f32::NEG_INFINITY, by);
        for _ in 0..40 {
            let turn = Vec2::new(self.roll() * 2. - 1., self.roll() * 2. - 1.).normalize_or(Vec2::X);
            let at = by + turn * (2.6 + self.roll() * 2.4);
            let at = at.clamp(Vec2::splat(1.5), SIZE - Vec2::new(1.5, 1.));
            // Clear of the names under the gates, too.
            let names = self.stops.iter().filter(|s| s.on.is_some() && s.kind == Kind::Gate);
            let names = names.flat_map(|s| [Vec2::new(-1.5, 2.), Vec2::new(1.5, 2.)].map(|o| s.pos + o));
            let all = self.stops.iter().map(|s| s.pos).chain(names);
            let near = all.map(|p| p.distance(at)).fold(f32::INFINITY, f32::min);
            if near > best.0 {
                best = (near, at);
            }
            if near >= APART {
                break;
            }
        }
        best.1
    }
    /// Something to do of a kind, different each time.
    fn job(&mut self, kind: Kind) -> Option<Contract> {
        self.made += 1;
        let n = self.made + self.seed % 60;
        let hard = self.systems[self.here].depth >= 2 && self.roll() < 0.35;
        Some(match kind {
            Kind::Wreck => crate::station::wreck_offer(n, 0),
            Kind::Rock => crate::asteroid::offer(n),
            Kind::Freight => crate::freight::offer(n),
            Kind::Bounty => crate::bounty::offer(n, hard),
            _ => return None,
        })
    }
    /// What the board of a station has this time.
    pub(crate) fn board(&mut self) -> Vec<Contract> {
        // Wrecks and asteroids are on the map for everyone, so nobody has to order them.
        let more = [Kind::Freight, Kind::Bounty][self.pick(2)];
        let kinds = [Kind::Freight, Kind::Bounty, more];
        let mut all: Vec<Contract> = kinds.into_iter().filter_map(|k| self.job(k)).collect();
        let n = self.pick(all.len());
        all.rotate_left(n);
        all
    }
    /// What an unknown signal turns out to be.
    pub(crate) fn surprise(&mut self) -> Contract {
        let kind = [Kind::Wreck, Kind::Rock, Kind::Bounty][self.pick(3)];
        self.job(kind).expect("something to do")
    }
    /// The place on the map that a contract is for.
    pub fn find(&self, c: &Contract) -> Option<usize> {
        let same = |s: &Stop| s.offer.is_some_and(|o| o.number == c.number);
        self.stops.iter().position(same)
    }
    /// Put the place that a contract is about on the map.
    fn accept(&mut self, c: Contract) -> usize {
        if let Some(k) = self.find(&c) {
            return k;
        }
        let kind = match c {
            _ if c.bounty > 0. => Kind::Bounty,
            _ if c.freight > 0 => Kind::Freight,
            _ => Kind::Wreck,
        };
        let pos = self.spot(self.stops[self.at].pos);
        let mut s = stop(kind, pos, "CONTRACT");
        s.offer = Some(c);
        let k = self.stops.len();
        self.stops.push(s);
        if kind == Kind::Freight {
            let pos = self.spot(pos);
            self.stops[k].on = Some(k + 1);
            self.stops.push(stop(Kind::Outpost, pos, "OUTPOST"));
        }
        k
    }
    /// Whether a course can lead there.
    pub fn open(&self, k: usize) -> bool {
        let Some(s) = self.stops.get(k) else { return false };
        k != self.at
            && match s.kind {
                Kind::Outpost => self.loaded,
                kind => kind.port() || !s.seen,
            }
    }
    /// What a place is called.
    pub fn title(&self, k: usize) -> String {
        let s = &self.stops[k];
        match (s.kind, s.on, &s.offer) {
            (Kind::Gate, Some(to), _) => format!("GATE TO {}", self.systems[to].name),
            (_, _, Some(c)) => c.title(),
            _ => s.name.into(),
        }
    }
    pub(crate) fn digest(&self) -> [f32; 11] {
        let n = |k: Option<usize>| k.map_or(-1., |k| k as f32);
        [
            self.here as f32,
            self.at as f32,
            n(self.dest),
            self.warp as u8 as f32,
            self.stops.len() as f32,
            self.made as f32,
            self.jobs as f32,
            self.loaded as u8 as f32,
            self.dead,
            self.sunk,
            self.over.map_or(0., |e| 1. + e as u8 as f32),
        ]
    }
}
impl Sim {
    pub fn run(&self) -> Option<&Run> {
        self.job.as_ref().map(|j| &j.run)
    }
    /// The crew's own ship, wherever they are.
    fn own_ship(&self) -> Option<&Ship> {
        match self.slot {
            0 => Some(&self.ship),
            _ => self.vessel(0).map(|o| &o.ship),
        }
    }
    fn own_mass(&self) -> f32 {
        match self.slot {
            0 => self.mass,
            _ => self.vessel(0).map_or(0., |o| o.mass),
        }
    }
    /// Tonnes of fuel that the ship has, and has room for.
    pub fn tanks(&self) -> (f32, f32) {
        self.own_ship().map_or((0., 0.), |s| (s.fuel(), s.tankage()))
    }
    /// Tonnes that it takes for one AU.
    pub fn thirst(&self) -> f32 {
        (self.own_mass() * RUN_JUMP.get()).max(1e-3)
    }
    /// How far the ship can jump now and with full tanks, in AU.
    pub fn jump_range(&self) -> (f32, f32) {
        let (have, most) = self.tanks();
        (have / self.thirst(), most * 0.95 / self.thirst())
    }
    /// Every jump on the way to a place. If nothing is in reach, that is one to the
    /// nearest station, and a tanker helps out.
    pub fn course(&self, to: usize) -> Vec<usize> {
        let Some(run) = self.run() else { return Vec::new() };
        let (now, full) = self.jump_range();
        // Tanks may be too small for the way to any gate. Tankers help out then.
        let then = full.max(HOP);
        let (have, most) = self.tanks();
        let first = if have < most * FULL { now } else { now.max(HOP) };
        if let Some(way) = run.path(run.at, to, first, then) {
            return way;
        }
        let Some(near) = run.nearest(run.at) else { return vec![to] };
        let mut way = vec![near];
        if near != to {
            way.extend(run.path(near, to, then, then).unwrap_or(vec![to]));
        }
        way
    }
    /// Whether the fuel lasts to get there and on to a station again.
    pub fn round_trip(&self, to: usize) -> bool {
        let (way, Some(run)) = (self.course(to), self.run()) else { return true };
        let from = way.len().checked_sub(2).map_or(run.at, |k| way[k]);
        let (now, full) = self.jump_range();
        let have = if from == run.at { now } else { full };
        let back = run.nearest(to).map_or(0., |k| run.far(to, k));
        run.stops[to].kind.port() || run.far(from, to) + back < have
    }
    /// The place that the ring leads to, on the map.
    fn next_stop(&self) -> Option<usize> {
        let run = self.run()?;
        match self.goal()? {
            Goal::Stop(k) => Some(k),
            Goal::Site(uid, _) => run.stops.iter().position(|s| s.task.is_some_and(|t| t.0 == uid)),
            Goal::Warp(_) => None,
        }
    }
    /// Tonnes that the next jump takes.
    pub fn jump_fuel(&self) -> f32 {
        let far = self.next_stop().zip(self.run()).map_or(0., |(k, r)| r.far(r.at, k));
        far * self.thirst()
    }
    /// What it costs to fill the tanks.
    pub fn fuel_bill(&self) -> f32 {
        let (have, most) = self.tanks();
        ((most - have).max(0.) * RUN_FUEL.get()).ceil()
    }
    /// Full tanks, or as much as they can pay for. It is always enough for the next
    /// jump of their course and for the next station, on credit if need be. Returns
    /// what it came to.
    pub(crate) fn refuel(&mut self) -> f32 {
        let bank = self.job.as_ref().map_or(0., |j| j.bank);
        let (have, most) = self.tanks();
        let room = (most - have).max(0.) * 0.9999;
        let long = (most * 0.95 / self.thirst()).max(HOP);
        let next = self.run().map_or(0., |r| {
            let way = r.dest.and_then(|d| r.path(r.at, d, long, long));
            let hops = [way.map(|w| w[0]), r.nearest(r.at)];
            hops.into_iter().flatten().map(|k| r.far(r.at, k)).fold(0., f32::max)
        });
        let least = next * 1.15 * self.thirst() - have;
        let tonnes = (bank.max(0.) / RUN_FUEL.get()).max(least).min(room);
        if tonnes <= 0.01 {
            return 0.;
        }
        self.aboard(0, |s| {
            s.ship.pour(tonnes);
        });
        let bill = (tonnes * RUN_FUEL.get()).ceil();
        self.job.as_mut().unwrap().bank -= bill;
        bill
    }
    /// What the yard wants for making the crew's ship into this one, repairs and
    /// supplies and all. Less than nothing if they get something back.
    pub fn quote(&self, next: &Design) -> f32 {
        let old = self.home().0;
        let mut count: std::collections::BTreeMap<&str, (i32, f32)> = Default::default();
        for m in next.modules() {
            count.entry(m.id).or_insert((0, m.price)).0 += 1;
        }
        for m in old.iter().flat_map(|d| d.modules()) {
            count.entry(m.id).or_insert((0, m.price)).0 -= 1;
        }
        let parts: f32 = count
            .values()
            .map(|(n, price)| *n as f32 * price * if *n > 0 { 1. } else { RUN_TRADE.get() })
            .sum();
        let hurt = |p: &crate::ship::Pod| match p.wrecked {
            true => 1.,
            false => (p.scars / (p.built as f32 * HULL_RUIN.get()).max(1.)).min(1.),
        };
        let pods = self.own_ship().into_iter().flat_map(|s| &s.pods);
        let repairs: f32 = pods.map(|p| hurt(p) * p.price).sum::<f32>() * RUN_REPAIR.get();
        (parts + repairs + self.fuel_bill() + RUN_FITTING.get()).ceil()
    }
    /// The same at any time while the clamps hold the ship.
    pub(crate) fn top_up(&mut self) -> f32 {
        let job = self.job.as_ref();
        let held = job.is_some_and(|j| j.place == Place::Station && j.dock == Dock::Held && j.trip.is_none());
        if held { self.refuel() } else { 0. }
    }
    /// Set course for a place on the map.
    pub fn chart(&mut self, k: usize) {
        let Some(run) = self.run().filter(|r| r.open(k)) else {
            let empty = self.run().is_some_and(|r| r.at != k && r.stops.get(k).is_some_and(|s| s.kind == Kind::Outpost));
            return self.notify(match empty {
                true => "LOAD CONTAINERS AT A DEPOT FIRST",
                false => "NOTHING MORE TO DO THERE",
            });
        };
        let title = run.title(k);
        let job = self.job.as_mut().unwrap();
        (job.run.dest, job.run.warp) = (Some(k), false);
        // Somewhere else than where they were going when somebody stopped them.
        let hop = self.course(k).first().copied();
        let story = &mut self.job.as_mut().unwrap().story;
        story.next = story.next.filter(|n| matches!(n, Goal::Stop(h) if Some(*h) == hop));
        self.top_up();
        let jumps = self.course(k).len();
        let far = if jumps == 1 { "1 JUMP".into() } else { format!("{jumps} JUMPS") };
        self.each_crew(|s| {
            s.notify(format!("COURSE SET   /   {title}   /   {far}"));
            s.remaining = 5.;
        });
    }
    /// The same for the gate that leads to a system.
    pub(crate) fn chart_system(&mut self, system: usize) {
        let gate = |r: &Run| r.stops.iter().position(|s| s.kind == Kind::Gate && s.on == Some(system));
        match self.run().map(|r| (gate(r), r.at)) {
            Some((Some(k), at)) if k == at => self.set_warp(),
            Some((Some(k), _)) => self.chart(k),
            _ => self.notify("NO GATE HERE LEADS THERE"),
        }
    }
    /// The system behind the gate that the crew is at.
    pub fn gate_ahead(&self) -> Option<usize> {
        let r = self.run()?;
        r.stops[r.at].on.filter(|_| r.stops[r.at].kind == Kind::Gate && self.at_station())
    }
    pub(crate) fn set_warp(&mut self) {
        let Some(to) = self.gate_ahead() else { return };
        let job = self.job.as_mut().unwrap();
        (job.run.dest, job.run.warp) = (None, true);
        let (name, toll) = (job.run.systems[to].name, job.run.toll());
        let what = if job.bank < toll { "YOU ARE SHORT OF IT" } else { "FLY INTO THE RING" };
        self.each_crew(|s| s.notify(format!("WARP TO {name}   /   THE TOLL IS {toll:.0} CR   /   {what}")));
    }
    /// One of the contracts on the board of a station.
    pub fn choose(&mut self, k: usize) {
        let Some(job) = self.job.as_mut().filter(|j| j.place == Place::Station) else {
            return;
        };
        let Some(c) = job.offers.get(k).copied() else {
            return;
        };
        let k = job.run.accept(c);
        if !job.run.open(k) {
            return self.notify("THAT ONE IS DONE");
        }
        self.each_crew(|s| s.notify(format!("CONTRACT TAKEN   /   {}   /   MARKED ON YOUR MAP", c.title())));
    }
    /// The jump has begun. Whatever fuel is missing comes from a tanker, on credit.
    pub(crate) fn burn_jump(&mut self) {
        let waylaid = self.story().is_some_and(|s| s.here.is_some() && s.next.is_some());
        if self.run().is_none() || waylaid {
            return;
        }
        let (need, (have, most)) = (self.jump_fuel(), self.tanks());
        self.aboard(0, |s| {
            let share = 1. - (need / have.max(1e-3)).min(1.);
            for p in s.ship.pods.iter_mut().filter(|p| p.connected && p.system != crate::modules::System::Reactor) {
                p.fuel *= share;
            }
        });
        if need > have && most > 0. {
            self.tanker(need - have, "NOT ENOUGH FUEL FOR THE JUMP");
        }
    }
    fn tanker(&mut self, tonnes: f32, why: &str) {
        let bill = (tonnes * RUN_FUEL.get() * RUN_EMERGENCY.get()).ceil();
        self.job.as_mut().unwrap().bank -= bill;
        self.each_crew(|s| {
            s.notify(format!("{why}   /   A TANKER CHARGES {bill:.0} CR"));
            s.remaining = 7.;
        });
    }
    /// What else keeps the crew from leaving.
    pub(crate) fn held_up(&self) -> Result<(), &'static str> {
        let Some(run) = self.run() else { return Ok(()) };
        if run.over.is_some() {
            return Err("THE RUN IS OVER");
        }
        let job = self.job.as_ref().unwrap();
        if matches!(self.goal(), Some(Goal::Warp(_))) && job.bank < run.toll() {
            return Err("YOU CANNOT PAY THE TOLL   /   TAKE A CONTRACT OR SELL SOMETHING");
        }
        // Straight past the station.
        let (have, most) = self.tanks();
        if job.place == Place::Station && self.jump_fuel() > have && have < most * FULL {
            return Err("NOT ENOUGH FUEL   /   DOCK HERE FIRST");
        }
        Ok(())
    }
    /// The bodies of the dead come along with the ship.
    pub(crate) fn carry_dead(&mut self) {
        if self.run().is_none() {
            return;
        }
        self.each_crew(|s| {
            if s.crew.lost {
                s.lay_down();
            }
        });
    }
    /// At another place on the map.
    pub(crate) fn come_to(&mut self, k: usize) {
        let job = self.job.as_mut().unwrap();
        // Another station, with other things lying about.
        job.locker = None;
        let run = &mut job.run;
        run.at = k;
        let s = &mut run.stops[k];
        run.jobs += (!s.seen && !s.kind.port() && s.kind != Kind::Outpost) as u32;
        s.seen = true;
        if run.dest == Some(k) {
            run.dest = None;
        }
    }
    /// Out of the gate of the next system.
    pub(crate) fn warp_to(&mut self, system: usize) {
        let loaded = self.carrying() > 0;
        let job = self.job.as_mut().unwrap();
        job.bank -= job.run.toll();
        job.locker = None;
        job.run.enter(system);
        if loaded {
            // Containers can be handed over in any system.
            let by = job.run.pick(job.run.stops.len());
            let pos = job.run.spot(job.run.nearest(by).map_or(Vec2::ZERO, |k| job.run.stops[k].pos));
            job.run.stops.push(stop(Kind::Outpost, pos, "OUTPOST"));
        }
        if system == job.run.goal_system() {
            self.finish_run(End::Won);
        }
    }
    fn finish_run(&mut self, end: End) {
        if let Some(j) = &mut self.job {
            j.run.over.get_or_insert(end);
        }
    }
    /// Whether a contract or a task is waiting for the crew to come to a place, which
    /// is what the map marks. For some of them any station will do.
    pub fn wanted(&self, k: usize) -> bool {
        let Some((run, story)) = self.run().zip(self.story()) else { return false };
        let Some(s) = run.stops.get(k).filter(|_| k != run.at) else { return false };
        match s.kind {
            Kind::Task | Kind::Bounty | Kind::Freight => !s.seen,
            Kind::Outpost => run.loaded,
            Kind::Station | Kind::Gate => story.listed().any(|t| t.to_port()),
            _ => false,
        }
    }
    /// Tasks that are to be done somewhere have a place on the map.
    pub(crate) fn map_tasks(&mut self) {
        let Some(job) = &self.job else { return };
        let mut all = Vec::new();
        for t in job.story.listed() {
            let site = t.step().go.as_ref().and_then(|g| t.plan().site(g));
            if let Some(site) = site.filter(|s| !self.is_at(t.uid, *s)) {
                all.push((t.uid, site));
            }
        }
        let run = &mut self.job.as_mut().unwrap().run;
        for k in 0..run.stops.len() {
            if run.stops[k].task.is_some_and(|t| !all.contains(&t)) {
                (run.stops[k].task, run.stops[k].seen) = (None, true);
                if run.dest == Some(k) {
                    run.dest = None;
                }
            }
        }
        for t in all {
            if !run.stops.iter().any(|s| s.task == Some(t)) {
                let port = run.stops[run.at].kind.port();
                let by = if port { run.at } else { run.nearest(run.at).unwrap_or(run.at) };
                let pos = run.spot(run.stops[by].pos);
                let mut s = stop(Kind::Task, pos, "TASK");
                s.task = Some(t);
                run.stops.push(s);
            }
        }
    }
    /// One tick of the run. The first crew member has to be in front.
    pub(crate) fn step_run(&mut self) {
        if self.run().is_none_or(|r| r.over.is_some()) {
            return;
        }
        let alone = self.mate.as_ref().is_none_or(|m| m.crew.lost);
        let none = self.crew.lost && alone;
        let still = self.trip().is_none();
        if still {
            self.map_tasks();
        }
        let away = self.job.as_ref().unwrap().place == Place::Wreck && still;
        let lost = away && !self.seaworthy(0);
        let loaded = self.carrying() > 0;
        let run = &mut self.job.as_mut().unwrap().run;
        run.loaded = loaded;
        run.dead = if none { run.dead + DT } else { 0. };
        let first = lost && run.sunk == 0.;
        run.sunk = if lost { run.sunk + DT } else { 0. };
        let (dead, sunk) = (run.dead, run.sunk);
        if first {
            self.each_crew(|s| s.notify("YOUR SHIP IS LOST"));
        }
        if dead > DEAD {
            return self.finish_run(End::Died);
        }
        if sunk > SUNK {
            return self.finish_run(End::Sunk);
        }
        let (have, most) = self.tanks();
        if still && !lost && most > 0. && have < most * DRY {
            let tonnes = most * RATION;
            self.aboard(0, |s| {
                s.ship.pour(tonnes);
            });
            self.tanker(tonnes, "OUT OF FUEL");
        }
    }
    /// Whoever died is back once the ship is in its berth.
    pub(crate) fn regenerate(&mut self) {
        if self.run().is_none() {
            return;
        }
        self.each_crew(|s| {
            if s.crew.lost {
                s.revive();
                s.notify("THE STATION HAS BROUGHT YOU BACK");
                s.remaining = 6.;
            }
        });
    }
    /// Whether this one is dead and has a friend to look over the shoulder of.
    pub fn haunting(&self) -> bool {
        self.run().is_some() && self.crew.lost && self.mate.as_ref().is_some_and(|m| !m.crew.lost)
    }
}
