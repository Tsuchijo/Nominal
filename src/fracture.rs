//! Split face-connected components after subtractive edits. The bridge owns the
//! parent reference frame. Debris is packed once and transformed in world space.
use crate::{brick_origin, flight::Flight, Volume, BRICKS, CELLS, DIM};
use glam::{IVec3, Quat, Vec3};
use std::collections::HashMap;
pub const LIMIT: usize = 32;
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
}
impl Body {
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
    pub dirty: bool,
}
impl Default for Debris {
    /// The atlas begins with the torpedo and the suit, which the renderer draws
    /// as bodies.
    fn default() -> Self {
        Self {
            bodies: Vec::new(),
            packed: [crate::torpedo::model(), crate::suit::figure()].concat(),
            dirty: true,
        }
    }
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
            let small = (0..self.bodies.len()).min_by_key(|i| self.bodies[*i].cells);
            let Some(i) = small.filter(|i| self.bodies[*i].cells < cells) else {
                return false;
            };
            let b = self.bodies.remove(i);
            let n = bytes(b.size);
            self.packed.drain(b.offset..b.offset + n);
            for later in self.bodies.iter_mut().filter(|l| l.offset > b.offset) {
                later.offset -= n;
            }
        }
        true
    }
    pub fn step(&mut self, dt: f32) {
        for b in &mut self.bodies {
            b.pos += b.velocity * dt;
            b.rotation = (Quat::from_scaled_axis(b.spin * dt) * b.rotation).normalize();
        }
    }
    // A fresh gasket can snap a nearby fragment back to its original mount.
    // Reuse surviving material only, leaving all cut paths absent.
    pub fn tack(&mut self, v: &mut Volume, f: &Flight, foam: &[IVec3], owner: usize) {
        self.bodies.retain(|b| {
            if b.owner != owner {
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
        self.bodies.iter().any(|b| {
            let (center, q) = b.relative(f);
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
    pub fn split(&mut self, v: &mut Volume, f: &Flight, anchor: IVec3, owner: usize) {
        let groups = loose(v, anchor);
        for g in groups {
            let (lo, hi) = g
                .iter()
                .fold((g[0], g[0]), |(a, b), &p| (a.min(p), b.max(p)));
            let size = hi - lo + 1;
            let need = bytes(size);
            if g.len() >= 32 && self.make_room(g.len(), need) {
                let offset = self.packed.len();
                self.packed.resize(offset + need, 0);
                for &p in &g {
                    let a = p - lo;
                    self.packed[offset + (a.x + size.x * (a.y + a.z * size.y)) as usize] = v.get(p);
                }
                let arm = f.attitude * ((lo.as_vec3() + size.as_vec3() * 0.5 - f.pivot) * 0.05);
                let kick = arm.normalize_or_zero() * (0.24 + 3. / (g.len() as f32).sqrt());
                self.bodies.push(Body {
                    id: crate::track::serial(),
                    origin: lo,
                    pos: f.pos + arm,
                    rotation: f.attitude,
                    velocity: f.velocity + f.omega.cross(arm) + kick,
                    spin: f.omega + Vec3::new(0.024, -0.036, 0.018),
                    size,
                    offset,
                    cells: g.len(),
                    owner,
                });
                self.dirty = true;
            }
            for p in g {
                v.set(p, 0)
            }
        }
    }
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
