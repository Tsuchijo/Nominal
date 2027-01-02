//! The module catalog, read from the TOML files in modules/. See
//! modules/README.md for the format. Nothing here depends on the ship.
use glam::{IVec3, Vec3};
use serde::Deserialize;
use std::{collections::HashMap, ops::Deref, sync::OnceLock};
include!(concat!(env!("OUT_DIR"), "/modules.rs"));
pub const TILE: i32 = 64;

/// Declares a stat once: name in data files, label, unit, usual spread between
/// runs, and whether more is better.
macro_rules! stats {
    ($($id:ident $key:literal $label:literal $unit:literal $spread:literal $more:literal;)*) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum Stat { $($id),* }
        pub const STATS: &[StatInfo] = &[$(StatInfo {
            stat: Stat::$id, key: $key, label: $label, unit: $unit, spread: $spread, more: $more,
        }),*];
    };
}
pub struct StatInfo {
    pub stat: Stat,
    pub key: &'static str,
    pub label: &'static str,
    pub unit: &'static str,
    pub spread: f32,
    pub more: bool,
}
stats! {
    // Equipment on top of the voxel hull, which weighs 1 T per 8000 cells.
    Mass "mass" "MASS" "T" 0.12 false;
    // Divides the size and depth of cuts and hits.
    Toughness "toughness" "TOUGHNESS" "X" 0.15 true;
    Power "power" "OUTPUT" "MW" 0.15 true;
    Draw "draw" "DRAW" "MW" 0.12 false;
    // Pulse load of each shot.
    Shot "shot" "SHOT" "MW" 0.10 false;
    Battery "battery" "BATTERY" "MJ" 0.15 true;
    Discharge "discharge" "DISCHARGE" "MW" 0.10 true;
    // Waste heat when working flat out.
    Heat "heat" "HEAT" "MW" 0.18 false;
    // Heat rejected with 80 C coolant.
    Cooling "cooling" "COOLING" "MW" 0.15 true;
    Thrust "thrust" "THRUST" "KN" 0.12 true;
    // Force of one thruster cluster, sideways to its mount.
    Rcs "rcs" "RCS" "KN" 0.12 true;
    // Fuel-free torque from flywheels.
    Gyro "gyro" "GYRO" "KNM" 0.10 true;
    Fuel "fuel" "FUEL" "T" 0.08 true;
    // Fuel used when working flat out.
    Burn "burn" "BURN" "KG/S" 0.12 false;
    Rounds "rounds" "ROUNDS" "" 0.10 true;
    // Loose scrap its compactor takes.
    Scrap "scrap" "COMPACTOR" "T" 0.0 true;
    // How many rooms its life support keeps in air.
    Rooms "rooms" "AIR FOR" "ROOMS" 0.0 true;
    // Ice that a refinery melts, how much of it ends up as fuel, and how much it holds.
    Melt "melt" "MELTS" "T/MIN" 0.10 true;
    Yield "yield" "YIELD" "%" 0.03 true;
    Icebox "icebox" "ICE HOLD" "T" 0.0 true;
    // How much faster every drill of the ship gets, how far loose ore is pulled in from, and
    // how hard a gun cracks asteroids.
    Bits "bits" "DRILLS" "% UP" 0.10 true;
    Pull "pull" "REACH" "M" 0.10 true;
    Crack "crack" "CRACKING" "X" 0.10 true;
    // How much more it does to whatever the ship runs into.
    Ram "ram" "RAMMING" "X" 0.08 true;
    // How many circuits have a place on its panel.
    Breakers "breakers" "BREAKERS" "" 0.0 true;
}
const COUNT: usize = STATS.len();
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Stats([f32; COUNT]);
impl Stats {
    pub fn get(&self, s: Stat) -> f32 {
        self.0[s as usize]
    }
    pub fn set(&mut self, s: Stat, v: f32) {
        self.0[s as usize] = v
    }
}
fn hash(text: &str, run: u32, salt: u32) -> f32 {
    let mut h = 0x811c9dc5u32;
    let bytes = run.to_le_bytes().into_iter().chain(salt.to_le_bytes());
    for b in text.bytes().chain(bytes) {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
    h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    Medium,
    Large,
}
impl Size {
    pub fn name(self) -> &'static str {
        match self {
            Size::Small => "SMALL",
            Size::Medium => "MEDIUM",
            Size::Large => "LARGE",
        }
    }
    /// The places on a 64 cell face, and the largest thing that goes on each. They
    /// overlap, so it is either something large or several smaller things. `self` only
    /// decides which come first, so that slots in saved ships keep their numbers.
    fn layout(self, shape: Shape) -> [(i32, i32, Size); 7] {
        let [l, a, b] = [(0, 0, Size::Large), (-14, 0, Size::Medium), (14, 0, Size::Medium)];
        let [c, d, e, f] = [(-12, -12), (12, -12), (-12, 12), (12, 12)].map(|(x, y)| (x, y, Size::Small));
        match (self, shape) {
            (Size::Medium, Shape::Room) => [a, b, l, c, d, e, f],
            _ => [l, a, b, c, d, e, f],
        }
    }
}
/// What a module does. Behavior for each lives in ship.rs and systems.rs, and
/// is driven entirely by stats.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum System {
    #[default]
    None,
    Helm,
    Reactor,
    Engine,
    Battery,
    Railgun,
    Chaingun,
    Beam,
    Torpedo,
    /// High explosive rounds, one at a time.
    Autocannon,
    /// Heavy shells that burst into fragments. See torpedo.rs.
    Artillery,
    /// Burns off the surface from far away.
    Pulse,
    /// Slugs in volleys.
    Burstrail,
    /// A cloud of fragments for close by.
    Fragcannon,
    Tank,
    Rcs,
    Radiator,
    Evaporator,
    Solar,
    PointDefense,
    Floodlight,
    LifeSupport,
    Camera,
    /// The robot arm outside, and the desk it is worked from.
    Arm,
    ArmStation,
    /// The desk that works the guns outside.
    WeaponsStation,
    /// Where drones are kept, and the desk they are flown from.
    DroneBay,
    DroneStation,
    /// Screens on the walls, and seats to strap into.
    Viewing,
    /// Makes supplies out of metal and water in a hangar.
    Crafter,
    /// Turns ice into fuel. See refine.rs.
    Refinery,
    /// Where the repair bots live. See bots.rs.
    RepairStation,
    /// A surgeon in the wall. See medbay.rs.
    Medbay,
    /// Shows what is aboard, and what should be. See depot.rs.
    Depot,
    /// A power port on an inner wall, for tools and devices.
    Socket,
    /// Holds a fire extinguisher on an inner wall.
    Bracket,
    /// What a scan of another ship can tell. See scan.rs.
    LifeSensor,
    SystemSensor,
    DefenseSensor,
}
impl System {
    /// Small things that sit flat on an inner wall, at the places for them or anywhere
    /// in a plain room.
    pub fn flat(self) -> bool {
        matches!(self, System::Socket | System::Bracket)
    }
    /// Something a gunner aims.
    pub fn weapon(self) -> bool {
        matches!(
            self,
            System::Railgun
                | System::Chaingun
                | System::Beam
                | System::Torpedo
                | System::Autocannon
                | System::Artillery
                | System::Pulse
                | System::Burstrail
                | System::Fragcannon
        )
    }
    /// What a weapon is loaded with. None if it needs nothing.
    pub fn ammo(self) -> Option<&'static str> {
        match self {
            System::Railgun | System::Burstrail => Some("SLUGS"),
            System::Chaingun | System::Autocannon | System::Fragcannon => Some("SHELLS"),
            System::Torpedo => Some("TORPEDOES"),
            System::Artillery => Some("HEAVY SHELLS"),
            _ => None,
        }
    }
    /// Screens, guns and lamps have a fixed amount of room in the shader.
    pub fn limit(self) -> usize {
        match self {
            System::Helm | System::Arm | System::ArmStation => 1,
            System::WeaponsStation => 4,
            System::DroneStation | System::RepairStation | System::Crafter | System::Refinery | System::Depot | System::Medbay => 2,
            // As many as the desk has screens for.
            System::DroneBay => crate::camera::MOST,
            System::Reactor => 3,
            System::Engine => 8,
            System::Railgun | System::Floodlight => 4,
            // Shares its console screen with the guns.
            System::Torpedo | System::Beam => 2,
            System::Chaingun | System::Autocannon | System::Burstrail => 4,
            System::Artillery | System::Pulse | System::Fragcannon => 2,
            // As many as the helm can show, and some for the inside of a hangar.
            System::Camera => crate::camera::MOST + 4,
            _ => usize::MAX,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    /// Draws nothing by itself. Used by hardpoint equipment.
    #[default]
    None,
    Room,
    Tube,
    Shaft,
    Truss,
    /// A large bay without a front wall. Never holds air.
    Hangar,
    /// Large open structures of a station, which their fixtures draw. Nobody gets in.
    Works,
}
impl Shape {
    /// Cells from the tile center to the outer surface.
    pub fn surface(self) -> i32 {
        if matches!(self, Shape::Room | Shape::Hangar) {
            28
        } else {
            24
        }
    }
}
/// Only ports of the same class mate.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    Crew,
    /// Wide enough to float freight through.
    Cargo,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Port {
    pub tile: IVec3,
    pub dir: IVec3,
    pub class: Class,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hardpoint {
    pub tile: IVec3,
    pub dir: IVec3,
    /// Which of the slots on this face.
    pub slot: u16,
    pub size: Size,
    /// First free cell above the skin, from the tile's center cell.
    pub cell: IVec3,
}
/// Slot numbers from here on are on the inside of a wall. Their `dir` points
/// into the room, away from the wall.
pub const INSIDE: u16 = 8;
/// And from here on they are any place at all on the inside of a room: the cells
/// across and up from the middle of the wall. See `spot` and `at_spot`.
pub const FREE: u16 = 1000;
const SPAN: i32 = 32;
/// The slot number of a place on an inner wall.
pub fn spot(a: i32, b: i32) -> u16 {
    let n = |k: i32| (k.clamp(-SPAN, SPAN - 1) + SPAN) as u16;
    FREE + n(a) * 2 * SPAN as u16 + n(b)
}
/// And back again. None for a slot that is numbered some other way.
pub fn at_spot(slot: u16) -> Option<(i32, i32)> {
    let n = slot.checked_sub(FREE)? as i32;
    let (a, b) = (n / (2 * SPAN), n % (2 * SPAN));
    (a < 2 * SPAN).then_some((a - SPAN, b - SPAN))
}
/// From the middle of a tile to the first free cell at the wall of a room.
pub const WALL: i32 = 23;
/// Cells that something takes up.
pub type Block = (IVec3, IVec3);
/// From the middle of a tile to where equipment on a hangar wall stands.
const HANGAR_WALL: i32 = 24;
/// Half the width that a large hardpoint inside has room for.
pub const INDOORS: i32 = 22;
impl Hardpoint {
    pub fn inside(&self) -> bool {
        self.slot >= INSIDE
    }
}
/// Voxel shapes, drawn in order. Later ones overwrite earlier ones.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draw {
    /// Opposite corners, both included.
    #[serde(rename = "box")]
    pub rect: Option<[i32; 6]>,
    /// Center of the first end, and length along `axis`.
    pub drum: Option<[i32; 4]>,
    #[serde(default)]
    pub axis: Axis,
    /// Radius at each end.
    #[serde(default)]
    pub r: [f32; 2],
    /// Wall thickness. Solid when absent.
    pub wall: Option<f32>,
    pub m: String,
    /// Axes to reflect across, such as "x" or "xz".
    #[serde(default)]
    pub mirror: String,
    /// Copies, and the step between them.
    pub repeat: Option<[i32; 4]>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    #[default]
    Y,
    Z,
}
/// A block of places for loose items, with a tray under each.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Store {
    pub size: Size,
    pub at: [i32; 3],
    #[serde(default = "one")]
    pub count: [i32; 3],
    #[serde(default)]
    pub step: [i32; 3],
    /// Items here at launch.
    #[serde(default)]
    pub holds: Vec<String>,
    /// The one item that goes here. There is no tray then, so draw what holds it.
    pub only: Option<String>,
    /// It hangs on a bar: the way that faces from there, and to which side of the bar the
    /// grip is.
    pub hook: Option<[String; 2]>,
}
impl Store {
    pub fn hook(&self) -> Option<[IVec3; 2]> {
        let side = |n: &String| crate::parts::SIDES.iter().find(|s| s.0 == n).map(|s| s.1);
        let [out, grip] = self.hook.as_ref()?;
        Some([side(out)?, side(grip)?])
    }
    pub fn places(&self) -> i32 {
        self.count.iter().product()
    }
}
fn one() -> [i32; 3] {
    [1; 3]
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    id: String,
    name: String,
    group: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    system: System,
    #[serde(default)]
    shape: Shape,
    mount: Option<Size>,
    #[serde(default = "one")]
    size: [i32; 3],
    #[serde(default)]
    reserve: Vec<[i32; 3]>,
    #[serde(default)]
    ports: Vec<String>,
    #[serde(default)]
    clear: Vec<String>,
    hardpoints: Option<Vec<String>>,
    #[serde(default)]
    inside: Vec<String>,
    #[serde(default)]
    built: Vec<String>,
    #[serde(default)]
    fixed: bool,
    #[serde(default)]
    open: bool,
    #[serde(default)]
    retired: bool,
    locked: Option<String>,
    lot: Option<String>,
    #[serde(default)]
    odds: f32,
    #[serde(default)]
    fixtures: Vec<String>,
    pack: Option<[i32; 2]>,
    #[serde(default)]
    draw: Vec<Draw>,
    #[serde(default)]
    store: Vec<Store>,
    #[serde(default)]
    stats: HashMap<String, f32>,
    #[serde(default)]
    spread: HashMap<String, f32>,
    #[serde(default)]
    price: f32,
    #[serde(default)]
    cost: f32,
    core: Option<[i32; 6]>,
    hold: Option<[i32; 6]>,
    #[serde(default)]
    pile: Vec<[i32; 6]>,
    #[serde(default)]
    interior: bool,
    #[serde(default)]
    upright: bool,
    #[serde(default)]
    bulk: Vec<[i32; 6]>,
    #[serde(default)]
    keep: Vec<[i32; 6]>,
}
#[derive(Debug)]
pub struct Spec {
    pub id: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub note: &'static str,
    pub system: System,
    pub shape: Shape,
    /// Hardpoint size, for equipment that goes outside. None for hull modules.
    pub mount: Option<Size>,
    /// Enclosed tiles. These come first in `tiles`.
    pub size: IVec3,
    pub tiles: Vec<IVec3>,
    pub ports: Vec<Port>,
    /// Tiles that must stay empty: muzzle, exhaust or outer door.
    pub clear: Vec<IVec3>,
    pub hardpoints: Vec<Hardpoint>,
    /// Equipment that comes with it and cannot be taken out: ids and places.
    pub built: Vec<(String, Hardpoint)>,
    /// Never turned, because it acts along the ship's forward axis.
    pub fixed: bool,
    /// Crew can pass through.
    pub walkable: bool,
    /// Credits a salvage yard pays for it in working order, and the cells that
    /// have to be in one piece. Equipment counts whole.
    pub price: f32,
    /// Credits that the yard asks for a new one.
    pub cost: f32,
    pub core: Option<(IVec3, IVec3)>,
    /// Space in which magnets catch and hold loose scrap.
    pub hold: Option<(IVec3, IVec3)>,
    /// Where items are stacked: the corner, and how many of them along x, y and z. They stand on whatever is under y.
    pub piles: Vec<(IVec3, IVec3)>,
    /// Equipment that only goes inside: anywhere on the walls, floor or ceiling of a
    /// room, or if it is upright only on the walls, with its top towards the ceiling.
    pub interior: bool,
    pub upright: bool,
    /// What it takes up of the inside of a room, and what has to stay free of
    /// everything else so that somebody can use it.
    pub bulk: Vec<Block>,
    pub keep: Vec<Block>,
    /// Only for ships that already have it. Left out of the parts list.
    pub retired: bool,
    /// Who has to clear a crew before a yard sells it to them. See quarry.rs.
    pub locked: Option<String>,
    /// The empty unit on a station that this can move into, and how likely it is to turn
    /// up there, next to the others. See lots.rs.
    pub lot: Option<String>,
    pub odds: f32,
    pub fixtures: Vec<String>,
    pub pack: Option<[i32; 2]>,
    pub draw: Vec<(Draw, u8)>,
    pub store: Vec<Store>,
    /// Bounds of the drawn cells, for equipment.
    pub bounds: (IVec3, IVec3),
    base: Stats,
    spread: Stats,
}
impl Spec {
    /// Stats as built in a given run. Run 0 is the factory specification.
    pub fn stats(&self, run: u32) -> Stats {
        let mut out = self.base;
        if run > 0 {
            for (i, v) in out.0.iter_mut().enumerate() {
                // Two rolls, so most copies land near the middle.
                let r = hash(self.id, run, 2 * i as u32) + hash(self.id, run, 2 * i as u32 + 1);
                *v *= 1. + self.spread.0[i] * (r - 1.);
            }
        }
        out
    }
    /// A room that equipment can be placed in freely.
    pub fn roomy(&self) -> bool {
        self.shape == Shape::Room && self.walkable && self.fixtures.is_empty()
    }
    /// Equipment that can stand anywhere in one of those.
    pub fn fits_rooms(&self) -> bool {
        self.interior || self.indoors()
    }
    /// Whether people go in, but there is never any air.
    pub fn vacuum(&self) -> bool {
        self.shape == Shape::Hangar
    }
    /// Whether it can be pumped out with its doors shut.
    pub fn airlock(&self) -> bool {
        let locks = ["airlock", "cargo door", "bay lock"];
        self.fixtures.iter().any(|f| locks.contains(&f.as_str()))
    }
    /// Equipment that is also of use on the inside of a hangar, or only there.
    pub fn indoors(&self) -> bool {
        let wide = self.bounds.0.abs().max(self.bounds.1.abs());
        self.mount.is_some()
            && !self.upright
            && matches!(
                self.system,
                System::None
                    | System::Camera
                    | System::Floodlight
                    | System::Socket
                    | System::Bracket
                    | System::Tank
                    | System::Battery
                    | System::Crafter
                    | System::Refinery
            )
            && wide.x.max(wide.z) <= INDOORS
    }
    /// Only stations have these.
    pub fn civil(&self) -> bool {
        self.group == "STATION"
    }
    /// Whether a tile of a room, from its first one, has a ceiling at the height of
    /// one deck. The middle of a hall is open to the roof.
    pub fn roofed(&self, t: IVec3) -> bool {
        let edge = t.x == 0 || t.z == 0 || t.x == self.size.x - 1 || t.z == self.size.z - 1;
        self.shape != Shape::Room || self.size.y == 1 || t.y == 0 && edge
    }
    pub fn enclosed(&self) -> &[IVec3] {
        &self.tiles[..(self.size.element_product()) as usize]
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Module(u16);
impl Deref for Module {
    type Target = Spec;
    fn deref(&self) -> &Spec {
        &catalog().specs[self.0 as usize]
    }
}
impl std::fmt::Debug for Module {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.id)
    }
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemSpec {
    pub id: String,
    pub name: String,
    pub size: Size,
    /// Width in cells. Items are cubes.
    pub width: i32,
    pub mass: f32,
    pub color: [f32; 3],
    /// Weapons it reloads.
    #[serde(default)]
    pub feeds: Vec<System>,
    /// Rounds inside. Without a number it fills the weapon.
    pub rounds: Option<f32>,
    /// Refills the foam sprayer.
    #[serde(default)]
    pub foam: bool,
    /// A hull plate, which the repair tool takes apart. Worn on the back.
    #[serde(default)]
    pub plate: bool,
    /// Emergency life support, worn on the back and fitted to a power port.
    #[serde(default)]
    pub breather: bool,
    /// Puts out fires by itself. Worn and fitted like that, and refilled with foam.
    #[serde(default)]
    pub quencher: bool,
    /// A fresh tank for it.
    #[serde(default)]
    pub tank: bool,
    /// Refills its wire. Only stocked while copper takes any.
    #[serde(default)]
    pub wire: bool,
    /// Rounds for hand weapons.
    #[serde(default)]
    pub arms: bool,
    /// Patches somebody up, once.
    #[serde(default)]
    pub heals: bool,
    /// Emergency oxygen for whoever has no suit on.
    #[serde(default)]
    pub oxygen: bool,
    /// Blows a way through a wall.
    #[serde(default)]
    pub charge: bool,
    /// Made for asteroids rather than for walls.
    #[serde(default)]
    pub blast: bool,
    /// Who has to clear a crew before a shop sells it to them.
    pub locked: Option<String>,
    /// Boards up a doorway.
    #[serde(default)]
    pub seal: bool,
    /// Every ship leaves port with this many, if there is room.
    #[serde(default)]
    pub issue: usize,
    /// Small enough for a pocket.
    #[serde(default)]
    pub pocket: bool,
    /// How many of it a ship should have aboard, until the crew says otherwise at the
    /// depot. See depot.rs.
    #[serde(default)]
    pub keep: usize,
    /// A suit tool, which goes on the belt when taken.
    pub tool: Option<crate::sim::Tool>,
    /// Worn in a place of its own. See gear.rs.
    pub gear: Option<crate::gear::Gear>,
    /// An arm, or else a leg, that a surgeon can fit, and what it is made of.
    pub arm: Option<crate::body::Make>,
    pub leg: Option<crate::body::Make>,
}
impl ItemSpec {
    /// Whether it hangs on a power port.
    pub fn ported(&self) -> bool {
        self.breather || self.quencher
    }
}
/// The group of parts that only stations have. Just the workshop offers them.
pub const STATION: &str = "STATION";
pub struct Catalog {
    pub specs: Vec<Spec>,
    pub items: Vec<ItemSpec>,
    ids: HashMap<&'static str, Module>,
    /// Tells apart catalogs with different contents.
    pub print: u64,
    /// Group names in listing order.
    pub groups: Vec<&'static str>,
    /// Files or modules that could not be used, and why.
    pub errors: Vec<String>,
}
pub fn catalog() -> &'static Catalog {
    static ALL: OnceLock<Catalog> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut files: Vec<(String, String)> = FILES
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect();
        // A folder of extra modules, for trying things without rebuilding.
        if let Some(dir) = std::env::var_os("NOMINAL_MODULES") {
            let mut extra: Vec<_> = std::fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|f| f.path())
                .filter(|p| p.extension().is_some_and(|e| e == "toml"))
                .collect();
            extra.sort();
            for p in extra {
                if let Ok(text) = std::fs::read_to_string(&p) {
                    files.push((p.display().to_string(), text));
                }
            }
        }
        let mut all = Catalog::read(&files);
        all.print = files
            .iter()
            .fold(0, |h, f| crate::coop::mix(h, f.1.as_bytes()));
        all
    })
}
pub fn find(id: &str) -> Option<Module> {
    catalog().ids.get(id).copied()
}
/// For ids known to exist. Panics otherwise.
pub fn module(id: &str) -> Module {
    find(id).unwrap_or_else(|| panic!("no module {id}"))
}
pub fn all() -> impl Iterator<Item = Module> {
    (0..catalog().specs.len()).map(|i| Module(i as u16))
}
pub fn item(id: &str) -> Option<usize> {
    catalog().items.iter().position(|i| i.id == id)
}
/// Names used in the data for voxel materials. IDs match trace.wgsl.
pub fn material(name: &str) -> Option<u8> {
    Some(match name {
        "none" => 0,
        "white" => 1,
        "grey" => 2,
        "dark" => 3,
        "black" => 4,
        "orange" => 5,
        "lamp" => 6,
        "strip" => 7,
        "gloss" => 8,
        "copper" => 9,
        "glass" => 10,
        "mint" => 11,
        "exhaust" => 22,
        "flood" => 23,
        "radiator" => 24,
        "solar" => 25,
        "leaf" => 246,
        "ice" => 249,
        "metal" => 250,
        "rock" => 254,
        "gold" => 255,
        _ => return None,
    })
}
pub const FIXTURES: [&str; 44] = [
    "guild office",
    "refinery arm",
    "crafter arm",
    "bay crafter arm",
    "reactor unit",
    "life unit",
    "repair station",
    "medbay",
    "depot",
    "suit lockers",
    "weapons station",
    "helm",
    "command deck",
    "railgun",
    "tubes",
    "reactor",
    "large reactor",
    "drive",
    "bank",
    "windows",
    "cupola",
    "airlock",
    "cargo door",
    "scrubber",
    "lockers",
    "arm station",
    "drone station",
    "drone cradle",
    "viewing room",
    "bay lock",
    "concourse",
    "contract board",
    "shipyard desk",
    "buyer",
    "shop counter",
    "vacant",
    "fitting out",
    "bonded store",
    "compactor",
    "oxygen station",
    "yard bay",
    "fuel sphere",
    "solar array",
    "comms dish",
];
fn side(name: &str) -> Result<IVec3, String> {
    Ok(match name {
        "fore" => IVec3::NEG_Z,
        "aft" => IVec3::Z,
        "port" => IVec3::NEG_X,
        "starboard" => IVec3::X,
        "up" => IVec3::Y,
        "down" => IVec3::NEG_Y,
        _ => return Err(format!("unknown side {name:?}")),
    })
}
/// "side" or "side@x,y,z" for a tile other than the first.
fn face(text: &str) -> Result<(IVec3, IVec3), String> {
    let (name, tile) = text.split_once('@').unwrap_or((text, "0,0,0"));
    let n: Vec<i32> = tile
        .split(',')
        .map(|n| {
            n.trim()
                .parse()
                .map_err(|_| format!("bad tile in {text:?}"))
        })
        .collect::<Result<_, _>>()?;
    match n[..] {
        [x, y, z] => Ok((IVec3::new(x, y, z), side(name.trim())?)),
        _ => Err(format!("bad tile in {text:?}")),
    }
}
/// Any vector on the plane crossing `dir`. `b` is height unless dir is vertical.
pub fn across(dir: IVec3, t: i32, a: i32, b: i32) -> IVec3 {
    dir * t
        + if dir.y != 0 {
            IVec3::new(a, 0, b)
        } else {
            IVec3::new(dir.z.abs() * a, b, dir.x.abs() * a)
        }
}
/// Child tables win, key by key. `stats` and `spread` merge one level deeper.
fn inherit(parent: &toml::Table, child: &toml::Table) -> toml::Table {
    let mut out = parent.clone();
    for (k, v) in child {
        match (out.get_mut(k), v) {
            (Some(toml::Value::Table(a)), toml::Value::Table(b)) => {
                a.extend(b.iter().map(|(k, v)| (k.clone(), v.clone())))
            }
            _ => {
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}
fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}
fn stats(table: &HashMap<String, f32>, start: Stats) -> Result<Stats, String> {
    let mut out = start;
    for (k, v) in table {
        let info = STATS
            .iter()
            .find(|s| s.key == k)
            .ok_or_else(|| format!("unknown stat {k:?}"))?;
        if !v.is_finite() || *v < 0. {
            return Err(format!("{k} must be zero or more"));
        }
        out.set(info.stat, *v);
    }
    Ok(out)
}
fn build(raw: Raw) -> Result<Spec, String> {
    let size = IVec3::from(raw.size);
    if size.cmplt(IVec3::ONE).any() || size.element_product() > 48 {
        return Err("size must be 1 or more each way".into());
    }
    let hangar = raw.shape == Shape::Hangar;
    if size != IVec3::ONE && !hangar && !matches!(raw.shape, Shape::Room | Shape::Tube | Shape::Works) {
        return Err("only rooms, tubes, hangars and works can cover several tiles".into());
    }
    let hall = raw.shape == Shape::Room && (2..=4).contains(&size.y) && size.x > 2 && size.z > 2;
    if size.y != 1 && !hangar && !hall && raw.shape != Shape::Works {
        return Err("modules are one tile high, or up to four for rooms of 3 by 3 and up".into());
    }
    if raw.id.is_empty()
        || raw
            .id
            .contains(|c: char| c.is_whitespace() || "@#".contains(c))
    {
        return Err("id cannot contain spaces, @ or #".into());
    }
    if raw.mount.is_none() == (raw.shape == Shape::None) {
        return Err("give hull modules a shape, or equipment a mount".into());
    }
    let mut tiles = Vec::new();
    if raw.mount.is_none() {
        for z in 0..size.z {
            for y in 0..size.y {
                for x in 0..size.x {
                    tiles.push(IVec3::new(x, y, z));
                }
            }
        }
        for t in &raw.reserve {
            tiles.push((*t).into());
        }
    } else {
        tiles.push(IVec3::ZERO);
    }
    let mut ports = Vec::new();
    for text in &raw.ports {
        let (class, rest) = match text.split_once(':') {
            Some(("cargo", rest)) => (Class::Cargo, rest),
            Some(_) => return Err(format!("unknown port class in {text:?}")),
            None => (Class::Crew, text.as_str()),
        };
        let (tile, dir) = face(rest)?;
        if !tiles.contains(&tile) || tiles.contains(&(tile + dir)) {
            return Err(format!("port {text:?} is not on the outside"));
        }
        if class == Class::Cargo && (dir.y != 0 || raw.shape != Shape::Room) {
            return Err("cargo ports go on the sides of rooms".into());
        }
        ports.push(Port { tile, dir, class });
    }
    let clear: Vec<_> = raw
        .clear
        .iter()
        .map(|t| face(t).map(|(t, d)| t + d))
        .collect::<Result<_, _>>()?;
    // Unless told otherwise, every free outer face takes equipment.
    let mut faces: Vec<(IVec3, IVec3, Size)> = Vec::new();
    match (&raw.hardpoints, raw.mount) {
        (_, Some(_)) => {}
        (Some(list), _) => {
            for text in list {
                let (size, rest) = text
                    .split_once(' ')
                    .ok_or("write hardpoints as \"large up\"")?;
                let size = match size {
                    "small" => Size::Small,
                    "medium" => Size::Medium,
                    "large" => Size::Large,
                    _ => return Err(format!("unknown hardpoint size {size:?}")),
                };
                let (t, d) = face(rest)?;
                faces.push((t, d, size));
            }
        }
        (None, None) => {
            for &t in &tiles[..size.element_product() as usize] {
                for d in IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
                    if tiles.contains(&(t + d)) || clear.contains(&(t + d)) {
                        continue;
                    }
                    let size = match raw.shape {
                        Shape::Room if d.y != 0 => Size::Large,
                        Shape::Truss | Shape::Hangar => Size::Large,
                        _ => Size::Medium,
                    };
                    faces.push((t, d, size));
                }
            }
        }
    }
    // The end of a passage is as far out as the wall of a room.
    let surface = |t: IVec3, d: IVec3| match ports.iter().any(|p| (p.tile, p.dir) == (t, d)) {
        true => 28,
        false => raw.shape.surface(),
    };
    let mut hardpoints: Vec<_> = faces
        .into_iter()
        .flat_map(|(tile, dir, size)| {
            let out = surface(tile, dir) + 1;
            let all = size.layout(raw.shape).into_iter().enumerate();
            all.map(move |(i, (a, b, size))| Hardpoint {
                tile,
                dir,
                slot: i as u16,
                size,
                cell: across(dir, out, a, b),
            })
        })
        .collect();
    // How far the inner side of a wall is from the middle of its tile.
    let depth = match raw.shape {
        Shape::Hangar => HANGAR_WALL,
        Shape::Room => WALL,
        _ => 19,
    };
    for text in &raw.inside {
        let w: Vec<&str> = text.split_whitespace().collect();
        let [size, wall, a, b] = w[..] else {
            return Err(format!("write {text:?} as \"large port 0 0\""));
        };
        let (tile, out) = face(wall)?;
        let (Ok(a), Ok(b)) = (a.parse(), b.parse()) else {
            return Err(format!("{text:?} needs two whole numbers"));
        };
        if !tiles.contains(&tile) || tiles.contains(&(tile + out)) {
            return Err(format!("{text:?} is not on a wall"));
        }
        let dir = -out;
        let twins = hardpoints
            .iter()
            .filter(|h: &&Hardpoint| h.inside() && (h.tile, h.dir) == (tile, dir));
        hardpoints.push(Hardpoint {
            tile,
            dir,
            slot: INSIDE + twins.count() as u16,
            size: match size {
                "small" => Size::Small,
                "medium" => Size::Medium,
                "large" => Size::Large,
                _ => return Err(format!("unknown hardpoint size {size:?}")),
            },
            cell: across(dir, -depth, a, b),
        });
    }
    let mut built = Vec::new();
    for (k, text) in raw.built.iter().enumerate() {
        let w: Vec<&str> = text.split_whitespace().collect();
        let [id, wall, a, b] = w[..] else {
            return Err(format!("write {text:?} as \"CRAFTER aft 0 0\""));
        };
        let (tile, out) = face(wall)?;
        let (Ok(a), Ok(b)) = (a.parse(), b.parse()) else {
            return Err(format!("{text:?} needs two whole numbers"));
        };
        let place = Hardpoint {
            tile,
            dir: -out,
            // Out of the way of the numbers in saved ships.
            slot: u8::MAX as u16 - k as u16,
            size: Size::Large,
            cell: across(-out, -depth, a, b),
        };
        built.push((id.to_owned(), place));
    }
    for f in &raw.fixtures {
        if !FIXTURES.contains(&f.as_str()) {
            return Err(format!("unknown fixture {f:?}"));
        }
    }
    let mut draw = Vec::new();
    let mut bounds = (IVec3::MAX, IVec3::MIN);
    for d in raw.draw {
        let m = material(&d.m).ok_or_else(|| format!("unknown material {:?}", d.m))?;
        if d.rect.is_some() == d.drum.is_some() {
            return Err("each draw entry needs a box or a drum".into());
        }
        if d.repeat.is_some_and(|r| !(1..=64).contains(&r[0])) {
            return Err("repeat 1 to 64 times".into());
        }
        if m != 0 {
            for (lo, hi) in d.extents() {
                bounds = (bounds.0.min(lo), bounds.1.max(hi));
            }
        }
        draw.push((d, m));
    }
    for s in raw.store.iter().filter(|s| s.only.is_none()) {
        if s.count.iter().any(|n| !(1..=16).contains(n)) {
            return Err("store counts run from 1 to 16".into());
        }
        let half = slot_half(s.size);
        let end: IVec3 = IVec3::from(s.at) + (IVec3::from(s.count) - 1) * IVec3::from(s.step);
        let (a, b) = (IVec3::from(s.at).min(end), IVec3::from(s.at).max(end));
        bounds = (bounds.0.min(a - half - 1), bounds.1.max(b + half));
    }
    for s in raw.store.iter().filter(|s| s.hook.is_some()) {
        if s.only.is_none() || s.hook().is_none_or(|[a, b]| a.dot(b) != 0) {
            return Err("a hook is for one item, and needs two sides at a right angle".into());
        }
    }
    let mut piles = Vec::new();
    for p in &raw.pile {
        let (at, n) = (IVec3::from_slice(&p[..3]), IVec3::from_slice(&p[3..]));
        if n.cmplt(IVec3::ONE).any() || n.cmpgt(IVec3::splat(16)).any() {
            return Err("piles are 1 to 16 cubes each way".into());
        }
        let end = at + n * crate::press::CUBE - 1;
        // Like the space over magnets, the space over those does not have to be free.
        if raw.hold.is_none() {
            bounds = (bounds.0.min(at), bounds.1.max(end));
        }
        piles.push((at, n));
    }
    let block = |b: &[i32; 6]| -> Block {
        let (p, q) = (IVec3::from_slice(&b[..3]), IVec3::from_slice(&b[3..]));
        (p.min(q), p.max(q))
    };
    // Whatever is drawn or stored takes up room, and what the fixtures do is listed.
    let mut bulk: Vec<Block> = raw.bulk.iter().map(block).collect();
    let solid = draw.iter().filter(|(_, m)| *m != 0);
    bulk.extend(solid.flat_map(|(d, _)| d.extents()));
    for s in raw.store.iter().filter(|s| s.only.is_none()) {
        let (half, step) = (slot_half(s.size), IVec3::from(s.step));
        for k in 0..s.places() {
            let n = IVec3::from(s.count);
            let i = IVec3::new(k % n.x, k / n.x % n.y, k / n.x / n.y);
            let c = IVec3::from(s.at) + i * step;
            bulk.push((c - half - IVec3::Y, c + half));
        }
    }
    bulk.extend(
        piles
            .iter()
            .map(|(at, n)| (*at, *at + *n * crate::press::CUBE - 1)),
    );
    let keep: Vec<Block> = raw.keep.iter().map(block).collect();
    if raw.mount.is_some() {
        for (lo, hi) in &bulk {
            bounds = (bounds.0.min(*lo), bounds.1.max(*hi));
        }
        if raw.interior && bounds.0.abs().max(bounds.1.abs()).with_y(0).max_element() > WALL {
            return Err("too large for the inside of a room".into());
        }
        if bounds.0.y != 0 {
            return Err("equipment has to start at y = 0, on the skin".into());
        }
        let room = match raw.mount.unwrap() {
            Size::Small => 10,
            Size::Medium => 13,
            Size::Large => 200,
        };
        // Large equipment may overhang. The others share a face with neighbors.
        let (lo, hi) = (bounds.0.abs().max(bounds.1.abs()), room);
        if lo.x > hi || lo.z > hi {
            return Err(format!("too wide for its mount, keep within {hi} cells"));
        }
    }
    let span = |b: [i32; 6]| {
        let (p, q) = (IVec3::from_slice(&b[..3]), IVec3::from_slice(&b[3..]));
        (p.min(q), p.max(q))
    };
    let mut usual = Stats::default();
    for s in STATS {
        usual.set(s.stat, s.spread);
    }
    let mut plain = Stats::default();
    plain.set(Stat::Toughness, 1.);
    let base = stats(&raw.stats, plain)?;
    if base.get(Stat::Toughness) <= 0. {
        return Err("toughness must be above zero".into());
    }
    let spread = stats(&raw.spread, usual)?;
    if spread.0.iter().any(|s| *s >= 1.) {
        return Err("spread must be below 1".into());
    }
    Ok(Spec {
        id: leak(raw.id),
        name: leak(raw.name),
        group: leak(raw.group),
        note: leak(raw.note),
        system: raw.system,
        shape: raw.shape,
        mount: raw.mount,
        size,
        tiles,
        ports,
        clear,
        hardpoints,
        built,
        fixed: raw.fixed,
        price: raw.price,
        cost: if raw.price > 0. { raw.price } else { raw.cost },
        core: raw.core.map(span),
        hold: raw.hold.map(span),
        piles,
        walkable: !raw.open,
        interior: raw.interior,
        upright: raw.upright,
        bulk,
        keep,
        retired: raw.retired,
        locked: raw.locked,
        lot: raw.lot,
        odds: raw.odds,
        fixtures: raw.fixtures,
        pack: raw.pack,
        draw,
        store: raw.store,
        bounds,
        base,
        spread,
    })
}
/// Half width of the space kept for an item, not counting its tray.
pub fn slot_half(size: Size) -> i32 {
    match size {
        Size::Small => 5,
        Size::Medium => 9,
        Size::Large => 14,
    }
}
impl Draw {
    /// Each copy as (offset, reflection).
    pub fn copies(&self) -> Vec<(IVec3, IVec3)> {
        let [n, x, y, z] = self.repeat.unwrap_or([1, 0, 0, 0]);
        let mut flips = vec![IVec3::ONE];
        for (k, c) in ['x', 'y', 'z'].into_iter().enumerate() {
            if self.mirror.contains(c) {
                for mut f in flips.clone() {
                    f[k] = -1;
                    flips.push(f);
                }
            }
        }
        (0..n)
            .flat_map(|i| {
                flips
                    .iter()
                    .map(move |f| (IVec3::new(x, y, z) * i, *f))
                    .collect::<Vec<_>>()
            })
            .collect()
    }
    /// Unreflected bounds of one copy.
    pub fn span(&self) -> (IVec3, IVec3) {
        if let Some([a, b, c, d, e, f]) = self.rect {
            let (p, q) = (IVec3::new(a, b, c), IVec3::new(d, e, f));
            return (p.min(q), p.max(q));
        }
        let [x, y, z, len] = self.drum.unwrap_or_default();
        let r = self.r[0].max(self.r[1]).ceil() as i32;
        let axis = IVec3::AXES[self.axis as usize];
        let c = IVec3::new(x, y, z);
        let side = (IVec3::ONE - axis) * r;
        (c - side, c + side + axis * (len.max(1) - 1))
    }
    fn extents(&self) -> Vec<(IVec3, IVec3)> {
        let (lo, hi) = self.span();
        self.copies()
            .into_iter()
            .map(|(o, f)| {
                let (a, b) = ((lo + o) * f, (hi + o) * f);
                (a.min(b), a.max(b))
            })
            .collect()
    }
    /// Whether an unreflected cell inside `span` is filled.
    pub fn fills(&self, p: IVec3) -> bool {
        let Some([x, y, z, len]) = self.drum else {
            return true;
        };
        let k = self.axis as usize;
        let mut d = (p - IVec3::new(x, y, z)).as_vec3();
        let t = d[k] / (len.max(2) - 1) as f32;
        d[k] = 0.;
        let r = self.r[0] + (self.r[1] - self.r[0]) * t;
        let far = Vec3::length(d);
        far <= r + 0.3 && self.wall.is_none_or(|w| far > r - w)
    }
}
impl Catalog {
    /// Later files replace modules with the same id. Bad entries are skipped
    /// and reported, so one typo cannot take the game down.
    pub fn read(files: &[(String, String)]) -> Self {
        let mut errors = Vec::new();
        let mut order: Vec<String> = Vec::new();
        let mut tables: HashMap<String, (String, toml::Table)> = HashMap::new();
        let mut items: Vec<ItemSpec> = Vec::new();
        let mut groups: Vec<&'static str> = Vec::new();
        for (file, text) in files {
            let table = match text.parse::<toml::Table>() {
                Ok(t) => t,
                Err(e) => {
                    errors.push(format!("{file}: {e}"));
                    continue;
                }
            };
            for (key, list) in table {
                if key == "groups" {
                    // Optional listing order. Others follow as they turn up.
                    for g in list.as_array().into_iter().flatten() {
                        groups.extend(g.as_str().map(|g| leak(g.to_owned())));
                    }
                    continue;
                }
                let list = list.as_array().cloned().unwrap_or_default();
                match key.as_str() {
                    "module" => {
                        for t in list {
                            let id = t.get("id").and_then(|v| v.as_str()).map(str::to_owned);
                            let (Some(id), toml::Value::Table(t)) = (id, t) else {
                                errors.push(format!("{file}: a module has no id"));
                                continue;
                            };
                            if !tables.contains_key(&id) {
                                order.push(id.clone());
                            } else if tables[&id].0 == *file {
                                errors.push(format!("{file}: {id} appears twice"));
                            }
                            tables.insert(id, (file.clone(), t));
                        }
                    }
                    "item" => {
                        for t in list {
                            match t.try_into::<ItemSpec>() {
                                Ok(i) if i.width <= 2 * slot_half(i.size) => {
                                    items.retain(|o| o.id != i.id);
                                    items.push(i)
                                }
                                Ok(i) => errors.push(format!("{file}: {} is too wide", i.id)),
                                Err(e) => errors.push(format!("{file}: {e}")),
                            }
                        }
                    }
                    _ => errors.push(format!("{file}: unknown section {key:?}")),
                }
            }
        }
        let mut specs = Vec::new();
        let mut ids = HashMap::new();
        for id in order {
            let file = &tables[&id].0;
            let spec = Self::resolve(&tables, &id, 0)
                .and_then(|t| t.try_into::<Raw>().map_err(|e| e.to_string()))
                .and_then(build)
                .and_then(|s| {
                    let holds = s.store.iter().flat_map(|s| s.holds.iter().chain(&s.only));
                    for h in holds {
                        if !items.iter().any(|i| i.id == *h) {
                            return Err(format!("unknown item {h:?}"));
                        }
                    }
                    Ok(s)
                });
            match spec {
                Ok(s) => {
                    if !groups.contains(&s.group) {
                        groups.push(s.group);
                    }
                    ids.insert(s.id, Module(specs.len() as u16));
                    specs.push(s);
                }
                Err(e) => errors.push(format!("{file}: {id}: {e}")),
            }
        }
        groups.retain(|g| specs.iter().any(|s: &Spec| s.group == *g && (!s.retired || *g == STATION)));
        Self {
            specs,
            items,
            ids,
            print: 0,
            groups,
            errors,
        }
    }
    fn resolve(
        all: &HashMap<String, (String, toml::Table)>,
        id: &str,
        depth: usize,
    ) -> Result<toml::Table, String> {
        let (_, own) = all.get(id).ok_or_else(|| format!("no module {id:?}"))?;
        let mut own = own.clone();
        let Some(like) = own.remove("like") else {
            return Ok(own);
        };
        if depth > 8 {
            return Err("inherits from itself".into());
        }
        let like = like.as_str().ok_or("like must be a module id")?;
        Ok(inherit(&Self::resolve(all, like, depth + 1)?, &own))
    }
}
