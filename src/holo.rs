//! The model of another ship on the sensor station, made from the hull it has right now.
//! It is only a picture: nothing in the game depends on what is kept here.
use crate::radar::{Picture, TALL, WIDE};
use glam::{IVec3, Vec2, Vec3};
use nominal::{sensors::Model, Volume, DIM};
use std::cell::RefCell;
/// Cells along the side of one block of the model, and blocks along a tile.
const BLOCK: i32 = 4;
const TILE: f32 = 64. / BLOCK as f32;
/// Cells that make a block solid. Less than that is a pipe or a wire.
const SOLID: u32 = 6;
const FULL: u8 = 1;
/// There was something here when the ship was built.
const LOST: u8 = 2;
/// Which of the eight blocks of a brick are solid.
fn solid(cells: &[u8]) -> [bool; 8] {
    std::array::from_fn(|k| {
        let mut full = 0;
        for z in 0..4 {
            for y in 0..4 {
                let row = (k & 1) * 4 + 8 * ((k >> 1 & 1) * 4 + y + 8 * ((k >> 2) * 4 + z));
                full += cells[row..row + 4].iter().filter(|m| **m != 0).count() as u32;
            }
        }
        full >= SOLID
    })
}
/// The place of each of them.
fn places(b: usize) -> [usize; 8] {
    let low = nominal::brick_origin(b) / BLOCK;
    std::array::from_fn(|k| slot(low + IVec3::new(k as i32 & 1, k as i32 >> 1 & 1, k as i32 >> 2)))
}
struct Face {
    at: [i16; 3],
    /// Next to where something was shot away.
    hot: bool,
}
#[derive(Default)]
struct Shell {
    /// Which hull this is of, and what each of its bricks had in it.
    id: u32,
    counts: Vec<u32>,
    blocks: Vec<u8>,
    /// What can be seen of it, by the way it faces: -x, +x, -y, +y, -z, +z.
    faces: [Vec<Face>; 6],
    version: u32,
    /// The last picture, and what it was made for.
    made: Option<[u32; 13]>,
    out: Vec<u32>,
    deep: Vec<f32>,
    flat: Vec<u16>,
}
thread_local!(static SHELL: RefCell<Shell> = RefCell::default());
fn size() -> IVec3 {
    DIM / BLOCK
}
fn slot(c: IVec3) -> usize {
    let n = size();
    (c.x + n.x * (c.y + n.y * c.z)) as usize
}
impl Shell {
    fn update(&mut self, v: &Volume, new: &[u8]) {
        let fresh = self.id != v.id || self.counts.is_empty();
        if !fresh && self.counts == v.counts {
            return;
        }
        if fresh {
            self.id = v.id;
            self.counts = vec![0; v.counts.len()];
            self.blocks = vec![0; size().element_product() as usize];
            // What is missing already, around what is left.
            let all = (0..v.counts.len()).filter(|b| v.counts[*b] > 0).map(nominal::brick_origin);
            let ends = all.fold((IVec3::MAX, IVec3::MIN), |(a, b), c| (a.min(c), b.max(c)));
            for b in 0..v.counts.len() {
                let c = nominal::brick_origin(b);
                let Some(cells) = new.get(b * 512..b * 512 + 512) else { break };
                if c.cmpge(ends.0).all() && c.cmple(ends.1).all() {
                    for (at, _) in places(b).into_iter().zip(solid(cells)).filter(|p| p.1) {
                        self.blocks[at] = LOST;
                    }
                }
            }
        }
        for (b, n) in v.counts.iter().enumerate() {
            if *n == self.counts[b] {
                continue;
            }
            let cells = &v.cells[b * 512..][..512];
            for (at, full) in places(b).into_iter().zip(solid(cells)) {
                let old = self.blocks[at];
                self.blocks[at] = match full {
                    true => FULL,
                    false if old != 0 => LOST,
                    false => 0,
                };
            }
        }
        self.counts.copy_from_slice(&v.counts);
        self.version += 1;
        let n = size();
        let far = [1, n.x as isize, (n.x * n.y) as isize];
        self.faces.iter_mut().for_each(Vec::clear);
        for (i, _) in self.blocks.iter().enumerate().filter(|b| *b.1 == FULL) {
            let c = [i as i32 % n.x, i as i32 / n.x % n.y, i as i32 / (n.x * n.y)];
            for d in 0..6 {
                let (k, up) = (d / 2, d % 2 == 1);
                let edge = if up { c[k] + 1 == n[k] } else { c[k] == 0 };
                let step = if up { far[k] } else { -far[k] };
                let next = if edge { 0 } else { self.blocks[(i as isize + step) as usize] };
                if next != FULL {
                    self.faces[d].push(Face { at: c.map(|c| c as i16), hot: next == LOST });
                }
            }
        }
    }
    /// Everything up to `end`, in blocks along the ship.
    fn trace(&mut self, m: &Model, end: f32) {
        self.out.clear();
        self.out.resize(WIDE * TALL / 8, 0);
        self.deep.clear();
        self.deep.resize(WIDE * TALL, f32::NEG_INFINITY);
        self.flat.clear();
        self.flat.resize(WIDE * TALL, 0);
        let place = |p: Vec3| {
            let (at, near) = m.place(p / TILE);
            (at * 3., near)
        };
        let (zero, deep) = place(Vec3::ZERO);
        let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|a| {
            let (at, near) = place(a);
            (at - zero, near - deep)
        });
        for d in 0..6 {
            let (k, up) = (d / 2, d % 2 == 1);
            // Only the sides toward the viewer.
            if (axes[k].1 > 0.) != up || axes[k].1.abs() < 1e-6 {
                continue;
            }
            let (a, b) = (axes[(k + 1) % 3], axes[(k + 2) % 3]);
            let area = a.0.perp_dot(b.0);
            if area.abs() < 1e-3 {
                continue;
            }
            for f in &self.faces[d] {
                let mut c = Vec3::new(f.at[0] as f32, f.at[1] as f32, f.at[2] as f32);
                if c.z >= end {
                    continue;
                }
                let plane = f.at[k] as u16 + up as u16;
                c[k] += up as u8 as f32;
                let o = zero + axes[0].0 * c.x + axes[1].0 * c.y + axes[2].0 * c.z;
                let near = deep + axes[0].1 * c.x + axes[1].1 * c.y + axes[2].1 * c.z;
                let lo = o + a.0.min(Vec2::ZERO) + b.0.min(Vec2::ZERO);
                let hi = o + a.0.max(Vec2::ZERO) + b.0.max(Vec2::ZERO);
                let lo = lo.ceil().max(Vec2::ZERO);
                let hi = hi.floor().min(Vec2::new(WIDE as f32, TALL as f32) - 1.);
                if lo.x > hi.x || lo.y > hi.y {
                    continue;
                }
                // Which side it is, how far out, and what is special about it.
                let line = end.is_finite() && c.z >= end - 1.5;
                let code = 1 + plane + 160 * k as u16 + 512 * f.hot as u16 + 1024 * line as u16;
                for y in lo.y as usize..=hi.y as usize {
                    for x in lo.x as usize..=hi.x as usize {
                        let q = Vec2::new(x as f32, y as f32) - o;
                        let (s, t) = (q.perp_dot(b.0) / area, a.0.perp_dot(q) / area);
                        if !(-0.01..=1.01).contains(&s) || !(-0.01..=1.01).contains(&t) {
                            continue;
                        }
                        let (i, near) = (y * WIDE + x, near + a.1 * s + b.1 * t);
                        if near > self.deep[i] {
                            (self.deep[i], self.flat[i]) = (near, code);
                        }
                    }
                }
            }
        }
        for y in 1..TALL {
            for x in 1..WIDE {
                let i = y * WIDE + x;
                let own = self.flat[i];
                let (left, over) = (self.flat[i - 1], self.flat[i - WIDE]);
                if own | left | over == 0 {
                    continue;
                }
                let side = |c: u16| ((c & 511).wrapping_sub(1)) / 160;
                let mut light = match (own, side(own)) {
                    (0, _) => 0,
                    (_, 1) => 3,
                    (_, 0) => 2,
                    _ => 1,
                };
                for next in [left, over] {
                    let edge = match own & 511 != next & 511 {
                        false => 0,
                        true if own == 0 || next == 0 => 6,
                        true if side(own) != side(next) => 4,
                        true => 3,
                    };
                    light = light.max(edge);
                }
                let any = own | left | over;
                if any & 1024 != 0 {
                    light = 7;
                }
                let hot = own & 512 != 0;
                if hot {
                    light = light.max(6);
                }
                self.out[i / 8] |= (light | (hot as u32) << 3) << (i % 8 * 4);
            }
        }
    }
}
/// Draw a hull as far as it has been scanned, `end` being in its cells.
pub fn draw(p: &mut Picture, v: &Volume, new: &[u8], m: &Model, end: f32) {
    SHELL.with_borrow_mut(|s| {
        s.update(v, new);
        let end = (end / BLOCK as f32).floor();
        let key = {
            let all = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z].map(|a| m.place(a));
            let mut key = [0; 13];
            for (k, (at, _)) in all.iter().enumerate() {
                (key[2 * k], key[2 * k + 1]) = (at.x.to_bits(), at.y.to_bits());
            }
            (key[8], key[9], key[10]) = (s.version, end.to_bits(), v.id);
            key
        };
        if s.made != Some(key) {
            s.trace(m, end);
            s.made = Some(key);
        }
        p.0[..s.out.len()].copy_from_slice(&s.out);
    });
}
