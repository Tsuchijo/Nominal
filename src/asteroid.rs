//! The third kind of contract: an asteroid with seams of gold in it. It is taken
//! apart, hauled and sold like a wreck, but only the gold pays. Every cell of it
//! counts, wherever it ends up, so it pays to cut close to the seams.
use crate::{
    brick_origin, encounter::Vessel, salvage::Job, sim::Sim, station::Contract, systems::DENSITY,
    torpedo::noise, Volume, BRICKS, CELLS, DIM,
};
use glam::{IVec3, Quat, Vec3};
/// Materials. Numbers this high are not used by anything else.
pub const ROCK: u8 = 254;
pub const GOLD: u8 = 255;
/// Credits for a tonne of gold. Rock is worth nothing.
pub const PAY: f32 = 12_000.;
/// Asteroids in the order they come up: name, rough radius in cells, and the
/// tonnes of gold in them.
const KINDS: [(&str, f32, f32); 3] = [
    ("SMALL ASTEROID", 64., 5.),
    ("ASTEROID", 80., 8.),
    ("LARGE ASTEROID", 98., 12.),
];
/// Contracts for asteroids are numbered from here.
const FIRST: u32 = 1 << 21;
/// Where it floats, in metres from the ship.
const POST: Vec3 = Vec3::new(7., -4., -90.);
/// Seams that the gold is spread over, more or less.
const SEAMS: u32 = 9;
/// How far the surface is worn in and out, in cells.
const ROUGH: f32 = 7.;
/// Width in cells of the boxes that a scan sorts gold into.
const GRAIN: i32 = 32;
/// An asteroid for the board.
pub(crate) fn offer(round: u32) -> Contract {
    let (name, _, gold) = KINDS[round as usize % KINDS.len()];
    Contract {
        number: FIRST + round,
        name,
        parts: 0,
        value: gold * PAY,
        bounty: 0.,
        gold,
    }
}
pub(crate) fn mined(number: u32) -> bool {
    number >= FIRST
}
/// Tonnes of gold among some cells.
pub(crate) fn gold(cells: &[u8]) -> f32 {
    cells.iter().filter(|c| **c == GOLD).count() as f32 / DENSITY
}
/// Tonnes of gold in a hull.
pub(crate) fn gold_in(v: &Volume) -> f32 {
    let full = (0..BRICKS).filter(|b| v.counts[*b] > 0);
    full.map(|b| gold(&v.cells[b * CELLS..][..CELLS]))
        .fold(0., |a, b| a + b)
}
/// Places in a hull with a good deal of gold, richest first, and the tonnes.
pub(crate) fn seams(v: &Volume) -> Vec<(Vec3, f32)> {
    let n = (DIM + GRAIN - 1) / GRAIN;
    let mut bins = vec![(Vec3::ZERO, 0u32); n.element_product() as usize];
    for b in (0..BRICKS).filter(|b| v.counts[*b] > 0) {
        let at = brick_origin(b);
        let k = at / GRAIN;
        let bin = &mut bins[(k.x + n.x * (k.y + n.y * k.z)) as usize];
        let found = v.cells[b * CELLS..][..CELLS]
            .iter()
            .filter(|c| **c == GOLD)
            .count();
        bin.0 += (at.as_vec3() + 4.) * found as f32;
        bin.1 += found as u32;
    }
    let mut out: Vec<_> = bins
        .into_iter()
        .filter(|b| b.1 as f32 > DENSITY * 0.05)
        .map(|(sum, n)| (sum / n as f32, n as f32 / DENSITY))
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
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
/// Seams wind through the rock until all of the gold is in it.
fn enrich(v: &mut Volume, radius: f32, tonnes: f32, dice: &mut Dice) {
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
                            v.set(c, GOLD);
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
    let (name, radius, tonnes) = KINDS[(number - FIRST) as usize % KINDS.len()];
    let mut dice = Dice(seed.wrapping_mul(7919) ^ number.wrapping_mul(104_729));
    let mut v = Volume::empty();
    carve(&mut v, radius, &mut dice);
    enrich(&mut v, radius, tonnes, &mut dice);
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
        job.gold = gold_in(&b.hull);
        job.rocks.push(1);
        self.meet(Vessel::from(b));
        self.visit(|s| s.fracture());
        self.appraise();
    }
    /// Whether the place the crew is at is an asteroid, or was.
    pub fn mining_here(&self) -> bool {
        self.job.as_ref().is_some_and(|j| j.rocks.contains(&1))
    }
    /// Whether a piece came off an asteroid.
    pub(crate) fn is_rock(&self, b: &crate::fracture::Body) -> bool {
        let job = self.job.as_ref();
        b.owner != 0 && !b.drone && job.is_some_and(|j| j.rocks.contains(&b.owner))
    }
    /// Whether gold is under the crosshair.
    pub fn aimed_gold(&self) -> bool {
        let Some((hit, body)) = self.in_sight() else {
            return false;
        };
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
        m == GOLD
    }
}
