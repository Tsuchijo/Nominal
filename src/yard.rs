//! Turns a Design into voxels, power network, hatches and seams.
//!
//! Part-local cells are measured from the center cell of the part's first tile.
//! Shells reach 28 cells out, which leaves a 7 cell gap between neighbors. Only
//! mated ports bridge that gap, so a cut collar really does free a section.
use crate::{
    brick_origin,
    hatch::{opening, Hatch},
    items::{Item, Slot},
    modules::{item, Class, Module, Shape, Size, Stat, System, CASES},
    parts::{across, middle, slots, tray, Basis, Design, Joint, Part, GRID, TILE},
    ship::{Circuit, Device, Lever, Mount, Nav, Panel, Pod, PodSpec, Role, Seam, Ship},
    Volume, BRICKS,
};
use glam::{IVec3, Quat, Vec3};
pub struct Built {
    pub ship: Ship,
    pub hull: Volume,
    pub hatches: Vec<Hatch>,
    pub slots: Vec<Slot>,
    pub items: Vec<Item>,
    /// Center of mass in cells.
    pub center: Vec3,
    pub spawn: Vec3,
}
pub fn center_of_mass(v: &Volume) -> Vec3 {
    let (mut mass, mut sum) = (0f64, glam::DVec3::ZERO);
    for b in 0..BRICKS {
        mass += v.counts[b] as f64;
        sum += v.counts[b] as f64 * (brick_origin(b).as_dvec3() + 4.);
    }
    (sum / mass.max(1.)).as_vec3()
}
/// Draws in part-local cells.
struct Pen<'a> {
    v: &'a mut Volume,
    at: IVec3,
    basis: Basis,
}
impl Pen<'_> {
    fn cell(&self, p: IVec3) -> IVec3 {
        self.at + self.basis.apply(p)
    }
    /// Continuous coordinates turn about the middle of the center cell.
    fn point(&self, p: Vec3) -> Vec3 {
        (self.at.as_vec3() + 0.5 + self.basis.vector(p - 0.5)).halves()
    }
    fn dot(&mut self, x: i32, y: i32, z: i32, m: u8) {
        let p = self.cell(IVec3::new(x, y, z));
        self.v.set(p, m)
    }
    fn rect(&mut self, lo: [i32; 3], hi: [i32; 3], m: u8) {
        let (a, b) = (self.cell(lo.into()), self.cell(hi.into()));
        self.v.rect(a.min(b).into(), a.max(b).into(), m)
    }
    /// The shapes listed in a module's data file.
    fn drawing(&mut self, module: Module) {
        for (d, m) in &module.draw {
            let (lo, hi) = d.span();
            for (offset, flip) in d.copies() {
                for z in lo.z..=hi.z {
                    for y in lo.y..=hi.y {
                        for x in lo.x..=hi.x {
                            let p = IVec3::new(x, y, z);
                            if d.fills(p) {
                                let q = (p + offset) * flip;
                                self.dot(q.x, q.y, q.z, *m);
                            }
                        }
                    }
                }
            }
        }
    }
    /// Trays for loose items. Returns the slots and what starts in them.
    fn shelves(&mut self, module: Module) -> Vec<(Slot, Option<usize>)> {
        slots(module)
            .into_iter()
            .map(|(c, size, item)| {
                let (lo, hi) = tray(c, size);
                self.rect(lo.into(), hi.into(), 4);
                self.rect([c.x - 1, lo.y, lo.z], [c.x + 1, lo.y, hi.z], 5);
                let slot = Slot {
                    pos: self.cell(c).as_vec3() + 0.5,
                    size,
                    root: self.cell(c.with_y(lo.y)),
                    up: self.basis.0[1],
                };
                (slot, item)
            })
            .collect()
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
/// Like `ring`, for either doorway. Below 20 is the opening and 20 its rim.
fn rim(class: Class, a: i32, b: i32) -> i32 {
    if class == Class::Crew {
        return ring(a, b);
    }
    if opening(class, a, b) {
        return 0;
    }
    let near = |n: i32| {
        (-n..=n).any(|i| {
            let w = n - i.abs();
            (-w..=w).any(|j| opening(class, a + i, b + j))
        })
    };
    if near(1) {
        20
    } else if near(4) {
        22
    } else {
        a.abs().max(b.abs()).max(25)
    }
}
/// The octagonal doorway shared by collars, tubes and hatches.
fn ring(a: i32, b: i32) -> i32 {
    let (a, b) = (a.abs(), b.abs());
    a.max(b).max((a + b) * 7 / 10)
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
    let mut tiles = vec![u16::MAX; (GRID.x * GRID.y * GRID.z) as usize];
    let mut places: Vec<(Slot, Option<usize>)> = Vec::new();
    let mut guns = 0;
    // Rows are ranked here and closed up once every circuit is known.
    let mut wire = |id: u16, module: Module, stats: &crate::modules::Stats, facing: IVec3| {
        let mut add = |device, label, rank: usize, mw, requested| {
            circuits.push(Circuit {
                device,
                pod: id,
                label,
                row: rank * 8,
                mw,
                requested,
                live: false,
            })
        };
        let draw = stats.get(Stat::Draw);
        match module.system {
            System::Helm => add(Device::Guidance, "GUIDANCE", 1, draw, true),
            System::LifeSupport => {
                add(Device::LifeSupport, "LIFE SUPPORT", 1, draw, true);
                circuits.last_mut().unwrap().row += 1;
            }
            System::Engine => {
                // One switch for each direction of thrust.
                let (n, label) = [
                    (IVec3::NEG_Z, "MAIN DRIVE"),
                    (IVec3::Z, "RETRO DRIVE"),
                    (IVec3::NEG_X, "DRIVE LEFT"),
                    (IVec3::X, "DRIVE RIGHT"),
                    (IVec3::Y, "DRIVE UP"),
                    (IVec3::NEG_Y, "DRIVE DOWN"),
                ]
                .into_iter()
                .enumerate()
                .find_map(|(n, (d, label))| (d == facing).then_some((n, label)))
                .unwrap();
                add(Device::Propulsion, label, 2, draw, true);
                circuits.last_mut().unwrap().row += n;
                let id = circuits.last().unwrap().pod;
                circuits.push(Circuit {
                    device: Device::Boost,
                    pod: id,
                    label: "OVERDRIVE",
                    row: 24,
                    mw: draw * 0.6,
                    requested: false,
                    live: false,
                });
            }
            System::Railgun => {
                let n = guns.min(2);
                guns += 1;
                let label = ["RAILGUN", "RAILGUN 2", "OTHER GUNS"][n];
                add(Device::Rail, label, 4, 0., true);
                circuits.last_mut().unwrap().row += n;
            }
            System::Chaingun => {
                add(Device::Chain, "CHAIN GUNS", 4, draw, true);
                circuits.last_mut().unwrap().row += 4;
            }
            System::Beam => {
                add(Device::Beam, "BEAM CUTTER", 4, 0., true);
                circuits.last_mut().unwrap().row += 5;
            }
            System::Torpedo => {
                add(Device::Tube, "TORPEDOES", 4, draw, true);
                circuits.last_mut().unwrap().row += 3;
            }
            System::Rcs => add(Device::Rcs, "THRUSTERS", 5, draw, true),
            System::Radiator => add(Device::Radiator, "RADIATORS", 6, draw, true),
            System::Evaporator => add(Device::Evaporator, "EVAPORATOR", 7, draw, false),
            System::PointDefense => add(Device::PointDefense, "POINT DEF", 8, draw, true),
            System::Floodlight => add(Device::Floodlight, "FLOODLIGHTS", 9, draw, true),
            System::None
            | System::Magazine
            | System::Reactor
            | System::Battery
            | System::Tank
            | System::Solar => {}
        }
        if module.mount.is_none() && module.walkable {
            let mw = match module.system {
                System::Helm => 1.,
                System::None => 0.1,
                _ => 0.3,
            };
            circuits.push(Circuit {
                device: Device::Light(id),
                pod: id,
                label: "CABIN LIGHTS",
                row: 0,
                mw,
                requested: true,
                live: false,
            });
        }
    };
    let pod = |id: u16, module: Module, run: u32, mount: Mount| {
        let stats = module.stats(run);
        let role = match module.system {
            System::Helm => Role::Bridge,
            System::Reactor => Role::Distribution,
            System::Engine => Role::Engine,
            System::Battery => Role::Storage,
            System::Railgun | System::Chaingun | System::Beam | System::Torpedo => Role::Weapons,
            _ => Role::Link,
        };
        let spec = PodSpec {
            id,
            name: module.name,
            role,
            start: 0,
            end: 0,
            socket: 0,
            capacity: stats.get(Stat::Battery),
            discharge: stats.get(Stat::Discharge),
        };
        let mut p = Pod::new(spec, mount);
        p.system = module.system;
        p.stats = stats;
        p.fuel = stats.get(Stat::Fuel);
        p.rounds = stats.get(Stat::Rounds).floor();
        p
    };
    for (i, part) in design.parts.iter().enumerate() {
        let part = Part {
            at: part.at + shift,
            ..*part
        };
        let own: Vec<IVec3> = part.tiles().collect();
        for t in &own {
            tiles[(t.x + GRID.x * (t.y + GRID.y * t.z)) as usize] = i as u16;
        }
        let mut pen = Pen {
            v: &mut v,
            at: middle(part.at),
            basis: Basis::of(part.rot),
        };
        shell(&mut pen, part.module);
        let mut mount = fit(&mut pen, part.module);
        pen.drawing(part.module);
        let mut shelves = pen.shelves(part.module);
        if part.stock.is_some() {
            let kinds = part.cases().into_iter().zip(CASES);
            let mut cases = kinds.flat_map(|(n, id)| (0..n).map(move |_| item(id)));
            for (_, held) in &mut shelves {
                *held = cases.next().flatten();
            }
        }
        places.extend(shelves);
        let tall = own[..part.module.enclosed().len()]
            .iter()
            .any(|t| t.with_y(part.at.y) == part.at && t.y != part.at.y);
        let hub = trunk_hub(part.at, tall || vertical(part.at, &joints));
        mount.feed = (hub - 1, hub + 1);
        let front = pen.basis.apply(IVec3::NEG_Z);
        let axis = normal_axis(front);
        for (fixture, z, class) in [
            ("airlock", -26, Class::Crew),
            ("cargo door", -26, Class::Cargo),
        ] {
            if part.module.fixtures.iter().any(|f| f == fixture) {
                let at = pen.cell(IVec3::new(0, 0, z));
                let mut h = Hatch::sized(at, axis, class).shut(pen.v);
                h.outer = true;
                hatches.push(h);
            }
        }
        let mut p = pod(i as u16, part.module, part.run, mount);
        p.center = own.iter().map(|t| middle(*t).as_vec3()).sum::<Vec3>() / own.len() as f32;
        p.facing = front;
        wire(i as u16, part.module, &p.stats, front);
        pods.push(p);
    }
    for j in &joints {
        let c = middle(j.tile) + j.dir * (TILE / 2);
        collar(&mut v, c, j.dir, j.open, j.class);
        let axis = normal_axis(j.dir);
        if j.open {
            hatches.push(Hatch::sized(c, axis, j.class).shut(&mut v));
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
        // Reserved tiles hold nozzles and the like, not wiring.
        let own = &own[..part.module.enclosed().len()];
        for &t in own {
            let mut dirs: Vec<IVec3> = own
                .iter()
                .map(|o| *o - t)
                .filter(|d| d.length_squared() == 1)
                .collect();
            for j in &joints {
                if j.parts.0 == i && j.tile == t {
                    dirs.push(j.dir);
                } else if j.parts.1 == i && j.tile + j.dir == t {
                    dirs.push(-j.dir);
                }
            }
            let slim = matches!(part.module.shape, Shape::Tube | Shape::Shaft);
            copper(&mut v, t, &dirs, slim);
        }
    }
    // Corner marks show where equipment goes and how large it may be.
    for p in &design.parts {
        let p = Part {
            at: p.at + shift,
            ..*p
        };
        for h in p.hardpoints() {
            let (n, m): (i32, u8) = match h.size {
                Size::Small => (6, 4),
                Size::Medium => (11, 4),
                Size::Large => (20, 5),
            };
            let c = middle(h.tile) + h.cell - h.dir;
            for a in -n..=n {
                for b in -n..=n {
                    let (far, near) = (a.abs().max(b.abs()), a.abs().min(b.abs()));
                    let q = c + across(h.dir, 0, a, b);
                    if far == n && near > n - n / 3 - 1 && matches!(v.get(q), 1..=4) {
                        v.set(q, m);
                    }
                }
            }
        }
    }
    // Equipment goes on over the finished skin.
    for g in &design.gear {
        let Some(h) = design.hardpoint(g) else {
            continue;
        };
        let at = middle(g.tile + shift) + h.cell;
        let mut pen = Pen {
            v: &mut v,
            at,
            basis: g.basis(),
        };
        pen.drawing(g.module);
        places.extend(pen.shelves(g.module));
        let host = design
            .parts
            .iter()
            .position(|p| p.tiles().any(|t| t == g.tile));
        let mount = Mount {
            console: Some(at),
            feed: host.map_or((at, at), |i| pods[i].mount.feed),
            ..Default::default()
        };
        let id = pods.len() as u16;
        let mut p = pod(id, g.module, g.run, mount);
        let (lo, hi) = g.bounds(&h);
        p.bounds = Some((lo + shift * TILE, hi + shift * TILE));
        p.center = (lo + hi + 1).as_vec3() * 0.5 + (shift * TILE).as_vec3();
        p.normal = g.dir;
        p.facing = g.basis().apply(IVec3::NEG_Z);
        p.host = host;
        wire(id, g.module, &p.stats, p.facing);
        pods.push(p);
    }
    circuits.sort_by_key(|c| c.row);
    let mut rows: Vec<usize> = circuits.iter().map(|c| c.row).collect();
    rows.dedup();
    for c in &mut circuits {
        c.row = rows.iter().position(|r| *r == c.row).unwrap();
    }
    let bridge = design
        .parts
        .iter()
        .position(|p| p.module.system == System::Helm)
        .unwrap_or(0);
    let anchor = pods[bridge].mount.console.unwrap_or(IVec3::ZERO);
    let spawn = pods[bridge].mount.spawn.unwrap_or_else(|| {
        middle(design.parts[bridge].at + shift).as_vec3() + Vec3::new(0.5, 2., 12.)
    });
    let mut items = Vec::new();
    let mut slots = Vec::new();
    for (i, (slot, kind)) in places.into_iter().enumerate() {
        if let Some(kind) = kind {
            let mut item = Item {
                id: crate::track::serial(),
                kind,
                pos: slot.pos,
                velocity: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                spin: Vec3::ZERO,
                slot: Some(i),
            };
            let gap = crate::modules::slot_half(slot.size) as f32 + 0.5 - item.half();
            item.pos -= slot.up.as_vec3() * gap;
            items.push(item);
        }
        slots.push(slot);
    }
    let mut ship = Ship::wire(pods, circuits, seams, anchor);
    ship.tiles = tiles;
    ship.inspect(&v);
    ship.solve(0.);
    let center = center_of_mass(&v);
    Built {
        ship,
        hull: v,
        hatches,
        slots,
        items,
        center,
        spawn,
    }
}
fn normal_axis(dir: IVec3) -> usize {
    (0..3).find(|&k| dir[k] != 0).unwrap()
}
fn vertical(tile: IVec3, joints: &[Joint]) -> bool {
    joints
        .iter()
        .any(|j| j.dir.y != 0 && (j.tile == tile || j.tile + j.dir == tile))
}
/// The cell every branch of a tile's wiring passes through. Tiles with a deck
/// hatch route around the opening instead of across it.
fn trunk_hub(tile: IVec3, looped: bool) -> IVec3 {
    let x = if looped { 20 } else { 0 };
    middle(tile) + IVec3::new(x, -22, 0)
}
fn copper(v: &mut Volume, tile: IVec3, dirs: &[IVec3], tube: bool) {
    let c = middle(tile);
    let looped = dirs.iter().any(|d| d.y != 0);
    let mut run = |a: IVec3, b: IVec3| {
        let (lo, hi) = (a.min(b), a.max(b));
        if tube && !looped {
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
fn collar(v: &mut Volume, c: IVec3, dir: IVec3, open: bool, class: Class) {
    for a in -27..=27 {
        for b in -27..=27 {
            let edge = rim(class, a, b);
            if edge < 20 {
                if open {
                    for t in -8..=8 {
                        v.set(c + across(dir, t, a, b), 0);
                    }
                }
                continue;
            }
            if a.abs() + b.abs() > 50 || edge > 27 {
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
fn shell(p: &mut Pen, module: Module) {
    match module.shape {
        Shape::Tube | Shape::Shaft => tubes(p, module),
        Shape::Truss => truss(p),
        Shape::Room => room(p, module.size),
        Shape::None => {}
    }
    // Mint rings mark every place another part can dock. Mating covers them.
    for port in &module.ports {
        for a in -26i32..=26 {
            for b in -26i32..=26 {
                let e = rim(port.class, a, b);
                if !(20..=22).contains(&e) {
                    continue;
                }
                let q = port.tile * TILE + across(port.dir, 28, a, b);
                // Freight ports are orange and mint, so the two are easy to tell apart.
                let striped = port.class == Class::Cargo && (a + b).rem_euclid(8) < 4;
                if p.v.get(p.cell(q)) != 0 {
                    p.dot(q.x, q.y, q.z, if striped { 5 } else { 11 });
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
fn tubes(p: &mut Pen, module: Module) {
    let mut arms: Vec<(IVec3, IVec3, i32)> =
        module.ports.iter().map(|p| (p.tile, p.dir, 28)).collect();
    for &a in module.enclosed() {
        for &b in module.enclosed() {
            if (a - b).length_squared() == 1 {
                arms.push((a, b - a, 32));
            }
        }
    }
    // Shafts have squarer corners, leaving room for the riser.
    let edge = |a: i32, b: i32| {
        if module.shape == Shape::Shaft {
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
    if module.shape == Shape::Shaft {
        for y in -4..=4 {
            p.rect([-6, y * 6, -19], [6, y * 6 + 1, -18], 5);
        }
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
    // A saddle on each side carries equipment.
    for s in [-1, 1] {
        p.rect([-19, s * 13, -6], [19, s * 24, 6], 3);
        p.rect([-17, s * 13, -4], [17, s * 22, 4], 0);
        p.rect([s * 17, -15, -6], [s * 24, 15, 6], 3);
        p.rect([s * 17, -13, -4], [s * 22, 13, 4], 0);
    }
}
fn display(p: &Pen, material: u8, corner: [f32; 3], across: Vec3) -> Option<Panel> {
    Some(Panel {
        material,
        corner: p.point(corner.into()),
        across: p.basis.vector(across),
        down: p.basis.vector(Vec3::NEG_Y),
    })
}
fn grip(p: &mut Pen, base: [i32; 3], out: IVec3, right: IVec3, material: u8, up: bool) -> Lever {
    let l = Lever {
        base: p.cell(base.into()),
        out: p.basis.apply(out),
        right: p.basis.apply(right),
        up: p.basis.apply(IVec3::Y),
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
fn fit(p: &mut Pen, module: Module) -> Mount {
    let mut m = Mount {
        facing: p.basis.quat(),
        ..Default::default()
    };
    for f in &module.fixtures {
        fixture(p, f, &mut m);
    }
    let has = |f: &str| module.fixtures.iter().any(|g| g == f);
    let spots: &[(i32, i32)] = if has("helm") {
        &[(19, 19)]
    } else if has("command deck") {
        &[(-19, 91)]
    } else if has("airlock") {
        &[(-19, 19)]
    } else if has("lockers") {
        &[(-19, -15), (-19, -5), (-19, 5), (-19, 15)]
    } else {
        &[]
    };
    for (locker, &(x, z)) in m.lockers.iter_mut().zip(spots) {
        // Away from the corners it has to reach the flat of the wall.
        let back = if z.abs() == 19 { x - 3 } else { -23 };
        let (a, b) = (
            p.cell(IVec3::new(back, -13, z - 3)),
            p.cell(IVec3::new(x + 3, 11, z + 3)),
        );
        p.rect([back, -13, z - 3], [x + 3, 11, z + 3], 1);
        p.rect([back, -13, z - 3], [x + 3, -13, z + 3], 4);
        p.rect([back, -5, z - 3], [x + 3, -4, z + 3], 11);
        p.rect([back, 0, z - 3], [x + 3, 6, z + 3], 8);
        *locker = Some((a.min(b), a.max(b)));
    }
    if module
        .fixtures
        .iter()
        .any(|g| *g == "airlock" || *g == "cargo door")
    {
        // A box in the corner by the inner hatch, clear of every doorway.
        let (a, b) = (
            p.cell(IVec3::new(16, -1, 16)),
            p.cell(IVec3::new(20, 9, 20)),
        );
        p.rect([16, -1, 16], [20, 9, 20], 4);
        p.rect([16, 5, 16], [20, 7, 20], 11);
        p.rect([16, 1, 16], [20, 3, 20], 5);
        m.switch = Some((a.min(b), a.max(b)));
    }
    if let Some([x, z]) = module.pack {
        m.battery = pack(p, x, z);
    }
    m
}
fn fixture(p: &mut Pen, name: &str, m: &mut Mount) {
    let turned = |p: &Pen, v: IVec3| p.basis.apply(v).abs().as_vec3();
    match name {
        "helm" | "railgun" | "tubes" => {
            let gun = name != "helm";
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
            if name == "railgun" {
                // Barbette plates around the glazing.
                for x in [-24, 23] {
                    p.rect([x, -20, -30], [x + 1, 20, -25], 5);
                }
            }
        }
        "command deck" => {
            // Glass across both tiles. The captain sits in the middle of it.
            const C: i32 = 32;
            for x in -48i32..=48 {
                for y in -11i32..=19 {
                    let frame = matches!(x.abs(), 17 | 18 | 34 | 35);
                    p.rect([C + x, y, -30], [C + x, y, -24], 0);
                    p.dot(C + x, y, -26, if frame { 4 } else { 10 });
                }
            }
            p.rect([C - 44, -23, -23], [C + 40, -13, -15], 3);
            p.rect([C - 44, -12, -23], [C + 40, -12, -16], 4);
            p.rect([C - 20, -19, -14], [C + 22, -8, -14], 4);
            p.rect([C - 16, -18, -13], [C + 15, -9, -13], 15);
            m.panel = display(p, 15, [16., -8., -12.], Vec3::X);
            m.console = Some(p.cell(IVec3::new(C, -13, -18)));
            // Far enough back to take in the chair.
            m.reach = turned(p, IVec3::new(18, 22, 36));
            m.lever = Some(grip(p, [C + 19, -13, -13], IVec3::Z, IVec3::X, 19, false));
            m.seat = p.point(Vec3::new(32.5, 2.5, 6.5));
            m.spawn = Some(p.point(Vec3::new(32.5, 2.5, 48.5)));
            // Captain's chair.
            p.rect([C - 2, -23, 4], [C + 2, -15, 9], 4);
            p.rect([C - 7, -14, 0], [C + 7, -13, 13], 3);
            p.rect([C - 6, -12, 1], [C + 6, -12, 12], 5);
            p.rect([C - 7, -12, 13], [C + 7, 3, 15], 3);
            p.rect([C - 5, -10, 12], [C + 5, 2, 12], 5);
            p.rect([C - 4, 4, 13], [C + 4, 7, 15], 4);
            for s in [-1, 1] {
                p.rect([C + s * 8, -14, 5], [C + s * 9, -8, 7], 4);
                p.rect([C + s * 8, -8, 1], [C + s * 10, -7, 12], 3);
            }
            // Navigator to starboard, facing a radar on the wall.
            p.rect([85, -13, -18], [89, 17, 21], 3);
            p.rect([83, -12, -16], [84, 15, 19], 4);
            p.rect([82, -10, -14], [82, 13, 17], 26);
            p.rect([75, -23, -18], [89, -15, 21], 3);
            p.rect([74, -14, -18], [84, -14, 21], 4);
            for k in 0..6 {
                p.rect(
                    [76, -13, k * 6 - 15],
                    [79, -13, k * 6 - 12],
                    if k == 2 { 5 } else { 11 },
                );
            }
            p.rect([59, -23, -1], [63, -15, 4], 4);
            p.rect([54, -14, -5], [67, -13, 9], 3);
            p.rect([55, -12, -4], [66, -12, 8], 11);
            p.rect([51, -14, -5], [53, 3, 9], 3);
            p.rect([54, -10, -3], [54, 2, 7], 11);
            let ends = [Vec3::new(50., -24., -19.), Vec3::new(90., 18., 22.)].map(|q| p.point(q));
            m.nav = display(p, 26, [82., 14., -14.], Vec3::Z).map(|panel| Nav {
                panel,
                console: p.cell(IVec3::new(86, 0, 2)),
                seat: p.point(Vec3::new(61.5, 2.5, 2.5)),
                facing: (p.basis.quat() * Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2))
                    .normalize(),
                area: (ends[0].min(ends[1]), ends[0].max(ends[1])),
            });
        }
        "reactor" => {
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
        }
        "scrubber" => {
            p.rect([-26, -15, -22], [-18, 15, 22], 3);
            p.rect([-17, -14, -22], [-17, 14, 22], 4);
            p.rect([-16, -12, -18], [-16, 11, 13], 27);
            m.panel = display(p, 27, [-15., 12., 14.], Vec3::NEG_Z);
            m.console = Some(p.cell(IVec3::new(-20, 0, 0)));
            m.reach = turned(p, IVec3::new(16, 16, 24));
        }
        "drive" => {
            p.rect([-23, -23, 15], [23, 20, 25], 3);
            p.rect([-20, -11, 14], [20, 12, 15], 4);
            p.rect([-16, -9, 13], [15, 10, 13], 17);
            for k in -2..=2 {
                p.rect([k * 7 - 2, -20, 13], [k * 7 + 1, -14, 15], 9);
            }
            m.panel = display(p, 17, [16., 11., 13.], Vec3::NEG_X);
            m.console = Some(p.cell(IVec3::new(0, 0, 18)));
            m.reach = turned(p, IVec3::new(24, 14, 14));
            nozzle(p);
        }
        "bank" => {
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
        "windows" => {
            for s in [-1, 1] {
                for (a, b) in [(-18, 20), (44, 82)] {
                    for x in 20..=24 {
                        p.rect([s * x, -6, a], [s * x, 6, b], if x == 22 { 10 } else { 0 });
                    }
                }
            }
        }
        "cupola" => {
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
        "cargo door" => {
            for x in -27i32..=27 {
                for y in -27i32..=27 {
                    let e = rim(Class::Cargo, x, y);
                    if e < 20 {
                        p.rect([x, y, -31], [x, y, -20], 0);
                    } else if e <= 22 && x.abs() + y.abs() < 44 {
                        let stripe = if (x + y).rem_euclid(8) < 4 { 5 } else { 4 };
                        p.rect([x, y, -30], [x, y, -23], if e == 20 { 11 } else { stripe });
                    }
                }
            }
            // Guide rails run in from the door.
            for s in [-1, 1] {
                p.rect([s * 12, -23, -22], [s * 13, -22, 22], 5);
            }
        }
        "airlock" => {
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
                    let throat = 9. + 18. * crate::maths::powf((z - 44) as f32 / 48., 0.7);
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
