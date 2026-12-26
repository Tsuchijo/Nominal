//! Turns a Design into voxels, power network, hatches and seams.
//!
//! Part-local cells are measured from the center cell of the part's first tile.
//! Shells reach 28 cells out, which leaves a 7 cell gap between neighbors. Only
//! mated ports bridge that gap, so a cut collar really does free a section.
use crate::{
    brick_origin,
    hatch::Hatch,
    parts::{rotate, Design, Joint, Kind, Part, GRID, TILE},
    ship::{Circuit, Device, Lever, Mount, Panel, Pod, PodSpec, Role, Seam, Ship},
    Volume, BRICKS,
};
use glam::{IVec3, Vec3};
use std::f32::consts::FRAC_PI_2;
pub struct Built {
    pub ship: Ship,
    pub hull: Volume,
    pub hatches: Vec<Hatch>,
    /// Center of mass in cells.
    pub center: Vec3,
    pub spawn: Vec3,
}
/// Mass, and moment about `pivot`, in cells.
pub fn weigh(v: &Volume, pivot: Vec3) -> (f32, f32) {
    let (mut mass, mut moment) = (0f64, 0f64);
    for b in 0..BRICKS {
        if v.counts[b] > 0 {
            let r = brick_origin(b).as_vec3() + 4. - pivot;
            mass += v.counts[b] as f64;
            moment += v.counts[b] as f64 * r.length_squared() as f64;
        }
    }
    (mass as f32, moment as f32)
}
pub fn center_of_mass(v: &Volume) -> Vec3 {
    let (mut mass, mut sum) = (0f64, glam::DVec3::ZERO);
    for b in 0..BRICKS {
        mass += v.counts[b] as f64;
        sum += v.counts[b] as f64 * (brick_origin(b).as_dvec3() + 4.);
    }
    (sum / mass.max(1.)).as_vec3()
}
/// Center cell of a tile in the hull volume.
fn middle(tile: IVec3) -> IVec3 {
    tile * TILE + TILE / 2
}
/// Draws in part-local cells.
struct Pen<'a> {
    v: &'a mut Volume,
    at: IVec3,
    rot: u8,
}
impl Pen<'_> {
    fn cell(&self, p: IVec3) -> IVec3 {
        self.at + rotate(p, self.rot)
    }
    /// Continuous coordinates turn about the middle of the center cell.
    fn point(&self, p: Vec3) -> Vec3 {
        let q = glam::Quat::from_rotation_y(self.yaw());
        (self.at.as_vec3() + 0.5 + q * (p - 0.5)).halves()
    }
    fn yaw(&self) -> f32 {
        self.rot as f32 * FRAC_PI_2
    }
    fn dot(&mut self, x: i32, y: i32, z: i32, m: u8) {
        let p = self.cell(IVec3::new(x, y, z));
        self.v.set(p, m)
    }
    fn rect(&mut self, lo: [i32; 3], hi: [i32; 3], m: u8) {
        let (a, b) = (self.cell(lo.into()), self.cell(hi.into()));
        self.v.rect(a.min(b).into(), a.max(b).into(), m)
    }
}
trait Snap {
    fn halves(self) -> Self;
}
impl Snap for Vec3 {
    /// Rotation leaves tiny errors. Fixtures sit on half cells.
    fn halves(self) -> Self {
        (self * 2.).round() / 2.
    }
}
/// The octagonal doorway shared by collars, tubes and hatches.
fn ring(a: i32, b: i32) -> i32 {
    let (a, b) = (a.abs(), b.abs());
    a.max(b).max((a + b) * 7 / 10)
}
/// Cell on a plane crossing `dir`, `t` cells out from the origin.
fn across(dir: IVec3, t: i32, a: i32, b: i32) -> IVec3 {
    dir * t
        + if dir.y != 0 {
            IVec3::new(a, 0, b)
        } else {
            // b is always height, so decks stay down.
            IVec3::new(dir.z.abs() * a, b, dir.x.abs() * a)
        }
}
pub fn assemble(design: &Design) -> Built {
    let shift = design.offset();
    let joints: Vec<Joint> = design
        .joints()
        .into_iter()
        .map(|j| Joint {
            tile: j.tile + shift,
            ..j
        })
        .collect();
    let mut v = Volume::empty();
    let mut pods = Vec::new();
    let mut circuits = Vec::new();
    let mut hatches = Vec::new();
    let mut seams = Vec::new();
    let mut tiles = vec![u8::MAX; (GRID.x * GRID.y * GRID.z) as usize];
    let drives = design.count(Kind::Engine);
    let (mut drive, mut gun) = (0, 0);
    for (i, part) in design.parts.iter().enumerate() {
        let part = Part {
            at: part.at + shift,
            ..*part
        };
        for t in part.tiles() {
            tiles[(t.x + GRID.x * (t.y + GRID.y * t.z)) as usize] = i as u8;
        }
        let mut pen = Pen {
            v: &mut v,
            at: middle(part.at),
            rot: part.rot,
        };
        shell(&mut pen, part.kind);
        let mut mount = fit(&mut pen, part.kind);
        let hub = trunk_hub(part.at, &joints);
        mount.feed = (hub - 1, hub + 1);
        if part.kind == Kind::Airlock {
            let axis = if part.rot % 2 == 0 { 2 } else { 0 };
            hatches.push(Hatch::new(pen.cell(IVec3::new(0, 0, -26)), axis).shut(pen.v));
        }
        let (role, capacity, discharge, light) = match part.kind {
            Kind::Bridge => (Role::Bridge, 72., 4., 1.),
            Kind::Reactor => (Role::Distribution, 48., 3., 0.3),
            Kind::Engine => (Role::Engine, 90., 8., 0.3),
            Kind::Battery => (Role::Storage, 180., 6., 0.3),
            Kind::Rail => (Role::Weapons, 42., 4., 0.3),
            _ => (Role::Link, 0., 0., 0.1),
        };
        let id = i as u16;
        pods.push(Pod::new(
            PodSpec {
                id,
                name: part.kind.name(),
                role,
                start: 0,
                end: 0,
                socket: 0,
                capacity,
                discharge,
            },
            mount,
        ));
        let mut add = |device, label, row, mw, requested| {
            circuits.push(Circuit {
                device,
                pod: id,
                label,
                row,
                mw,
                requested,
                live: false,
            })
        };
        if part.kind != Kind::Truss {
            add(Device::Light(id), "CABIN LIGHTS", 0, light, true);
        }
        match part.kind {
            Kind::Bridge => add(Device::Guidance, "GUIDANCE", 1, 2., true),
            Kind::Engine => {
                let label = ["MAIN DRIVE", "DRIVE 2", "DRIVE 3", "DRIVE 4"][drive];
                add(Device::Propulsion, label, 2 + drive, 5., true);
                add(Device::Boost, "OVERDRIVE", 2 + drives, 3., false);
                drive += 1;
            }
            Kind::Rail => {
                let label = ["RAILGUN", "RAILGUN 2", "RAILGUN 3", "RAILGUN 4"][gun];
                let row = 2 + drives + (drives > 0) as usize + gun;
                add(Device::Rail, label, row, 0., true);
                gun += 1;
            }
            _ => {}
        }
    }
    circuits.sort_by_key(|c| c.row);
    for j in &joints {
        let c = middle(j.tile) + j.dir * (TILE / 2);
        collar(&mut v, c, j.dir, j.open);
        let axis = j.dir.abs().to_array().iter().position(|&n| n == 1).unwrap();
        if j.open {
            hatches.push(Hatch::new(c, axis));
        }
        let side = IVec3::ONE - j.dir;
        seams.push(Seam {
            aim: (
                (c - j.dir * 7 - side * 28).as_vec3(),
                (c + j.dir * 8 + side * 29).as_vec3(),
            ),
            cut: (c + j.dir * 2 - side * 31, c + j.dir * 3 + side * 31),
        });
    }
    // Copper last. It has to pass through every wall and collar on its way.
    for (i, part) in design.parts.iter().enumerate() {
        let own: Vec<IVec3> = part.tiles().map(|t| t + shift).collect();
        for &t in &own {
            if part.kind == Kind::Engine && t != own[0] {
                continue;
            }
            let mut dirs: Vec<IVec3> = own
                .iter()
                .map(|o| *o - t)
                .filter(|d| d.length_squared() == 1 && part.kind != Kind::Engine)
                .collect();
            for j in &joints {
                if j.parts.0 == i && j.tile == t {
                    dirs.push(j.dir);
                } else if j.parts.1 == i && j.tile + j.dir == t {
                    dirs.push(-j.dir);
                }
            }
            copper(&mut v, t, &dirs, part.kind);
        }
    }
    let bridge = design
        .parts
        .iter()
        .position(|p| p.kind == Kind::Bridge)
        .unwrap_or(0);
    let anchor = pods[bridge].mount.console.unwrap_or(IVec3::ZERO);
    let spawn = middle(design.parts[bridge].at + shift).as_vec3() + Vec3::new(0.5, 2., 12.);
    let mut ship = Ship::wire(pods, circuits, seams, anchor);
    ship.tiles = tiles;
    ship.inspect(&v);
    ship.solve(0.);
    let center = center_of_mass(&v);
    Built {
        ship,
        hull: v,
        hatches,
        center,
        spawn,
    }
}
fn vertical(tile: IVec3, joints: &[Joint]) -> bool {
    joints
        .iter()
        .any(|j| j.dir.y != 0 && (j.tile == tile || j.tile + j.dir == tile))
}
/// The cell every branch of a tile's wiring passes through. Tiles with a deck
/// hatch route around the opening instead of across it.
fn trunk_hub(tile: IVec3, joints: &[Joint]) -> IVec3 {
    let x = if vertical(tile, joints) { 20 } else { 0 };
    middle(tile) + IVec3::new(x, -22, 0)
}
fn copper(v: &mut Volume, tile: IVec3, dirs: &[IVec3], kind: Kind) {
    let c = middle(tile);
    let tube = matches!(
        kind,
        Kind::Hall | Kind::LongHall | Kind::Corner | Kind::Tee | Kind::Cross
    );
    let mut run = |a: IVec3, b: IVec3| {
        let (lo, hi) = (a.min(b), a.max(b));
        if tube {
            // Open the deck above the conductor so the crew can follow it.
            v.rect(
                (c + lo + IVec3::new(-1, 2, -1)).into(),
                (c + hi + IVec3::new(1, 2, 1)).into(),
                0,
            );
        }
        v.rect((c + lo - 1).into(), (c + hi + 1).into(), 9);
        v.rect((c + lo).into(), (c + hi).into(), 13);
    };
    let deck = |x, z| IVec3::new(x, -22, z);
    let looped = dirs.iter().any(|d| d.y != 0);
    if looped {
        for s in [-20, 20] {
            run(deck(-20, s), deck(20, s));
            run(deck(s, -20), deck(s, 20));
        }
    } else {
        run(deck(0, 0), deck(0, 0));
    }
    for d in dirs {
        if d.y != 0 {
            // Risers use the same corner on every deck, whatever way parts face.
            run(deck(20, 20), IVec3::new(20, d.y * 32, 20));
        } else {
            let start = if looped { *d * 20 } else { IVec3::ZERO };
            run(start + deck(0, 0), *d * 31 + deck(0, 0));
        }
    }
}
fn collar(v: &mut Volume, c: IVec3, dir: IVec3, open: bool) {
    for a in -27..=27 {
        for b in -27..=27 {
            let edge = ring(a, b);
            if edge < 20 {
                if open {
                    for t in -8..=8 {
                        v.set(c + across(dir, t, a, b), 0);
                    }
                }
                continue;
            }
            if a.abs() + b.abs() > 50 {
                continue;
            }
            let (m, half): (u8, i32) = match edge {
                20 => (11, 7),
                21..=23 => (5, 7),
                24 => (4, 7),
                _ => (2, 2),
            };
            for t in -half..=half {
                // Orange marks the seam itself. The rest blends into the walls.
                let m = match m {
                    5 if t.abs() > 3 => 4,
                    // One lit band each side of the hatch.
                    11 if t.abs() != 2 => 2,
                    m => m,
                };
                v.set(c + across(dir, t, a, b), m);
            }
        }
    }
}
fn shell(p: &mut Pen, kind: Kind) {
    match kind {
        Kind::Hall | Kind::LongHall | Kind::Corner | Kind::Tee | Kind::Cross | Kind::Shaft => {
            tubes(p, kind)
        }
        Kind::Truss => truss(p),
        Kind::Hold => room(p, IVec3::new(2, 1, 2)),
        _ => room(p, IVec3::ONE),
    }
    // Mint rings mark every place another part can dock. Mating covers them.
    for &(t, d) in kind.ports() {
        for a in -22i32..=22 {
            for b in -22i32..=22 {
                if (20..=22).contains(&ring(a, b)) {
                    let q = t * TILE + across(d, 28, a, b);
                    p.dot(q.x, q.y, q.z, 11);
                }
            }
        }
    }
}
/// A chamfered pressure vessel covering `n` tiles.
fn room(p: &mut Pen, n: IVec3) {
    let far = (n - 1) * TILE;
    let local = |q: i32| (q + 32).rem_euclid(TILE) - 32;
    for z in -30..=far.z + 30 {
        for y in -30i32..=30 {
            for x in -30..=far.x + 30 {
                // Distance outside each pair of faces. Negative is inside.
                let e = IVec3::new(
                    (-28 - x).max(x - 28 - far.x),
                    y.abs() - 28,
                    (-28 - z).max(z - 28 - far.z),
                );
                let f = e
                    .max_element()
                    .max((e.x + e.y + 8) * 7 / 10)
                    .max((e.y + e.z + 8) * 7 / 10)
                    .max((e.x + e.z + 8) * 7 / 10);
                if !(-4..=2).contains(&f) {
                    continue;
                }
                let (lx, lz) = (local(x), local(z));
                let band = (24..=26).contains(&lz.abs()) && e.z < -1;
                let m = if f > 0 {
                    if !band {
                        continue;
                    }
                    if lz.abs() == 25 {
                        2
                    } else {
                        4
                    }
                } else if f == 0 {
                    let seam = |q: i32| (q + 31) % 21 == 0;
                    if seam(lx + 1) as u8 + seam(lz) as u8 + seam(y) as u8 > 0 {
                        3
                    } else if (lx.div_euclid(21) + y.div_euclid(21) * 2 + lz.div_euclid(21) * 3)
                        .rem_euclid(5)
                        == 1
                    {
                        2
                    } else {
                        1
                    }
                } else if f > -4 {
                    3
                } else if e.y == -4 && y < 0 {
                    // Deck plates.
                    if lx.abs() == 12 || lz % 12 == 0 {
                        4
                    } else {
                        2
                    }
                } else if e.y == -4 {
                    // Ceiling fixtures.
                    match lx.abs() {
                        9..=14 if lz.abs() < 17 => 6,
                        8..=15 if lz.abs() < 18 => 4,
                        _ => 1,
                    }
                } else if y == 13 {
                    7
                } else if y == -14 || (lx + lz) % 16 == 0 {
                    2
                } else {
                    1
                };
                p.dot(x, y, z, m);
            }
        }
    }
}
/// Slim octagonal passages from the tile center to each port.
fn tubes(p: &mut Pen, kind: Kind) {
    let mut arms: Vec<(IVec3, IVec3, i32)> =
        kind.ports().iter().map(|&(t, d)| (t, d, 28)).collect();
    for &a in kind.tiles() {
        for &b in kind.tiles() {
            if (a - b).length_squared() == 1 {
                arms.push((a, b - a, 32));
            }
        }
    }
    // Shafts have squarer corners, leaving room for the riser.
    let edge = |a: i32, b: i32| {
        if kind == Kind::Shaft {
            a.abs().max(b.abs()).max((a.abs() + b.abs()) * 11 / 20)
        } else {
            ring(a, b)
        }
    };
    for &(tile, d, end) in &arms {
        for t in -24..=end {
            for a in -26i32..=26 {
                for b in -26i32..=26 {
                    let e = edge(a, b);
                    let rib = t > 0 && t % 16 >= 14;
                    if e > if rib { 26 } else { 24 } {
                        continue;
                    }
                    let m = match e {
                        25 => 4,
                        26 => 2,
                        24 if t % 16 == 7 || a == 0 || b == 0 => 3,
                        24 => 1,
                        20 if d.y != 0 && b.abs() == 20 && a.abs() < 4 => 6,
                        20 if d.y == 0 && b == 20 && a.abs() < 6 && t.rem_euclid(16) < 12 => 6,
                        20 if b == -20 && t % 4 == 0 => 4,
                        20 if d.y == 0 && a.abs() == 20 && b == 8 => 7,
                        20 if a.abs() == 20 && b.abs() < 2 => 5,
                        20 => 2,
                        0..=19 if t < -19 => 2,
                        _ => 3,
                    };
                    let q = tile * TILE + across(d, t, a, b);
                    p.dot(q.x, q.y, q.z, m);
                }
            }
        }
    }
    // Hollow out afterwards so arms open into each other.
    for &(tile, d, end) in &arms {
        for t in -19..=end {
            for a in -19..=19 {
                for b in -19..=19 {
                    if edge(a, b) < 20 {
                        let sealed = end == 28 && (25..=27).contains(&t);
                        let m = if !sealed {
                            0
                        } else if a.abs() == b.abs() {
                            5
                        } else {
                            4
                        };
                        let q = tile * TILE + across(d, t, a, b);
                        p.dot(q.x, q.y, q.z, m);
                    }
                }
            }
        }
    }
    match kind {
        Kind::LongHall => {
            for s in [-1, 1] {
                for (a, b) in [(-18, 20), (44, 82)] {
                    for x in 20..=24 {
                        p.rect([s * x, -6, a], [s * x, 6, b], if x == 22 { 10 } else { 0 });
                    }
                }
            }
        }
        Kind::Shaft => {
            for y in -4..=4 {
                p.rect([-6, y * 6, -19], [6, y * 6 + 1, -18], 5);
            }
        }
        _ => {}
    }
}
fn truss(p: &mut Pen) {
    for (x, y) in [(-18, -14), (18, -14), (-18, 14), (18, 14)] {
        p.rect([x - 1, y - 1, -28], [x + 1, y + 1, 28], 2);
    }
    for z in -26i32..=26 {
        // Zigzag bracing on all four sides.
        let s = (z.rem_euclid(26) - 13).abs() * 2 - 13;
        for k in [-18, 18] {
            p.rect([k, s - 1, z], [k, s + 1, z], 4);
        }
        let s = s * 17 / 13;
        for k in [-14, 14] {
            p.rect([s - 2, k, z], [s + 2, k, z], 4);
        }
    }
    for a in -24i32..=24 {
        for b in -24i32..=24 {
            if (12..=24).contains(&ring(a, b)) {
                p.rect([a, b, 25], [a, b, 28], 3);
                p.rect([a, b, -28], [a, b, -25], 3);
            }
        }
    }
}
fn display(p: &Pen, material: u8, corner: [f32; 3], across: Vec3) -> Option<Panel> {
    Some(Panel {
        material,
        corner: p.point(corner.into()),
        across: (glam::Quat::from_rotation_y(p.yaw()) * across).round(),
    })
}
fn grip(p: &mut Pen, base: [i32; 3], out: IVec3, right: IVec3, material: u8, up: bool) -> Lever {
    let l = Lever {
        base: p.cell(base.into()),
        out: rotate(out, p.rot),
        right: rotate(right, p.rot),
        material,
    };
    crate::ship::lever(p.v, l, up);
    l
}
/// A removable pack in one corner, clear of every doorway.
fn pack(p: &mut Pen, x: i32, z: i32) -> Option<IVec3> {
    p.rect([x - 3, -11, z - 3], [x + 3, 11, z + 3], 5);
    p.rect([x - 3, -4, z - 3], [x + 3, -2, z + 3], 11);
    p.rect([x - 2, -10, z - 2], [x + 2, 10, z + 2], 5);
    Some(p.cell(IVec3::new(x, 0, z)))
}
fn fit(p: &mut Pen, kind: Kind) -> Mount {
    let mut m = Mount {
        yaw: p.yaw(),
        ..Default::default()
    };
    let turned = |p: &Pen, v: IVec3| rotate(v, p.rot).abs().as_vec3();
    match kind {
        Kind::Bridge | Kind::Rail => {
            let gun = kind == Kind::Rail;
            // Glazed front with a low console, so the crew looks out over it.
            for x in -21i32..=21 {
                for y in -13i32..=21 {
                    if x.abs() + y.abs() > 34 {
                        continue;
                    }
                    let frame = !gun && matches!(x.abs(), 9 | 10);
                    p.rect([x, y, -30], [x, y, -24], 0);
                    p.dot(x, y, -26, if frame { 4 } else { 10 });
                }
            }
            p.rect([-19, -23, -23], [19, -10, -14], 3);
            p.rect([-20, -19, -14], [22, -8, -14], 4);
            let id = if gun { 18 } else { 15 };
            p.rect([-16, -18, -13], [15, -9, -13], id);
            m.panel = display(p, id, [-16., -8., -12.], Vec3::X);
            m.console = Some(p.cell(IVec3::new(0, -13, -18)));
            m.reach = turned(p, IVec3::new(24, 13, 14));
            let g = if gun { 21 } else { 19 };
            m.lever = Some(grip(p, [19, -13, -13], IVec3::Z, IVec3::X, g, false));
            m.seat = p.point(Vec3::new(0.5, 2.5, if gun { 0.5 } else { 4.5 }));
            m.battery = pack(p, -19, 19);
            if gun {
                // Barbette plates around the glazing.
                for x in [-24, 23] {
                    p.rect([x, -20, -30], [x + 1, 20, -25], 5);
                }
            }
        }
        Kind::Reactor => {
            p.rect([-26, -15, -22], [-18, 15, 22], 3);
            p.rect([-17, -14, -22], [-17, 14, 22], 4);
            p.rect([-16, -12, -20], [-16, 11, 11], 16);
            m.panel = display(p, 16, [-15., 12., 12.], Vec3::NEG_Z);
            m.console = Some(p.cell(IVec3::new(-20, 0, 0)));
            m.reach = turned(p, IVec3::new(16, 16, 24));
            m.lever = Some(grip(p, [-16, 0, 17], IVec3::X, IVec3::Z, 20, true));
            // The vessel hangs from the ceiling between the light strips.
            for z in -22i32..=22 {
                for x in -7i32..=7 {
                    for y in 15..=26 {
                        let r = x * x + (y - 22) * (y - 22);
                        if r <= 50 {
                            let c = if z.abs() > 18 {
                                5
                            } else if r > 34 && z % 6 == 0 {
                                11
                            } else {
                                3
                            };
                            p.dot(x, y, z, c);
                        }
                    }
                }
            }
            m.core = Some(p.cell(IVec3::new(0, 21, 0)));
            m.battery = pack(p, 19, 19);
            // Radiators stay within the tile so decks can stack.
            for x in -4..=4 {
                p.rect([x * 4, 28, -18], [x * 4, 30, 18], 3);
            }
        }
        Kind::Engine => {
            p.rect([-23, -23, 15], [23, 20, 25], 3);
            p.rect([-20, -11, 14], [20, 12, 15], 4);
            p.rect([-16, -9, 13], [15, 10, 13], 17);
            for k in -2..=2 {
                p.rect([k * 7 - 2, -20, 13], [k * 7 + 1, -14, 15], 9);
            }
            m.panel = display(p, 17, [16., 11., 13.], Vec3::NEG_X);
            m.console = Some(p.cell(IVec3::new(0, 0, 18)));
            m.reach = turned(p, IVec3::new(24, 14, 14));
            m.battery = pack(p, -19, -19);
            nozzle(p);
        }
        Kind::Battery => {
            for s in [-1, 1] {
                p.rect([s * 17, -20, -18], [s * 25, 18, 18], 3);
                for y in 0..4 {
                    p.rect([s * 15, y * 9 - 17, -16], [s * 16, y * 9 - 12, 16], 5);
                    p.rect([s * 15, y * 9 - 15, -12], [s * 15, y * 9 - 15, 12], 11);
                }
            }
            m.battery = Some(p.cell(IVec3::new(20, 0, 0)));
            m.console = m.battery;
        }
        Kind::Hold => {
            for (lo, hi, c) in [
                ([21, -23, 21], [43, -5, 43], 5),
                ([22, -5, 23], [40, 8, 39], 3),
                ([-23, -23, 26], [-10, -9, 38], 2),
                ([74, -23, 25], [87, -4, 40], 9),
                ([26, -23, -23], [38, -10, -11], 2),
            ] {
                p.rect(lo, hi, c);
                let mid = (lo[0] + hi[0]) / 2;
                p.rect([mid - 1, lo[1], lo[2]], [mid + 1, hi[1], hi[2]], 4);
            }
        }
        Kind::Cupola => {
            for z in -28i32..=10 {
                for y in -20i32..=28 {
                    for x in -28i32..=28 {
                        let q = p.cell(IVec3::new(x, y, z));
                        if p.v.get(q) == 0 {
                            continue;
                        }
                        let e = IVec3::new(x.abs(), y, -z) - 28;
                        let f = e
                            .max_element()
                            .max((e.x + e.y + 8) * 7 / 10)
                            .max((e.y + e.z + 8) * 7 / 10)
                            .max((e.x + e.z + 8) * 7 / 10);
                        // Leave ribs, and glaze between them in a single layer.
                        if x.abs() <= 1 || z == -8 || z == -9 || y == 0 || z > 8 {
                            continue;
                        }
                        p.v.set(q, if f == -2 || f == -3 { 10 } else { 0 });
                    }
                }
            }
            p.rect([-9, -23, -14], [9, -17, -7], 5);
        }
        Kind::Airlock => {
            for x in -24i32..=24 {
                for y in -24i32..=24 {
                    let e = ring(x, y);
                    if e < 20 {
                        p.rect([x, y, -31], [x, y, -20], 0);
                    } else if e <= 24 && x.abs() + y.abs() < 40 {
                        let stripe = if (x + y).rem_euclid(8) < 4 { 5 } else { 4 };
                        p.rect([x, y, -30], [x, y, -23], if e == 20 { 11 } else { stripe });
                    }
                }
            }
            for s in [-1, 1] {
                for z in [-8, 4] {
                    p.rect([s * 20, -16, z], [s * 23, 10, z + 7], 5);
                }
            }
        }
        _ => {}
    }
    m
}
fn nozzle(p: &mut Pen) {
    for z in 26i32..=92 {
        for x in -30i32..=30 {
            for y in -30i32..=30 {
                let r = ((x * x + y * y) as f32).sqrt();
                let c = if z < 44 {
                    // Tankage and pumps between the room and the bell.
                    if r > 23. {
                        continue;
                    }
                    if z == 43 && r < 9. {
                        22
                    } else if z % 6 == 0 && r > 21. {
                        9
                    } else {
                        3
                    }
                } else {
                    let throat = 9. + 18. * ((z - 44) as f32 / 48.).powf(0.7);
                    if r < throat || r > throat + 2.5 {
                        continue;
                    }
                    if z % 12 == 0 {
                        2
                    } else if z > 88 {
                        5
                    } else {
                        4
                    }
                };
                p.dot(x, y, z, c);
            }
        }
    }
}
