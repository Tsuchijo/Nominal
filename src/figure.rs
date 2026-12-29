//! What people look like, and how they hold themselves. Only for the eye: what can be
//! hit is in body.rs, and nothing here changes the game.
//!
//! Every piece is described in cells from the joint it turns about, with up along Y and
//! the front along -Z, and then cut into voxels of whatever size.
use crate::body::Frame;
use glam::{IVec3, Quat, Vec3};
use std::f32::consts::{PI, TAU};
/// Voxels to a cell, each way, or SMOOTH. People are made of whole cells, like ships.
pub const GRAIN: i32 = 1;
/// Of half the size.
pub const HALF: i32 = 2;
/// Not in voxels at all, but as a rounded surface through a finer grid.
pub const SMOOTH: i32 = 0;
/// Points of that grid to a cell.
pub const FINE: i32 = 6;
/// How people are drawn in the game. NOMINAL_FIGURES can be fine or smooth, for
/// the other bodies.
pub fn grain() -> i32 {
    static CHOICE: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    *CHOICE.get_or_init(|| match std::env::var("NOMINAL_FIGURES").as_deref() {
        Ok("fine") => HALF,
        Ok("smooth") => SMOOTH,
        _ => GRAIN,
    })
}
/// What a voxel is made of. The colors are in trace.wgsl, and those from CLOTH on depend
/// on who it is. Eyes and mouths are drawn there too, since they are finer than voxels.
mod ink {
    pub const FUR: u8 = 1;
    pub const PALE: u8 = 2;
    pub const DARK: u8 = 4;
    pub const PAD: u8 = 6;
    pub const HAIR: u8 = 7;
    pub const SHELL: u8 = 8;
    pub const METAL: u8 = 9;
    pub const LAMP: u8 = 11;
    pub const CLOTH: u8 = 16;
    pub const TRIM: u8 = 17;
    pub const SUIT: u8 = 19;
    pub const BAND: u8 = 20;
}
use ink::*;
/// How somebody is dressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Livery {
    /// The players, in a suit of this color.
    Crew(u8),
    Raider,
    /// Those who live at a station or fly with the crew.
    Staff,
}
impl Livery {
    /// Its number in trace.wgsl.
    pub fn code(self) -> u32 {
        match self {
            Livery::Crew(suit) => suit as u32,
            Livery::Raider => 8,
            Livery::Staff => 9,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Piece {
    /// With one of the hairstyles.
    Head(u8),
    Torso,
    Tail,
    Upper,
    /// Forearm and hand, one for each side.
    Fore,
    ForeLeft,
    Thigh,
    Shin,
    /// From the ankle, which is off the ground, to the toes.
    Hock,
    Foot,
}
const PIECES: [Piece; 9 + HAIRS as usize] = {
    use Piece::*;
    [Head(0), Head(1), Head(2), Head(3), Head(4), Head(5), Head(6), Head(7), Torso, Tail, Upper, Fore, ForeLeft, Thigh, Shin, Hock, Foot]
};
/// Pieces that somebody is drawn with.
pub const COUNT: usize = 15;
/// Middle of the helmet from the eyes, its outer radius, and that of the visor.
pub const BALL: (Vec3, f32, f32) = (Vec3::new(0., 0.2, 0.7), 6.6, 6.1);
/// Middle of the right eye from the point between both, and its size. They are round and
/// have lids of their own, so trace.wgsl draws them. The head has sockets for them.
pub const EYE: (Vec3, Vec3) = (Vec3::new(2.05, 0.1, -1.95), Vec3::new(1.65, 1.85, 0.95));
/// How much larger the lids are than the eye below them.
pub const LID: f32 = 1.08;
/// How far the opening of the helmet reaches around, as a cosine, and how far down it
/// is tipped, so that there is room for a snout.
pub const OPEN: f32 = 0.42;
pub const TIP: f32 = 0.16;
/// Joints, from the eyes, on the right side.
const SHOULDER: Vec3 = Vec3::new(4.0, -6.4, 0.3);
const HIP: Vec3 = Vec3::new(1.75, -13.4, 0.3);
const RUMP: Vec3 = Vec3::new(0., -12.6, 1.6);
/// Lengths of the limbs, to the wrist and to the ankle, and from there to the toes.
const ARM: (f32, f32) = (4.4, 4.2);
const LEG: (f32, f32) = (5.1, 5.2);
const HOCK: f32 = 3.9;
/// How far that leans back over the toes, standing.
const LEAN: f32 = 0.55;
/// From the joint of the toes to the sole.
const SOLE: f32 = 1.;
fn boxed(p: Vec3, lo: [f32; 3], hi: [f32; 3]) -> bool {
    p.cmpge(lo.into()).all() && p.cmple(hi.into()).all()
}
/// A box with its corners taken off.
fn blob(p: Vec3, middle: [f32; 3], half: [f32; 3], round: f32) -> bool {
    let q = (p - Vec3::from(middle)).abs() - Vec3::from(half) + round;
    q.max(Vec3::ZERO).length() <= round && q.max_element() <= round
}
impl Piece {
    /// The box it is in, in cells.
    fn bounds(self, suited: bool) -> (IVec3, IVec3) {
        let v = IVec3::new;
        match (self, suited) {
            (Piece::Head(MOHAWK), false) => (v(-8, -4, -6), v(8, 10, 9)),
            (Piece::Head(PONYTAIL), false) => (v(-8, -6, -6), v(8, 8, 11)),
            (Piece::Head(MANE), false) => (v(-8, -7, -6), v(8, 8, 8)),
            (Piece::Head(_), false) => (v(-8, -4, -6), v(8, 8, 7)),
            (Piece::Head(_), true) => (v(-7, -8, -7), v(7, 7, 8)),
            (Piece::Torso, false) => (v(-5, -15, -4), v(5, -2, 3)),
            (Piece::Torso, true) => (v(-6, -15, -4), v(6, -4, 7)),
            (Piece::Tail, _) => (v(-2, -2, 0), v(2, 2, 6)),
            (Piece::Upper, _) => (v(-2, -6, -2), v(2, 2, 2)),
            (Piece::Fore | Piece::ForeLeft, _) => (v(-3, -9, -2), v(3, 2, 2)),
            (Piece::Thigh, _) => (v(-3, -8, -3), v(3, 3, 3)),
            (Piece::Shin, _) => (v(-3, -8, -3), v(3, 3, 3)),
            (Piece::Hock, _) => (v(-2, -6, -2), v(2, 2, 2)),
            (Piece::Foot, _) => (v(-2, -2, -4), v(2, 2, 2)),
        }
    }
    fn look(self, p: Vec3, suited: bool, grain: i32) -> u8 {
        let a = Vec3::new(p.x.abs(), p.y, p.z);
        match self {
            Piece::Head(h) if suited => helmet(p).or_else(|| face(a, p, true, grain, h)).unwrap_or(0),
            Piece::Head(h) => face(a, p, false, grain, h).unwrap_or(0),
            Piece::Torso if suited => pack(a, p),
            Piece::Torso => jumpsuit(a, p),
            Piece::Tail => {
                // Thickest past the middle, and pale at the tip.
                let thick = 0.75 + 0.7 * (p.z / 5. * PI).sin().max(0.);
                let whole = p.x.abs().max(p.y.abs()) <= thick && (0. ..5.).contains(&p.z);
                match (whole, suited) {
                    (false, _) => 0,
                    (_, true) if p.z > 4. => BAND,
                    (_, true) => SUIT,
                    _ if p.z > 3.6 => PALE,
                    _ => FUR,
                }
            }
            Piece::Upper => match suited {
                true if !blob(p, [0., -2.1, 0.], [1.75, 3.1, 1.75], 0.7) => 0,
                true if (-2.6..-1.4).contains(&p.y) => BAND,
                true => SUIT,
                _ if !blob(p, [0., -2.1, 0.], [1.25, 2.9, 1.25], 0.45) => 0,
                _ => CLOTH,
            },
            Piece::ForeLeft => Piece::Fore.look(Vec3::new(-p.x, p.y, p.z), suited, grain),
            Piece::Fore => match suited {
                // Gloves, with a ring at the wrist.
                true if a.x.max(p.z.abs()) <= 1.75 && (-4.1..-3.4).contains(&p.y) => METAL,
                true if grain == SMOOTH && hand(p, 0.14).is_some() => BAND,
                true if grain != SMOOTH && blob(p, [0., -5.6, 0.], [1.5, 1.6, 1.5], 0.5) && p.y < -4. => BAND,
                true if blob(p, [0., -1.6, 0.], [1.6, 2.4, 1.6], 0.5) => SUIT,
                true => 0,
                _ if blob(p, [0., -0.9, 0.], [1.2, 1.7, 1.2], 0.4) => match p.y < -2. {
                    true => TRIM,
                    false => CLOTH,
                },
                _ if grain == SMOOTH => match limb(p - Vec3::NEG_Y * 1.5, 2.6, 0.95, 0.72, grain) {
                    true => FUR,
                    false => hand(p, 0.).unwrap_or(0),
                },
                _ => paw(p),
            },
            Piece::Thigh => match suited {
                true if limb(p, LEG.0, 2.1, 1.75, grain) => SUIT,
                false if limb(p, LEG.0, 1.85, 1.35, grain) => CLOTH,
                _ => 0,
            },
            Piece::Shin => match suited {
                true if blob(p, [0., -0.2, -1.3], [1.3, 1.1, 0.8], 0.3) => BAND,
                true if limb(p, LEG.1, 1.75, 1.5, grain) => match p.y < -4.4 {
                    true => METAL,
                    false => SUIT,
                },
                true => 0,
                // The jumpsuit goes down to the ankle and no farther.
                _ if p.y < -4.4 && p.y > -5.5 && a.x.max(p.z.abs()) < 1.2 => TRIM,
                _ if limb(p, LEG.1 - 0.4, 1.4, 1., grain) => CLOTH,
                _ if limb(p, LEG.1, 0.9, 0.9, grain) => FUR,
                _ => 0,
            },
            Piece::Hock => match suited {
                true if limb(p, HOCK, 1.45, 1.35, grain) => match p.y > -1. {
                    true => METAL,
                    false => BAND,
                },
                false if limb(p, HOCK, 0.95, 0.85, grain) => FUR,
                // A bit of fluff at the heel.
                false if tuft(p, [0., 0., 0.4], [0., 0.9, 1.9], 0.8) => FUR,
                _ => 0,
            },
            Piece::Foot => foot(p, suited, grain),
        }
    }
}
/// The bare hand at the end of an arm: a palm, three fingers and a thumb. The palm is at
/// the back, which is below when the arm reaches out.
fn paw(p: Vec3) -> u8 {
    if blob(p, [0., -3., 0.], [0.85, 1.2, 0.85], 0.2) {
        return FUR;
    }
    let palm = blob(p, [0., -4.8, 0.], [1.25, 1., 0.9], 0.3);
    // Gaps between the fingers.
    let finger = p.y > -7. && p.y < -5.6 && p.z.abs() < 0.8 && p.x.abs() < 1.5;
    let finger = finger && (p.x.abs() < 0.5 || p.x.abs() > 1.) && (p.x.abs() < 0.5 || p.y > -6.5);
    match (palm, finger) {
        (true, _) if p.z > 0.5 && p.x.abs() < 0.8 && p.y > -5.4 => PAD,
        (_, true) if p.z > 0.2 && p.y < -6. => PAD,
        (false, false) => 0,
        _ => FUR,
    }
}
/// A part of a limb that hangs down from its joint, with its width at both ends.
fn limb(p: Vec3, long: f32, top: f32, low: f32, grain: i32) -> bool {
    let s = (-p.y / long).clamp(0., 1.);
    let wide = top + (low - top) * s;
    let past = (p.y + long * s).abs();
    match grain == SMOOTH {
        true => Vec3::new(p.x, past, p.z).length() <= wide,
        false => p.x.abs().max(p.z.abs()) <= wide && p.x.abs() + p.z.abs() <= wide * 1.7 && past <= wide * 0.6,
    }
}
/// A bar with round ends.
fn bar(p: Vec3, a: [f32; 3], b: [f32; 3], wide: f32) -> bool {
    let (a, b) = (Vec3::from(a), Vec3::from(b));
    let s = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0., 1.);
    p.distance(a.lerp(b, s)) <= wide
}
/// The right hand of the smooth model, with the palm to the back and somewhat curled:
/// three fingers of two joints and a thumb. Gloves are thicker.
fn hand(p: Vec3, more: f32) -> Option<u8> {
    let palm = round(p, [0., -4.95, 0.], [1.3 + more, 1.25 + more, 0.72 + more], 2.4);
    let fingers = [(-1., 1.35, -0.12), (0., 1.6, 0.), (1., 1.25, 0.14)];
    let tips = fingers.map(|(x, long, out)| {
        let knuckle = [x * 0.88, -5.7, -0.1];
        let middle = [x * 0.98 + out, -5.7 - long * 0.62, 0.];
        let tip = [x + out, -5.7 - long * 1.15, 0.5];
        let on = bar(p, knuckle, middle, 0.44 + more) || bar(p, middle, tip, 0.4 + more);
        (on, p.distance(tip.into()) < 0.62 && p.z > 0.55)
    });
    let thumb = bar(p, [-0.9, -4.5, 0.], [-1.65, -5.4, 0.2], 0.46 + more)
        || bar(p, [-1.65, -5.4, 0.2], [-1.75, -6.2, 0.5], 0.4 + more);
    if !palm && !thumb && !tips.iter().any(|t| t.0) {
        return None;
    }
    let pad = p.z > 0.38 && round(p, [0.05, -5., 0.6], [0.8, 0.62, 0.6], 2.);
    let ball = p.z > 0.55 && p.distance(Vec3::new(-1.75, -6.2, 0.5)) < 0.6;
    Some(if pad || ball || tips.iter().any(|t| t.0 && t.1) { PAD } else { FUR })
}
/// Toes flat on the ground, from the joint at the end of the hock.
fn foot(p: Vec3, suited: bool, grain: i32) -> u8 {
    if suited {
        return match blob(p, [0., 0., -0.8], [1.75, 0.98, 2.4], 0.6) {
            false => 0,
            true if p.y < -0.6 => DARK,
            true => BAND,
        };
    }
    if grain == SMOOTH {
        let ball = round(p, [0., -0.2, -0.3], [1.4, 0.8, 1.4], 2.3);
        let toes = [(-1., 1.9), (0., 2.3), (1., 1.9)];
        let on = |(x, z): (f32, f32)| {
            let toe = round(p, [x * 0.92, -0.35, -z + 0.5], [0.6, 0.65, 1.15], 2.2);
            (toe, toe && p.y < -0.62 && p.z < -z + 0.6)
        };
        let toes = toes.map(on);
        let pad = ball && p.y < -0.62 && p.x.abs() < 0.85 && (-0.9..0.6).contains(&p.z);
        return match ball || toes.iter().any(|t| t.0) {
            false => 0,
            true if pad || toes.iter().any(|t| t.1) => PAD,
            true => FUR,
        };
    }
    let whole = blob(p, [0., -0.25, -0.4], [1.4, 0.75, 1.5], 0.3);
    let toes = p.z < -1.6 && p.z > -3.1 && p.y > -1. && p.y < 0.1 && p.x.abs() < 1.5;
    let toes = toes && (p.x.abs() < 0.5 || p.x.abs() > 1.) && (p.x.abs() < 0.5 || p.z > -2.6);
    match (whole, toes) {
        (false, false) => 0,
        // Pads on the sole, with fur between them.
        (_, true) if p.y < -0.5 => PAD,
        (true, _) if p.y < -0.5 && p.x.abs() < 1. && (-1.1..0.6).contains(&p.z) => PAD,
        _ => FUR,
    }
}
fn jumpsuit(a: Vec3, p: Vec3) -> u8 {
    // Fluff that does not fit into the collar.
    if tuft(a, [0., -4.4, -1.], [0.2, -6.6, -3.], 1.2) || tuft(a, [1., -4.2, -0.8], [1.7, -5.6, -2.8], 0.9) {
        return PALE;
    }
    // A short neck, in an open collar.
    if boxed(a, [0., -6., -1.2], [1.3, -2.2, 1.6]) && !(a.x > 1. && p.z.abs() > 1.) {
        return FUR;
    }
    // Narrower at the waist.
    let taper = 3.3 - 0.5 * (1. - ((p.y + 11.2) / 1.8).abs()).max(0.);
    let chest = blob(p, [0., -9.2, 0.2], [taper, 4.6, 1.9], 0.6);
    if boxed(a, [0., -5.4, -1.8], [2.3, -4.1, 2.1]) {
        // The collar is open at the throat.
        return if a.x < 0.6 && p.z < -1. { FUR } else { TRIM };
    }
    if !chest {
        return 0;
    }
    let front = p.z < -1.2;
    match p.y {
        y if (-12.6..-11.6).contains(&y) => match front && a.x < 0.6 {
            true => METAL,
            false => TRIM,
        },
        // Down the front to the belt.
        y if front && a.x < 0.3 && y > -11.6 => TRIM,
        _ => CLOTH,
    }
}
fn pack(a: Vec3, p: Vec3) -> u8 {
    let ring = Vec3::new(p.x, 0., p.z - 0.4).length();
    match p.y {
        // Rings at the neck.
        y if (-6.3..-5.4).contains(&y) && ring < 4.1 => return METAL,
        y if y >= -5.4 => return 0,
        _ => {}
    }
    // Life support on the back.
    if blob(p, [0., -9.2, 4.3], [3.4, 3.9, 1.9], 0.5) {
        return match a.x > 2.4 || p.y < -12. {
            true => METAL,
            false => SHELL,
        };
    }
    // Controls on the chest.
    if blob(p, [0., -8.9, -2.7], [1.9, 1.1, 0.8], 0.2) {
        let lamp = p.z < -3. && (-8.9..-8.2).contains(&p.y);
        return match (lamp, p.x) {
            (true, x) if (-1.5..-0.9).contains(&x) => LAMP,
            (true, x) if (0.4..1.5).contains(&x) => BAND,
            _ => SHELL,
        };
    }
    if !blob(p, [0., -9.8, 0.3], [3.8, 4.4, 2.4], 0.8) {
        return 0;
    }
    match p.y {
        y if (-12.9..-12.).contains(&y) => BAND,
        _ => SUIT,
    }
}
/// The shell of the helmet, open in front.
fn helmet(p: Vec3) -> Option<u8> {
    let q = p - BALL.0;
    let r = q.length();
    if !(BALL.1 - 0.75..=BALL.1).contains(&r) || p.y < -6. {
        return None;
    }
    let ahead = Vec3::new(0., -TIP, -1.).normalize().dot(q / r);
    match ahead {
        a if a > OPEN => None,
        a if a > OPEN - 0.13 => Some(METAL),
        // A stripe over the top.
        _ if q.x.abs() < 0.8 && q.y > 0. => Some(BAND),
        _ => Some(SHELL),
    }
}
/// A pointed bit of fur, from its root to its tip.
fn tuft(p: Vec3, root: [f32; 3], tip: [f32; 3], wide: f32) -> bool {
    let (root, tip) = (Vec3::from(root), Vec3::from(tip));
    let way = tip - root;
    let s = (p - root).dot(way) / way.length_squared();
    (-0.3..=1.).contains(&s) && (p - root - way * s).length() <= wide * (1. - s.max(0.)).powf(0.8)
}
/// Between a ball and a box.
fn round(p: Vec3, middle: [f32; 3], half: [f32; 3], n: f32) -> bool {
    let q = ((p - Vec3::from(middle)) / Vec3::from(half)).abs();
    q.x.powf(n) + q.y.powf(n) + q.z.powf(n) <= 1.
}
/// Somewhere from 0 to 1, the same for every voxel each time.
fn speck(p: Vec3) -> f32 {
    let v = (p * 2.).floor().as_ivec3();
    let mut h = (v.x.wrapping_mul(374761393) ^ v.y.wrapping_mul(668265263) ^ v.z.wrapping_mul(1274126177)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1103515245);
    ((h ^ (h >> 16)) & 1023) as f32 / 1023.
}
/// Hairstyles, in the order that wardrobe.rs names them.
pub const HAIRS: u32 = 8;
const MOHAWK: u8 = 1;
const PONYTAIL: u8 = 3;
const MANE: u8 = 5;
/// The hair on top of a head, and what is tied around it.
fn hair(style: u8, a: Vec3, p: Vec3) -> Option<u8> {
    let any = |all: &[([f32; 3], [f32; 3], f32)]| all.iter().any(|t| tuft(p, t.0, t.1, t.2));
    let ball = |x: f32, y: f32, z: f32, r: f32| p.distance(Vec3::new(x, y, z)) <= r;
    // A lock from one place to another, as thick everywhere.
    let lock = |from: Vec3, to: Vec3, r: f32| {
        let way = to - from;
        let s = ((p - from).dot(way) / way.length_squared()).clamp(0., 1.);
        p.distance(from + way * s) <= r
    };
    // A bit of a fringe, for those with the rest of it tied up.
    let fringe = any(&[([0.8, 3.4, -1.2], [2.1, 2.8, -3.4], 1.), ([-0.6, 3.4, -1.4], [-1.6, 2.7, -3.5], 1.)]);
    let there = match style {
        // A crest that falls over the forehead.
        0 => any(&[
            ([0.1, 3.4, -0.6], [0.9, 6.7, -1.5], 1.3),
            ([-0.9, 3.5, 0.2], [-1.9, 6., 0.1], 1.2),
            ([0.9, 3.4, 1.2], [1.9, 5.6, 2.1], 1.2),
            ([0.2, 3.3, -1.6], [0.5, 2., -3.9], 1.1),
            ([-1., 3.3, -1.5], [-1.5, 2.6, -3.5], 1.),
            ([1.2, 3.3, -1.4], [2.1, 2.7, -3.3], 0.9),
        ]),
        // A mohawk, highest at the front and lower toward the neck.
        MOHAWK => {
            let (y, z) = (p.y - 0.3, p.z - 0.9);
            let around = z.atan2(y);
            let tall = 7.6 - 0.9 * around.max(0.) + 0.8 * (around * 7.).cos();
            a.x <= 1. && (-0.8..2.3).contains(&around) && y.hypot(z) <= tall
        }
        // Swept over to one side, with a fringe over the brow there.
        2 => any(&[
            ([2.4, 3.8, -1.9], [-5.6, 2.4, -3.4], 1.9),
            ([2.4, 4.6, -0.8], [-5.4, 5.6, -3.], 2.3),
            ([2., 4.6, 1.2], [-4.4, 7.2, -0.4], 2.1),
            ([1.2, 4., 2.8], [-3.6, 5.8, 3.4], 1.8),
        ]),
        PONYTAIL => {
            let (tie, bow, end) = (Vec3::new(0., 3.4, 4.6), Vec3::new(0., 4., 7.4), Vec3::new(0., -2.6, 8.8));
            if (4.9..5.9).contains(&p.z) && lock(tie, bow, 1.5) {
                return Some(TRIM);
            }
            lock(tie, bow, 1.2) || lock(bow, end, 1.7) || tuft(p, end.into(), [0., -5.4, 8.2], 1.7) || fringe
        }
        // A knot on top.
        4 => {
            if (4.2..5.).contains(&p.y) && p.with_y(0.).distance(Vec3::new(0., 0., 1.4)) <= 1.5 {
                return Some(TRIM);
            }
            ball(0., 5.9, 1.4, 1.95) || fringe
        }
        // Plenty of it, all around the face.
        MANE => {
            let ragged = 0.9 * (p.x * 1.7).sin() * (p.y * 1.9 + p.z).cos();
            let half = [5.7 + ragged, 5.2 + ragged, 3.9 + ragged];
            p.z > -0.4 && round(p, [0., -0.4, 2.6], half, 2.2) || fringe
        }
        // Curls.
        6 => [
            (0., 4.5, -1.7, 1.5), (2., 4., -1.9, 1.3), (-2., 4., -1.9, 1.3), (1.1, 5.3, 0.1, 1.6),
            (-1.2, 5.2, 0.3, 1.6), (0.2, 5.2, 2.2, 1.7), (2.2, 4.3, 3., 1.4), (-2.2, 4.3, 3., 1.4),
            (0.8, 3.6, 4.3, 1.5), (-1.2, 2.8, 4.6, 1.5),
        ]
        .iter()
        .any(|b| ball(b.0, b.1, b.2, b.3)),
        // Kept short.
        _ => false,
    };
    there.then_some(FUR)
}
/// `a` is the same place with both sides folded onto one.
fn face(a: Vec3, p: Vec3, suited: bool, grain: i32, style: u8) -> Option<u8> {
    // Nothing sticks out through the helmet.
    if suited && p.distance(BALL.0) > BALL.1 - 1.2 {
        return None;
    }
    // The snout is short, and gets narrower toward the nose, which trace.wgsl draws.
    let t = ((-2. - p.z) / 2.).clamp(0., 1.);
    let q = Vec3::new(a.x / (2.1 - 0.75 * t), (p.y + 1.85) / (1.25 - 0.3 * t), 0.);
    if p.z > -4.1 && p.z < 0. && q.x.powf(2.6) + q.y.abs().powf(2.6) <= 1. {
        return Some(if p.y < -1.6 { PALE } else { FUR });
    }
    // A chin with a full lower lip, which the mouth is drawn on.
    if round(p, [0., -2.35, -3.45], [1.15, 0.68, 0.7], 2.8) {
        return Some(PALE);
    }
    // Two shades that are nearly the same, so that it looks soft.
    let fur = if grain != SMOOTH && speck(p) > 0.82 { HAIR } else { FUR };
    if !suited {
        // Large ears that lean out to the sides, open toward the front.
        let (base, tip) = (Vec3::new(2.3, 2., 0.9), Vec3::new(6.9, 7., 1.3));
        let along = (tip - base).truncate();
        let from = (a - base).truncate();
        let s = from.dot(along) / along.length_squared();
        let off = (from - along * s).length();
        let wide = 2.2 * (1. - s) * (0.75 + 1.1 * s) + 0.1;
        // Fluff inside of them.
        if tuft(a, [2.7, 2.4, 0.2], [4.9, 4.4, -0.5], 0.85) {
            return Some(PALE);
        }
        if (0. ..=1.).contains(&s) && off <= wide && (p.z - 1.).abs() < 0.9 - 0.35 * s {
            let inner = p.z < 0.8 && off < wide - 0.6 && s < 0.82;
            return Some(if inner { PAD } else { fur });
        }
    }
    // Room for the eyes, with a brow over them.
    // There is more of it above, for the lid and its lashes.
    let q = (a - EYE.0) / EYE.1;
    let room = if q.y > 0. { 1.09 } else { 0.98 };
    if q.length() < room && p.z < EYE.0.z + 0.6 {
        return None;
    }
    if round(a, [2., 1.95, -1.5], [2., 0.75, 1.5], 2.3) {
        return Some(fur);
    }
    let fuzz = if grain == 2 && p.z > -1. { 0.2 * speck(p) } else { 0. };
    let half = [4.1 + fuzz, 3.9 + fuzz, 3.9 + fuzz];
    let head = round(p, [0., 0.3, 0.9], half, 2.5);
    // Tufts: cheeks, then the sides and the back. What is on top is up to them.
    if tuft(a, [3., -1.2, 0.3], [5.7, -2.7, 0.7], 1.5) {
        return Some(PALE);
    }
    let sides = [
        ([3.2, 0., 1.2], [5.4, -0.9, 2.2], 1.2),
        ([2.4, 2.8, 2.4], [3.9, 3., 4.6], 1.2),
        ([1.8, 0.8, 3.6], [2.5, 0.1, 5.8], 1.4),
        ([1.4, -1.6, 3.2], [1.7, -3.4, 4.8], 1.3),
    ];
    let middle = [
        ([0., 2.4, 3.6], [0.2, 2.5, 6.4], 1.4),
        ([0., -0.8, 3.8], [-0.2, -2.2, 6.2], 1.4),
    ];
    let own = |q: Vec3| move |t: &([f32; 3], [f32; 3], f32)| tuft(q, t.0, t.1, t.2);
    if let Some(ink) = hair(style, a, p) {
        return Some(if ink == FUR { fur } else { ink });
    }
    if sides.iter().any(own(a)) || middle.iter().any(own(p)) {
        return Some(fur);
    }
    head.then_some(match p.y < -1.7 && p.z < 1. {
        true => PALE,
        false => fur,
    })
}
/// Size of a piece in voxels, and where it begins among `models`.
fn place(piece: Piece, suited: bool, grain: i32) -> (IVec3, usize) {
    let mut at = 0;
    for coat in [false, true] {
        for p in PIECES {
            let (lo, hi) = p.bounds(coat);
            let size = (hi - lo) * if grain == SMOOTH { FINE } else { grain };
            if (p, coat) == (piece, suited) {
                return (size, at);
            }
            // Smooth ones have as many bytes again.
            let each = if grain == SMOOTH { 2 } else { 1 };
            at += (size.element_product() as usize).next_multiple_of(4) * each;
        }
    }
    unreachable!()
}
/// Bytes of all models of one kind.
pub fn bytes(grain: i32) -> usize {
    let (size, at) = place(Piece::Foot, true, grain);
    let each = if grain == SMOOTH { 2 } else { 1 };
    at + (size.element_product() as usize).next_multiple_of(4) * each
}
/// Where the models of one kind begin among all of them.
pub fn first(grain: i32) -> usize {
    match grain {
        1 => 0,
        SMOOTH => bytes(1) + bytes(2),
        _ => bytes(1),
    }
}
/// All models, with the smooth ones only if they are asked for.
pub fn atlas(smooth: bool) -> Vec<u8> {
    let mut out = [models(1), models(2)].concat();
    if smooth {
        out.extend(models(SMOOTH));
    }
    out
}
pub fn models(grain: i32) -> Vec<u8> {
    let mut out = Vec::new();
    let fine = if grain == SMOOTH { FINE } else { grain };
    for suited in [false, true] {
        for piece in PIECES {
            let (lo, hi) = piece.bounds(suited);
            let size = (hi - lo) * fine;
            let from = out.len();
            for z in 0..size.z {
                for y in 0..size.y {
                    for x in 0..size.x {
                        let p = (IVec3::new(x, y, z).as_vec3() + 0.5) / fine as f32;
                        out.push(piece.look(lo.as_vec3() + p, suited, grain));
                    }
                }
            }
            out.resize(out.len().next_multiple_of(4), 0);
            if grain == SMOOTH {
                let soft = soften(&out[from..], size);
                out.extend(soft);
                out.resize(out.len().next_multiple_of(4), 0);
            }
        }
    }
    out
}
/// How much there is around every point, from 0 to 255. Halfway is the surface.
fn soften(cells: &[u8], size: IVec3) -> Vec<u8> {
    let n = size.element_product() as usize;
    let mut now: Vec<f32> = cells[..n].iter().map(|c| (*c != 0) as u8 as f32).collect();
    let steps = [(1, size.x), (size.x, size.y), (size.x * size.y, size.z)];
    for (step, long) in steps {
        for _ in 0..2 {
            let was = now.clone();
            for (i, v) in now.iter_mut().enumerate() {
                let at = i as i32 / step % long;
                let near = |k: i32| match (0..long).contains(&(at + k)) {
                    true => was[(i as i32 + k * step) as usize],
                    false => 0.,
                };
                *v = (near(-1) + near(0) + near(1)) / 3.;
            }
        }
    }
    now.into_iter().map(|v| (v * 255.) as u8).collect()
}
/// How far eyes are closed at a time: they blink every few seconds.
pub fn blink(time: f32) -> f32 {
    let t = time.rem_euclid(4.3) / 0.1 - 1.;
    (1.3 - t.abs() * 1.3).clamp(0., 1.)
}
/// How far a mouth is open while somebody speaks.
pub fn speak(time: f32) -> f32 {
    let word = 0.55 + 0.45 * (time * 2.3).sin();
    (time * 9.).sin().abs() * word
}
/// Colors of fur: red, orange, brown, grey, black and white. Each comes in three shades.
/// They are in trace.wgsl.
pub const FURS: u32 = 6;
/// Light brown.
pub const TAWNY: u32 = 2 * 3 + 2;
fn mixed(mut x: u32) -> u32 {
    x = (x ^ (x >> 16)).wrapping_mul(0x7fea_b52d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}
/// The fur of somebody without a name. It is the same on every screen.
pub fn fur(seed: u32, id: u32) -> u32 {
    mixed(mixed(seed) ^ id.wrapping_mul(104_729)) % (3 * FURS)
}
/// The fur of either player. They never have the same color.
pub fn fur_of_player(seed: u32, id: u32) -> u32 {
    let first = fur(seed, 0);
    if id % 2 == 0 {
        return first;
    }
    let other = mixed(seed ^ 0x5eed);
    let color = (first / 3 + 1 + other % (FURS - 1)) % FURS;
    3 * color + (other >> 8) % 3
}
/// Somebody with a name always looks the same.
pub fn fur_of_name(name: &str) -> u32 {
    let sum = name.bytes().fold(7, |k: u32, b| mixed(k ^ b as u32));
    sum % (3 * FURS)
}
/// The hairstyle of somebody without a name.
pub fn hair_of(seed: u32, id: u32) -> u8 {
    (mixed(mixed(seed ^ 0x4a17) ^ id.wrapping_mul(104_729)) % HAIRS) as u8
}
/// And of somebody with one.
pub fn hair_of_name(name: &str) -> u8 {
    (name.bytes().fold(3, |k: u32, b| mixed(k ^ b as u32)) % HAIRS) as u8
}
/// What is on the tag of somebody called this: the last of their names.
pub fn tag(name: &str) -> &str {
    let last = name.split_whitespace().last().unwrap_or("");
    last.get(..12).unwrap_or(last)
}
/// What station people are called whom no scenario has named.
pub fn stand_in(seed: u32, id: u32) -> &'static str {
    const NAMES: [&str; 16] = [
        "ABARA", "BECK", "CORTEZ", "DUNN", "EKLUND", "FARROW", "GRIGG", "HOLT", "IMAI", "JOSHI",
        "KOVAC", "LINDE", "MORROW", "NKOSI", "ORTIZ", "REYES",
    ];
    NAMES[(mixed(seed ^ 0x7a6) as usize).wrapping_add(id as usize) % NAMES.len()]
}
/// What somebody is doing, as far as it shows.
#[derive(Clone, Copy, Debug)]
pub struct Act {
    /// Seconds, which are different for everybody, and how far along a walk is, in turns.
    pub time: f32,
    pub stride: f32,
    /// Speed over the ship, in its axes and cells per second.
    pub speed: Vec3,
    /// Cells from the eyes to the floor, for somebody with their feet on it.
    pub floor: Option<f32>,
    /// How far they have left that floor: 0 with their weight on it, 1 in the air.
    pub lift: f32,
    /// Speed away from the floor of somebody who jumps or falls. None when afloat.
    pub rise: Option<f32>,
    /// How far along the slow kick of somebody afloat is, in radians.
    pub kick: f32,
    /// At a desk, with what they do there from -1 to 1: push and turn, across and ahead.
    pub sit: Option<[f32; 4]>,
    /// Strapped in with nothing to do.
    pub idle: bool,
    /// How far the eyes are closed, and what the brows say: 1 is anger and -1 is pain.
    pub shut: f32,
    pub mood: f32,
    /// How far the mouth is open.
    pub open: f32,
    /// Where the right hand holds something, and the left one.
    pub hold: [Option<Vec3>; 2],
    pub limp: bool,
    pub suited: bool,
    pub hair: u8,
}
impl Default for Act {
    fn default() -> Self {
        Self {
            time: 0.,
            stride: 0.,
            speed: Vec3::ZERO,
            floor: None,
            lift: 0.,
            rise: None,
            kick: 0.,
            sit: None,
            idle: false,
            shut: 0.,
            mood: 0.,
            open: 0.,
            hold: [None; 2],
            limp: false,
            suited: false,
            hair: 0,
        }
    }
}
/// Cells that a foot goes forward and back, at a speed.
pub fn pace(speed: f32) -> f32 {
    (speed * 0.11).min(5.)
}
/// How much somebody afloat streams along behind their head, 0 to 1.
pub fn rush(speed: f32) -> f32 {
    (speed / 70.).min(1.)
}
/// How quickly they kick, in radians per second. This has to be added up over time:
/// multiplied by it, any change of speed would be a burst of kicks.
pub fn kicking(speed: f32) -> f32 {
    1.1 + 1.6 * rush(speed)
}
/// A limb of a trunk turned like `t` that goes along `way`. It turns there the shortest
/// way from hanging down, so it never spins around itself.
fn along(way: Vec3, t: Quat) -> Quat {
    let way = way.normalize_or(t * Vec3::NEG_Y);
    (Quat::from_rotation_arc(t * Vec3::NEG_Y, way) * t).normalize()
}
/// Bend a limb so that its end gets to a place, or as near as it goes. Gives the joint
/// in the middle and the end.
fn reach(from: Vec3, to: Vec3, (upper, lower): (f32, f32), bend: Vec3) -> (Vec3, Vec3) {
    let way = to - from;
    let far = way.length().clamp((upper - lower).abs() + 0.8, upper + lower - 0.02);
    let way = way.normalize_or(Vec3::NEG_Y);
    let along = (upper * upper - lower * lower + far * far) / (2. * far);
    let out = (upper * upper - along * along).max(0.).sqrt();
    let side = bend.reject_from_normalized(way);
    let side = side.normalize_or(way.any_orthonormal_vector());
    (from + way * along + side * out, from + way * far)
}
/// A piece in place: the middle of its voxels, its turn, its size in voxels and where
/// its model begins.
pub type Placed = (Vec3, Quat, IVec3, usize);
/// Every piece of somebody, the head first.
pub fn pose(f: &Frame, head: Quat, act: &Act, grain: i32) -> [Placed; COUNT] {
    let put = |piece: Piece, joint: Vec3, turn: Quat| -> Placed {
        let (lo, hi) = piece.bounds(act.suited);
        let (size, at) = place(piece, act.suited, grain);
        (joint + turn * ((lo + hi).as_vec3() * 0.5), turn, size, at)
    };
    let t = f.trunk;
    let world = |p: Vec3| f.eye + t * p;
    let sway = |rate: f32, shift: f32| match act.limp {
        true => 0.,
        false => (act.time * rate + shift).sin(),
    };
    let mut out = [put(Piece::Head(act.hair), f.eye, head); COUNT];
    out[1] = put(Piece::Torso, f.eye, t);
    // Share of the weight that is on the feet.
    let weight = act.floor.map_or(0., |_| 1. - act.lift.clamp(0., 1.));
    let weight = weight * weight * (3. - 2. * weight);
    let wag = 0.3 * sway(1.7, 0.) + 0.25 * (act.stride * TAU).sin() * weight;
    let lift = if act.sit.is_some() { -0.9 } else { -0.45 + 0.1 * sway(0.8, 1.) };
    let tail = t * Quat::from_rotation_y(wag) * Quat::from_rotation_x(lift);
    out[2] = put(Piece::Tail, world(RUMP), tail);
    let speed = t.inverse() * act.speed;
    let rush = rush(speed.length());
    // In a jump, 1 on the way up and 0 on the way down.
    let up = act.rise.map(|r| (0.5 + r / 40.).clamp(0., 1.));
    for (k, side) in [(0, 1.), (1, -1.)] {
        let own = |v: Vec3| Vec3::new(v.x * side, v.y, v.z);
        // Legs first.
        let hip = world(own(HIP));
        let half = 0.5 * k as f32;
        // Which way the knee goes, the ankle, the way from there to the toes, and the
        // turn of the foot. First off the floor:
        let mut leg = {
            let (hips, knees, ankles, apart) = if act.sit.is_some() {
                (1.42, 1.75, LEAN + 0.33, 0.06)
            } else if let Some(up) = up {
                // One knee goes up in a jump. Both legs reach for the floor after that.
                let (hips, knees) = if k == 0 { (1.05, 1.45) } else { (0.05, 0.6) };
                let hips = 0.5 + 0.1 * side + (hips - 0.5 - 0.1 * side) * up;
                let knees = 0.85 + (knees - 0.85) * up;
                (hips, knees, knees - hips + LEAN + 0.25, 0.08)
            } else {
                // The way a body rests with nothing pulling on it, with a slow kick, and
                // straighter at speed.
                let kick = if act.limp { 0. } else { (act.kick + half * TAU).sin() };
                let bent = 1. - 0.75 * rush;
                (0.72 * bent + 0.16 * kick, 1.35 * bent + 0.2 - 0.14 * kick, 0.95 * bent + 0.1, 0.1)
            };
            let base = match act.sit {
                Some(_) => t,
                None => f.legs,
            };
            let thigh = base * Quat::from_rotation_z(side * apart) * Quat::from_rotation_x(hips);
            let knee = thigh * Vec3::NEG_Y * LEG.0;
            let shin = thigh * Quat::from_rotation_x(-knees);
            let hock = shin * Quat::from_rotation_x(ankles);
            let sole = match act.sit {
                Some(_) => t,
                None => hock * Quat::from_rotation_x(-LEAN - 0.35),
            };
            (knee.normalize(), hip + knee + shin * Vec3::NEG_Y * LEG.1, hock * Vec3::NEG_Y, sole)
        };
        // Then on it, and anywhere in between.
        if let Some(floor) = act.floor.filter(|_| act.sit.is_none()) {
            let turn = (act.stride + half) * TAU;
            let step = pace(speed.with_y(0.).length());
            let way = speed.with_y(0.).normalize_or_zero();
            let rise = turn.sin().max(0.) * step * 0.45;
            let toes = own(Vec3::new(1.9, SOLE - floor + rise, -0.7)) - way * turn.cos() * step;
            // On the way forward the heel comes up and the toes hang.
            let lift = turn.sin().max(0.) * (step / 5.);
            let hock = Quat::from_rotation_x(LEAN + 0.55 * lift);
            let ankle = world(toes + hock * Vec3::Y * HOCK);
            let sole = t * Quat::from_rotation_x(-0.6 * lift);
            leg.0 = leg.0.lerp(t * own(Vec3::new(0.12, 0., -1.)), weight);
            leg.1 = leg.1.lerp(ankle, weight);
            // The ankle may not get all the way there.
            let (_, end) = reach(hip, leg.1, LEG, leg.0);
            leg.2 = leg.2.lerp((world(toes) - end).normalize_or(t * Vec3::NEG_Y), weight);
            leg.3 = leg.3.slerp(sole, weight);
        }
        let (bend, ankle, down, sole) = leg;
        let (knee, ankle) = reach(hip, ankle, LEG, bend);
        let toes = ankle + down.normalize_or(t * Vec3::NEG_Y) * HOCK;
        out[3 + k] = put(Piece::Thigh, hip, along(knee - hip, t));
        out[5 + k] = put(Piece::Shin, knee, along(ankle - knee, t));
        out[7 + k] = put(Piece::Hock, ankle, along(toes - ankle, t));
        out[9 + k] = put(Piece::Foot, toes, sole);
        // Then arms.
        let shoulder = world(own(SHOULDER));
        // Elbows go down, back and out.
        let bend = t * own(Vec3::new(0.7, -1., 0.8));
        let (elbow, wrist) = if let Some(at) = act.hold[k] {
            reach(shoulder, at, ARM, bend)
        } else if let Some(way) = act.sit {
            // On the ends of the armrests, moving with the controllers.
            let [x, y] = if k == 0 { [way[2], way[3]] } else { [way[0], way[1]] };
            let rest = match act.idle {
                true => Vec3::new(3.2, -11.6, -4.6),
                false => Vec3::new(5.6, -9., -5.6),
            };
            reach(shoulder, world(own(rest) + Vec3::new(x * 0.7, 0., -y * 0.9)), ARM, bend)
        } else {
            let turn = (act.stride + half) * TAU;
            let step = pace(speed.with_y(0.).length()) / 5.;
            // Against the leg on the same side.
            let walk = Vec3::new(0.05 + 0.55 * step * turn.cos(), 0.3 + 0.55 * step, 0.12);
            let loose = if let Some(up) = up {
                // They swing up along with a jump, and go out to the sides after it.
                let swing = if k == 0 { -0.35 } else { 1.1 };
                Vec3::new(0.35, 0.75, 0.75).lerp(Vec3::new(swing, 0.9, 0.3), up)
            } else {
                let drift = sway(0.7, half * 5.);
                Vec3::new(0.8 - 1.1 * rush + 0.12 * drift, 1.05 - 0.6 * rush + 0.1 * drift, 0.4 - 0.1 * rush)
            };
            let [raise, elbow, spread] = loose.lerp(walk, weight).to_array();
            let upper = t * Quat::from_rotation_z(side * spread) * Quat::from_rotation_x(raise);
            let elbow_at = shoulder + upper * Vec3::NEG_Y * ARM.0;
            let fore = upper * Quat::from_rotation_x(elbow);
            (elbow_at, elbow_at + fore * Vec3::NEG_Y * ARM.1)
        };
        out[11 + k] = put(Piece::Upper, shoulder, along(elbow - shoulder, t));
        let fore = if k == 0 { Piece::Fore } else { Piece::ForeLeft };
        out[13 + k] = put(fore, elbow, along(wrist - elbow, t));
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Posture;
    fn stand(act: Act) -> [Placed; COUNT] {
        let f = Frame::new(Vec3::ZERO, Quat::IDENTITY, Posture::default());
        pose(&f, Quat::IDENTITY, &act, 1)
    }
    #[test]
    fn models_fill_their_places() {
        for grain in [1, 2] {
            let all = models(grain);
            let (size, at) = place(Piece::Foot, true, grain);
            assert_eq!(all.len(), at + (size.element_product() as usize).next_multiple_of(4));
            assert_eq!(all.len(), bytes(grain));
            for suited in [false, true] {
                for p in PIECES {
                    let (size, at) = place(p, suited, grain);
                    let cells = &all[at..at + size.element_product() as usize];
                    assert!(cells.iter().any(|c| *c != 0), "{p:?}");
                }
            }
        }
    }
    #[test]
    fn nothing_is_cut_off() {
        // There is nothing in the layer of voxels around the box of any piece.
        for grain in [1, 2] {
            for suited in [false, true] {
                for piece in PIECES {
                    let (lo, hi) = piece.bounds(suited);
                    let size = (hi - lo) * grain;
                    for z in -1..=size.z {
                        for y in -1..=size.y {
                            for x in -1..=size.x {
                                let v = IVec3::new(x, y, z);
                                if v.cmpge(IVec3::ZERO).all() && v.cmplt(size).all() {
                                    continue;
                                }
                                let p = lo.as_vec3() + (v.as_vec3() + 0.5) / grain as f32;
                                assert_eq!(piece.look(p, suited, grain), 0, "{piece:?} {suited} {p}");
                            }
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn limbs_stay_whole() {
        // Whatever they reach for, the joints stay as far apart as they are.
        for to in [Vec3::new(30., 4., -9.), Vec3::new(0.1, 0., 0.), Vec3::new(3., -6., -4.)] {
            let (mid, end) = reach(Vec3::ZERO, to, ARM, Vec3::NEG_Y);
            assert!((mid.length() - ARM.0).abs() < 0.01, "{to}");
            assert!((mid.distance(end) - ARM.1).abs() < 0.01, "{to}");
        }
    }
    #[test]
    fn limbs_never_snap() {
        // Going slowly from one thing to another, nothing may turn much at once.
        let same = |act: Act| (act, 0.);
        type Way<'a> = (&'a str, &'a dyn Fn(f32) -> (Act, f32));
        let act = Act::default();
        let ways: [Way; 7] = [
            ("folding", &|x| (act, x)),
            ("folding at speed", &|x| (Act { speed: Vec3::new(20., 0., -40.), ..act }, x)),
            ("speeding up", &|x| same(Act { speed: Vec3::NEG_Z * 90. * x, ..act })),
            ("kicking", &|x| same(Act { kick: x * TAU, ..act })),
            ("kicking with folded legs", &|x| (Act { kick: x * TAU, ..act }, 1.)),
            ("leaving the floor", &|x| {
                let floor = Some(26.);
                same(Act { floor, lift: x, rise: Some(40.), stride: 0.3, speed: Vec3::X * 45., ..act })
            }),
            ("jumping", &|x| same(Act { rise: Some(50. - 100. * x), ..act })),
        ];
        for (name, way) in ways {
            let at = |n: usize| {
                let (act, tuck) = way(n as f32 / 200.);
                let p = Posture { tuck, ..Default::default() };
                pose(&Frame::new(Vec3::ZERO, Quat::IDENTITY, p), Quat::IDENTITY, &act, GRAIN)
            };
            for n in 1..=200 {
                for (k, (a, b)) in at(n - 1).iter().zip(at(n)).enumerate() {
                    let turn = a.1.angle_between(b.1);
                    assert!(turn < 0.14, "{name}: piece {k} turns {turn} at {n}");
                    // A limb that swings does not spin around itself as well.
                    let bend = (a.1 * Vec3::Y).angle_between(b.1 * Vec3::Y);
                    if (3..9).contains(&k) || k > 10 {
                        assert!(turn < 2. * bend + 0.01, "{name}: piece {k} spins {turn} at {n}");
                    }
                }
            }
        }
    }
    #[test]
    fn fur_comes_in_every_color_and_players_differ() {
        let mut seen = [0; FURS as usize];
        for seed in 0..600 {
            let (a, b) = (fur_of_player(seed, 0), fur_of_player(seed, 1));
            assert_ne!(a / 3, b / 3, "seed {seed}");
            for f in [a, b, fur(seed, 100)] {
                seen[(f / 3) as usize] += 1;
            }
        }
        assert!(seen.iter().all(|n| (200..400).contains(n)), "{seen:?}");
        assert_eq!(fur_of_name("Pell"), fur_of_name("Pell"));
        assert_eq!(tag("Dockmaster Oyelaran"), "Oyelaran");
    }
    #[test]
    fn feet_stand_on_the_floor() {
        for n in 0..8 {
            let all = stand(Act {
                floor: Some(25.),
                stride: n as f32 / 8.,
                speed: Vec3::NEG_Z * 40.,
                ..Default::default()
            });
            // The lower one of the two is on it, and neither goes through.
            let (lo, hi) = Piece::Foot.bounds(false);
            let drop = (lo + hi).as_vec3() * 0.5;
            let sole = |k: usize| (all[k].0 - all[k].1 * drop).y - SOLE;
            let low = sole(9).min(sole(10));
            assert!((-25.05..-24.2).contains(&low), "{n}: {low}");
        }
    }
}
