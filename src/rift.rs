//! How ice breaks. It is brittle, so a blow does not just take out what it hits: cracks
//! start there and run on through the ice for as long as the energy of the blow lasts.
//!
//! Ice is made of large plates, and those of small grains. Cracks follow the borders
//! between them, always the easiest way first: every border has a strength of its own,
//! those between plates give way before those between grains, and those that lie along the
//! blow before those across it. Right around the blow everything is crushed, and farther
//! out only the weak planes go. Where cracks meet, a piece comes off. Where they do not,
//! they stay in the ice, and the next blow runs along them to where they ended and drives
//! them on.
//!
//! A crack takes away one layer of cells, so nothing else has to know about it.
//!
//! Rock and metal are not that brittle, and only break like this for what the miners' guild
//! makes. See quarry.rs.
use crate::{
    asteroid::{ICE, ORES, STRAY},
    sim::{Sim, DT},
    tune::*,
};
use glam::{IVec3, Vec3};
use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap},
    hash::{BuildHasherDefault, Hasher},
};
/// Material of ice.
pub(crate) const COLD: u8 = ORES[ICE].material;
/// Cells from a blow to the ice that is left around it, at most, and how close to that cracks
/// can begin.
const HOLE: i32 = 40;
const NEAR: f32 = 5.;
/// Blows this close together drive the same cracks.
const SAME: f32 = 12.;
/// Seconds that cracks wait for another blow before they are forgotten, and how many can
/// be on the move at once.
const WAIT: f32 = 4.;
const MOST: usize = 10;
/// Cells that all of them together can part in one tick.
const PACE: usize = 900;
/// and those that they can look at, as they run on through what is open already.
const LOOKS: usize = 3000;
/// How much easier plates part than grains, and how much harder each cell of the way makes
/// it for grains.
const PLATE: f32 = 0.45;
const DEEPER: f32 = 0.05;
/// What a crack that is there already costs to run along.
const OPEN: f32 = 0.12;
/// Seconds after the last crack until the pieces it freed are pushed apart, how far away in
/// cells, and how fast in m/s.
const PART: f32 = 0.4;
const SPREAD: f32 = 90.;
const PUSH: f32 = 0.35;
/// Cells in a piece above which it is only looked at for coming apart once the cracks rest.
const LARGE: usize = 150_000;
/// What the ice is part of.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Of {
    /// Everything that belongs to a ship number, which all has the same cells.
    Lot(usize),
    Piece(u32),
}
/// The end of a crack: how hard it was to get there, and where it is.
#[derive(Clone, Copy, PartialEq)]
struct Tip(f32, IVec3);
impl Eq for Tip {}
impl Ord for Tip {
    fn cmp(&self, o: &Self) -> Ordering {
        // The easiest one is on top.
        o.0.total_cmp(&self.0).then_with(|| o.1.to_array().cmp(&self.1.to_array()))
    }
}
impl PartialOrd for Tip {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
/// Quick, and the same everywhere. The order of these tables is never used.
#[derive(Default)]
struct Quick(u64);
impl Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 29
    }
    fn write(&mut self, all: &[u8]) {
        all.iter().for_each(|b| self.write_u32(*b as u32));
    }
    fn write_u32(&mut self, n: u32) {
        self.0 = (self.0.rotate_left(21) ^ n as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    fn write_i32(&mut self, n: i32) {
        self.write_u32(n as u32);
    }
}
type Table<T> = HashMap<IVec3, T, BuildHasherDefault<Quick>>;
/// Cracks that spread from one blow.
pub struct Rift {
    of: Of,
    /// The material that it runs through.
    stuff: u8,
    at: Vec3,
    /// Which way the blow went, in its cells.
    dir: Vec3,
    /// Cells of border that it can still part.
    left: f32,
    /// How far the cracks have got by now.
    front: f32,
    tips: BinaryHeap<Tip>,
    /// The strength of every place that was looked at. None where there is no border.
    known: Table<Option<(f32, bool)>>,
    done: Table<()>,
    rest: f32,
    /// Cells since the last sound.
    loud: usize,
}
impl Rift {
    pub(crate) fn digest(&self) -> [f32; 3] {
        [self.left, self.front, self.done.len() as f32]
    }
}
fn mix(a: IVec3, salt: u32) -> u32 {
    let mut h = (a.x as u32).wrapping_mul(0x8da6_b343)
        ^ (a.y as u32).wrapping_mul(0xd816_3841)
        ^ (a.z as u32).wrapping_mul(0xcb1a_b31f)
        ^ salt;
    h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ h >> 12).wrapping_mul(0x297a_2d39);
    h ^ h >> 15
}
/// The middle of the grain, or plate, that belongs to a box of the grid.
fn middle(g: IVec3, wide: f32, salt: u32) -> Vec3 {
    let h = mix(g, salt);
    let part = |k: u32| (h >> k & 1023) as f32 / 1024.;
    (g.as_vec3() + 0.15 + 0.7 * Vec3::new(part(0), part(10), part(20))) * wide
}
/// Whether a cell is on the border of its grain, and how strong that is.
fn border(c: IVec3, wide: f32, salt: u32, dir: Vec3) -> Option<f32> {
    let p = c.as_vec3() + 0.5;
    let g = (p / wide).floor().as_ivec3();
    let all: [(IVec3, Vec3); 27] = std::array::from_fn(|k| {
        let k = k as i32;
        let g = g + IVec3::new(k % 3, k / 3 % 3, k / 9) - 1;
        (g, middle(g, wide, salt))
    });
    let far = all.map(|s| s.1.distance_squared(p));
    let own = (0..27).fold(0, |a, b| if far[b] < far[a] { b } else { a });
    let mut best: Option<f32> = None;
    for k in (0..27).filter(|k| *k != own) {
        let more = far[k] - far[own];
        // Too far off for any two of them.
        if more > wide * 6. {
            continue;
        }
        let across = all[k].1 - all[own].1;
        let long = across.length();
        let n = across / long;
        // A layer this thick cannot be passed from cell to cell.
        if more / (2. * long) > n.abs().max_element() * 0.5 + 0.02 {
            continue;
        }
        let pair = mix(all[k].0, salt) ^ mix(all[own].0, salt);
        let u = (pair & 0xffff) as f32 / 65536.;
        let hard = (0.35 + 2. * u * u) * (0.6 + 0.9 * n.dot(dir).abs());
        best = Some(best.map_or(hard, |b: f32| b.min(hard)));
    }
    best
}
/// The easiest border at a cell, and whether it is one between grains.
fn weak(c: IVec3, dir: Vec3) -> Option<(f32, bool)> {
    let plate = border(c, ICE_PLATE.get(), 0x51ed, dir).map(|s| (s * PLATE, false));
    plate.or_else(|| border(c, ICE_GRAIN.get(), 0x1b87, dir).map(|s| (s, true)))
}
/// Where cracks can go on from a cell.
fn around() -> impl Iterator<Item = (IVec3, f32)> {
    (0..27).map(|k| IVec3::new(k % 3, k / 3 % 3, k / 9) - 1).filter_map(|d| match d.abs().element_sum() {
        1 => Some((d, 1.)),
        2 => Some((d, std::f32::consts::SQRT_2)),
        _ => None,
    })
}
/// The ice of one lot: its hull and its loose pieces.
struct Block<'a> {
    hull: Option<&'a crate::Volume>,
    debris: &'a crate::fracture::Debris,
    pieces: Vec<usize>,
}
impl Block<'_> {
    /// What is at a cell, and which piece that is in.
    fn cell(&self, c: IVec3) -> (u8, Option<usize>) {
        if let Some(v) = self.hull.filter(|_| crate::inside(c)) {
            let m = v.get(c);
            if m != 0 {
                return (m, None);
            }
        }
        let found = self.pieces.iter().find_map(|i| {
            let m = self.debris.cell(&self.debris.bodies[*i], c);
            (m != 0).then_some((m, Some(*i)))
        });
        found.unwrap_or((0, None))
    }
    /// Whether a crack is open there: nothing, with the same material on both sides.
    fn open(&self, c: IVec3, stuff: u8) -> bool {
        IVec3::AXES.into_iter().any(|a| self.cell(c + a).0 == stuff && self.cell(c - a).0 == stuff)
    }
}
impl Sim {
    fn block(&self, of: Of) -> Block<'_> {
        let all = self.debris.bodies.iter().enumerate();
        let (hull, pieces) = match of {
            Of::Piece(id) => (None, all.filter(|b| b.1.id == id).map(|b| b.0).collect()),
            Of::Lot(n) => {
                let hull = if n == self.slot { Some(&self.hull) } else { self.vessel(n).map(|o| &o.hull) };
                let own = |b: &(usize, &crate::fracture::Body)| b.1.owner == n && !b.1.drone;
                (hull, all.filter(own).map(|b| b.0).collect())
            }
        };
        Block { hull, debris: &self.debris, pieces }
    }
    /// Something hits this ship, or a loose piece, hard at a cell. `power` is how many cells
    /// of crack that is good for. Only ice minds.
    pub(crate) fn jar(&mut self, piece: Option<u32>, at: Vec3, dir: Vec3, power: f32) {
        self.cleave(piece, at, dir, power.min(ICE_MOST.get()), COLD);
    }
    /// Send cracks through one material, whatever it takes.
    pub(crate) fn cleave(&mut self, piece: Option<u32>, at: Vec3, dir: Vec3, power: f32, stuff: u8) {
        if power < ICE_LEAST.get() {
            return;
        }
        let of = match piece {
            // Nobody builds with any of this, except into rock.
            None if !self.ship.pods.is_empty() && !self.stone => return,
            None => Of::Lot(self.slot),
            Some(id) => match self.debris.find(id).map(|i| self.debris.bodies[i].owner) {
                None => return,
                Some(STRAY) => Of::Piece(id),
                Some(n) => Of::Lot(n),
            },
        };
        if let Some(r) = self.rifts.iter_mut().find(|r| (r.of, r.stuff) == (of, stuff) && r.at.distance(at) < SAME) {
            r.left = (r.left + power).min(power.max(ICE_MOST.get()) * 2.);
            r.rest = 0.;
            return;
        }
        let dir = dir.normalize_or(Vec3::Y);
        let block = self.block(of);
        let mut tips = BinaryHeap::new();
        // They begin all around the hole that it made, if it made one.
        for way in (0..27).map(|k| IVec3::new(k % 3, k / 3 % 3, k / 9) - 1) {
            if way.abs().element_sum() == 2 {
                continue;
            }
            let way = way.as_vec3().normalize_or_zero();
            let ice = |k: &i32| block.cell((at + way * *k as f32).floor().as_ivec3()).0 == stuff;
            let Some(k) = (0..HOLE).find(ice) else { continue };
            let rim = at + way * k as f32;
            let (lo, hi) = ((rim - NEAR).floor().as_ivec3(), (rim + NEAR).ceil().as_ivec3());
            for c in crate::ship::cells((lo, hi)) {
                let off = (c.as_vec3() + 0.5).distance(rim);
                if off < NEAR && block.cell(c).0 == stuff && weak(c, dir).is_some() {
                    tips.push(Tip(off, c));
                }
            }
        }
        if tips.is_empty() {
            return;
        }
        if self.rifts.len() >= MOST {
            self.rifts.remove(0);
        }
        self.rifts.push(Rift {
            of,
            stuff,
            at,
            dir,
            left: power,
            front: 0.,
            tips,
            known: Table::default(),
            done: Table::default(),
            rest: 0.,
            loud: 0,
        });
    }
    /// The same for a place in space, and by how hard it was pushed, in kN s.
    pub(crate) fn rap(&mut self, piece: Option<u32>, at: Vec3, kick: Vec3) {
        let power = kick.length() * ICE_JOLT.get();
        if power < ICE_LEAST.get() {
            return;
        }
        let (cell, dir) = match piece.map(|id| self.debris.find(id)) {
            None => (self.local(at), self.flight.attitude.inverse() * kick),
            Some(None) => return,
            Some(Some(i)) => {
                let b = &self.debris.bodies[i];
                (b.back(at), b.rotation.inverse() * kick)
            }
        };
        self.jar(piece, cell, dir, power);
    }
    /// Whatever came loose around a blow drifts apart, so that nobody has to look for the
    /// cracks between the pieces.
    fn ease_apart(&mut self, r: &Rift) {
        let Of::Lot(n) = r.of else { return };
        let Some((at, drift)) = self.try_aboard(n, |s| (s.global(r.at), s.flight.velocity)) else { return };
        for b in self.debris.bodies.iter_mut().filter(|b| b.owner == n && b.rest.is_none()) {
            let off = b.pos - at;
            if off.length() < SPREAD * 0.05 && b.velocity.distance(drift) < PUSH * 0.6 {
                b.velocity += off.normalize_or(Vec3::Y) * PUSH / (1. + b.mass() * 0.15);
            }
        }
    }
    /// All cracks run on for one tick.
    pub(crate) fn step_rifts(&mut self) {
        let mut all = std::mem::take(&mut self.rifts);
        let (mut pace, mut looks) = (PACE, LOOKS);
        all.retain_mut(|r| {
            if r.left <= 0. || r.tips.is_empty() {
                let before = r.rest;
                r.rest += DT;
                if before < PART && r.rest >= PART {
                    self.ease_apart(r);
                }
                return r.rest < if r.tips.is_empty() { PART } else { WAIT };
            }
            r.front += ICE_SPEED.get() * DT;
            let block = self.block(r.of);
            let mut gone: Vec<(Option<usize>, IVec3)> = Vec::new();
            while let Some(Tip(cost, c)) = r.tips.peek().copied() {
                if cost > r.front || r.left <= 0. || pace == 0 || looks == 0 {
                    break;
                }
                r.tips.pop();
                if r.done.insert(c, ()).is_some() {
                    continue;
                }
                looks -= 1;
                let (m, i) = block.cell(c);
                match m {
                    m if m == r.stuff => {
                        gone.push((i, c));
                        r.left -= r.known.get(&c).copied().flatten().map_or(1., |k| k.0);
                        pace -= 1;
                    }
                    0 => {}
                    _ => continue,
                }
                for (d, long) in around() {
                    let n = c + d;
                    if r.done.contains_key(&n) {
                        continue;
                    }
                    let dir = r.dir;
                    let Some((hard, grain)) = *r.known.entry(n).or_insert_with(|| weak(n, dir)) else {
                        continue;
                    };
                    let by = match block.cell(n).0 {
                        m if m == r.stuff => hard * if grain { 1. + cost * DEEPER } else { 1. },
                        0 if block.open(n, r.stuff) => OPEN,
                        _ => continue,
                    };
                    r.tips.push(Tip(cost + long * by, n));
                }
            }
            // Sorted by piece, in the order that they went.
            gone.sort_by_key(|g| g.0);
            let far = gone.last().map(|g| g.1.as_vec3() + 0.5);
            let id = gone.last().and_then(|g| g.0).map(|i| self.debris.bodies[i].id);
            for part in gone.chunk_by(|a, b| a.0 == b.0) {
                let cells: Vec<IVec3> = part.iter().map(|g| g.1).collect();
                match (part[0].0, r.of) {
                    (Some(i), _) => {
                        self.debris.clear(i, &cells);
                        let b = &mut self.debris.bodies[i];
                        if b.cells > LARGE {
                            b.cracked = b.cracked.max(0.3);
                        }
                    }
                    (None, Of::Lot(n)) => {
                        self.try_aboard(n, |s| {
                            cells.iter().for_each(|c| s.hull.set(*c, 0));
                            s.cracked = s.cracked.max(0.2);
                        });
                    }
                    _ => {}
                }
            }
            r.loud += gone.len();
            if let Some(far) = far.filter(|_| r.loud > 260) {
                let place = match (id.and_then(|id| self.debris.find(id)), r.of) {
                    (Some(i), _) => Some((self.debris.bodies[i].point(far), self.debris.bodies[i].velocity)),
                    (None, Of::Lot(n)) if n == self.slot => Some((self.global(far), self.flight.velocity)),
                    (None, Of::Lot(n)) => self.link_to(n).map(|l| (self.global(l.back(far)), self.vessel(n).map_or(Vec3::ZERO, |o| o.flight.velocity))),
                    _ => None,
                };
                if let Some((at, drift)) = place {
                    self.din_at("crack", at, r.loud as f32);
                    self.burst("crack", if r.stuff == COLD { "ICE" } else { "ROCK" }, at, Vec3::Y, drift, 1.);
                }
                r.loud = 0;
            }
            true
        });
        // Whatever the blows of this tick began.
        all.append(&mut self.rifts);
        self.rifts = all;
    }
}
