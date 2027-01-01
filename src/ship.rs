//! A radial power network assembled from pod definitions. No rendering dependencies.
use crate::{
    modules::{Stat, Stats, System},
    parts::Bounds,
    scene,
    sim::DT,
    switches::Plate,
    systems::Fault,
    Volume,
};

use crate::breach::Cells;
use glam::{IVec3, Quat, Vec3};
use std::{collections::HashSet, f32::consts::FRAC_PI_2};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Bridge,
    Distribution,
    Engine,
    Storage,
    Weapons,
    /// The desk the robot arm is worked from.
    Arm,
    /// The desk drones are flown from.
    Drone,
    /// The radar beside the helm. A second station in the helm's pod.
    Nav,
    /// Hallways and other parts without a station of their own.
    Link,
    /// Strapped into a seat of the viewing room.
    Passenger,
}
#[derive(Clone, Copy, Debug)]
pub struct PodSpec {
    pub id: u16,
    pub name: &'static str,
    pub role: Role,
    pub start: i32,
    pub end: i32,
    pub socket: i32,
    pub capacity: f32,
    pub discharge: f32,
}
pub const MANIFEST: [PodSpec; 3] = [
    PodSpec {
        id: 11,
        name: "BRIDGE",
        role: Role::Bridge,
        start: 0,
        end: 102,
        socket: 56,
        capacity: 72.,
        discharge: 4.,
    },
    PodSpec {
        id: 21,
        name: "POWER",
        role: Role::Distribution,
        start: 102,
        end: 198,
        socket: 150,
        capacity: 48.,
        discharge: 3.,
    },
    PodSpec {
        id: 31,
        name: "DRIVE",
        role: Role::Engine,
        start: 198,
        end: 320,
        socket: 249,
        capacity: 90.,
        discharge: 8.,
    },
];
/// Alternative fit using the same pressure envelope. An extra collar
/// trades open floor area and lighting load for 180 MJ of burst capacity.
pub const BUFFERED: [PodSpec; 4] = [
    MANIFEST[0],
    PodSpec {
        end: 179,
        ..MANIFEST[1]
    },
    PodSpec {
        id: 41,
        name: "BUFFER",
        role: Role::Storage,
        start: 179,
        end: 228,
        socket: 204,
        capacity: 180.,
        discharge: 6.,
    },
    PodSpec {
        start: 228,
        ..MANIFEST[2]
    },
];
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Device {
    Light(u16),
    Guidance,
    Propulsion,
    Boost,
    Rail,
    Chain,
    Beam,
    Pulse,
    /// Autocannons, artillery and frag cannons.
    Cannon,
    Tube,
    Rcs,
    Radiator,
    Evaporator,
    PointDefense,
    Floodlight,
    LifeSupport,
    Arm,
    /// Only draws power while it rolls slugs.
    Crafter,
    /// Melts ice.
    Refinery,
    /// Chargers and clamps of a drone bay.
    Drones,
    /// The station of the repair bots.
    Bots,
    /// The surgeon of a medbay.
    Medbay,
}
pub struct Circuit {
    pub device: Device,
    pub pod: u16,
    pub label: &'static str,
    /// Circuits sharing a row switch together on the breaker panel.
    pub row: usize,
    pub mw: f32,
    pub requested: bool,
    /// It gets power, and how far it has got with starting, 0 to 1. Only then it is live.
    pub fed: bool,
    pub up: f32,
    pub live: bool,
}
/// Whether something on a ship runs.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Power {
    On,
    /// How far it has got with starting.
    Starting(f32),
    Off,
    Broken,
}
impl Power {
    pub fn name(self) -> &'static str {
        match self {
            Power::On => "ONLINE",
            Power::Starting(_) => "STARTING",
            Power::Off => "OFFLINE",
            Power::Broken => "BROKEN",
        }
    }
}
impl Device {
    /// Seconds from the switch until it works. Engines have START.
    pub fn boot(self) -> f32 {
        match self {
            Device::Light(_) | Device::Floodlight | Device::Radiator | Device::Propulsion | Device::Boost => 0.,
            Device::Rail | Device::Beam => 12.,
            Device::Pulse => 10.,
            Device::Cannon | Device::Tube => 8.,
            Device::Chain | Device::PointDefense => 6.,
            Device::LifeSupport => 5.,
            Device::Guidance | Device::Crafter | Device::Refinery | Device::Medbay => 4.,
            Device::Rcs | Device::Evaporator | Device::Arm | Device::Drones | Device::Bots => 3.,
        }
    }
}
/// Longest name of a circuit that fits on the screen next to its switch.
pub const NAME: usize = 10;
/// Row of the reactor screen that says what to do. The one below turns the page.
pub const FOOT: usize = 22;
/// Materials that show a screen.
pub fn screen(m: u8) -> bool {
    matches!(m, 15..=18 | 26 | 27)
}
/// A 32 column display. `corner` is the top left as seen by the crew.
#[derive(Clone, Copy, Debug)]
pub struct Panel {
    pub material: u8,
    pub corner: Vec3,
    pub across: Vec3,
    pub down: Vec3,
    /// Columns, and the rows that there is glass for.
    pub wide: f32,
    pub tall: f32,
}
impl Panel {
    /// Columns right and rows down from the corner, when `p` is on the glass.
    pub fn locate(&self, p: Vec3) -> Option<(f32, f32)> {
        let q = p - self.corner;
        let (u, v) = (q.dot(self.across), q.dot(self.down));
        (q.dot(self.normal()).abs() < 1.6 && (-1. ..self.wide + 1.).contains(&u) && (-1. ..25.).contains(&v))
            .then_some((u, v))
    }
    pub fn normal(&self) -> Vec3 {
        self.down.cross(self.across)
    }
}
/// Where a pod's working pieces ended up in hull cells.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mount {
    pub console: Option<IVec3>,
    pub battery: Option<IVec3>,
    /// Generator cell. Losing it takes the pod's output off the bus.
    pub core: Option<IVec3>,
    /// Box of cells holding the pod's connection to the trunk.
    pub feed: (IVec3, IVec3),
    /// The same for its air pipe.
    pub air: (IVec3, IVec3),
    /// Half extents around the console that count as looking at it.
    pub reach: Vec3,
    pub panel: Option<Panel>,
    /// A small screen on an arm, that only tells how a machine is doing.
    pub display: Option<Panel>,
    /// Switches above the screens at the helm.
    pub knobs: Option<crate::switches::Board>,
    /// Hand controllers on the desk: the left one pushes whatever is worked from there,
    /// and the right one turns or aims it.
    pub sticks: [Option<Plate>; 2],
    /// The trackball of the sensor station, and the keys beside it.
    pub ball: Option<Plate>,
    pub keypad: Option<crate::switches::Board>,
    /// Where the switches for the lines of the panel are, if they have a board of
    /// their own beside it: the middle of its top edge.
    pub board: Option<crate::switches::Board>,
    /// The main breaker, on a wall next to the panel.
    pub breaker: Option<Plate>,
    /// Where suits hang.
    pub racks: [Option<crate::locker::Rack>; 4],
    /// Between the shoulders of the surgeon of a medbay.
    pub surgeon: Option<Plate>,
    /// Corner cells of the bunks on either side.
    pub beds: [Option<(IVec3, IVec3)>; 2],
    /// The pressure switch.
    pub switch: Option<Plate>,
    pub nav: Option<Nav>,
    /// The same outside each of its hatches.
    pub buttons: [Option<Plate>; 4],
    /// Corner cells of an oxygen station.
    pub oxygen: Option<(IVec3, IVec3)>,
    /// Box of cells where the air pipe reaches it.
    pub hose: Option<(IVec3, IVec3)>,
    /// Middle of a drone in its cradle, and which way that is turned.
    pub cradle: Option<(Vec3, Quat)>,
    /// Corner cells of the compactor.
    pub hopper: Option<(IVec3, IVec3)>,
    /// Corner cells of the wireless router of a bot station.
    pub router: Option<(IVec3, IVec3)>,
    /// Loads itself, on an old ship where no room is behind it.
    pub hoist: bool,
    /// Corner cells of the hatch inside the wall that a weapon is loaded at.
    pub port: Option<(IVec3, IVec3)>,
    /// Corner cells of the armor in front of a crewed station. The guns' barrels
    /// pass through it.
    pub plate: Option<(IVec3, IVec3)>,
    /// Screens at the helm.
    pub monitors: Option<[crate::camera::Monitor; crate::camera::SCREENS]>,
    /// Where a new crew starts, if not in the middle of the room.
    pub spawn: Option<Vec3>,
    /// Those of a viewing room, two to a wall. None where a door is.
    pub walls: [[Option<crate::camera::Monitor>; 2]; 4],
    /// Heads of the people in its chairs, which face the same way as `seat`.
    pub seats: [Option<Vec3>; crate::lounge::SEATS],
    pub seat: Vec3,
    /// Which way the seat faces.
    pub facing: Quat,
}
/// The navigator's station, which shares a room with the helm.
#[derive(Clone, Copy, Debug)]
pub struct Nav {
    pub panel: Panel,
    pub console: IVec3,
    pub seat: Vec3,
    pub facing: Quat,
    /// Box that counts as the station, chair included.
    pub area: (Vec3, Vec3),
}
impl Nav {
    /// How far down the eyes look at rest, so that the glass is in the middle of the view.
    pub const DOWN: f32 = 0.08;
    /// What they see is from a little behind and above the head, which itself has to be
    /// close enough for the arms to get to the desk.
    pub const BACK: Vec3 = Vec3::new(0., 1., 2.5);
    /// Where they look at rest. The body stays upright.
    pub fn view(&self) -> Quat {
        self.facing * Quat::from_rotation_x(-Self::DOWN)
    }
}
/// The gap at a collar. Whatever is beyond it hangs on by `cut`.
#[derive(Clone, Copy, Debug)]
pub struct Seam {
    pub aim: (Vec3, Vec3),
    pub cut: (IVec3, IVec3),
}
#[derive(Debug)]
pub struct Pod {
    pub mount: Mount,
    /// The suits on its racks.
    pub suits: [Option<crate::locker::Suit>; 4],
    pub spec: PodSpec,
    /// Id of its module.
    pub kind: &'static str,
    pub charge: f32,
    /// Generator core intact. True for everything without one.
    pub online: bool,
    pub connected: bool,
    pub pack: bool,
    pub terminal: bool,
    /// What the screens of a viewing room show.
    pub walls: crate::lounge::Walls,
    pub net: f32,
    // The rest describes modules of yard-built ships.
    pub system: System,
    pub stats: Stats,
    /// Voxels and equipment, in tonnes, without fuel.
    pub mass: f32,
    pub fuel: f32,
    pub temp: f32,
    pub fault: Option<Fault>,
    pub rounds: f32,
    /// How far an engine has got with starting, 0 to 1, and whether it runs.
    pub start: f32,
    pub lit: bool,
    /// How fast its generator turns, 0 to 1.
    pub spin: f32,
    pub timer: f32,
    /// Seconds spent bringing up the next case of ammunition.
    pub loading: f32,
    /// Hull module this equipment is mounted on.
    pub host: Option<usize>,
    /// Away from the hull, for equipment.
    pub normal: IVec3,
    /// On the inner side of a hangar wall.
    pub inside: bool,
    /// A power port still has its wire to the trunk of its room.
    pub wired: bool,
    /// Which way the front of a module or of equipment points.
    pub facing: IVec3,
    pub center: Vec3,
    /// Cells covered by equipment.
    pub bounds: Option<Bounds>,
    /// Cells it had when built, for equipment that one good hit puts out.
    pub whole: u32,
    /// Cells of its router when new, and whether too many of them are gone.
    pub router: u32,
    /// Whether it has screens, and then those tell if its console still works.
    pub glass: bool,
    pub deaf: bool,
    /// Cells of any module when built, and those that shots have torn out or
    /// cracked since.
    pub built: u32,
    pub scars: f32,
    /// About to blow apart, and past any repair.
    pub doomed: bool,
    pub wrecked: bool,
    /// Where a camera's lens is and which way it looks, in ship axes.
    pub view: (Vec3, Quat),
    /// Which way a point defense turret points, in ship axes, and the torpedo it
    /// follows with its guess at how that moves.
    pub aim: Vec3,
    pub mark: Option<(u32, Vec3)>,
    /// Seconds until it has a lock on that one.
    pub lock: f32,
    /// What it is worth whole, and the cells that make it up.
    pub price: f32,
    pub core: Option<Bounds>,
    /// Space in which it holds on to scrap.
    pub hold: Option<Bounds>,
}
pub struct Ship {
    /// Pod index for each 64 cell tile of a yard-built ship. Empty for stock.
    pub tiles: Vec<u16>,
    /// Emergency light of each tile that has one: its place in `tiles` and a cell.
    pub beacons: Vec<(usize, IVec3)>,
    /// The loudspeaker beside each of them: a cell of it, and what that is made of.
    pub speakers: Vec<(IVec3, u8)>,
    /// The grilles under the air pipes, by pod and the middle of each.
    pub vents: Vec<(usize, IVec3)>,
    /// The camera in each room, for the sensor station.
    pub eyes: Vec<crate::sensors::Eye>,
    pub seams: Vec<Seam>,
    /// Cell that decides which fragment keeps the crew's reference frame.
    pub anchor: IVec3,
    pub pods: Vec<Pod>,
    pub circuits: Vec<Circuit>,
    pub capacity: f32,
    pub load: f32,
    pub supply: bool,
    pub tripped: bool,
    pub overload: f32,
    /// Share of the power that guns are drawing, smoothed for the lights.
    pub sag: f32,
    pub meter: crate::meter::Meter,
}
/// Back of the suit rack on the stock bridge, against the port wall.
const RACK: (IVec3, IVec3) = (IVec3::new(62, 53, 60), IVec3::new(63, 75, 70));
pub const BUS_X: i32 = 67;
pub const BUS_Y: i32 = 49;
impl PodSpec {
    pub fn battery(self) -> IVec3 {
        match self.role {
            Role::Weapons => IVec3::new(204, 55, 176),
            Role::Distribution => IVec3::new(125, 62, 121),
            _ => IVec3::new(124, 62, self.socket),
        }
    }
    pub fn console(self) -> IVec3 {
        match self.role {
            Role::Bridge => IVec3::new(96, 54, 33),
            Role::Storage | Role::Nav | Role::Arm | Role::Drone | Role::Link | Role::Passenger => {
                self.battery()
            }
            Role::Weapons => IVec3::new(232, 51, 150),
            Role::Distribution => IVec3::new(72, 64, self.socket),
            Role::Engine => IVec3::new(96, 64, 282),
        }
    }
    /// Fixture positions of the stock hull.
    fn mount(self) -> Mount {
        let socket = IVec3::new(BUS_X, BUS_Y, self.socket);
        let mut m = Mount {
            console: Some(self.console()),
            battery: Some(self.battery()),
            feed: (socket - IVec3::new(1, 1, 0), socket + IVec3::new(1, 1, 0)),
            reach: Vec3::new(21., 13., 14.),
            ..Default::default()
        };
        let panel = |material, corner, across| {
            Some(Panel {
                material,
                corner,
                across,
                down: Vec3::NEG_Y,
                wide: 32.,
                tall: 24.,
            })
        };
        match self.role {
            Role::Bridge => {
                m.panel = panel(15, Vec3::new(80., 56., 38.), Vec3::X);
                let at = |x| Some(Plate::new(Vec3::new(x, 57., 30.5), Vec3::Y, Vec3::NEG_Z));
                m.sticks = [at(76.5), at(116.5)];
                m.racks[0] = Some(crate::locker::Rack {
                    root: (RACK.0 + RACK.1) / 2,
                    eye: Vec3::new(71.5, 68., 65.5),
                    turn: Quat::from_rotation_y(-FRAC_PI_2),
                });
                m.plate = Some((IVec3::new(66, 43, 16), IVec3::new(127, 86, 24)));
                m.seat = Vec3::new(96., 66., 54.);
            }
            Role::Distribution => {
                m.core = Some(IVec3::new(70, 64, self.socket));
                m.reach = Vec3::new(16., 13., 24.);
                m.panel = panel(16, Vec3::new(76., 76., 162.), Vec3::NEG_Z);
                m.breaker = Some(Plate::new(Vec3::new(75., 64.5, 167.5), Vec3::X, Vec3::Y));
            }
            Role::Engine => {
                m.panel = panel(17, Vec3::new(112., 75., 279.), Vec3::NEG_X);
            }
            Role::Weapons => {
                m.feed = (IVec3::new(205, 40, 150), IVec3::new(205, 40, 150));
                m.reach = Vec3::new(16., 13., 24.);
                m.panel = panel(18, Vec3::new(227., 56., 134.), Vec3::Z);
                m.sticks[1] = Some(Plate::new(Vec3::new(232.5, 57., 168.5), Vec3::Y, Vec3::X));
                m.seat = crate::gunnery::SEAT;
                m.facing = Quat::from_rotation_y(-FRAC_PI_2);
                m.plate = Some((IVec3::new(238, 47, 122), IVec3::new(244, 88, 178)));
            }
            Role::Storage | Role::Nav | Role::Arm | Role::Drone | Role::Link | Role::Passenger => {
                m.reach = Vec3::ZERO
            }
        }
        m
    }
}
/// Screen cells showing what a camera sees on the other side of the armor.
pub const FEED: u8 = 28;
/// Seconds that an engine takes to start, and to go cold again without power.
pub const START: f32 = 8.;
const COLD: f32 = 6.;
/// Seconds its generator takes to follow the throttle.
const SPIN: f32 = 0.8;
/// How much tougher the armor in front of a station is than the room behind it.
const PLATE: f32 = 2.;
/// Share of a delicate piece of equipment that can go before it stops working,
/// and before it comes off its mount.
const KNOCKED_OUT: f32 = 0.03;
const TORN_OFF: f32 = 0.1;
/// Share of the armored housing of a camera or a gun that can go before it does.
const HOUSING: f32 = 0.35;
impl Pod {
    /// Cells left inside its bounds.
    pub fn cells_left(&self, v: &Volume) -> u32 {
        let box_of = self.bounds.map(cells).into_iter().flatten();
        box_of.filter(|p| v.get(*p) != 0).count() as u32
    }
    pub fn router_left(&self, v: &Volume) -> u32 {
        let box_of = self.mount.router.map(cells).into_iter().flatten();
        box_of.filter(|p| v.get(*p) != 0).count() as u32
    }
    fn lost(&self, v: &Volume) -> f32 {
        1. - self.cells_left(v) as f32 / self.whole as f32
    }
    /// Where point defense shoots from.
    pub fn muzzle(&self) -> Vec3 {
        self.center + self.normal.as_vec3() * 14.
    }
    /// The layer it is bolted down by, once there is too little of it to hold.
    pub fn torn_off(&self, v: &Volume) -> Option<Bounds> {
        let (a, b) = self
            .bounds
            .filter(|_| self.whole > 0 && self.system == System::PointDefense)?;
        if self.lost(v) <= TORN_OFF {
            return None;
        }
        // Flatten the box to the two layers next to the hull.
        let up = self.normal.abs();
        let tall = (b - a) * up;
        let thin = up.min(tall);
        Some(if self.normal == up {
            (a, b - tall + thin)
        } else {
            (a + tall - thin, b)
        })
    }
    pub fn plated(&self, cell: IVec3) -> bool {
        let (a, b) = match self.mount.plate {
            Some(plate) => plate,
            None => return false,
        };
        cell.cmpge(a).all() && cell.cmple(b).all()
    }
    pub fn new(spec: PodSpec, mount: Mount) -> Self {
        Self {
            mount,
            suits: mount.racks.map(|r| r.map(|_| Default::default())),
            spec,
            kind: "",
            charge: spec.capacity,
            online: true,
            connected: true,
            pack: true,
            terminal: true,
            walls: Default::default(),
            net: 0.,
            system: System::None,
            stats: Stats::default(),
            mass: 0.,
            fuel: 0.,
            temp: 20.,
            fault: None,
            rounds: 0.,
            start: 1.,
            lit: true,
            spin: 0.,
            timer: 0.,
            loading: 0.,
            host: None,
            normal: IVec3::ZERO,
            inside: false,
            wired: false,
            facing: IVec3::ZERO,
            center: Vec3::ZERO,
            bounds: None,
            whole: 0,
            router: 0,
            glass: false,
            deaf: false,
            built: 0,
            scars: 0.,
            doomed: false,
            wrecked: false,
            view: (Vec3::ZERO, Quat::IDENTITY),
            aim: Vec3::ZERO,
            mark: None,
            lock: 0.,
            price: 0.,
            core: None,
            hold: None,
        }
    }
    /// Intact and not shut down. A reactor does not need its screen.
    pub fn running(&self) -> bool {
        (self.terminal || self.system == System::Reactor) && self.online && self.fault.is_none()
    }
    pub fn faces(&self, p: Vec3) -> bool {
        (self.mount.panel.is_some() || self.mount.monitors.is_some())
            && self
                .mount
                .console
                .is_some_and(|c| (p - c.as_vec3()).abs().cmple(self.mount.reach).all())
    }
}
/// One switch on the breaker panel.
pub struct Row {
    pub label: &'static str,
    pub mw: f32,
    pub live: bool,
    pub requested: bool,
    pub drive: bool,
    /// What the engines on it feed into the trunk.
    pub gives: f32,
    /// Something on it is still starting, and how far that has got.
    pub starting: bool,
    pub up: f32,
    /// Everything on it is wrecked or cut off from the trunk.
    pub broken: bool,
    /// Something on it has shut down.
    pub fault: Option<Fault>,
    /// Its place in meter::KINDS.
    pub kind: usize,
}
/// The breakers of one reactor. Every row of circuits is on one of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Breakers {
    pub pod: usize,
    pub rows: std::ops::Range<usize>,
    /// Places for circuits, taken or not.
    pub slots: usize,
}
/// Conductor cells reachable through copper from `feed`.
fn energize(v: &Volume, feed: (IVec3, IVec3)) -> Cells {
    flood(feed, |p| matches!(v.get(p), 9 | 13))
}
/// Cells of one kind that hang together, starting from those in `feed`. Damage
/// needs this many times a second.
pub(crate) fn flood(feed: (IVec3, IVec3), kind: impl Fn(IVec3) -> bool) -> Cells {
    let mut seen = Cells::new();
    let mut stack: Vec<IVec3> = cells(feed).filter(|p| kind(*p) && seen.add(*p)).collect();
    while let Some(p) = stack.pop() {
        for d in IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
            let q = p + d;
            if kind(q) && seen.add(q) {
                stack.push(q);
            }
        }
    }
    seen
}
/// The same as a list.
pub(crate) fn spread(feed: (IVec3, IVec3), kind: impl Fn(IVec3) -> bool) -> HashSet<IVec3> {
    let mut stack: Vec<IVec3> = cells(feed).filter(|p| kind(*p)).collect();
    let mut seen: HashSet<IVec3> = stack.iter().copied().collect();
    while let Some(p) = stack.pop() {
        for d in IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
            let q = p + d;
            if kind(q) && seen.insert(q) {
                stack.push(q);
            }
        }
    }
    seen
}
pub(crate) fn cells((lo, hi): (IVec3, IVec3)) -> impl Iterator<Item = IVec3> {
    (lo.z..=hi.z).flat_map(move |z| {
        (lo.y..=hi.y).flat_map(move |y| (lo.x..=hi.x).map(move |x| IVec3::new(x, y, z)))
    })
}
impl Ship {
    /// Whether a point is in the hold of a module of this kind.
    pub fn in_hold(&self, kind: &str, c: Vec3) -> bool {
        let mut holds = self.pods.iter().filter(|p| p.kind == kind).filter_map(|p| p.hold);
        holds.any(|(a, z)| c.cmpge(a.as_vec3()).all() && c.cmple(z.as_vec3() + 1.).all())
    }
    /// Stations have colors of their own.
    pub fn station(&self) -> bool {
        self.pods.iter().any(|p| p.spec.name == crate::shop::ROOM)
    }
    pub fn assemble(specs: &[PodSpec]) -> (Self, Volume) {
        assert!(
            specs.len() <= 4
                && specs.first().map(|s| s.start) == Some(0)
                && specs.last().map(|s| s.end) == Some(320)
        );
        for r in [Role::Bridge, Role::Distribution, Role::Engine] {
            assert_eq!(specs.iter().filter(|s| s.role == r).count(), 1);
        }
        let mut v = scene::build();
        let mut pods = Vec::new();
        let mut circuits = Vec::new();
        let mut add = |device, pod, label, mw, requested| {
            circuits.push(Circuit {
                row: circuits.len(),
                device,
                pod,
                label,
                mw,
                requested,
                fed: false,
                up: requested as u8 as f32,
                live: false,
            })
        };
        for (i, &spec) in specs.iter().enumerate() {
            assert!(spec.start < spec.end && spec.socket >= spec.start && spec.socket < spec.end);
            assert!(specs[..i]
                .iter()
                .all(|s| s.id != spec.id && s.end <= spec.start));
            pods.push(Pod::new(spec, spec.mount()));
            add(
                Device::Light(spec.id),
                spec.id,
                spec.name,
                1.,
                spec.role != Role::Storage,
            );
            match spec.role {
                Role::Bridge => add(Device::Guidance, spec.id, "GUIDANCE", 2., true),
                Role::Engine => {
                    add(Device::Propulsion, spec.id, "MAIN DRIVE", 5., true);
                    add(Device::Boost, spec.id, "OVERDRIVE", 3., false)
                }
                Role::Distribution | Role::Storage => {}
                Role::Weapons
                | Role::Nav
                | Role::Arm
                | Role::Drone
                | Role::Link
                | Role::Passenger => {
                    unreachable!("branch mounted")
                }
            }
            outfit(&mut v, spec);
            if i != 0 {
                collar(&mut v, spec.start);
            }
        }
        // The conductor is modeled explicitly. Each axial cross-section needs at least one surviving strand.
        v.rect([66, 48, 38], [68, 50, 270], 9);
        v.rect([BUS_X, BUS_Y, 38], [BUS_X, BUS_Y, 270], 13);
        let spec = PodSpec {
            id: 51,
            name: "RAIL",
            role: Role::Weapons,
            start: 120,
            end: 181,
            socket: 150,
            capacity: 42.,
            discharge: 4.,
        };
        pods.push(Pod::new(spec, spec.mount()));
        add(Device::Rail, 51, "RAILGUN", 0., true);
        branch(&mut v);
        let mut seams = vec![Seam {
            aim: (Vec3::new(148., -1e4, 125.), Vec3::new(156., 1e4, 175.)),
            cut: (IVec3::new(150, 0, 0), IVec3::new(154, 127, 319)),
        }];
        for s in &specs[1..] {
            let z = s.start;
            seams.push(Seam {
                aim: (
                    Vec3::new(-1e4, -1e4, z as f32 - 4.),
                    Vec3::new(140., 1e4, z as f32 + 4.),
                ),
                cut: (IVec3::new(0, 0, z + 3), IVec3::new(147, 127, z + 6)),
            });
        }
        let mut ship = Self::wire(pods, circuits, seams, specs[0].console());
        // Its switches are on the glass, where the graph would go.
        ship.meter.page = 1;
        ship.inspect(&v);
        ship.solve(0.);
        (ship, v)
    }
    pub fn wire(pods: Vec<Pod>, circuits: Vec<Circuit>, seams: Vec<Seam>, anchor: IVec3) -> Self {
        Self {
            tiles: Vec::new(),
            beacons: Vec::new(),
            speakers: Vec::new(),
            vents: Vec::new(),
            eyes: Vec::new(),
            seams,
            anchor,
            pods,
            circuits,
            capacity: 10.,
            load: 0.,
            supply: true,
            tripped: false,
            overload: 0.,
            sag: 0.,
            meter: Default::default(),
        }
    }
    pub fn rows(&self) -> Vec<Row> {
        let mut out: Vec<Row> = Vec::new();
        for c in &self.circuits {
            if c.row == out.len() {
                out.push(Row {
                    label: c.label,
                    mw: 0.,
                    live: false,
                    requested: false,
                    drive: matches!(c.device, Device::Propulsion | Device::Boost),
                    gives: 0.,
                    starting: false,
                    up: 1.,
                    broken: true,
                    fault: None,
                    kind: c.device.kind(),
                });
            }
            let r = &mut out[c.row];
            let pod = self.pods.iter().find(|p| p.spec.id == c.pod);
            // Lights and guidance do without a console.
            let console = !matches!(c.device, Device::Light(_) | Device::Guidance);
            // Without a reactor running there is no trunk to be cut off from.
            r.broken &= pod.is_none_or(|p| {
                p.wrecked || console && !p.terminal || self.supply && !p.connected
            });
            r.fault = r.fault.or(pod.and_then(|p| p.fault).filter(|_| console));
            r.mw += c.mw;
            if c.device == Device::Propulsion && c.live {
                let engine = self.pods.iter().find(|p| p.spec.id == c.pod);
                r.gives += engine.map_or(0., |p| p.spin * p.stats.get(Stat::Power));
                if let Some(p) = engine.filter(|p| !p.lit) {
                    (r.starting, r.up) = (true, r.up.min(p.start));
                }
            }
            if c.fed && !c.live {
                (r.starting, r.up) = (true, r.up.min(c.up));
            }
            r.live |= c.live;
            r.requested |= c.requested;
        }
        out
    }
    /// Whether a part of it runs. None if there is nothing about it to switch.
    pub fn power_of(&self, pod: usize) -> Option<Power> {
        let p = &self.pods[pod];
        let broken = p.wrecked || !p.terminal;
        if p.system == System::Reactor {
            return Some(match p.running() {
                _ if p.wrecked => Power::Broken,
                true if !self.tripped => Power::On,
                _ => Power::Off,
            });
        }
        let own = |c: &&Circuit| c.pod == p.spec.id && !matches!(c.device, Device::Light(_) | Device::Boost);
        let c = self.circuits.iter().find(own)?;
        Some(match c.fed {
            _ if broken => Power::Broken,
            false => Power::Off,
            _ if p.system == System::Engine && !p.lit => Power::Starting(p.start),
            _ if !c.live => Power::Starting(c.up),
            _ => Power::On,
        })
    }
    /// The panels of all reactors. They share out the circuits by how many they have
    /// places for, so all of them have some left.
    pub fn panels(&self) -> Vec<Breakers> {
        let rows = self.circuits.iter().map(|c| c.row + 1).max().unwrap_or(0);
        let all = self.pods.iter().enumerate().filter(|(_, p)| p.spec.role == Role::Distribution);
        let all: Vec<_> = all.map(|(i, p)| (i, p.stats.get(Stat::Breakers) as usize)).collect();
        let room = all.iter().map(|a| a.1).sum::<usize>();
        let (mut from, mut sum) = (0, 0);
        let last = all.len().saturating_sub(1);
        let share = |(k, (pod, slots)): (usize, (usize, usize))| {
            sum += slots;
            let to = if k == last { rows } else { (rows * sum * 2 + room) / (room * 2).max(1) };
            let rows = from..to.min(rows);
            from = rows.end;
            Breakers { pod, slots: slots.max(rows.len()), rows }
        };
        all.into_iter().enumerate().map(share).collect()
    }
    /// Screen rows between switches. Large ships need single spacing.
    pub fn pitch(&self) -> usize {
        if self.circuits.iter().any(|c| c.row >= 8) || self.panels().iter().any(|p| p.slots > 8) {
            1
        } else {
            2
        }
    }
    pub fn switch(&mut self, row: usize) {
        let on = self.circuits.iter().any(|c| c.row == row && c.requested);
        for c in self.circuits.iter_mut().filter(|c| c.row == row) {
            c.requested = !on;
        }
    }
    pub fn live_at(&self, dev: Device, pod: u16) -> bool {
        self.circuits
            .iter()
            .any(|c| c.device == dev && c.pod == pod && c.live)
    }
    pub fn set_load(&mut self, dev: Device, pod: u16, mw: f32) {
        for c in &mut self.circuits {
            if c.device == dev && c.pod == pod {
                c.mw = mw;
            }
        }
    }
    /// Equipment mounted outside the hull that covers a cell.
    pub fn gear_at(&self, cell: IVec3) -> Option<usize> {
        self.pods.iter().position(|q| {
            q.bounds
                .is_some_and(|(a, b)| cell.cmpge(a).all() && cell.cmple(b).all())
        })
    }
    /// Toughness of whatever covers `p`.
    pub fn toughness(&self, p: Vec3) -> f32 {
        let cell = p.floor().as_ivec3();
        if let Some(i) = self.gear_at(cell) {
            return self.pods[i].stats.get(Stat::Toughness);
        }
        let room = self.tile_pod(p);
        let plain = room.map_or(1., |i| self.pods[i].stats.get(Stat::Toughness));
        let plated = match room {
            Some(i) => self.pods[i].plated(cell),
            None => self.pods.iter().any(|q| q.plated(cell)),
        };
        plain * if plated { PLATE } else { 1. }
    }
    /// Whether armor covers `p`, of its own or that of a room.
    pub fn armored(&self, p: Vec3) -> bool {
        let cell = p.floor().as_ivec3();
        let made = |i: usize| self.pods[i].kind.contains("ARMOR");
        match (self.gear_at(cell), self.tile_pod(p)) {
            (Some(i), _) => made(i),
            (None, Some(i)) => made(i) || self.pods[i].plated(cell),
            (None, None) => self.pods.iter().any(|q| q.plated(cell)),
        }
    }
    /// Whether a room's screens show anything. They need its console and power.
    pub fn picture(&self, pod: usize) -> bool {
        let p = &self.pods[pod];
        let grid = self.supply && !self.tripped && p.connected;
        p.terminal && p.fault.is_none() && (grid || p.pack && p.charge > 0.)
    }
    /// Pod whose tile contains `p`, on a yard-built ship.
    pub fn tile_pod(&self, p: Vec3) -> Option<usize> {
        let t = (p / crate::parts::TILE as f32).floor().as_ivec3();
        let g = crate::parts::GRID;
        if self.tiles.is_empty() || t.cmplt(IVec3::ZERO).any() || t.cmpge(g).any() {
            return None;
        }
        let i = self.tiles[(t.x + g.x * (t.y + g.y * t.z)) as usize];
        (i != u16::MAX).then_some(i as usize)
    }
    pub fn pod(&self, role: Role) -> &Pod {
        self.pods
            .iter()
            .find(|p| p.spec.role == role)
            .expect("missing required role")
    }
    pub fn live(&self, dev: Device) -> bool {
        self.circuits.iter().any(|c| c.device == dev && c.live)
    }
    /// One cell is whole again.
    pub(crate) fn mend(&mut self, cell: IVec3) {
        let room = || self.tile_pod(cell.as_vec3() + 0.5);
        if let Some(i) = self.gear_at(cell).or_else(room) {
            let p = &mut self.pods[i];
            p.scars = (p.scars - 1.).max(0.);
        }
    }
    pub fn inspect(&mut self, v: &Volume) {
        let intact = |p: Option<IVec3>| p.is_some_and(|p| !matches!(v.get(p), 0 | 14));
        // The bus is whichever copper island holds the most working reactors.
        let sources: Vec<_> = self
            .pods
            .iter()
            .filter(|p| p.mount.core.is_some())
            .map(|p| (intact(p.mount.core), p.mount.feed))
            .collect();
        let touches = |net: &Cells, feed: (IVec3, IVec3)| cells(feed).any(|p| net.has(p));
        let mut bus = Cells::new();
        let mut best = None;
        for &(alive, feed) in &sources {
            if best.is_some() && touches(&bus, feed) {
                continue;
            }
            let net = energize(v, feed);
            let mut n = sources.iter().filter(|s| s.0 && touches(&net, s.1)).count();
            // Even with its feed severed, a reactor still counts for itself.
            n = n.max(alive as usize);
            let reach = self
                .pods
                .iter()
                .filter(|p| touches(&net, p.mount.feed))
                .count();
            if best.is_none_or(|b| (n, reach) > b) {
                best = Some((n, reach));
                bus = net;
            }
        }
        let running = best.map_or(0, |b| b.0);
        self.supply = running > 0;
        if self.supply {
            self.capacity = 10. * running as f32;
        }
        for pod in &mut self.pods {
            pod.connected = touches(&bus, pod.mount.feed);
            pod.online = pod.mount.core.is_none() || intact(pod.mount.core);
            pod.pack = intact(pod.mount.battery);
            if !pod.pack {
                pod.charge = 0.;
            }
            // Plain rooms have no console to lose.
            pod.terminal = intact(pod.mount.console)
                || (pod.mount.console.is_none() && pod.system != System::None && pod.connected);
            let most = if pod.system == System::Camera || pod.system.weapon() {
                HOUSING
            } else {
                KNOCKED_OUT
            };
            // It takes a good part of the glass, and not a single cell of the console.
            if pod.glass {
                pod.terminal = !pod.harm(v).is_some_and(|h| h.dead());
            }
            // It does not take much.
            pod.deaf = pod.router_left(v) + 8 < pod.router;
            if pod.whole > 0 && pod.lost(v) > most {
                pod.terminal = false;
            }
            if pod.wrecked {
                pod.terminal = false;
                pod.online = false;
                pod.connected = false;
                pod.pack = false;
                pod.charge = 0.;
            }
        }
        // Ports hang off the trunk of their room by a wire.
        for i in 0..self.pods.len() {
            let p = &self.pods[i];
            let (crate::modules::System::Socket, Some(h)) = (p.system, p.host) else {
                continue;
            };
            let net = energize(v, p.mount.feed);
            self.pods[i].wired = touches(&net, self.pods[h].mount.feed);
        }
    }
    /// One tick of the engines. They take power to start, and none after that. The
    /// harder one pushes the more it feeds into the trunk. `work` is how hard.
    pub(crate) fn step_drives(&mut self, work: impl Fn(usize) -> f32) {
        for i in 0..self.pods.len() {
            if self.pods[i].system != System::Engine {
                continue;
            }
            let id = self.pods[i].spec.id;
            let live = self.live_at(Device::Propulsion, id);
            let p = &mut self.pods[i];
            let step = if live { DT / START } else { -DT / COLD };
            p.start = (p.start + step).clamp(0., 1.);
            p.lit = live && (p.lit || p.start >= 1.);
            let goal = if p.lit { work(i).min(1.) } else { 0. };
            p.spin += (goal - p.spin) * DT / SPIN;
            if goal == 0. && p.spin < 0.01 {
                p.spin = 0.;
            }
            let mw = if p.lit { 0. } else { p.stats.get(Stat::Draw) };
            self.set_load(Device::Propulsion, id, mw);
        }
    }
    pub fn reset(&mut self) {
        self.tripped = false;
        self.overload = 0.;
    }
    pub fn solve(&mut self, dt: f32) {
        let faulted = |id: u16| {
            self.pods
                .iter()
                .any(|p| p.spec.id == id && p.fault.is_some())
        };
        let wants = |c: &Circuit| {
            c.requested
                && (matches!(c.device, Device::Light(_)) || !faulted(c.pod))
                && (!matches!(c.device, Device::Propulsion | Device::Boost)
                    || self.pods.iter().any(|p| p.spec.id == c.pod && p.terminal))
                && (c.device != Device::Boost
                    || self
                        .circuits
                        .iter()
                        .any(|p| p.pod == c.pod && p.device == Device::Propulsion && p.requested))
        };
        self.load = self
            .pods
            .iter()
            .filter(|p| p.connected)
            .map(|p| {
                self.circuits
                    .iter()
                    .filter(|c| c.pod == p.spec.id && wants(c))
                    .map(|c| c.mw)
                    .sum::<f32>()
            })
            .sum();
        let available = if self.supply && !self.tripped {
            self.capacity
        } else {
            0.
        };
        let mut deficit = (self.load - available).max(0.);
        let mut spare = (available - self.load).max(0.);

        for p in &mut self.pods {
            p.net = 0.;
            if !p.connected || available == 0. || !p.pack {
                continue;
            }
            if deficit > 0. {
                let out = deficit
                    .min(p.spec.discharge)
                    .min(p.charge / dt.max(crate::sim::DT));
                p.net = -out;
                deficit -= out;
            } else if spare > 0. {
                let fill = spare
                    .min(1.)
                    .min((p.spec.capacity - p.charge).max(0.) / dt.max(crate::sim::DT));
                p.net = fill;
                spare -= fill;
            }
        }
        if available > 0. && deficit > 0.001 {
            self.overload += dt;
            if self.overload >= 0.35 {
                self.tripped = true;
            }
        } else {
            self.overload = 0.;
        }
        let grid = self.supply && !self.tripped;

        for p in &mut self.pods {
            let local = !grid || !p.connected;
            let mut budget = if local {
                if p.pack {
                    p.spec.discharge.min(p.charge / dt.max(crate::sim::DT))
                } else {
                    0.
                }
            } else {
                f32::INFINITY
            };
            if local {
                p.net = 0.;
            }
            let mut drive_live = false;
            for c in self.circuits.iter_mut().filter(|c| c.pod == p.spec.id) {
                let allowed = match c.device {
                    Device::Propulsion => p.terminal,
                    Device::Rail | Device::Beam | Device::Pulse => p.terminal && !local,
                    Device::Boost => p.terminal && drive_live,
                    Device::Light(_) | Device::Guidance => true,
                    _ => p.terminal,
                } && (p.fault.is_none() || matches!(c.device, Device::Light(_)));
                // A tripped main breaker isolates high-draw drive loads until a manual reset.
                c.fed = c.requested
                    && allowed
                    && budget >= c.mw
                    && !(self.tripped && matches!(c.device, Device::Propulsion | Device::Boost));
                let boot = c.device.boot();
                c.up = match c.fed {
                    _ if boot == 0. => c.fed as u8 as f32,
                    true => (c.up + dt / boot).min(1.),
                    // A short gap does not take all of it.
                    false => (c.up - dt / COLD).max(0.),
                };
                c.live = c.fed && c.up >= 1.;
                if c.device == Device::Propulsion {
                    drive_live = c.live;
                }
                if local && c.fed {
                    budget -= c.mw;
                    p.net -= c.mw;
                }
            }
            p.charge = (p.charge + p.net * dt).clamp(0., p.spec.capacity);
        }
    }
}
fn collar(v: &mut Volume, z: i32) {
    for x in 58..135 {
        for y in 34..95 {
            let a = (x - 96i32).abs();
            let b = (y - 64i32).abs();
            let edge = a.max(b).max((a + b) * 7 / 10);
            if edge >= 20 && a + b <= 55 {
                v.rect(
                    [x, y, z - 2],
                    [x, y, z + 2],
                    match edge {
                        20 => 11,
                        21..=23 => 5,
                        24..=25 => 4,
                        _ => 2,
                    },
                );
            }
        }
    }
}
/// A dark board with rails, and an arm over the suit that hangs there.
fn rack(v: &mut Volume, (lo, hi): (IVec3, IVec3)) {
    v.rect(lo.into(), hi.into(), 3);
    for z in [lo.z, hi.z] {
        v.rect([lo.x, lo.y, z], [hi.x + 1, hi.y, z], 1);
    }
    let z = (lo.z + hi.z) / 2;
    v.rect([lo.x, hi.y + 1, lo.z], [lo.x + 13, hi.y + 1, hi.z], 1);
    v.rect([lo.x + 13, hi.y + 1, lo.z], [lo.x + 13, hi.y + 1, hi.z], 4);
    v.rect([lo.x + 4, hi.y + 1, z - 3], [lo.x + 10, hi.y + 1, z + 3], 11);
}
fn outfit(v: &mut Volume, s: PodSpec) {
    let z = s.battery().z;
    // Starboard removable battery casing and luminous identification stripe.
    v.rect([122, 53, z - 9], [132, 71, z + 9], 4);
    v.rect([121, 55, z - 8], [124, 69, z + 8], 5);
    for k in -2..3 {
        v.rect([120, 58, z + k * 3], [121, 66, z + k * 3 + 1], 11);
    }
    let z = s.socket;
    match s.role {
        Role::Weapons | Role::Nav | Role::Arm | Role::Drone | Role::Link | Role::Passenger => {
            unreachable!()
        }
        Role::Storage => {
            v.rect([117, 43, z - 17], [130, 80, z + 17], 3);
            for y in [48, 56, 64, 72] {
                v.rect([114, y, z - 14], [116, y + 4, z + 14], 5);
            }
        }
        Role::Bridge => {
            // A screen on the back of solid armor.
            v.rect([84, 41, 19], [108, 42, 22], 3);
            v.rect([66, 43, 25], [126, 86, 31], 0);
            v.rect([66, 43, 16], [126, 86, 23], 3);
            v.rect([66, 43, 24], [126, 86, 24], FEED);
            for x in [66, 78, 114, 126] {
                v.rect([x, 43, 23], [x + 1, 86, 26], 4)
            }
            v.rect([73, 36, 27], [119, 55, 35], 3);
            v.rect([76, 46, 35], [116, 55, 36], 4);
            v.rect([80, 46, 37], [111, 55, 37], 15);
            for x in [75, 115] {
                v.rect([x, 56, 29], [x + 2, 56, 31], 3);
            }
            rack(v, RACK);
        }
        Role::Distribution => {
            v.rect([61, 50, z - 23], [73, 78, z + 23], 3);
            v.rect([74, 51, 128], [74, 77, 172], 4);
            v.rect([75, 52, 130], [75, 75, 161], 16);
        }
        Role::Engine => {
            v.rect([73, 37, 281], [119, 86, 294], 3);
            v.rect([74, 53, 280], [118, 76, 281], 4);
            v.rect([80, 55, 279], [111, 74, 279], 17);
            for j in 0..6 {
                v.rect([76 + 7 * j, 40, 279], [79 + 7 * j, 51, 281], 9);
            }
        }
    }
}
/// Starboard T adapter and a separate, armored gun blister. Clear the old skin last.
fn branch(v: &mut Volume) {
    v.rect([128, 41, 127], [190, 87, 173], 3);
    v.rect([178, 31, 114], [244, 97, 186], 1);
    v.rect([183, 36, 119], [239, 92, 181], 0);
    for x in [144, 151, 173, 181] {
        v.rect([x, 40, 126], [x + 2, 88, 174], if x == 151 { 5 } else { 4 });
    }
    v.rect([119, 46, 132], [189, 82, 168], 0);
    v.rect([120, 44, 149], [188, 45, 151], 11);
    v.rect([189, 90, 136], [223, 92, 139], 7);
    v.rect([189, 90, 161], [223, 92, 164], 7);
    v.rect([199, 45, 174], [209, 68, 181], 5);
    v.rect([201, 50, 173], [207, 64, 173], 11);
    v.rect([238, 47, 122], [238, 88, 178], FEED);
    v.rect([239, 47, 122], [244, 88, 178], 3);
    v.rect([228, 36, 128], [240, 55, 172], 3);
    v.rect([227, 46, 134], [227, 55, 165], 18);
    v.rect([231, 56, 167], [233, 56, 169], 3);
    v.rect([67, 40, 150], [205, 40, 150], 9);
    v.rect([67, 40, 150], [67, 47, 150], 9);
}
