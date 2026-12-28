//! A ship design: hull modules on a tile grid, and equipment on their
//! hardpoints. Knows where things may go, but nothing about voxels.
pub use crate::modules::{across, TILE};
use crate::modules::{find, slot_half, Class, Hardpoint, Module, Port, Stat, Store, System, CASES};
use glam::{IVec3, Mat3, Quat, Vec3};
use std::collections::HashMap;
/// The largest ship, in tiles. The hull volume is exactly this big.
pub const GRID: IVec3 = IVec3::new(7, 7, 8);
/// Inclusive box of cells.
pub type Bounds = (IVec3, IVec3);
/// Every right-angled orientation of a hull module.
pub const TURNS: u8 = 24;
/// Orientations 0 to 3 are quarter turns about +Y, and one turn takes -Z to -X.
/// Each further group of four tips the module over after that turn.
pub fn rotate(p: IVec3, rot: u8) -> IVec3 {
    let p = (0..rot % 4).fold(p, |p, _| IVec3::new(p.z, p.y, -p.x));
    match rot / 4 {
        1 => IVec3::new(p.x, -p.z, p.y),
        2 => IVec3::new(p.x, p.z, -p.y),
        3 => IVec3::new(p.x, -p.y, -p.z),
        4 => IVec3::new(-p.y, p.x, p.z),
        5 => IVec3::new(p.y, -p.x, p.z),
        _ => p,
    }
}
/// Right-angled rotation, as the images of X, Y and Z.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Basis(pub [IVec3; 3]);
impl Basis {
    pub fn of(rot: u8) -> Self {
        Self(IVec3::AXES.map(|a| rotate(a, rot)))
    }
    pub fn quat(&self) -> Quat {
        let [x, y, z] = self.0.map(|a| a.as_vec3());
        Quat::from_mat3(&Mat3::from_cols(x, y, z)).normalize()
    }
    /// Stands equipment on a face, then spins it about the face normal.
    pub fn mount(dir: IVec3, turns: u8) -> Self {
        let mut x = across(dir, 0, 1, 0);
        for _ in 0..turns % 4 {
            x = x.cross(dir);
        }
        Self([x, dir, x.cross(dir)])
    }
    pub fn apply(&self, p: IVec3) -> IVec3 {
        self.0[0] * p.x + self.0[1] * p.y + self.0[2] * p.z
    }
    pub fn vector(&self, p: Vec3) -> Vec3 {
        self.0[0].as_vec3() * p.x + self.0[1].as_vec3() * p.y + self.0[2].as_vec3() * p.z
    }
}
fn overlap(a: Bounds, b: Bounds) -> bool {
    a.0.cmple(b.1).all() && b.0.cmple(a.1).all()
}
/// Center cell of a tile.
pub fn middle(tile: IVec3) -> IVec3 {
    tile * TILE + TILE / 2
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub module: Module,
    pub at: IVec3,
    /// Orientation, 0 to 23. See `rotate`.
    pub rot: u8,
    /// Which run it was built in, deciding its stats. 0 is factory spec.
    pub run: u32,
    /// Cases of each kind in `CASES`. None is what the module comes with.
    pub stock: Option<[u8; 3]>,
}
impl Part {
    pub fn new(id: &str, at: [i32; 3], rot: u8) -> Self {
        Self {
            module: crate::modules::module(id),
            at: at.into(),
            rot,
            run: 0,
            stock: None,
        }
    }
    /// How many cases of each kind a magazine carries.
    pub fn cases(&self) -> [u8; 3] {
        self.stock.unwrap_or_else(|| {
            let held = |id: &str| {
                let holds = self.module.store.iter().flat_map(|s| &s.holds);
                holds.filter(|h| *h == id).count() as u8
            };
            CASES.map(held)
        })
    }
    /// One more case of kind `k`, in place of whatever there is most of.
    pub fn restock(&mut self, k: usize) {
        let mut n = self.cases();
        let room: i32 = self.module.store.iter().map(Store::places).sum();
        if n.iter().map(|n| *n as i32).sum::<i32>() >= room {
            let most = (0..3).filter(|i| *i != k).max_by_key(|&i| n[i]).unwrap();
            if n[most] == 0 {
                return;
            }
            n[most] -= 1;
        }
        n[k] += 1;
        self.stock = Some(n);
    }
    pub fn shifted(self, by: IVec3) -> Self {
        Self {
            at: self.at + by,
            ..self
        }
    }
    fn turn(self, t: IVec3) -> IVec3 {
        self.at + rotate(t, self.rot)
    }
    pub fn tiles(self) -> impl Iterator<Item = IVec3> {
        let m = self.module;
        (0..m.tiles.len()).map(move |i| self.turn(m.tiles[i]))
    }
    pub fn ports(self) -> impl Iterator<Item = Port> {
        let m = self.module;
        (0..m.ports.len()).map(move |i| Port {
            tile: self.turn(m.ports[i].tile),
            dir: rotate(m.ports[i].dir, self.rot),
            ..m.ports[i]
        })
    }
    pub fn clear(self) -> impl Iterator<Item = IVec3> {
        let m = self.module;
        (0..m.clear.len()).map(move |i| self.turn(m.clear[i]))
    }
    pub fn hardpoints(self) -> impl Iterator<Item = Hardpoint> {
        let m = self.module;
        (0..m.hardpoints.len()).map(move |i| self.place(m.hardpoints[i]))
    }
    fn place(self, h: Hardpoint) -> Hardpoint {
        Hardpoint {
            tile: self.turn(h.tile),
            dir: rotate(h.dir, self.rot),
            cell: rotate(h.cell, self.rot),
            ..h
        }
    }
    /// Equipment that comes with it.
    pub fn built(self) -> impl Iterator<Item = (Gear, Hardpoint)> {
        let m = self.module;
        (0..m.built.len()).filter_map(move |i| {
            let (id, h) = &m.built[i];
            let h = self.place(*h);
            let g = Gear {
                module: find(id)?,
                tile: h.tile,
                dir: h.dir,
                slot: h.slot,
                turn: 0,
                run: 0,
            };
            Some((g, h))
        })
    }
}
/// Equipment on one hardpoint.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gear {
    pub module: Module,
    pub tile: IVec3,
    pub dir: IVec3,
    pub slot: u8,
    pub turn: u8,
    pub run: u32,
}
impl Gear {
    pub fn basis(&self) -> Basis {
        Basis::mount(self.dir, self.turn)
    }
    /// On the inner side of a hangar wall.
    pub fn inside(&self) -> bool {
        self.slot >= crate::modules::INSIDE
    }
    pub fn bounds(&self, h: &Hardpoint) -> Bounds {
        let at = middle(self.tile) + h.cell;
        let b = self.basis();
        let (p, q) = (
            b.apply(self.module.bounds.0) + at,
            b.apply(self.module.bounds.1) + at,
        );
        (p.min(q), p.max(q))
    }
}
/// Two mated ports. `tile` is on the negative side and `dir` is +X, +Y or +Z.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Joint {
    pub tile: IVec3,
    pub dir: IVec3,
    pub parts: (usize, usize),
    pub class: Class,
    /// Crew can pass. False when either side is a bare truss.
    pub open: bool,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Design {
    pub parts: Vec<Part>,
    pub gear: Vec<Gear>,
}
impl Default for Design {
    fn default() -> Self {
        Self {
            parts: vec![Part::new("COMMAND_DECK", [0; 3], 0)],
            gear: Vec::new(),
        }
    }
}
const LARGE: &str = "SHIP WOULD BE TOO LARGE";
const LONELY: &str = "NO MATCHING PORT";
impl Design {
    pub fn owners(&self) -> HashMap<IVec3, usize> {
        self.parts
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.tiles().map(move |t| (t, i)))
            .collect()
    }
    pub fn joints(&self) -> Vec<Joint> {
        let owners = self.owners();
        let mut out = Vec::new();
        for (i, p) in self.parts.iter().enumerate() {
            for a in p.ports().filter(|a| a.dir.element_sum() > 0) {
                let next = a.tile + a.dir;
                let Some(&j) = owners.get(&next) else {
                    continue;
                };
                let q = self.parts[j];
                let mate = Port {
                    tile: next,
                    dir: -a.dir,
                    class: a.class,
                };
                if q.ports().any(|b| b == mate) {
                    out.push(Joint {
                        tile: a.tile,
                        dir: a.dir,
                        parts: (i, j),
                        class: a.class,
                        open: p.module.walkable && q.module.walkable,
                    });
                }
            }
        }
        out
    }
    pub fn hardpoint(&self, g: &Gear) -> Option<Hardpoint> {
        self.parts
            .iter()
            .flat_map(|p| p.hardpoints())
            .find(|h| (h.tile, h.dir, h.slot) == (g.tile, g.dir, g.slot))
    }
    /// Equipment that comes with the parts, whether anybody wants it or not.
    pub fn built(&self) -> impl Iterator<Item = (Gear, Hardpoint)> + '_ {
        self.parts.iter().flat_map(|p| p.built())
    }
    fn boxes(&self) -> Vec<Bounds> {
        self.gear
            .iter()
            .filter_map(|g| Some((*g, self.hardpoint(g)?)))
            .chain(self.built())
            .map(|(g, h)| g.bounds(&h))
            .collect()
    }
    /// Lowest and highest tile touched by anything.
    pub fn bounds(&self) -> Bounds {
        if self.parts.is_empty() {
            return (IVec3::ZERO, IVec3::ZERO);
        }
        let tiles = self.parts.iter().flat_map(|p| p.tiles());
        let gear = self
            .boxes()
            .into_iter()
            .flat_map(|(a, b)| [a, b])
            .map(|c| c.div_euclid(IVec3::splat(TILE)));
        tiles
            .chain(gear)
            .fold((IVec3::MAX, IVec3::MIN), |(a, b), t| (a.min(t), b.max(t)))
    }
    /// Bounds of the hull alone, for decks and framing the view.
    pub fn core(&self) -> Bounds {
        self.parts
            .iter()
            .flat_map(|p| p.tiles())
            .fold((IVec3::MAX, IVec3::MIN), |(a, b), t| (a.min(t), b.max(t)))
    }
    /// Tile offset that centers the design in the hull volume.
    pub fn offset(&self) -> IVec3 {
        let (lo, hi) = self.bounds();
        (GRID - (hi - lo + 1)) / 2 - lo
    }
    pub fn modules(&self) -> impl Iterator<Item = Module> + '_ {
        let gear = self.gear.iter().map(|g| g.module);
        self.parts.iter().map(|p| p.module).chain(gear)
    }
    pub fn count(&self, module: Module) -> usize {
        self.modules().filter(|m| *m == module).count()
    }
    pub fn with(&self, system: System) -> usize {
        self.modules().filter(|m| m.system == system).count()
    }
    /// Weapons on the hull.
    fn armed(&self) -> usize {
        let all = self.gear.iter().filter(|g| g.module.system.weapon());
        all.count()
    }
    fn allows(&self, m: Module) -> Result<(), &'static str> {
        if self.with(m.system) >= m.system.limit() {
            return Err("NO MORE OF THIS KIND ALLOWED");
        }
        // Each has a screen and a key at the weapons station.
        if m.mount.is_some() && m.system.weapon() && self.armed() >= crate::camera::MOST {
            return Err("SIX WEAPONS IS THE MOST");
        }
        Ok(())
    }
    fn small_enough(&self) -> bool {
        let (lo, hi) = self.bounds();
        (hi - lo).cmplt(GRID).all()
    }
    pub fn fits(&self, part: Part) -> Result<(), &'static str> {
        self.allows(part.module)?;
        if part.module.mount.is_some() {
            return Err("THIS GOES ON A HARDPOINT");
        }
        if part.module.fixed && part.rot != 0 {
            return Err("THIS PART ONLY FACES FORWARD");
        }
        let owners = self.owners();
        if part.tiles().any(|t| owners.contains_key(&t)) {
            return Err("NOT ENOUGH ROOM HERE");
        }
        let solid = |t: IVec3| (middle(t) - 28, middle(t) + 28);
        let whole = |t: IVec3| (middle(t) - 32, middle(t) + 31);
        let boxes = self.boxes();
        if part.clear().any(|t| owners.contains_key(&t))
            || self
                .parts
                .iter()
                .flat_map(|p| p.clear())
                .any(|t| part.tiles().any(|q| q == t))
            || part
                .clear()
                .any(|t| boxes.iter().any(|b| overlap(*b, whole(t))))
        {
            return Err("BLOCKS A MUZZLE, EXHAUST OR OUTER DOOR");
        }
        if part.tiles().any(|t| {
            self.gear.iter().any(|g| !g.inside() && g.tile + g.dir == t)
                || boxes.iter().any(|b| overlap(*b, solid(t)))
        }) {
            return Err("EQUIPMENT IS IN THE WAY");
        }
        let mut next = self.clone();
        next.parts.push(part);
        if !next.small_enough() {
            return Err(LARGE);
        }
        let port = |g: &&Gear| g.module.system == System::Socket;
        if next.gear.iter().filter(port).any(|g| next.doorway(g)) {
            return Err("A POWER PORT IS IN THE WAY");
        }
        let me = self.parts.len();
        if !self.parts.is_empty()
            && !next
                .joints()
                .iter()
                .any(|j| j.parts.0 == me || j.parts.1 == me)
        {
            return Err(LONELY);
        }
        Ok(())
    }
    /// Whether the doors of a part that is about to be added keep the air in: a hangar
    /// is open to space, so only a room that can be pumped out may lead to it. Ships
    /// saved before this rule still load.
    pub fn sealed(&self, part: Part) -> Result<(), &'static str> {
        let mut next = self.clone();
        next.parts.push(part);
        let me = self.parts.len();
        for j in next.joints().iter().filter(|j| j.open) {
            let (a, b) = j.parts;
            if a != me && b != me {
                continue;
            }
            let (a, b) = (next.parts[a].module, next.parts[b].module);
            if a.vacuum() && !b.airlock() || b.vacuum() && !a.airlock() {
                return Err(match part.module.vacuum() {
                    true => "OPEN TO SPACE. PUT IT ON A BAY LOCK",
                    false => "THAT ROOM IS OPEN TO SPACE. PUT A BAY LOCK HERE",
                });
            }
        }
        Ok(())
    }
    /// Whether another part is docked where equipment stands inside.
    fn doorway(&self, g: &Gear) -> bool {
        let out = -g.dir;
        let faces = |j: Joint| [(j.tile, j.dir), (j.tile + j.dir, -j.dir)];
        self.joints()
            .into_iter()
            .flat_map(faces)
            .any(|f| f == (g.tile, out))
    }
    pub fn fits_gear(&self, g: Gear) -> Result<(), &'static str> {
        self.allows(g.module)?;
        let Some(size) = g.module.mount else {
            return Err("THIS DOCKS TO A PORT");
        };
        let h = self.hardpoint(&g).ok_or("NO HARDPOINT HERE")?;
        let host = self.parts.iter().find(|p| p.tiles().any(|t| t == g.tile));
        if g.module.system.weapon()
            && g.module.stats(0).get(Stat::Rounds) > 0.
            && !host.is_some_and(|p| p.module.walkable)
        {
            return Err("NEEDS A ROOM BEHIND IT TO LOAD FROM");
        }
        if size > h.size {
            return Err("NEEDS A LARGER HARDPOINT");
        }
        if self
            .gear
            .iter()
            .any(|o| (o.tile, o.dir, o.slot) == (g.tile, g.dir, g.slot))
        {
            return Err("HARDPOINT IN USE");
        }
        let own = g.bounds(&h);
        if g.inside() && !g.module.indoors() {
            return Err("THIS ONLY WORKS OUTSIDE");
        }
        let socket = g.module.system == System::Socket;
        if socket && !g.inside() {
            return Err("THIS GOES ON A WALL INSIDE A ROOM");
        }
        let bay = host.is_some_and(|p| p.module.shape == crate::modules::Shape::Hangar);
        if g.inside() && !bay && !socket {
            return Err("ONLY POWER PORTS GO INSIDE A ROOM");
        }
        if socket && self.doorway(&g) {
            return Err("THERE IS A DOOR IN THIS WALL");
        }
        let owners = self.owners();
        let outside = !g.inside();
        if outside
            && (owners.contains_key(&(g.tile + g.dir))
                || owners
                    .keys()
                    .any(|&t| t != g.tile && overlap(own, (middle(t) - 28, middle(t) + 28))))
        {
            return Err("THE HULL IS IN THE WAY");
        }
        if self.boxes().iter().any(|b| overlap(own, *b)) {
            return Err("OTHER EQUIPMENT IS IN THE WAY");
        }
        if outside
            && self
                .parts
                .iter()
                .flat_map(|p| p.clear())
                .any(|t| overlap(own, (middle(t) - 32, middle(t) + 31)))
        {
            return Err("BLOCKS A MUZZLE, EXHAUST OR OUTER DOOR");
        }
        let mut next = self.clone();
        next.gear.push(g);
        if !next.small_enough() {
            return Err(LARGE);
        }
        Ok(())
    }
    /// Take out a hull module and whatever was mounted on it.
    pub fn remove(&mut self, i: usize) {
        let p = self.parts.remove(i);
        self.gear.retain(|g| !p.tiles().any(|t| t == g.tile));
    }
    /// Parts joined to the bridge, directly or through others.
    pub fn attached(&self) -> Vec<bool> {
        let mut seen: Vec<bool> = self
            .parts
            .iter()
            .map(|p| p.module.system == System::Helm)
            .collect();
        let joints = self.joints();
        loop {
            let mut grew = false;
            for j in &joints {
                let (a, b) = j.parts;
                if seen[a] != seen[b] {
                    seen[a] = true;
                    seen[b] = true;
                    grew = true;
                }
            }
            if !grew {
                return seen;
            }
        }
    }
    pub fn ready(&self) -> Result<(), &'static str> {
        for (system, why) in [
            (System::Helm, "ADD A COMMAND DECK"),
            (System::Reactor, "ADD A REACTOR"),
            (System::Engine, "ADD AN ENGINE"),
        ] {
            if self.with(system) == 0 {
                return Err(why);
            }
        }
        if self.attached().contains(&false) {
            return Err("RECONNECT THE LOOSE PARTS");
        }
        // The old one-tile bridge has a view of its own.
        let blind = |p: &Part| p.module.fixtures.iter().any(|f| *f == "command deck");
        if self.with(System::Camera) == 0 && self.parts.iter().any(blind) {
            return Err("ADD A CAMERA SO THE PILOT CAN SEE");
        }
        if self.armed() > 0 && self.with(System::WeaponsStation) == 0 {
            return Err("ADD A WEAPONS STATION TO WORK THE GUNS");
        }
        Ok(())
    }
    /// One line per module: id, tile, orientation, run, and for a magazine its
    /// cases of slugs, shells and torpedoes. Equipment follows as
    /// @id, tile, side, slot, quarter turns, run.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        for p in &self.parts {
            let t = p.at;
            out += &format!(
                "{} {} {} {} {} {}",
                p.module.id, t.x, t.y, t.z, p.rot, p.run
            );
            if let Some([a, b, c]) = p.stock {
                out += &format!(" {a},{b},{c}");
            }
            out.push('\n');
        }
        for g in &self.gear {
            let t = g.tile;
            let side = SIDES.iter().find(|s| s.1 == g.dir).unwrap().0;
            out += &format!(
                "@{} {} {} {} {side} {} {} {}\n",
                g.module.id, t.x, t.y, t.z, g.slot, g.turn, g.run
            );
        }
        out
    }
    /// Rejects anything the editor itself could not have produced, since the
    /// assembler relies on those rules. Loose parts are allowed.
    pub fn from_text(text: &str) -> Option<Self> {
        Self::read(text).filter(|d| d.with(System::Helm) == 1)
    }
    /// The same, for something that nobody flies.
    pub fn read(text: &str) -> Option<Self> {
        let mut out = Self {
            parts: Vec::new(),
            gear: Vec::new(),
        };
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let w: Vec<&str> = line.split_whitespace().collect();
            let tile = |i: usize| -> Option<IVec3> {
                let n = |k: usize| {
                    let n = w.get(i + k)?.parse::<i32>().ok()?;
                    (n.abs() < 1000).then_some(n)
                };
                Some(IVec3::new(n(0)?, n(1)?, n(2)?))
            };
            let turns = |i: usize, n: u8| w.get(i)?.parse::<u8>().ok().filter(|t| *t < n);
            // Older files have no run.
            let run = |i: usize| w.get(i).map_or(Some(0), |n| n.parse::<u32>().ok());
            if let Some(id) = w[0].strip_prefix('@') {
                let g = Gear {
                    module: find(id)?,
                    tile: tile(1)?,
                    dir: SIDES.iter().find(|s| Some(&s.0) == w.get(4))?.1,
                    slot: w.get(5)?.parse().ok()?,
                    turn: turns(6, 4)?,
                    run: run(7)?,
                };
                // Hangars used to have places where their machines are now.
                let bay = |p: &&Part| p.module.shape == crate::modules::Shape::Hangar;
                let mut bays = out.parts.iter().filter(bay);
                let gone = g.inside() && out.hardpoint(&g).is_none();
                if gone && bays.any(|p| p.tiles().any(|t| t == g.tile)) {
                    continue;
                }
                out.fits_gear(g).ok()?;
                out.gear.push(g);
            } else {
                let part = Part {
                    module: find(w[0])?,
                    at: tile(1)?,
                    rot: turns(4, TURNS)?,
                    run: run(5)?,
                    stock: match w.get(6) {
                        None => None,
                        Some(n) => {
                            let n: Option<Vec<u8>> = n.split(',').map(|n| n.parse().ok()).collect();
                            Some(<[u8; 3]>::try_from(n?).ok()?)
                        }
                    },
                };
                let room: i32 = part.module.store.iter().map(Store::places).sum();
                let full = part.cases().iter().map(|n| *n as i32).sum::<i32>() > room;
                if part.stock.is_some() && (part.module.system != System::Magazine || full) {
                    return None;
                }
                match out.fits(part) {
                    Ok(()) | Err(LONELY) => out.parts.push(part),
                    Err(_) => return None,
                }
            }
        }
        Some(out)
    }
}
/// Side names in ship axes, for saved designs.
pub const SIDES: [(&str, IVec3); 6] = [
    ("fore", IVec3::NEG_Z),
    ("aft", IVec3::Z),
    ("port", IVec3::NEG_X),
    ("starboard", IVec3::X),
    ("up", IVec3::Y),
    ("down", IVec3::NEG_Y),
];
/// Storage places of a module, in its own cells: center, size and first item.
pub fn slots(m: Module) -> Vec<(IVec3, crate::modules::Size, Option<usize>)> {
    let mut out = Vec::new();
    for s in &m.store {
        let mut holds = s.holds.iter();
        for z in 0..s.count[2] {
            for y in 0..s.count[1] {
                for x in 0..s.count[0] {
                    out.push((
                        IVec3::from(s.at) + IVec3::new(x, y, z) * IVec3::from(s.step),
                        s.size,
                        holds
                            .next()
                            .and_then(|h| crate::modules::item(h))
                            // Spools are of no use while copper is free.
                            .filter(|i| {
                                crate::weld::WIRE_USE > 0
                                    || !crate::modules::catalog().items[*i].wire
                            }),
                    ));
                }
            }
        }
    }
    out
}
/// Tray under a slot, as an inclusive box.
pub fn tray(center: IVec3, size: crate::modules::Size) -> Bounds {
    let h = slot_half(size);
    (
        center - IVec3::new(h, h + 1, h),
        center + IVec3::new(h, -h - 1, h),
    )
}
/// Ships that the yard sells.
pub const PRESETS: [(&str, &str); 4] = [HULLS[6], HULLS[2], HULLS[7], HULLS[3]];
/// Every ship there is a plan of. The ones nobody sells any more still turn up as
/// wrecks.
pub const HULLS: [(&str, &str); 8] = [
    ("SCOUT", include_str!("../ships/scout.txt")),
    ("RING RUNNER", include_str!("../ships/ring_runner.txt")),
    ("GUNSHIP", include_str!("../ships/gunship.txt")),
    ("FREIGHTER", include_str!("../ships/freighter.txt")),
    ("COMPASS", include_str!("../ships/compass.txt")),
    ("RAIDER", include_str!("../ships/raider.txt")),
    ("SALVAGE TUG", include_str!("../ships/tug.txt")),
    ("DRONE SHIP", include_str!("../ships/drone_ship.txt")),
];
