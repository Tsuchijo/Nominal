//! Turns a Design into voxels, power network, hatches and seams.
//!
//! Part-local cells are measured from the center cell of the part's first tile.
//! Shells reach 28 cells out, which leaves a 7 cell gap between neighbors. Only
//! mated ports bridge that gap, so a cut collar really does free a section.
use crate::{
    brick_origin,
    hatch::{opening, Hatch},
    items::{Item, Slot},
    life::{BAND, PIPE},
    modules::{Class, Module, Shape, Size, Stat, System},
    parts::{across, middle, slots, tray, Basis, Design, Joint, Part, GRID, TILE},
    press::{Pile, Tray},
    ship::{Circuit, Device, Mount, Nav, Panel, Pod, PodSpec, Role, Seam, Ship},
    switches::{Board, Plate},
    Volume, BRICKS,
};
use glam::{IVec3, Quat, Vec3};
pub struct Built {
    pub ship: Ship,
    pub hull: Volume,
    pub hatches: Vec<Hatch>,
    pub slots: Vec<Slot>,
    pub items: Vec<Item>,
    pub piles: Vec<Pile>,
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
/// What the life support built into a helm draws, in MW.
const HELM_AIR: f32 = 0.1;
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
            .map(|(c, size, item, only, hook)| {
                let (mut lo, hi) = tray(c, size);
                if only.is_some() {
                    // Held by a bracket on the wall behind it.
                    lo.y = 0;
                } else {
                    self.rect(lo.into(), hi.into(), 4);
                    self.rect([c.x - 1, lo.y, lo.z], [c.x + 1, lo.y, hi.z], 5);
                }
                // Upright on a wall, and sideways to it.
                let [x, _, z] = self.basis.0.map(|a| a.as_vec3());
                let turn = match hook {
                    // The muzzle up, and the grip away from the shelf.
                    Some(sides) => {
                        let [out, grip] = sides.map(|s| self.basis.0[0] * s.x + self.basis.0[1] * s.y + self.basis.0[2] * s.z);
                        let (top, aft) = (-grip.as_vec3(), out.cross(grip).as_vec3());
                        let aft = if aft.y > 0. { -aft } else { aft };
                        glam::Mat3::from_cols(top.cross(aft), top, aft)
                    }
                    None => glam::Mat3::from_cols((-z).cross(x), -z, x),
                };
                // Flat on what is mounted, and on edge in a rack along a wall.
                let up = self.basis.0[1].as_vec3();
                let side = if module.mount.is_some() { up } else { x * -(c.x.signum() as f32) };
                let side = if side == glam::Vec3::ZERO { x } else { side };
                let top = if side.y.abs() > 0.5 { x } else { glam::Vec3::Y };
                let pose = glam::Mat3::from_cols(side, top, side.cross(top));
                let slot = Slot {
                    pos: self.cell(c).as_vec3() + 0.5,
                    size,
                    root: self.cell(match hook {
                        Some([out, grip]) => c - out - grip,
                        None => c.with_y(lo.y),
                    }),
                    up: {
                        let out = hook.map_or(IVec3::Y, |h| h[0]);
                        self.basis.0[0] * out.x + self.basis.0[1] * out.y + self.basis.0[2] * out.z
                    },
                    only: only.map(|k| (k, glam::Quat::from_mat3(&turn))),
                    pose: glam::Quat::from_mat3(&pose),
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
/// The circuits of a module. Rows are ranked here and closed up once every circuit is known.
pub(crate) fn wire(circuits: &mut Vec<Circuit>, guns: &mut usize, id: u16, module: Module, stats: &crate::modules::Stats, facing: IVec3) {
    let mut add = |device, label, rank: usize, mw, requested| {
        circuits.push(Circuit {
            device,
            pod: id,
            label,
            row: rank * 10,
            mw,
            requested,
            fed: false,
            up: requested as u8 as f32,
            live: false,
        })
    };
    let draw = stats.get(Stat::Draw);
    match module.system {
        System::Helm => {
            add(Device::Guidance, "GUIDANCE", 1, draw, true);
            if stats.get(Stat::Rooms) > 0. {
                add(Device::LifeSupport, "LIFE SUPP", 1, HELM_AIR, true);
                circuits.last_mut().unwrap().row += 1;
            }
        }
        System::LifeSupport => {
            add(Device::LifeSupport, "LIFE SUPP", 1, draw, true);
            circuits.last_mut().unwrap().row += 1;
        }
        System::Engine => {
            // One switch for each direction of thrust.
            let (n, label) = [
                (IVec3::NEG_Z, "MAIN DRIVE"),
                (IVec3::Z, "RETROS"),
                (IVec3::NEG_X, "PORT DRIVE"),
                (IVec3::X, "STBD DRIVE"),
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
                row: 30,
                mw: draw * 0.6,
                requested: false,
                fed: false,
                up: 0.,
                live: false,
            });
        }
        System::Railgun | System::Burstrail => {
            let n = (*guns).min(2);
            *guns += 1;
            let label = ["RAILGUN", "RAILGUN 2", "OTHER GUNS"][n];
            add(Device::Rail, label, 4, 0., true);
            circuits.last_mut().unwrap().row += n;
        }
        System::Chaingun => {
            add(Device::Chain, "CHAIN GUNS", 4, draw, true);
            circuits.last_mut().unwrap().row += 4;
        }
        System::Beam => {
            add(Device::Beam, "CUTTER", 4, 0., true);
            circuits.last_mut().unwrap().row += 5;
        }
        System::Pulse => {
            add(Device::Pulse, "PULSE LAS", 4, 0., true);
            circuits.last_mut().unwrap().row += 7;
        }
        System::Autocannon | System::Artillery | System::Fragcannon => {
            add(Device::Cannon, "CANNONS", 4, draw, true);
            circuits.last_mut().unwrap().row += 8;
        }
        System::Torpedo => {
            add(Device::Tube, "TORPEDOES", 4, draw, true);
            circuits.last_mut().unwrap().row += 3;
        }
        System::Arm => {
            add(Device::Arm, "ROBOT ARM", 4, draw, true);
            circuits.last_mut().unwrap().row += 6;
        }
        System::DroneBay => {
            add(Device::Drones, "DRONE BAY", 9, draw, true);
            circuits.last_mut().unwrap().row += 1;
        }
        System::Crafter => {
            add(Device::Crafter, "CRAFTER", 9, 0., true);
            circuits.last_mut().unwrap().row += 2;
        }
        System::Refinery => {
            add(Device::Refinery, "REFINERY", 9, 0., true);
            circuits.last_mut().unwrap().row += 5;
        }
        System::RepairStation => {
            add(Device::Bots, "BOTS", 9, draw, true);
            circuits.last_mut().unwrap().row += 3;
        }
        System::Medbay => {
            add(Device::Medbay, "MEDBAY", 9, draw, true);
            circuits.last_mut().unwrap().row += 4;
        }
        System::Rcs => add(Device::Rcs, "THRUSTERS", 5, draw, true),
        System::Radiator => add(Device::Radiator, "RADIATORS", 6, draw, true),
        System::Evaporator => add(Device::Evaporator, "EVAPORATOR", 7, draw, false),
        System::PointDefense => add(Device::PointDefense, "POINT DEF", 8, draw, true),
        System::Floodlight => add(Device::Floodlight, "FLOODS", 9, draw, true),
        System::None
        | System::Reactor
        | System::Battery
        | System::Tank
        | System::Camera
        | System::ArmStation
        | System::Depot
        | System::DroneStation
        | System::Viewing
        | System::WeaponsStation
        | System::Solar
        | System::LifeSensor
        | System::SystemSensor
        | System::DefenseSensor
        | System::Socket
        | System::Bracket => {}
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
            label: "CAB LIGHTS",
            row: 0,
            mw,
            requested: true,
            fed: false,
            up: 1.,
            live: false,
        });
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
    let mut tiles = vec![u16::MAX; (GRID.x * GRID.y * GRID.z) as usize];
    let mut places: Vec<(Slot, Option<usize>)> = Vec::new();
    let mut guns = 0;
    // Corner, directions, size, and whether it is the tray of a compactor.
    let mut stacks: Vec<(IVec3, [IVec3; 3], IVec3, Tray)> = Vec::new();
    let pod = |id: u16, module: Module, run: u32, mount: Mount| {
        let stats = module.stats(run);
        let role = match module.system {
            System::Helm => Role::Bridge,
            System::Reactor => Role::Distribution,
            System::Engine => Role::Engine,
            System::Battery => Role::Storage,
            System::ArmStation => Role::Arm,
            System::DroneStation => Role::Drone,
            System::Viewing => Role::Passenger,
            System::WeaponsStation => Role::Weapons,
            // Weapons outside are worked from a station.
            s if s.weapon() && module.mount.is_none() => Role::Weapons,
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
        p.price = module.price;
        p.kind = module.id;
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
        stock_up(&mut shelves, part.stock);
        places.extend(shelves);
        for &(at, n) in &part.module.piles {
            stacks.push((pen.cell(at), pen.basis.0, n, Tray::Pen));
        }
        let tall = own[..part.module.enclosed().len()]
            .iter()
            .any(|t| t.with_y(part.at.y) == part.at && t.y != part.at.y);
        // The same as where the copper is laid, or a room on its end gets no power.
        let hall = part.module.shape == Shape::Room && part.module.size.y > 1;
        let tall = tall && !hall;
        let hub = if part.module.shape == Shape::Hangar {
            middle(part.at) + Basis::of(part.rot).apply(IVec3::NEG_Y) * 22
        } else {
            trunk_hub(part.at, tall || vertical(part.at, &joints))
        };
        mount.feed = (hub - 1, hub + 1);
        // A hangar gets its own once the pipes are laid.
        let hub = pipe_hub(part.at, tall || vertical(part.at, &joints));
        mount.air = (hub - 1, hub + 1);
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
        // People stand on the lower deck of a hall.
        let floor = own.iter().map(|t| t.y).min().unwrap_or(0);
        let on: Vec<Vec3> = (own.iter().filter(|t| !hall || t.y == floor)).map(|t| middle(*t).as_vec3()).collect();
        p.center = on.iter().sum::<Vec3>() / on.len() as f32;
        p.facing = front;
        let place = |(a, b): (IVec3, IVec3)| {
            let (a, b) = (pen.cell(a), pen.cell(b));
            (a.min(b), a.max(b))
        };
        p.core = part.module.core.map(place);
        p.hold = part.module.hold.map(place);
        wire(&mut circuits, &mut guns, i as u16, part.module, &p.stats, front);
        pods.push(p);
    }
    for j in &joints {
        let c = middle(j.tile) + j.dir * (TILE / 2);
        collar(&mut v, c, j.dir, j.open, j.class);
        let axis = normal_axis(j.dir);
        if j.open {
            let mut h = Hatch::sized(c, axis, j.class).shut(&mut v);
            // There is no air on the other side of the door to a hangar.
            let bay = |i: usize| design.parts[i].module.shape == Shape::Hangar;
            h.outer = bay(j.parts.0) || bay(j.parts.1);
            hatches.push(h);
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
    // Walls without a door get a screen, now that it is known where those are.
    let mut glass: Vec<(IVec3, IVec3)> = Vec::new();
    for (i, part) in design.parts.iter().enumerate() {
        if part.module.system != System::Viewing {
            continue;
        }
        let doors: Vec<IVec3> = (joints.iter().filter(|j| j.open))
            .filter(|j| j.parts.0 == i || j.parts.1 == i)
            .map(|j| middle(j.tile) + j.dir * (TILE / 2))
            .collect();
        let (at, basis) = (middle(part.at + shift), Basis::of(part.rot));
        for wall in 0..4 {
            let mut pen = facing_wall(&mut v, at, basis, wall);
            let found = wall_screens(&mut pen, &doors, &mut glass);
            pods[i].mount.walls[wall] = found;
        }
    }
    // Copper and air last. They pass through every wall and collar on their way.
    for (i, part) in design.parts.iter().enumerate() {
        let own: Vec<IVec3> = part.tiles().map(|t| t + shift).collect();
        // Reserved tiles hold nozzles and the like, not wiring.
        let own = &own[..part.module.enclosed().len()];
        if part.module.shape == Shape::Hangar {
            let ways = joints.iter().filter_map(|j| {
                if j.parts.0 == i {
                    Some((j.tile, j.dir))
                } else {
                    (j.parts.1 == i).then_some((j.tile + j.dir, -j.dir))
                }
            });
            bay_copper(&mut v, own, ways.clone(), Basis::of(part.rot).apply(IVec3::NEG_Y));
            let m = &mut pods[i].mount;
            bay_pipes(&mut v, own, ways, m, Basis::of(part.rot).apply(IVec3::Z));
            continue;
        }
        if part.module.shape == Shape::Works {
            continue;
        }
        let hall = part.module.shape == Shape::Room && part.module.size.y > 1;
        let floor = own.iter().map(|t| t.y).min().unwrap_or(0);
        for (k, &t) in own.iter().enumerate() {
            // Everything runs under the lower deck of a hall.
            if hall && t.y > floor {
                continue;
            }
            let mut dirs: Vec<IVec3> = own
                .iter()
                .map(|o| *o - t)
                .filter(|d| d.length_squared() == 1 && !(hall && d.y != 0))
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
            let roofed = |t: IVec3| {
                let i = own.iter().position(|o| *o == t);
                i.is_none_or(|i| part.module.roofed(part.module.enclosed()[i]))
            };
            if !part.module.roofed(part.module.enclosed()[k]) {
                continue;
            }
            dirs.retain(|d| roofed(t + *d));
            pipes(&mut v, t, &dirs, slim);
        }
        for j in joints.iter().filter(|j| hall && j.open) {
            let (t, d) = if j.parts.0 == i { (j.tile, j.dir) } else { (j.tile + j.dir, -j.dir) };
            if (j.parts.0 == i || j.parts.1 == i) && (t.y > floor || d.y < 0) {
                hall_ways(&mut v, own, t, d);
            }
        }
    }
    // Corner marks show where equipment goes and how large it may be.
    for p in &design.parts {
        let p = Part {
            at: p.at + shift,
            ..*p
        };
        for h in p.hardpoints() {
            if h.inside() && p.module.shape != Shape::Hangar {
                continue;
            }
            if h.inside() {
                // Brackets on the wall, which is not flat enough to mark.
                let n: i32 = if h.size == Size::Large { 20 } else { 11 };
                let c = middle(h.tile) + h.cell;
                for (a, b) in (-n..=n).flat_map(|a| (-n..=n).map(move |b| (a, b))) {
                    let (far, near) = (a.abs().max(b.abs()), a.abs().min(b.abs()));
                    if far >= n - 1 && near > n - n / 3 - 1 {
                        let q = c + across(h.dir, 0, a, b);
                        v.set(q - h.dir, 5);
                        v.set(q - h.dir * 2, 3);
                    }
                }
                continue;
            }
            // One mark for the whole face, whatever goes on it.
            if h.size != Size::Large {
                continue;
            }
            let (n, m): (i32, u8) = match p.module.shape {
                Shape::Tube | Shape::Shaft => (11, 4),
                _ => (20, 5),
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
    // A camera in every room, before equipment, so that it stays where it is when
    // the crew adds some.
    let kept: Vec<(IVec3, IVec3)> = places
        .iter()
        .map(|(s, _)| {
            let h = IVec3::splat(crate::modules::slot_half(s.size) + 1);
            let c = s.pos.floor().as_ivec3();
            (c - h, c + h)
        })
        .chain(glass.iter().copied())
        .collect();
    let rooms: Vec<(usize, Vec<IVec3>)> = (design.parts.iter().enumerate())
        .filter(|(_, p)| p.module.walkable)
        .map(|(i, p)| {
            let own = p.tiles().take(p.module.enclosed().len());
            (i, own.map(|t| t + shift).collect())
        })
        .collect();
    let mut eyes: Vec<crate::sensors::Eye> = Vec::new();
    for (i, own) in &rooms {
        eyes.extend(crate::sensors::hang(&mut v, *i, own, &kept));
    }
    let layout = crate::dress::layout(&v, design, shift);
    // Equipment goes on over the finished skin.
    // What stands inside comes first, so that the loading hatches of weapons find
    // whatever is left of the walls.
    let fitted = design.gear.iter();
    let fitted = fitted.filter_map(|g| Some((*g, design.hardpoint(g)?)));
    let mut fitted: Vec<_> = design.built().chain(fitted).enumerate().collect();
    fitted.sort_by_key(|(_, (g, _))| !g.loose());
    let first = pods.len();
    let mut extra: Vec<(usize, Pod)> = Vec::new();
    for (k, (g, h)) in fitted {
        let at = middle(g.tile + shift) + h.cell;
        // Where a room lies on its side, the trunk or an air pipe may run right
        // under what is on its walls. It carries on through.
        let (lo, hi) = g.bounds(&h);
        let mut lines = Vec::new();
        if g.inside() {
            // With the packing under it.
            let deep = if g.module.system == System::Socket {
                0
            } else {
                2
            };
            let (a, b) = (lo.min(lo - g.dir * deep), hi.max(hi - g.dir * deep));
            let all = crate::ship::cells((a + shift * TILE, b + shift * TILE));
            let line = |c: &(IVec3, u8)| matches!(c.1, 9 | 13 | PIPE | BAND);
            lines = all.map(|c| (c, v.get(c))).filter(line).collect();
        }
        let mut pen = Pen {
            v: &mut v,
            at,
            basis: g.basis(),
        };
        if g.inside() && g.module.system != System::Socket {
            // Packing between it and the ribs of the wall.
            let (lo, hi) = g.module.bounds;
            pen.rect([lo.x, -2, lo.z], [hi.x, -1, hi.z], 3);
        }
        let (mid, frame) = g.frame(at);
        let mut mount = fit(
            &mut Pen {
                v: pen.v,
                at: mid,
                basis: frame,
            },
            g.module,
        );
        pen.drawing(g.module);
        let mut shelves = pen.shelves(g.module);
        if !g.inside() {
            let truss = design.parts.iter().any(|p| p.module.shape == Shape::Truss && p.tiles().any(|t| t == g.tile));
            let foot = (lo + shift * TILE, hi + shift * TILE);
            stand(pen.v, foot, middle(g.tile + shift), &g, h.cell, truss);
        }
        for (c, m) in lines {
            pen.v.set(c, m);
        }
        stock_up(&mut shelves, g.stock);
        places.extend(shelves);
        for &(p, n) in &g.module.piles {
            let tray = match g.module.system {
                System::Crafter => Tray::Made,
                _ if g.module.fixtures.iter().any(|f| f == "compactor") => Tray::Cubes,
                _ => Tray::Pen,
            };
            stacks.push((pen.cell(p), pen.basis.0, n, tray));
        }
        let host = design
            .parts
            .iter()
            .position(|p| p.tiles().any(|t| t == g.tile));
        mount.console = mount.console.or(Some(at));
        mount.feed = host.map_or((at, at), |i| pods[i].mount.feed);
        if let Some(i) = host.filter(|_| g.inside()) {
            mount.air = pods[i].mount.air;
        }
        if g.module.stats(0).get(Stat::Battery) > 0. {
            mount.battery = mount.battery.or(mount.console);
        }
        let id = (first + k) as u16;
        let mut p = pod(id, g.module, g.run, mount);
        p.bounds = Some((lo + shift * TILE, hi + shift * TILE));
        p.core = p.bounds;
        p.hold = g.module.hold.map(|(a, b)| {
            let (a, b) = (at + g.basis().apply(a), at + g.basis().apply(b));
            (a.min(b), a.max(b))
        });
        p.center = (lo + hi + 1).as_vec3() * 0.5 + (shift * TILE).as_vec3();
        p.normal = g.dir;
        p.inside = g.inside();
        p.facing = g.basis().apply(IVec3::NEG_Z);
        if g.module.system == System::Camera {
            // A dome looks straight out. The others look along the hull.
            let out = if g.module.id == "CAMERA_DOME" {
                p.facing = g.dir;
                IVec3::new(0, 10, 0)
            } else {
                IVec3::new(0, 4, -8)
            };
            let eye = (at + g.basis().apply(out)).as_vec3() + 0.5;
            p.view = (eye, crate::camera::level(p.facing.as_vec3()));
        }
        if g.module.system.weapon() {
            let dome = at + g.dir * crate::gunnery::DOME;
            p.mount.seat = dome.as_vec3() + 0.5;
            // On a side it looks straight out, and along the hull elsewhere.
            let way = if g.dir.y == 0 { g.dir } else { p.facing };
            p.mount.facing = crate::camera::level(way.as_vec3());
        }
        if !g.inside() && p.rounds > 0. {
            p.mount.port = port(pen.v, at, g.dir, &places);
            p.mount.hoist = host.is_some_and(|h| !design.parts[h].module.walkable);
        }
        p.aim = g.dir.as_vec3();
        p.host = host;
        wire(&mut circuits, &mut guns, id, g.module, &p.stats, p.facing);
        extra.push((k, p));
    }
    extra.sort_by_key(|e| e.0);
    pods.extend(extra.into_iter().map(|e| e.1));
    christen(design, &mut pods);
    buttons(&mut v, &hatches, &tiles, &mut pods, &places);
    // Every port gets a wire of its own, so look at the trunk before any are laid.
    let ports: Vec<_> = pods
        .iter()
        .enumerate()
        .filter(|(_, p)| p.system == System::Socket)
        .filter_map(|(i, p)| {
            let trunk = crate::ship::spread(p.mount.feed, |c| matches!(v.get(c), 9 | 13));
            Some((i, p.host?, p.bounds?, trunk))
        })
        .collect();
    let mut full = glass;
    for (s, _) in &places {
        let (c, h) = (
            s.pos.floor().as_ivec3(),
            crate::modules::slot_half(s.size) + 1,
        );
        full.push((c - h, c + h));
    }
    for (at, axes, n, _) in &stacks {
        let far = *n * crate::press::CUBE - 1;
        let end = *at + axes[0] * far.x + axes[1] * far.y + axes[2] * far.z;
        full.push((at.min(end), at.max(end)));
    }
    let mut vents = Vec::new();
    // Rooms that hold air get a vent in every tile, if there is space for one.
    for (i, part) in design.parts.iter().enumerate() {
        if !part.module.walkable || part.module.shape == Shape::Hangar {
            continue;
        }
        let tiles = part.tiles().take(part.module.enclosed().len());
        for t in tiles {
            vents.extend(vent(&mut v, t + shift, &full).map(|c| (i, c)));
        }
    }
    for (i, host, (a, b), trunk) in ports {
        let part = &design.parts[host];
        let own: Vec<IVec3> = part.tiles().map(|t| t + shift).collect();
        let own = &own[..part.module.enclosed().len()];
        let path = lead(&v, own, &full, (a, b, pods[i].normal), &trunk);
        for c in &path {
            v.set(*c, 9);
        }
        if let Some(c) = path.first() {
            pods[i].mount.feed = (*c, *c);
        }
    }
    let (mut beacons, mut speakers) = (Vec::new(), Vec::new());
    for part in &design.parts {
        let own: Vec<IVec3> = part.tiles().map(|t| t + shift).collect();
        let own = &own[..part.module.enclosed().len()];
        if !part.module.walkable {
            continue;
        }
        for t in own {
            let tile = (t.x + GRID.x * (t.y + GRID.y * t.z)) as usize;
            if let Some((c, speaker)) = beacon(&mut v, *t, &places, &vents) {
                beacons.push((tile, c));
                speakers.push(speaker);
            }
        }
    }
    // Whatever came later may have knocked a camera off its corner.
    for (i, own) in &rooms {
        let at = eyes.iter().position(|e| e.pod == *i);
        if at.is_some_and(|k| !eyes[k].whole(&v)) || at.is_none() {
            if let Some(k) = at {
                eyes.remove(k).clear(&mut v);
            }
            eyes.extend(crate::sensors::hang(&mut v, *i, own, &full));
        }
    }
    for m in pods.iter_mut().map(|p| &mut p.mount) {
        for q in m.panel.iter_mut().chain(m.nav.as_mut().map(|n| &mut n.panel)) {
            crate::crt::measure(&v, q);
        }
    }
    // Out from behind the frame that its screen gets.
    let bare = |m: &&mut Mount| crate::crt::on() && m.board.is_none();
    for m in pods.iter_mut().map(|p| &mut p.mount).filter(bare) {
        if let (Some(b), Some(q)) = (&mut m.breaker, &m.panel) {
            let side = (b.at - q.corner).dot(q.across) - 16.;
            b.at += q.across * side.signum() * 2.;
        }
    }
    // Some places have to stay empty without being made of cells.
    let kept = keep(&mut v, &pods, places.iter().map(|(s, _)| s), &eyes);
    crate::dress::dress(&mut v, design, shift, layout.as_deref());
    crate::crt::bezels(&mut v, &mut pods);
    for c in kept {
        v.set(c, 0);
    }
    let piles = stacks
        .into_iter()
        .map(|(at, axes, n, tray)| Pile::new(at, axes, n, tray, &v))
        .collect();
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
            let mut item = Item::new(kind, slot.pos);
            item.secure(i, &slot);
            items.push(item);
        }
        slots.push(slot);
    }
    let mut ship = Ship::wire(pods, circuits, seams, anchor);
    ship.tiles = tiles;
    ship.beacons = beacons;
    ship.speakers = speakers;
    ship.vents = vents;
    ship.eyes = eyes;
    for p in &mut ship.pods {
        p.router = p.router_left(&v);
        p.glass = p.harm(&v).is_some_and(|h| h.share == 0.);
        if matches!(
            p.system,
            System::PointDefense
                | System::Camera
                | System::LifeSensor
                | System::SystemSensor
                | System::DefenseSensor
        ) || p.bounds.is_some() && p.system.weapon()
        {
            p.whole = p.cells_left(&v);
        }
    }
    ship.inspect(&v);
    ship.solve(0.);
    let center = center_of_mass(&v);
    Built {
        ship,
        hull: v,
        hatches,
        slots,
        items,
        piles,
        center,
        spawn,
    }
}
/// Plain rooms go by what is in them, so that lists of rooms can be told apart.
fn christen(design: &Design, pods: &mut [Pod]) {
    for (i, part) in design.parts.iter().enumerate() {
        if part.module.roomy() && part.module.system == System::None {
            pods[i].spec.name = design.title(i);
        }
    }
}
/// Put on the shelves what the design says.
fn stock_up(shelves: &mut [(Slot, Option<usize>)], stock: Option<crate::parts::Stock>) {
    let Some(stock) = stock else { return };
    for ((_, held), n) in shelves.iter_mut().filter(|s| s.0.only.is_none()).zip(stock) {
        *held = (n as usize).checked_sub(1);
    }
}
/// Fills the empty cells in front of every switch on a wall and every camera, and
/// those that a stored item takes up. Tells which.
fn keep<'a>(
    v: &mut Volume,
    pods: &[Pod],
    slots: impl Iterator<Item = &'a Slot>,
    eyes: &[crate::sensors::Eye],
) -> Vec<IVec3> {
    let mut kept = Vec::new();
    if crate::dress::look() == crate::dress::Look::Classic {
        return kept;
    }
    let mut hold = |c: IVec3| {
        if v.get(c) == 0 {
            v.set(c, 20);
            kept.push(c);
        }
    };
    let cube = |h: i32| {
        (-h..=h).flat_map(move |x| (-h..=h).flat_map(move |y| (-h..=h).map(move |z| IVec3::new(x, y, z))))
    };
    for slot in slots {
        let c = slot.pos.floor().as_ivec3();
        cube(crate::modules::slot_half(slot.size) - 1).for_each(|o| hold(c + o));
    }
    for (eye, turn) in eyes.iter().map(|e| e.view) {
        for d in 0..12 {
            let c = (eye + turn * Vec3::NEG_Z * d as f32).floor().as_ivec3();
            cube(1).for_each(|o| hold(c + o));
        }
    }
    for m in pods.iter().map(|p| &p.mount) {
        for s in [m.breaker, m.switch].into_iter().chain(m.buttons).flatten() {
            for (a, b) in (-3..=3).flat_map(|a| (-4..=4).map(move |b| (a, b))) {
                for d in 0..8 {
                    let p = s.at + s.right * a as f32 + s.up * b as f32 + s.out() * (d as f32 + 0.5);
                    hold(p.floor().as_ivec3());
                }
            }
        }
    }
    kept
}
/// Pressure switches on the far side of every hatch of an airlock, beside the
/// door, for whoever is waiting out there.
fn buttons(
    v: &mut Volume,
    hatches: &[Hatch],
    tiles: &[u16],
    pods: &mut [Pod],
    places: &[(Slot, Option<usize>)],
) {
    let room = |c: IVec3| {
        let t = c.div_euclid(IVec3::splat(TILE));
        let inside = t.cmpge(IVec3::ZERO).all() && t.cmplt(GRID).all();
        let i = inside.then(|| tiles[(t.x + GRID.x * (t.y + GRID.y * t.z)) as usize]);
        i.filter(|i| *i != u16::MAX).map(usize::from)
    };
    let patch = || (-2..=2).flat_map(|a| (-2..=2).map(move |b| (a, b)));
    // Close to the rim of the door, to the side if there is a choice.
    let mut spots: Vec<(i32, i32)> = (-45..=45)
        .flat_map(|a| (-45..=45).map(move |b| (a, b)))
        .filter(|(a, b)| ring(*a, *b) >= 24)
        .collect();
    spots.sort_by_key(|(a, b)| (a * a + 2 * b * b, -a, -b));
    for h in hatches {
        for out in [IVec3::AXES[h.axis], -IVec3::AXES[h.axis]] {
            let Some(lock) = room(h.center - out * 12) else {
                continue;
            };
            if pods[lock].mount.switch.is_none() || room(h.center + out * 12) == Some(lock) {
                continue;
            }
            // The last free cell from there to the wall, if that is flat.
            let level = |from: IVec3, out: IVec3, fill: i32| {
                let deep = (0..28).find(|n| v.get(from - out * *n) != 0)?;
                let face = from - out * (deep - 1);
                let clear = patch().all(|(a, b)| {
                    let q = face + across(out, 0, a, b);
                    // The plate hides a step of one cell.
                    let back = (1..=fill).map(|n| v.get(q - out * n)).find(|m| *m != 0);
                    // A block may cover the ring of a port as well.
                    let holds = matches!(back, Some(1..=4)) || fill > 2 && matches!(back, Some(5 | 11));
                    holds && (0..14).all(|n| v.get(q + out * n) == 0)
                });
                let stored = places.iter().any(|(s, _)| {
                    let to = (s.pos.floor().as_ivec3() - face).abs();
                    to.max_element() < crate::modules::slot_half(s.size) + 5
                });
                (deep > 0 && clear && !stored).then_some((face, out))
            };
            let flat = |from: IVec3, out: IVec3| level(from, out, 2);
            let beside = spots
                .iter()
                .find_map(|&(a, b)| flat(h.center + across(out, 0, a, b) + out * 24, out));
            // Hallways have no wall next to the door, only along the sides.
            let along = || {
                (12..=36).find_map(|k| {
                    let sides = [(1, 0), (-1, 0), (0, 1), (0, -1)];
                    sides.into_iter().find_map(|(a, b)| {
                        let side = across(out, 0, a, b);
                        (-8..=8).find_map(|l| {
                            let from = h.center + out * k + across(out, 0, b * l, a * l);
                            flat(from, -side)
                        })
                    })
                })
            };
            // A hull without bands may have only its cut edge there: put a block on it.
            let block = || {
                let plain = crate::dress::look() == crate::dress::Look::Main;
                let mut spots = spots.iter().filter(|_| plain);
                spots.find_map(|&(a, b)| level(h.center + across(out, 0, a, b) + out * 24, out, 8))
            };
            let plain = beside.or_else(along);
            let blocky = plain.is_none();
            let Some((face, out)) = plain.or_else(block) else {
                continue;
            };
            if blocky {
                for (a, b) in patch() {
                    let q = face + across(out, 0, a, b);
                    for n in (1..8).take_while(|n| v.get(q - out * *n) == 0).collect::<Vec<_>>() {
                        v.set(q - out * n, 4);
                    }
                }
            }
            let mut free = pods[lock].mount.buttons.iter_mut();
            if let Some(b) = free.find(|b| b.is_none()) {
                let (out, up) = (out.as_vec3(), if out.y == 0 { Vec3::Y } else { Vec3::Z });
                let at = face.as_vec3() + 0.5 - out * 0.5;
                *b = Some(Plate::new(at, out, up));
            }
        }
    }
}
/// First wall from `from` against `out`, if a patch of it reaching `half` cells to
/// each side is flat and nothing is in front. Gives the free cell on it. Nearer
/// than a wall can be there is only furniture, and farther an opening.
fn flat(
    v: &Volume,
    places: &[(Slot, Option<usize>)],
    from: IVec3,
    out: IVec3,
    half: i32,
) -> Option<IVec3> {
    let deep = (0..=28).find(|n| v.get(from - out * *n) != 0)?;
    if deep < 18 {
        return None;
    }
    let face = from - out * (deep - 1);
    let mut patch = (-half..=half).flat_map(|a| (-half..=half).map(move |b| (a, b)));
    let clear = patch.all(|(a, b)| {
        let q = face + across(out, 0, a, b);
        matches!(v.get(q - out), 1..=4) && (0..8).all(|n| v.get(q + out * n) == 0)
    });
    let stored = places.iter().any(|(s, _)| {
        let to = (s.pos.floor().as_ivec3() - face).abs();
        to.max_element() < crate::modules::slot_half(s.size) + half + 2
    });
    (clear && !stored).then_some(face)
}
/// Places on a wall, nearest first to (0, `level`).
fn near(level: i32) -> Vec<(i32, i32)> {
    let mut all: Vec<(i32, i32)> = (-24..=24)
        .flat_map(|a| (-24..=24).map(move |b| (a, b)))
        .collect();
    all.sort_by_key(|(a, b)| (a * a + (b - level).pow(2), *a, *b));
    all
}
/// The way for a thin wire from a power port to the trunk of its room: along walls
/// and floor, with as few bends as it can, and clear of doors and of `full`.
fn lead(
    v: &Volume,
    own: &[IVec3],
    full: &[(IVec3, IVec3)],
    (lo, hi, out): (IVec3, IVec3, IVec3),
    trunk: &std::collections::HashSet<IVec3>,
) -> Vec<IVec3> {
    use std::{cmp::Reverse, collections::BinaryHeap, collections::HashMap};
    /// What a bend costs, in cells.
    const BEND: u32 = 12;
    /// And crossing a light or an air pipe.
    const CROSS: u32 = 12;
    let dirs = [
        IVec3::NEG_Y,
        IVec3::X,
        IVec3::NEG_X,
        IVec3::Z,
        IVec3::NEG_Z,
        IVec3::Y,
    ];
    let free = |c: IVec3| {
        let t = c.div_euclid(IVec3::splat(TILE));
        let off = c - middle(t);
        // Not into the frame of a door, where a hatch may slide.
        let room = own.contains(&t)
            && IVec3::AXES.into_iter().all(|a| {
                let far = off.dot(a);
                far.abs() <= 24 || own.contains(&(t + a * far.signum()))
            });
        room && v.get(c) == 0
            && !full
                .iter()
                .any(|(a, b)| c.cmpge(*a).all() && c.cmple(*b).all())
    };
    // Held by a surface of these materials, or just around the edge of one.
    let held = |c: IVec3, by: fn(u8) -> bool| {
        (-1..=1).any(|x| {
            (-1..=1).any(|y| {
                (-1..=1).any(|z| {
                    let d = IVec3::new(x, y, z);
                    d.length_squared() <= 2 && by(v.get(c + d))
                })
            })
        })
    };
    // What a step there costs. Nothing goes over screens, lamps or other copper.
    let price = |c: IVec3| {
        if !free(c) {
            None
        } else if held(c, |m| matches!(m, 1..=5 | 7)) {
            Some(1)
        } else if held(c, |m| !matches!(m, 0 | 9 | 12..=18 | 26..=29)) {
            Some(CROSS)
        } else {
            None
        }
    };
    // Keyed by place and by the way it was entered.
    type Step = (u32, [i32; 3], usize);
    let mut open: BinaryHeap<Reverse<Step>> = BinaryHeap::new();
    let mut from: HashMap<([i32; 3], usize), (u32, Option<usize>)> = HashMap::new();
    let mid = (lo + hi) / 2;
    for (k, d) in dirs.iter().enumerate().filter(|(_, d)| d.dot(out) == 0) {
        let c = mid + *d * 3;
        if price(c).is_some() {
            from.insert((c.to_array(), k), (0, None));
            open.push(Reverse((0, c.to_array(), k)));
        }
    }
    while let Some(Reverse((cost, at, k))) = open.pop() {
        if from[&(at, k)].0 < cost {
            continue;
        }
        let c = IVec3::from(at);
        if dirs.iter().any(|d| trunk.contains(&(c + *d))) {
            let (mut path, mut here) = (vec![c], (at, k));
            while let Some(last) = from[&here].1 {
                let back = IVec3::from(here.0) - dirs[here.1];
                path.push(back);
                here = (back.to_array(), last);
            }
            path.reverse();
            return path;
        }
        for (n, d) in dirs.iter().enumerate() {
            let q = c + *d;
            let Some(step) = price(q) else {
                continue;
            };
            let sum = cost + step + if n == k { 0 } else { BEND };
            let key = (q.to_array(), n);
            if from.get(&key).is_some_and(|f| f.0 <= sum) {
                continue;
            }
            from.insert(key, (sum, Some(k)));
            open.push(Reverse((sum, key.0, n)));
        }
    }
    Vec::new()
}
/// An emergency light on the ceiling, or else high up on a wall, and the loudspeaker of the
/// ship next to it. Where there is no room for one it is inside the light.
fn beacon(
    v: &mut Volume,
    tile: IVec3,
    places: &[(Slot, Option<usize>)],
    vents: &[(usize, IVec3)],
) -> Option<(IVec3, (IVec3, u8))> {
    let c = middle(tile);
    let top = near(0)
        .into_iter()
        .map(|(a, b)| (IVec3::new(a, 0, b), IVec3::NEG_Y));
    let sides = near(18)
        .into_iter()
        .filter(|(_, b)| *b > 4)
        .flat_map(|(a, b)| {
            [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z]
                .map(|out| (IVec3::new(out.z, 0, out.x) * a + IVec3::Y * b, out))
        });
    let (face, out) = top.chain(sides).find_map(|(at, out)| {
        let face = flat(v, places, c + at, out, 1)?;
        // Not on a vent.
        let close = |(_, p): &(usize, IVec3)| (*p - face).abs().max_element() < 7;
        (!vents.iter().any(close)).then_some((face, out))
    })?;
    for (a, b) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
        for n in 0..2 {
            v.set(face + across(out, n, a, b), crate::beacon::LAMP);
        }
    }
    // A dark box with slots, as wide as the light and twice as long.
    let places = [(1, 0), (-1, 0), (0, 1), (0, -1)].map(|(x, y)| {
        let cells = (2..=7).flat_map(move |far| (-1..=1).map(move |side| (far, side)));
        cells.map(move |(far, side)| (far, side, x * far + y * side, y * far + x * side)).collect::<Vec<_>>()
    });
    let free = |all: &&Vec<(i32, i32, i32, i32)>| {
        all.iter().all(|(.., a, b)| {
            let q = face + across(out, 0, *a, *b);
            let vent = vents.iter().any(|(_, p)| (*p - q).abs().max_element() < 5);
            !vent && matches!(v.get(q - out), 1..=4) && (0..8).all(|n| v.get(q + out * n) == 0)
        })
    };
    let Some(all) = places.iter().find(free) else {
        return Some((face, (face, crate::beacon::LAMP)));
    };
    for (far, side, a, b) in all {
        v.set(face + across(out, 0, *a, *b), crate::beacon::GRILLE);
        if *side != 0 || far % 2 == 1 {
            v.set(face + across(out, 1, *a, *b), crate::beacon::GRILLE);
        }
    }
    let (.., a, b) = all[7];
    Some((face, (face + across(out, 0, a, b), crate::beacon::GRILLE)))
}
/// Half the width of a loading port.
const PORT: i32 = 5;
/// Draws the hatch that a weapon on the skin at `at` is loaded through, on the
/// inside of the same wall. None if there is no clear patch of wall.
fn port(
    v: &mut Volume,
    at: IVec3,
    out: IVec3,
    places: &[(Slot, Option<usize>)],
) -> Option<(IVec3, IVec3)> {
    let mut spots: Vec<(i32, i32)> = (-3..=3)
        .flat_map(|a| (-3..=3).map(move |b| (a * 6, b * 6)))
        .collect();
    // As near to straight behind the weapon as there is room.
    spots.sort_by_key(|(a, b)| (a * a + b * b, *a, *b));
    // On a crowded wall anywhere that is left, with less room in front of it.
    let mut more: Vec<(i32, i32)> = (-12..=12).flat_map(|a| (-12..=12).map(move |b| (a * 2, b * 2))).collect();
    more.sort_by_key(|(a, b)| (a * a + b * b, *a, *b));
    let spots = spots.into_iter().map(|s| (s, 14)).chain(more.into_iter().map(|s| (s, 9)));
    let patch = || (-PORT..=PORT).flat_map(|a| (-PORT..=PORT).map(move |b| (a, b)));
    for ((x, y), free) in spots {
        // Inward from the skin to the first open cell.
        let c = at + across(out, 0, x, y);
        let deep = (1..16).find(|n| v.get(c - out * *n) == 0);
        let Some(deep) = deep.filter(|n| *n > 1) else {
            continue;
        };
        let face = c - out * deep;
        let clear = patch().all(|(a, b)| {
            let q = face + across(out, 0, a, b);
            v.get(q + out) != 0 && (0..free).all(|n| v.get(q - out * n) == 0)
        });
        let stored = places.iter().any(|(s, _)| {
            let half = crate::modules::slot_half(s.size) + PORT;
            let to = (s.pos.floor().as_ivec3() - face).abs();
            to.max_element() < half + 2
        });
        if !clear || stored {
            continue;
        }
        for (a, b) in patch() {
            let m = match (a.abs().max(b.abs()), a) {
                (PORT, _) => 5,
                (_, 0) => 11,
                _ => 4,
            };
            v.set(face + across(out, 0, a, b), m);
        }
        let side = across(out, 0, PORT, PORT).abs();
        return Some((face - side, face + side));
    }
    None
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
/// Copper and air for a door on an upper deck of a hall. Both go up the wall from the
/// lower deck, on either side of the doors, and over the ceiling to a door in that. A door
/// in the floor has copper already, and gets its air across the floor.
fn hall_ways(v: &mut Volume, own: &[IVec3], door: IVec3, d: IVec3) {
    let out = if d.y == 0 { d } else { IVec3::NEG_X };
    let mut wall = door;
    while own.contains(&(wall + out)) {
        wall += out;
    }
    let floor = own.iter().map(|t| t.y).min().unwrap_or(door.y);
    let side = sideways(out).abs() * 27;
    // How high they run above the middle of a tile, and where they go through a ceiling.
    for (side, low, riser) in [(side, -22, IVec3::new(20, 0, 20)), (-side, CEILING, DROP)] {
        if d.y < 0 && low < 0 {
            continue;
        }
        let foot = middle(wall.with_y(floor)) + IVec3::Y * low;
        let mut path = vec![foot, foot + out * 22, foot + out * 22 + side];
        let mut to = |p: IVec3| path.push(p);
        if d.y == 0 {
            let top = middle(wall) + IVec3::Y * low;
            to(top + out * 22 + side);
            to(top + out * 22);
            to(top + out * 31);
        } else {
            // Over the copper in the floor.
            let top = middle(door) + IVec3::Y * if d.y > 0 { 22 } else { -18 };
            to((middle(wall) + out * 22 + side).with_y(top.y));
            to((top + side).with_x(top.x + riser.x));
            to(top + riser);
            to((top + riser).with_y(middle(door).y + d.y * 32));
        }
        for w in path.windows(2) {
            if low == CEILING {
                pipe(v, w[0], w[1]);
                continue;
            }
            let (lo, hi) = (w[0].min(w[1]), w[0].max(w[1]));
            for p in crate::ship::cells((lo - 1, hi + 1)) {
                let core = p.cmpge(lo).all() && p.cmple(hi).all();
                if core || v.get(p) != 13 {
                    v.set(p, if core { 13 } else { 9 });
                }
            }
        }
    }
}
/// Wiring under the floor of a hangar, and up the walls to its doors.
fn bay_copper(v: &mut Volume, own: &[IVec3], ways: impl Iterator<Item = (IVec3, IVec3)>, floor: IVec3) {
    let mut run = |a: IVec3, b: IVec3| {
        let (lo, hi) = (a.min(b), a.max(b));
        v.rect((lo - 1).into(), (hi + 1).into(), 9);
        v.rect(lo.into(), hi.into(), 13);
    };
    // Along its own floor, whichever way that faces, and never across its mouth.
    let low = floor * 22;
    let on_floor = |t: IVec3| !own.contains(&(t + floor));
    for &t in own.iter().filter(|t| on_floor(**t)) {
        for d in [IVec3::X, IVec3::Y, IVec3::Z] {
            if own.contains(&(t + d)) && on_floor(t + d) {
                run(middle(t) + low, middle(t + d) + low);
            }
        }
    }
    for (t, d) in ways {
        // Where the trunk goes through a door is the same for every room.
        let exit = if d.y != 0 { IVec3::new(20, 0, 20) } else { IVec3::NEG_Y * 22 };
        let mut under = t;
        while own.contains(&(under + floor)) {
            under += floor;
        }
        // Over to the wall with the door, along the edge of that, and then across it.
        let foot = middle(under) + low;
        let end = middle(t) + d * 22 + exit;
        // From above it goes down beside the door, not across it.
        let side = if floor.y > 0 && d.y == 0 { sideways(d) * -20 } else { IVec3::ZERO };
        let edge = foot + d * 22;
        let across = floor.abs() * (end - edge);
        run(foot, edge);
        run(edge, edge + side);
        let edge = edge + side;
        let mut at = edge;
        for axis in [IVec3::X, IVec3::Y, IVec3::Z] {
            let step = axis * (end + side - across - edge);
            run(at, at + step);
            at += step;
        }
        // What is left leads to the way out, at the foot of the door.
        run(at, at + across);
        run(at + across, end);
        run(end, end + d * 9);
    }
}
/// Height of the air pipes above the middle of a tile, half sunk into the ceiling
/// so that they clear the top shelves.
const CEILING: i32 = 23;
/// The cell every branch of a tile's air pipe passes through.
fn pipe_hub(tile: IVec3, looped: bool) -> IVec3 {
    middle(tile) + IVec3::new(if looped { -20 } else { 0 }, CEILING, 0)
}
/// Where pipes pass between decks, beside the copper and across from its riser.
const DROP: IVec3 = IVec3::new(-23, 0, -20);
fn pipe(v: &mut Volume, a: IVec3, b: IVec3) {
    let along = normal_axis(if a == b { IVec3::X } else { b - a });
    for p in crate::ship::cells((a.min(b) - 1, a.max(b) + 1)) {
        let band = p[along].rem_euclid(16) < 2;
        v.set(p, if band { BAND } else { PIPE });
    }
}
/// Air pipes of one tile. They hang from the ceiling of the ship, whichever way
/// the part is turned, so they always meet at the doors.
fn pipes(v: &mut Volume, tile: IVec3, dirs: &[IVec3], tube: bool) {
    let c = middle(tile);
    let looped = dirs.iter().any(|d| d.y != 0);
    let mut run = |a: IVec3, b: IVec3| {
        if tube && !looped {
            // Open the lining below, so that it can be seen.
            let (lo, hi) = (a.min(b), a.max(b));
            v.rect(
                (c + lo - IVec3::new(1, 3, 1)).into(),
                (c + hi + IVec3::new(1, -2, 1)).into(),
                0,
            );
        }
        pipe(v, c + a, c + b);
    };
    let top = |x, z| IVec3::new(x, CEILING, z);
    if looped {
        // Around the hatch, with a step to get past the copper riser.
        let path = [
            (-20, -20),
            (20, -20),
            (20, 16),
            (16, 16),
            (16, 20),
            (-20, 20),
            (-20, -20),
        ];
        for w in path.windows(2) {
            run(top(w[0].0, w[0].1), top(w[1].0, w[1].1));
        }
        run(top(-20, -20), top(DROP.x, DROP.z));
    } else {
        run(top(0, 0), top(0, 0));
    }
    for d in dirs {
        if d.y != 0 {
            run(top(DROP.x, DROP.z), DROP.with_y(d.y * 32));
        } else {
            let start = if looped { *d * 20 } else { IVec3::ZERO };
            run(start + top(0, 0), *d * 31 + top(0, 0));
        }
    }
}
/// A grille under the air pipe of a tile, as near to its middle as there is room
/// for. The pipe goes on above it untouched. Returns the middle of the grille.
fn vent(v: &mut Volume, tile: IVec3, full: &[(IVec3, IVec3)]) -> Option<IVec3> {
    const HALF: i32 = 3;
    let c = middle(tile);
    let face = |at: IVec3| {
        (-HALF..=HALF).flat_map(move |a| (-HALF..=HALF).map(move |b| at + IVec3::new(a, 0, b)))
    };
    // Nothing may be stored in it, or stand close below.
    let clear = |v: &Volume, at: IVec3| {
        let free = |q: IVec3| {
            let mut all = full.iter();
            !all.any(|(a, b)| q.cmpge(*a).all() && q.cmple(*b).all())
        };
        face(at).all(|q| {
            (0..6).all(|n| v.get(q - IVec3::Y * n) == 0)
                && (q.y..c.y + CEILING - 1).all(|y| free(q.with_y(y)))
        })
    };
    let piped = |v: &Volume, at: IVec3| {
        let up = at.with_y(c.y + CEILING);
        let mut all = crate::ship::cells((up - 1, up + 1));
        all.all(|q| matches!(v.get(q), PIPE | BAND))
    };
    // Right under the pipe, or as far down as it takes to get clear of a lining or
    // a corner that the pipe runs behind.
    let spots: Vec<IVec3> = near(0)
        .into_iter()
        .filter(|(a, b)| a.abs().max(b.abs()) <= 20)
        .map(|(a, b)| c + IVec3::new(a, 0, b))
        .filter(|p| piped(v, *p))
        .collect();
    let at = (12..CEILING - 1)
        .rev()
        .flat_map(|y| spots.iter().map(move |p| *p + IVec3::Y * y))
        .find(|p| clear(v, *p))?;
    // Its housing fills the gap up to the pipe.
    for y in at.y + 1..c.y + CEILING - 1 {
        for q in face(at.with_y(y)) {
            if v.get(q) == 0 {
                v.set(q, 1);
            }
        }
    }
    for q in face(at) {
        let d = (q - at).abs();
        let rim = d.x.max(d.z) == HALF;
        v.set(
            q,
            if rim {
                1
            } else if d.z % 2 == 0 {
                4
            } else {
                2
            },
        );
    }
    Some(at)
}
/// Pipes of a hangar only join what needs them: its doors and the oxygen station.
/// They run down the walls beside those, and around the edge of the ceiling where
/// walls differ, clear of whatever hangs from the middle. `aft` is the way its back
/// wall faces.
fn bay_pipes(
    v: &mut Volume,
    own: &[IVec3],
    ways: impl Iterator<Item = (IVec3, IVec3)>,
    mount: &mut Mount,
    aft: IVec3,
) {
    let (lo, hi) = span(own);
    let a = middle(lo.with_y(hi.y)) + IVec3::new(-22, CEILING, -22);
    let b = middle(hi) + IVec3::new(22, CEILING, 22);
    // Where each of them meets the edge of the ceiling.
    let mut ends = Vec::new();
    for (t, d) in ways {
        let door = middle(t) + IVec3::Y * CEILING;
        let mouth = if d.y != 0 {
            let end = middle(t) + DROP + IVec3::Y * d.y * 32;
            let top = end.with_y(a.y);
            pipe(v, end, top);
            pipe(v, top, top.with_x(a.x));
            ends.push(top.with_x(a.x));
            end - IVec3::Y * d.y * 3
        } else {
            let foot = door + d * 22 + sideways(d) * 24;
            pipe(v, door + d * 31, door + d * 22);
            pipe(v, door + d * 22, foot);
            pipe(v, foot, foot.with_y(a.y));
            ends.push(foot.with_y(a.y));
            door + d * 28
        };
        mount.air = (mouth - 1, mouth + 1);
    }
    if let Some((p, q)) = mount.oxygen {
        let c = (p + q) / 2;
        let t = c.div_euclid(IVec3::splat(TILE));
        // Out of its side and up the wall, or straight up if it lies on its back.
        let (start, foot) = if aft.y == 0 {
            // Away from the doors, whichever side of them it is on.
            let s = sideways(aft);
            let s = if (c - middle(t)).dot(s) < 0 { -s } else { s };
            let wall = c * (IVec3::ONE - aft.abs()) + (middle(t) + aft * 22) * aft.abs();
            let start = wall + s * ((q - p).dot(s).abs() / 2 + 2);
            let foot = wall * (IVec3::ONE - s) + (middle(t) + s * 24) * s;
            (start, foot)
        } else {
            let start = c.with_y(q.y + 2).min(c.with_y(a.y));
            (start, start)
        };
        pipe(v, start, foot);
        let top = foot.with_y(a.y);
        pipe(v, foot, top);
        let edge = if aft.y == 0 { top } else { top.with_x(a.x) };
        pipe(v, top, edge);
        ends.push(edge);
        mount.hose = Some((start - 1, start + 1));
    }
    // Around the edge from one to the next, leaving out the longest stretch.
    let (w, d) = (b.x - a.x, b.z - a.z);
    let along = |p: IVec3| match p - a {
        q if q.z == 0 => q.x,
        q if q.x == w => w + q.z,
        q if q.z == d => 2 * w + d - q.x,
        q => 2 * (w + d) - q.z,
    };
    let spot = |s: i32| {
        a + match s.rem_euclid(2 * (w + d)) {
            s if s <= w => IVec3::new(s, 0, 0),
            s if s <= w + d => IVec3::new(w, 0, s - w),
            s if s <= 2 * w + d => IVec3::new(2 * w + d - s, 0, d),
            s => IVec3::new(0, 0, 2 * (w + d) - s),
        }
    };
    let mut at: Vec<i32> = ends.into_iter().map(along).collect();
    at.sort_unstable();
    at.dedup();
    let next = |k: usize| at.get(k + 1).copied().unwrap_or(at[0] + 2 * (w + d));
    let Some(gap) = (0..at.len()).max_by_key(|k| next(*k) - at[*k]) else {
        return;
    };
    for k in (0..at.len()).filter(|k| *k != gap) {
        let mut stops = vec![at[k], next(k)];
        let corners = [w, w + d, 2 * w + d];
        stops.extend(corners.into_iter().filter(|c| (at[k]..next(k)).contains(c)));
        stops.sort_unstable();
        for w in stops.windows(2) {
            pipe(v, spot(w[0]), spot(w[1]));
        }
    }
}
/// Along a wall that faces `d`, level with the deck.
fn sideways(d: IVec3) -> IVec3 {
    IVec3::new(d.z.abs(), 0, d.x.abs())
}
/// Smallest and largest tile of a part.
fn span(own: &[IVec3]) -> (IVec3, IVec3) {
    own.iter()
        .fold((own[0], own[0]), |(a, b), t| (a.min(*t), b.max(*t)))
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
        Shape::Hangar => hangar(p, module.size),
        Shape::None | Shape::Works => {}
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
        for y in -30i32..=far.y + 30 {
            for x in -30..=far.x + 30 {
                // Distance outside each pair of faces. Negative is inside.
                let e = IVec3::new(
                    (-28 - x).max(x - 28 - far.x),
                    (-28 - y).max(y - 28 - far.y),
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
                // One skin has no bands to break it up.
                let banded = crate::dress::look() != crate::dress::Look::Main;
                let band = banded && (24..=26).contains(&lz.abs()) && e.z < -1;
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
                } else if local(y) == 13 {
                    7
                } else if local(y) == -14 || (lx + lz) % 16 == 0 {
                    2
                } else {
                    1
                };
                p.dot(x, y, z, m);
            }
        }
    }
}
/// A window of flat panes in a steel frame, in the wall that `at` leads to: along the wall,
/// up it, and in from the outside. `half` is half its size from the middle.
fn sash(p: &mut Pen, half: [i32; 2], at: impl Fn(i32, i32, i32) -> [i32; 3]) {
    let [w, h] = half;
    for (a, b) in (-w..=w).flat_map(|a| (-h..=h).map(move |b| (a, b))) {
        let edge = (w - a.abs()).min(h - b.abs());
        let post = (a + w) % 17 < 2;
        let bar = (b + h) % 14 == 0;
        for k in 0..9 {
            let m = match k {
                // The frame is bolted on, inside and out.
                _ if edge < 3 => if edge == 1 && (a + b) % 6 == 0 { 2 } else { 3 },
                8 => continue,
                1..=5 if post => 3,
                2..=4 if bar => 3,
                3 => 10,
                _ => 0,
            };
            let [x, y, z] = at(a, b, k);
            p.dot(x, y, z, m);
        }
    }
}
/// The concourse: a market hall of steel frames, with doors to the units on both sides on
/// every deck, panels of ribbed sheet in between, and pipes and cable trays along the decks.
/// It has no up, so there is light on every side.
fn hall(p: &mut Pen, module: Module) {
    let n = module.size;
    let far = (n - 1) * TILE;
    // The inner sides of the walls.
    let (x1, y1, z1) = (far.x + 23, far.y + 23, far.z + 23);
    let port = |t: IVec3, d: IVec3| module.ports.iter().any(|q| (q.tile, q.dir) == (t, d));
    for (y, z) in (0..n.y).flat_map(|y| (0..n.z).map(move |z| (y, z))) {
        for (s, x) in [(-1, 0), (1, n.x - 1)] {
            let (cy, cz) = (y * TILE, z * TILE);
            // Away from the wall into the hall.
            let at = |k: i32, b: i32, a: i32| [if s < 0 { k - 23 } else { x1 - k }, cy + b, cz + a];
            if port(IVec3::new(x, y, z), IVec3::X * s) {
                // A front of plate around the door, with a light over and under it.
                for (a, b) in (-26i32..=26).flat_map(|a| (-27i32..=27).map(move |b| (a, b))) {
                    let edge = a.abs().max(b.abs());
                    if edge < 24 {
                        continue;
                    }
                    let lamp = b.abs() == 25 && a.abs() < 17;
                    let [x, y, z] = at(0, b, a);
                    p.dot(x, y, z, if lamp { 6 } else if edge == 24 { 96 } else { 95 });
                    if !lamp && edge > 24 {
                        let [x, y, z] = at(1, b, a);
                        p.dot(x, y, z, 95);
                    }
                }
            } else if y == 0 || s < 0 {
                // Ribs, like those of a container.
                for a in (-26..=26).filter(|a: &i32| a.rem_euclid(6) < 3) {
                    let [x, _, z] = at(0, 0, a);
                    let (lo, hi) = (if y == 0 { -22 } else { cy - 32 }, y1.min(cy + 31));
                    p.rect([x, lo, z], [x, hi, z], 95);
                }
            }
        }
    }
    // Portal frames where the units meet, with gussets in the corners.
    for z in (0..n.z - 1).map(|z| z * TILE + 32) {
        for (x, y) in (-23..=x1).flat_map(|x| (-23..=y1).map(move |y| (x, y))) {
            let (a, b) = ((x + 23).min(x1 - x), (y + 23).min(y1 - y));
            let deep = a.min(b).min((a + b - 20).max(0));
            if deep > 7 {
                continue;
            }
            for d in -4i32..=4 {
                // The section of a beam: a web, and a flange on the inside.
                if d.abs() > 1 && deep != 7 && deep != 0 {
                    continue;
                }
                p.dot(x, y, z + d, match deep {
                    7 if d.abs() == 4 => 96,
                    7 if d == 0 && (x + y) % 32 > 8 => 6,
                    _ => 3,
                });
            }
        }
        // Holes to save weight, and to clip things to.
        for y in (0..=y1).step_by(16) {
            for x in [-20, x1 - 3] {
                p.rect([x, y, z - 1], [x + 3, y + 5, z + 1], 0);
            }
        }
    }
    // Along the edges of the decks: trays of cables and pipes, and a beam to hold on to.
    for y in (0..n.y - 1).map(|y| y * TILE + 32) {
        for (s, x) in [(1, -23), (-1, x1)] {
            p.rect([x, y - 3, -23], [x + s, y + 3, z1], 3);
            for (b, m) in [(-3, 88), (-1, 30), (1, 31), (3, 5)] {
                p.rect([x + s * 2, y + b, -23], [x + s * 3, y + b, z1], m);
            }
            for z in (-16..z1).step_by(16) {
                p.rect([x, y - 4, z], [x + s * 4, y + 4, z + 1], 95);
            }
            p.rect([x + s * 8, y - 1, -23], [x + s * 9, y, z1], 96);
            for z in (0..z1).step_by(32) {
                p.rect([x, y - 1, z], [x + s * 8, y, z + 1], 3);
            }
        }
    }
    // Ducts along the corners, square like everything else.
    for (x, y) in [(-22, -22), (x1 - 13, -22), (-22, y1 - 13), (x1 - 13, y1 - 13)] {
        let up = y < 0;
        for z in -23..=z1 {
            let seam = (z + 23) % 24 < 2;
            let slot = (z + 23) % 24 > 15 && (z + 23) % 2 == 0;
            // Only the two sides that are seen.
            for k in 0..=12 {
                let (top, side) = (if up { y + 12 } else { y }, if x < 0 { x + 12 } else { x });
                p.dot(x + k, top, z, if seam { 3 } else { 89 });
                p.dot(side, y + k, z, if seam { 3 } else if slot && (3..10).contains(&k) { 4 } else { 89 });
            }
        }
    }
    // Glass at the end over the way to the ship, high up on starboard, and at the aft end
    // of the ceiling: wherever no unit is.
    for (x, y) in (0..n.x).flat_map(|x| (1..n.y).map(move |y| (x, y))) {
        if !port(IVec3::new(x, y, 0), IVec3::NEG_Z) {
            sash(p, [23, 22], |a, b, k| [x * TILE + a, y * TILE + b, k - 31]);
        }
    }
    for (y, z) in (1..n.y).flat_map(|y| (0..n.z).map(move |z| (y, z))) {
        if !port(IVec3::new(n.x - 1, y, z), IVec3::X) {
            sash(p, [23, 22], |a, b, k| [far.x + 31 - k, y * TILE + b, z * TILE + a]);
        }
    }
    for x in 0..n.x {
        if !port(IVec3::new(x, n.y - 1, n.z - 1), IVec3::Y) {
            sash(p, [23, 22], |a, b, k| [x * TILE + a, far.y + 31 - k, far.z + b]);
        }
    }
    // Stubs that carry the lines through the middle.
    for z in (0..n.z - 1).map(|z| z * TILE + 32) {
        for (x, y) in [(30, 32), (97, 32), (30, 96), (97, 96)] {
            let out = if x < 64 { -16..=x } else { x..=x1 - 7 };
            for x in out {
                p.rect([x, y, z], [x, y + 1, z + 1], 3);
            }
        }
    }
}
/// A unit that nobody has moved into: studs, capped pipes, and cables that end in the air.
/// The middle stays free in all of them. `busy` ones have work going on, and `full` ones
/// have cages with freight along the walls.
fn unit(p: &mut Pen, module: Module, busy: bool, full: bool) {
    let n = module.size;
    let far = (n - 1) * TILE;
    let hi = far + 23;
    let door = |t: IVec3, d: IVec3| module.ports.iter().any(|q| (q.tile, q.dir) == (t, d));
    let blind = |z: i32, s: i32| !door(IVec3::new(if s < 0 { 0 } else { n.x - 1 }, 0, z), IVec3::X * s);
    for (z, s) in (0..n.z).flat_map(|z| [(z, -1), (z, 1)]).filter(|(z, s)| blind(*z, *s)) {
        let c = z * TILE;
        let at = |k: i32| if s < 0 { k - 23 } else { hi.x - k };
        let mut wall = |k0: i32, k1: i32, y0: i32, y1: i32, z0: i32, z1: i32, m: u8| {
            let (a, b) = (at(k0), at(k1));
            p.rect([a.min(b), y0, c + z0], [a.max(b), y1, c + z1], m);
        };
        if full {
            // A cage from end to end, with boxes strapped in it.
            for y in [-20, 0, 20] {
                wall(12, 13, y, y, -22, 22, 96);
            }
            for (k, a) in [-22, -8, 7, 22].into_iter().enumerate() {
                wall(0, 13, -20, -20, a, a, 3);
                wall(0, 13, 20, 20, a, a, 3);
                wall(13, 13, -20, 20, a, a, 3);
                if k < 3 {
                    for (j, y) in [-18, 2].into_iter().enumerate() {
                        let pick = (k * 2 + j * 3 + z as usize + (s + 1) as usize) % 6;
                        if pick != 5 {
                            wall(0, 10, y, y + 15, a + 2, a + 12, [89, 95, 88, 94, 5][pick]);
                            wall(11, 11, y + 7, y + 8, a + 2, a + 12, 4);
                        }
                    }
                }
            }
            continue;
        }
        for a in [-20, -7, 6, 19] {
            wall(0, 2, -23, 23, a, a + 1, 3);
        }
        wall(0, 1, -10, -9, -22, 22, 30);
        wall(0, 1, 9, 10, -22, 22, 88);
        // A junction box with its lid off.
        wall(0, 3, -4, 5, -5, 4, 95);
        wall(3, 3, -2, 3, -3, 2, 4);
        for (k, m) in [(0, 5), (1, 11), (2, 9)] {
            wall(3 + k, 3 + k, -2 + 2 * k, -2 + 2 * k, -3, 3 + 2 * k, m);
        }
        if busy {
            // Half of it is lined already, and a frame stands off the wall for the rest.
            wall(2, 3, -21, 21, -21, -8, 89);
            wall(2, 3, -21, 21, -6, -5, 5);
            for (y, a) in [(-18, 6), (-18, 21), (18, 6), (18, 21)] {
                wall(0, 11, y, y, a, a, 96);
            }
            for y in [-18, 18] {
                wall(11, 11, y, y, 6, 21, 96);
            }
            for a in [6, 21] {
                wall(11, 11, -18, 18, a, a, 96);
            }
        }
    }
    // Tape where a counter would go, and a lamp that somebody left on.
    for t in crate::ship::cells((IVec3::ZERO, IVec3::new(n.x - 1, 0, n.z - 1))) {
        let c = t * TILE;
        for k in -12i32..=12 {
            if (k + 12) % 6 < 4 {
                for s in [-12, 12] {
                    p.dot(c.x + k, -24, c.z + s, 5);
                    p.dot(c.x + s, -24, c.z + k, 5);
                }
            }
        }
    }
}
/// A tank six metres across in a cradle, two tiles each way.
fn sphere(p: &mut Pen) {
    let mid = 32;
    for d in crate::ship::cells((IVec3::splat(-58), IVec3::splat(58))) {
        let r = d.as_vec3().length();
        let belt = d.y.abs() <= 5 && r >= 54.;
        if !(51. ..if belt { 57.5 } else { 55. }).contains(&r) {
            continue;
        }
        let m = match () {
            _ if belt && d.y.abs() >= 4 => 5,
            _ if belt => 3,
            _ if d.y.abs() == 30 || d.x == 0 || d.z == 0 => 2,
            _ if d.y > 40 => 5,
            _ => 1,
        };
        p.dot(mid + d.x, mid + d.y, mid + d.z, m);
    }
    // Legs around it, down to whatever is below.
    for (a, b) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let (x, z) = (mid + a * 40, mid + b * 40);
        p.rect([x - 3, -32, z - 3], [x + 3, mid + 4, z + 3], 3);
        p.rect([x - 5, -32, z - 5], [x + 5, -29, z + 5], 4);
    }
    // Pipes to the hall, and a neck for what stands on top.
    p.rect([-9, -9, -32], [9, 9, 4], 3);
    p.rect([-6, 10, -30], [6, 13, 4], 24);
    p.rect([-12, 66, -12], [12, 96, 12], 3);
    p.rect([-14, 92, -14], [14, 96, 14], 4);
}
/// Panels six tiles wide and three high, on both sides of a mast.
fn array(p: &mut Pen) {
    let (long, high) = (5 * TILE + 28, 2 * TILE + 28);
    let mast = 3 * TILE;
    p.rect([mast - 12, -32, -12], [mast + 12, -8, 12], 3);
    p.rect([mast - 15, -12, -15], [mast + 15, -4, 15], 5);
    p.rect([mast - 4, -4, -4], [mast + 4, high, 4], 2);
    for k in 0..3 {
        let y = k * TILE;
        p.rect([-28, y - 2, -4], [long, y + 2, -1], 2);
        p.rect([mast - 9, y - 7, -7], [mast + 9, y + 7, 7], 3);
    }
    for x in -28..=long {
        // Room for the mast between the two wings.
        if (x - mast).abs() < 14 {
            continue;
        }
        for y in -22..=high {
            let (a, b) = ((x + 28).rem_euclid(29), (y + 22).rem_euclid(25));
            let frame = a < 2 || b < 2 || y == high || x == long || (x - mast).abs() < 16;
            for z in 0..2 {
                p.dot(x, y, z, if frame { 2 } else { 25 });
            }
        }
    }
}
/// Five metres across, turned up and away from the station.
fn dish(p: &mut Pen) {
    let (foot, way) = (Vec3::new(20., 6., 26.), Vec3::new(0.25, 0.8, 0.55).normalize());
    p.rect([-12, -32, -12], [12, -24, 12], 4);
    p.rect([-7, -24, -7], [7, -12, 7], 3);
    for c in crate::ship::cells((IVec3::splat(-31), IVec3::splat(95))) {
        let q = c.as_vec3() - foot;
        let up = q.dot(way);
        let side = (q - way * up).length();
        let bowl = side * side / 95.;
        // An arm from the foot, the bowl with its rim, and the horn over it.
        let arm = {
            let from = Vec3::new(0., -16., 0.);
            let to = foot - from;
            let t = ((c.as_vec3() - from).dot(to) / to.length_squared()).clamp(0., 1.);
            (c.as_vec3() - from - to * t).length() < 5.
        };
        let m = match () {
            _ if side <= 50. && (up - bowl).abs() <= 1.3 => {
                if side > 47. { 5 } else if side as i32 % 16 == 0 { 2 } else { 1 }
            }
            _ if side < 1.6 && (0. ..44.).contains(&up) => 2,
            _ if side < 5. && (40. ..48.).contains(&up) => 5,
            _ if arm && up < bowl => 3,
            _ => continue,
        };
        p.dot(c.x, c.y, c.z, m);
    }
}
/// A thin ribbed bay covering `n` tiles, with no wall in front.
fn hangar(p: &mut Pen, n: IVec3) {
    let far = (n - 1) * TILE;
    let local = |q: i32| (q + 32).rem_euclid(TILE) - 32;
    for z in -30..=far.z + 28 {
        for y in -28..=far.y + 28 {
            for x in -28..=far.x + 28 {
                let e = IVec3::new(
                    (-28 - x).max(x - 28 - far.x),
                    (-28 - y).max(y - 28 - far.y),
                    z - 28 - far.z,
                );
                let f = e
                    .max_element()
                    .max((e.x + e.y + 8) * 7 / 10)
                    .max((e.y + e.z + 8) * 7 / 10)
                    .max((e.x + e.z + 8) * 7 / 10);
                if !(-4..=0).contains(&f) {
                    continue;
                }
                let (lx, ly, lz) = (local(x), local(y), local(z));
                let lip = z < -24;
                let rib = |a: i32| (a.abs() - 16).abs() < 2;
                // Every wall has ribs both ways across it.
                let ribs = [(e.x, ly, lz), (e.y, lx, lz), (e.z, lx, ly)]
                    .iter()
                    .any(|w| w.0 >= -4 && (rib(w.1) || rib(w.2)));
                let floor = -28 - y;
                let m = if lip {
                    if (x + y).rem_euclid(12) < 6 {
                        5
                    } else {
                        4
                    }
                } else if floor == -4 {
                    // The magnets, set in a plain deck.
                    match (lx.abs(), lz.abs()) {
                        (8..=12, 6..=14) | (24..=28, 6..=14) => 9,
                        (7..=13, 5..=15) | (23..=29, 5..=15) => 4,
                        _ if lx.abs() == 31 || lz.abs() == 31 => 3,
                        _ => 2,
                    }
                } else if f > -2 {
                    if ribs {
                        2
                    } else {
                        1
                    }
                } else if ribs && f > -4 {
                    3
                } else {
                    continue;
                };
                p.dot(x, y, z, m);
            }
        }
    }
    // Light strips along the walls, where the lamps are.
    for y in 0..n.y {
        let y = y * TILE + 11;
        for (x, d) in [(-24, 1), (far.x + 24, -1)] {
            p.rect([x, y - 2, -18], [x + d, y + 2, far.z + 18], 4);
            p.rect([x + 2 * d, y - 1, -16], [x + 2 * d, y + 1, far.z + 16], 6);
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
/// Fills the gap between the foot of equipment and a hull that is not flat under it.
/// `mid` is the middle of its tile and `cell` where it stands from there.
fn stand(v: &mut Volume, foot: (IVec3, IVec3), mid: IVec3, g: &crate::parts::Gear, cell: IVec3, truss: bool) {
    /// As far down as there is a hull to look for.
    const DEEP: i32 = 9;
    let k = normal_axis(g.dir);
    if truss && (g.slot > 0 || cell[k].abs() > Shape::Truss.surface() + 1) {
        // A frame has no skin, so it gets a plate to stand on.
        for (a, b) in (-19..=19).flat_map(|a| (-19..=19).map(move |b| (a, b))) {
            let p = mid + across(g.dir, cell[k].abs() - 1, a, b);
            if v.get(p) == 0 {
                v.set(p, 3);
            }
        }
        return;
    }
    let (mut a, mut b) = foot;
    a[k] = mid[k] + cell[k];
    b[k] = a[k];
    for p in crate::ship::cells((a, b)) {
        if v.get(p) == 0 {
            continue;
        }
        let gap = (1..=DEEP).take_while(|n| v.get(p - g.dir * *n) == 0).count() as i32;
        if gap < DEEP {
            (1..=gap).for_each(|n| v.set(p - g.dir * n, 3));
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
        wide: 32.,
        tall: 24.,
    })
}
/// Columns and rows of the small screens on arms.
const ARM: [i32; 2] = [16, 8];
/// One of those, with its back to `z` and its lower left corner at `x` and `y` as seen
/// from the front. It faces away from the wall, or toward it.
fn arm_display(p: &mut Pen, [x, y, z]: [i32; 3], away: bool) -> Option<Panel> {
    let (w, h) = (ARM[0], ARM[1]);
    let out = if away { 1 } else { -1 };
    let left = if away { x } else { x - w + 1 };
    p.rect([left - 1, y - 1, z], [left + w, y + h, z], 4);
    // The joint behind it.
    p.rect([left + w / 2 - 2, y + 2, z - out], [left + w / 2 + 1, y + 5, z - out], 3);
    p.rect([left, y, z + out], [left + w - 1, y + h - 1, z + out], 27);
    let at = [if away { x } else { x + 1 } as f32, (y + h) as f32, if away { z + 2 } else { z - 1 } as f32];
    let across = if away { Vec3::X } else { Vec3::NEG_X };
    display(p, 27, at, across).map(|q| Panel { wide: w as f32, tall: h as f32, ..q })
}
/// Hand controllers on arms that come out of the desk toward a seat with its eyes at
/// `eye`, just below the view of the screen and where hands get to them. `desk` is the
/// top of the desk and how far back it goes.
fn controllers(p: &mut Pen, x: [Option<i32>; 2], [desk, back]: [i32; 2], eye: f32) -> [Option<Plate>; 2] {
    let z = (eye - 8.).floor() as i32;
    x.map(|x| {
        let x = x?;
        p.rect([x - 1, desk, back - 2], [x + 1, -7, back], 3);
        p.rect([x - 1, -8, back], [x + 1, -7, z + 1], 3);
        let turn = |v: Vec3| p.basis.vector(v).normalize();
        let at = Vec3::new(x as f32 + 0.5, -6., z as f32 + 0.5);
        Some(Plate::new(p.point(at), turn(Vec3::Y), turn(Vec3::NEG_Z)))
    })
}
/// A suit on a rack that is bolted on at `root`, with its eyes over `at` and facing `out`.
fn hang(p: &Pen, root: [i32; 3], at: [f32; 2], out: Vec3) -> crate::locker::Rack {
    let turn = Quat::from_rotation_y((-out.x).atan2(-out.z));
    crate::locker::Rack {
        root: p.cell(root.into()),
        eye: p.point(Vec3::new(at[0], 3.6, at[1])),
        turn: (p.basis.quat() * turn).normalize(),
    }
}
/// A post in one corner of a room, with a suit that faces the middle.
fn corner_rack(p: &mut Pen, x: i32, z: i32) -> crate::locker::Rack {
    let mut rect = |a: [i32; 3], b: [i32; 3], m| {
        p.rect([a[0] * x, a[1], a[2] * z], [b[0] * x, b[1], b[2] * z], m);
    };
    rect([20, -13, 20], [23, 10, 23], 3);
    rect([19, -13, 23], [19, 10, 23], 1);
    rect([23, -13, 19], [23, 10, 19], 1);
    rect([12, 11, 12], [23, 11, 23], 1);
    rect([12, 11, 12], [12, 11, 23], 4);
    rect([12, 11, 12], [23, 11, 12], 4);
    rect([14, 11, 14], [19, 11, 19], 11);
    let at = [x as f32 * 16.2 + 0.5, z as f32 * 16.2 + 0.5];
    hang(p, [22 * x, 0, 22 * z], at, Vec3::new(-x as f32, 0., -z as f32))
}
/// A raised metal board for a column of switches, one cell thick, in a frame.
fn board(p: &mut Pen, lo: [i32; 3], hi: [i32; 3]) {
    p.rect(lo, hi, 2);
    let thin = (0..3).find(|k| lo[*k] == hi[*k]).unwrap_or(0);
    let inner = |a: [i32; 3], by: i32| std::array::from_fn(|k| if k == thin { a[k] } else { a[k] + by });
    p.rect(inner(lo, 1), inner(hi, -1), 3);
}
/// A switch on a wall, facing `out`.
fn plate(p: &Pen, at: [f32; 3], out: Vec3) -> Plate {
    let turn = |v: Vec3| p.basis.vector(v).normalize();
    Plate::new(p.point(at.into()), turn(out), turn(Vec3::Y))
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
        fixture(p, module, f, &mut m);
    }
    let has = |f: &str| module.fixtures.iter().any(|g| g == f);
    if has("bay lock") {
        // Clear of the riser in the far corner.
        m.switch = Some(plate(p, [20.5, 4.5, -19.5], Vec3::new(-1., 0., 1.)));
    }
    let spots: &[(i32, i32)] = if has("helm") {
        &[(19, 19)]
    } else if has("command deck") {
        &[(-19, 90)]
    } else if has("airlock") {
        &[(-19, 19)]
    } else if has("bay lock") {
        &[(-19, 19), (-19, -19)]
    } else if has("lockers") {
        &[(-19, -15), (-19, 0), (-19, 15)]
    } else {
        &[]
    };
    for (rack, &(x, z)) in m.racks.iter_mut().zip(spots) {
        *rack = Some(match z.abs() == 19 {
            true => corner_rack(p, x.signum(), z.signum()),
            false => {
                p.rect([-23, -13, z - 5], [-22, 10, z + 5], 3);
                for z in [z - 5, z + 5] {
                    p.rect([-23, -13, z], [-21, 10, z], 1);
                }
                p.rect([-23, 11, z - 5], [-10, 11, z + 5], 1);
                p.rect([-10, 11, z - 5], [-10, 11, z + 5], 4);
                p.rect([-19, 11, z - 3], [-13, 11, z + 3], 11);
                hang(p, [-23, 0, z], [-14.5, z as f32 + 0.5], Vec3::X)
            }
        });
    }
    if module
        .fixtures
        .iter()
        .any(|g| *g == "airlock" || *g == "cargo door")
    {
        // Across the corner by the inner hatch, clear of every doorway.
        m.switch = Some(plate(p, [20.5, 4.5, 20.5], Vec3::new(-1., 0., -1.)));
    }
    if let Some([x, z]) = module.pack {
        m.battery = pack(p, x, z);
    }
    m
}
fn fixture(p: &mut Pen, module: Module, name: &str, m: &mut Mount) {
    let turned = |p: &Pen, v: IVec3| p.basis.apply(v).abs().as_vec3();
    match name {
        "helm" | "railgun" | "tubes" => {
            let gun = name != "helm";
            // An armored front with a picture of the outside over a low console.
            let low = if name == "tubes" { -12 } else { -24 };
            m.plate = Some(front(p, &[(-19, 19)], [-8, 16], [-22, 22], low));
            p.rect([-19, -23, -23], [19, -10, -14], 3);
            p.rect([-20, -19, -14], [22, -8, -14], 4);
            let id = if gun { 18 } else { 15 };
            p.rect([-16, -18, -13], [15, -9, -13], id);
            m.panel = display(p, id, [-16., -8., -12.], Vec3::X);
            m.console = Some(p.cell(IVec3::new(0, -13, -18)));
            m.reach = turned(p, IVec3::new(24, 13, 14));
            let left = (!gun).then_some(-6);
            m.sticks = controllers(p, [left, Some(6)], [-9, -14], if gun { 0.5 } else { 4.5 });
            m.seat = p.point(Vec3::new(0.5, 2.5, if gun { 0.5 } else { 4.5 }));
            if name == "railgun" {
                // Barbette plates around the armor.
                for x in [-24, 23] {
                    p.rect([x, -20, -30], [x + 1, 20, -25], 5);
                }
            }
        }
        "command deck" => {
            // The captain sits to starboard of the forward hatch, facing a wall
            // of screens. There are no windows.
            const C: i32 = 54;
            m.monitors = Some(monitors(p, C, true));
            // The bunks are drawn in modules/systems.toml. The walls behind them count.
            m.beds = [(-25, -9), (73, 89)].map(|(a, b)| {
                let (a, b) = (p.cell(IVec3::new(a, -20, 99)), p.cell(IVec3::new(b, 22, 151)));
                Some((a.min(b), a.max(b)))
            });
            p.rect([C - 30, -23, -23], [C + 30, -13, -15], 3);
            p.rect([C - 30, -12, -23], [C + 30, -12, -16], 4);
            // Drawers below it. All that the captain has to know is on the large screen.
            p.rect([C - 20, -19, -14], [C + 20, -9, -14], 4);
            for k in 0..3 {
                let x = C - 19 + 13 * k;
                p.rect([x, -18, -13], [x + 11, -10, -13], 3);
                p.rect([x + 3, -12, -12], [x + 8, -12, -12], 4);
            }
            m.console = Some(p.cell(IVec3::new(C, -13, -18)));
            // Far enough back to take in the chair.
            m.reach = turned(p, IVec3::new(18, 22, 30));
            p.rect([C - 20, 15, -23], [C + 20, 19, -22], 3);
            let top = plate(p, [C as f32 + 0.5, 18.7, -21.], Vec3::Z);
            m.knobs = Some(Board { top, wide: 39., tall: 3., columns: 6 });
            // Below the screen, where the captain can see and reach them.
            m.sticks = controllers(p, [Some(C - 6), Some(C + 6)], [-9, -14], 2.5);
            m.seat = p.point(Vec3::new(C as f32 + 0.5, 2.5, 2.5));
            m.spawn = Some(p.point(Vec3::new(30.5, 2.5, 24.5)));
            // Captain's chair.
            p.rect([C - 2, -23, 0], [C + 2, -15, 5], 4);
            p.rect([C - 7, -14, -4], [C + 7, -13, 9], 3);
            p.rect([C - 6, -12, -3], [C + 6, -12, 8], 5);
            p.rect([C - 7, -12, 9], [C + 7, 3, 11], 3);
            p.rect([C - 5, -10, 8], [C + 5, 2, 8], 5);
            p.rect([C - 4, 4, 9], [C + 4, 7, 11], 4);
            for s in [-1, 1] {
                p.rect([C + s * 8, -14, 1], [C + s * 9, -8, 3], 4);
                p.rect([C + s * 8, -8, -3], [C + s * 10, -7, 8], 3);
            }
            // Navigator behind the captain, facing a radar on the starboard wall.
            p.rect([85, -13, 0], [89, 17, 39], 3);
            p.rect([83, -12, 2], [84, 15, 37], 4);
            p.rect([82, -10, 4], [82, 13, 35], 26);
            p.rect([75, -23, 0], [89, -15, 39], 3);
            p.rect([74, -14, 0], [84, -14, 39], 4);
            // A tray over the lap, with a keypad for the left hand and a trackball for
            // the right one. It stays below the view of the glass.
            p.rect([75, -13, 9], [80, -12, 32], 3);
            p.rect([71, -11, 8], [80, -11, 33], 3);
            p.rect([71, -12, 8], [72, -12, 33], 4);
            let turn = |v: Vec3| p.basis.vector(v).normalize();
            let lean = |x: f32, z: f32| {
                let (out, up) = (Vec3::new(-0.2, 0.98, 0.), Vec3::new(0.98, 0.2, 0.));
                Plate::new(p.point(Vec3::new(x, -9.3, z)), turn(out), turn(up))
            };
            let keys = lean(75.2, 14.5);
            let top = Plate { at: keys.at + keys.up * 3.6, ..keys };
            m.keypad = Some(Board { top, wide: 9.6, tall: 7.2, columns: 3 });
            m.ball = Some(lean(75.2, 26.5));
            p.rect([59, -23, 17], [63, -15, 22], 4);
            p.rect([54, -14, 13], [67, -13, 27], 3);
            p.rect([55, -12, 14], [66, -12, 26], 11);
            p.rect([51, -14, 13], [53, 3, 27], 3);
            p.rect([54, -10, 15], [54, 2, 25], 11);
            let ends = [Vec3::new(50., -24., 12.), Vec3::new(90., 18., 40.)].map(|q| p.point(q));
            m.nav = display(p, 26, [82., 14., 4.], Vec3::Z).map(|panel| Nav {
                panel,
                console: p.cell(IVec3::new(86, 0, 20)),
                seat: p.point(Vec3::new(62.5, 2.5, 20.5)),
                facing: (p.basis.quat() * Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2))
                    .normalize(),
                area: (ends[0].min(ends[1]), ends[0].max(ends[1])),
            });
        }
        "arm station" => {
            // One large screen over a desk with two hand controllers.
            m.monitors = Some(monitors(p, 0, false));
            p.rect([-19, -23, -23], [19, -13, -15], 3);
            p.rect([-19, -12, -23], [19, -12, -15], 4);
            p.rect([-10, -11, -18], [10, -11, -15], 11);
            m.console = Some(p.cell(IVec3::new(0, -13, -19)));
            m.reach = turned(p, IVec3::new(24, 32, 14));
            m.sticks = controllers(p, [Some(-6), Some(6)], [-11, -15], 2.5);
            m.seat = p.point(Vec3::new(0.5, 2.5, 2.5));
            p.rect([-2, -23, 4], [2, -15, 8], 4);
            p.rect([-7, -14, 0], [7, -13, 12], 3);
            p.rect([-6, -12, 1], [6, -12, 11], 5);
            p.rect([-7, -12, 12], [7, 3, 14], 3);
        }
        "weapons station" | "drone station" => {
            // The view of one gun, with those of all six around it. Drones are
            // flown from the same desk.
            m.monitors = Some(sights(p));
            p.rect([-19, -23, -23], [19, -13, -18], 3);
            p.rect([-19, -12, -23], [19, -12, -18], 4);
            p.rect([-5, -11, -20], [5, -11, -18], 11);
            m.console = Some(p.cell(IVec3::new(0, -13, -21)));
            m.reach = turned(p, IVec3::new(24, 32, 20));
            // Guns only turn.
            let left = (name == "drone station").then_some(-6);
            m.sticks = controllers(p, [left, Some(6)], [-11, -18], -6.5);
            m.seat = p.point(Vec3::new(0.5, 2.5, -6.5));
            p.rect([-2, -23, -2], [2, -15, 2], 4);
            p.rect([-7, -14, -5], [7, -13, 5], 3);
            p.rect([-6, -12, -4], [6, -12, 4], 5);
            p.rect([-7, -12, 5], [7, 3, 7], 3);
        }
        "viewing room" => {
            // Two rows, with the one behind higher up to see over the first.
            let rows = [(24, 0), (52, 9)];
            for (r, (z, up)) in rows.into_iter().enumerate() {
                for (k, x) in [12, 32, 52].into_iter().enumerate() {
                    p.rect([x - 2, -23, z - 2], [x + 2, up - 15, z + 2], 4);
                    p.rect([x - 7, up - 14, z - 5], [x + 7, up - 13, z + 8], 3);
                    p.rect([x - 6, up - 12, z - 4], [x + 6, up - 12, z + 4], 5);
                    p.rect([x - 7, up - 12, z + 6], [x + 7, up + 3, z + 8], 3);
                    p.rect([x - 5, up - 10, z + 6], [x + 5, up + 1, z + 6], 5);
                    let head = Vec3::new(x as f32 + 0.5, up as f32 + 2.5, z as f32 + 0.5);
                    m.seats[3 * r + k] = Some(p.point(head));
                }
            }
            // What feeds the screens, under the ones in front.
            p.rect([20, -23, -23], [44, -18, -18], 3);
            p.rect([22, -17, -22], [42, -17, -19], 4);
            p.rect([24, -20, -17], [40, -20, -17], 11);
            m.console = Some(p.cell(IVec3::new(32, -20, -21)));
        }
        "reactor" => {
            p.rect([-26, -15, -22], [-18, 15, 22], 3);
            p.rect([-17, -14, -22], [-17, 14, 22], 4);
            p.rect([-16, -12, -20], [-16, 11, 11], 16);
            m.panel = display(p, 16, [-15., 12., 12.], Vec3::NEG_Z);
            m.console = Some(p.cell(IVec3::new(-20, 0, 0)));
            m.reach = turned(p, IVec3::new(16, 16, 24));
            m.breaker = Some(plate(p, [-16., 0.5, 17.], Vec3::X));
            if crate::crt::on() {
                // A board of switches beside the screen, and the breaker under it.
                p.rect([-26, -22, -22], [-18, -16, 22], 3);
                p.rect([-17, -22, -22], [-17, -15, 22], 4);
                board(p, [-16, -12, 14], [-16, 13, 22]);
                m.board = Some(Board { top: plate(p, [-15., 13., 18.5], Vec3::X), wide: 7., tall: 24., columns: 1 });
                m.breaker = Some(plate(p, [-16., -17.5, 18.5], Vec3::X));
            }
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
        "large reactor" => {
            // An upright vessel where the four tiles meet. The crew can walk around
            // it, and the trunk runs under the walkway.
            const C: i32 = 32;
            for x in -17i32..=17 {
                for z in -17i32..=17 {
                    let r = x * x + z * z;
                    // Ribs between eight windows.
                    let (a, b) = (x.abs(), z.abs());
                    let window = a.min(b) <= 3 || (a - b).abs() <= 4;
                    for y in -23i32..=23 {
                        let h = y.abs();
                        let m = match r {
                            // The glowing core, held by a ring every so often.
                            0..=36 if h <= 13 => {
                                if r > 20 && (y + 13) % 9 == 4 {
                                    3
                                } else {
                                    11
                                }
                            }
                            37..=196 if h <= 11 && window => 10,
                            0..=196 if h == 13 => 9,
                            0..=196 => {
                                if h > 13 {
                                    3
                                } else {
                                    1
                                }
                            }
                            // Flanges at both ends.
                            197..=289 if h >= 19 => 4,
                            197..=256 if h == 18 => 5,
                            _ => continue,
                        };
                        p.dot(C + x, y, C + z, m);
                    }
                }
            }
            // The breaker panel, on a cabinet in front of it.
            p.rect([C - 20, -23, 13], [C + 20, -16, 18], 4);
            p.rect([C - 24, -15, 11], [C + 24, 15, 18], 3);
            p.rect([C - 23, -14, 10], [C + 23, 14, 10], 4);
            p.rect([C - 16, -12, 9], [C + 15, 11, 9], 16);
            m.panel = display(p, 16, [C as f32 + 16., 12., 9.], Vec3::NEG_X);
            m.console = Some(p.cell(IVec3::new(C, 0, 14)));
            m.reach = turned(p, IVec3::new(26, 18, 8));
            m.breaker = Some(plate(p, [C as f32 + 20.5, 0.5, 10.], Vec3::NEG_Z));
            if crate::crt::on() {
                // Switches on one side of the screen, and the breaker on the other.
                p.rect([C + 25, -15, 11], [C + 31, 15, 18], 3);
                p.rect([C + 24, -14, 10], [C + 30, 14, 10], 4);
                board(p, [C + 17, -13, 9], [C + 30, 13, 9]);
                m.board = Some(Board { top: plate(p, [C as f32 + 24., 13., 9.], Vec3::NEG_Z), wide: 12.4, tall: 25., columns: 2 });
                m.breaker = Some(plate(p, [C as f32 - 21., 0.5, 10.], Vec3::NEG_Z));
            }
            m.core = Some(p.cell(IVec3::new(C, 0, C)));
        }
        "scrubber" => {
            p.rect([-26, -15, -22], [-18, 15, 22], 3);
            p.rect([-17, -14, -22], [-17, 14, 22], 4);
            p.rect([-16, -12, -18], [-16, 11, 13], 27);
            m.panel = display(p, 27, [-15., 12., 14.], Vec3::NEG_Z);
            m.console = Some(p.cell(IVec3::new(-20, 0, 0)));
            m.reach = turned(p, IVec3::new(16, 16, 24));
        }
        "reactor unit" | "life unit" => {
            // A cabinet with a screen, over what it is there for.
            let (id, pump) = if name == "life unit" {
                (27, true)
            } else {
                (16, false)
            };
            p.rect([-18, -23, -23], [18, 23, -18], 3);
            p.rect([-18, -5, -17], [18, 22, -17], 4);
            p.rect([-16, -4, -16], [15, 19, -16], id);
            p.rect([-18, 23, -17], [18, 23, -17], 11);
            m.panel = display(p, id, [-16., 20., -15.], Vec3::X);
            m.console = Some(p.cell(IVec3::new(0, 8, -18)));
            m.reach = turned(p, IVec3::new(24, 24, 14));
            for x in -17i32..=17 {
                for (y, z) in (-4i32..=4).flat_map(|y| (-4i32..=4).map(move |z| (y, z))) {
                    let r = y * y + z * z;
                    if r > 18 {
                        continue;
                    }
                    let c = match (pump, x.abs()) {
                        // Oxygen bottles end to end.
                        (true, 5..=6) => 4,
                        (true, 9..=10) => 11,
                        (true, _) => 1,
                        // The vessel, with a flange at both ends.
                        (false, 15..) => 5,
                        (false, _) if x % 6 == 0 && r > 8 => 11,
                        _ => 3,
                    };
                    p.dot(x, y - if pump { 16 } else { 18 }, z - 18, c);
                }
            }
            if !pump {
                m.core = Some(p.cell(IVec3::new(1, -18, -18)));
                m.breaker = Some(plate(p, [13., -9.1, -17.], Vec3::Z));
                if crate::crt::on() {
                    // Switches in rows under the screen, next to the breaker.
                    p.rect([-18, -14, -17], [9, -6, -17], 3);
                    // Low enough for the frame of the screen not to hide the names.
                    let top = plate(p, [-4., -6., -16.], Vec3::Z);
                    m.board = Some(Board { top, wide: 27., tall: 7.8, columns: 5 });
                }
            }
        }
        "repair station" => {
            // A screen over three open bays, one for each bot.
            p.rect([-18, -23, -23], [18, 23, -21], 3);
            p.rect([-18, -7, -20], [18, 23, -18], 3);
            p.rect([-18, -5, -17], [18, 22, -17], 4);
            p.rect([-16, -4, -16], [15, 19, -16], 27);
            p.rect([-18, 23, -17], [18, 23, -17], 5);
            p.rect([-18, -7, -17], [18, -6, -13], 1);
            p.rect([-18, -23, -20], [18, -23, -13], 3);
            for x in [-18, -6, 6, 18] {
                p.rect([x, -22, -20], [x, -8, -13], 1);
                p.rect([x, -22, -13], [x, -8, -13], 5);
            }
            for x in [-12, 0, 12] {
                p.rect([x - 3, -8, -20], [x + 3, -8, -19], 11);
                p.rect([x - 1, -14, -20], [x + 1, -12, -20], 9);
            }
            m.panel = display(p, 27, [-16., 20., -15.], Vec3::X);
            m.console = Some(p.cell(IVec3::new(0, 8, -18)));
            m.reach = turned(p, IVec3::new(24, 24, 14));
            // The router that the bots listen to, with two antennas and its lamps.
            p.rect([7, 21, -16], [16, 23, -14], 1);
            p.rect([8, 22, -13], [15, 22, -13], 4);
            for x in [9, 11] {
                p.rect([x, 22, -13], [x, 22, -13], 9);
            }
            p.rect([13, 22, -13], [14, 22, -13], 11);
            for x in [8, 15] {
                p.rect([x, 23, -13], [x, 23, -8], 4);
                p.dot(x, 23, -7, 5);
            }
            let (a, b) = (p.cell(IVec3::new(7, 21, -16)), p.cell(IVec3::new(16, 23, -7)));
            m.router = Some((a.min(b), a.max(b)));
        }
        "medbay" => {
            // A white alcove with a lamp overhead, and cabinets on both sides.
            p.rect([-18, -23, -23], [18, 23, -22], 1);
            p.rect([-18, 18, -21], [18, 23, -14], 1);
            p.rect([-18, 18, -13], [18, 23, -13], 5);
            p.rect([-10, 17, -20], [10, 17, -15], 7);
            for (l, r) in [(-18, -15), (15, 18)] {
                p.rect([l, -23, -21], [r, 17, -17], 1);
                p.rect([l, -23, -16], [r, 17, -16], 2);
                for y in [-14, -4, 6] {
                    p.rect([l, y, -16], [r, y, -16], 4);
                }
            }
            p.rect([-14, -23, -21], [14, -20, -12], 3);
            p.rect([-14, -20, -12], [14, -20, -12], 5);
            // The rail that the arms hang from.
            p.rect([-14, 9, -21], [14, 13, -20], 4);
            p.rect([-14, 11, -19], [14, 11, -19], 2);
            // A cross, and the lamps that show that it has power.
            p.rect([-2, -13, -21], [2, 3, -21], 5);
            p.rect([-8, -7, -21], [8, -3, -21], 5);
            for x in [-12, 12] {
                p.rect([x, -16, -21], [x, 4, -21], 11);
            }
            m.console = Some(p.cell(IVec3::new(0, 10, -21)));
            m.surgeon = Some(plate(p, [0.5, 11.5, -18.], Vec3::Z));
        }
        "crafter arm" => {
            // From the top of the machine, over its rollers.
            p.rect([14, 18, -12], [17, 21, -12], 3);
            p.rect([15, 19, -11], [16, 20, -10], 5);
            p.rect([15, 13, -10], [16, 20, -10], 5);
            p.rect([10, 13, -10], [16, 14, -10], 5);
            m.display = arm_display(p, [2, 10, -8], true);
        }
        "bay crafter arm" => {
            // The one in a hangar is built in the other way up, with its rollers on top.
            let [x, y, z] = p.basis.0;
            let p = &mut Pen { v: &mut *p.v, at: p.at, basis: Basis([-x, -y, z]) };
            p.rect([-19, 18, -10], [-16, 21, -10], 3);
            p.rect([-18, 19, -9], [-17, 20, -9], 5);
            p.rect([-18, 11, -8], [-17, 20, -8], 5);
            p.rect([-18, 11, -8], [-10, 12, -8], 5);
            m.display = arm_display(p, [-19, 8, -7], true);
        }
        "refinery arm" => {
            // The screen is flat on its cabinet, and ice goes in over that.
            m.display = arm_display(p, [-17, -18, -11], true);
            let (a, b) = (p.cell(IVec3::new(-22, -7, -23)), p.cell(IVec3::new(5, 22, 0)));
            m.hopper = Some((a.min(b), a.max(b)));
        }
        "depot" => {
            // A screen over a chest of drawers.
            p.rect([-18, -23, -23], [18, 23, -21], 3);
            p.rect([-18, -7, -20], [18, 23, -18], 3);
            p.rect([-18, -5, -17], [18, 22, -17], 4);
            p.rect([-16, -4, -16], [15, 19, -16], 27);
            p.rect([-18, 23, -17], [18, 23, -17], 11);
            p.rect([-18, -7, -17], [18, -6, -13], 1);
            p.rect([-18, -23, -20], [18, -8, -14], 3);
            for x in [-17, -5, 7] {
                for y in [-22, -15] {
                    let front = if (x + y) % 2 == 0 { 2 } else { 1 };
                    p.rect([x, y, -13], [x + 10, y + 5, -13], front);
                    p.rect([x + 3, y + 3, -12], [x + 7, y + 3, -12], 5);
                }
            }
            m.panel = display(p, 27, [-16., 20., -15.], Vec3::X);
            m.console = Some(p.cell(IVec3::new(0, 8, -18)));
            m.reach = turned(p, IVec3::new(24, 24, 14));
        }
        "suit lockers" => {
            // Side by side, with room for both helmets.
            for (k, x) in [-9, 8].into_iter().enumerate() {
                let (l, r) = if k == 0 { (-17, -1) } else { (1, 17) };
                p.rect([l, -13, -23], [r, 10, -22], 3);
                p.rect([l, 11, -23], [r, 11, -16], 1);
                p.rect([l, 11, -16], [r, 11, -16], 4);
                m.racks[k] = Some(hang(p, [x, 0, -23], [x as f32 + 0.5, -13.5], Vec3::Z));
            }
            for x in [-17, 0, 17] {
                p.rect([x, -13, -23], [x, 10, -21], 1);
            }
        }
        "drive" => {
            p.rect([-23, -23, 15], [23, 20, 25], 3);
            p.rect([-20, -11, 14], [20, 12, 15], 4);
            // With room for a board of switches beside it.
            let aside = if crate::crt::on() { 5 } else { 0 };
            if aside > 0 {
                p.rect([-23, -11, 14], [23, 12, 15], 4);
                board(p, [14, -2, 13], [22, 11, 13]);
                m.board = Some(Board { top: plate(p, [18.5, 11., 13.], Vec3::NEG_Z), wide: 7., tall: 12., columns: 1 });
                // A vent below.
                board(p, [14, -9, 13], [22, -4, 13]);
                for x in (16..=20).step_by(2) {
                    p.rect([x, -8, 13], [x, -5, 13], 1);
                }
            }
            p.rect([-16 - aside, -9, 13], [15 - aside, 10, 13], 17);
            for k in -2..=2 {
                p.rect([k * 7 - 2, -20, 13], [k * 7 + 1, -14, 15], 9);
            }
            m.panel = display(p, 17, [(16 - aside) as f32, 11., 13.], Vec3::NEG_X);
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
        "concourse" => {
            // In from the aft end, looking down the hall.
            m.spawn = Some(p.point(Vec3::new(64.5, 2.5, 172.5)));
            hall(p, module);
        }
        "vacant" => unit(p, module, false, false),
        "fitting out" => unit(p, module, true, false),
        "bonded store" => unit(p, module, false, true),
        "guild office" => {
            // A bar of light along each edge of the ceiling and the floor, since both are walls.
            let far = (module.size.z - 1) * TILE + 20;
            for (x, y) in [(-20, 22), (20, 22), (-20, -23), (20, -23)] {
                p.rect([x - 1, y, -18], [x + 1, y, far], 7);
            }
        }
        "fuel sphere" => sphere(p),
        "solar array" => array(p),
        "comms dish" => dish(p),
        "contract board" => {
            // The whole wall is the board, over a counter.
            p.rect([-21, -12, -23], [21, 17, -23], 4);
            p.rect([-19, -11, -22], [18, 15, -22], 3);
            p.rect([-16, -10, -21], [15, 13, -21], 17);
            m.panel = display(p, 17, [-16., 14., -20.], Vec3::X);
            m.console = Some(p.cell(IVec3::new(0, 0, -23)));
            p.rect([-21, -23, -23], [21, -16, -17], 3);
            p.rect([-21, -15, -23], [21, -15, -16], 11);
        }
        "shop counter" => {
            // The price list, over a counter.
            p.rect([-21, -12, -23], [21, 17, -23], 4);
            p.rect([-19, -11, -22], [18, 15, -22], 3);
            p.rect([-16, -10, -21], [15, 13, -21], 26);
            m.panel = display(p, 26, [-16., 14., -20.], Vec3::X);
            m.console = Some(p.cell(IVec3::new(0, 0, -23)));
            p.rect([-21, -23, -23], [21, -16, -17], 3);
            p.rect([-21, -15, -23], [21, -15, -16], 5);
        }
        "shipyard desk" => {
            // A wide window on the berth, over a console.
            for x in -20..=20 {
                for y in -3..=19 {
                    let post = x == -7 || x == 7;
                    for z in -31..=-24 {
                        let m = if post {
                            4
                        } else {
                            [0, 10][(z == -27) as usize]
                        };
                        p.dot(x, y, z, m);
                    }
                }
            }
            p.rect([-22, -23, -23], [22, -10, -14], 3);
            p.rect([-20, -20, -13], [20, -7, -13], 4);
            p.rect([-16, -18, -12], [15, -9, -12], 15);
            p.rect([-22, -9, -23], [22, -9, -14], 11);
            m.panel = display(p, 15, [-16., -8., -11.], Vec3::X);
            m.console = Some(p.cell(IVec3::new(0, -13, -18)));
        }
        "compactor" => {
            // Its mouth is open to the front, and its screen hangs on an arm at one side.
            // Cubes come out over it.
            p.rect([18, 5, 5], [21, 8, 6], 3);
            p.rect([19, 6, 7], [20, 7, 8], 5);
            m.display = arm_display(p, [4, 0, 9], true);
            let (a, b) = (p.cell(IVec3::new(-22, -22, -23)), p.cell(IVec3::new(22, 8, 4)));
            m.hopper = Some((a.min(b), a.max(b)));
        }
        "oxygen station" => {
            // Under the door on the upper deck.
            let (x, z) = (TILE, (module.size.z - 1) * TILE);
            p.rect([x - 15, 27, z + 23], [x + 15, 36, z + 27], 1);
            p.rect([x - 15, 27, z + 23], [x + 15, 27, z + 27], 4);
            p.rect([x - 13, 29, z + 22], [x - 5, 34, z + 22], 11);
            p.rect([x - 3, 29, z + 22], [x + 3, 34, z + 22], 8);
            p.rect([x + 5, 29, z + 22], [x + 13, 34, z + 22], 11);
            let (a, b) = (
                p.cell(IVec3::new(x - 15, 27, z + 22)),
                p.cell(IVec3::new(x + 15, 36, z + 27)),
            );
            m.oxygen = Some((a.min(b), a.max(b)));
        }
        "yard bay" => {
            // The plans, on the back wall beside the door.
            let x = 2 * TILE;
            p.rect([x - 21, -20, 80], [x + 21, 18, 90], 3);
            p.rect([x - 19, -13, 79], [x + 19, 16, 79], 4);
            p.rect([x - 16, -10, 78], [x + 15, 13, 78], 15);
            p.rect([x - 21, 19, 80], [x + 21, 19, 90], 11);
            m.panel = display(p, 15, [x as f32 + 16., 14., 78.], Vec3::NEG_X);
            m.console = Some(p.cell(IVec3::new(x, 0, 82)));
        }
        "buyer" => {
            // The buyer's terminal, under the door to the station.
            let x = TILE;
            p.rect([x - 21, -23, 78], [x + 21, 18, 90], 3);
            p.rect([x - 19, -13, 77], [x + 19, 16, 77], 4);
            p.rect([x - 16, -10, 76], [x + 15, 13, 76], 18);
            p.rect([x - 21, 19, 78], [x + 21, 19, 90], 11);
            m.panel = display(p, 18, [x as f32 + 16., 14., 76.], Vec3::NEG_X);
            m.console = Some(p.cell(IVec3::new(x, 0, 80)));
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
        "drone cradle" => {
            // Low down behind the door, so that people get past above it. Two
            // posts reach up between the thrusters.
            p.rect([-9, -23, -14], [9, -22, 14], 3);
            p.rect([-9, -21, -14], [-8, -21, 14], 11);
            p.rect([8, -21, -14], [9, -21, 14], 11);
            for z in [-6, 6] {
                p.rect([-3, -21, z], [3, -20, z + 4], 4);
                p.rect([-5, -19, z], [5, -19, z + 4], 5);
            }
            let at = p.point(Vec3::new(0.5, -9.5, 0.5));
            m.cradle = Some((at, p.basis.quat()));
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
/// One screen on the forward wall, from its lower left corner.
fn screen(p: &mut Pen, x: i32, y: i32, w: i32, h: i32) -> crate::camera::Monitor {
    p.rect(
        [x, y, -23],
        [x + w - 1, y + h - 1, -23],
        crate::camera::MATERIAL,
    );
    crate::camera::Monitor {
        corner: p.point(Vec3::new(x as f32, (y + h) as f32, -22.)),
        across: p.basis.vector(Vec3::X),
        down: p.basis.vector(Vec3::NEG_Y),
        size: glam::Vec2::new(w as f32, h as f32),
    }
}
/// Someone in the middle of a room of two by two tiles who looks at its front wall
/// or, for each step of `wall`, a quarter turn further to the right.
fn facing_wall(v: &mut Volume, at: IVec3, basis: Basis, wall: usize) -> Pen<'_> {
    let (right, back) = [
        (IVec3::X, IVec3::Z),
        (IVec3::Z, IVec3::NEG_X),
        (IVec3::NEG_X, IVec3::NEG_Z),
        (IVec3::NEG_Z, IVec3::X),
    ][wall];
    let half = TILE / 2;
    let corner = IVec3::new(half, 0, half) - (right + back) * half;
    Pen {
        v,
        at: at + basis.apply(corner),
        basis: Basis([right, IVec3::Y, back].map(|d| basis.apply(d))),
    }
}
/// Screens on the two halves of a wall, unless one of `doors` is there. If both are
/// free there is no frame between them, so that they can show one picture.
fn wall_screens(
    p: &mut Pen,
    doors: &[IVec3],
    boxes: &mut Vec<(IVec3, IVec3)>,
) -> [Option<crate::camera::Monitor>; 2] {
    const LOW: i32 = -13;
    const TALL: i32 = 30;
    let free = [0, TILE].map(|x| !doors.contains(&p.cell(IVec3::new(x, 0, -TILE / 2))));
    let ends = [(-18, 30), (34, 82)];
    for (a, b) in match free {
        [true, true] => vec![(-18, 82)],
        _ => (0..2).filter(|k| free[*k]).map(|k| ends[k]).collect(),
    } {
        p.rect([a - 1, LOW - 1, -23], [b + 1, LOW + TALL, -23], 4);
        p.rect(
            [a, LOW, -23],
            [b, LOW + TALL - 1, -23],
            crate::camera::MATERIAL,
        );
        let lo = p.cell(IVec3::new(a - 2, LOW - 2, -24));
        let hi = p.cell(IVec3::new(b + 2, LOW + TALL + 1, -21));
        boxes.push((lo.min(hi), lo.max(hi)));
    }
    std::array::from_fn(|k| {
        let (a, b) = ends[k];
        free[k].then(|| screen(p, a, LOW, b - a + 1, TALL))
    })
}
/// The gunner's screens. Smaller than the captain's, and closer.
fn sights(p: &mut Pen) -> [crate::camera::Monitor; crate::camera::SCREENS] {
    p.rect([-19, -7, -23], [19, 12, -23], 4);
    let mut out = [screen(p, -9, -4, 19, 13); crate::camera::SCREENS];
    for k in 0..crate::camera::MOST {
        let x = if k < 3 { -18 } else { 11 };
        out[k + 1] = screen(p, x, 6 - 6 * (k as i32 % 3), 8, 5);
    }
    out
}
/// The captain's screens, `c` cells across: a large one level with the seat and
/// three small ones either side, if there is room for those.
fn monitors(p: &mut Pen, c: i32, sides: bool) -> [crate::camera::Monitor; crate::camera::SCREENS] {
    let edge = if sides { 30 } else { 19 };
    p.rect([c - edge, -10, -23], [c + edge, 14, -23], 4);
    let main = screen(p, c - 18, -8, 37, 21);
    let small = |k: usize| (if k < 3 { c - 29 } else { c + 21 }, 8 - 8 * (k as i32 % 3));
    let mut out = [main; crate::camera::SCREENS];
    for k in 0..crate::camera::MOST {
        if !sides {
            out[k + 1].size = glam::Vec2::ZERO;
            continue;
        }
        let (x, y) = small(k);
        out[k + 1] = screen(p, x, y, 9, 5);
    }
    out
}
/// Extra plate over the forward wall of a room, `wide` from side to side and up
/// from `low`, and screens on the inside of it. The wall itself stays whole.
/// Returns the corners of the armor, screens included.
fn front(
    p: &mut Pen,
    screens: &[(i32, i32)],
    [bottom, top]: [i32; 2],
    wide: [i32; 2],
    low: i32,
) -> (IVec3, IVec3) {
    for k in 0..3 {
        for x in wide[0] + k..=wide[1] - k {
            for y in (low + k).max(k - 24)..=24 - k {
                let q = p.cell(IVec3::new(x, y, -29 - k));
                let wall = p.cell(IVec3::new(x, y, -28));
                if p.v.get(q) != 0 || p.v.get(wall) == 0 {
                    continue;
                }
                let seam = (x + 64) % 16 == 0 || y == 0;
                p.v.set(q, if k < 2 || seam { 3 } else { 1 });
            }
        }
    }
    for &(a, b) in screens {
        p.rect([a - 2, bottom - 2, -23], [b + 2, top + 2, -22], 4);
        p.rect([a, bottom, -22], [b, top, -22], 0);
        p.rect([a, bottom, -23], [b, top, -23], crate::ship::FEED);
        p.dot(b, top + 1, -22, 11);
        // The camera it shows.
        let c = (a + b) / 2;
        p.rect([c - 4, 15, -31], [c + 4, 20, -31], 4);
        p.rect([c - 2, 16, -31], [c, 19, -31], 8);
        p.rect([c + 2, 17, -31], [c + 3, 18, -31], 5);
    }
    let (a, b) = (
        p.cell(IVec3::new(wide[0], -24, -31)),
        p.cell(IVec3::new(wide[1], 24, -22)),
    );
    (a.min(b), a.max(b))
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
