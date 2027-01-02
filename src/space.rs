//! What a system looks like: its star, and the planets around it. All of it follows from
//! the number of the run. atlas.rs puts the planets where places gather around them. The
//! map and the sky outside the windows are both drawn from this.
use crate::torpedo::noise;
use glam::{Quat, Vec3};
/// In the order that space.wgsl has them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ground {
    Rock,
    Ocean,
    Gas,
    Ice,
    Lava,
    Cloud,
    Sand,
}
use Ground::*;
/// Three colors for each planet of a kind.
fn colors(g: Ground) -> &'static [[u32; 3]] {
    match g {
        Rock => &[
            [0x6b4a35, 0xa57a55, 0xd2b48c],
            [0x4c4a4e, 0x8a868a, 0xc4bfbd],
            [0x5a2f28, 0x94523d, 0xc98a68],
            [0x39424a, 0x6f7f86, 0xa9b7b8],
        ],
        Ocean => &[
            [0x12344a, 0x7a7040, 0xe6e0d2],
            [0x0d3f44, 0x4d6a3c, 0xeef0ea],
            [0x1b2a58, 0x8a5a44, 0xdfe4f0],
            [0x3a1f4a, 0x6a4a6e, 0xecdfea],
        ],
        Gas => &[
            [0xb98a5a, 0xe7cfa2, 0x8a4d2c],
            [0x3f6379, 0xa4c4cc, 0xd9e2dd],
            [0x7a3f52, 0xd79a8a, 0xf0d2b4],
            [0x2f3f78, 0x6f8fd0, 0xc4d4f2],
            [0x5f6a3c, 0xb9b878, 0xe6e2b8],
        ],
        Ice => &[
            [0xa9c4cf, 0x4f7f96, 0xe9f3f5],
            [0xc9c4cf, 0x7a6a96, 0xf5f0f8],
            [0x9fcabd, 0x3f7a70, 0xe6f6ef],
        ],
        Lava => &[[0x2a1a16, 0x5a2a18, 0xff7a30], [0x1c1a1e, 0x4a2a2a, 0xff5a30]],
        Cloud => &[
            [0xa8783c, 0xe2c284, 0xf4e4bc],
            [0x7a8a4a, 0xc4cc84, 0xeef0c8],
            [0x8a5a6a, 0xd4a4a4, 0xf2d8cc],
        ],
        Sand => &[
            [0x8a5a30, 0xcf9a58, 0xeccb92],
            [0x7a3a22, 0xb8643a, 0xe09a68],
            [0x8a8068, 0xc4b894, 0xece4cc],
        ],
    }
}
/// What is special about the middle of a system, by the number that space.wgsl knows it by.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heart {
    Star,
    Two,
    Beams,
    Hole,
}
/// A kind of system.
#[derive(Debug)]
pub struct Kind {
    pub heart: Heart,
    pub color: u32,
    /// The other star of a pair.
    pub second: u32,
    /// Size of the star, and how far out it gets cold, in AU.
    pub r: f32,
    snow: f32,
    /// Where there are belts of rocks.
    pub belts: &'static [f32],
    /// Dust all around the star.
    pub disc: Option<u32>,
    /// Clouds behind everything.
    pub sky: [u32; 2],
    /// What planets are made of close by, farther out, and in the cold.
    hot: &'static [Ground],
    mid: &'static [Ground],
    cold: &'static [Ground],
    /// How large the ones of gas are, and how many of those have rings.
    big: f32,
    rings: f32,
    /// One of the planets fell apart.
    pub shards: bool,
}
const PLAIN: Kind = Kind {
    heart: Heart::Star,
    color: 0xffa552,
    second: 0,
    r: 1.3,
    snow: 9.,
    belts: &[12.4],
    disc: None,
    sky: [0x1a0b05, 0x080f13],
    hot: &[Lava, Rock, Cloud],
    mid: &[Rock, Sand, Ocean, Cloud, Ocean],
    cold: &[Ice, Gas, Gas, Rock],
    big: 1.,
    rings: 0.55,
    shards: false,
};
pub static KINDS: [Kind; 10] = [
    PLAIN,
    Kind { color: 0x9fc4ff, r: 2.1, snow: 13., belts: &[], sky: [0x050d20, 0x0a1420], hot: &[Rock, Lava, Cloud], ..PLAIN },
    Kind { color: 0xff6a3c, r: 0.85, snow: 4.5, belts: &[10.6], sky: [0x1d0508, 0x0b0710], cold: &[Ice, Ice, Rock, Gas], ..PLAIN },
    Kind { heart: Heart::Two, color: 0xffd78a, second: 0xff8a5a, r: 1., belts: &[], sky: [0x17110a, 0x120a16], ..PLAIN },
    Kind { color: 0xf4f1ea, r: 1.2, snow: 5., belts: &[], sky: [0x0c1414, 0x06161a], cold: &[Gas], big: 1.35, rings: 0.85, ..PLAIN },
    Kind { color: 0x86b8ff, r: 1.5, snow: 30., belts: &[], disc: Some(0x7a5a8a), sky: [0x1a0a1c, 0x081426], hot: &[Lava, Lava, Rock], mid: &[Lava, Rock, Cloud], ..PLAIN },
    Kind { color: 0xffbe6b, r: 1.8, snow: 11., belts: &[7.4, 9.2, 12.8], sky: [0x1c1206, 0x0c0c10], mid: &[Rock, Sand, Lava], shards: true, ..PLAIN },
    Kind { heart: Heart::Beams, color: 0xbfe2ff, r: 0.34, snow: 3., belts: &[11.5], sky: [0x041418, 0x0a0a22], cold: &[Ice, Rock, Ice], ..PLAIN },
    // Only the last system of a run is one of these.
    Kind { heart: Heart::Hole, color: 0xffb070, snow: 6., belts: &[], disc: Some(0x5a3018), sky: [0x120608, 0x04080c], cold: &[Ice, Gas, Rock], ..PLAIN },
    Kind { color: 0xff4a26, r: 3., snow: 16., belts: &[13.2], disc: Some(0x4a1408), sky: [0x200606, 0x100408], hot: &[Lava], mid: &[Lava, Rock, Sand], ..PLAIN },
];
/// How many of those can be anywhere.
pub const COMMON: usize = 8;
/// As many as a picture has room for.
pub const MOST: usize = 18;
#[derive(Clone, Copy, Debug)]
pub struct Planet {
    /// In AU from the star.
    pub pos: Vec3,
    pub r: f32,
    pub ground: Ground,
    pub colors: [u32; 3],
    pub seed: f32,
    pub ring: bool,
    /// It has no way around the star of its own.
    pub moon: bool,
    /// The place on the map that it is beside.
    pub by: Option<usize>,
}
/// Numbers that are always the same for the same seed.
pub struct Dice(u32, u32);
impl Dice {
    pub fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b1), 0)
    }
    /// From 0 to 1.
    pub fn roll(&mut self) -> f32 {
        self.1 += 1;
        noise(self.0.wrapping_add(self.1.wrapping_mul(0x51ed_270b)))
    }
    /// From -n to n.
    pub fn wobble(&mut self, n: f32) -> f32 {
        (self.roll() - 0.5) * 2. * n
    }
    pub fn pick(&mut self, most: usize) -> usize {
        ((self.roll() * most as f32) as usize).min(most.max(1) - 1)
    }
    pub fn turn(&mut self) -> Vec3 {
        let a = self.roll() * std::f32::consts::TAU;
        Vec3::new(crate::maths::cos(a), 0., crate::maths::sin(a))
    }
}
/// What a planet that far out is like, and whether it is one of gas if that matters.
pub(crate) fn world(k: &Kind, d: &mut Dice, far: f32, gas: Option<bool>) -> Planet {
    let x = far / k.snow;
    let all = if x < 0.45 { k.hot } else if x < 1. { k.mid } else { k.cold };
    let ground = match (all[d.pick(all.len())], gas) {
        (_, Some(true)) => Gas,
        (Gas, Some(false)) => [Ice, Rock][d.pick(2)],
        (g, _) => g,
    };
    let gas = ground == Gas;
    let shades = colors(ground);
    Planet {
        pos: Vec3::ZERO,
        // All of them are a lot smaller than their star.
        r: (if gas { (0.38 + d.roll() * 0.2) * k.big } else { 0.15 + d.roll() * 0.13 }).min(k.r * 0.5),
        ground,
        colors: shades[d.pick(shades.len())],
        seed: d.roll() * 40.,
        ring: d.roll() < if gas { k.rings } else { 0.07 },
        moon: false,
        by: None,
    }
}
impl Kind {
    /// How close to the middle it is too hot for any ship, in AU.
    pub fn hot_zone(&self) -> f32 {
        match self.heart {
            Heart::Two => self.r * 2.3 + 0.7,
            Heart::Hole => self.r * 3.4,
            _ => (self.r * 1.25 + 0.6).max(1.4),
        }
    }
}
impl Planet {
    /// How far its ring goes, or a moon.
    pub(crate) fn reach(&self) -> f32 {
        self.r * if self.ring { 3. } else { 2. }
    }
}
/// Whether the way of a planet around the star is apart from those of the others.
pub(crate) fn free(out: &[Planet], w: &Planet) -> bool {
    let far = w.pos.length();
    let apart = |p: &Planet| (p.pos.length() - far).abs() > 0.55 && p.pos.distance(w.pos) > p.reach() + w.reach();
    out.iter().filter(|p| !p.moon).all(apart)
}
/// A planet beside a place, and not too close to `all` the places that there are. None if there
/// is no room for it.
pub(crate) fn beside(k: &Kind, d: &mut Dice, at: Vec3, gas: Option<bool>, out: &[Planet], all: &[Vec3]) -> Option<Planet> {
    let w = world(k, d, at.length(), gas);
    let off = w.r * if w.ring { 3.7 } else { 3.2 };
    let inward = -at.with_y(0.).normalize_or(Vec3::X);
    let side = if d.roll() < 0.5 { 1. } else { -1. };
    // A little below it, so that the star lights one half of it. Somewhere else if there is no
    // room there.
    let ways = [(side, 0.3), (-side, 0.3), (side, -0.5), (-side, -0.5), (side * 0.6, 0.8), (-side * 0.6, 0.8)];
    ways.into_iter().find_map(|(side, near)| {
        let way = Vec3::new(-inward.z, 0., inward.x) * side * 0.78 + inward * near - Vec3::Y * 0.48;
        let w = Planet { pos: at + way * off, ..w };
        let clear = all.iter().all(|p| p.distance(w.pos) > w.reach());
        (clear && free(out, &w) && w.pos.length() > k.hot_zone() + w.r).then_some(w)
    })
}
/// A moon of a planet, close to it or beside a place a little farther out.
pub(crate) fn moon(d: &mut Dice, w: &Planet, by: Option<Vec3>) -> Planet {
    let ground = [Rock, Ice][(d.roll() < 0.33) as usize];
    let shades = colors(ground);
    let r = w.r * (0.16 + d.roll() * 0.12);
    let way = Vec3::new(d.wobble(1.), 0.35 + d.roll() * 0.5, d.wobble(1.)).normalize();
    let pos = match by {
        Some(at) => at + (way * Vec3::new(1., -1., 1.)) * (r * 3.4).max(0.12),
        None => w.pos + way * w.r * if w.ring { 2.7 } else { 1.7 },
    };
    Planet { pos, r, ground, colors: shades[d.pick(shades.len())], seed: d.roll() * 40., ring: false, moon: true, by: None }
}
/// Planets beside some places, where nobody is on a run.
pub fn planets(k: &Kind, d: &mut Dice, places: &[Vec3]) -> Vec<Planet> {
    let mut out: Vec<Planet> = Vec::new();
    for (n, at) in places.iter().enumerate() {
        let Some(w) = beside(k, d, *at, None, &out, places) else { continue };
        out.push(Planet { by: Some(n), ..w });
        if d.roll() < 0.5 {
            out.push(moon(d, &w, None));
        }
    }
    out
}
/// The way to the sun outside, wherever they are. Everything there is lit from that side.
pub fn sunward() -> Vec3 {
    Vec3::new(1., 0.95, 0.35).normalize()
}
/// Where the planet of a place is best seen from a ship there.
const AHEAD: Vec3 = Vec3::new(0.35, -0.27, -0.9);
/// The same for where ships come out of a wormhole, beside the station there.
const COMING_OUT: Vec3 = Vec3::new(0.52, 0.1, 0.85);
/// How the sky is turned at a place, from the axes out there to those of the map. The star
/// is where the light comes from, and the planet nearby as close to ahead as that allows.
pub fn turned(at: Vec3, planet: Option<Vec3>, arrival: bool) -> Quat {
    let axes = |a: Vec3, b: Vec3| {
        let b = b.reject_from_normalized(a);
        let b = b.try_normalize().unwrap_or(a.any_orthonormal_vector());
        glam::Mat3::from_cols(a, b, a.cross(b))
    };
    let sun = (-at).normalize_or(Vec3::X);
    let near = planet.map_or(Vec3::NEG_Y, |p| p - at);
    Quat::from_mat3(&(axes(sun, near) * axes(sunward(), if arrival { COMING_OUT } else { AHEAD }).transpose())).normalize()
}
