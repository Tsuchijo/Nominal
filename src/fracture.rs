//! Split face-connected components after subtractive edits. The bridge owns the
//! parent reference frame. Debris is packed once and transformed in world space.
use crate::{brick_origin, flight::Flight, sim::DT, Volume, BRICKS, CELLS, DIM};
use glam::{IVec3, Quat, Vec3};
use std::collections::HashMap;
/// Most pieces at once. The shader has room for this many.
pub const LIMIT: usize = 40;
/// Fewer cells than this are swarf, and vanish.
const CRUMB: usize = 32;
/// Points on the surface of a piece that are tested for collisions.
const SKIN: usize = 420;
/// Seconds after a cut before a piece is checked for coming apart.
const PAUSE: f32 = 0.12;
pub const BUDGET: usize = 64 * 1024 * 1024;
pub struct Body {
    /// Tells the sensors which piece this is.
    pub id: u32,
    pub pos: Vec3,
    pub velocity: Vec3,
    pub rotation: Quat,
    pub spin: Vec3,
    pub origin: IVec3,
    pub size: IVec3,
    pub offset: usize,
    /// Cells of material left.
    pub cells: usize,
    /// Slot of the ship it came from.
    pub owner: usize,
    /// A drone, or most of one. Its cells are counted from its own corner.
    pub drone: bool,
    /// Clamped to the ship in this slot, at a place and angle in its axes.
    pub rest: Option<(usize, Vec3, Quat)>,
    /// Seconds spent coming to rest in a hold.
    pub(crate) settling: [f32; crate::encounter::SHIPS],
    /// What it would fetch. Worked out again whenever it changes.
    pub worth: Option<crate::salvage::Worth>,
    /// Points on the surface, in cells from the middle.
    pub(crate) skin: Vec<Vec3>,
    /// Seconds until it is checked for coming apart, after a cut.
    pub(crate) cracked: f32,
}
/// How the cells of a ship sat in space when a piece of it came loose: a cell,
/// where that is, which way the ship was turned, and how that place moved.
struct Setting {
    cell: Vec3,
    at: Vec3,
    turn: Quat,
    velocity: Vec3,
    spin: Vec3,
}
impl Body {
    /// Middle of the piece, in cells of the ship it came from. Those never change,
    /// however often it is cut.
    pub fn middle(&self) -> Vec3 {
        self.origin.as_vec3() + self.size.as_vec3() * 0.5
    }
    /// From cells of the ship it came from to a place in space, and back.
    pub fn point(&self, cell: Vec3) -> Vec3 {
        self.pos + self.rotation * ((cell - self.middle()) * 0.05)
    }
    pub fn back(&self, at: Vec3) -> Vec3 {
        self.middle() + self.rotation.inverse() * (at - self.pos) * 20.
    }
    /// Velocity of a place on it.
    pub fn drift(&self, at: Vec3) -> Vec3 {
        self.velocity + self.spin.cross(at - self.pos)
    }
    /// Tonnes.
    pub fn mass(&self) -> f32 {
        self.cells as f32 / crate::systems::DENSITY
    }
    /// Distance from the middle to the farthest corner, in metres.
    pub fn radius(&self) -> f32 {
        self.size.as_vec3().length() * 0.025
    }
    pub fn relative(&self, f: &Flight) -> (Vec3, Quat) {
        (
            f.pivot + f.attitude.inverse() * (self.pos - f.pos) * 20.,
            f.attitude.inverse() * self.rotation,
        )
    }
}
pub struct Debris {
    pub bodies: Vec<Body>,
    pub packed: Vec<u8>,
    /// The whole atlas has changed.
    pub dirty: bool,
    /// Bytes that cuts have changed since it was last drawn, from and to.
    pub touched: Option<(usize, usize)>,
}
/// Bytes at the start of the atlas that hold the models of moving things: a
/// torpedo, three kinds of people, the arm, and what people hold.
pub fn models() -> usize {
    Debris::default().packed.len()
}
impl Default for Debris {
    /// The atlas begins with the torpedo and the suit, which the renderer draws
    /// as bodies.
    fn default() -> Self {
        Self {
            bodies: Vec::new(),
            packed: [
                crate::torpedo::model(),
                crate::body::figure(crate::body::LIVERY[0]),
                crate::body::figure(crate::body::LIVERY[1]),
                crate::body::figure(crate::body::LIVERY[2]),
                crate::arm::boom(),
                crate::arm::hand(),
                crate::arms::props(),
                crate::pack::model(),
                crate::bridge::models(),
            ]
            .concat(),
            dirty: true,
            touched: None,
        }
    }
}
/// The solid cells of a box.
fn within(lo: IVec3, hi: IVec3, get: impl Fn(IVec3) -> u8) -> Vec<(IVec3, u8)> {
    let mut g = Vec::new();
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let p = IVec3::new(x, y, z);
                let m = get(p);
                if m != 0 {
                    g.push((p, m));
                }
            }
        }
    }
    g
}
fn bytes(size: IVec3) -> usize {
    ((size.x * size.y * size.z) as usize).next_multiple_of(4)
}
/// Solid cells of one brick that touch each other, a layer of 8 x 8 per word.
type Clump = [u64; 8];
fn join(parent: &mut [u32], a: usize, b: usize) {
    let (a, b) = (root(parent, a), root(parent, b));
    parent[a.max(b)] = a.min(b) as u32;
}
fn root(parent: &mut [u32], mut i: usize) -> usize {
    while parent[i] as usize != i {
        parent[i] = parent[parent[i] as usize];
        i = parent[i] as usize;
    }
    i
}
/// Everything not connected to `anchor`, largest first. Continuous fire needs
/// this several times a second, so it works on whole bricks.
fn loose(v: &Volume, anchor: IVec3) -> Vec<Vec<IVec3>> {
    const LEFT: u64 = 0x0101_0101_0101_0101;
    let mut clumps: Vec<(usize, Clump)> = Vec::new();
    // Where the clumps of each brick start.
    let mut first = vec![0u32; BRICKS + 1];
    for (b, count) in v.counts.iter().enumerate() {
        first[b] = clumps.len() as u32;
        if *count == 0 {
            continue;
        }
        let mut left: Clump = std::array::from_fn(|z| {
            let layer = &v.cells[b * CELLS + z * 64..][..64];
            let bit = |(i, c): (usize, &u8)| ((*c != 0) as u64) << i;
            layer.iter().enumerate().map(bit).fold(0, |a, b| a | b)
        });
        while let Some(z) = left.iter().position(|l| *l != 0) {
            let mut c: Clump = [0; 8];
            c[z] = left[z] & left[z].wrapping_neg();
            loop {
                let old = c;
                for z in 0..8 {
                    let m = c[z];
                    let side = ((m & !(LEFT << 7)) << 1) | ((m & !LEFT) >> 1);
                    let below = if z > 0 { c[z - 1] } else { 0 };
                    let above = if z < 7 { c[z + 1] } else { 0 };
                    c[z] = (m | side | m << 8 | m >> 8 | below | above) & left[z];
                }
                if c == old {
                    break;
                }
            }
            for z in 0..8 {
                left[z] &= !c[z];
            }
            clumps.push((b, c));
        }
    }
    first[BRICKS] = clumps.len() as u32;
    let mut parent: Vec<u32> = (0..clumps.len() as u32).collect();
    let grid = DIM / 8;
    let steps = [1, grid.x, grid.x * grid.y];
    for i in 0..clumps.len() {
        let (b, m) = clumps[i];
        let at = brick_origin(b) / 8;
        for axis in 0..3 {
            if at[axis] + 1 >= grid[axis] {
                continue;
            }
            let next = b + steps[axis] as usize;
            for j in first[next] as usize..first[next + 1] as usize {
                let n = &clumps[j].1;
                let touch = match axis {
                    0 => (0..8).any(|z| (m[z] >> 7) & LEFT & n[z] != 0),
                    1 => (0..8).any(|z| (m[z] >> 56) & n[z] != 0),
                    _ => m[7] & n[0] != 0,
                };
                if touch {
                    join(&mut parent, i, j);
                }
            }
        }
    }
    let mut size = vec![0u32; clumps.len()];
    for (i, (_, m)) in clumps.iter().enumerate() {
        size[root(&mut parent, i)] += m.iter().map(|l| l.count_ones()).sum::<u32>();
    }
    let (cell, spot) = (anchor & 7, anchor / 8);
    let held = crate::inside(anchor)
        .then(|| (spot.x + grid.x * (spot.y + grid.y * spot.z)) as usize)
        .and_then(|b| {
            (first[b] as usize..first[b + 1] as usize)
                .find(|&i| clumps[i].1[cell.z as usize] >> (cell.x + 8 * cell.y) & 1 != 0)
        });
    let main = match held {
        Some(i) => root(&mut parent, i),
        None => (0..size.len()).max_by_key(|&i| size[i]).unwrap_or(0),
    };
    let mut groups: HashMap<usize, Vec<IVec3>> = HashMap::new();
    for (i, (b, m)) in clumps.iter().enumerate() {
        let r = root(&mut parent, i);
        if r == main {
            continue;
        }
        let group = groups.entry(r).or_default();
        for (z, layer) in m.iter().enumerate() {
            let mut left = *layer;
            while left != 0 {
                let k = left.trailing_zeros() as i32;
                group.push(brick_origin(*b) + IVec3::new(k % 8, k / 8, z as i32));
                left &= left - 1;
            }
        }
    }
    let mut out: Vec<_> = groups.into_values().collect();
    out.sort_by_key(|g| (std::cmp::Reverse(g.len()), g[0].to_array()));
    out
}
impl Debris {
    /// Make room for a piece by dropping smaller ones. False if it cannot fit.
    fn make_room(&mut self, cells: usize, need: usize) -> bool {
        while self.bodies.len() >= LIMIT || self.packed.len() + need > BUDGET {
            // Never something worth keeping, or already stowed.
            let kept = |b: &Body| {
                b.drone
                    || b.rest.is_some()
                    || crate::salvage::special(b.owner)
                    || b.worth
                        .as_ref()
                        .is_some_and(|w| w.finds() || w.metal() > 0.05)
            };
            let small = (0..self.bodies.len())
                .filter(|i| !kept(&self.bodies[*i]))
                .min_by_key(|i| self.bodies[*i].cells);
            let Some(i) = small.filter(|i| self.bodies[*i].cells < cells) else {
                return false;
            };
            self.remove(i);
        }
        true
    }
    pub(crate) fn remove(&mut self, i: usize) -> Body {
        let b = self.bodies.remove(i);
        let n = bytes(b.size);
        self.packed.drain(b.offset..b.offset + n);
        for later in self.bodies.iter_mut().filter(|l| l.offset > b.offset) {
            later.offset -= n;
        }
        self.dirty = true;
        b
    }
    pub fn find(&self, id: u32) -> Option<usize> {
        self.bodies.iter().position(|b| b.id == id)
    }
    /// Every cell of the box around a piece.
    pub(crate) fn packing(&self, b: &Body) -> &[u8] {
        &self.packed[b.offset..][..b.size.element_product() as usize]
    }
    /// Material at a cell of the ship the piece came from.
    pub fn cell(&self, b: &Body, p: IVec3) -> u8 {
        let a = p - b.origin;
        if a.cmplt(IVec3::ZERO).any() || a.cmpge(b.size).any() {
            return 0;
        }
        self.packed[b.offset + (a.x + b.size.x * (a.y + b.size.y * a.z)) as usize]
    }
    /// Whether the piece has anything within `r` cells of a place, in cells of
    /// the ship it came from.
    pub fn solid_at(&self, b: &Body, p: Vec3, r: f32) -> bool {
        let lo = (p - r).floor().as_ivec3().max(b.origin);
        let hi = (p + r).floor().as_ivec3().min(b.origin + b.size - 1);
        (lo.z..=hi.z).any(|z| {
            (lo.y..=hi.y).any(|y| {
                (lo.x..=hi.x).any(|x| {
                    let c = IVec3::new(x, y, z);
                    let a = c.as_vec3();
                    self.cell(b, c) != 0 && p.distance_squared(p.clamp(a, a + 1.)) < r * r
                })
            })
        })
    }
    /// First cell a ray meets, all in cells of the ship the piece came from.
    pub fn pick(&self, b: &Body, o: Vec3, d: Vec3, far: f32) -> Option<Vec3> {
        let d = d.map(|v| if v.abs() < 1e-7 { 1e-7 } else { v });
        let inv = d.recip();
        let low = b.origin.as_vec3();
        let (a, z) = ((low - o) * inv, (low + b.size.as_vec3() - o) * inv);
        let mut t = a.min(z).max_element().max(0.);
        let end = a.max(z).min_element().min(far);
        let ahead = Vec3::select(d.cmpge(Vec3::ZERO), Vec3::ONE, Vec3::ZERO);
        for _ in 0..1500 {
            if t > end {
                break;
            }
            let p = (o + d * t + d.signum() * 1e-3).floor();
            if self.cell(b, p.as_ivec3()) != 0 {
                return Some(p + 0.5);
            }
            t = ((p + ahead - o) * inv).min_element().max(t + 1e-4);
        }
        None
    }
    /// Take a capsule out of a piece. Places are in cells of the ship it came
    /// from. Returns how many cells went.
    pub fn cut(&mut self, i: usize, start: Vec3, end: Vec3, r: f32) -> usize {
        let b = &mut self.bodies[i];
        let d = end - start;
        let lo = (start.min(end) - r).floor().as_ivec3().max(b.origin);
        let hi = (start.max(end) + r)
            .ceil()
            .as_ivec3()
            .min(b.origin + b.size - 1);
        let mut n = 0;
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let p = IVec3::new(x, y, z);
                    let a = p - b.origin;
                    let k = b.offset + (a.x + b.size.x * (a.y + b.size.y * a.z)) as usize;
                    if self.packed[k] == 0 {
                        continue;
                    }
                    let q = p.as_vec3() + 0.5 - start;
                    let t = (q.dot(d) / d.length_squared().max(1e-6)).clamp(0., 1.);
                    if (q - d * t).length_squared() <= r * r {
                        self.packed[k] = 0;
                        n += 1;
                    }
                }
            }
        }
        if n > 0 {
            // Only the layers that were cut. The atlas can be tens of megabytes,
            // and a beam cuts every tick.
            let layer = (b.size.x * b.size.y) as usize;
            let from = b.offset + (lo.z - b.origin.z) as usize * layer;
            let to = b.offset + (hi.z - b.origin.z + 1) as usize * layer;
            let (x, y) = self.touched.unwrap_or((from, to));
            self.touched = Some((x.min(from), y.max(to)));
            b.cells -= n;
            b.worth = None;
            if b.cracked <= 0. {
                b.cracked = PAUSE;
            }
        }
        n
    }
    /// Look for pieces that recent cuts have parted.
    pub(crate) fn settle(&mut self, dt: f32) {
        let mut due = Vec::new();
        for b in self.bodies.iter_mut().filter(|b| b.cracked > 0.) {
            b.cracked -= dt;
            if b.cracked <= 0. {
                due.push(b.id);
            }
        }
        for id in due {
            if let Some(i) = self.find(id) {
                self.part(i);
            }
        }
    }
    /// Split a piece into whatever no longer hangs together. The largest part
    /// keeps its number.
    fn part(&mut self, i: usize) {
        let b = &self.bodies[i];
        let (size, base) = (b.size, b.offset);
        let volume = (size.x * size.y * size.z) as usize;
        let step = [1, size.x, size.x * size.y];
        let mut left: Vec<bool> = self.packed[base..base + volume]
            .iter()
            .map(|m| *m != 0)
            .collect();
        let spot = |k: usize| {
            let k = k as i32;
            IVec3::new(k % size.x, k / size.x % size.y, k / (size.x * size.y))
        };
        let mut groups: Vec<Vec<u32>> = Vec::new();
        for start in 0..volume {
            if !left[start] {
                continue;
            }
            left[start] = false;
            let mut group = vec![start as u32];
            let mut next = 0;
            while next < group.len() {
                let k = group[next] as usize;
                next += 1;
                let p = spot(k);
                for axis in 0..3 {
                    for (inside, by) in [
                        (p[axis] > 0, -step[axis]),
                        (p[axis] + 1 < size[axis], step[axis]),
                    ] {
                        let q = (k as i32 + by) as usize;
                        if inside && left[q] {
                            left[q] = false;
                            group.push(q as u32);
                        }
                    }
                }
            }
            groups.push(group);
        }
        groups.sort_by_key(|g| (std::cmp::Reverse(g.len()), g[0]));
        let whole = groups.len() == 1;
        let b = self.remove_shell(i, whole);
        let Some((mut old, cells)) = b else { return };
        if whole {
            // Nothing came off, but the outside has changed.
            let all: Vec<IVec3> = groups[0].iter().map(|k| spot(*k as usize)).collect();
            old.skin = skin(&all, old.size);
            self.bodies.insert(i, old);
            return;
        }
        let mut id = Some(old.id);
        for g in groups {
            let list: Vec<(IVec3, u8)> = g
                .iter()
                .map(|k| (old.origin + spot(*k as usize), cells[*k as usize]))
                .collect();
            let setting = Setting {
                cell: old.middle(),
                at: old.pos,
                turn: old.rotation,
                velocity: old.velocity,
                spin: old.spin,
            };
            // Cut apart, not blown apart.
            if self.add(&list, setting, old.owner, 0.02) {
                if let Some(id) = id.take() {
                    let b = self.bodies.last_mut().unwrap();
                    b.id = id;
                    b.drone = old.drone;
                    // The rest of it stays where it was clamped.
                    b.rest = old.rest.map(|(slot, at, turn)| {
                        let by = b.origin.as_vec3() + b.size.as_vec3() * 0.5 - old.middle();
                        (slot, at + turn * by, turn)
                    });
                }
            }
        }
    }
    /// Take a piece out to change it, along with its cells unless it stays whole.
    fn remove_shell(&mut self, i: usize, whole: bool) -> Option<(Body, Vec<u8>)> {
        if whole {
            return Some((self.bodies.remove(i), Vec::new()));
        }
        let b = &self.bodies[i];
        let cells = self.packed[b.offset..b.offset + bytes(b.size)].to_vec();
        Some((self.remove(i), cells))
    }
    /// Make a piece out of these cells of a ship. False if there is no room.
    fn add(&mut self, g: &[(IVec3, u8)], from: Setting, owner: usize, kick: f32) -> bool {
        let (lo, hi) = g
            .iter()
            .fold((g[0].0, g[0].0), |(a, b), p| (a.min(p.0), b.max(p.0)));
        let size = hi - lo + 1;
        let need = bytes(size);
        if g.len() < CRUMB || !self.make_room(g.len(), need) {
            return false;
        }
        let offset = self.packed.len();
        self.packed.resize(offset + need, 0);
        for (p, m) in g {
            let a = *p - lo;
            self.packed[offset + (a.x + size.x * (a.y + a.z * size.y)) as usize] = *m;
        }
        let local: Vec<IVec3> = g.iter().map(|p| p.0 - lo).collect();
        let arm = from.turn * ((lo.as_vec3() + size.as_vec3() * 0.5 - from.cell) * 0.05);
        self.bodies.push(Body {
            id: crate::track::serial(),
            origin: lo,
            pos: from.at + arm,
            rotation: from.turn,
            velocity: from.velocity + from.spin.cross(arm) + arm.normalize_or_zero() * kick,
            spin: from.spin,
            size,
            offset,
            cells: g.len(),
            owner,
            drone: false,
            rest: None,
            settling: Default::default(),
            worth: None,
            skin: skin(&local, size),
            cracked: 0.,
        });
        self.dirty = true;
        true
    }
    /// Put together something new that is clamped to a ship: its cells within a
    /// box, where its middle is in space, and its place on the ship. Returns its
    /// number, or nothing if there is no room.
    pub(crate) fn build(
        &mut self,
        cells: &[(IVec3, u8)],
        size: IVec3,
        (pos, rotation): (Vec3, Quat),
        rest: (usize, Vec3, Quat),
    ) -> Option<u32> {
        if !self.make_room(cells.len(), bytes(size)) {
            return None;
        }
        let id = crate::track::serial();
        let offset = self.packed.len();
        self.packed.resize(offset + bytes(size), 0);
        self.bodies.push(Body {
            id,
            pos,
            velocity: Vec3::ZERO,
            rotation,
            spin: Vec3::ZERO,
            origin: IVec3::ZERO,
            size,
            offset,
            cells: 0,
            owner: rest.0,
            drone: true,
            rest: Some(rest),
            settling: Default::default(),
            worth: None,
            skin: Vec::new(),
            cracked: 0.,
        });
        self.mend(id, size, cells);
        Some(id)
    }
    /// Change some cells of something that `build` made. It gets back the box it
    /// was built in, however little of it was left.
    pub(crate) fn mend(&mut self, id: u32, size: IVec3, cells: &[(IVec3, u8)]) {
        let Some(mut i) = self.find(id) else { return };
        let b = &self.bodies[i];
        if (b.origin, b.size) != (IVec3::ZERO, size) {
            let left = within(b.origin, b.origin + b.size - 1, |p| self.cell(b, p));
            let old = self.remove(i);
            let offset = self.packed.len();
            self.packed.resize(offset + bytes(size), 0);
            for (p, m) in left {
                self.packed[offset + (p.x + size.x * (p.y + size.y * p.z)) as usize] = m;
            }
            let by = size.as_vec3() * 0.5 - old.middle();
            let pos = old.point(size.as_vec3() * 0.5);
            self.bodies.push(Body {
                pos,
                velocity: old.drift(pos),
                rest: old
                    .rest
                    .map(|(slot, at, turn)| (slot, at + turn * by, turn)),
                origin: IVec3::ZERO,
                size,
                offset,
                ..old
            });
            i = self.bodies.len() - 1;
        }
        let b = &mut self.bodies[i];
        for (p, m) in cells {
            let k = b.offset + (p.x + size.x * (p.y + size.y * p.z)) as usize;
            b.cells -= (self.packed[k] != 0) as usize;
            b.cells += (*m != 0) as usize;
            self.packed[k] = *m;
        }
        let b = &self.bodies[i];
        let all = within(IVec3::ZERO, size - 1, |p| self.cell(b, p));
        let all: Vec<IVec3> = all.into_iter().map(|c| c.0).collect();
        let b = &mut self.bodies[i];
        b.skin = skin(&all, size);
        b.worth = None;
        self.dirty = true;
    }
    /// Whether another piece of any likely size would fit.
    pub(crate) fn has_room(&self) -> bool {
        self.bodies.len() < LIMIT && self.packed.len() < BUDGET / 2
    }
    /// Turn what is left of a hull into one piece.
    pub(crate) fn swallow(&mut self, v: &mut Volume, f: &Flight, owner: usize) {
        let mut g = Vec::new();
        for b in (0..BRICKS).filter(|b| v.counts[*b] > 0) {
            for k in 0..CELLS {
                let m = v.cells[b * CELLS + k];
                if m != 0 {
                    let k = k as i32;
                    g.push((brick_origin(b) + IVec3::new(k % 8, k / 8 % 8, k / 64), m));
                }
            }
        }
        if g.is_empty() || !self.add(&g, setting(f), owner, 0.) {
            return;
        }
        for (p, _) in g {
            v.set(p, 0);
        }
    }
    /// Take everything in a box out of a hull as one piece, whole. False if there
    /// is nothing or no room.
    pub(crate) fn free_from_hull(
        &mut self,
        v: &mut Volume,
        f: &Flight,
        owner: usize,
        (lo, hi): (IVec3, IVec3),
        out: IVec3,
    ) -> bool {
        let g = within(lo, hi, |p| v.get(p));
        if g.is_empty() || !self.add(&g, setting(f), owner, 0.) {
            return false;
        }
        self.nudge(f.attitude * out.as_vec3());
        for (p, _) in g {
            v.set(p, 0);
        }
        true
    }
    /// The same out of a loose piece.
    pub(crate) fn free_from_piece(
        &mut self,
        id: u32,
        (lo, hi): (IVec3, IVec3),
        out: IVec3,
    ) -> bool {
        let Some(i) = self.find(id) else { return false };
        let b = &self.bodies[i];
        let g = within(lo, hi, |p| self.cell(b, p));
        let from = Setting {
            cell: b.middle(),
            at: b.pos,
            turn: b.rotation,
            velocity: b.velocity,
            spin: b.spin,
        };
        let way = b.rotation * out.as_vec3();
        if g.is_empty() || !self.add(&g, from, b.owner, 0.) {
            return false;
        }
        self.nudge(way);
        // Making room may have moved it.
        let Some(i) = self.find(id) else { return true };
        let b = &mut self.bodies[i];
        for (p, _) in &g {
            let a = *p - b.origin;
            self.packed[b.offset + (a.x + b.size.x * (a.y + b.size.y * a.z)) as usize] = 0;
        }
        b.cells -= g.len();
        b.worth = None;
        b.cracked = b.cracked.max(DT);
        true
    }
    /// Send the newest piece on its way, slowly.
    fn nudge(&mut self, way: Vec3) {
        if let Some(b) = self.bodies.last_mut() {
            b.velocity += way * 0.25;
        }
    }
    pub fn step(&mut self, dt: f32) {
        for b in self.bodies.iter_mut().filter(|b| b.rest.is_none()) {
            b.pos += b.velocity * dt;
            b.rotation = (Quat::from_scaled_axis(b.spin * dt) * b.rotation).normalize();
        }
    }
    // A fresh gasket can snap a nearby fragment back to its original mount.
    // Reuse surviving material only, leaving all cut paths absent.
    pub fn tack(&mut self, v: &mut Volume, f: &Flight, foam: &[IVec3], owner: usize) {
        self.bodies.retain(|b| {
            if b.owner != owner || b.drone {
                return true;
            }
            let (center, q) = b.relative(f);
            let expected = b.origin.as_vec3() + b.size.as_vec3() * 0.5;
            if center.distance(expected) > 12. || q.angle_between(Quat::IDENTITY) > 0.12 {
                return true;
            }
            let material = |a: IVec3| {
                self.packed[b.offset + (a.x + b.size.x * (a.y + b.size.y * a.z)) as usize]
            };
            let touches = foam.iter().any(|p| {
                // Beside the section's old place is close enough to grab it.
                [
                    IVec3::ZERO,
                    IVec3::X,
                    IVec3::Y,
                    IVec3::Z,
                    IVec3::NEG_X,
                    IVec3::NEG_Y,
                    IVec3::NEG_Z,
                ]
                .into_iter()
                .any(|d| {
                    let a = *p + d - b.origin;
                    a.cmpge(IVec3::ZERO).all() && a.cmplt(b.size).all() && material(a) != 0
                })
            });
            if !touches {
                return true;
            }
            for z in 0..b.size.z {
                for y in 0..b.size.y {
                    for x in 0..b.size.x {
                        let a = IVec3::new(x, y, z);
                        let m = material(a);
                        if m != 0 && m != 14 {
                            v.set(b.origin + a, m)
                        }
                    }
                }
            }
            false
        })
    }
    pub fn blocks(&self, f: &Flight, p: Vec3, r: f32) -> bool {
        self.blocks_but(f, p, r, None)
    }
    /// The same, but for a piece that somebody has hold of.
    pub fn blocks_but(&self, f: &Flight, p: Vec3, r: f32, held: Option<u32>) -> bool {
        self.bodies.iter().any(|b| {
            if Some(b.id) == held {
                return false;
            }
            let (center, q) = b.relative(f);
            if center.distance(p) > b.radius() * 20. + r {
                return false;
            }
            let eye = q.inverse() * (p - center) + b.size.as_vec3() * 0.5;
            let low = (eye - r).floor().as_ivec3().max(IVec3::ZERO);
            let high = (eye + r).floor().as_ivec3().min(b.size - 1);
            for z in low.z..=high.z {
                for y in low.y..=high.y {
                    for x in low.x..=high.x {
                        let a = Vec3::new(x as f32, y as f32, z as f32);
                        if self.packed[b.offset + (x + b.size.x * (y + b.size.y * z)) as usize] != 0
                            && eye.distance_squared(eye.clamp(a, a + 1.)) < r * r
                        {
                            return true;
                        }
                    }
                }
            }
            false
        })
    }
    /// Turn everything that no longer hangs on `anchor` into pieces. Those of a
    /// wreck barely drift apart, so that they can be caught.
    pub fn split(&mut self, v: &mut Volume, f: &Flight, anchor: IVec3, owner: usize, gentle: bool) {
        for g in loose(v, anchor) {
            let list: Vec<_> = g.iter().map(|&p| (p, v.get(p))).collect();
            let mut from = setting(f);
            let mut kick = 0.05;
            if !gentle {
                kick = 0.24 + 3. / (g.len() as f32).sqrt();
                from.spin += Vec3::new(0.024, -0.036, 0.018);
            }
            let fits = self.add(&list, from, owner, kick);
            // Rather than vanish, a chunk of a wreck hangs on until there is room.
            if gentle && !fits && g.len() >= CRUMB {
                continue;
            }
            for p in g {
                v.set(p, 0)
            }
        }
    }
}
fn setting(f: &Flight) -> Setting {
    Setting {
        cell: f.pivot,
        at: f.pos,
        turn: f.attitude,
        velocity: f.velocity,
        spin: f.omega,
    }
}
/// Points spread over the outside of some cells, measured from the middle.
fn skin(cells: &[IVec3], size: IVec3) -> Vec<Vec3> {
    let at = |p: IVec3| (p.x + size.x * (p.y + size.y * p.z)) as usize;
    let mut full = vec![false; (size.x * size.y * size.z) as usize];
    for &p in cells {
        full[at(p)] = true;
    }
    let bare = |p: &IVec3| {
        IVec3::AXES.into_iter().flat_map(|a| [a, -a]).any(|d| {
            let q = *p + d;
            q.cmplt(IVec3::ZERO).any() || q.cmpge(size).any() || !full[at(q)]
        })
    };
    let outside: Vec<IVec3> = cells.iter().copied().filter(bare).collect();
    let skip = outside.len().div_ceil(SKIN).max(1);
    let half = size.as_vec3() * 0.5;
    outside
        .iter()
        .step_by(skip)
        .map(|p| p.as_vec3() + 0.5 - half)
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    /// The brick search agrees with visiting cells one at a time.
    #[test]
    fn loose_pieces_match_a_plain_search() {
        let mut v = Volume::empty();
        let mut n = 7u32;
        // Sparse enough to fall into many pieces across several bricks.
        let cells = |r: i32| (0..r * r * r).map(move |i| IVec3::new(i % r, i / r % r, i / r / r));
        for p in cells(28) {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            if n >> 16 & 7 < 3 {
                v.set(p + 5, 1);
            }
        }
        let anchor = cells(28).map(|p| p + 5).find(|p| v.get(*p) != 0).unwrap();
        let mut seen = std::collections::HashSet::new();
        let mut plain = Vec::new();
        for p in cells(28).map(|p| p + 5) {
            if v.get(p) == 0 || !seen.insert(p) {
                continue;
            }
            let mut group = vec![p];
            let mut i = 0;
            while i < group.len() {
                for d in IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
                    let q = group[i] + d;
                    if v.get(q) != 0 && seen.insert(q) {
                        group.push(q);
                    }
                }
                i += 1;
            }
            if !group.contains(&anchor) {
                plain.push(group);
            }
        }
        let tidy = |groups: Vec<Vec<IVec3>>| {
            let sorted = groups.into_iter().map(|g| {
                let mut g: Vec<_> = g.into_iter().map(|p| p.to_array()).collect();
                g.sort_unstable();
                g
            });
            let mut out: Vec<_> = sorted.collect();
            out.sort_unstable();
            out
        };
        assert!(plain.len() > 50);
        assert_eq!(tidy(loose(&v, anchor)), tidy(plain));
    }
}
