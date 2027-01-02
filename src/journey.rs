//! A run through the galaxy. Every system has a map with places on it: small
//! stations, depots for fuel, wrecks and other things to look into, and warp gates, which
//! lead on to other systems for a toll. atlas.rs lays it out. A jump burns fuel by its length
//! and the weight of the ship. It only goes to a place that the crew has seen, and never close
//! by the star. A ship sees what is close to it and a station what is around it, so the way to
//! the next one goes from place to place.
//! All the ways through the galaxy end in the same system.
//! Contracts from the board of a station and tasks put more places on the map.
//! Whoever dies is back at the next station. The run ends in the last system, when
//! nobody is left alive, or without a ship.
use crate::{
    atlas::{flat, passes, APART, CLOSE, DRY_RUN, RIM},
    parts::Design,
    ship::Ship,
    sim::{Sim, DT},
    space::{Dice, Kind as Star, Planet, COMMON, KINDS},
    station::{Contract, Dock, Place, Post},
    story::Goal,
    torpedo::noise,
    tune::{
        HULL_RUIN, RUN_EMERGENCY, RUN_FITTING, RUN_FUEL, RUN_JUMP, RUN_REPAIR, RUN_STEP,
        RUN_TOLL, RUN_TRADE,
    },
};
use glam::Vec3;
/// Seconds from the end of the last one alive, or of the ship, to that of the run.
const DEAD: f32 = 4.;
const SUNK: f32 = 6.;
/// Share of the tanks below which a tanker comes, and what it leaves.
const DRY: f32 = 0.02;
const RATION: f32 = 0.25;
/// Share of the tanks that counts as full.
const FULL: f32 = 0.85;
/// How far apart two steps toward the last system are on the map of the sector.
const STEP: f32 = 17.5;
/// How far a ship sees, and how far the beacons of a station do, in AU on the map as seen
/// from above.
pub const SENSORS: f32 = 3.;
pub const BEACONS: f32 = 5.8;
/// How far any ship gets with full tanks. A tanker helps those with small ones. The ones to
/// begin with hold at least 30 tonnes, which is good for 12 AU.
const HOP: f32 = 6.5;
/// How many systems there are in each step toward the last one.
const LAYERS: [usize; 5] = [1, 2, 3, 2, 1];
const SYSTEMS: [&str; 12] = [
    "TALLOW", "VESPER", "CINDER", "ORRERY", "BRINE", "SOLACE", "ANVIL", "HALDEN", "MERROW", "KITE",
    "PERCH", "LUMEN",
];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// Fuel, supplies, a buyer and a board with contracts.
    Station,
    /// Fuel and nothing else.
    Fuel,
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
    /// Whether tanks can be filled there.
    pub fn fuels(self) -> bool {
        self.port() || self == Self::Fuel
    }
}
/// A place on the map of a system.
#[derive(Clone, Debug)]
pub struct Stop {
    pub kind: Kind,
    /// In AU, with the star in the middle.
    pub pos: Vec3,
    pub name: &'static str,
    /// What there is to earn.
    pub offer: Option<Contract>,
    /// The crew was there. Only what has fuel is still there on a second visit.
    pub seen: bool,
    /// The sensors of the ship or the beacons of a station have found it, so that it can be
    /// jumped to. Of gates and stations the crew always knows where they are.
    pub known: bool,
    /// How far the crew has seen from there, in AU, by its own sensors or by the beacons of a
    /// station.
    pub view: f32,
    /// The system that a gate leads to, or the outpost of a depot.
    pub on: Option<usize>,
    /// Task and site, for as long as it goes on there. It is always the same place.
    pub task: Option<(u32, usize)>,
}
#[derive(Clone, Debug)]
pub struct System {
    pub name: &'static str,
    /// Which of the KINDS it is.
    pub kind: usize,
    /// On the map of the sector.
    pub pos: Vec3,
    /// How many warps it takes to get there.
    pub depth: usize,
    /// Where its gates lead.
    pub next: Vec<usize>,
    pub seen: bool,
    /// The crew has docked at a station there.
    pub explored: bool,
}
impl System {
    pub fn star(&self) -> &'static Star {
        &KINDS[self.kind]
    }
}
/// What there is in a system before anybody has been there.
pub struct Chart {
    pub stops: Vec<Stop>,
    pub planets: Vec<Planet>,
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
    pub planets: Vec<Planet>,
    /// Where the crew is, or was last.
    pub at: usize,
    /// The place that is next, one jump from here. Only the crew sets it, on the map.
    pub dest: Option<usize>,
    /// Where they go on to from there, one jump after the other.
    pub route: Vec<usize>,
    /// The ones of all those that the crew has picked, with the gate out last if they are to
    /// go through it. The rest is only on the way.
    pub marks: Vec<usize>,
    /// The system behind that gate. What there is in it nobody knows before they are there.
    pub gate: Option<usize>,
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
pub(crate) fn stop(kind: Kind, pos: Vec3, name: &'static str) -> Stop {
    Stop { kind, pos, name, offer: None, seen: false, known: false, view: 0., on: None, task: None }
}
/// The cheapest way from one of `n` places to another, without the one it begins at. `cost` is
/// that of going from one to the next, if that is possible for less than so much.
fn cheapest(n: usize, from: usize, to: usize, cost: impl Fn(usize, usize, f32) -> Option<f32>) -> Option<Vec<usize>> {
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
        for &b in &open {
            if let Some(more) = cost(a, b, best[b].0 - best[a].0).filter(|c| best[a].0 + c < best[b].0) {
                best[b] = (best[a].0 + more, a);
            }
        }
    }
    None
}
impl Run {
    /// A number for the place where the crew is, the same on every visit.
    pub(crate) fn place(&self) -> u32 {
        let mix = |h: u32, n: usize| (h ^ n as u32).wrapping_mul(0x0100_0193).rotate_left(13);
        mix(mix(self.seed, self.here), self.at)
    }
    /// The same for where ships arrive in another system.
    pub(crate) fn place_in(&self, system: usize) -> u32 {
        let there = Run { here: system, at: 0, ..self.clone() };
        there.place()
    }
    /// A galaxy and the first system in it. The same number always gives the same.
    pub(crate) fn new(seed: u32) -> Self {
        let mut run = Self {
            systems: Vec::new(),
            here: 0,
            stops: Vec::new(),
            planets: Vec::new(),
            at: 0,
            dest: None,
            route: Vec::new(),
            marks: Vec::new(),
            gate: None,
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
        // No two alike on the way there, and something special at the end.
        let mut kinds: Vec<usize> = (0..COMMON).collect();
        for i in (1..COMMON).rev() {
            kinds.swap(i, run.pick(i + 1));
        }
        let last = COMMON + run.pick(KINDS.len() - COMMON);
        for (depth, &n) in LAYERS.iter().enumerate() {
            for k in 0..n {
                let aside = k as f32 - (n - 1) as f32 * 0.5;
                let x = (depth as f32 - (LAYERS.len() - 1) as f32 * 0.5) * STEP;
                let off = Vec3::new(run.roll() - 0.5, run.roll() - 0.5, run.roll() - 0.5);
                let kind = if depth + 1 == LAYERS.len() { last } else { kinds[run.systems.len() % COMMON] };
                run.systems.push(System {
                    name: SYSTEMS[(first + run.systems.len()) % SYSTEMS.len()],
                    kind,
                    pos: Vec3::new(x, 0., aside * 21.) + off * Vec3::new(5., 18., 6.),
                    depth,
                    next: Vec::new(),
                    seen: false,
                    explored: false,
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
        // They begin in a berth.
        run.listen();
        run
    }
    /// Everything within so many AU of the crew goes on the map. Returns how much of that is
    /// new.
    fn sense(&mut self, far: f32) -> usize {
        let s = &mut self.stops[self.at];
        s.view = s.view.max(far);
        let at = s.pos;
        let new = self.stops.iter_mut().filter(|s| !s.known && flat(s.pos, at) <= far);
        new.map(|s| s.known = true).count()
    }
    /// Docked at the station where the crew is, whose beacons reach farther than a ship.
    pub(crate) fn listen(&mut self) -> usize {
        self.systems[self.here].explored = true;
        self.sense(BEACONS)
    }
    /// The turn from the axes outside the ship to those of the map, where the crew is.
    pub fn sky(&self) -> glam::Quat {
        let at = self.stops[self.at].pos;
        let own = self.planets.iter().find(|p| p.by == Some(self.at));
        let far = |p: &&Planet| p.pos.distance(at) - p.r;
        let near = own.or_else(|| self.planets.iter().min_by(|a, b| far(a).total_cmp(&far(b))));
        crate::space::turned(at, near.map(|p| p.pos), self.at == 0 && self.here > 0)
    }
    /// Which way another place is, as seen from the ship.
    pub fn way_to(&self, k: usize) -> Vec3 {
        let to = self.stops[k].pos - self.stops[self.at].pos;
        self.sky().inverse() * to.normalize_or(Vec3::NEG_Z)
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
        self.forget_way();
        (self.here, self.at) = (system, 0);
        self.systems[system].seen = true;
        let Chart { stops, planets } = self.survey(system);
        (self.stops, self.planets) = (stops, planets);
        for k in 0..self.stops.len() {
            let kind = self.stops[k].kind;
            if !matches!(kind, Kind::Wreck | Kind::Rock) {
                continue;
            }
            // It is worth going where the way leads no farther.
            let at = self.stops[k].pos;
            let near = self.stops.iter().filter(|s| flat(s.pos, at) <= SENSORS).count();
            let all: Vec<Contract> = (0..if near <= 2 { 3 } else { 1 }).filter_map(|_| self.job(kind)).collect();
            self.stops[k].offer = all.into_iter().max_by(|a, b| a.value.total_cmp(&b.value));
        }
        self.stops[0].seen = true;
        self.sense(SENSORS);
    }
    /// What there is in any system. It is the same every time.
    pub fn survey(&self, system: usize) -> Chart {
        let mut dice = Dice::new(self.seed ^ (system as u32 + 1).wrapping_mul(7919));
        crate::atlas::lay_out(&self.systems[system], &mut dice)
    }
    /// AU from one place to another.
    pub fn far(&self, a: usize, b: usize) -> f32 {
        self.stops[a].pos.distance(self.stops[b].pos)
    }
    /// Whether the straight way from one to the other leads too close to the star for any ship.
    pub fn too_hot(&self, a: usize, b: usize) -> bool {
        passes(self.stops[a].pos, self.stops[b].pos) <= self.systems[self.here].star().hot_zone()
    }
    /// The shortest way from one place to another for a ship that only sees what its own sensors
    /// show, without the one it begins at.
    pub fn path(&self, from: usize, to: usize) -> Option<Vec<usize>> {
        let sees = |a: usize, b: usize| flat(self.stops[a].pos, self.stops[b].pos) <= SENSORS && !self.too_hot(a, b);
        cheapest(self.stops.len(), from, to, |a, b, _| sees(a, b).then(|| self.far(a, b)))
    }
    /// The jumps from one place to another that keep clear of the star, by way of others on the
    /// map if need be, and how far it is that way.
    fn around(&self, from: usize, to: usize) -> Option<(f32, Vec<usize>)> {
        if !self.too_hot(from, to) {
            return Some((self.far(from, to), vec![to]));
        }
        let goes = |a: usize, b: usize| (b == to || self.stops[b].known) && !self.too_hot(a, b);
        // Rather a few long ones than many short ones.
        let way = cheapest(self.stops.len(), from, to, |a, b, _| goes(a, b).then(|| self.far(a, b) + 0.3))?;
        let all = std::iter::once(&from).chain(&way);
        Some((all.zip(&way).map(|(a, b)| self.far(*a, *b)).sum(), way))
    }
    /// The place at the end of the way that they have picked.
    pub fn end(&self) -> Option<usize> {
        self.route.last().copied().or(self.dest)
    }
    fn forget_way(&mut self) {
        (self.dest, self.warp) = (None, false);
        self.route.clear();
        self.marks.clear();
        self.gate = None;
    }
    /// The gate of this system that leads to another one.
    pub fn gate_to(&self, system: usize) -> Option<usize> {
        self.stops.iter().position(|s| s.kind == Kind::Gate && s.on == Some(system))
    }
    /// Whether the crew knows of a system: they have been there, or a gate of the one that they
    /// are in leads to it.
    pub fn heard_of(&self, n: usize) -> bool {
        self.systems[n].seen || self.systems[self.here].next.contains(&n)
    }
    /// The jumps from one place to another by way of any fuel on the map that take the least of
    /// it, or none if it lasts. So far it goes at first, and with full tanks as far as `hop`.
    fn plan(&self, from: usize, to: usize, first: f32, hop: f32) -> Option<Vec<usize>> {
        let fuels = |k: usize| self.stops[k].known && self.stops[k].kind.fuels();
        let leg = |a: usize, b: usize| {
            if self.helped(a, b) {
                return Some((self.far(a, b), vec![b]));
            }
            let most = if a == from { first } else { hop };
            if self.far(a, b) > most { None } else { self.around(a, b).filter(|w| w.0 <= most) }
        };
        if let Some((_, way)) = leg(from, to) {
            return Some(way);
        }
        let on = |a: usize, b: usize| (a == from || fuels(a)) && (b == to || fuels(b));
        let way = cheapest(self.stops.len(), from, to, |a, b, most| if on(a, b) && self.far(a, b) < most { leg(a, b).map(|l| l.0) } else { None })?;
        let all = std::iter::once(&from).chain(&way);
        Some(all.zip(&way).filter_map(|(a, b)| leg(*a, *b)).flat_map(|l| l.1).collect())
    }
    /// The nearest fuel to a place that is on the map and one jump away.
    pub fn nearest(&self, from: usize) -> Option<usize> {
        let fuels = |k: &usize| *k != from && self.stops[*k].known && self.stops[*k].kind.fuels();
        let all = (0..self.stops.len()).filter(|k| fuels(k) && !self.too_hot(from, *k));
        all.min_by(|a, b| self.far(from, *a).total_cmp(&self.far(from, *b)))
    }
    /// Whether a tanker brings what is missing for a jump, so that nobody gets stuck: to the
    /// nearest fuel, and to whatever the sensors of the ship show from there.
    fn helped(&self, from: usize, to: usize) -> bool {
        let near = flat(self.stops[from].pos, self.stops[to].pos) <= SENSORS;
        near && !self.too_hot(from, to) || self.nearest(from) == Some(to)
    }
    /// Somewhere with nothing else close by, so near to a place that what has sensors of that
    /// range there sees it, and with nothing hot on the way. Often it is at a planet.
    fn spot(&mut self, by: Vec3, range: f32) -> Vec3 {
        let mut best = (f32::NEG_INFINITY, by);
        let hot = self.systems[self.here].star().hot_zone() + 0.25;
        let worlds: Vec<Planet> = self.planets.iter().filter(|p| !p.moon && flat(p.pos, by) < range).copied().collect();
        let gather = !worlds.is_empty() && self.roll() < 0.6;
        for n in 0..40 {
            let way = Vec3::new(self.roll() * 2. - 1., 0., self.roll() * 2. - 1.).normalize_or(Vec3::X);
            let (mid, far, high, apart) = if gather && n < 20 {
                let w = worlds[self.pick(worlds.len())];
                (w.pos, (w.reach() * 1.15).max(0.75) * (1. + 0.35 * self.roll()), 0.3, CLOSE)
            } else {
                (by, 1.9 + self.roll() * (range - 2.), 2.4, APART)
            };
            let at = mid + way * far;
            let at = at.with_y((at.y + (self.roll() * 2. - 1.) * high).clamp(-3., 3.));
            if flat(at, Vec3::ZERO) > RIM || flat(at, by) > range - 0.1 || passes(by, at) < hot {
                continue;
            }
            let stops = self.stops.iter().map(|s| flat(s.pos, at));
            let worlds = self.planets.iter().map(|p| p.pos.distance(at) - p.reach() + 1.);
            let near = stops.chain(worlds).fold(f32::INFINITY, f32::min);
            if near > best.0 {
                best = (near, at);
            }
            if near >= apart {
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
        // All of it where the beacons of this station reach.
        let port = self.stops[self.at].pos;
        let pos = self.spot(port, BEACONS);
        let mut s = stop(kind, pos, "CONTRACT");
        (s.offer, s.known) = (Some(c), true);
        let k = self.stops.len();
        self.stops.push(s);
        if kind == Kind::Freight {
            self.stops[k].on = Some(k + 1);
            self.add_outpost(port);
        }
        k
    }
    /// Somewhere to bring containers, close to a station.
    fn add_outpost(&mut self, port: Vec3) {
        let pos = self.spot(port, BEACONS);
        self.stops.push(Stop { known: true, ..stop(Kind::Outpost, pos, "OUTPOST") });
    }
    /// Whether the crew can jump there, if there is enough fuel.
    pub fn open(&self, k: usize) -> bool {
        k != self.at && self.stops.get(k).is_some_and(|s| s.known)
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
    pub(crate) fn digest(&self) -> [f32; 12] {
        let n = |k: Option<usize>| k.map_or(-1., |k| k as f32);
        [
            self.here as f32,
            self.at as f32,
            n(self.dest) + 100. * self.route.iter().fold(0., |sum, k| (sum * 7. + *k as f32 + 1.) % 997.),
            self.marks.len() as f32 + 100. * (1. + n(self.gate)),
            self.warp as u8 as f32,
            self.stops.len() as f32 + 100. * self.stops.iter().filter(|s| s.known).count() as f32,
            self.made as f32,
            self.jobs as f32,
            self.loaded as u8 as f32,
            self.dead,
            self.sunk,
            self.over.map_or(0., |e| 1. + e as u8 as f32),
        ]
    }
}
/// What an order at the yard comes to, in credits.
#[derive(Clone, Copy, Debug)]
pub struct Bill {
    pub parts: f32,
    pub supplies: f32,
    pub repairs: f32,
    pub fuel: f32,
    pub work: f32,
}
impl Bill {
    /// What it is made up of, without what costs nothing.
    pub fn items(&self) -> String {
        let all = [("PARTS", self.parts), ("SUPPLIES", self.supplies), ("REPAIRS", self.repairs), ("FUEL", self.fuel), ("WORK", self.work)];
        let all = all.iter().filter(|i| i.1.abs() >= 0.5).map(|i| format!("{} {:.0}", i.0, i.1));
        format!("BILL   {}", all.collect::<Vec<_>>().join("   "))
    }
    pub fn total(&self) -> f32 {
        (self.parts + self.supplies + self.repairs + self.fuel + self.work).ceil()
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
    /// How far the next jump can go. Where there is fuel that is with full tanks. They may be
    /// too small for the way to any other, and then a tanker helps out.
    pub fn hop(&self) -> f32 {
        let ((now, full), (have, most)) = (self.jump_range(), self.tanks());
        let fuels = self.run().is_some_and(|r| r.stops[r.at].kind.fuels());
        match (fuels, have < most * FULL) {
            (true, _) => full.max(HOP),
            (_, true) => now,
            _ => now.max(HOP),
        }
    }
    /// Whether one jump gets there.
    pub fn reaches(&self, to: usize) -> bool {
        let Some(run) = self.run() else { return false };
        run.far(run.at, to) <= self.hop() && !run.too_hot(run.at, to) || run.helped(run.at, to)
    }
    /// Every jump on the way to some places, one after the other.
    pub fn course(&self, marks: &[usize]) -> Option<Vec<usize>> {
        let run = self.run()?;
        let full = self.jump_range().1.max(HOP);
        let (mut from, mut have, mut all) = (run.at, self.hop(), Vec::new());
        for &to in marks {
            for k in run.plan(from, to, have, full)? {
                // Only some of them fill the tanks.
                have = if run.stops[k].kind.fuels() { full } else { (have - run.far(from, k)).max(0.) };
                from = k;
                all.push(k);
            }
        }
        Some(all)
    }
    /// Work out the jumps again for what the crew has picked.
    fn retrace(&mut self) {
        let Some(run) = self.run() else { return };
        let way = self.course(&run.marks);
        let run = &mut self.job.as_mut().unwrap().run;
        match way {
            Some(way) => {
                run.dest = way.first().copied();
                run.route = way.into_iter().skip(1).collect();
            }
            None => {
                run.forget_way();
                self.each_crew(|s| s.notify("NO WAY THERE FROM HERE   /   PLOT A NEW COURSE"));
            }
        }
    }
    /// Go to these places, and then through the gate to another system if there is one. False,
    /// and nothing changes, if there is no way.
    fn set_way(&mut self, marks: Vec<usize>, gate: Option<usize>) -> bool {
        if self.course(&marks).is_none() {
            let hot = self.run().is_some_and(|r| {
                let from = std::iter::once(&r.at).chain(&marks);
                from.zip(&marks).any(|(a, b)| r.around(*a, *b).is_none())
            });
            self.notify(if hot { "THE STAR IS IN THE WAY   /   FIND A WAY AROUND IT" } else { "NOT ENOUGH FUEL   /   FILL UP ON THE WAY" });
            return false;
        }
        let run = &mut self.job.as_mut().unwrap().run;
        (run.marks, run.gate, run.warp) = (marks, gate, false);
        self.retrace();
        let job = self.job.as_mut().unwrap();
        let (run, n) = (&job.run, job.run.route.len() + job.run.dest.is_some() as usize);
        let title = match (run.dest, run.gate.map(|y| run.systems[y].name)) {
            (None, _) => "NOWHERE TO GO NEXT".into(),
            (Some(k), Some(y)) => format!("COURSE SET FOR THE {y} SYSTEM   /   NEXT STOP {}", run.title(k)),
            (Some(k), _) if n == 1 => format!("NEXT STOP   /   {}", run.title(k)),
            (Some(k), _) => {
                let end = run.title(run.end().unwrap_or(k));
                format!("COURSE SET FOR {end}   /   {n} JUMPS, THE FIRST TO {}", run.title(k))
            }
        };
        // Somewhere else than where they were going when somebody stopped them.
        let dest = job.run.dest;
        job.story.next = job.story.next.filter(|n| matches!(n, Goal::Stop(h) if dest == Some(*h)));
        self.top_up();
        self.place_ring();
        self.each_crew(|s| {
            s.notify(title.as_str());
            s.remaining = 5.;
        });
        true
    }
    /// Why there is no jump to a place.
    fn refuse(&mut self, k: usize) {
        let known = self.run().is_some_and(|r| r.stops.get(k).is_some_and(|s| s.known));
        self.notify(if known { "YOU ARE THERE ALREADY" } else { "OUT OF SENSOR RANGE   /   JUMP CLOSER FIRST" });
    }
    /// One more stop at the end of the way, before the gate out, or one less. A gate that is
    /// added this way is gone through.
    pub fn add_stop(&mut self, k: usize) {
        let Some(run) = self.run().filter(|r| r.marks.contains(&k) || r.open(k)) else {
            return self.refuse(k);
        };
        let (mut marks, mut gate) = (run.marks.clone(), run.gate.filter(|_| !run.warp));
        let out = gate.and_then(|y| run.gate_to(y));
        if let Some(i) = marks.iter().position(|m| *m == k) {
            marks.remove(i);
            gate = gate.filter(|_| out != Some(k));
        } else if let Some(y) = run.stops[k].on.filter(|_| run.stops[k].kind == Kind::Gate) {
            marks.retain(|m| Some(*m) != out);
            marks.push(k);
            gate = Some(y);
        } else {
            let end = marks.len() - marks.last().is_some_and(|m| Some(*m) == out) as usize;
            marks.insert(end, k);
        }
        self.set_way(marks, gate);
    }
    /// Through the gate to another system, or no longer. With `add` it is after the stops in
    /// this one.
    pub fn pass_through(&mut self, n: usize, add: bool) {
        let Some(run) = self.run() else { return };
        let Some(k) = run.gate_to(n) else { return self.notify("NO GATE LEADS THERE") };
        if !run.stops[k].known {
            return self.refuse(k);
        }
        let out = run.gate.and_then(|y| run.gate_to(y));
        let mut marks = if add { run.marks.clone() } else { Vec::new() };
        marks.retain(|m| Some(*m) != out);
        let to = Some(n).filter(|_| run.gate != Some(n));
        let there = k == run.at && marks.is_empty();
        marks.extend((to.is_some() && !there).then_some(k));
        if self.set_way(marks, to) && to.is_some() && there {
            self.set_warp();
        }
    }
    /// Tonnes of fuel for all of them together.
    pub fn way_fuel(&self, way: &[usize]) -> f32 {
        let Some(run) = self.run() else { return 0. };
        let from = std::iter::once(&run.at).chain(way);
        from.zip(way).map(|(a, b)| run.far(*a, *b)).sum::<f32>() * self.thirst()
    }
    /// Whether the fuel lasts to get there, and on to some more that is on the map.
    pub fn round_trip(&self, way: &[usize]) -> bool {
        let (Some(run), Some(&to)) = (self.run(), way.last()) else { return true };
        let (now, full) = self.jump_range();
        let fuels = |k: usize| run.stops[k].kind.fuels();
        let (mut from, mut have) = (run.at, if fuels(run.at) { full } else { now });
        for &k in way {
            have = if fuels(k) { full } else { have - run.far(from, k) };
            from = k;
        }
        fuels(to) || run.nearest(to).map_or(0., |k| run.far(to, k)) < have
    }
    /// The place that the ring leads to, on the map.
    pub(crate) fn next_stop(&self) -> Option<usize> {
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
    /// The same as a share of the tanks, for a mark on the gauge, and whether they have
    /// less than that.
    pub fn jump_mark(&self) -> Option<(f32, bool)> {
        // Nothing burns on the way to where somebody leads them.
        let led = self.story().is_some_and(|s| s.here.is_some() && s.next.is_some());
        if self.slot != 0 || led || self.trip().is_some() {
            return None;
        }
        let (need, (have, most)) = (self.jump_fuel(), self.tanks());
        (need > 0. && most > 0.).then(|| (need / most, need > have))
    }
    /// What it costs to fill the tanks.
    pub fn fuel_bill(&self) -> f32 {
        let (have, most) = self.tanks();
        ((most - have).max(0.) * RUN_FUEL.get()).ceil()
    }
    /// Full tanks, or as much as they can pay for. It is always enough for the next jump that
    /// they chose and to get to some more on the way ahead, on credit if need be. Returns what
    /// it came to.
    pub(crate) fn refuel(&mut self) -> f32 {
        let bank = self.job.as_ref().map_or(0., |j| j.bank);
        let (have, most) = self.tanks();
        let room = (most - have).max(0.) * 0.9999;
        let next = self.run().map_or(0., |r| {
            let hops = [r.dest, r.nearest(r.at)];
            hops.into_iter().flatten().map(|k| r.far(r.at, k)).fold(DRY_RUN, f32::max)
        });
        let least = next * 1.1 * self.thirst() - have;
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
    /// How many more of each module there are in a design than in the crew's ship, and
    /// what a new one costs.
    pub(crate) fn changes(&self, next: &Design) -> std::collections::BTreeMap<&'static str, (i32, f32)> {
        let mut count: std::collections::BTreeMap<_, (i32, f32)> = Default::default();
        for m in next.modules() {
            count.entry(m.id).or_insert((0, m.cost)).0 += 1;
        }
        for m in self.home().0.iter().flat_map(|d| d.modules()) {
            count.entry(m.id).or_insert((0, m.cost)).0 -= 1;
        }
        count
    }
    /// What the yard wants for making the crew's ship into this one, repairs and
    /// supplies and all. Less than nothing if they get something back.
    pub fn quote(&self, next: &Design) -> Bill {
        let swap = |n: f32, price: f32| n * price * if n > 0. { 1. } else { RUN_TRADE.get() };
        let spares = self.spares();
        let changes = self.changes(next);
        let parts = changes.iter().map(|(id, (n, price))| {
            let own = spares.get(id).map_or(0, |k| *k as i32).min(*n).max(0);
            swap((n - own) as f32, *price)
        });
        let parts = parts.sum();
        // Whatever is still aboard does not have to be bought again.
        let items = match self.slot {
            0 => Some(&self.items),
            _ => self.vessel(0).map(|o| &o.items),
        };
        let mut have = vec![0; crate::modules::catalog().items.len()];
        items.into_iter().flatten().filter(|i| i.worth.is_none()).for_each(|i| have[i.kind] += 1);
        let goods = next.goods().into_iter().zip(have).enumerate();
        let supplies = goods.map(|(k, (want, have))| {
            swap(want as f32 - have as f32, crate::depot::cost(k).unwrap_or(0.))
        });
        let supplies = supplies.sum();
        let hurt = |p: &crate::ship::Pod| match p.wrecked {
            true => 1.,
            false => (p.scars / (p.built as f32 * HULL_RUIN.get()).max(1.)).min(1.),
        };
        let pods = self.own_ship().into_iter().flat_map(|s| &s.pods);
        let repairs = pods.map(|p| hurt(p) * p.price).sum::<f32>() * RUN_REPAIR.get();
        Bill { parts, supplies, repairs, fuel: self.fuel_bill(), work: RUN_FITTING.get() }
    }
    /// The same at any time while the clamps hold the ship.
    pub(crate) fn top_up(&mut self) -> f32 {
        let job = self.job.as_ref();
        let held = job.is_some_and(|j| j.place == Place::Station && j.dock == Dock::Held && j.trip.is_none());
        if held { self.refuel() } else { 0. }
    }
    /// Go to a place on the map next, or no longer.
    pub fn chart(&mut self, k: usize) {
        if self.run().is_some_and(|r| r.end() == Some(k)) {
            self.job.as_mut().unwrap().run.forget_way();
            return self.each_crew(|s| s.notify("NOWHERE TO GO NEXT"));
        }
        if !self.run().is_some_and(|r| r.open(k)) {
            return self.refuse(k);
        }
        self.set_way(vec![k], None);
    }
    /// The system behind the gate that the crew is at.
    pub fn gate_ahead(&self) -> Option<usize> {
        let r = self.run()?;
        r.stops[r.at].on.filter(|_| r.stops[r.at].kind == Kind::Gate && self.at_station())
    }
    pub(crate) fn set_warp(&mut self) {
        let Some(to) = self.gate_ahead() else { return };
        let job = self.job.as_mut().unwrap();
        job.run.gate = job.run.gate.filter(|y| *y == to);
        (job.run.dest, job.run.warp) = (None, true);
        job.run.route.clear();
        job.run.marks.clear();
        let (name, toll) = (job.run.systems[to].name, job.run.toll());
        let what = if job.bank < toll { "YOU ARE SHORT OF IT" } else { "FLY INTO THE WORMHOLE" };
        self.each_crew(|s| s.notify(format!("WARP TO {name}   /   THE TOLL IS {toll:.0} CR   /   {what}")));
    }
    /// One of the contracts on the board of a station.
    pub fn choose(&mut self, k: usize) {
        let Some(job) = self.job.as_mut().filter(|j| j.place == Place::Station) else {
            return;
        };
        let c = match job.offers.get(k).copied() {
            Some(Post::Job(c)) => c,
            Some(Post::Task(n)) => return self.take_task(n),
            None => return,
        };
        let k = job.run.accept(c);
        if job.run.stops[k].seen {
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
    /// What a tanker wants for so many tonnes.
    pub fn tanker_bill(tonnes: f32) -> f32 {
        (tonnes * RUN_FUEL.get() * RUN_EMERGENCY.get()).ceil()
    }
    fn tanker(&mut self, tonnes: f32, why: &str) {
        let bill = Self::tanker_bill(tonnes);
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
        // Straight past the pumps.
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
        run.sense(SENSORS);
        if run.dest == Some(k) {
            // And on from there.
            run.dest = (!run.route.is_empty()).then(|| run.route.remove(0));
            if run.marks.first() == Some(&k) {
                run.marks.remove(0);
            }
            // Through the gate, if that is the way.
            run.warp = run.dest.is_none() && run.gate.is_some_and(|y| run.gate_to(y) == Some(k));
            if run.dest.is_some_and(|to| !self.reaches(to)) {
                self.retrace();
            }
        } else if run.dest.is_some() {
            run.marks.retain(|m| *m != k);
            self.retrace();
        }
    }
    /// Out of the gate of the next system.
    pub(crate) fn warp_to(&mut self, system: usize) {
        let loaded = self.carrying() > 0;
        self.leave_tasks();
        let job = self.job.as_mut().unwrap();
        job.bank -= job.run.toll();
        job.locker = None;
        job.run.enter(system);
        if loaded {
            // Containers can be handed over in any system.
            job.run.add_outpost(job.run.stops[0].pos);
        }
        let won = system == job.run.goal_system();
        if won {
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
            Kind::Task => s.task.is_some(),
            Kind::Bounty | Kind::Freight => !s.seen,
            Kind::Outpost => run.loaded,
            Kind::Station | Kind::Gate => story.listed().any(|t| t.to_port()),
            _ => false,
        }
    }
    /// Tasks that are to be done somewhere have a place on the map, and keep it until they go on
    /// somewhere else or end.
    pub(crate) fn map_tasks(&mut self) {
        let Some(job) = &self.job else { return };
        let mut all = Vec::new();
        for t in job.story.listed() {
            if let Some(site) = t.site() {
                all.push(((t.uid, site), t.mark(), t.from, self.is_at(t.uid, site)));
            }
        }
        let run = &mut self.job.as_mut().unwrap().run;
        let picked = run.marks.len();
        // Others may have come to where the crew is, and it goes on with them there.
        let at = &mut run.stops[run.at].task;
        if let Some(a) = all.iter().find(|a| a.3 && at.is_some_and(|t| t.0 == a.0.0)) {
            *at = Some(a.0);
        }
        for k in 0..run.stops.len() {
            if run.stops[k].task.is_some_and(|t| !all.iter().any(|a| a.0 == t)) {
                (run.stops[k].task, run.stops[k].seen) = (None, true);
                run.marks.retain(|m| *m != k);
            }
        }
        for (t, name, from, here) in all {
            if let Some(s) = run.stops.iter_mut().find(|s| s.task == Some(t)) {
                s.name = name;
            } else if !here {
                // Close to where they heard of it, or to where they are if they have brought it
                // along from another system.
                let by = if from.0 == run.here { from.1 } else { run.at };
                let range = if run.stops[by].kind.port() { BEACONS } else { SENSORS };
                let pos = run.spot(run.stops[by].pos, range);
                let mut s = Stop { known: true, ..stop(Kind::Task, pos, name) };
                s.task = Some(t);
                run.stops.push(s);
            }
        }
        if run.marks.len() < picked {
            self.retrace();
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
        if still && !lost && most > 0. && have < most * DRY && !self.brewing() {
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
