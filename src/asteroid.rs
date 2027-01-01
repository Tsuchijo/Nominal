//! The third kind of contract: an asteroid. Each is one thing all the way through:
//! metal, ice with the tail of a comet, or plain rock that nobody pays for. It is
//! taken apart, hauled and sold like a wreck, and every cell of it counts, wherever it
//! ends up. Around those of rock drift smaller ones of metal and ice.
use crate::{
    brick_origin, encounter::Vessel, salvage::Job, sim::Sim, station::Contract, systems::DENSITY,
    torpedo::noise, Volume, BRICKS, CELLS, DIM,
};
use glam::{IVec3, Quat, Vec3};
/// Material of plain rock. Numbers this high are not used by anything else.
pub const ROCK: u8 = 254;
/// Something worth digging for.
pub struct Ore {
    pub name: &'static str,
    /// For places with little room, and in a list of what a scan found.
    pub short: &'static str,
    /// What a scan calls it.
    pub seam: &'static str,
    /// The item that it is pressed into, and the tonnes in one.
    pub cube: &'static str,
    pub load: f32,
    pub material: u8,
    /// Credits for a tonne.
    pub pay: f32,
}
const fn ore(
    name: &'static str,
    short: &'static str,
    seam: &'static str,
    cube: &'static str,
    load: f32,
    material: u8,
    pay: f32,
) -> Ore {
    Ore {
        name,
        short,
        seam,
        cube,
        load,
        material,
        pay,
    }
}
pub const KINDS: usize = 3;
/// What nearly everything is made of.
pub const METAL: usize = 0;
/// Never found in rock. Raiders hoard it.
pub const GOLD: usize = 1;
/// No metal, but it is dug up, pressed and sold like one, and melts into water.
pub const ICE: usize = 2;
/// Rock is worth nothing. What pays less is pressed into heavier cubes.
#[rustfmt::skip]
pub const ORES: [Ore; KINDS] = [
    ore("METAL", "METAL", "SOLID METAL", "METAL_CUBE", 1., 250, 600.),
    ore("GOLD", "GOLD", "GOLD", "GOLD_CUBE", 0.25, 255, 12_000.),
    ore("ICE", "ICE", "SOLID ICE", "ICE_CUBE", 1., 249, 250.),
];
/// Tonnes of each.
pub type Metals = [f32; KINDS];
pub fn tonnes(m: &Metals) -> f32 {
    m.iter().fold(0., |a, b| a + b)
}
/// What they sell for.
pub fn value(m: &Metals) -> f32 {
    m.iter().zip(&ORES).fold(0., |a, (t, o)| a + t * o.pay)
}
/// The ones there are any of, the most valuable first.
pub fn present(m: &Metals) -> Vec<usize> {
    let mut all: Vec<usize> = (0..KINDS).filter(|k| m[*k] > 1e-6).collect();
    all.sort_by(|a, b| (m[*b] * ORES[*b].pay).total_cmp(&(m[*a] * ORES[*a].pay)));
    all
}
pub fn ore_of(material: u8) -> Option<usize> {
    ORES.iter().position(|o| o.material == material)
}
/// Asteroids in the order they come up: name, rough radius in cells, what they are made
/// of all the way through, and about how many tonnes that is. No ore is plain rock.
const TYPES: [(&str, f32, Option<usize>, f32); 5] = [
    ("METAL ASTEROID", 58., Some(METAL), 70.),
    ("ICE COMET", 84., Some(ICE), 210.),
    ("LARGE METAL ASTEROID", 72., Some(METAL), 135.),
    ("ROCK ASTEROID", 88., None, 0.),
    ("LARGE ICE COMET", 102., Some(ICE), 380.),
];
/// Contracts for asteroids are numbered from here.
const FIRST: u32 = 1 << 21;
/// Owner of the small rocks that drift about anywhere. They belong to no place.
pub const STRAY: usize = usize::MAX;
/// The most of them in one place, and how small and large they are, in cells. Those of
/// metal are smaller.
const STRAYS: f32 = 4.;
const PEBBLE: (f32, f32) = (12., 28.);
const NUGGET: (f32, f32) = (8., 16.);
/// How many there are around an asteroid of rock.
const SWARM: u32 = 6;
/// Metres that they keep away from ships and from the ring at first.
const BERTH: f32 = 30.;
/// Where it floats, in metres from the ship.
const POST: Vec3 = Vec3::new(7., -4., -90.);
/// How far the surface is worn in and out, in cells.
const ROUGH: f32 = 7.;
/// An asteroid for the board.
pub(crate) fn offer(round: u32) -> Contract {
    let (name, _, ore, tonnes) = TYPES[round as usize % TYPES.len()];
    let mut metals = Metals::default();
    if let Some(k) = ore {
        metals[k] = tonnes;
    }
    Contract {
        number: FIRST + round,
        name,
        parts: 0,
        value: value(&metals),
        bounty: 0.,
        loot: 0.,
        freight: 0,
        metals,
    }
}
pub(crate) fn mined(number: u32) -> bool {
    (FIRST..2 * FIRST).contains(&number)
}
/// Tonnes of each metal among some cells.
pub(crate) fn assay(cells: &[u8]) -> Metals {
    let mut n = [0u32; KINDS];
    // Nearly all of it is something else.
    for c in cells.iter().filter(|c| **c >= ORES[ICE].material) {
        if let Some(k) = ore_of(*c) {
            n[k] += 1;
        }
    }
    n.map(|n| n as f32 / DENSITY)
}
/// Tonnes of each metal in a hull.
pub(crate) fn metals_in(v: &Volume) -> Metals {
    let mut sum = [0.; KINDS];
    for b in (0..BRICKS).filter(|b| v.counts[*b] > 0) {
        for (s, m) in sum.iter_mut().zip(assay(&v.cells[b * CELLS..][..CELLS])) {
            *s += m;
        }
    }
    sum
}
/// What ore there is in a hull, the most valuable first: which, the middle of it, and the
/// tonnes.
pub(crate) fn seams(v: &Volume) -> Vec<(usize, Vec3, f32)> {
    let mut all = [(Vec3::ZERO, 0f32); KINDS];
    for b in (0..BRICKS).filter(|b| v.counts[*b] > 0) {
        let at = brick_origin(b).as_vec3() + 4.;
        for (sum, t) in all.iter_mut().zip(assay(&v.cells[b * CELLS..][..CELLS])) {
            sum.0 += at * t;
            sum.1 += t;
        }
    }
    let all = all.into_iter().enumerate().filter(|(_, b)| b.1 > 0.01);
    let mut out: Vec<_> = all.map(|(k, (sum, t))| (k, sum / t, t)).collect();
    let pay = |s: &(usize, Vec3, f32)| s.2 * ORES[s.0].pay;
    out.sort_by(|a, b| pay(b).total_cmp(&pay(a)));
    out
}
/// Smooth noise from -1 to 1 that changes over about one unit.
pub(crate) fn bumps(p: Vec3, seed: u32) -> f32 {
    let (cell, t) = (p.floor(), p - p.floor());
    let t = t * t * (3. - 2. * t);
    let cell = cell.as_ivec3();
    let mut sum = 0.;
    for k in 0..8 {
        let d = IVec3::new(k & 1, k >> 1 & 1, k >> 2);
        let c = (cell + d).as_uvec3();
        let n = c.x.wrapping_mul(73_856_093)
            ^ c.y.wrapping_mul(19_349_663)
            ^ c.z.wrapping_mul(83_492_791);
        let near = Vec3::select(d.cmpeq(IVec3::ONE), t, 1. - t);
        sum += near.element_product() * noise(n ^ seed);
    }
    sum * 2. - 1.
}
/// Random numbers in a row, the same every time for the same seed.
struct Dice(u32);
impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(1);
        noise(self.0)
    }
    /// A direction.
    fn way(&mut self) -> Vec3 {
        let v = Vec3::new(self.roll(), self.roll(), self.roll()) * 2. - 1.;
        v.normalize_or(Vec3::X)
    }
}
/// The material of an ore, or of rock.
pub(crate) fn stone(ore: Option<usize>) -> u8 {
    ore.map_or(ROCK, |k| ORES[k].material)
}
/// The rock itself: a few lumps grown together, with craters.
fn carve(v: &mut Volume, radius: f32, of: u8, dice: &mut Dice) {
    let center = (DIM / 2).as_vec3();
    let mut lumps = vec![(center, radius * 0.82)];
    for _ in 0..5 {
        let r = radius * (0.35 + 0.3 * dice.roll());
        lumps.push((center + dice.way() * (radius - r * 0.8), r));
    }
    let craters: Vec<_> = (0..6)
        .map(|_| {
            let r = radius * (0.2 + 0.25 * dice.roll());
            (center + dice.way() * (radius + r * 0.35), r)
        })
        .collect();
    let seed = dice.0;
    let reach = IVec3::splat((radius * 1.35 + ROUGH) as i32);
    let (lo, hi) = (DIM / 2 - reach, DIM / 2 + reach);
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let c = IVec3::new(x, y, z);
                let p = c.as_vec3() + 0.5;
                let depth = |(at, r): &(Vec3, f32)| p.distance(*at) - r;
                let out = lumps.iter().map(depth).fold(f32::INFINITY, f32::min);
                if out > ROUGH {
                    continue;
                }
                let dent = craters.iter().map(depth).fold(f32::INFINITY, f32::min);
                let mut out = out.max(-dent);
                // Only close to the surface does it matter.
                if out.abs() < ROUGH {
                    out += bumps(p / 26., seed) * ROUGH * 0.65;
                    out += bumps(p / 7., seed ^ 77) * ROUGH * 0.3;
                }
                if out < 0. {
                    v.set(c, of);
                }
            }
        }
    }
}
/// The same number and seed give the same asteroid.
fn asteroid(number: u32, seed: u32) -> (Sim, &'static str) {
    let (name, radius, ore, _) = TYPES[(number - FIRST) as usize % TYPES.len()];
    let mut dice = Dice(seed.wrapping_mul(7919) ^ number.wrapping_mul(104_729));
    let mut v = Volume::empty();
    carve(&mut v, radius, stone(ore), &mut dice);
    let mut s = Sim::adrift(v);
    s.name = if ore == Some(ICE) { "COMET" } else { "ASTEROID" };
    s.mine = false;
    s.slot = 1;
    s.derelict = true;
    s.flight.pos = POST;
    let (y, z) = (dice.roll() * 6., dice.roll() - 0.5);
    s.flight.attitude = (Quat::from_rotation_y(y) * Quat::from_rotation_z(z)).normalize();
    (s, name)
}
/// One that a scenario asks for.
pub(crate) fn lump(r: &crate::quest::Rock, seed: u32) -> Sim {
    let mut dice = Dice(seed.wrapping_mul(7919));
    let mut v = Volume::empty();
    carve(&mut v, r.size, stone(r.of.ore()), &mut dice);
    if let Some(h) = &r.heart {
        // Somewhere off the middle, and not quite round.
        let ball = (h.t * DENSITY * 0.75 / std::f32::consts::PI).cbrt();
        let at = (DIM / 2).as_vec3() + dice.way() * (r.size * 0.62 - ball) * (0.3 + 0.7 * dice.roll());
        let reach = IVec3::splat(ball as i32 + 4);
        let mid = at.as_ivec3();
        let salt = dice.0;
        for c in crate::ship::cells((mid - reach, mid + reach)) {
            let p = c.as_vec3() + 0.5;
            if p.distance(at) + bumps(p / 6., salt) * 2.2 < ball && v.get(c) != 0 {
                v.set(c, stone(h.of.ore()));
            }
        }
    }
    let mut s = Sim::adrift(v);
    s.name = if r.of.ore() == Some(ICE) { "COMET" } else { "ASTEROID" };
    s.mine = false;
    s.derelict = true;
    let (y, z) = (dice.roll() * 6., dice.roll() - 0.5);
    s.flight.attitude = (Quat::from_rotation_y(y) * Quat::from_rotation_z(z)).normalize();
    s
}
impl Sim {
    /// Tonnes of an ore that the crew has with them or has brought to the station they are
    /// at, and the most of that in one piece.
    pub fn ore_in_hand(&self, k: usize) -> (f32, f32) {
        // What is stuck in a machine cannot be handed over.
        let all = self.secured(false).into_iter().chain(self.offered());
        let sum = all.map(|w| w.metals[k]).fold(0., |a, b| a + b);
        let one = self.brought(k).first().map_or(0., |b| b.0);
        (sum, one)
    }
    /// Pieces of an ore that are aboard the crew's ship or in a bay of the station, the
    /// largest first.
    fn brought(&self, k: usize) -> Vec<(f32, u32)> {
        let aboard = self.pieces_aboard();
        let here = |b: &&crate::fracture::Body| b.rest.is_some() || aboard.contains(&b.id);
        let of = |b: &crate::fracture::Body| Some((b.worth.as_ref()?.metals[k], b.id));
        let mut all: Vec<_> = self.debris.bodies.iter().filter(here).filter_map(of).filter(|b| b.0 > 0.).collect();
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        all
    }
    /// Take so many tonnes of an ore away from the crew: loose pieces first, then cubes from
    /// the pens and the shelves, wherever they are.
    pub(crate) fn hand_in(&mut self, k: usize, t: f32) {
        let mut left = t;
        for (tonnes, id) in self.brought(k) {
            if left <= 0.01 {
                return;
            }
            self.free_piece(id);
            if let Some(i) = self.debris.find(id) {
                self.debris.remove(i);
                left -= tonnes;
            }
        }
        for slot in [0, 1] {
            self.try_aboard(slot, |s| {
                let of = |i: &crate::items::Item| i.worth.as_ref().map_or(0., |w| w.metals[k]);
                for pile in 0..s.piles.len() {
                    for i in (0..s.piles[pile].cubes.len()).rev() {
                        let has = s.piles[pile].cubes[i].as_ref().map_or(0., |c| of(&c.item));
                        if has > 0. && left > 0.01 {
                            s.take_stored(pile, i);
                            left -= has;
                        }
                    }
                }
                s.survey();
                while let Some(i) = s.items.iter().position(|i| of(i) > 0.).filter(|_| left > 0.01) {
                    left -= of(&s.items[i]);
                    s.remove_item(i);
                }
            });
        }
        if left > 0.01 {
            let mut taken = left;
            self.clear_cart(|i| {
                let has = i.worth.as_ref().map_or(0., |w| w.metals[k]);
                let take = has > 0. && taken > 0.01;
                taken -= if take { has } else { 0. };
                take
            });
        }
    }
    /// A ship and crew already beside an asteroid.
    pub fn mining(design: &crate::parts::Design, seed: u32, round: u32, two: bool) -> Self {
        let mut a = Self::with_crew(design, two);
        a.job = Some(Job::new(seed));
        a.find_asteroid(FIRST + round);
        a.each_crew(|s| {
            s.notify("ASTEROID AHEAD   /   TAKE THE HELM AND BRING HER IN CLOSE");
            s.remaining = 9.;
        });
        a
    }
    /// Swap whatever is nearby for an asteroid.
    pub(crate) fn find_asteroid(&mut self, number: u32) {
        let seed = self.job.as_ref().expect("a job").seed;
        let (b, name) = asteroid(number, seed);
        self.survey_wreck(&b, number, name);
        let job = self.job.as_mut().unwrap();
        job.metals = metals_in(&b.hull);
        job.rocks.push(1);
        self.meet(Vessel::from(b));
        self.visit(|s| s.fracture());
        self.appraise();
    }
    /// Now and then a few small asteroids drift about where the crew has come to, most of
    /// them of ice or metal. The same place always has the same ones.
    pub fn strew(&mut self) {
        let Some(job) = &self.job else { return };
        let gate = job.gate;
        let mut dice = Dice(job.seed.wrapping_mul(6151) ^ job.number.wrapping_mul(50_331_653));
        // The crew's ship comes to rest in the middle, flying ahead.
        let there = self.other.as_ref().map_or(POST, |o| o.flight.pos);
        let barren = mined(job.number) && tonnes(&job.metals) <= 0.;
        let count = match (dice.roll() * (STRAYS + 1.)) as u32 {
            _ if barren => SWARM,
            n => n.min(STRAYS as u32),
        };
        if count == 0 {
            return;
        }
        let mut v = Volume::empty();
        for _ in 0..count {
            // Somewhere between the two ships and off to one side.
            let mut spots = (0..20).map(|_| {
                let along = there * (0.2 + 0.8 * dice.roll());
                along + dice.way() * (30. + 45. * dice.roll())
            });
            let clear = |p: &Vec3| {
                let others = self.debris.bodies.iter().filter(|b| b.owner == STRAY);
                let near = |q: Vec3, far: f32| p.distance(q) < far;
                let path = Vec3::Z * p.z.max(0.);
                ![gate, there, path].into_iter().any(|q| near(q, BERTH))
                    && !others.map(|b| b.pos).any(|s| near(s, 8.))
            };
            let Some(at) = spots.find(clear) else {
                continue;
            };
            // A third are only rock, which is of no use to anybody.
            let ore = match dice.roll() * if barren { 0.67 } else { 1. } {
                n if n < 0.33 => Some(ICE),
                n if n < 0.67 => Some(METAL),
                _ => None,
            };
            let (small, large) = if ore == Some(METAL) { NUGGET } else { PEBBLE };
            let radius = small + (large - small) * dice.roll();
            carve(&mut v, radius, stone(ore), &mut dice);
            let n = self.debris.bodies.len();
            self.debris.swallow(&mut v, &self.flight, STRAY);
            // Without room for it the cells would end up in the next one.
            if self.debris.bodies.len() == n {
                break;
            }
            let b = self.debris.bodies.last_mut().expect("a rock");
            b.pos = at;
            b.velocity = dice.way() * 0.15 * dice.roll();
            b.spin = dice.way() * 0.12 * dice.roll();
            b.rotation = Quat::from_scaled_axis(dice.way() * 3. * dice.roll()).normalize();
            // Crumbs beside it are none of it.
            b.cracked = crate::sim::DT;
        }
        self.appraise();
    }
    /// Whether the place the crew is at is an asteroid, or was.
    pub fn mining_here(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.rocks.contains(&1))
    }
    /// Everything here that is made of ice and out in the light of the star, so that it has a
    /// tail: where it is, and its rough radius in metres.
    pub fn comets(&self) -> Vec<(Vec3, f32)> {
        let Some(job) = &self.job else { return Vec::new() };
        let radius = |tonnes: f32| (tonnes * 0.75 / std::f32::consts::PI).cbrt();
        let ice = |v: &Volume| {
            let b = v.counts.iter().position(|n| *n > 0)?;
            v.cells[b * CELLS..][..CELLS].iter().copied().find(|c| *c != 0)
        };
        let rocks = self.others().filter(|o| o.derelict && job.rocks.contains(&o.slot));
        let rocks = rocks.filter(|o| ice(&o.hull) == Some(ORES[ICE].material));
        let mut all: Vec<_> = rocks.map(|o| (o.flight.pos, radius(o.hull.counts.iter().sum::<u32>() as f32 / DENSITY))).collect();
        let free = self.debris.bodies.iter().filter(|b| b.owner == STRAY && b.rest.is_none());
        for b in free.filter(|b| b.mass() > 0.4 && self.rock_name(b) == ORES[ICE].name) {
            if self.ship.tile_pod(self.local(b.pos)).is_none() {
                all.push((b.pos, radius(b.mass())));
            }
        }
        all
    }
    /// Whether a piece came off an asteroid.
    pub(crate) fn is_rock(&self, b: &crate::fracture::Body) -> bool {
        let job = self.job.as_ref();
        let known = job.is_some_and(|j| j.rocks.contains(&b.owner));
        !b.drone && (b.owner == STRAY || b.owner != 0 && known)
    }
    /// What a piece of an asteroid is made of, in one word.
    pub fn rock_name(&self, b: &crate::fracture::Body) -> &'static str {
        let known = b.worth.as_ref().and_then(|w| present(&w.metals).first().copied());
        let found = || present(&assay(self.debris.packing(b))).first().copied();
        known.or_else(|| if b.worth.is_none() { found() } else { None }).map_or("ROCK", |k| ORES[k].name)
    }
    /// Which ore is under the crosshair.
    pub fn aimed_ore(&self) -> Option<usize> {
        let (hit, body) = self.in_sight()?;
        let c = hit.at.floor().as_ivec3();
        let m = match body {
            Some(i) => self.debris.cell(&self.debris.bodies[i], c),
            None if hit.ship != self.slot => {
                let rock = self.vessel(hit.ship).filter(|o| o.derelict);
                rock.map_or(0, |o| o.hull.get(c))
            }
            None if self.derelict => self.hull.get(c),
            None => 0,
        };
        ore_of(m)
    }
}
