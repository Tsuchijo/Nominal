//! Lays out what there is in a system: gates and stations, ways between them from place to
//! place, some that lead nowhere, depots for fuel, and the planets that a good part of it
//! gathers around. What a ship sees, and how close to the star it gets, goes by distances as
//! seen from above.
use crate::{
    journey::{stop, Chart, Kind, Stop, System, BEACONS, SENSORS},
    maths::{cos, sin},
    space::{beside, free, moon, world, Dice, Kind as Star, Planet, MOST},
};
use glam::Vec3;
/// How far from the star anything can be, in AU.
pub const RIM: f32 = 16.8;
/// How close together two stations or gates can be, so that there are at least two stops
/// between them whatever the crew does, and how far apart to have a way from one to the other.
const NEAR: f32 = BEACONS + SENSORS + 0.2;
const LINK: f32 = 12.6;
/// The longest step on those ways. Nothing on them is at the very edge of what a ship sees.
const STEP: f32 = 2.8;
/// How close together two places can be, in the open and around a planet.
pub const APART: f32 = 1.6;
pub const CLOSE: f32 = 1.1;
/// The longest way from one fuel to the next on the way to a station, going only as far as
/// the sensors show each time, and how far fuel can be from anything.
pub const DRY_RUN: f32 = 8.;
const BACK: f32 = 5.6;
const STATIONS: [&str; 12] = [
    "KETTLE REST", "LOW TIDE", "HARROW DOCK", "PILGRIM", "SECOND WIND", "OLD ROPE", "MILLSTONE",
    "FAIR COPY", "DRY WELL", "TIN CUP", "LONG WAIT", "BRASS BELL",
];
const UNKNOWN: &str = "UNKNOWN SIGNAL";
const FUEL: &str = "FUEL DEPOT";
/// AU between two places as seen from above.
pub fn flat(a: Vec3, b: Vec3) -> f32 {
    a.with_y(0.).distance(b.with_y(0.))
}
/// How close to the star a straight way leads, as seen from above.
pub fn passes(a: Vec3, b: Vec3) -> f32 {
    let (a, b) = (a.with_y(0.), b.with_y(0.));
    let way = b - a;
    let t = -a.dot(way) / way.length_squared().max(1e-6);
    a.lerp(b, t.clamp(0., 1.)).length()
}
/// Everything in a system. It is the same for the same dice.
pub(crate) fn lay_out(y: &System, d: &mut Dice) -> Chart {
    // Again until all of it fits, which takes a few tries.
    loop {
        if let Some(c) = attempt(y, d) {
            return c;
        }
    }
}
pub(crate) fn attempt(y: &System, d: &mut Dice) -> Option<Chart> {
    let star = y.star();
    let mut m = Map { star, hot: star.hot_zone() + 0.05, d, stops: Vec::new(), planets: Vec::new(), ends: Vec::new() };
    m.ports(y)?;
    for link in m.links()? {
        m.way(link)?;
    }
    let across = (0..1 + m.d.pick(3)).filter(|_| m.cross_link()).count();
    if across == 0 {
        return None;
    }
    for _ in 0..2 + m.d.pick(3) {
        m.dead_end();
    }
    m.worlds();
    m.sort_out();
    m.sound().then_some(Chart { stops: m.stops, planets: m.planets })
}
struct Map<'a> {
    star: &'static Star,
    hot: f32,
    d: &'a mut Dice,
    stops: Vec<Stop>,
    planets: Vec<Planet>,
    /// The places on ways that lead nowhere, and whether each is the last one there.
    ends: Vec<(usize, bool)>,
}
impl Map<'_> {
    /// Nothing else is as close as that, and it is neither too hot nor too far out.
    fn clear(&self, at: Vec3, apart: f32) -> bool {
        (self.hot + 0.25..RIM).contains(&flat(at, Vec3::ZERO)) && self.stops.iter().all(|s| flat(s.pos, at) >= apart)
    }
    /// Whether a ship at one place sees the other with some room to spare, and can go there.
    fn step(&self, a: Vec3, b: Vec3) -> bool {
        flat(a, b) <= STEP && passes(a, b) > self.hot
    }
    /// The same for anything that it sees at all.
    fn sees(&self, a: Vec3, b: Vec3) -> bool {
        flat(a, b) <= SENSORS && passes(a, b) > self.hot
    }
    fn fuel_near(&self, at: Vec3) -> bool {
        let near = |s: &Stop| s.kind.fuels() && s.pos.distance(at) <= BACK && passes(s.pos, at) > self.hot;
        self.stops.iter().any(near)
    }
    /// The gates, the way in first, and the stations.
    fn ports(&mut self, y: &System) -> Option<()> {
        let d = &mut *self.d;
        let first = d.pick(STATIONS.len());
        let mut name = (first..).map(|k| STATIONS[k % STATIONS.len()]);
        let edge = |d: &mut Dice, turn: f32| {
            let far = 12.4 + 2.8 * d.roll();
            Vec3::new(far * cos(turn), d.wobble(1.2), far * sin(turn))
        };
        let turn = std::f32::consts::PI + d.wobble(0.55);
        // The crew begins at a station of the same kind.
        let called = if y.depth == 0 { name.next()? } else { "WARP GATE" };
        self.stops.push(Stop { seen: true, ..stop(Kind::Gate, edge(d, turn), called) });
        for (k, to) in y.next.iter().enumerate() {
            let turn = match y.next.len() {
                1 => d.wobble(0.85),
                _ => (2. * k as f32 - 1.) * (0.42 + 0.7 * d.roll()),
            };
            self.stops.push(Stop { on: Some(*to), ..stop(Kind::Gate, edge(d, turn), "WARP GATE") });
        }
        let few = y.next.len() > 1;
        for k in 0..if few { 3 } else { 4 } + self.d.pick(2) {
            // One of them is well inside, so that there is more than one way around the star.
            let (lo, hi) = (self.hot + 1.6, if k == 0 { (self.hot + 3.6).max(8.5) } else { RIM - 1.4 });
            let at = (0..60).find_map(|_| {
                let far = (lo * lo + (hi * hi - lo * lo) * self.d.roll()).sqrt();
                let at = self.d.turn() * far + Vec3::Y * self.d.wobble(1.4);
                self.clear(at, NEAR).then_some(at)
            })?;
            self.stops.push(stop(Kind::Station, at, name.next()?));
        }
        let apart = |k: usize| self.stops[..k].iter().all(|s| flat(s.pos, self.stops[k].pos) >= NEAR);
        (1..self.stops.len()).all(apart).then_some(())
    }
    /// Which of them have a way from one to the other. There are always two to each, so that the
    /// crew has a choice.
    fn links(&mut self) -> Option<Vec<[usize; 2]>> {
        let n = self.stops.len();
        let at = |k: usize| self.stops[k].pos;
        let fits = |a: usize, b: usize| {
            let (p, q) = (at(a), at(b));
            // Not by way of another one.
            let past = |k: usize| k != a && k != b && flat(at(k), p).max(flat(at(k), q)) < flat(p, q);
            flat(p, q) <= LINK && passes(p, q) > self.hot - 1. && !(0..n).any(past)
        };
        let mut all: Vec<[usize; 2]> = Vec::new();
        for a in 0..n {
            all.extend((a + 1..n).filter(|b| fits(a, *b)).map(|b| [a, b]));
        }
        let joined = |all: &[[usize; 2]], skip: usize| {
            let mut seen = vec![false; n];
            seen[0] = true;
            for _ in 0..n {
                for (_, [a, b]) in all.iter().enumerate().filter(|l| l.0 != skip) {
                    if seen[*a] || seen[*b] {
                        (seen[*a], seen[*b]) = (true, true);
                    }
                }
            }
            seen.iter().all(|s| *s)
        };
        // Any one of them could be missing.
        let holds = |all: &[[usize; 2]]| (0..=all.len()).all(|skip| joined(all, skip));
        if !holds(&all) {
            return None;
        }
        let most = n + self.d.pick(3);
        for _ in 0..3 * all.len() {
            if all.len() <= most {
                break;
            }
            let k = self.d.pick(all.len());
            let gone = all.swap_remove(k);
            if !holds(&all) {
                all.push(gone);
            }
        }
        Some(all)
    }
    /// Places in an uneven bow from one station to another. Where it comes by one that is there
    /// already, two ways cross.
    fn way(&mut self, [a, b]: [usize; 2]) -> Option<()> {
        let (p, q) = (self.stops[a].pos, self.stops[b].pos);
        let long = flat(p, q);
        let across = (q - p).with_y(0.).cross(Vec3::Y).normalize_or(Vec3::Z);
        let out = if (p + q).dot(across) < 0. { -1. } else { 1. };
        let close = passes(p, q) < self.hot + 1.4;
        let row = (0..80).find_map(|t| {
            let bow = if close { out * self.d.roll() } else { self.d.wobble(1.) } * long * (0.17 + 0.002 * t as f32);
            let mid = (p + q) * 0.5 + across * bow * 2.;
            let steps = (long * 1.05 / (2.25 + 0.45 * self.d.roll())).ceil() as usize;
            // The last ones are closer to the stations.
            let mut parts: Vec<f32> = (0..steps).map(|_| 1. + self.d.wobble(0.25)).collect();
            parts[0] *= 0.85;
            parts[steps - 1] *= 0.85;
            let all: f32 = parts.iter().sum();
            let (mut row, mut t) = (vec![(Some(a), p)], 0.);
            for part in &parts[..steps - 1] {
                t += part / all;
                let bend = p.lerp(mid, t).lerp(mid.lerp(q, t), t);
                let at = bend + across * self.d.wobble(0.4) + Vec3::Y * self.d.wobble(0.8);
                let at = at.with_y(at.y.clamp(-3., 3.));
                let there = (0..self.stops.len()).find(|k| !self.stops[*k].kind.port() && flat(self.stops[*k].pos, at) < 1.5);
                match there {
                    Some(k) if row.iter().any(|r| r.0 == Some(k)) => return None,
                    Some(k) => row.push((there, self.stops[k].pos)),
                    None if !self.clear(at, APART) || row.iter().any(|r| flat(r.1, at) < APART) => return None,
                    None => row.push((None, at)),
                }
            }
            row.push((Some(b), q));
            // Docked at one end they see some of it. From there on it is three stops at most.
            let stops = |row: &mut dyn DoubleEndedIterator<Item = &(Option<usize>, Vec3)>| {
                let all: Vec<Vec3> = row.map(|r| r.1).collect();
                let seen = |at: &Vec3| flat(all[0], *at) <= BEACONS && passes(all[0], *at) > self.hot;
                all.len() - 1 - all.iter().rposition(seen).unwrap_or(0)
            };
            let good = row.windows(2).all(|w| self.step(w[0].1, w[1].1))
                && stops(&mut row.iter()).max(stops(&mut row.iter().rev())) <= 3;
            good.then_some(row)
        })?;
        let mut way = Vec::new();
        for (k, at) in row {
            way.push(k.unwrap_or(self.stops.len()));
            if k.is_none() {
                self.stops.push(stop(Kind::Signal, at, UNKNOWN));
            }
        }
        self.fuel(&way)
    }
    /// A depot about half way, in one of the places or beside it, if it takes one.
    fn fuel(&mut self, way: &[usize]) -> Option<()> {
        let mut far = vec![0.];
        for w in way.windows(2) {
            far.push(far[far.len() - 1] + self.stops[w[0]].pos.distance(self.stops[w[1]].pos));
        }
        let all = far[far.len() - 1];
        let dry = |k: usize| far[k].max(all - far[k]);
        let inner = 1..way.len() - 1;
        if all <= DRY_RUN || inner.clone().any(|k| self.stops[way[k]].kind == Kind::Fuel && dry(k) <= DRY_RUN) {
            return Some(());
        }
        let mid = inner.min_by(|a, b| dry(*a).total_cmp(&dry(*b))).filter(|k| dry(*k) <= DRY_RUN)?;
        let by = self.stops[way[mid]].pos;
        let tries = if self.d.roll() < 0.6 { 12 } else { 0 };
        let aside = (0..tries).find_map(|_| {
            let at = by + self.d.turn() * (1.3 + 0.9 * self.d.roll()) + Vec3::Y * self.d.wobble(0.6);
            let off = at.distance(by);
            (dry(mid) + off <= DRY_RUN && self.clear(at, 1.3) && self.step(by, at)).then_some(at)
        });
        match aside {
            Some(at) => self.stops.push(stop(Kind::Fuel, at, FUEL)),
            None => (self.stops[way[mid]].kind, self.stops[way[mid]].name) = (Kind::Fuel, FUEL),
        }
        Some(())
    }
    /// A way across the middle, between two places that are a long way apart otherwise.
    fn cross_link(&mut self) -> bool {
        let n = self.stops.len();
        let at: Vec<Vec3> = self.stops.iter().map(|s| s.pos).collect();
        let next: Vec<Vec<usize>> = (0..n).map(|a| (0..n).filter(|b| *b != a && self.sees(at[a], at[*b])).collect()).collect();
        // Every pair, with how many jumps it saves.
        let mut all = Vec::new();
        for a in 0..n {
            let (mut jumps, mut row) = (vec![0; n], vec![a]);
            for k in 0.. {
                let Some(&c) = row.get(k) else { break };
                for &b in &next[c] {
                    if b != a && jumps[b] == 0 {
                        jumps[b] = jumps[c] + 1;
                        row.push(b);
                    }
                }
            }
            all.extend((0..a).filter_map(|b| {
                let far = flat(at[a], at[b]);
                let saved = jumps[b] as f32 - far / 2.4;
                let good = (4.6..16.).contains(&far) && saved > 2.5 && passes(at[a], at[b]) > self.hot * 0.6;
                good.then_some((saved, a, b))
            }));
        }
        let fuel = |m: &Self, at: Vec3| {
            let all = m.stops.iter().filter(|s| s.kind.fuels()).map(|s| s.pos.distance(at));
            all.fold(f32::INFINITY, f32::min)
        };
        for _ in 0..if all.is_empty() { 0 } else { 60 } {
            // Rather one that saves more.
            let some = [0; 3].map(|_| all[self.d.pick(all.len())]);
            let (_, a, b) = some.into_iter().max_by(|x, y| x.0.total_cmp(&y.0)).unwrap();
            let (p, q) = (at[a], at[b]);
            let long = flat(p, q);
            let bow = self.d.wobble(0.22);
            let across = (q - p).with_y(0.).cross(Vec3::Y).normalize_or(Vec3::Z) * bow * long;
            let steps = (long * (1.04 + 2.7 * bow * bow) / 2.5).ceil() as usize;
            let mut row = vec![p];
            for k in 1..steps {
                let t = (k as f32 + self.d.wobble(0.15)) / steps as f32;
                let at = p.lerp(q, t) + across * (4. * t * (1. - t)) + Vec3::Y * self.d.wobble(0.7);
                row.push(at.with_y(at.y.clamp(-3., 3.)));
            }
            row.push(q);
            let inner = 1..steps;
            if !row.windows(2).all(|w| self.step(w[0], w[1])) || !row[inner.clone()].iter().all(|at| self.clear(*at, 2.)) {
                continue;
            }
            // Fuel on the way, as late as it can be.
            let (mut dry, last) = (fuel(self, p), fuel(self, q));
            let mut depots = Vec::new();
            for k in 1..=steps {
                dry += row[k - 1].distance(row[k]);
                let next = row.get(k + 1).map_or(0., |at| at.distance(row[k]));
                if k < steps && dry + next + if k + 1 == steps { last } else { 0. } > DRY_RUN && dry <= DRY_RUN {
                    depots.push(k);
                    dry = 0.;
                }
            }
            if dry + last > DRY_RUN {
                continue;
            }
            for k in inner {
                self.stops.push(if depots.contains(&k) { stop(Kind::Fuel, row[k], FUEL) } else { stop(Kind::Signal, row[k], UNKNOWN) });
            }
            return true;
        }
        false
    }
    /// One to three places that lead away from everything else.
    fn dead_end(&mut self) {
        let row = (0..60).find_map(|_| {
            let from = self.d.pick(self.stops.len());
            let (mut last, mut turn) = (self.stops[from].pos, self.d.turn());
            let mut row: Vec<Vec3> = Vec::new();
            for _ in 0..1 + self.d.pick(3) {
                turn = (turn + self.d.turn() * 0.5).normalize_or(turn);
                let at = last + turn * (1.9 + 0.85 * self.d.roll()) + Vec3::Y * self.d.wobble(0.9);
                let at = at.with_y(at.y.clamp(-3., 3.));
                // Nothing else sees it, or it would be on a way to somewhere.
                let others = self.stops.iter().enumerate().filter(|s| !row.is_empty() || s.0 != from).map(|s| s.1.pos);
                let before = row.iter().take(row.len().max(1) - 1).copied();
                if !self.clear(at, APART) || !self.step(last, at) || others.chain(before).any(|p| flat(p, at) <= SENSORS) {
                    return None;
                }
                row.push(at);
                last = at;
            }
            // So far out there has to be fuel at the end of it.
            let dry = !row.iter().all(|at| self.fuel_near(*at));
            (!dry || row.len() == 3).then_some((row, dry))
        });
        let Some((row, dry)) = row else { return };
        let n = row.len();
        for (k, at) in row.into_iter().enumerate() {
            self.ends.push((self.stops.len(), k + 1 == n));
            self.stops.push(if dry && k + 1 == n { stop(Kind::Fuel, at, FUEL) } else { stop(Kind::Signal, at, UNKNOWN) });
        }
    }
    /// Planets beside some of the places, and more places around those. Those of gas always have
    /// fuel, so a planet says something about what there is before anybody has been there.
    fn worlds(&mut self) {
        let hosts: Vec<(usize, f32)> = (0..self.stops.len()).map(|k| {
            let end = self.ends.iter().any(|e| *e == (k, true));
            (k, match self.stops[k].kind {
                _ if k == 0 => 1.,
                Kind::Fuel if end => 1.,
                Kind::Station | Kind::Gate => 0.7,
                Kind::Fuel => 0.5,
                _ if end => 0.45,
                _ => 0.1,
            })
        }).collect();
        for (k, chance) in hosts {
            if self.d.roll() >= chance || self.planets.len() + 2 > MOST {
                continue;
            }
            let gas = match self.stops[k].kind {
                Kind::Fuel => Some(true),
                kind if kind.port() => None,
                _ => Some(false),
            };
            let all: Vec<Vec3> = self.stops.iter().map(|s| s.pos).collect();
            let Some(w) = beside(self.star, self.d, all[k], gas, &self.planets, &all) else { continue };
            self.planets.push(Planet { by: Some(k), ..w });
            if self.d.roll() < 0.5 {
                let m = moon(self.d, &w, None);
                self.planets.push(m);
            }
            let few = (chance == 1. && k > 0) as usize;
            let more = if self.d.roll() < 0.6 { 1 + self.d.pick(2 + w.ring as usize) } else { few };
            for _ in 0..more {
                self.orbit(&w);
            }
        }
        // And some with nothing there at all.
        for _ in 0..2 + self.d.pick(2) {
            let far = self.hot + 0.5 + (RIM - 2. - self.hot) * self.d.roll();
            let w = Planet { pos: self.d.turn() * far + Vec3::Y * self.d.wobble(0.8), ..world(self.star, self.d, far, Some(false)) };
            if self.planets.len() < MOST && free(&self.planets, &w) && self.stops.iter().all(|s| s.pos.distance(w.pos) > w.reach() + 0.9) {
                self.planets.push(w);
            }
        }
    }
    /// One more place around a planet, sometimes at a moon of it.
    fn orbit(&mut self, w: &Planet) {
        let at = (0..14).find_map(|_| {
            let far = (w.reach() * 1.15).max(0.75) * (1. + 0.35 * self.d.roll());
            let at = w.pos + self.d.turn() * far + Vec3::Y * self.d.wobble(0.3);
            let apart = self.planets.iter().all(|p| p.pos.distance(at) > p.reach() * 1.1);
            let good = apart && self.clear(at, CLOSE) && self.stops.iter().any(|s| self.step(s.pos, at)) && self.fuel_near(at);
            good.then_some(at)
        });
        let Some(at) = at else { return };
        self.stops.push(stop(Kind::Signal, at, UNKNOWN));
        if self.d.roll() < 0.4 && self.planets.len() < MOST {
            let m = moon(self.d, w, Some(at));
            self.planets.push(m);
        }
    }
    /// What there is in each place. Asteroids are mostly in belts and at planets with rings,
    /// wrecks where there is traffic, and signals come from far off. There are as many of each
    /// everywhere.
    fn sort_out(&mut self) {
        let mut all: Vec<(usize, f32, f32)> = Vec::new();
        for k in (0..self.stops.len()).filter(|k| self.stops[*k].kind == Kind::Signal) {
            let at = self.stops[k].pos;
            let far = flat(at, Vec3::ZERO);
            let belt = self.star.belts.iter().any(|b| (b - far).abs() < 0.8);
            let near = |p: &&Planet| !p.moon && p.pos.distance(at) < p.reach() + 1.;
            let world = self.planets.iter().find(near);
            let rock = belt as u8 as f32 + world.is_some_and(|w| w.ring) as u8 as f32 + self.d.roll();
            let lost = self.ends.iter().any(|e| e.0 == k) as u8 as f32 * 0.6 + world.is_none() as u8 as f32 * 0.3;
            all.push((k, rock, lost + self.d.roll()));
        }
        let third = all.len().div_ceil(3);
        all.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (k, ..) in all.drain(..third) {
            self.stops[k].kind = Kind::Rock;
        }
        all.sort_by(|a, b| b.2.total_cmp(&a.2));
        for (k, ..) in all.into_iter().skip(third) {
            self.stops[k].kind = Kind::Wreck;
        }
    }
    /// Whether the crew gets everywhere, and back to some fuel from there.
    fn sound(&self) -> bool {
        let n = self.stops.len();
        let (mut seen, mut open) = (vec![false; n], vec![0]);
        seen[0] = true;
        while let Some(a) = open.pop() {
            for b in 0..n {
                let (p, q) = (self.stops[a].pos, self.stops[b].pos);
                if !seen[b] && self.sees(p, q) {
                    seen[b] = true;
                    open.push(b);
                }
            }
        }
        seen.iter().all(|s| *s) && self.stops.iter().all(|s| s.kind.fuels() || self.fuel_near(s.pos))
    }
}
