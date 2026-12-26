//! Split face-connected components after subtractive edits. The bridge owns the
//! parent reference frame. Debris is packed once and transformed in world space.
use crate::{brick_origin, flight::Flight, index, Volume, CELLS};
use glam::{IVec3, Quat, Vec3};
pub const LIMIT: usize = 32;
pub const BUDGET: usize = 64 * 1024 * 1024;
pub struct Body {
    pub pos: Vec3,
    pub velocity: Vec3,
    pub rotation: Quat,
    pub spin: Vec3,
    pub origin: IVec3,
    pub size: IVec3,
    pub offset: usize,
}
impl Body {
    pub fn relative(&self, f: &Flight) -> (Vec3, Quat) {
        (
            f.pivot + f.attitude.inverse() * (self.pos - f.pos) * 20.,
            f.attitude.inverse() * self.rotation,
        )
    }
}
#[derive(Default)]
pub struct Debris {
    pub bodies: Vec<Body>,
    pub packed: Vec<u8>,
    pub dirty: bool,
}
impl Debris {
    pub fn step(&mut self, dt: f32) {
        for b in &mut self.bodies {
            b.pos += b.velocity * dt;
            b.rotation = (Quat::from_scaled_axis(b.spin * dt) * b.rotation).normalize();
        }
    }
    // A fresh gasket can snap a nearby fragment back to its original mount.
    // Reuse surviving material only, leaving all cut paths absent.
    pub fn tack(&mut self, v: &mut Volume, f: &Flight, foam: &[IVec3]) {
        self.bodies.retain(|b| {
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
    pub fn split(&mut self, v: &mut Volume, f: &Flight, anchor: IVec3) {
        let mut seen = vec![false; v.cells.len()];
        let mut groups = Vec::new();
        for (b, count) in v.counts.iter().enumerate() {
            if *count == 0 {
                continue;
            }
            let origin = brick_origin(b);
            for k in 0..CELLS {
                let idx = b * CELLS + k;
                if seen[idx] || v.cells[idx] == 0 {
                    continue;
                }
                let start =
                    origin + IVec3::new((k % 8) as i32, (k / 8 % 8) as i32, (k / 64) as i32);
                let mut group = vec![start];
                seen[idx] = true;
                let mut i = 0;
                while i < group.len() {
                    let p = group[i];
                    i += 1;
                    for d in [
                        IVec3::X,
                        IVec3::Y,
                        IVec3::Z,
                        -IVec3::X,
                        -IVec3::Y,
                        -IVec3::Z,
                    ] {
                        let q = p + d;
                        if !crate::inside(q) {
                            continue;
                        }
                        let j = index(q);
                        if !seen[j] && v.cells[j] != 0 {
                            seen[j] = true;
                            group.push(q)
                        }
                    }
                }
                groups.push(group);
            }
        }
        groups.sort_by_key(|g| std::cmp::Reverse(g.len()));
        let root = groups.iter().position(|g| g.contains(&anchor)).unwrap_or(0);
        if groups.len() < 2 {
            return;
        }
        groups.swap_remove(root);
        groups.sort_by_key(|g| std::cmp::Reverse(g.len()));
        for g in groups {
            let (lo, hi) = g
                .iter()
                .fold((g[0], g[0]), |(a, b), &p| (a.min(p), b.max(p)));
            let size = hi - lo + 1;
            let bytes = (size.x * size.y * size.z) as usize;
            let offset = self.packed.len();
            if g.len() >= 32 && self.bodies.len() < LIMIT && offset + bytes <= BUDGET {
                self.packed.resize(offset + bytes.next_multiple_of(4), 0);
                for &p in &g {
                    let a = p - lo;
                    self.packed[offset + (a.x + size.x * (a.y + a.z * size.y)) as usize] = v.get(p);
                }
                let arm = f.attitude * ((lo.as_vec3() + size.as_vec3() * 0.5 - f.pivot) * 0.05);
                let kick = arm.normalize_or_zero() * (0.24 + 3. / (g.len() as f32).sqrt());
                self.bodies.push(Body {
                    origin: lo,
                    pos: f.pos + arm,
                    rotation: f.attitude,
                    velocity: f.velocity + f.omega.cross(arm) + kick,
                    spin: f.omega + Vec3::new(0.024, -0.036, 0.018),
                    size,
                    offset,
                });
                self.dirty = true;
            }
            for p in g {
                v.set(p, 0)
            }
        }
    }
}
