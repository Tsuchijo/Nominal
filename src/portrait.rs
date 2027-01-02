//! The hologram of whoever is on the radio: head and shoulders of the same body that
//! figure.rs gives them in person, looked at ray by ray and drawn as lines of light. What
//! trace.wgsl draws finer than voxels, such as eyes and mouths, is done again here in a
//! simpler way.
use crate::quads::{Box2, Canvas, Rgba};
use glam::{Quat, Vec2, Vec3};
use nominal::{
    body::Frame,
    figure::{self, Act, Placed, CAT, EYE, GRAIN, LID},
    telly,
    wardrobe::Look,
};
use std::sync::OnceLock;
/// Points of light across and down, and how far apart they are.
const WIDE: usize = 76;
const TALL: usize = 88;
pub const STEP: f32 = 2.;
/// Seconds that somebody takes to say something aloud.
pub fn aloud(text: &str) -> f32 {
    (text.len() as f32 / 17.).max(1.5)
}
pub const SIZE: [f32; 2] = [WIDE as f32 * STEP, TALL as f32 * STEP];
/// Cells between two of them, and how high the middle is above the eyes.
const CELLS: f32 = 0.235;
const MIDDLE: f32 = -1.7;
/// How far off somebody is looked at from.
const FAR: f32 = 46.;
const LIGHT: Vec3 = Vec3::new(0.5, 0.62, -0.6);
/// Inks of figure.rs and trace.wgsl.
const FUR: u8 = 1;
const PALE: u8 = 2;
const IRIS: u8 = 3;
const DARK: u8 = 4;
const WHITE: u8 = 5;
const PINK: u8 = 6;
const HAIR: u8 = 7;
const METAL: u8 = 9;
const RIM: u8 = 12;
const MAW: u8 = 13;
const MARK: u8 = 14;
const STEEL: u8 = 15;
const GLOW: u8 = 26;
const GLASS: u8 = 27;
const UNLIT: u8 = 28;
/// Who is on the radio, and since when there has been a picture of them.
#[derive(Default)]
pub struct Line {
    who: Option<u32>,
    first: f32,
}
impl Line {
    /// Seconds since the call was taken. None before that.
    pub fn hear(&mut self, who: Option<u32>, now: f32) -> Option<f32> {
        if self.who != who || now < self.first {
            (self.who, self.first) = (who, now);
        }
        who.map(|_| now - self.first)
    }
}
pub struct Face {
    pub look: Look,
    /// Any clock, for blinks and the flicker of the picture.
    pub time: f32,
    /// How far the mouth is open, and -1 for pain to 1 for anger.
    pub open: f32,
    pub mood: f32,
    /// How much of the picture is there, from the bottom. None while it only rings.
    pub shown: Option<f32>,
    /// How bright all of it is.
    pub power: f32,
}
fn noise(a: u32, b: u32) -> f32 {
    let mut x = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77);
    x = (x ^ (x >> 15)).wrapping_mul(0x2c1b_3c6d);
    x = (x ^ (x >> 12)).wrapping_mul(0x297a_2d39);
    (x >> 8) as f32 / (1 << 24) as f32
}
fn ease(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// It takes a moment to make them, so that is done before anybody calls.
pub fn models() -> &'static [u8] {
    static MODELS: OnceLock<Vec<u8>> = OnceLock::new();
    MODELS.get_or_init(|| figure::models(GRAIN))
}
type Hit = (f32, Vec3, u8);
/// Where a ray gets into a box, and through which side.
fn slab(o: Vec3, d: Vec3, half: Vec3) -> Option<(f32, Vec3)> {
    let (a, b) = ((-half - o) / d, (half - o) / d);
    let (lo, hi) = (a.min(b), a.max(b));
    let near = lo.max_element();
    let side = Vec3::from(lo.to_array().map(|x| if x == near { 1. } else { 0. }));
    (near > 0. && near < hi.min_element()).then(|| (near, -d.signum() * side))
}
fn ball(o: Vec3, d: Vec3, r: f32) -> Option<f32> {
    let (a, b) = (d.length_squared(), o.dot(d));
    let c = b * b - a * (o.length_squared() - r * r);
    (c > 0.).then(|| (-b - c.sqrt()) / a).filter(|t| *t > 0.)
}
/// Where a ray gets into what is behind some planes, and which of them it meets.
fn block(planes: &[(Vec3, f32)], o: Vec3, d: Vec3) -> Option<(f32, usize)> {
    let (mut near, mut far, mut side) = (0., f32::MAX, None);
    for (k, (n, w)) in planes.iter().enumerate() {
        let (gap, way) = (w - n.dot(o), n.dot(d));
        if way.abs() < 1e-6 {
            if gap < 0. {
                return None;
            }
        } else if way < 0. {
            if gap / way > near {
                (near, side) = (gap / way, Some(k));
            }
        } else {
            far = far.min(gap / way);
        }
    }
    side.filter(|_| near < far).map(|s| (near, s))
}
impl Face {
    fn kin(&self) -> u8 {
        self.look.style() / CAT
    }
    fn shut(&self) -> f32 {
        figure::blink(self.time)
    }
    /// The mouth, on whatever the head is made of. `p` is from between the eyes.
    fn mouth(&self, p: Vec3, m: u8) -> u8 {
        let open = (self.open / 0.4).min(1.);
        let a = p.x.abs();
        if self.look.telly() {
            return m;
        }
        if self.look.synth() {
            let front = p.z < -5.95;
            if !matches!(m, FUR | PALE | HAIR | STEEL) || p.z > -0.05 || p.y > 0.1 {
                return m;
            }
            if m == STEEL && p.y > -1.93 {
                let slit = front && (a - 1.).abs() < 0.42 && (-1.65..-0.55).contains(&p.y);
                let slit = slit && (p.y + 1.1 + 0.36 * ((-1.1 - p.y) / 0.36).round()).abs() < 0.1;
                return if slit { DARK } else { m };
            }
            let drop = 0.62 * open * (-p.z / 3.).min(1.);
            let gap = p.y < -1.93 && p.y > -2.1 - drop;
            return if gap { DARK } else { m };
        }
        if !matches!(m, FUR | PALE | HAIR) || p.z > 0. || !(-3.2..-0.6).contains(&p.y) {
            return m;
        }
        let (back, cat) = ((4.1 + p.z).max(0.), self.kin() == 1);
        let far = 1.35 + (1.3 * open + 0.9 * self.mood.max(0.)).min(1.5);
        if a < 0.1 && back < 0.6 && (-2. ..-1.4).contains(&p.y) {
            return DARK;
        }
        if back > far || cat && a > 1.15 + 0.5 * open.max(self.mood) {
            return m;
        }
        let up = (back - 0.9).max(0.);
        let mut top = -2.02 + up * up * (0.17 + if self.mood < 0. { 0.27 } else { 0.1 } * self.mood);
        if cat {
            top -= 0.3 * (1. - 0.6 * open) * (std::f32::consts::PI * (a / 1.2).min(1.)).sin();
        }
        let low = top - 0.62 * open * (1. - back / far).sqrt();
        match p.y {
            y if y > top + 0.1 => m,
            y if y < low => if y > low - 0.14 { DARK } else { m },
            y if y > top - 0.08 => DARK,
            _ if back < 1. && (a - 0.72).abs() < 0.17 - 0.42 * (top - 0.06 - p.y) => WHITE,
            y if back < 0.8 && a < 0.6 && y - low < 0.25 * open => PINK,
            _ => MAW,
        }
    }
    /// How far a place on an eye is below the upper lid and above the lower one.
    fn lids(&self, u: Vec3) -> (f32, f32) {
        let c = (1. - u.x * u.x / 1.3).max(0.).sqrt();
        let (tilt, shut) = (0.1 * u.x, self.shut());
        let up = (0.62 - 0.08 * self.mood.abs()) * (1. - shut) - 0.45 * shut;
        let low = -1.4 + 0.95 * shut * shut;
        ((up * c + tilt - u.y) * c.max(0.5), (u.y - low * c - tilt) * c.max(0.5))
    }
    /// What is finer than voxels: nose, brows and eyes. The ray is in the axes of the head.
    fn features(&self, o: Vec3, d: Vec3) -> Option<Hit> {
        if self.look.synth() {
            return self.machine(o, d);
        }
        if self.look.telly() {
            return self.screen(o, d);
        }
        let (cat, masked, shut) = (self.kin() == 1, self.kin() == 3, self.shut());
        let mut best: Option<Hit> = None;
        let mut put = |h: Hit| {
            if best.is_none_or(|b| h.0 < b.0) {
                best = Some(h);
            }
        };
        let small = match self.kin() {
            1 => Vec3::new(0.72, 0.6, 0.7),
            3 => Vec3::new(0.82, 0.8, 0.9),
            _ => Vec3::ONE,
        };
        let nose = Vec3::new(0., -1.32, if cat { -4. } else { -4.1 });
        if let Some((t, n)) = slab(o - nose, d, Vec3::new(0.6, 0.4, 0.5) * small) {
            put((t, n, if cat || masked { PINK } else { DARK }));
        }
        for s in [-1., 1.] {
            let (way, side) = (Vec3::new(0.24 * s, 0., -0.971), Vec3::new(0.971 * s, 0., 0.24));
            let tilt = -0.02 + if self.mood > 0. { 0.5 } else { 0.42 } * self.mood;
            let high = 2.5 - 0.42 * self.mood.max(0.) + 0.12 * (-self.mood).max(0.) - 0.16 * shut;
            let long = side * tilt.cos() + Vec3::Y * tilt.sin();
            let over = way.cross(long) * s;
            let into = |v: Vec3| Vec3::new(v.dot(long), v.dot(over), v.dot(way));
            let brow = o - Vec3::new(2.1 * s, high, -2.65);
            if let Some((t, n)) = slab(into(brow), into(d), Vec3::new(1.1, 0.36, 0.5)) {
                put((t, long * n.x + over * n.y + way * n.z, if masked { PALE } else { MARK }));
            }
            let into = |v: Vec3| Vec3::new(v.dot(side), v.y, v.dot(way)) / EYE.1;
            let (e, r) = (into(o - EYE.0 * Vec3::new(s, 1., 1.)), into(d));
            let Some(mut t) = ball(e, r, LID) else { continue };
            let mut u = e + r * t;
            let (up, low) = self.lids(u);
            let lid = if masked { MARK } else { FUR };
            let mut m = lid;
            if up > 0. && low > 0. {
                let Some(deep) = ball(e, r, 1.) else { continue };
                (t, u) = (deep, e + r * deep);
                let pupil = if cat { Vec2::new(0.23, 0.66) } else { Vec2::new(0.47, 0.58) };
                let (q, edge) = (Vec2::new(u.x, u.y + 0.04) / pupil, u.x * u.x + u.y * u.y);
                let glint = Vec2::new(u.x * s - 0.3, u.y - 0.26).length() < 0.2;
                m = match self.lids(u) {
                    _ if u.z < 0.12 => lid,
                    (up, low) if up < 0. || low < 0. => DARK,
                    _ if glint => WHITE,
                    _ if q.length() < 1. => DARK,
                    (up, _) if edge > 0.72 || up < 0.12 => RIM,
                    _ => IRIS,
                };
            } else if u.z > 0. && up <= 0. && up > -0.2 * (1. + 0.5 * u.x) {
                m = DARK;
            }
            let n = (u / EYE.1).normalize();
            put((t, side * n.x + Vec3::Y * n.y + way * n.z, m));
        }
        best
    }
    /// The face of a robot, which is the same as in person.
    fn screen(&self, o: Vec3, d: Vec3) -> Option<Hit> {
        use telly::{Mug, DOT, GLASS, TALL, WIDE};
        let half = Vec3::new(WIDE as f32, TALL as f32, 0.8 / DOT) * 0.5 * DOT;
        let from = o - GLASS - Vec3::Z * 0.4;
        let (t, n) = slab(from, d, half)?;
        if n.z > -0.5 {
            return Some((t, n, self::GLASS));
        }
        let at = from + d * t;
        let (x, y) = (((half.x - at.x) / DOT).floor() as i32, ((half.y - at.y) / DOT).floor() as i32);
        let mug = Mug { time: self.time, shut: self.shut(), mood: self.mood, open: self.open, ..Default::default() };
        Some((t, n, if mug.screen().lit(x, y) { GLOW } else { UNLIT }))
    }
    /// The muzzle and the screen of a synth.
    fn machine(&self, o: Vec3, d: Vec3) -> Option<Hit> {
        let v = Vec3::new;
        let muzzle = [(v(0.9389, 0., -0.3443), 3.8494), (v(-0.9389, 0., -0.3443), 3.8494), (v(0., 0.9889, -0.1483), 0.445),
            (v(0., -0.9968, -0.0797), 3.2297), (Vec3::NEG_Z, 6.), (Vec3::Z, -2.9)];
        let (at, out) = (v(2.44, 1.2, -1.897), v(0.857, 0.3856, -0.3428));
        let (back, up, r) = (v(0.5153, -0.6063, 0.6063), v(-0.0261, 0.6957, 0.7178), 0.70711);
        let screen = [(out, at.dot(out)), (out * v(-1., 1., 1.), at.dot(out)), (Vec3::Y, 2.2), (Vec3::NEG_Y, 0.1),
            (v(0., r, -r), 2.19), (v(0., -r, r), 0.41)];
        let muzzled = block(&muzzle, o, d).map(|(t, k)| {
            let p = o + d * t;
            (t, muzzle[k].0, self.mouth(p, if p.y > -1.98 { STEEL } else { PALE }))
        });
        let seen = block(&screen, o, d).map(|(t, k)| {
            let p = o + d * t;
            const DOT: f32 = 0.305;
            let left = if k < 2 { [1., -1.][k] } else { p.x.signum() };
            let q = match k {
                0 | 1 => {
                    let from = p * v(left, 1., 1.) - at;
                    Vec2::new(from.dot(back), from.dot(up)) / DOT + Vec2::new(5.5, 3.5)
                }
                4 => Vec2::new(p.x.abs() - at.x, (p.y - at.y) / r) / DOT + Vec2::new(5.5, 3.5),
                _ => return (t, screen[k].0, GLASS),
            };
            let lit = if k == 4 && q.x < 1. {
                self.wave(Vec2::new(p.x / DOT + 0.5, q.y).floor() - Vec2::Y * 3.)
            } else {
                self.pixels(q.floor())
            };
            (t, screen[k].0, if lit { GLOW } else { UNLIT })
        });
        [muzzled, seen].into_iter().flatten().min_by(|a, b| a.0.total_cmp(&b.0))
    }
    /// An eye of a synth, and the line between both that is there while they speak.
    fn pixels(&self, at: Vec2) -> bool {
        let (x, y) = (at.x - 5., at.y - 3.);
        let (a, b, shut) = (x.abs(), y.abs(), self.shut());
        match () {
            _ if b > 2.5 => false,
            _ if self.mood < -0.35 => (-0.1..1.1).contains(&(x + 2. - b)),
            _ if shut > 0.6 => a < 2.5 && (y + 1.).abs() < 0.1,
            _ if shut > 0.2 && y > 0.5 || a < 0.5 && b < 1.5 => false,
            _ if self.mood > 0.35 => a < 3.5 && y <= -0.9 + (x + 3.) * 0.5,
            _ => a + b < 4.5 && a < 3.5,
        }
    }
    fn wave(&self, at: Vec2) -> bool {
        let open = (self.open / 0.4).min(1.);
        let swing = (open * 2.).min(1.) * 3.4 * (1. - at.x.abs() / 4.5).max(0.);
        open > 0.04 && at.x.abs() < 2.5 && (at.y - (swing * (at.x * 1.25 + open * 7.).sin()).round()).abs() < 0.1
    }
    /// How bright something is, by the colors in trace.wgsl.
    fn ink(&self, m: u8) -> f32 {
        // Most of the fur, paler parts and brows: red, orange, brown, grey, black and
        // white, and the green and teal of scales.
        const FURS: [[f32; 3]; 8] = [[0.4, 0.78, 0.2], [0.52, 0.84, 0.26], [0.47, 0.8, 0.22], [0.5, 0.79, 0.24], [0.21, 0.5, 0.37], [0.9, 0.96, 0.56],
            [0.52, 0.82, 0.25], [0.5, 0.83, 0.26]];
        let coat = self.look.coat() as usize;
        let (fur, tone) = (FURS[(coat / 3).min(7)], 0.86 + 0.14 * (coat % 3) as f32);
        match m {
            FUR => fur[0] * tone,
            PALE => fur[1] * tone,
            HAIR => fur[0] * tone * 0.85,
            MARK => fur[2],
            IRIS | GLOW => 1.25,
            RIM => 0.62,
            WHITE => 1.3,
            PINK => 0.66,
            DARK | GLASS | MAW => 0.06,
            UNLIT => 0.13,
            STEEL => [0.44, 0.68, 0.9, 0.24, 0.62, 0.4, 0.42, 0.45][self.look.skull as usize % 8],
            METAL => 0.68,
            // Clothes.
            16 => 0.27,
            _ => 0.6,
        }
    }
    fn body(&self) -> Vec<Placed> {
        // Never quite still, and livelier while they speak.
        let t = self.time;
        let nod = self.open * 0.09;
        let turn = Quat::from_rotation_y(0.34 + 0.07 * (t * 0.43).sin());
        let head = Quat::from_rotation_y(0.2 + 0.12 * (t * 0.61).sin()) * Quat::from_rotation_x(0.03 * (t * 0.9).sin() - nod);
        let act = Act { hair: self.look.style(), dress: self.look.dress(), ..Default::default() };
        let frame = Frame { eye: Vec3::ZERO, trunk: turn, legs: turn };
        let all = figure::pose(&frame, head, &act, GRAIN);
        [0, 1, 11, 12].map(|k| all[k]).to_vec()
    }
    /// What a ray meets.
    fn meet(&self, body: &[Placed], worn: &[Vec<u8>], o: Vec3, d: Vec3) -> Option<Hit> {
        let models = models();
        let mut best: Option<Hit> = None;
        for (k, (at, turn, size, first, grain)) in body.iter().enumerate() {
            let fine = *grain as f32;
            let back = turn.inverse();
            let (mut from, mut dir) = (back * (o - *at) * fine, back * d * fine);
            dir = Vec3::from(dir.to_array().map(|x| if x.abs() < 1e-6 { 1e-6 } else { x }));
            let half = size.as_vec3() * 0.5;
            if k == 0 {
                if let Some(h) = self.features(back * o, dir / fine) {
                    best = Some((h.0, *turn * h.1, h.2));
                }
            }
            let Some((start, mut n)) = slab(from, dir, half) else { continue };
            from += half + dir * start;
            let step = dir.signum().as_ivec3();
            let mut c = from.floor().as_ivec3().clamp(glam::IVec3::ZERO, *size - 1);
            let mut next = (c.as_vec3() + step.max(glam::IVec3::ZERO).as_vec3() - from) / dir;
            let mut t = 0.;
            while c.cmpge(glam::IVec3::ZERO).all() && c.cmplt(*size).all() && best.is_none_or(|b| start + t < b.0) {
                let i = (c.x + size.x * (c.y + size.y * c.z)) as usize;
                let m = match worn.get(k) {
                    Some(w) if first & figure::WORN != 0 => w[i],
                    _ => models[first + i],
                };
                if m != 0 {
                    let far = start + t;
                    let m = if k == 0 { self.mouth(back * (o + d * far), m) } else { m };
                    best = Some((far, *turn * n, m));
                    break;
                }
                t = next.min_element();
                let axis = (0..3).find(|a| next[*a] == t).unwrap_or(0);
                n = Vec3::ZERO;
                n[axis] = -dir[axis].signum();
                c[axis] += step[axis];
                next[axis] += dir[axis].recip().abs();
            }
        }
        best
    }
    /// Lines of light in the box that begins at `at`.
    pub fn draw(&self, c: &mut Canvas, at: [f32; 2], u: f32, tint: Rgba) {
        let body = self.body();
        // What is made for these clothes, once for all rays.
        let worn: Vec<Vec<u8>> = body
            .iter()
            .map(|b| match b.3 & figure::WORN {
                0 => Vec::new(),
                _ => nominal::attire::cells(b.3 & !figure::WORN, b.2.element_product() as usize),
            })
            .collect();
        let light = LIGHT.normalize();
        let tick = (self.time * 14.) as u32;
        let flicker = 0.95 + 0.05 * noise(tick, 1);
        // Now and then a few lines slip.
        let slip = (noise(tick / 2, 2) > 0.95).then(|| (noise(tick / 2, 3) * TALL as f32) as usize);
        let band = (self.time * 0.22).fract() * 1.3 - 0.15;
        let step = STEP * u;
        for y in 0..TALL {
            let high = 1. - (y as f32 + 0.5) / TALL as f32;
            // It fades out at the bottom, where the light comes from.
            let mut power = self.power * flicker * ease(0., 0.2, high);
            power *= 1. + 0.3 * (1. - (high - band).abs() / 0.06).max(0.);
            let edge = self.shown.map_or(0., |s| s * 1.1 - high);
            if self.shown.is_some() && edge < 0. {
                continue;
            }
            let shift = match slip {
                Some(s) if (s..s + 6).contains(&y) => 2.5 * step,
                _ => 0.,
            };
            let mut run: Option<(usize, u32)> = None;
            for x in 0..=WIDE {
                let lit = (x < WIDE).then(|| {
                    let p = Vec2::new(WIDE as f32 * 0.5 - x as f32 - 0.5, TALL as f32 * 0.5 - y as f32 - 0.5) * CELLS;
                    let eye = Vec3::new(0., MIDDLE + 1.5, -FAR);
                    let d = (Vec3::new(p.x, MIDDLE + p.y, 0.) - eye).normalize();
                    let (_, n, m) = self.meet(&body, &worn, eye, d)?;
                    if self.shown.is_none() {
                        // Nobody to be seen yet, only that there is somebody.
                        return Some(0.07 + 0.3 * noise(x as u32 / 2 + 97 * y as u32, tick).powi(2));
                    }
                    let shade = 0.5 + 0.55 * n.dot(light).max(0.);
                    let shade = if matches!(m, GLOW | IRIS | WHITE) { 1. } else { shade };
                    let rim = (1. + n.dot(d)).clamp(0., 1.).powi(2);
                    Some(self.ink(m) * shade + 0.05 + 0.16 * rim + if edge < 0.05 { 0.5 } else { 0. })
                });
                let lit = lit.flatten().map_or(0, |b| ((b * power).min(1.) * 28.).round() as u32);
                if run.is_some_and(|r| r.1 == lit) {
                    continue;
                }
                if let Some((from, b)) = run.filter(|r| r.1 > 0) {
                    let b = b as f32 / 28.;
                    // What is brightest is nearly white.
                    let hot = ((b - 0.7) / 0.3).max(0.) * 0.65;
                    let ink = [0, 1, 2].map(|k| tint[k] + (1. - tint[k]) * hot);
                    let area = Box2 { x: at[0] + from as f32 * step + shift, y: at[1] + y as f32 * step, w: (x - from) as f32 * step, h: step * 0.76 };
                    c.rect(area, 0., [ink[0], ink[1], ink[2], b]);
                }
                run = Some((x, lit));
            }
        }
    }
}
