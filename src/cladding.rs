//! The outside of the cassette look. Modules that lie side by side get one skin
//! over the gap between them, whether or not a door joins them. That skin is then
//! divided into areas of one to four tiles, and each has a layout of its own: plain
//! panels, thermal blankets, radiators, pipes, hatches and rails, as on a real
//! space station.
//!
//! Nothing here goes inside the shell of a module, so doors, docking ports and the
//! mouth of a hangar stay as they are, nor where there is equipment.
use crate::{
    modules::{Class, Shape},
    parts::{middle, Basis, Design, Part, GRID, TILE},
    plumbing::{Grid, Line},
    Volume,
};
use glam::IVec3;
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicUsize, Ordering::Relaxed},
        Arc, Mutex,
    },
};
pub const SKIN: u8 = 94;
/// Hatches, boxes and clamps.
pub const PLATE: u8 = 95;
pub const RAIL: u8 = 96;
/// Quiet marks where equipment can go.
pub const MARK: u8 = 97;
pub const DARK: u8 = 98;
pub const BLANKET: u8 = 99;
pub const RADIATOR: u8 = 89;
pub const TUBING: u8 = 88;
pub(crate) const SIDES: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];
/// Half the width of a module.
pub(crate) const HALF: i32 = 28;
const FAR: i32 = -99;
/// A tile with a boxy module in it: which part, and the open side of a hangar.
#[derive(Clone, Copy)]
struct Block {
    part: usize,
    mouth: Option<IVec3>,
}
struct Plan {
    blocks: HashMap<IVec3, Block>,
    /// The tiles of the blocks again, quick to look up, with an empty layer around.
    taken: Vec<bool>,
}
impl Plan {
    fn taken(&self, t: IVec3) -> bool {
        Self::slot(t).is_some_and(|i| self.taken[i])
    }
    fn slot(t: IVec3) -> Option<usize> {
        let (t, n) = (t + 2, GRID + 4);
        (t.cmpge(IVec3::ZERO).all() && t.cmplt(n).all()).then(|| (t.x + n.x * (t.y + n.y * t.z)) as usize)
    }
    fn mark(&mut self) {
        self.taken = vec![false; (GRID + 4).element_product() as usize];
        for t in self.blocks.keys() {
            if let Some(i) = Self::slot(*t) {
                self.taken[i] = true;
            }
        }
    }
    /// Whether p is in the modules or in a gap that has modules all around it.
    fn within(&self, p: IVec3) -> bool {
        let t = p.div_euclid(IVec3::splat(TILE));
        let q = p - middle(t);
        let step = IVec3::from_array(q.to_array().map(|n| if n.abs() > HALF { n.signum() } else { 0 }));
        for k in 0..8 {
            let on = IVec3::new(k & 1, k >> 1 & 1, k >> 2 & 1);
            if (step.abs() - on).min_element() < 0 {
                continue;
            }
            if !self.taken(t + step * on) {
                return false;
            }
        }
        true
    }
    /// How far outside a shell with cut edges p is, as in yard::room. The sides
    /// that `open` picks have no wall.
    fn outside(q: IVec3, open: impl Fn(IVec3) -> bool) -> i32 {
        let e = |k: usize| {
            let mut d = IVec3::ZERO;
            d[k] = if q[k] < 0 { -1 } else { 1 };
            if open(d) {
                FAR
            } else {
                q[k].abs() - HALF
            }
        };
        let (x, y, z) = (e(0), e(1), e(2));
        let edge = |a: i32, b: i32| if a == FAR || b == FAR { FAR } else { (a + b + 8) * 7 / 10 };
        x.max(y).max(z).max(edge(x, y)).max(edge(y, z)).max(edge(x, z))
    }
    fn fill(&self, v: &mut Volume) -> Vec<IVec3> {
        let all: Vec<(IVec3, Block)> = self.blocks.iter().map(|(t, b)| (*t, *b)).collect();
        // Each tile only changes cells of its own, so they can be done side by side.
        let hull = &*v;
        let found = share(&all, |(t, b)| self.gaps(hull, *t, b)).concat();
        for p in &found {
            v.set(*p, SKIN);
        }
        found
    }
    fn gaps(&self, v: &Volume, t: IVec3, b: &Block) -> Vec<IVec3> {
        let mut out = Vec::new();
        {
            let same = |d: IVec3| {
                b.mouth == Some(d) || self.blocks.get(&(t + d)).is_some_and(|o| o.part == b.part)
            };
            let joined = |d: IVec3| b.mouth == Some(d) || self.blocks.contains_key(&(t + d));
            if !SIDES.iter().any(|d| joined(*d) && !same(*d)) {
                return out;
            }
            // Asked for every cell, so only looked up once.
            let nth = |d: IVec3| (d.x.abs() + 2 * d.y.abs() + 3 * d.z.abs()) as usize * 2 + (d.element_sum() > 0) as usize;
            let (mut own, mut near) = ([false; 8], [false; 8]);
            for d in SIDES {
                (own[nth(d)], near[nth(d)]) = (same(d), joined(d));
            }
            let (same, joined) = (|d: IVec3| own[nth(d)], |d: IVec3| near[nth(d)]);
            for z in -32..32 {
                for y in -32..32 {
                    for x in -32..32 {
                        let q = IVec3::new(x, y, z);
                        // The middle of a face is never in a gap.
                        if (q.abs().cmpgt(IVec3::splat(20))).bitmask().count_ones() == 0
                            || Self::outside(q, same) <= 0
                        {
                            continue;
                        }
                        let p = middle(t) + q;
                        if v.get(p) != 0 {
                            continue;
                        }
                        let f = Self::outside(q, joined);
                        if f > 0 || !self.within(p) {
                            continue;
                        }
                        let near = f >= -1
                            || SIDES.iter().any(|d| !self.within(p + *d) || !self.within(p + *d * 2));
                        if near {
                            out.push(p);
                        }
                    }
                }
            }
        }
        out
    }
    /// A hollow box from the side of a passage or a truss to what lies beside it.
    fn brace(&self, v: &mut Volume, slim: &HashMap<IVec3, (usize, Vec<IVec3>)>, joined: &HashSet<(IVec3, IVec3)>) -> Vec<IVec3> {
        let mut found = Vec::new();
        for (&t, (part, arms)) in slim {
            for d in SIDES {
                let n = t + d;
                let block = self.blocks.get(&n);
                let other = slim.get(&n);
                let theirs = block.map(|b| b.part).or(other.map(|o| o.0));
                // Two slim ones are done once.
                if theirs.is_none_or(|o| o == *part)
                    || joined.contains(&(t, d))
                    || (other.is_some() && d.element_sum() < 0)
                    || block.is_some_and(|b| b.mouth == Some(-d))
                {
                    continue;
                }
                let inside = |q: IVec3, arms: &[IVec3]| {
                    if arms.is_empty() {
                        return q.dot(d).abs() <= 18;
                    }
                    arms.iter().any(|g| {
                        let w = (q - *g * q.dot(*g)).abs();
                        let (a, b) = (w.max_element(), w.element_sum());
                        q.dot(*g) >= -24 && a.max(b * 7 / 10) <= 24
                    })
                };
                let (u, w) = (IVec3::new(d.y, d.z, d.x).abs(), IVec3::new(d.z, d.x, d.y).abs());
                for s in 8..=56 {
                    for a in -19i32..=19 {
                        for b in -19i32..=19 {
                            if a.abs().max(b.abs()) < 18 {
                                continue;
                            }
                            let p = middle(t) + d * s + u * a + w * b;
                            let there = p - middle(n);
                            let clear = !inside(p - middle(t), arms)
                                && match other {
                                    Some(o) => !inside(there, &o.1),
                                    None => there.abs().max_element() > HALF,
                                };
                            if clear && v.get(p) == 0 {
                                v.set(p, SKIN);
                                found.push(p);
                            }
                        }
                    }
                }
            }
        }
        found
    }
}
/// An area of the skin: its lowest tile, how many tiles it has each way, and axes.
struct Area<'a> {
    v: &'a mut Volume,
    /// Its middle, on the outermost layer of the skin.
    mid: IVec3,
    u: IVec3,
    w: IVec3,
    out: IVec3,
    /// Half its size in cells.
    size: [i32; 2],
    dice: u32,
}
/// Half the size of a grating and where it is.
type Grate = ([i32; 2], (i32, i32));
/// From its first corner to its last, in cells from the middle of an area.
type Rect = [i32; 4];
impl Area<'_> {
    fn at(&self, a: i32, b: i32, h: i32) -> IVec3 {
        self.mid + self.u * a + self.w * b + self.out * h
    }
    fn roll(&mut self, n: u32) -> u32 {
        self.dice = self.dice.wrapping_mul(0x2C1B3C6D).rotate_left(13) ^ 0x9E3779B1;
        (self.dice >> 7) % n
    }
    fn put(&mut self, a: i32, b: i32, h: i32, m: u8) {
        let p = self.at(a, b, h);
        self.v.set(p, m);
    }
    fn free(&self, [a0, b0, a1, b1]: Rect, tall: i32) -> bool {
        (a0..=a1).all(|a| {
            (b0..=b1).all(|b| {
                matches!(self.v.get(self.at(a, b, 0)), SKIN | MARK | BLANKET | DARK)
                    && (1..=tall + 2).all(|h| self.v.get(self.at(a, b, h)) == 0)
            })
        })
    }
    /// The nearest place to (a, b) where something of this size fits.
    fn find(&self, a: i32, b: i32, half: [i32; 2], tall: i32) -> Option<(i32, i32)> {
        let mut tries: Vec<(i32, i32)> = (-6..=6)
            .flat_map(|i| (-6..=6).map(move |j| (i * 6, j * 6)))
            .collect();
        tries.sort_by_key(|(i, j)| i * i + j * j);
        tries.into_iter().map(|(i, j)| (a + i, b + j)).find(|&(a, b)| {
            let r = [a - half[0] - 1, b - half[1] - 1, a + half[0] + 1, b + half[1] + 1];
            r[0] >= -self.size[0] + 4
                && r[1] >= -self.size[1] + 4
                && r[2] < self.size[0] - 4
                && r[3] < self.size[1] - 4
                && self.free(r, tall)
        })
    }
    fn slab(&mut self, [a0, b0, a1, b1]: Rect, low: i32, high: i32, m: u8) {
        for a in a0..=a1 {
            for b in b0..=b1 {
                for h in low..=high {
                    self.put(a, b, h, m);
                }
            }
        }
    }
    fn hatch(&mut self, a: i32, b: i32, half: [i32; 2]) {
        let Some((a, b)) = self.find(a, b, half, 2) else { return };
        let [x, y] = half;
        self.slab([a - x, b - y, a + x, b + y], 1, 1, DARK);
        self.slab([a - x + 1, b - y + 1, a + x - 1, b + y - 1], 1, 1, PLATE);
        for s in [-1, 1] {
            self.slab([a + s * (x - 3), b - 2, a + s * (x - 3), b + 2], 2, 2, RAIL);
        }
    }
    fn radiator(&mut self, a: i32, b: i32, half: [i32; 2]) -> bool {
        let Some((a, b)) = self.find(a, b, half, 3) else { return false };
        let [x, y] = half;
        // Feet, a header at each end, and the panel between them.
        for i in (-x + 2..=x - 2).step_by(((2 * x - 4) / 2).max(1) as usize) {
            for j in [-y + 2, y - 2] {
                self.slab([a + i - 1, b + j - 1, a + i + 1, b + j + 1], 1, 1, DARK);
            }
        }
        self.slab([a - x, b - y, a + x, b + y], 2, 2, RADIATOR);
        for s in [-1, 1] {
            let e = a + s * x;
            self.slab([e.min(e - s), b - y, e.max(e - s), b + y], 2, 3, TUBING);
        }
        true
    }
    /// Pipes along the area with clamps, going into the hull at both ends. They are
    /// as long as there is space for, on the best line near `b`.
    fn pipes(&mut self, b: i32, n: i32) -> bool {
        let reach = |s: &Self, b: i32| s.run(b, n).map_or(0, |r| r.1 - r.0);
        let mut lines: Vec<i32> = (-10..=10).map(|k| b + 3 * k).collect();
        lines.retain(|b| *b > -self.size[1] + 6 && b + 3 * n < self.size[1] - 5);
        // A little longer is not worth being further off.
        let best = lines.iter().map(|&l| (reach(self, l) - (l - b).abs() / 2, l)).max();
        let Some((_, b)) = best else { return false };
        let Some((a0, a1)) = self.run(b, n) else { return false };
        self.lay(b, n, a0, a1);
        true
    }
    fn run(&self, b: i32, n: i32) -> Option<(i32, i32)> {
        let clear = |s: &Self, a: i32| s.free([a, b - 1, a, b + 3 * n], 2);
        let (mut from, mut best) = (None, (0, 0));
        for a in -self.size[0] + 7..=self.size[0] - 7 {
            if a < self.size[0] - 7 && clear(self, a) {
                let start = *from.get_or_insert(a);
                if a - start > best.1 - best.0 {
                    best = (start, a);
                }
            } else {
                from = None;
            }
        }
        (best.1 - best.0 >= 18).then_some(best)
    }
    fn lay(&mut self, b: i32, n: i32, a0: i32, a1: i32) {
        for k in 0..n {
            let y = b + 3 * k;
            // The outer ones end a little sooner.
            let (p, q) = (a0 + 2 + 3 * k, a1 - 2 - 3 * k);
            self.slab([p, y, q, y + 1], 1, 2, TUBING);
        }
        let wide = [b - 1, b + 3 * n - 1];
        for a in (a0 + 12..a1 - 8).step_by(22) {
            self.slab([a, wide[0], a + 1, wide[1]], 1, 2, DARK);
        }
        self.slab([a0, wide[0], a0 + 3, wide[1]], 1, 3, PLATE);
        self.slab([a1 - 3, wide[0], a1, wide[1]], 1, 3, PLATE);
    }
    fn rail(&mut self, a: i32, b: i32, half: i32) {
        let Some((a, b)) = self.find(a, b, [half, 0], 2) else { return };
        self.slab([a - half, b, a + half, b], 2, 2, RAIL);
        for i in (-half..=half).step_by(half.max(1) as usize) {
            self.put(a + i, b, 1, RAIL);
        }
    }
    fn pack(&mut self, a: i32, b: i32, half: [i32; 2]) {
        let Some((a, b)) = self.find(a, b, half, 3) else { return };
        self.slab([a - half[0], b - half[1], a + half[0], b + half[1]], 1, 3, PLATE);
        self.slab([a - half[0], b, a + half[0], b], 3, 3, DARK);
    }
    /// A large grating, the largest that fits: slats over a dark well, in a frame.
    fn grate(&mut self) -> Option<Grate> {
        let [x, y] = self.size;
        let wide = 13 + self.roll(5) as i32;
        let mut sizes: Vec<[i32; 2]> = (0..6).map(|k| [x - 14 - 7 * k, wide]).collect();
        sizes.extend((0..4).map(|k| [x - 20 - 8 * k, 11]));
        sizes.retain(|s| s[0] >= 26 && s[1] < y);
        let (half, at) = sizes.iter().find_map(|s| Some((*s, self.find(0, 0, *s, 3)?)))?;
        self.grating(half, at);
        Some((half, at))
    }
    fn grating(&mut self, half: [i32; 2], (a, b): (i32, i32)) {
        let [i, j] = half;
        self.slab([a - i, b - j, a + i, b + j], 1, 2, PLATE);
        self.slab([a - i + 2, b - j + 2, a + i - 2, b + j - 2], 1, 2, 0);
        self.slab([a - i + 2, b - j + 2, a + i - 2, b + j - 2], 0, 0, DARK);
        // Slats across, and bars along that hold them.
        for k in (a - i + 4..a + i - 2).step_by(3) {
            self.slab([k, b - j + 2, k, b + j - 2], 1, 2, TUBING);
        }
        for k in [b - j / 2, b + j / 2] {
            self.slab([a - i + 2, k, a + i - 2, k], 1, 1, TUBING);
        }
        // One rib for every section, and lugs at the corners.
        let n = (2 * i / 30).max(1);
        for k in 1..n {
            let at = a - i + 2 * i * k / n;
            self.slab([at - 1, b - j, at + 1, b + j], 1, 2, PLATE);
        }
        for (p, q) in [(-i, -j), (-i, j - 2), (i - 2, -j), (i - 2, j - 2)] {
            self.slab([a + p, b + q, a + p + 2, b + q + 2], 3, 3, DARK);
        }
    }
    fn blanket(&mut self) {
        let [x, y] = self.size;
        for a in -x + 5..x - 5 {
            for b in -y + 5..y - 5 {
                let p = self.at(a, b, 0);
                if self.v.get(p) == SKIN {
                    self.v.set(p, BLANKET);
                }
            }
        }
    }
    /// A groove along the edge of the area, where nothing stands on it.
    fn outline(&mut self) {
        let [x, y] = self.size;
        for a in -x..x {
            for b in -y..y {
                if a != -x && b != -y {
                    continue;
                }
                let (top, under) = (self.at(a, b, 0), self.at(a, b, -1));
                let over = self.at(a, b, 1);
                if self.v.get(top) == SKIN && self.v.get(over) == 0 && matches!(self.v.get(under), 1..=5 | SKIN) {
                    self.v.set(top, 0);
                    self.v.set(under, DARK);
                }
            }
        }
    }
    /// The largest radiator that fits, up to this size.
    fn cooler(&mut self, a: i32, b: i32, half: [i32; 2]) -> bool {
        let sizes = [half, [40, 13], [26, 12], [18, 11], [13, 8]];
        sizes.iter().any(|s| s[0] <= half[0] && self.radiator(a, b, *s))
    }
    fn finish(&mut self) {
        self.dress();
        let [x, y] = self.size;
        self.detail([-x + 4, -y + 4, x - 5, y - 5]);
    }
    /// Small fittings in whatever space is left. An area is cut up again and again,
    /// so they come in all sizes and stand in rows with those beside them.
    fn detail(&mut self, r: Rect) {
        let [a0, b0, a1, b1] = r;
        let (wide, high) = (a1 - a0 + 1, b1 - b0 + 1);
        if wide.min(high) < 6 {
            return;
        }
        let most = 13 + self.roll(14) as i32;
        if wide.max(high) > most || !self.free(r, 1) {
            let long = wide.max(high);
            if long < 12 {
                return;
            }
            let cut = long * (35 + self.roll(31) as i32) / 100;
            let (p, q) = if wide >= high {
                ([a0, b0, a0 + cut - 1, b1], [a0 + cut, b0, a1, b1])
            } else {
                ([a0, b0, a1, b0 + cut - 1], [a0, b0 + cut, a1, b1])
            };
            self.detail(p);
            self.detail(q);
            return;
        }
        let r = [a0 + 1, b0 + 1, a1 - 1, b1 - 1];
        let [a0, b0, a1, b1] = r;
        let along = wide >= high;
        match self.roll(16) {
            // A plate on top, some with bolts and some of another make.
            0..=3 => {
                let m = [SKIN, SKIN, RADIATOR, PLATE][self.roll(4) as usize];
                self.slab(r, 1, 1, m);
                for (a, b) in [(a0, b0), (a0, b1), (a1, b0), (a1, b1)] {
                    self.put(a, b, 1, DARK);
                }
            }
            // A vent.
            4 | 5 => {
                self.slab(r, 1, 1, DARK);
                let n = if along { a1 - a0 } else { b1 - b0 };
                for k in (1..n).step_by(2) {
                    let s = if along { [a0 + k, b0 + 1, a0 + k, b1 - 1] } else { [a0 + 1, b0 + k, a1 - 1, b0 + k] };
                    self.slab(s, 1, 2, PLATE);
                }
            }
            // Boxes of different heights in a row.
            6..=8 => {
                let (mut k, n) = (0, if along { a1 - a0 } else { b1 - b0 });
                while k + 2 <= n {
                    let l = (2 + self.roll(5) as i32).min(n - k);
                    let (tall, m) = (1 + self.roll(4) as i32, [PLATE, SKIN, PLATE, TUBING][self.roll(4) as usize]);
                    let tuck = self.roll(3) as i32;
                    let s = if along { [a0 + k, b0 + tuck, a0 + k + l - 1, b1] } else { [a0 + tuck, b0 + k, a1, b0 + k + l - 1] };
                    if s[0] <= s[2] && s[1] <= s[3] && self.free([s[0], s[1], s[2], s[3]], tall) {
                        self.slab(s, 1, tall, m);
                    }
                    k += l + 1;
                }
            }
            // A bottle on its side, with straps.
            9 | 10 => {
                let (n, c) = if along { (a1 - a0, (b0 + b1) / 2) } else { (b1 - b0, (a0 + a1) / 2) };
                if n >= 7 && self.free(r, 4) {
                    for k in 0..=n {
                        let end = k == 0 || k == n;
                        for x in -2i32..=2 {
                            for h in 1..=5 {
                                let round = x.abs().max((h - 3i32).abs());
                                if x.abs() + (h - 3).abs() > if end { 2 } else { 3 } || (h > 1 && round > 2) {
                                    continue;
                                }
                                let m = if k == 2 || k == n - 2 { DARK } else { RADIATOR };
                                if along { self.put(a0 + k, c + x, h, m) } else { self.put(c + x, b0 + k, h, m) }
                            }
                        }
                    }
                }
            }
            // An open bay, a cell deep, with something in it.
            11 | 12 => {
                for a in a0..=a1 {
                    for b in b0..=b1 {
                        let rim = a == a0 || a == a1 || b == b0 || b == b1;
                        if rim {
                            self.put(a, b, 1, PLATE);
                        } else {
                            self.put(a, b, 0, DARK);
                        }
                    }
                }
                let step = 3 + self.roll(2) as i32;
                for a in (a0 + 2..a1 - 1).step_by(step as usize) {
                    self.slab([a, b0 + 1, a, b1 - 1], 1, 1, TUBING);
                }
            }
            // A mast.
            13 => {
                let (a, b) = ((a0 + a1) / 2, (b0 + b1) / 2);
                if self.free(r, 8) {
                    self.slab([a - 2, b - 2, a + 2, b + 2], 1, 1, PLATE);
                    self.slab([a, b, a, b], 2, 9, RAIL);
                    self.slab([a - 2, b, a + 2, b], 6, 6, DARK);
                }
            }
            // The hull itself.
            _ => {}
        }
    }
    fn dress(&mut self) {
        let [x, y] = self.size;
        // `u` is always the longer way.
        let (long, high) = (x / 32, y / 32);
        self.outline();
        match (long, high, self.roll(if long == 1 { 7 } else { 4 })) {
            (1, _, 0) => self.hatch(0, 0, [9, 12]),
            (1, _, 1) => {
                self.hatch(0, 0, [11, 8]);
                self.rail(0, 15, 9);
            }
            (1, _, 2) => {
                self.cooler(0, 0, [18, 11]);
            }
            (1, _, 3) => {
                self.blanket();
                self.rail(0, -14, 10);
            }
            (1, _, 4) => {
                self.pipes(10, 2);
            }
            // Nothing but the panel.
            (1, ..) => {}
            (_, 1, 0) => {
                self.pipes(9, 3);
                self.hatch(-x / 2, -8, [10, 7]);
            }
            (_, 1, 1) => {
                self.cooler(-x / 2, 0, [x - 26, 13]);
                self.cooler(x / 2, 0, [26, 12]);
            }
            (_, 1, 2) => {
                self.blanket();
                self.rail(0, 15, x / 2);
                self.pack(-x / 2, -12, [8, 5]);
            }
            (_, 1, _) => {
                self.hatch(x / 2, 0, [13, 8]);
                self.pipes(-14, 1);
            }
            (_, _, 0) => {
                for b in [-20, 20] {
                    self.cooler(0, b, [40, 13]);
                }
            }
            (_, _, 1) => {
                self.hatch(0, 0, [16, 12]);
                self.rail(0, 24, 20);
                self.rail(0, -24, 20);
            }
            (_, _, 2) => {
                self.pipes(24, 3);
                self.pipes(-30, 2);
                self.pack(20, -4, [9, 7]);
                self.hatch(-22, -4, [11, 8]);
            }
            _ => {
                self.blanket();
                self.hatch(30, 30, [10, 7]);
                self.pipes(-24, 2);
            }
        }
    }
}
/// A grating: the area it is in, and where it went.
struct Vent {
    mid: IVec3,
    u: IVec3,
    w: IVec3,
    out: IVec3,
    size: [i32; 2],
    dice: u32,
    at: Grate,
}
/// The modules, how far they are moved, and which of the doors between them are open.
/// Equipment can stand in front of one, and then there is only wall.
type Key = (Vec<Part>, IVec3, Vec<(IVec3, IVec3, bool, Class)>);
/// Everything that depends on the modules alone. It is worked out once for a hull, on
/// its bare skin, so that equipment moves nothing but what it stands on, and
/// building stays quick.
pub(crate) struct Layout {
    key: Key,
    spots: Vec<crate::dress::Spot>,
    plan: Plan,
    faces: Vec<(IVec3, IVec3)>,
    filled: Vec<IVec3>,
    vents: Vec<Vent>,
    lines: Vec<Line>,
}
/// Hulls to remember: the one being built, and it with the last few modules tried.
const KEPT: usize = 6;
static LAYOUTS: Mutex<Vec<Arc<Layout>>> = Mutex::new(Vec::new());
/// `v` has all of its modules, and no equipment yet.
pub(crate) fn layout(v: &Volume, design: &Design, shift: IVec3) -> Arc<Layout> {
    // The run and what is in store make no difference to the hull.
    let parts = design.parts.iter().map(|p| Part { run: 0, stock: None, ..*p }).collect();
    let doors = design.joints().iter().map(|j| (j.tile, j.dir, j.open, j.class)).collect();
    let key = (parts, shift, doors);
    let mut kept = LAYOUTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = kept.iter().position(|l| l.key == key) {
        let l = kept.remove(i);
        kept.push(l.clone());
        return l;
    }
    drop(kept);
    let l = Arc::new(Layout::new(v, design, shift, key));
    kept = LAYOUTS.lock().unwrap_or_else(|e| e.into_inner());
    if kept.len() == KEPT {
        kept.remove(0);
    }
    kept.push(l.clone());
    l
}
/// Do something for each of `all` on several threads, with the results in order.
pub(crate) fn share<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let n = std::thread::available_parallelism().map_or(1, |n| n.get()).min(6);
    let next = AtomicUsize::new(0);
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let run = || {
            let mut own = Vec::new();
            loop {
                let i = next.fetch_add(1, Relaxed);
                let Some(t) = all.get(i) else { return own };
                own.push((i, work(t)));
            }
        };
        let all: Vec<_> = (0..n).map(|_| s.spawn(run)).collect();
        all.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    out.sort_by_key(|r| r.0);
    out.into_iter().map(|r| r.1).collect()
}
impl Layout {
    fn new(v: &Volume, design: &Design, shift: IVec3, key: Key) -> Self {
        let mut plan = Plan { blocks: HashMap::new(), taken: Vec::new() };
        let mut slim = HashMap::new();
        for (i, part) in design.parts.iter().enumerate() {
            let basis = Basis::of(part.rot);
            // Tiles kept clear for a nozzle have no hull in them.
            let tiles = part.tiles().take(part.module.enclosed().len());
            for (k, t) in tiles.enumerate() {
                let t = t + shift;
                match part.module.shape {
                    Shape::Room => {
                        plan.blocks.insert(t, Block { part: i, mouth: None });
                    }
                    Shape::Hangar => {
                        let front = part.module.enclosed()[k].z == 0;
                        let mouth = front.then(|| basis.apply(IVec3::NEG_Z));
                        plan.blocks.insert(t, Block { part: i, mouth });
                    }
                    Shape::Tube | Shape::Shaft => {
                        let own = part.module.enclosed();
                        let tile = own[k];
                        let ports = part.module.ports.iter().filter(|p| p.tile == tile).map(|p| p.dir);
                        let on = own.iter().map(|o| *o - tile).filter(|d| d.length_squared() == 1);
                        slim.insert(t, (i, ports.chain(on).map(|d| basis.apply(d)).collect()));
                    }
                    Shape::Truss => {
                        slim.insert(t, (i, Vec::new()));
                    }
                    Shape::None | Shape::Works => {}
                }
            }
        }
        let joined: HashSet<(IVec3, IVec3)> = (design.joints().iter())
            .flat_map(|j| [(j.tile + shift, j.dir), (j.tile + j.dir + shift, -j.dir)])
            .collect();
        plan.mark();
        // Tried out on a copy, which is thrown away.
        let mut v = v.draft();
        let v = &mut v;
        let spots = crate::dress::shell(design, shift);
        crate::dress::paint(v, &spots);
        // The skin over the gaps.
        let mut filled = plan.fill(v);
        filled.extend(plan.brace(v, &slim, &joined));
        plan.marks(v);
        let mut faces: Vec<(IVec3, IVec3)> = (plan.blocks.iter())
            .flat_map(|(t, b)| SIDES.map(|d| (*t, d, b.mouth)))
            .filter(|(t, d, mouth)| *mouth != Some(*d) && !plan.taken(*t + *d))
            .map(|(t, d, _)| (t, d))
            .collect();
        faces.sort_by_key(|(t, d)| (t.z, t.y, t.x, d.x, d.y, d.z));
        let seed = design.parts.iter().fold(0x811C9DC5u32, |h, p| {
            let n = p.module.id.bytes().fold(p.rot as u32, |n, b| n.wrapping_mul(31) + b as u32);
            (h ^ n).wrapping_mul(0x01000193) ^ h >> 15
        });
        let vents = gratings(v, &plan, &faces, seed);
        let lines = Grid::new(v, &faces, |t| plan.taken(t), seed).plan();
        Self { key, spots, plan, faces, filled, vents, lines }
    }
}
impl Plan {
    fn marks(&self, v: &mut Volume) {
        let plan = self;
        // Marks for equipment, without the glare.
        for &t in plan.blocks.keys() {
            for d in SIDES.iter().filter(|d| !plan.blocks.contains_key(&(t + **d))) {
                let (u, w) = sides(*d);
                for a in -20..=20 {
                    for b in -20..=20 {
                        let p = middle(t) + *d * HALF + u * a + w * b;
                        if matches!(v.get(p), 4 | 5) && v.get(p + *d) == 0 && plan.blocks[&t].mouth != Some(*d) {
                            v.set(p, MARK);
                        }
                    }
                }
            }
        }
        // A port that nothing is docked to is wall, and only its outline shows.
        for &t in plan.blocks.keys() {
            for d in SIDES {
                let mid = middle(t) + d * HALF;
                if plan.taken(t + d) || !matches!(v.get(mid), SKIN | MARK) {
                    continue;
                }
                let (u, w) = sides(d);
                for a in -26..=26 {
                    for b in -26..=26 {
                        let p = mid + u * a + w * b;
                        if matches!(v.get(p), 5 | 11) {
                            v.set(p, MARK);
                        }
                    }
                }
            }
        }
    }
}
pub(crate) fn clad(v: &mut Volume, design: &Design, shift: IVec3, layout: &Layout) {
    let plan = &layout.plan;
    crate::dress::paint(v, &layout.spots);
    for p in &layout.filled {
        if v.get(*p) == 0 {
            v.set(*p, SKIN);
        }
    }
    plan.marks(v);
    let fitted = design.gear.iter().filter_map(|g| Some((*g, design.hardpoint(g)?)));
    let gear: Vec<(IVec3, IVec3)> = (design.built().chain(fitted))
        .filter(|(g, _)| !g.inside())
        .map(|(g, h)| (middle(g.tile + shift) + h.cell, g.dir))
        .collect();
    armor(v, plan, design, shift);
    for g in &layout.vents {
        let (half, (a, b)) = g.at;
        let mut area = Area { v, mid: g.mid, u: g.u, w: g.w, out: g.out, size: g.size, dice: g.dice };
        if area.free([a - half[0] - 1, b - half[1] - 1, a + half[0] + 1, b + half[1] + 1], 3) {
            area.grating(half, (a, b));
        } else {
            // Somewhere else on the same wall, or a smaller one.
            area.grate();
        }
    }
    let mut grid = Grid::new(v, &layout.faces, |t| plan.taken(t), 0);
    grid.follow(v, &layout.lines);
    grid.branch(v, &gear);
    // Areas, the largest first, in the same order every time.
    for out in SIDES {
        let (u, w) = sides(out);
        let bare = |t: IVec3| {
            plan.blocks.get(&t).is_some_and(|b| b.mouth != Some(out)) && !plan.blocks.contains_key(&(t + out))
        };
        let mut left: Vec<IVec3> = plan.blocks.keys().copied().filter(|t| bare(*t)).collect();
        left.sort_by_key(|t| (t.z, t.y, t.x));
        for (long, high) in [(2, 2), (3, 1), (2, 1), (1, 1)] {
            for flip in [false, true] {
                let (u, w) = if flip { (w, u) } else { (u, w) };
                if flip && long == high {
                    continue;
                }
                let mut k = 0;
                while k < left.len() {
                    let t = left[k];
                    let own: Vec<IVec3> = (0..long).flat_map(|a| (0..high).map(move |b| t + u * a + w * b)).collect();
                    if !own.iter().all(|o| left.contains(o)) {
                        k += 1;
                        continue;
                    }
                    left.retain(|o| !own.contains(o));
                    let far = u * (long - 1) + w * (high - 1);
                    // Counted from the design, so it stays put while a ship grows.
                    let s = t - shift + GRID;
                    let seed = [s.x, s.y, s.z, u.x + 2 * u.y, out.x + 2 * out.y + 3 * out.z, long];
                    let dice = seed.iter().fold(0x811C9DC5u32, |h, n| (h ^ *n as u32).wrapping_mul(0x01000193) ^ h >> 15);
                    // The seam between two tiles is at the first cell of the second.
                    let mid = middle(t) + far * (TILE / 2) + out * HALF;
                    Area { v, mid, u, w, out, size: [long * 32, high * 32], dice }.finish();
                }
            }
        }
    }
}
/// Large gratings, over the seams between modules where they can.
fn gratings(v: &mut Volume, plan: &Plan, faces: &[(IVec3, IVec3)], seed: u32) -> Vec<Vent> {
    let bare: HashSet<(IVec3, IVec3)> = faces.iter().copied().collect();
    let part = |t: IVec3| plan.blocks[&t].part;
    let mut all = Vec::new();
    for &(t, out) in faces {
        let (u, w) = sides(out);
        for (u, w) in [(u, w), (w, u)] {
            for long in 2..=3 {
                let own: Vec<IVec3> = (0..long).map(|k| t + u * k).collect();
                if !own.iter().all(|o| bare.contains(&(*o, out))) {
                    continue;
                }
                let rooms: HashSet<usize> = own.iter().map(|o| part(*o)).collect();
                let salt = [t.x, t.y, t.z, u.x + 2 * u.y, out.x + 2 * out.y + 3 * out.z, long];
                let dice = salt.iter().fold(seed, |h, n| (h ^ *n as u32).wrapping_mul(0x01000193) ^ h >> 15);
                // More rooms first, then by luck.
                all.push((Reverse(rooms.len()), dice, own, u, w, out));
            }
        }
    }
    all.sort_by_key(|a| (a.0, a.1));
    let most = (faces.len() / 9).clamp(2, 7);
    let mut used: HashSet<(IVec3, IVec3)> = HashSet::new();
    let mut sides_used: HashMap<IVec3, usize> = HashMap::new();
    let mut done = Vec::new();
    for (_, dice, own, u, w, out) in all {
        let count = sides_used.entry(out).or_default();
        if done.len() == most || *count > most / 4 || own.iter().any(|o| used.contains(&(*o, out))) {
            continue;
        }
        let long = own.len() as i32;
        let mid = middle(own[0]) + u * ((long - 1) * (TILE / 2)) + out * HALF;
        let size = [long * 32, 32];
        if let Some(at) = (Area { v, mid, u, w, out, size, dice }).grate() {
            used.extend(own.iter().map(|o| (*o, out)));
            *count += 1;
            done.push(Vent { mid, u, w, out, size, dice, at });
        }
    }
    done
}
/// Slabs of armor that lie side by side become one, over the seam between them,
/// around the edges of the hull and into its corners.
fn armor(v: &mut Volume, plan: &Plan, design: &Design, shift: IVec3) {
    let fitted = design.gear.iter().copied().chain(design.built().map(|g| g.0));
    let on: HashSet<(IVec3, IVec3)> = (fitted)
        .filter(|g| g.module.id == "ARMOR" && !g.inside())
        .map(|g| (g.tile + shift, g.dir))
        .collect();
    for &(t, out) in &on {
        let (u, w) = sides(out);
        // Which way it goes on, and how far: level, over an edge, or up a wall.
        let level = |d: IVec3| on.contains(&(t + d, out));
        let over = |d: IVec3| on.contains(&(t, d));
        let up = |d: IVec3| on.contains(&(t + d + out, -d));
        let reach = |d: IVec3| {
            let ahead = d.element_sum() > 0;
            if level(d) {
                if ahead { 31 } else { 32 }
            } else if over(d) {
                HALF + THICK
            } else if up(d) {
                64 - HALF
            } else {
                0
            }
        };
        let [a1, a0, b1, b0] = [u, -u, w, -w].map(reach);
        // Only cut where it goes over an edge.
        let open = |d: IVec3| d != out && (plan.taken(t + d) || !over(d));
        let outer = |q: IVec3| Plan::outside(q, open);
        for a in -a0.max(PLAIN)..=a1.max(PLAIN) {
            for b in -b0.max(PLAIN)..=b1.max(PLAIN) {
                let (d, e) = (u * a.signum(), w * b.signum());
                let far = |n: i32, ahead: i32, back: i32| n > ahead || -n > back;
                // The foot of a slab is wider than its top.
                let foot = |n: i32| n.abs() <= PLAIN + 2;
                let (past, beyond) = (far(a, a1, a0) && a.abs() > PLAIN, far(b, b1, b0) && b.abs() > PLAIN);
                if past && !foot(a) || beyond && !foot(b) {
                    continue;
                }
                let (wide, high) = (a.abs() > PLAIN && !past, b.abs() > PLAIN && !beyond);
                let corner = wide && high;
                if !wide && !high {
                    continue;
                }
                let low = past || beyond;
                // Where four meet, all four are needed.
                if corner && (level(d) && level(e) && !level(d + e) || level(d) && over(e) && !on.contains(&(t + d, e)) || level(e) && over(d) && !on.contains(&(t + e, d))) {
                    continue;
                }
                for h in 1..=THICK {
                    let q = u * a + w * b + out * (HALF + h);
                    let f = outer(q);
                    let p = middle(t) + q;
                    if f > 0 && f <= THICK - low as i32 && v.get(p) == 0 {
                        v.set(p, if f == THICK { 1 } else { 2 });
                    }
                }
            }
        }
    }
}
/// How thick a slab of armor is, and how far its top goes from the middle.
const THICK: i32 = 6;
const PLAIN: i32 = 22;
/// The two ways along a face.
pub(crate) fn sides(out: IVec3) -> (IVec3, IVec3) {
    match out.abs() {
        IVec3::X => (IVec3::Z, IVec3::Y),
        IVec3::Y => (IVec3::Z, IVec3::X),
        _ => (IVec3::X, IVec3::Y),
    }
}
