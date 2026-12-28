//! The third kind of contract: an asteroid with seams of metal in it. It is taken
//! apart, hauled and sold like a wreck, but only the metal pays. Every cell of it
//! counts, wherever it ends up, so it pays to cut close to the seams.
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
pub const KINDS: usize = 6;
pub const ALUMINUM: usize = 0;
pub const IRON: usize = 1;
pub const TUNGSTEN: usize = 2;
pub const RADIOACTIVE: usize = 3;
pub const GOLD: usize = 4;
/// No metal, but it is dug up, pressed and sold like one.
pub const ICE: usize = 5;
/// Rock is worth nothing. What pays less is pressed into heavier cubes.
#[rustfmt::skip]
pub const ORES: [Ore; KINDS] = [
    ore("ALUMINUM", "ALU", "ALUMINUM SEAM", "ALUMINUM_CUBE", 1., 250, 2000.),
    ore("IRON", "IRON", "IRON SEAM", "IRON_CUBE", 1., 251, 1200.),
    ore("TUNGSTEN", "TUNG", "TUNGSTEN SEAM", "TUNGSTEN_CUBE", 0.6, 252, 6000.),
    ore("RADIOACTIVES", "RAD", "RADIOACTIVE SEAM", "RADIOACTIVE_CUBE", 0.25, 253, 8000.),
    ore("GOLD", "GOLD", "GOLD SEAM", "GOLD_CUBE", 0.25, 255, 12_000.),
    ore("ICE", "ICE", "ICE", "ICE_CUBE", 1., 249, 500.),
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
/// Asteroids in the order they come up: name, rough radius in cells, and the
/// tonnes of aluminum, iron, tungsten, radioactives, gold and ice in them.
const TYPES: [(&str, f32, Metals); 7] = [
    ("GOLD ASTEROID", 64., [0., 0., 0., 0., 5., 0.]),
    ("HOT ASTEROID", 72., [0., 8., 0., 6., 0., 0.]),
    ("IRON ASTEROID", 80., [12., 24., 2., 0., 0., 0.]),
    ("ICE ASTEROID", 88., [0., 0., 2., 0., 1., 60.]),
    ("LARGE ASTEROID", 98., [8., 0., 0., 0., 8., 0.]),
    ("TUNGSTEN ASTEROID", 80., [0., 10., 8., 0., 1., 0.]),
    ("MIXED ASTEROID", 98., [10., 20., 3., 3., 3., 0.]),
];
/// Contracts for asteroids are numbered from here.
const FIRST: u32 = 1 << 21;
/// Owner of the small rocks that drift about anywhere. They belong to no place.
pub const STRAY: usize = usize::MAX;
/// The most of them in one place, and how small and large they are, in cells.
const STRAYS: f32 = 4.;
const PEBBLE: (f32, f32) = (12., 28.);
/// Metres that they keep away from ships and from the ring at first.
const BERTH: f32 = 30.;
/// Where it floats, in metres from the ship.
const POST: Vec3 = Vec3::new(7., -4., -90.);
/// Seams that each metal is spread over, more or less.
const SEAMS: u32 = 9;
/// How far the surface is worn in and out, in cells.
const ROUGH: f32 = 7.;
/// Width in cells of the boxes that a scan sorts metal into.
const GRAIN: i32 = 32;
/// An asteroid for the board.
pub(crate) fn offer(round: u32) -> Contract {
    let (name, _, metals) = TYPES[round as usize % TYPES.len()];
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
/// Places in a hull with a good deal of a metal, the most valuable first: which,
/// where, and the tonnes.
pub(crate) fn seams(v: &Volume) -> Vec<(usize, Vec3, f32)> {
    let n = (DIM + GRAIN - 1) / GRAIN;
    let mut bins = vec![[(Vec3::ZERO, 0f32); KINDS]; n.element_product() as usize];
    for b in (0..BRICKS).filter(|b| v.counts[*b] > 0) {
        let at = brick_origin(b);
        let k = at / GRAIN;
        let bin = &mut bins[(k.x + n.x * (k.y + n.y * k.z)) as usize];
        let found = assay(&v.cells[b * CELLS..][..CELLS]);
        for (bin, t) in bin.iter_mut().zip(found) {
            bin.0 += (at.as_vec3() + 4.) * t;
            bin.1 += t;
        }
    }
    let bins = bins.into_iter().flat_map(|b| b.into_iter().enumerate());
    let mut out: Vec<_> = bins
        .filter(|(_, b)| b.1 > 0.05)
        .map(|(k, (sum, t))| (k, sum / t, t))
        .collect();
    let pay = |s: &(usize, Vec3, f32)| s.2 * ORES[s.0].pay;
    out.sort_by(|a, b| pay(b).total_cmp(&pay(a)));
    out
}
/// Smooth noise from -1 to 1 that changes over about one unit.
fn bumps(p: Vec3, seed: u32) -> f32 {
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
/// The rock itself: a few lumps grown together, with craters.
fn carve(v: &mut Volume, radius: f32, dice: &mut Dice) {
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
                    v.set(c, ROCK);
                }
            }
        }
    }
}
/// Seams wind through the rock until all of a metal is in it.
fn enrich(v: &mut Volume, radius: f32, metal: u8, tonnes: f32, dice: &mut Dice) {
    let mut left = (tonnes * DENSITY) as u32;
    let share = left / SEAMS;
    let center = (DIM / 2).as_vec3();
    while left > 0 {
        let mut p = center + dice.way() * radius * (0.25 + 0.7 * dice.roll());
        let mut way = dice.way();
        let mut due = share.clamp(1, left);
        let mut bare = 0;
        while due > 0 && bare < 6 {
            let r = 2.5 + 3.5 * dice.roll();
            let before = due;
            let (a, b) = ((p - r).floor().as_ivec3(), (p + r).floor().as_ivec3());
            for z in a.z..=b.z {
                for y in a.y..=b.y {
                    for x in a.x..=b.x {
                        let c = IVec3::new(x, y, z);
                        let near = (c.as_vec3() + 0.5).distance(p) < r;
                        if due > 0 && near && v.get(c) == ROCK {
                            v.set(c, metal);
                            due -= 1;
                        }
                    }
                }
            }
            left -= before - due;
            bare = if due == before { bare + 1 } else { 0 };
            way = (way + dice.way() * 0.55).normalize_or(way);
            // Back in before it leaves the rock.
            if p.distance(center) > radius * 0.95 {
                way = (way + (center - p).normalize_or_zero() * 0.8).normalize_or(way);
            }
            p += way * 3.;
        }
    }
}
/// The same number and seed give the same asteroid.
fn asteroid(number: u32, seed: u32) -> (Sim, &'static str) {
    let (name, radius, metals) = TYPES[(number - FIRST) as usize % TYPES.len()];
    let mut dice = Dice(seed.wrapping_mul(7919) ^ number.wrapping_mul(104_729));
    let mut v = Volume::empty();
    carve(&mut v, radius, &mut dice);
    for (o, t) in ORES.iter().zip(metals) {
        enrich(&mut v, radius, o.material, t, &mut dice);
    }
    let mut s = Sim::adrift(v);
    s.name = "ASTEROID";
    s.mine = false;
    s.slot = 1;
    s.derelict = true;
    s.flight.pos = POST;
    let (y, z) = (dice.roll() * 6., dice.roll() - 0.5);
    s.flight.attitude = (Quat::from_rotation_y(y) * Quat::from_rotation_z(z)).normalize();
    (s, name)
}
impl Sim {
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
    /// Now and then a few small asteroids drift about where the crew has come to,
    /// most of them with some metal. The same place always has the same ones.
    pub fn strew(&mut self) {
        let Some(job) = &self.job else { return };
        let gate = job.gate;
        let mut dice = Dice(job.seed.wrapping_mul(6151) ^ job.number.wrapping_mul(50_331_653));
        // The crew's ship comes to rest in the middle, flying ahead.
        let there = self.other.as_ref().map_or(POST, |o| o.flight.pos);
        let count = (dice.roll() * (STRAYS + 1.)) as u32;
        if count == 0 {
            return;
        }
        let mut v = Volume::empty();
        for _ in 0..count.min(STRAYS as u32) {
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
            let radius = PEBBLE.0 + (PEBBLE.1 - PEBBLE.0) * dice.roll();
            carve(&mut v, radius, &mut dice);
            let tonnes = v.counts.iter().sum::<u32>() as f32 / DENSITY;
            // What is worth less is found more often. Some are only rock.
            let ore = match dice.roll() {
                n if n < 0.15 => None,
                n if n < 0.3 => Some(ICE),
                n if n < 0.5 => Some(IRON),
                n if n < 0.65 => Some(ALUMINUM),
                n if n < 0.8 => Some(TUNGSTEN),
                n if n < 0.9 => Some(RADIOACTIVE),
                _ => Some(GOLD),
            };
            if let Some(k) = ore {
                let share = tonnes * (0.04 + 0.1 * dice.roll());
                enrich(&mut v, radius, ORES[k].material, share, &mut dice);
            }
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
    /// Whether a piece came off an asteroid.
    pub(crate) fn is_rock(&self, b: &crate::fracture::Body) -> bool {
        let job = self.job.as_ref();
        let known = job.is_some_and(|j| j.rocks.contains(&b.owner));
        !b.drone && (b.owner == STRAY || b.owner != 0 && known)
    }
    /// Which metal is under the crosshair.
    pub fn aimed_ore(&self) -> Option<usize> {
        let (hit, body) = self.in_sight()?;
        let c = hit.at.floor().as_ivec3();
        let m = match body {
            Some(i) => self.debris.cell(&self.debris.bodies[i], c),
            None if hit.other => {
                let rock = self.other.as_ref().filter(|o| o.derelict);
                rock.map_or(0, |o| o.hull.get(c))
            }
            None if self.derelict => self.hull.get(c),
            None => 0,
        };
        ore_of(m)
    }
}
