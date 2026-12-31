//! What is built around a station: towers, trusses, pipes, tanks and cranes of blocks
//! 40 cm wide, eight times as large as the cells of a ship. A design picks one with a
//! line such as "!WORKS gate".
//!
//! It is a Volume of its own, in the middle of which the station lies. Nothing can damage
//! it, so everybody makes the same one and it is never sent or saved.
//!
//! There is no weight out here, so nothing may look as if there were: no legs, cranes,
//! stairs or railings, and no top or bottom. Loads are held by spars, rings and clamps.
//!
//! To add one, write a function that builds it on a Site and give it a name in KINDS. It can
//! have a ring that turns around the z axis through the middle, which is a Volume of its
//! own. Only something round and closer to the axis can go through a ring.
use crate::{parts::Design, Volume, DIM};
use glam::{IVec3, Vec3};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
/// Cells of a ship along each side of a block.
pub const BLOCK: f32 = 8.;
/// What blocks are made of. main.wgsl has the same list.
pub mod m {
    pub const SKIN: u8 = 1;
    pub const PLATE: u8 = 2;
    pub const STEEL: u8 = 3;
    pub const YELLOW: u8 = 4;
    pub const BLUE: u8 = 5;
    pub const GREEN: u8 = 6;
    pub const RED: u8 = 7;
    pub const WHITE: u8 = 8;
    pub const SLATS: u8 = 9;
    pub const GREY: u8 = 11;
    pub const WINDOW: u8 = 12;
    pub const LAMP: u8 = 13;
    pub const DARK: u8 = 14;
    pub const BEACON: u8 = 16;
    pub const PIPE: u8 = 17;
    pub const CELLS: u8 = 18;
}
use m::*;
type Build = fn(&mut Site);
/// Its name in files, what stands still, and what turns around the z axis through the
/// middle, if anything does. Nothing that stands still may be where the other sweeps by.
pub const KINDS: [(&str, Build, Option<Build>); 4] =
    [("gate", gate, Some(gate_ring)), ("harbour", harbour, None), ("outpost", outpost, None), ("depot", depot, None)];
/// How fast a ring turns, in radians a second. 80 m out that makes a third of a g.
const TURN: f32 = 0.2;
/// How far it has turned by now. Everybody has the same clock, so nothing is sent.
pub fn turned(timer: f32) -> f32 {
    timer * TURN % std::f32::consts::TAU
}
/// The blocks around a station.
pub struct Works {
    pub still: Volume,
    pub ring: Option<Volume>,
    /// The ring of a wormhole, in blocks and at a place of its own. See wormhole.rs.
    pub hole: Option<&'static Volume>,
}
impl Works {
    /// A place in cells of the station, in blocks of the ring as it is turned now.
    fn on_ring(p: Vec3, timer: f32) -> Vec3 {
        let (s, c) = (crate::maths::sin(turned(timer)), crate::maths::cos(turned(timer)));
        let mid = DIM.as_vec3() * 0.5;
        let d = block(p) - mid;
        Vec3::new(c * d.x + s * d.y, c * d.y - s * d.x, d.z) + mid
    }
    /// Whether there is anything within `r` cells of a place in cells of the station.
    pub fn solid_at(&self, p: Vec3, r: f32, timer: f32) -> bool {
        if let Some(v) = self.hole {
            let q = crate::wormhole::blocks(p);
            let r = r / crate::wormhole::block();
            if crate::wormhole::near(q, r) && near(v, q, r * BLOCK) {
                return true;
            }
        }
        near(&self.still, block(p), r) || self.ring.as_ref().is_some_and(|v| near(v, Self::on_ring(p, timer), r))
    }
    /// Whether a place in cells of the station is in a block.
    pub fn filled(&self, p: Vec3, timer: f32) -> bool {
        let at = |v: &Volume, q: Vec3| v.get(q.floor().as_ivec3()) != 0;
        let hole = |v: &Volume| {
            let q = crate::wormhole::blocks(p);
            crate::wormhole::near(q, 1.) && at(v, q)
        };
        self.hole.is_some_and(hole) || at(&self.still, block(p)) || self.ring.as_ref().is_some_and(|v| at(v, Self::on_ring(p, timer)))
    }
}
/// The number of one by its name in files, from 1. 0 is none.
pub fn find(id: &str) -> Option<u8> {
    KINDS.iter().position(|k| k.0 == id).map(|k| k as u8 + 1)
}
/// The blocks around a design, if it has any. The last few are kept.
pub fn of(design: &Design) -> Option<Arc<Works>> {
    static BUILT: Mutex<VecDeque<(u64, Arc<Works>)>> = Mutex::new(VecDeque::new());
    let kind = (design.works as usize).checked_sub(1)?;
    // They make way for the modules, and nothing else about the design counts.
    let key = design.parts.iter().fold(kind as u64, |h, p| {
        [p.module.size.element_product(), p.at.x, p.at.y, p.at.z, p.rot as i32]
            .iter()
            .fold(h, |h, n| (h ^ *n as u32 as u64).wrapping_mul(0x100000001B3).rotate_left(17))
    });
    let find = || BUILT.lock().unwrap().iter().find(|b| b.0 == key).map(|b| b.1.clone());
    if let Some(v) = find() {
        return Some(v);
    }
    let make = |build: Build| {
        let mut s = Site::new(design);
        build(&mut s);
        s.finish()
    };
    let v = Arc::new(Works { still: make(KINDS[kind].1), ring: KINDS[kind].2.map(make), hole: (kind == 0).then(hole) });
    let mut all = BUILT.lock().unwrap();
    all.push_front((key, v.clone()));
    all.truncate(4);
    Some(v)
}
/// Whether this kind has a wormhole.
pub fn warps(works: u8) -> bool {
    works == 1
}
/// The ring of the wormhole. All of them are alike.
fn hole() -> &'static Volume {
    static BUILT: std::sync::OnceLock<Volume> = std::sync::OnceLock::new();
    BUILT.get_or_init(|| {
        let mut s = Site::new(&Design::default());
        hole_ring(&mut s);
        s.finish()
    })
}
/// A round building with nothing in the middle but the horns that hold the wormhole open.
/// Every size is a share of what there is room for.
fn hole_ring(s: &mut Site) {
    use crate::wormhole::{half, RIM};
    let h = half();
    let (r, w) = ((RIM.0 * h) as i32 as f32, (RIM.1 * h) as i32);
    s.ring([0, 0, 0], r, w, 72);
    let at = |a: f32, r: f32, z: f32| Vec3::new(a.cos() * r, a.sin() * r, z);
    let tau = std::f32::consts::TAU;
    let wide = w as f32;
    // A heavy hoop on either side, tied to the other one.
    for k in [-1, 1] {
        let (a, b) = (k * (w + 9), k * (w + 13));
        s.drum((a.min(b), a.max(b)), r - wide * 0.55, r + wide * 0.45, PLATE);
        s.drum((a.min(b) + 1, a.max(b) - 1), r + wide * 0.45, r + wide * 0.62, YELLOW);
    }
    for k in 0..36 {
        let a = (k as f32 + 0.5) / 36. * tau;
        for q in [r - wide * 0.4, r + wide * 0.3] {
            s.line(at(a, q, -wide - 9.), at(a, q, wide + 9.), 1, STEEL);
        }
        // Panels that give off heat, all around the outside.
        for j in 0..3 {
            let b = a + (j as f32 - 1.) * 0.028;
            for z in -12i32..=12 {
                s.line(at(b, r + wide + 1., z as f32), at(b, h - 6., z as f32), 0, if z.abs() == 12 { RED } else { GREY });
            }
        }
    }
    // The horns, from the building toward the wormhole. Every third is a large one.
    for k in 0..36 {
        let a = k as f32 / 36. * tau;
        let big = k % 3 == 0;
        let (from, tip) = (r - wide + 2., if big { r - wide - 13. } else { r - wide - 6. });
        let thick = if big { 5 } else { 2 };
        s.line(at(a, from + 4., 0.), at(a, from - 3., 0.), thick + 2, PLATE);
        s.line(at(a, from - 3., 0.), at(a, tip + 3., 0.), thick, WHITE);
        s.line(at(a, tip + 3., 0.), at(a, tip, 0.), thick - 1, BEACON);
        for z in [-1., 1.] {
            s.line(at(a, from, z * (wide - 2.)), at(a, tip + 5., z * thick as f32), 1, if big { YELLOW } else { STEEL });
        }
        if big {
            s.line(at(a - 0.05, r, -wide - 3.), at(a + 0.05, r, -wide - 3.), 5, WHITE);
            s.line(at(a - 0.05, r, wide + 3.), at(a + 0.05, r, wide + 3.), 5, SKIN);
            let p = at(a, r - wide * 0.8, wide + 16.).round().as_ivec3();
            s.lamp(p.into(), 14);
            s.lamp([p.x, p.y, -p.z], 14);
        }
    }
    // Power goes around in pipes, on the side that ships come from.
    for (q, m) in [(r + 6., BLUE), (r + 2., BLUE), (r - 4., GREEN), (r - 7., PIPE)] {
        for k in 0..720 {
            let (a, b) = (k as f32 / 720. * tau, (k + 1) as f32 / 720. * tau);
            s.line(at(a, q, wide + 3.), at(b, q, wide + 3.), 1, m);
        }
    }
    // Four houses for those who run it, with a mast each.
    for (x, y) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
        let q = (r * std::f32::consts::FRAC_1_SQRT_2) as i32;
        let (cx, cy) = (x * q, y * q);
        s.mass([cx - 17, cy - 17, w + 14], [cx + 17, cy + 17, w + 36], 12, 11, SKIN);
        s.mass([cx - 13, cy - 13, -w - 34], [cx + 13, cy + 13, -w - 14], 11, 10, PLATE);
        s.mast([cx, cy, w + 37], [cx, cy, w + 74], 6.);
    }
}
/// From cells of the station to blocks.
pub fn block(p: Vec3) -> Vec3 {
    let mid = DIM.as_vec3() * 0.5;
    (p - mid) / BLOCK + mid
}
fn near(v: &Volume, q: Vec3, r: f32) -> bool {
    let r = r / BLOCK;
    v.any((q - r).floor().as_ivec3(), (q + r).floor().as_ivec3()) && v.solid_at(q, r)
}
type P = [i32; 3];
/// Where one is built. Places are in blocks from the middle: +x is starboard, +y up and
/// -z ahead.
pub struct Site {
    v: Volume,
    /// Tiles that the station itself takes up.
    taken: Vec<IVec3>,
    /// Boxes to keep clear, for ships.
    clear: Vec<(P, P)>,
    lamps: Vec<(IVec3, i32)>,
    seed: u32,
}
const X: usize = 0;
const Y: usize = 1;
const Z: usize = 2;
fn v3(p: P) -> Vec3 {
    IVec3::from(p).as_vec3()
}
impl Site {
    fn new(design: &Design) -> Self {
        let shift = design.offset();
        let mut taken: Vec<IVec3> = design.parts.iter().flat_map(|p| p.tiles().collect::<Vec<_>>()).collect();
        taken.iter_mut().for_each(|t| *t += shift);
        Self { v: Volume::empty(), taken, clear: Vec::new(), lamps: Vec::new(), seed: 7 }
    }
    fn roll(&mut self, n: i32) -> i32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.seed >> 12) as i32) % n.max(1)
    }
    fn keep_clear(&mut self, lo: P, hi: P) {
        self.clear.push((lo, hi));
    }
    fn free(&self, p: IVec3) -> bool {
        let within = |(lo, hi): &(P, P)| p.cmpge(IVec3::from(*lo)).all() && p.cmple(IVec3::from(*hi)).all();
        if self.clear.iter().any(within) {
            return false;
        }
        // Tiles are eight blocks wide. A little room is left around them for what the
        // station has outside.
        let q = p + IVec3::new(28, 28, 32);
        !self.taken.iter().any(|t| {
            let lo = *t * 8;
            q.cmpge(lo - 1).all() && q.cmple(lo + 8).all()
        })
    }
    fn dot(&mut self, p: IVec3, m: u8) {
        let q = p + DIM / 2;
        if self.free(p) {
            self.v.set(q, m);
        }
    }
    fn is(&self, p: IVec3) -> bool {
        let q = p + DIM / 2;
        crate::inside(q) && self.v.get(q) != 0
    }
    fn rect(&mut self, lo: P, hi: P, m: u8) {
        for z in lo[2]..=hi[2] {
            for y in lo[1]..=hi[1] {
                for x in lo[0]..=hi[0] {
                    self.dot(IVec3::new(x, y, z), m);
                }
            }
        }
    }
    fn lamp(&mut self, p: P, r: i32) {
        self.dot(p.into(), LAMP);
        self.lamps.push((p.into(), r));
    }
    /// Blocks along a line, `r` around it.
    fn line(&mut self, a: Vec3, b: Vec3, r: i32, m: u8) {
        let n = (b - a).abs().max_element().ceil().max(1.);
        for k in 0..=n as i32 {
            let p = a.lerp(b, k as f32 / n).round().as_ivec3();
            if r == 0 {
                self.dot(p, m);
                continue;
            }
            for d in crate::ship::cells((IVec3::splat(-r), IVec3::splat(r))) {
                self.dot(p + d, m);
            }
        }
    }
    /// A lattice boom from one place to another: four beams, `w` apart and `w2` at the
    /// far end, with struts between them.
    fn boom(&mut self, a: P, b: P, w: f32, w2: f32, r: i32, m: u8, braces: u8) {
        let (a, b) = (v3(a), v3(b));
        let way = (b - a).normalize();
        let side = way.cross(if way.y.abs() > 0.9 { Vec3::Z } else { Vec3::Y }).normalize();
        let up = side.cross(way);
        let corner = |t: f32, k: usize| {
            let h = (w + (w2 - w) * t) * 0.5;
            let s = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)][k % 4];
            a.lerp(b, t) + side * s.0 * h + up * s.1 * h
        };
        let long = (b - a).length();
        let n = (long / ((w + w2) * 0.5 + 1.)).round().max(1.) as i32;
        for k in 0..n {
            let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
            for j in 0..4 {
                self.line(corner(t0, j), corner(t0, j + 1), 0, m);
                match (k + j as i32) % 2 {
                    0 => self.line(corner(t0, j), corner(t1, j + 1), 0, braces),
                    _ => self.line(corner(t0, j + 1), corner(t1, j), 0, braces),
                }
            }
        }
        for j in 0..4 {
            self.line(corner(1., j), corner(1., j + 1), 0, m);
            self.line(corner(0., j), corner(1., j), r, m);
        }
    }
    /// A round pipe through some places, along one axis at a time.
    fn pipe(&mut self, path: &[P], r: f32, m: u8) {
        for w in path.windows(2) {
            let (a, b) = (IVec3::from(w[0]), IVec3::from(w[1]));
            let d = b - a;
            let k = (0..3).max_by_key(|k| d[*k].abs()).unwrap();
            let long = d[k].abs();
            let n = r.ceil() as i32;
            for t in 0..=long {
                let p = a + d * t / long.max(1);
                // Flanges, every so often.
                let ring = t % 18 == 9 && r >= 1.;
                let wide = if ring { r + 0.8 } else { r };
                for i in -n - 1..=n + 1 {
                    for j in -n - 1..=n + 1 {
                        if ((i * i + j * j) as f32) <= wide * wide + 0.3 {
                            let mut q = p;
                            q[(k + 1) % 3] += i;
                            q[(k + 2) % 3] += j;
                            self.dot(q, if ring { STEEL } else { m });
                        }
                    }
                }
            }
            // An elbow.
            for d in crate::ship::cells((IVec3::splat(-n), IVec3::splat(n))) {
                if d.as_vec3().length() <= r + 0.3 {
                    self.dot(b + d, m);
                }
            }
        }
    }
    /// Pipes side by side, `apart` from each other along one axis.
    fn bundle(&mut self, path: &[P], along: usize, pipes: &[(f32, u8)]) {
        let mut at = 0.;
        for (r, m) in pipes {
            at += r + 0.5;
            let moved: Vec<P> = path
                .iter()
                .map(|p| {
                    let mut p = *p;
                    p[along] += at as i32;
                    p
                })
                .collect();
            self.pipe(&moved, *r, *m);
            at += r + 1.5;
        }
    }
    /// A round tank along an axis, held by straps.
    fn tank(&mut self, at: P, along: usize, r: i32, long: i32, m: u8) {
        let c = IVec3::from(at);
        let (u, w) = ((along + 1) % 3, (along + 2) % 3);
        for t in -r / 2..=long + r / 2 {
            // Both ends are round.
            let over = (-t).max(t - long).max(0) as f32 * 2.;
            let wide = ((r * r) as f32 - over * over).max(0.).sqrt();
            let strap = t % 16 == 8 && over == 0.;
            let n = r + 1;
            for a in -n..=n {
                for b in -n..=n {
                    let d = ((a * a + b * b) as f32).sqrt();
                    if d <= wide + if strap { 1.2 } else { 0. } {
                        let mut p = c;
                        p[along] += t;
                        p[u] += a;
                        p[w] += b;
                        let line = a == 0 && b < 0 && d > wide - 1.;
                        self.dot(p, if strap { STEEL } else if line { YELLOW } else { m });
                    }
                }
            }
        }
        for t in [2, long - 2] {
            let mut p = c;
            p[along] += t;
            p[w] -= r + 1;
            self.lamp(p.into(), 10);
        }
    }
    fn ball(&mut self, at: P, r: i32, m: u8) {
        let c = IVec3::from(at);
        for d in crate::ship::cells((IVec3::splat(-r), IVec3::splat(r))) {
            let l = d.as_vec3().length();
            if l <= r as f32 {
                self.dot(c + d, if d.y == 0 || d.y.abs() == r / 2 { STEEL } else { m });
            } else if (d.y == 0 || d.x == 0) && l <= r as f32 + 1.3 {
                self.dot(c + d, STEEL);
            }
        }
    }
    /// A round tube to float through from one place to another, with windows.
    fn tube(&mut self, a: P, b: P) {
        let along = (0..3).max_by_key(|k| (a[*k] - b[*k]).abs()).unwrap();
        let (u, w) = ((along + 1) % 3, (along + 2) % 3);
        for t in a[along].min(b[along])..=a[along].max(b[along]) {
            let k = t.rem_euclid(14);
            for i in -4..=4 {
                for j in -4..=4 {
                    let d = ((i * i + j * j) as f32).sqrt();
                    if d > if k == 0 { 4.6 } else { 3.6 } {
                        continue;
                    }
                    let mut p = a;
                    p[along] = t;
                    p[u] += i;
                    p[w] += j;
                    let pane = (5..=9).contains(&k) && (i == 0 || j == 0);
                    self.dot(p.into(), if k == 0 { STEEL } else if pane { WINDOW } else { WHITE });
                }
            }
        }
    }
    /// A dish on a stub, which looks up and to one side.
    fn dish(&mut self, at: P, r: i32, way: Vec3) {
        let (c, w) = (v3(at), way.normalize());
        self.line(c, c + w * 6., 1, STEEL);
        let hub = c + w * 6.;
        for d in crate::ship::cells((IVec3::splat(-r - 2), IVec3::splat(r + 2))) {
            let d = d.as_vec3();
            let h = d.dot(w);
            let out = (d - w * h).length();
            let curve = out * out / (r as f32 * 1.6);
            if out <= r as f32 && (h - curve).abs() < 0.9 {
                self.dot((hub + d).round().as_ivec3(), if out > r as f32 - 1.5 { RED } else { WHITE });
            }
        }
        let tip = hub + w * r as f32 * 0.75;
        self.line(hub, tip, 0, STEEL);
        self.dot(tip.round().as_ivec3(), BEACON);
    }
    /// An antenna with lights along it.
    fn mast(&mut self, a: P, b: P, w: f32) {
        self.boom(a, b, w, 1.5, 0, WHITE, STEEL);
        let (p, q) = (v3(a), v3(b));
        for k in 1..=3 {
            self.dot(p.lerp(q, k as f32 / 3.).round().as_ivec3() + IVec3::ONE, BEACON);
        }
    }
    /// A ring around an axis along z: rooms and open lattice by turns, on both sides of
    /// a tube.
    fn ring(&mut self, mid: P, r: f32, w: i32, parts: i32) {
        let c = IVec3::from(mid);
        let n = r as i32 + w + 2;
        for x in -n..=n {
            for y in -n..=n {
                let far = ((x * x + y * y) as f32).sqrt();
                let off = far - r;
                if off.abs() > w as f32 + 1.5 {
                    continue;
                }
                let turn = ((y as f32).atan2(x as f32) / std::f32::consts::TAU + 0.5) * parts as f32;
                let (k, t) = (turn as i32 % parts, turn.fract());
                // Blocks along the rim, from the last frame and to the next.
                let step = std::f32::consts::TAU * r / parts as f32;
                let near = (t * step).min((1. - t) * step);
                let rooms = k % 4 != 3;
                for z in -w..=w {
                    let edge = off.abs().max(z.abs() as f32) - w as f32;
                    let p = c + IVec3::new(x, y, z);
                    if near < 1.4 && edge <= 1.5 {
                        self.dot(p, PLATE);
                    } else if !rooms {
                        // The tube and the beams of the lattice.
                        let tube = (off * off + (z * z) as f32).sqrt();
                        let corner = off.abs() > w as f32 - 1.6 && z.abs() > w - 2;
                        let brace = ((t * 2. * w as f32) - w as f32 - off).abs() < 1.1 && z.abs() == w;
                        if edge <= 0. && (tube < 3.5 || corner || brace) {
                            self.dot(p, if corner { YELLOW } else if brace { STEEL } else { WHITE });
                        }
                    } else if edge <= -1. {
                        let along = (t * step) as i32;
                        let front = z.abs() >= w - 1;
                        let pane = near > 3. && along % 4 != 0 && (if front { off.abs() < 2.5 } else { z.abs() < 3 });
                        let m = if pane { WINDOW } else if front && off.abs() > w as f32 - 4. { GREY } else { [SKIN, WHITE, SKIN, PLATE][k as usize % 4] };
                        self.dot(p, m);
                    }
                }
            }
        }
        for k in 0..parts {
            let a = (k as f32 + 0.5) / parts as f32 * std::f32::consts::TAU;
            let p = c.as_vec3() + Vec3::new(a.cos(), a.sin(), 0.) * r;
            self.lamp((p.round().as_ivec3() - IVec3::Z * (w + 1)).into(), 13);
        }
    }
    /// A mass of a building, with ribs, frames, windows and vents on all six sides. The bays
    /// are `bay` wide and the floors `floor` high.
    fn mass(&mut self, lo: P, hi: P, bay: i32, floor: i32, m: u8) {
        self.rect(lo, hi, m);
        for (across, rise, normal, out) in [(X, Y, Z, -1), (X, Y, Z, 1), (Z, Y, X, -1), (Z, Y, X, 1), (X, Z, Y, -1), (X, Z, Y, 1)] {
            let wall = if out < 0 { lo[normal] } else { hi[normal] };
            let place = |u: i32, y: i32, w: i32| {
                let mut p = [0; 3];
                p[across] = u;
                p[rise] = y;
                p[normal] = wall + out * w;
                IVec3::from(p)
            };
            let (from, to) = (lo[across], hi[across]);
            let bays = ((to - from + 1) / bay).max(1);
            let start = from + (to - from + 1 - bays * bay) / 2;
            let floors = ((hi[rise] - lo[rise] + 1) / floor).max(1);
            for b in 0..=bays {
                let u = start + b * bay;
                let deep = if b % 3 == 0 { 3 } else { 1 };
                for y in lo[rise]..=hi[rise] {
                    for w in 1..=deep {
                        self.dot(place(u - 1, y, w), if deep > 1 { PLATE } else { STEEL });
                        self.dot(place(u, y, w), if deep > 1 { PLATE } else { STEEL });
                    }
                }
            }
            for f in 0..=floors {
                let y = lo[rise] + f * floor;
                let deep = if f % 4 == 0 { 3 } else { 1 };
                for u in from..=to {
                    for w in 1..=deep {
                        self.dot(place(u, y.min(hi[rise]), w), if deep > 1 { PLATE } else { STEEL });
                    }
                }
            }
            for f in 0..floors {
                // Whole floors have something in common.
                let mood = self.roll(5);
                for b in 0..bays {
                    let (u0, y0) = (start + b * bay, lo[rise] + f * floor);
                    let (u1, y1) = (u0 + bay - 2, (y0 + floor).min(hi[rise]));
                    let what = if self.roll(3) == 0 { self.roll(8) } else { mood };
                    match what {
                        0 | 1 => {
                            // A row of windows, some of them dark.
                            for u in u0 + 2..u1 - 1 {
                                if (u - u0) % 3 == 1 {
                                    continue;
                                }
                                let lit = self.roll(5) > 1;
                                for y in y0 + floor / 2 - 1..=y0 + floor / 2 + 1 {
                                    self.dot(place(u, y, 0), if lit { WINDOW } else { DARK });
                                }
                            }
                        }
                        2 => {
                            for u in u0 + 1..u1 {
                                for y in y0 + 2..y1 - 1 {
                                    if (y - y0) % 2 == 0 {
                                        self.dot(place(u, y, 1), SLATS);
                                    }
                                }
                            }
                        }
                        3 => {
                            // A niche with a lamp in it.
                            for u in u0 + 2..u1 - 1 {
                                for y in y0 + 2..y1 - 1 {
                                    for w in 0..4 {
                                        self.v.set(place(u, y, -w) + DIM / 2, 0);
                                    }
                                    self.dot(place(u, y, -4), PLATE);
                                }
                            }
                            let p = place((u0 + u1) / 2, y1 - 2, -1);
                            self.lamp(p.into(), 9);
                        }
                        4 => {
                            let m = [BLUE, GREEN, WHITE, PIPE][self.roll(4) as usize];
                            for u in u0 + 1..u1 {
                                if (u - u0) % 3 != 0 {
                                    for y in y0..=y1 {
                                        self.dot(place(u, y, 2), m);
                                        self.dot(place(u, y, 1), m);
                                    }
                                }
                            }
                        }
                        5 => {
                            // A box on the wall.
                            for u in u0 + 2..u1 - 2 {
                                for y in y0 + 2..y1 - 2 {
                                    for w in 1..=3 {
                                        self.dot(place(u, y, w), [WHITE, GREY, YELLOW, RED][(what + b + f) as usize % 4]);
                                    }
                                }
                            }
                        }
                        6 => {
                            for u in u0 + 1..u1 {
                                for y in y0 + 2..y1 - 1 {
                                    self.dot(place(u, y, 1), GREY);
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }
    /// A glass front of square panes in a heavy frame, set into a wall that faces ahead,
    /// with beams across it that stand off. `bay` is how far apart the posts are.
    fn glazing(&mut self, lo: P, hi: P, bay: i32) {
        let z = lo[2];
        for x in lo[0]..=hi[0] {
            for y in lo[1]..=hi[1] {
                let edge = (x - lo[0]).min(hi[0] - x).min(y - lo[1]).min(hi[1] - y);
                let post = (x - lo[0]) % bay < 2;
                for w in -3..4 {
                    self.v.set(IVec3::new(x, y, z + w) + DIM / 2, 0);
                }
                match () {
                    _ if edge < 2 => self.rect([x, y, z - 3], [x, y, z + 4], PLATE),
                    _ if post => self.rect([x, y, z - 1], [x, y, z + 4], STEEL),
                    _ => {
                        let bar = (x - lo[0]) % 5 == 0 || (y - lo[1]) % 6 == 0;
                        self.dot(IVec3::new(x, y, z + 3), if bar { STEEL } else { WINDOW });
                    }
                }
            }
        }
        for y in (lo[1] + 12..hi[1] - 6).step_by(18) {
            self.rect([lo[0], y, z - 5], [hi[0], y + 1, z - 4], YELLOW);
            for x in (lo[0]..=hi[0]).step_by(bay as usize) {
                self.rect([x, y, z - 4], [x + 1, y + 1, z], STEEL);
            }
        }
        for x in (lo[0] + bay / 2..hi[0]).step_by(bay as usize) {
            self.lamps.push((IVec3::new(x, (lo[1] + hi[1]) / 2, z - 6), 14));
        }
    }
    /// A drum along z around the middle, hollow inside `r0`, with ribs along it.
    fn drum(&mut self, z: (i32, i32), r0: f32, r: f32, m: u8) {
        let n = r as i32 + 2;
        for (x, y) in (-n..=n).flat_map(|x| (-n..=n).map(move |y| (x, y))) {
            let far = ((x * x + y * y) as f32).sqrt();
            let turn = (y as f32).atan2(x as f32) / std::f32::consts::TAU * 24.;
            let rib = (turn - turn.round()).abs() < 0.12;
            for z1 in z.0..=z.1 {
                let end = (z1 - z.0).min(z.1 - z1) < 2;
                if far >= r0 && far <= if rib || end { r + 1.3 } else { r } {
                    self.dot(IVec3::new(x, y, z1), if end { PLATE } else if rib { STEEL } else { m });
                }
            }
        }
    }
    /// Thin panels that give off heat, side by side along x, on both sides of a spar.
    fn coolers(&mut self, a: P, b: P, reach: i32) {
        self.boom(a, b, 5., 5., 1, PLATE, STEEL);
        for x in (a[X] + 3..b[X] - 2).step_by(7) {
            for s in [-1, 1] {
                let (y0, y1) = (a[Y] + s * 4, a[Y] + s * reach);
                self.rect([x, y0.min(y1), a[Z] - 12], [x, y0.max(y1), a[Z] + 12], GREY);
                self.rect([x, y1, a[Z] - 12], [x, y1, a[Z] + 12], RED);
                self.rect([x - 1, y0.min(y1), a[Z]], [x - 1, y0.max(y1), a[Z]], PIPE);
            }
        }
    }
    /// A long arm with joints and a claw, like the one of a ship but for whole hulls.
    fn arm(&mut self, at: &[P], w: f32, m: u8) {
        let n = at.len() - 1;
        for (k, p) in at.windows(2).enumerate() {
            let thin = w * (1. - 0.18 * k as f32);
            self.boom(p[0], p[1], thin, thin * 0.8, 0, m, STEEL);
            let (a, b) = (v3(p[0]), v3(p[1]));
            // A cable along each length, and a lamp in the middle.
            self.line(a, b, 0, BLUE);
            let mid = a.lerp(b, 0.5).round().as_ivec3();
            self.lamp([mid.x, mid.y - (thin * 0.5) as i32 - 1, mid.z], 10);
        }
        for (k, p) in at.iter().enumerate().take(n) {
            // Joints are drums with a dark band.
            let r = (w * 0.75) as i32 - k as i32;
            for d in crate::ship::cells((IVec3::splat(-r), IVec3::splat(r))) {
                if d.x * d.x + d.y * d.y <= r * r {
                    self.dot(IVec3::from(*p) + d, if d.z.abs() < 2 { STEEL } else { WHITE });
                }
            }
        }
        let (end, from) = (v3(at[n]), v3(at[n - 1]));
        let way = (end - from).normalize();
        let side = way.cross(if way.y.abs() > 0.9 { Vec3::X } else { Vec3::Y }).normalize();
        let up = side.cross(way);
        self.line(end, end + way * 2., 2, WHITE);
        for k in 0..3 {
            let a = k as f32 * 2.094;
            let out = side * a.cos() + up * a.sin();
            self.line(end + way * 2., end + way * 6. + out * 6., 0, STEEL);
            self.line(end + way * 6. + out * 6., end + way * 13. + out * 2., 0, YELLOW);
        }
    }
    /// A frame of trusses around a box, with nothing in it yet.
    fn frame(&mut self, lo: P, hi: P, w: f32, m: u8) {
        for k in 0..3 {
            let (u, v) = ((k + 1) % 3, (k + 2) % 3);
            for (a, b) in [(lo[u], lo[v]), (lo[u], hi[v]), (hi[u], lo[v]), (hi[u], hi[v])] {
                let (mut p, mut q) = (lo, hi);
                (p[u], p[v], q[u], q[v]) = (a, b, a, b);
                self.boom(p, q, w, w, if w > 7. { 1 } else { 0 }, m, STEEL);
            }
        }
        for c in 0..8 {
            let p = [0, 1, 2].map(|k| if c >> k & 1 == 0 { lo[k] } else { hi[k] });
            let h = (w * 0.5) as i32 + 1;
            self.rect([p[0] - h, p[1] - h, p[2] - h], [p[0] + h, p[1] + h, p[2] + h], PLATE);
            self.lamp([p[0], p[1], p[2] - h - 1], 12);
        }
    }
    /// Containers in a cage, in the colors that they come in. Bars hold them.
    fn boxes(&mut self, lo: P, count: P) {
        let size = [8, 8, 17];
        let hi = [0, 1, 2].map(|k| lo[k] + count[k] * size[k]);
        for (i, j, k) in (0..count[0]).flat_map(|i| (0..count[1]).flat_map(move |j| (0..count[2]).map(move |k| (i, j, k)))) {
            let at = [lo[0] + i * 8 + 1, lo[1] + j * 8 + 1, lo[2] + k * 17 + 1];
            if self.roll(6) > 0 {
                let m = [RED, BLUE, WHITE, GREEN, YELLOW, GREY, SKIN][self.roll(7) as usize];
                self.rect(at, [at[0] + 6, at[1] + 6, at[2] + 15], m);
            }
        }
        for j in 0..=count[1] {
            for z in [lo[2], hi[2]] {
                self.rect([lo[0], lo[1] + j * 8, z], [hi[0], lo[1] + j * 8, z], STEEL);
            }
        }
        for i in 0..=count[0] {
            for z in [lo[2], hi[2]] {
                self.rect([lo[0] + i * 8, lo[1], z], [lo[0] + i * 8, hi[1], z], STEEL);
            }
            for y in [lo[1], hi[1]] {
                self.rect([lo[0] + i * 8, y, lo[2]], [lo[0] + i * 8, y, hi[2]], YELLOW);
            }
        }
    }
    /// Panels that catch the sun, on both sides of a spar.
    fn wings(&mut self, a: P, b: P, reach: i32) {
        self.boom(a, b, 5., 5., 0, YELLOW, STEEL);
        let n = (b[X] - a[X]) / 22;
        for k in 0..n {
            let x = a[X] + k * 22 + 2;
            for s in [-1, 1] {
                let (y0, y1) = (a[Y] + s * 5, a[Y] + s * reach);
                self.rect([x, y0.min(y1), a[Z]], [x + 18, y0.max(y1), a[Z]], CELLS);
                self.rect([x - 1, y0.min(y1), a[Z]], [x - 1, y0.max(y1), a[Z]], WHITE);
                self.rect([x, y1, a[Z]], [x + 18, y1, a[Z]], WHITE);
            }
        }
    }
    /// Light what is close to a lamp, and take out what is never seen.
    fn finish(mut self) -> Volume {
        let mut inner = Vec::new();
        let sides = [IVec3::X, -IVec3::X, IVec3::Y, -IVec3::Y, IVec3::Z, -IVec3::Z];
        for b in (0..self.v.counts.len()).filter(|b| self.v.counts[*b] > 0) {
            let o = crate::brick_origin(b);
            for d in crate::ship::cells((IVec3::ZERO, IVec3::splat(7))) {
                let p = o + d - DIM / 2;
                if sides.iter().all(|s| self.is(p + *s)) {
                    inner.push(p + DIM / 2);
                }
            }
        }
        for p in inner {
            self.v.set(p, 0);
        }
        for (at, r) in std::mem::take(&mut self.lamps) {
            for d in crate::ship::cells((IVec3::splat(-r), IVec3::splat(r))) {
                let l = d.as_vec3().length() / r as f32;
                let q = at + d + DIM / 2;
                if l >= 1. || !crate::inside(q) {
                    continue;
                }
                let m = self.v.get(q);
                if m == 0 || m & 63 == LAMP || m & 63 == WINDOW {
                    continue;
                }
                let level = ((1. - l) * (1. - l) * 5.).ceil().min(3.) as u8;
                self.v.set(q, m & 63 | (m >> 6).max(level) << 6);
            }
        }
        self.v.dirty.clear();
        self.v
    }
}
/// Room for a ship in its berth on the starboard side, and for the way there from ahead.
fn berth(s: &mut Site) {
    s.keep_clear([28, -52, -256], [118, 44, 78]);
    s.keep_clear([-14, -44, -256], [118, 36, -30]);
}
/// Where the ring is along z, and half as wide as it is.
const RIM: (i32, i32) = (150, 11);
/// The station at a warp gate: works around an axle, with the berth and the refinery ahead
/// of the ring and the reactors behind it. Only the axle goes through the ring.
fn gate(s: &mut Site) {
    berth(s);
    // The axle, with a collar on either side of the hub that turns on it.
    s.drum((33, 236), 0., 19., SKIN);
    for z in [126, 166] {
        s.drum((z, z + 8), 0., 34., PLATE);
    }
    // The works ahead of the ring: blocks of several sizes, none of them the middle one.
    s.mass([-96, -58, 84], [78, 58, 122], 14, 13, SKIN);
    s.mass([-92, 59, 86], [-14, 142, 122], 13, 12, SKIN);
    s.mass([-8, 59, 92], [66, 108, 120], 11, 10, PLATE);
    s.mass([-60, 143, 94], [-22, 172, 118], 10, 10, WHITE);
    s.mass([-58, -124, 86], [62, -59, 122], 15, 13, SKIN);
    s.mass([10, -164, 92], [56, -125, 118], 11, 10, PLATE);
    s.mass([-96, -98, 90], [-64, -59, 120], 10, 9, WHITE);
    s.glazing([-86, 72, 86], [-20, 98, 86], 16);
    s.glazing([-86, 108, 86], [-20, 134, 86], 16);
    s.glazing([-50, -114, 86], [54, -88, 86], 17);
    // Tanks between them, in a frame.
    s.frame([-2, 116, 92], [62, 172, 118], 7., YELLOW);
    for (k, m) in [(0, WHITE), (1, SKIN), (2, WHITE)] {
        s.tank([10, 126 + k * 18, 105], X, 7, 40, m);
    }
    s.frame([-60, -176, 92], [2, -132, 118], 7., YELLOW);
    s.boxes([-54, -172, 96], [6, 4, 1]);
    s.mast([-42, 173, 106], [-42, 214, 106], 7.);
    s.mast([34, -165, 106], [34, -212, 106], 7.);
    // Behind the ring: reactors around the axle, and what cools them.
    s.mass([-52, -44, 178], [52, 44, 214], 13, 11, SKIN);
    for (x, y) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
        s.tank([x * 38, y * 62, 180], Z, 15, 44, if x == y { WHITE } else { SKIN });
        s.bundle(&[[x * 38, y * 40, 220], [x * 38, y * 62, 220]], X, &[(2., BLUE), (2., PIPE)]);
    }
    for (a, b) in [(-196, -54), (54, 196)] {
        s.coolers([a, 0, 198], [b, 0, 198], 66);
    }
    s.ball([0, 0, 236], 17, SKIN);
    // From the hall of the station into the works.
    s.mass([-26, -30, 33], [24, 24, 83], 12, 11, SKIN);
    let mixed = [(2., BLUE), (2., BLUE), (1.5, GREEN), (1.5, GREEN), (2.5, WHITE), (1., RED), (1., RED)];
    s.bundle(&[[-24, -34, 30], [-24, -34, 84]], X, &mixed);
    s.bundle(&[[-24, 28, 30], [-24, 28, 84]], X, &mixed);
    // Pipes from end to end of its front.
    s.bundle(&[[-94, 57, 80], [-94, -57, 80]], X, &[(2.5, BLUE), (2.5, BLUE), (2., GREEN), (2., GREEN), (2., GREEN), (1.5, WHITE), (1.5, WHITE), (3., BLUE)]);
    s.bundle(
        &[[30, 112, 88], [30, 62, 88], [30, 62, 80], [30, -62, 80], [30, -62, 82], [30, -84, 82]],
        X,
        &[(2., GREEN), (2., BLUE), (3., WHITE), (1.5, RED), (2., BLUE)],
    );
    // Traffic control ahead of it, with a cab at either end.
    s.mass([-72, -78, -52], [-40, 78, -20], 11, 12, SKIN);
    for k in [-1, 1] {
        let (a, b) = if k > 0 { (79, 94) } else { (-94, -79) };
        s.mass([-78, a, -58], [-34, b, -14], 9, 8, WHITE);
        s.rect([-79, a + 5, -59], [-33, b - 6, -13], WINDOW);
        s.dish([-56, k * 95, -36], 17, Vec3::new(0.5, 0.7 * k as f32, -0.6));
        s.boom([-50, k * 40, -20], [-50, k * 40, 84], 10., 10., 1, YELLOW, STEEL);
        s.tube([-62, k * 22, -20], [-62, k * 22, 84]);
    }
    // The refinery to port: frames full of tanks.
    for (y0, y1) in [(-92, -14), (14, 92)] {
        s.frame([-206, y0, -110], [-100, y1, 60], 9., YELLOW);
        for k in 0..3 {
            for j in 0..2 {
                let m = [WHITE, SKIN, GREY, WHITE, RED, SKIN][(k + j * 3) as usize];
                s.tank([-184 + k * 31, y0 + 22 + j * 34, -92], Z, 12, 66 + 18 * ((k + j) % 3), m);
            }
        }
        s.ball([-182, (y0 + y1) / 2, 40], 15, WHITE);
        s.ball([-124, (y0 + y1) / 2, 40], 15, SKIN);
        s.tube([-100, (y0 + y1) / 2, -36], [-73, (y0 + y1) / 2, -36]);
        s.bundle(&[[-200, y0 + 8, 52], [-88, y0 + 8, 52], [-88, y0 + 8, 86]], Y, &[(2., GREEN), (2., BLUE), (1.5, WHITE), (1.5, YELLOW), (2., PIPE), (2., BLUE)]);
    }
    s.mass([-170, -13, -70], [-104, 13, 30], 11, 9, SKIN);
    s.bundle(&[[-104, -8, -10], [-30, -8, -10]], Z, &[(2., BLUE), (2., GREEN), (1., RED), (2., WHITE)]);
    s.tube([-104, 6, -10], [-73, 6, -10]);
    // Arms that reach around the berth.
    s.arm(&[[64, 66, 84], [84, 112, 30], [104, 84, -60], [78, 56, -96]], 11., YELLOW);
    s.arm(&[[64, -66, 80], [104, -110, 40], [92, -92, -50], [66, -62, -84]], 11., YELLOW);
    s.arm(&[[-150, 97, -40], [-168, 150, -90], [-120, 160, -170]], 11., RED);
}
/// The ring where people live, with weight in it, and the hub and spokes that hold it. All
/// of it turns around the axle.
fn gate_ring(s: &mut Site) {
    let (z, w) = RIM;
    let r = 192.;
    s.ring([0, 0, z], r, w, 48);
    s.drum((z - 12, z + 12), 23., 32., WHITE);
    s.drum((z - 3, z + 3), 23., 37., YELLOW);
    for k in 0..6 {
        let a = k as f32 / 6. * std::f32::consts::TAU;
        let (out, side) = (Vec3::new(a.cos(), a.sin(), 0.), Vec3::new(-a.sin(), a.cos(), 0.));
        let at = |r: f32, b: f32, z1: i32| out * r + side * b + Vec3::Z * z1 as f32;
        let p = |r: f32| at(r, 0., z).round().as_ivec3().into();
        // A shaft with a lift in it inside a lattice, and pipes along that.
        s.boom(p(30.), p(r - 10.), 13., 10., 1, if k % 3 == 0 { YELLOW } else { PLATE }, STEEL);
        s.line(at(30., 0., z), at(r - 10., 0., z), 2, WHITE);
        s.line(at(32., 5., z - 8), at(r - 10., 4., z - 7), 1, BLUE);
        s.line(at(32., -5., z - 8), at(r - 10., -4., z - 7), 1, GREEN);
        for far in [70., 110., 150.] {
            let c = at(far, 0., z).round().as_ivec3();
            s.rect([c.x - 5, c.y - 5, c.z - 6], [c.x + 5, c.y + 5, c.z + 6], PLATE);
            s.lamp([c.x, c.y, c.z - 8], 12);
        }
        // Cables from one spoke to the rim beside the next.
        for turn in [-0.42f32, 0.42] {
            let b = a + turn;
            s.line(at(60., 0., z), Vec3::new(b.cos(), b.sin(), 0.) * (r - 10.) + Vec3::Z * z as f32, 0, STEEL);
        }
    }
}
/// A station on the way: a long spar with a harbour office in the middle, wings that
/// catch the sun, tanks and an arm.
fn harbour(s: &mut Site) {
    berth(s);
    s.mass([-60, -46, 60], [54, 46, 124], 13, 12, SKIN);
    s.glazing([-54, 26, 60], [48, 42, 60], 17);
    s.glazing([-54, -42, 60], [48, -34, 60], 17);
    s.mass([-26, -30, 33], [24, 22, 59], 12, 11, SKIN);
    for k in [-1, 1] {
        let (a, b) = if k > 0 { (47, 84) } else { (-84, -47) };
        s.mass([-40, a, 68], [12, b, 114], 12, 11, PLATE);
        s.boom([-14, k * 85, 91], [-14, k * 214, 91], 26., 18., 2, PLATE, STEEL);
        s.bundle(&[[-24, k * 47, 64], [-24, k * 208, 76]], X, &[(2., BLUE), (2., BLUE), (2., GREEN), (1.5, WHITE)]);
        s.wings([-150, k * 150, 91], [-28, k * 150, 91], 46);
        s.wings([0, k * 150, 91], [122, k * 150, 91], 46);
        s.mast([-14, k * 214, 91], [-14, k * 223, 91], 8.);
    }
    s.frame([-186, -50, -60], [-76, 50, 100], 9., YELLOW);
    for k in 0..3 {
        for j in 0..2 {
            s.tank([-164 + k * 32, -26 + j * 52, -44], Z, 13, 70 + 14 * ((k + j) % 3), [WHITE, SKIN, WHITE, GREY, WHITE, RED][(k + 3 * j) as usize]);
        }
    }
    s.boxes([-170, -20, 66], [5, 5, 1]);
    s.tube([-76, 0, 40], [-32, 0, 40]);
    s.mass([-72, -60, -40], [-40, 60, -12], 11, 12, SKIN);
    s.rect([-73, 50, -41], [-39, 54, -11], WINDOW);
    s.rect([-73, -54, -41], [-39, -50, -11], WINDOW);
    s.dish([-56, 61, -26], 14, Vec3::new(0.3, 0.8, -0.6));
    s.bundle(&[[-160, -30, 60], [-60, -30, 60]], Y, &[(2., GREEN), (2., BLUE), (2., WHITE), (1.5, RED)]);
    s.tube([-56, 10, -12], [-56, 10, 60]);
    s.arm(&[[40, 47, 74], [70, 92, 20], [96, 70, -50], [76, 54, -84]], 10., YELLOW);
}
/// Far out: a house on a long spar, frames with tanks, wings and a dish.
fn outpost(s: &mut Site) {
    s.keep_clear([-90, -46, -256], [90, 50, -10]);
    s.mass([-34, -30, 34], [26, 34, 78], 12, 11, SKIN);
    s.rect([-35, 18, 33], [27, 21, 79], WINDOW);
    for (k, top) in [(1, 176), (-1, 150)] {
        s.boom([-4, k * 34, 56], [-4, k * top, 56], 18., 10., 1, PLATE, STEEL);
        for y in [84, 128] {
            s.boom([-60, k * y, 56], [52, k * y, 56], 7., 5., 0, YELLOW, STEEL);
            s.dish([-60, k * y, 50], 9, Vec3::new(-0.5, 0.2, -0.8));
            s.dot(IVec3::new(53, k * y, 56), BEACON);
        }
    }
    s.boom([-196, 2, 56], [-34, 2, 56], 12., 12., 1, YELLOW, STEEL);
    s.boom([26, 2, 56], [190, 2, 56], 12., 12., 1, YELLOW, STEEL);
    s.tube([-120, 2, 56], [-34, 2, 56]);
    s.bundle(&[[-150, -8, 44], [150, -8, 44]], Y, &[(2., BLUE), (2., GREEN), (1.5, WHITE), (1.5, RED)]);
    s.wings([-198, 2, 66], [-132, 2, 66], 60);
    s.wings([128, 2, 66], [194, 2, 66], 60);
    for (x0, x1) in [(-116, -46), (38, 108)] {
        s.frame([x0, -44, 66], [x1, 44, 140], 7., YELLOW);
        for j in 0..2 {
            s.tank([x0 + 20, -22 + j * 44, 74], Z, 12, 54, [WHITE, SKIN][j as usize]);
            s.tank([x1 - 20, -22 + j * 44, 74], Z, 12, [40, 54][j as usize], [GREY, WHITE][j as usize]);
        }
    }
    s.dish([-4, 178, 56], 22, Vec3::new(0.4, 0.6, -0.7));
    s.mast([-4, -150, 56], [-4, -206, 56], 7.);
    s.arm(&[[60, 52, 70], [76, 96, 20], [58, 74, -40]], 9., YELLOW);
}
/// Where freight waits: a frame of trusses full of cages with containers, and arms.
fn depot(s: &mut Site) {
    s.keep_clear([-100, -50, -256], [100, 50, -10]);
    for y in [-120, -60, 0, 60, 120] {
        for z in [44, 100] {
            s.boom([-190, y, z], [190, y, z], 9., 9., 1, if y == 0 { YELLOW } else { PLATE }, STEEL);
        }
        if y < 120 {
            for k in 0..5 {
                s.boxes([-180 + k * 76, y + 8 + 4 * (k % 2), 54], [6, 6 - k % 2, 2]);
            }
        }
    }
    for x in [-190, -114, -38, 38, 114, 190] {
        for z in [44, 100] {
            s.boom([x, -150, z], [x, 150, z], 10., 10., 1, PLATE, STEEL);
            s.dot(IVec3::new(x, 151, z), BEACON);
            s.dot(IVec3::new(x, -151, z), BEACON);
        }
        for y in [-120, -60, 0, 60, 120] {
            s.boom([x, y, 44], [x, y, 100], 9., 9., 0, YELLOW, STEEL);
            s.lamp([x, y + 12, 38], 16);
        }
    }
    s.mass([-20, -18, 34], [22, 34, 60], 11, 11, SKIN);
    s.bundle(&[[-190, -14, 36], [190, -14, 36]], Y, &[(2., BLUE), (2., GREEN), (1.5, WHITE)]);
    s.arm(&[[-150, 126, 44], [-160, 150, -20], [-110, 120, -90], [-96, 76, -120]], 11., YELLOW);
    s.arm(&[[150, -126, 44], [170, -140, -30], [116, -110, -80]], 11., YELLOW);
    s.tube([-186, 66, 36], [186, 66, 36]);
    s.dish([0, 128, 72], 16, Vec3::new(0.3, 0.8, -0.6));
    s.dish([0, -128, 72], 16, Vec3::new(-0.3, -0.8, -0.6));
}
