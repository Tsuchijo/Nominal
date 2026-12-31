//! A ship design: hull modules on a tile grid, and equipment on their
//! hardpoints. Knows where things may go, but nothing about voxels.
pub use crate::modules::{across, TILE};
use crate::modules::{
    at_spot, find, slot_half, Class, Hardpoint, Module, Port, Shape, Size, Stat, System,
    WALL,
};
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
/// The space right behind a door that has to be clear for there to be one.
fn mouth(tile: IVec3, out: IVec3) -> Bounds {
    const HALF: i32 = 11;
    let c = middle(tile);
    let (a, b) = (
        c + across(out, WALL - 2, -HALF, -HALF),
        c + across(out, WALL, HALF, HALF),
    );
    (a.min(b), a.max(b))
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
    /// What is on its shelves. None is what the module comes with.
    pub stock: Option<Stock>,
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
    /// The inside of its enclosed tiles, wall to wall.
    pub fn interior(self) -> Bounds {
        let n = self.module.enclosed().len();
        let all = self.tiles().take(n).map(middle);
        let (lo, hi) = all.fold((IVec3::MAX, IVec3::MIN), |(a, b), c| (a.min(c), b.max(c)));
        (lo - WALL, hi + WALL)
    }
    /// What its own fittings take up of that.
    fn furniture(self) -> Vec<Bounds> {
        let m = self.module;
        let at = middle(self.at);
        let own = m.bulk.iter().chain(&m.keep).map(move |(a, b)| {
            let (a, b) = (rotate(*a, self.rot) + at, rotate(*b, self.rot) + at);
            (a.min(b), a.max(b))
        });
        own.collect()
    }
    fn lamps(self) -> impl Iterator<Item = Bounds> {
        let tiles = self.tiles().take(self.module.enclosed().len());
        tiles.map(|t| {
            let c = middle(t) + IVec3::Y * 11;
            (c - 1, c + 1)
        })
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
                turn: if find(id)?.system == System::Bracket { upright(h.dir) } else { 0 },
                run: 0,
                stock: None,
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
    pub slot: u16,
    pub turn: u8,
    pub run: u32,
    /// What is on it, if it is a shelf.
    pub stock: Option<Stock>,
}
/// What is on the shelves of a module: for each of its open places the number of an item and
/// one more, or 0 for nothing.
pub type Stock = [u8; PLACES];
pub const PLACES: usize = 24;
/// Its open places, which take anything that is small enough, and what they come with.
pub fn shelves(m: Module) -> Vec<(crate::modules::Size, Option<usize>)> {
    let open = slots(m).into_iter().filter(|p| p.3.is_none());
    open.map(|p| (p.1, p.2)).take(PLACES).collect()
}
/// What a module holds, given what a design says about it.
pub fn held(m: Module, stock: Option<Stock>) -> Stock {
    stock.unwrap_or_else(|| {
        let mut out = [0; PLACES];
        for (n, (_, item)) in out.iter_mut().zip(shelves(m)) {
            *n = item.map_or(0, |i| i as u8 + 1);
        }
        out
    })
}
/// One more of something on a shelf, or one less. None if there is no room, or none left.
pub fn restocked(m: Module, stock: Option<Stock>, kind: usize, more: bool) -> Option<Stock> {
    let mut out = held(m, stock);
    let places = shelves(m);
    let size = crate::modules::catalog().items[kind].size;
    let this = kind as u8 + 1;
    let at = match more {
        // The smallest that it fits in.
        true => (0..places.len()).filter(|i| out[*i] == 0 && places[*i].0 >= size).min_by_key(|i| places[*i].0)?,
        false => (0..places.len()).rev().find(|i| out[*i] == this)?,
    };
    out[at] = if more { this } else { 0 };
    Some(out)
}
/// Whether there is room for what is written down.
fn sound_stock(m: Module, stock: Option<Stock>) -> bool {
    let places = shelves(m);
    let fits = |(i, n): (usize, &u8)| {
        let item = (*n as usize).checked_sub(1);
        item.is_none_or(|k| places.get(i).is_some_and(|p| p.0 >= crate::modules::catalog().items[k].size))
    };
    stock.is_none_or(|s| s.iter().enumerate().all(fits))
}
/// Older files have numbers of slug, shell, torpedo and heavy shell cases.
const CASES: [&str; 4] = ["SLUGS", "SHELLS", "TORPEDO", "HEAVY_SHELL"];
/// Items by id with commas between them, in order of the places, and - for an empty one.
fn read_stock(text: Option<&&str>) -> Option<Option<Stock>> {
    let Some(text) = text else {
        return Some(None);
    };
    let mut ids: Vec<&str> = Vec::new();
    if text.starts_with(|c: char| c.is_ascii_digit()) {
        for (n, id) in text.split(',').zip(CASES) {
            ids.extend(std::iter::repeat_n(id, n.parse::<u8>().ok()? as usize));
        }
    } else {
        ids.extend(text.split(','));
    }
    let mut out = [0; PLACES];
    for (i, id) in ids.into_iter().enumerate() {
        *out.get_mut(i)? = if id == "-" { 0 } else { crate::modules::item(id)? as u8 + 1 };
    }
    Some(Some(out))
}
/// The same back again, after a space.
fn write_stock(stock: Option<Stock>) -> String {
    let Some(stock) = stock else { return String::new() };
    let last = stock.iter().rposition(|n| *n > 0).unwrap_or(0);
    let id = |n: &u8| match n {
        0 => "-",
        n => crate::modules::catalog().items[*n as usize - 1].id.as_str(),
    };
    format!(" {}", stock[..=last].iter().map(id).collect::<Vec<_>>().join(","))
}
/// What used to be a magazine is a shelf like any other, and comes with these.
fn renamed<'a>(id: &'a str, text: Option<&&'a str>) -> (&'a str, Option<&'a str>) {
    let (now, stock) = match id {
        "MAGAZINE_RACK" => ("SHELF_DEEP", "2,1,1"),
        "MAGAZINE" => ("STORAGE_MEDIUM", "4,3,3"),
        // Both kinds of hangar are the same now.
        "CARGO_BAY" => return ("HANGAR", text.copied()),
        _ => return (id, text.copied()),
    };
    (now, Some(text.copied().unwrap_or(stock)))
}
/// Quarter turns that put the top of something on a wall towards the ceiling.
pub fn upright(dir: IVec3) -> u8 {
    let up = |t: &u8| Basis::mount(dir, *t).0[2] == IVec3::NEG_Y;
    (0..4).find(up).unwrap_or(0)
}
impl Gear {
    /// Anywhere on the inside of a room, rather than at a place made for it.
    pub fn loose(&self) -> bool {
        at_spot(self.slot).is_some()
    }
    /// Everything it takes up, in design cells.
    pub fn solids(&self, h: &Hardpoint) -> Vec<Bounds> {
        self.blocks(h, &self.module.bulk).collect()
    }
    fn blocks<'a>(&self, h: &Hardpoint, all: &'a [Bounds]) -> impl Iterator<Item = Bounds> + 'a {
        let (at, b) = (middle(self.tile) + h.cell, self.basis());
        all.iter().map(move |(lo, hi)| {
            let (p, q) = (b.apply(*lo) + at, b.apply(*hi) + at);
            (p.min(q), p.max(q))
        })
    }
    /// The frame that fixtures are drawn in: x to the right, y up, and z away from the
    /// wall, which is at -24. Where that has its middle, too.
    pub fn frame(&self, at: IVec3) -> (IVec3, Basis) {
        let [x, y, z] = self.basis().0;
        (at + self.dir * WALL, Basis([x, -z, y]))
    }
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
    /// How it looks: a number in style::all().
    pub style: u8,
    /// What is built around it: a number from works::find(), or 0.
    pub works: u8,
}
impl Default for Design {
    fn default() -> Self {
        Self {
            parts: vec![Part::new("COMMAND_DECK", [0; 3], 0)],
            gear: Vec::new(),
            style: 0,
            works: 0,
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
        let inside = self.fittings();
        let mut out = Vec::new();
        for (i, p) in self.parts.iter().enumerate() {
            for a in p.ports().filter(|a| a.dir.element_sum() > 0) {
                let next = a.tile + a.dir;
                let Some(&j) = owners.get(&next) else {
                    continue;
                };
                let q = self.parts[j];
                if let Some(b) = q.ports().find(|b| (b.tile, b.dir) == (next, -a.dir)) {
                    // Equipment against the wall leaves no door in it.
                    let shut = |t: IVec3, out: IVec3| {
                        let mouth = mouth(t, out);
                        inside.iter().any(|(_, b)| overlap(*b, mouth))
                    };
                    let walk = p.module.walkable && q.module.walkable;
                    out.push(Joint {
                        tile: a.tile,
                        dir: a.dir,
                        parts: (i, j),
                        // A wide door takes two sides that are.
                        class: if a.class == b.class {
                            a.class
                        } else {
                            Class::Crew
                        },
                        open: walk && !shut(a.tile, a.dir) && !shut(next, -a.dir),
                    });
                }
            }
        }
        out
    }
    /// What stands free inside the rooms, and which piece of equipment it is.
    fn fittings(&self) -> Vec<(usize, Bounds)> {
        let all = self.gear.iter().enumerate().filter(|(_, g)| g.loose());
        let all = all.filter(|(_, g)| !g.module.system.flat());
        all.filter_map(|(i, g)| Some((i, *g, self.hardpoint(g)?)))
            .flat_map(|(i, g, h)| {
                let own: Vec<_> = g.blocks(&h, &g.module.bulk).collect();
                own.into_iter().map(move |b| (i, b))
            })
            .collect()
    }
    /// Whether a place on the inside of a room is on one of its walls.
    fn on_wall(&self, tile: IVec3, dir: IVec3) -> Option<Part> {
        let own = |p: &Part| p.tiles().take(p.module.enclosed().len());
        let mut hosts = self.parts.iter().filter(|p| p.module.roomy());
        let host = hosts.find(|p| own(p).any(|t| t == tile))?;
        (!own(host).any(|t| t == tile - dir)).then_some(*host)
    }
    pub fn hardpoint(&self, g: &Gear) -> Option<Hardpoint> {
        if let Some((a, b)) = at_spot(g.slot) {
            self.on_wall(g.tile, g.dir)?;
            return Some(Hardpoint {
                tile: g.tile,
                dir: g.dir,
                slot: g.slot,
                size: Size::Large,
                cell: across(g.dir, -WALL, a, b),
            });
        }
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
    /// How many breakers its circuits take, and how many its reactors have.
    pub fn breakers(&self) -> (usize, usize) {
        let (mut all, mut guns, mut room) = (Vec::new(), 0, 0);
        let parts = self.parts.iter().map(|p| (p.module, p.run, Basis::of(p.rot).apply(IVec3::NEG_Z)));
        let gear = self.gear.iter().copied().chain(self.built().map(|g| g.0));
        for (m, run, way) in parts.chain(gear.map(|g| (g.module, g.run, IVec3::NEG_Z))) {
            let stats = m.stats(run);
            room += stats.get(Stat::Breakers) as usize;
            crate::yard::wire(&mut all, &mut guns, 0, m, &stats, way);
        }
        let mut rows: Vec<usize> = all.iter().map(|c| c.row).collect();
        rows.sort_unstable();
        rows.dedup();
        (rows.len(), room)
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
        let port = |g: &&Gear| g.module.system.flat();
        if next.gear.iter().filter(port).any(|g| next.doorway(g)) {
            return Err("SOMETHING ON THE WALL IS IN THE WAY");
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
    /// Whether equipment fits where it would stand inside a room.
    fn fits_room(&self, g: Gear, h: &Hardpoint) -> Result<(), &'static str> {
        let Some(host) = self.on_wall(g.tile, g.dir) else {
            return Err("THIS GOES INSIDE A ROOM");
        };
        if !g.module.fits_rooms() {
            return Err("THIS ONLY WORKS OUTSIDE");
        }
        if g.module.upright && (g.dir.y != 0 || g.turn != upright(g.dir)) {
            return Err("THIS STANDS AGAINST A WALL");
        }
        let (lo, hi) = host.interior();
        let own = g.bounds(h);
        if own.0.cmplt(lo).any() || own.1.cmpgt(hi).any() {
            return Err("IT DOES NOT FIT THERE");
        }
        let solid: Vec<_> = g.blocks(h, &g.module.bulk).collect();
        let keep: Vec<_> = g.blocks(h, &g.module.keep).collect();
        let hits = |all: &[Bounds], b: Bounds| all.iter().any(|a| overlap(*a, b));
        if host.lamps().any(|b| hits(&solid, b)) {
            return Err("THAT WOULD BLOCK THE LIGHT");
        }
        let own = host.furniture();
        if own.into_iter().any(|b| hits(&solid, b) || hits(&keep, b)) {
            return Err("SOMETHING IS BUILT IN THERE");
        }
        let near = |o: &&Gear| host.tiles().any(|t| t == o.tile) && o.inside();
        for o in self.gear.iter().filter(near) {
            let Some(at) = self.hardpoint(o) else {
                continue;
            };
            let theirs = o.blocks(&at, &o.module.bulk);
            if theirs
                .into_iter()
                .any(|b| hits(&solid, b) || hits(&keep, b))
                || o.blocks(&at, &o.module.keep).any(|b| hits(&solid, b))
            {
                return Err("OTHER EQUIPMENT IS IN THE WAY");
            }
        }
        let mut next = self.clone();
        next.gear.push(g);
        if !next.passable(host) {
            return Err("NOBODY COULD GET THROUGH THERE");
        }
        Ok(())
    }
    /// Whether somebody can float from every door of a room to every other one, and to
    /// the front of everything that is worked from there.
    fn passable(&self, room: Part) -> bool {
        /// Cells between the places that are looked at, and half the width of a person.
        const STEP: i32 = 4;
        const HALF: i32 = 6;
        let own: Vec<IVec3> = room.tiles().take(room.module.enclosed().len()).collect();
        let within = |g: &Gear| g.inside() && own.contains(&g.tile);
        let mut solid: Vec<Bounds> = Vec::new();
        // Each of these is a few places, any of which will do.
        let mut goals: Vec<Vec<IVec3>> = Vec::new();
        let near = [
            (0, 0),
            (8, 0),
            (-8, 0),
            (0, 8),
            (0, -8),
            (14, 0),
            (-14, 0),
            (0, 14),
            (0, -14),
        ];
        for g in self.gear.iter().filter(|g| within(g)) {
            let Some(h) = self.hardpoint(g) else { continue };
            solid.extend(g.blocks(&h, &g.module.bulk));
            if g.module.upright {
                let at = middle(g.tile) + h.cell;
                let front = |(x, z)| at + g.basis().apply(IVec3::new(x, z, -12));
                let front = [(0, 18), (0, 22), (0, 14), (8, 20), (-8, 20)].map(front);
                goals.push(front.to_vec());
            }
        }
        let at = middle(room.at);
        solid.extend(room.module.bulk.iter().map(|(a, b)| {
            let (a, b) = (rotate(*a, room.rot) + at, rotate(*b, room.rot) + at);
            (a.min(b), a.max(b))
        }));
        for j in self.joints().iter().filter(|j| j.open) {
            for (t, d) in [(j.tile, j.dir), (j.tile + j.dir, -j.dir)] {
                if own.contains(&t) {
                    let at = |(a, b)| middle(t) + across(d, WALL - HALF, a, b);
                    goals.push(near.map(at).to_vec());
                }
            }
        }
        let (lo, hi) = room.interior();
        let (lo, hi) = (lo + HALF, hi - HALF);
        let n = (hi - lo) / STEP + 1;
        let index = |c: IVec3| (c.x + n.x * (c.y + n.y * c.z)) as usize;
        let mut open = vec![true; n.element_product() as usize];
        for (a, b) in solid {
            let near = |v: IVec3| (v - lo).max(IVec3::ZERO);
            // The places that somebody in the middle of would touch it.
            let (a, b) = (near(a - HALF + STEP - 1) / STEP, b + HALF - lo);
            for z in a.z..=b.z.div_euclid(STEP).min(n.z - 1) {
                for y in a.y..=b.y.div_euclid(STEP).min(n.y - 1) {
                    for x in a.x..=b.x.div_euclid(STEP).min(n.x - 1) {
                        open[index(IVec3::new(x, y, z))] = false;
                    }
                }
            }
        }
        let place = |g: IVec3| ((g - lo + STEP / 2) / STEP).clamp(IVec3::ZERO, n - 1);
        let goals: Vec<Vec<usize>> = goals
            .into_iter()
            .map(|g| g.into_iter().map(|c| index(place(c))).collect())
            .collect();
        let Some(first) = goals.first() else {
            return true;
        };
        let mut seen = vec![false; open.len()];
        // From one of them, so that a room in two halves does not pass.
        let Some(&first) = first.iter().find(|i| open[**i]) else {
            return false;
        };
        let cell = |i: usize| {
            let i = i as i32;
            IVec3::new(i % n.x, i / n.x % n.y, i / n.x / n.y)
        };
        let mut todo = vec![cell(first)];
        seen[first] = true;
        while let Some(c) = todo.pop() {
            for d in IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
                let q = c + d;
                let ok = q.cmpge(IVec3::ZERO).all() && q.cmplt(n).all();
                if ok && open[index(q)] && !seen[index(q)] {
                    seen[index(q)] = true;
                    todo.push(q);
                }
            }
        }
        goals.iter().all(|g| g.iter().any(|i| seen[*i]))
    }
    /// What to call a part. A plain room goes by the main thing that is in it.
    pub fn title(&self, i: usize) -> &'static str {
        let part = self.parts[i];
        let own = part.module.name;
        if !part.module.roomy() || part.module.system != System::None {
            return own;
        }
        let rank = |g: &&Gear| match g.module.system {
            System::Reactor => 0,
            System::LifeSupport => 1,
            System::WeaponsStation | System::ArmStation | System::DroneStation | System::RepairStation | System::Medbay => 2,
            System::Depot => 6,
            System::Battery => 4,
            System::Tank => 5,
            _ if g.module.fixtures.iter().any(|f| f == "suit lockers") => 6,
            _ => 7,
        };
        let inside = |g: &&Gear| g.inside() && !g.module.system.flat();
        let here = |g: &&Gear| part.tiles().any(|t| t == g.tile);
        let all = self.gear.iter().filter(inside).filter(here);
        all.min_by_key(rank).map_or(own, |g| match rank(&g) {
            0 => "REACTOR ROOM",
            4 => "BATTERY ROOM",
            5 => "FUEL ROOM",
            7 if g.module.system == System::None => "STORAGE",
            7 => own,
            _ => g.module.name,
        })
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
        if g.module.interior && !g.inside() {
            return Err("THIS GOES INSIDE A ROOM. V OPENS THE DECK");
        }
        if g.loose() {
            if g.module.system.flat() && self.doorway(&g) {
                return Err("THERE IS A DOOR IN THIS WALL");
            }
            return self.fits_room(g, &h);
        }
        let own = g.bounds(&h);
        if g.inside() && !g.module.indoors() {
            return Err("THIS ONLY WORKS OUTSIDE");
        }
        let socket = g.module.system.flat();
        if socket && !g.inside() {
            return Err("THIS GOES ON A WALL INSIDE A ROOM");
        }
        let bay = host.is_some_and(|p| p.module.shape == Shape::Hangar);
        if g.inside() && !bay && !socket {
            return Err("ONLY A POWER PORT OR EXTINGUISHER GOES THERE");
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
    /// Whether there is a room that nobody can walk to from the command deck, or one
    /// that is too full to get through.
    fn shut_off(&self) -> bool {
        let joints = self.joints();
        let mut seen: Vec<bool> = self
            .parts
            .iter()
            .map(|p| p.module.system == System::Helm)
            .collect();
        while let Some(j) = joints
            .iter()
            .find(|j| j.open && seen[j.parts.0] != seen[j.parts.1])
        {
            seen[j.parts.0] = true;
            seen[j.parts.1] = true;
        }
        let fitted = |p: &Part| {
            let mut all = self.gear.iter().filter(|g| g.loose());
            all.any(|g| p.tiles().any(|t| t == g.tile))
        };
        // Only equipment can bar the way. A truss may well carry a room that is
        // reached from outside.
        let cut = |i: &usize| {
            let barred = |j: &Joint| {
                let own = j.parts.0 == *i || j.parts.1 == *i;
                let walk = |k: usize| self.parts[k].module.walkable;
                own && !j.open && walk(j.parts.0) && walk(j.parts.1)
            };
            joints.iter().any(barred)
        };
        let mut all = 0..self.parts.len();
        all.any(|i| {
            let p = self.parts[i];
            !seen[i] && p.module.walkable && cut(&i) || fitted(&p) && !self.passable(p)
        })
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
        if self.shut_off() {
            return Err("SOME ROOM HAS NO WAY IN");
        }
        // The old one-tile bridge has a view of its own.
        let blind = |p: &Part| p.module.fixtures.iter().any(|f| *f == "command deck");
        if self.with(System::Camera) == 0 && self.parts.iter().any(blind) {
            return Err("ADD A CAMERA SO THE PILOT CAN SEE");
        }
        if self.armed() > 0 && self.with(System::WeaponsStation) == 0 {
            return Err("ADD A WEAPONS STATION TO WORK THE GUNS");
        }
        let (used, room) = self.breakers();
        if used > room {
            return Err("BREAKERS FULL, ADD A REACTOR");
        }
        Ok(())
    }
    /// How many there are of each item aboard as it leaves the yard.
    pub fn goods(&self) -> Vec<usize> {
        let mut out = vec![0; crate::modules::catalog().items.len()];
        let own = self.parts.iter().map(|p| (p.module, p.stock));
        let gear = self.gear.iter().copied().chain(self.built().map(|g| g.0));
        for (m, stock) in own.chain(gear.map(|g| (g.module, g.stock))) {
            // Hooks and brackets that are made for one thing, and then the rest.
            slots(m).iter().filter(|p| p.3.is_some()).filter_map(|p| p.2).for_each(|k| out[k] += 1);
            held(m, stock).iter().filter(|n| **n > 0).for_each(|n| out[*n as usize - 1] += 1);
        }
        // See Sim::outfit.
        for (n, spec) in out.iter_mut().zip(&crate::modules::catalog().items) {
            *n = (*n).max(spec.issue).max(spec.tool.is_some() as usize);
        }
        out
    }
    /// What the yard asks for all of it, new and stocked.
    pub fn worth(&self) -> f32 {
        let goods = self.goods();
        let goods = goods.iter().enumerate().map(|(k, n)| *n as f32 * crate::depot::cost(k).unwrap_or(0.));
        self.modules().map(|m| m.cost).sum::<f32>() + goods.sum::<f32>()
    }
    /// One line per module: id, tile, orientation, run, and what is on its shelves if
    /// that is not what it comes with, as in `read_stock`. Equipment follows as
    /// @id, tile, side, slot, quarter turns, run.
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        if self.style > 0 {
            out += &format!("!STYLE {}\n", crate::style::all()[self.style as usize].id);
        }
        if self.works > 0 {
            out += &format!("!WORKS {}\n", crate::works::KINDS[self.works as usize - 1].0);
        }
        for p in &self.parts {
            let t = p.at;
            out += &format!(
                "{} {} {} {} {} {}",
                p.module.id, t.x, t.y, t.z, p.rot, p.run
            );
            out += &write_stock(p.stock);
            out.push('\n');
        }
        for g in &self.gear {
            let t = g.tile;
            let side = SIDES.iter().find(|s| s.1 == g.dir).unwrap().0;
            out += &format!(
                "@{} {} {} {} {side} {} {} {}",
                g.module.id, t.x, t.y, t.z, g.slot, g.turn, g.run
            );
            out += &write_stock(g.stock);
            out.push('\n');
        }
        out
    }
    /// Rejects anything the editor itself could not have produced, since the
    /// assembler relies on those rules. Loose parts are allowed.
    /// Nothing that flies may have parts of a station.
    pub fn from_text(text: &str) -> Option<Self> {
        let own = |d: &Self| d.parts.iter().all(|p| !p.module.civil()) && d.gear.iter().all(|g| !g.module.civil());
        Self::read(text).filter(|d| d.with(System::Helm) == 1 && own(d))
    }
    /// The same, for something that nobody flies.
    pub fn read(text: &str) -> Option<Self> {
        let mut out = Self {
            parts: Vec::new(),
            gear: Vec::new(),
            style: 0,
            works: 0,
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
            if w[0] == "!STYLE" {
                out.style = crate::style::find(w.get(1)?)?;
            } else if w[0] == "!WORKS" {
                out.works = crate::works::find(w.get(1)?)?;
            } else if let Some(id) = w[0].strip_prefix('@') {
                let (id, stock) = renamed(id, w.get(8));
                let g = Gear {
                    module: find(id)?,
                    tile: tile(1)?,
                    dir: SIDES.iter().find(|s| Some(&s.0) == w.get(4))?.1,
                    slot: w.get(5)?.parse().ok()?,
                    turn: turns(6, 4)?,
                    run: run(7)?,
                    stock: read_stock(stock.as_ref())?,
                };
                if !sound_stock(g.module, g.stock) {
                    return None;
                }
                // Hangars used to have places where their machines are now.
                let bay = |p: &&Part| p.module.shape == Shape::Hangar;
                let mut bays = out.parts.iter().filter(bay);
                let gone = g.inside() && out.hardpoint(&g).is_none();
                if gone && bays.any(|p| p.tiles().any(|t| t == g.tile)) {
                    continue;
                }
                out.fits_gear(g).ok()?;
                out.gear.push(g);
            } else {
                let (id, stock) = renamed(w[0], w.get(6));
                let part = Part {
                    module: find(id)?,
                    at: tile(1)?,
                    rot: turns(4, TURNS)?,
                    run: run(5)?,
                    stock: read_stock(stock.as_ref())?,
                };
                if !sound_stock(part.module, part.stock) {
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
/// Center, size, first item, the only item that goes there, and the sides of a hook.
pub type Place = (IVec3, crate::modules::Size, Option<usize>, Option<usize>, Option<[IVec3; 2]>);
/// Storage places of a module, in its own cells.
pub fn slots(m: Module) -> Vec<Place> {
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
                        s.only.as_deref().and_then(crate::modules::item),
                        s.hook(),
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
/// Ships that a run begins with, and what each is good for.
pub const STARTERS: [(&str, &str, &str); 3] = [
    ("SALVAGER", "TAKES WRECKS APART AND SELLS THE PIECES", HULLS[4].1),
    ("MILITARY SHIP", "FOUR KINDS OF GUNS. LIVES OFF BOUNTIES", HULLS[1].1),
    ("EXPLORER", "A LARGE HOLD, AND A DRONE TO SEND AHEAD", HULLS[6].1),
];
/// The plan of one of them.
pub fn starter(n: usize) -> Design {
    Design::from_text(STARTERS[n % STARTERS.len()].2).expect("a ship to begin with")
}
/// Every ship there is a plan of. The ones nobody sells any more still turn up as
/// wrecks.
pub const HULLS: [(&str, &str); 7] = [
    ("SCOUT", include_str!("../ships/scout.txt")),
    ("GUNSHIP", include_str!("../ships/gunship.txt")),
    ("FREIGHTER", include_str!("../ships/freighter.txt")),
    ("RAIDER", include_str!("../ships/armed_raider.txt")),
    ("SALVAGE TUG", include_str!("../ships/tug.txt")),
    ("DRONE SHIP", include_str!("../ships/drone_ship.txt")),
    ("EXPLORER", include_str!("../ships/explorer.txt")),
];
