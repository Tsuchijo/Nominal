//! Coordinates are in 5 cm cells. Bricks are contiguous for partial GPU writes.
use glam::{IVec3, Vec3};
/// Matches parts::GRID and the constants in trace.wgsl.
pub const DIM: IVec3 = IVec3::new(448, 448, 512);
pub const GRID: [usize; 3] = [56, 56, 64];
pub const BRICKS: usize = GRID[0] * GRID[1] * GRID[2];
pub const CELLS: usize = 512;
pub fn index(p: IVec3) -> usize {
    let [x, y, z] = p.to_array().map(|n| n as usize);
    ((x / 8) + GRID[0] * (y / 8 + GRID[1] * (z / 8))) * CELLS + x % 8 + 8 * (y % 8 + 8 * (z % 8))
}
pub fn inside(p: IVec3) -> bool {
    p.cmpge(IVec3::ZERO).all() && p.cmplt(DIM).all()
}
/// Lowest cell of a brick.
pub fn brick_origin(b: usize) -> IVec3 {
    IVec3::new(
        (b % GRID[0]) as i32,
        (b / GRID[0] % GRID[1]) as i32,
        (b / (GRID[0] * GRID[1])) as i32,
    ) * 8
}
/// Bricks awaiting upload. Constant-time insertion, since building a ship
/// touches millions of cells.
pub struct Dirty {
    marked: Vec<bool>,
    list: Vec<usize>,
}
impl Dirty {
    fn new() -> Self {
        Self {
            marked: vec![false; BRICKS],
            list: Vec::new(),
        }
    }
    pub fn insert(&mut self, b: usize) {
        if !self.marked[b] {
            self.marked[b] = true;
            self.list.push(b);
        }
    }
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
    pub fn clear(&mut self) {
        for b in self.list.drain(..) {
            self.marked[b] = false;
        }
    }
    /// Sorted, so neighbors can be uploaded together.
    pub fn sorted(&self) -> Vec<usize> {
        let mut v = self.list.clone();
        v.sort_unstable();
        v
    }
}
/// Cuts that can be undone.
const UNDO: usize = 8;
pub struct Volume {
    pub cells: Vec<u8>,
    pub counts: Vec<u32>,
    pub dirty: Dirty,
    /// Tells the renderer whether this is still the hull it has a copy of. Nothing
    /// else may depend on it.
    pub id: u32,
    history: Vec<Vec<(usize, u8)>>,
}
impl Volume {
    pub fn empty() -> Self {
        Self {
            cells: vec![0; BRICKS * CELLS],
            counts: vec![0; BRICKS],
            dirty: Dirty::new(),
            id: track::serial(),
            history: Vec::new(),
        }
    }
    fn put(&mut self, i: usize, m: u8) {
        let a = self.cells[i];
        if a == m {
            return;
        }
        self.cells[i] = m;
        self.counts[i / CELLS] += u32::from(m != 0);
        self.counts[i / CELLS] -= u32::from(a != 0);
        self.dirty.insert(i / CELLS);
    }
    pub fn set(&mut self, p: IVec3, m: u8) {
        if inside(p) {
            self.put(index(p), m)
        }
    }
    pub fn rect(&mut self, lo: [i32; 3], hi: [i32; 3], m: u8) {
        for z in lo[2]..=hi[2] {
            for y in lo[1]..=hi[1] {
                for x in lo[0]..=hi[0] {
                    self.set(IVec3::new(x, y, z), m);
                }
            }
        }
    }
    /// Take out everything in a box. Quick where there is little.
    pub fn clear(&mut self, lo: IVec3, hi: IVec3) {
        for (at, x) in self.rows(lo, hi) {
            for i in x {
                self.put(at + i, 0);
            }
        }
    }
    /// The cells of a box in runs along x, in the order of z, y and x, without the
    /// bricks that are empty: where a run of a brick begins, and which of it are inside.
    fn rows(&self, lo: IVec3, hi: IVec3) -> Vec<(usize, std::ops::RangeInclusive<usize>)> {
        let (lo, hi) = (lo.max(IVec3::ZERO), hi.min(DIM - 1));
        let mut out = Vec::new();
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for b in lo.x / 8..=hi.x / 8 {
                    let at = index(IVec3::new(b * 8, y, z));
                    if self.counts[at / CELLS] > 0 {
                        let from = (lo.x - b * 8).max(0) as usize;
                        out.push((at, from..=(hi.x - b * 8).min(7) as usize));
                    }
                }
            }
        }
        out
    }
    /// Whether a box has anything in it. Quick where there is little.
    pub(crate) fn any(&self, lo: IVec3, hi: IVec3) -> bool {
        let (lo, hi) = (lo.max(IVec3::ZERO), hi.min(DIM - 1));
        if lo.cmpgt(hi).any() {
            return false;
        }
        let (a, z) = (lo / 8, hi / 8);
        (a.z..=z.z).any(|bz| {
            (a.y..=z.y).any(|by| {
                (a.x..=z.x).any(|bx| {
                    let base = IVec3::new(bx, by, bz) * 8;
                    let first = index(base);
                    if self.counts[first / CELLS] == 0 {
                        return false;
                    }
                    let (l, h) = ((lo - base).max(IVec3::ZERO), (hi - base).min(IVec3::splat(7)));
                    (l.z..=h.z).any(|z| {
                        (l.y..=h.y).any(|y| {
                            let row = first + (8 * (y + 8 * z)) as usize;
                            self.cells[row + l.x as usize..=row + h.x as usize].iter().any(|m| *m != 0)
                        })
                    })
                })
            })
        })
    }
    /// The solid cells of a box, in the same order.
    pub(crate) fn within(&self, lo: IVec3, hi: IVec3) -> Vec<(IVec3, u8)> {
        let mut out = Vec::new();
        for (at, x) in self.rows(lo, hi) {
            let base = brick_origin(at / CELLS);
            let row = (at % CELLS) as i32;
            let start = base + IVec3::new(0, row / 8 % 8, row / 64);
            for i in x {
                let m = self.cells[at + i];
                if m != 0 {
                    out.push((start + IVec3::X * i as i32, m));
                }
            }
        }
        out
    }
    pub fn undo(&mut self) {
        if let Some(v) = self.history.pop() {
            for (i, m) in v {
                self.put(i, m)
            }
        }
    }
    pub fn reset(&mut self) {
        while !self.history.is_empty() {
            self.undo()
        }
    }
    /// Capsule subtraction. Store original cells exactly, even for overlapping cuts.
    pub fn cut(&mut self, start: Vec3, end: Vec3, r: f32) -> usize {
        let d = end - start;
        let lower = (start.min(end) - r).floor().as_ivec3().max(IVec3::ZERO);
        let upper = (start.max(end) + r).ceil().as_ivec3().min(DIM - 1);
        let mut edits = Vec::new();
        for z in lower.z..=upper.z {
            for y in lower.y..=upper.y {
                for x in lower.x..=upper.x {
                    let p = IVec3::new(x, y, z);
                    let i = index(p);
                    if self.cells[i] == 0 {
                        continue;
                    }
                    let q = p.as_vec3() + 0.5 - start;
                    let t = (q.dot(d) / d.length_squared().max(1e-6)).clamp(0., 1.);
                    if (q - t * d).length_squared() <= r * r {
                        edits.push((i, self.cells[i]));
                        self.put(i, 0)
                    }
                }
            }
        }
        let n = edits.len();
        if n > 0 {
            // Only the latest can be undone. A long fight makes thousands.
            if self.history.len() == UNDO {
                self.history.remove(0);
            }
            self.history.push(edits)
        }
        n
    }
    pub fn breach(&mut self) {
        self.cut(Vec3::new(116., 78., 163.), Vec3::new(170., 111., 138.), 14.);
    }
    pub fn pick(&self, o: Vec3, d: Vec3) -> Option<Vec3> {
        self.pick_within(o, d, f32::INFINITY)
    }
    /// Center of the first solid cell within `far` cells.
    pub fn pick_within(&self, o: Vec3, d: Vec3, far: f32) -> Option<Vec3> {
        let ray = d.normalize_or_zero();
        if ray == Vec3::ZERO {
            return None;
        }
        // Nearly along an axis counts as along it, whichever way it leans.
        let ray = Vec3::select(ray.abs().cmplt(Vec3::splat(1e-8)), Vec3::ZERO, ray);
        let inv = ray.to_array().map(|x| if x == 0. { 1e20 } else { 1. / x });
        let cross = |o: Vec3| {
            let a = -o * Vec3::from(inv);
            let b = (DIM.as_vec3() - o) * Vec3::from(inv);
            (a.min(b).max_element(), a.max(b).min_element())
        };
        // Begin close to the box. Far away, single cells are lost to rounding.
        let skip = (cross(o).0 - 2.).max(0.);
        if skip >= far {
            return None;
        }
        let (o, far) = (o + ray * skip, far - skip);
        let (near, exit) = cross(o);
        let mut t = near.max(0.);
        let far = exit.min(far);
        for _ in 0..1500 {
            if t > far {
                break;
            }
            let p = (o
                + ray * t
                + Vec3::select(ray.cmpge(Vec3::ZERO), Vec3::ONE, -Vec3::ONE) * 0.00006103515625)
                .floor()
                .as_ivec3();
            if !inside(p) {
                break;
            }
            let i = index(p);
            if self.cells[i] != 0 {
                return Some(p.as_vec3() + 0.5);
            }
            // Cross an empty brick in one go.
            let size = if self.counts[i / CELLS] == 0 { 8 } else { 1 };
            let low = (p / size * size).as_vec3();
            let step = Vec3::splat(size as f32);
            let boundary = low + Vec3::select(ray.cmpge(Vec3::ZERO), step, Vec3::ZERO);
            t = ((boundary - o) * Vec3::from(inv)).min_element();
        }
        None
    }
}
pub mod hits;
pub mod scene;
pub mod flight;
pub mod journey;
pub mod scan;
pub mod seal;
pub mod sensors;
pub mod ship;
pub mod sim;
pub mod space;
impl Volume {
    pub fn get(&self, p: IVec3) -> u8 {
        if inside(p) {
            self.cells[index(p)]
        } else {
            0
        }
    }
    pub fn solid_at(&self, p: Vec3, r: f32) -> bool {
        let lo = (p - r).floor().as_ivec3().max(IVec3::ZERO);
        let hi = (p + r).floor().as_ivec3().min(DIM - 1);
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let cell = IVec3::new(x, y, z);
                    if self.get(cell) == 0 {
                        continue;
                    }
                    let a = cell.as_vec3();
                    if p.distance_squared(p.clamp(a, a + 1.)) < r * r {
                        return true;
                    }
                }
            }
        }
        false
    }
    /// Take over from another hull that the renderer may have a copy of. Only bricks
    /// that differ are sent again, and any that `old` had not sent yet. Without this
    /// all of them are.
    pub fn succeed(&mut self, old: &Volume) {
        self.id = old.id;
        self.dirty.clear();
        for b in 0..BRICKS {
            let span = b * CELLS..(b + 1) * CELLS;
            if (self.counts[b] | old.counts[b]) != 0 && self.cells[span.clone()] != old.cells[span]
            {
                self.dirty.insert(b);
            }
        }
        for &b in &old.dirty.list {
            self.dirty.insert(b);
        }
    }
    /// A copy of the cells that leaves empty space untouched in memory.
    pub fn snapshot(&self) -> Vec<u8> {
        let mut out = vec![0; self.cells.len()];
        for (b, _) in self.counts.iter().enumerate().filter(|c| *c.1 > 0) {
            let span = b * CELLS..(b + 1) * CELLS;
            out[span.clone()].copy_from_slice(&self.cells[span]);
        }
        out
    }
    /// Another one with the same cells, to try things out on.
    pub(crate) fn draft(&self) -> Self {
        Self {
            cells: self.snapshot(),
            counts: self.counts.clone(),
            dirty: Dirty::new(),
            id: track::serial(),
            history: Vec::new(),
        }
    }
    pub fn discard_undo(&mut self) {
        self.history.clear()
    }
}
pub mod airlock;
pub mod alarms;
pub mod arm;
pub mod arms;
pub mod asteroid;
pub mod atlas;
pub mod auth;
pub mod backup;
pub mod beacon;
pub mod carry;
pub mod depot;
pub mod din;
pub mod boarding;
pub mod body;
pub mod bots;
pub mod bounty;
pub mod breach;
pub mod bridge;
pub mod brownout;
pub mod camera;
pub mod cannons;
pub mod cart;
mod cladding;
mod plumbing;
mod cookoff;
pub mod coop;
pub mod craft;
pub mod crt;
pub mod dress;
pub mod drill;
pub mod drone;
pub mod editor;
pub mod encounter;
pub mod figure;
pub mod fire;
mod flap;
pub mod foam;
pub mod foe;
pub mod fortress;
pub mod fracture;
pub mod freight;
pub mod gunnery;
pub mod hatch;
pub mod attire;
pub mod gear;
pub mod grapple;
pub mod haul;
pub mod items;
pub mod life;
pub mod limbs;
pub mod locker;
pub mod lounge;
mod maths;
pub mod medbay;
pub mod meter;
pub mod modules;
pub mod onlook;
pub mod net;
pub mod pack;
pub mod labels;
pub mod parcel;
pub mod parts;
pub mod press;
pub mod pressure;
pub mod objectives;
pub mod quest;
pub mod quarry;
mod ram;
pub mod range;
pub mod refine;
pub mod rift;
pub mod ruin;
pub mod salvage;
pub mod shop;
pub mod station;
pub mod story;
pub mod stress;
pub mod style;
pub mod lots;
pub mod telly;
pub mod works;
pub mod wormhole;
pub mod burst;
pub mod suit;
pub mod switches;
pub mod systems;
pub mod talk;
pub mod thrust;
pub mod torpedo;
pub mod track;
pub mod tune;
pub mod visor;
pub mod heat;
pub mod voice;
pub mod wardrobe;
pub mod watch;
pub mod weld;
mod wire;
pub mod yard;

