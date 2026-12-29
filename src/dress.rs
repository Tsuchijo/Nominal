//! The looks. A look other than the usual one goes over a finished hull, adds and
//! carves shallow relief, and gives its walls, decks and skin materials of their
//! own, which src/styles/*.wgsl then draw. It runs after everything else in
//! yard::assemble, so nothing there has to know about it. Materials 90 to 98 are
//! ordinary solid ones to the rest of the game.
use crate::{
    cladding::Layout,
    parts::{across, middle, Basis, Design, Part, TILE},
    modules::Shape,
    Volume,
};
use glam::IVec3;
use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Classic,
    Cassette,
}
pub const LOOKS: [(&str, Look); 2] = [
    ("classic", Look::Classic),
    ("cassette", Look::Cassette),
];
static CHOSEN: AtomicU8 = AtomicU8::new(Look::Cassette as u8);
/// Before any ship is built. Everybody in a game needs the same one, since the
/// relief is made of real cells.
pub fn choose(name: &str) -> bool {
    look();
    set(name)
}
fn set(name: &str) -> bool {
    let k = LOOKS.iter().position(|l| l.0 == name);
    k.inspect(|k| CHOSEN.store(*k as u8, Relaxed)).is_some()
}
/// NOMINAL_LOOK sets it from outside, so that every test can run with any look.
pub fn look() -> Look {
    static FIRST: std::sync::Once = std::sync::Once::new();
    FIRST.call_once(|| {
        if let Ok(name) = std::env::var("NOMINAL_LOOK") {
            assert!(set(&name), "no look called {name:?}");
        }
    });
    LOOKS[CHOSEN.load(Relaxed) as usize].1
}
pub const WALL: u8 = 90;
pub const TRIM: u8 = 91;
pub const FLOOR: u8 = 92;
pub const CEILING: u8 = 93;
pub const SKIN: u8 = 94;
pub const GROOVE: u8 = 98;
fn hash(a: i32, b: i32, c: i32) -> u32 {
    let mut x = (a as u32).wrapping_mul(0x9E3779B1)
        ^ (b as u32).wrapping_mul(0x85EBCA77)
        ^ (c as u32).wrapping_mul(0xC2B2AE3D);
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B3C6D);
    x = (x ^ (x >> 12)).wrapping_mul(0x297A2D39);
    x ^ (x >> 15)
}
/// One cell of a shell: how it lies in the hull, and where.
struct Wide {
    cell: IVec3,
    /// Away from the room.
    out: IVec3,
    /// Along the wall, from the middle of its tile, and up it.
    a: i32,
    b: i32,
    side: Side,
    /// Close to where the shell bends.
    corner: bool,
}
/// The same in little space, since a ship has a million of them.
#[derive(Clone, Copy)]
pub(crate) struct Spot {
    cell: [i16; 3],
    out: [i8; 3],
    a: i8,
    b: i8,
    side: Side,
    corner: bool,
}
impl Wide {
    fn slim(self) -> Spot {
        Spot {
            cell: self.cell.to_array().map(|n| n as i16),
            out: self.out.to_array().map(|n| n as i8),
            a: self.a as i8,
            b: self.b as i8,
            side: self.side,
            corner: self.corner,
        }
    }
}
impl Spot {
    fn wide(&self) -> Wide {
        Wide {
            cell: IVec3::from_array(self.cell.map(i32::from)),
            out: IVec3::from_array(self.out.map(i32::from)),
            a: self.a.into(),
            b: self.b.into(),
            side: self.side,
            corner: self.corner,
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Wall,
    Floor,
    Ceiling,
    Skin,
}
fn plain(m: u8) -> bool {
    matches!(m, 1..=5 | 7)
}
struct Dresser<'a> {
    v: &'a mut Volume,
    look: Look,
}
impl Dresser<'_> {
    /// Raise a spot by up to `n` cells, where there is nothing.
    fn raise(&mut self, s: &Wide, way: IVec3, n: i32, m: u8) {
        for k in 1..=n {
            if self.v.get(s.cell + way * k) != 0 {
                return;
            }
            self.v.set(s.cell + way * k, m);
        }
    }
    /// Take the top layer off, if nothing rests on it and more lies below.
    fn sink(&mut self, s: &Wide, way: IVec3, below: u8) -> bool {
        let under = s.cell - way;
        if self.v.get(s.cell + way) != 0 || !plain(self.v.get(under)) {
            return false;
        }
        self.v.set(s.cell, 0);
        self.v.set(under, below);
        true
    }
    fn paint(&mut self, s: Wide) {
        let old = self.v.get(s.cell);
        // Leave the frames of doors and whatever is painted on the skin alone.
        if !plain(old) || old == 5 || (s.side == Side::Skin && old > 3) {
            return;
        }
        match self.look {
            Look::Classic => {}
            Look::Cassette => self.cassette(&s, old),
        }
    }
    /// Padded walls, and boxes on the ceiling.
    fn cassette(&mut self, s: &Wide, old: u8) {
        let v = &mut *self.v;
        if s.side != Side::Skin {
            let edge = s.a.abs() >= 27;
            v.set(
                s.cell,
                match s.side {
                    _ if old == 7 => 7,
                    _ if edge => TRIM,
                    Side::Floor => FLOOR,
                    Side::Ceiling => CEILING,
                    _ => WALL,
                },
            );
            if edge && s.side != Side::Floor {
                self.raise(s, -s.out, 1, TRIM);
            } else if s.side == Side::Wall && (s.a.rem_euclid(9) == 4 || s.b.rem_euclid(9) == 4) {
                self.sink(s, -s.out, GROOVE);
            } else if s.side == Side::Ceiling {
                let (i, j) = (s.a.div_euclid(6), s.b.div_euclid(9));
                let h = hash(i, j, s.cell.y);
                if h % 5 == 0 && s.a.rem_euclid(6) != 0 && s.b.rem_euclid(9) != 0 {
                    self.raise(s, -s.out, 1 + (h / 5 % 2) as i32, TRIM);
                }
            }
            return;
        }
        // cladding.rs does the rest.
        v.set(s.cell, SKIN);
    }
}
pub(crate) fn dress(v: &mut Volume, design: &Design, shift: IVec3, layout: Option<&Layout>) {
    match (look(), layout) {
        (Look::Classic, _) => {}
        (_, Some(l)) => crate::cladding::clad(v, design, shift, l),
        _ => paint(v, &shell(design, shift)),
    }
}
/// What the cassette look plans ahead, once the modules of a hull are done.
pub(crate) fn layout(v: &Volume, design: &Design, shift: IVec3) -> Option<Arc<Layout>> {
    (look() == Look::Cassette).then(|| crate::cladding::layout(v, design, shift))
}
pub(crate) fn paint(v: &mut Volume, spots: &[Spot]) {
    let mut d = Dresser { v, look: look() };
    for s in spots {
        d.paint(s.wide());
    }
}
/// Every cell of the shells of all modules.
pub(crate) fn shell(design: &Design, shift: IVec3) -> Vec<Spot> {
    crate::cladding::share(&design.parts, |p| shell_of(p, shift)).concat()
}
fn shell_of(part: &Part, shift: IVec3) -> Vec<Spot> {
    let mut spots: Vec<Spot> = Vec::new();
    {
        let at = middle(part.at + shift);
        let basis = Basis::of(part.rot);
        let cell = |p: IVec3| at + basis.apply(p);
        let local = |q: i32| (q + 32).rem_euclid(TILE) - 32;
        let far = (part.module.size - 1) * TILE;
        // Up and down are those of the ship, whichever way the part lies.
        let side = |out: IVec3| match out.y {
            1 => Side::Ceiling,
            -1 => Side::Floor,
            _ => Side::Wall,
        };
        let (room, hangar) = (
            part.module.shape == Shape::Room,
            part.module.shape == Shape::Hangar,
        );
        if room || hangar {
            let front = if hangar { -23 } else { -30 };
            for z in front..=far.z + 30 {
                for y in -30..=far.y + 30 {
                    for x in -30..=far.x + 30 {
                        let e = IVec3::new(
                            (-28 - x).max(x - 28 - far.x),
                            (-28 - y).max(y - 28 - far.y),
                            if hangar { z - 28 - far.z } else { (-28 - z).max(z - 28 - far.z) },
                        );
                        let f = e
                            .max_element()
                            .max((e.x + e.y + 8) * 7 / 10)
                            .max((e.y + e.z + 8) * 7 / 10)
                            .max((e.x + e.z + 8) * 7 / 10);
                        let skin = f == 0;
                        let floor = -28 - y == -4;
                        let lining = f == if hangar && !floor { -1 } else { -4 };
                        if !skin && !lining {
                            continue;
                        }
                        let q = IVec3::new(local(x), local(y), local(z));
                        let k = (0..3).max_by_key(|k| e[*k]).unwrap();
                        let mut out = IVec3::ZERO;
                        out[k] = if [x, y, z][k] * 2 > far[k] { 1 } else { -1 };
                        let (a, b) = match k {
                            0 => (q.z, q.y),
                            1 => (q.z, q.x),
                            _ => (q.x, q.y),
                        };
                        let out = basis.apply(out);
                        spots.push(Wide {
                            cell: cell(IVec3::new(x, y, z)),
                            out,
                            a,
                            b,
                            side: if skin { Side::Skin } else { side(out) },
                            corner: e[k] != f,
                        }.slim());
                    }
                }
            }
        } else if matches!(part.module.shape, Shape::Tube | Shape::Shaft) {
            let mut arms: Vec<(IVec3, IVec3, i32)> = part
                .module
                .ports
                .iter()
                .map(|p| (p.tile, p.dir, 28))
                .collect();
            for &a in part.module.enclosed() {
                for &b in part.module.enclosed() {
                    if (a - b).length_squared() == 1 {
                        arms.push((a, b - a, 32));
                    }
                }
            }
            let shaft = part.module.shape == Shape::Shaft;
            for (tile, d, end) in arms {
                for t in -24..=end {
                    for a in -24i32..=24 {
                        for b in -24i32..=24 {
                            let (p, q) = (a.abs(), b.abs());
                            let cut = if shaft { (p + q) * 11 / 20 } else { (p + q) * 7 / 10 };
                            let e = p.max(q).max(cut);
                            if e != 24 && e != 20 {
                                continue;
                            }
                            let (oa, ob) = if p >= q { (a.signum(), 0) } else { (0, b.signum()) };
                            let zero = across(d, 0, 0, 0);
                            let out = basis.apply(across(d, 0, oa, ob) - zero);
                            spots.push(Wide {
                                cell: cell(tile * TILE + across(d, t, a, b)),
                                out,
                                a: t,
                                b: if p >= q { b } else { a },
                                side: if e == 24 { Side::Skin } else { side(out) },
                                corner: p.max(q) != e,
                            }.slim());
                        }
                    }
                }
            }
        }
    }
    spots
}
