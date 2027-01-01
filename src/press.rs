//! What becomes of small scrap: the compactor in the hangar presses it into
//! cubes. Those are items like any other. Here are also the pens, where items of
//! every kind stand on top of each other. They are cells of the hull while they do,
//! so there can be any number of them, and people and scrap bump into them.
use crate::{
    asteroid::{present, tonnes, Metals, ORES, ROCK},
    items::Item,
    modules::{catalog, item, Stat, System},
    salvage::Worth,
    sim::{Mode, Sim, Tool, DT},
    systems::DENSITY,
    Volume,
};
use glam::{IVec3, Vec3};
/// Width of a cube in cells, 70 cm, and the tonnes of plain scrap in it.
pub const CUBE: i32 = 14;
pub const LOAD: f32 = 1.;
/// What is left of a metal comes out as a lighter cube once nothing has been fed in
/// for this many seconds.
pub const LAST: f32 = 8.;
/// Seconds between cubes coming out of the compactor.
const PRESS: f32 = 0.8;
/// How far away a pen can be reached, in cells.
const REACH: f32 = 70.;
/// Scrap waiting inside the compactor.
#[derive(Default)]
pub struct Press {
    /// Tonnes of plain scrap. The last bit stays until there is more.
    pub scrap: f32,
    /// Tonnes of each metal. The rock around it is ground up and thrown out.
    pub metals: Metals,
    /// Tonnes of metal and water in the crafter, which of its recipes it is set to,
    /// and the seconds spent on the next piece. See craft.rs.
    pub stock: Metals,
    /// Tonnes of ice in the refinery. See refine.rs.
    pub ice: f32,
    pub product: usize,
    pub work: f32,
    /// The pile in front of the crafter that is used, if there are several.
    pub spot: usize,
    /// What the repair bots are waiting for, which comes before what the crew chose:
    /// a recipe, and the pile it is to come out on. It begins with the next piece.
    pub want: Option<(usize, usize)>,
    pub order: Option<(usize, usize)>,
    /// Seconds since something was fed in.
    idle: f32,
    /// Working parts, each to be packed in a crate of its own.
    pub crates: Vec<Worth>,
    wait: f32,
}
impl Press {
    /// What nobody can take out: the last bit of scrap, and what was put into the crafter.
    pub(crate) fn rest(&self) -> Worth {
        let scrap = if self.scrap < LOAD { self.scrap } else { 0. };
        Worth { tonnes: scrap + tonnes(&self.stock), metals: self.stock, ..Default::default() }
    }
    pub fn tonnes(&self) -> f32 {
        let bulk = self.scrap + tonnes(&self.metals);
        bulk + self.crates.iter().map(|w| w.tonnes).fold(0., |a, b| a + b)
    }
}
/// An item in a pile, and the tonnes of the cells it is drawn with.
pub struct Stored {
    pub item: Item,
    shown: f32,
}
/// What a pile is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tray {
    /// Anything that people put there.
    Pen,
    /// What comes out of a compactor, and out of a crafter.
    Cubes,
    Made,
}
/// A place where things stand on top of each other.
pub struct Pile {
    /// The corner cell, and the directions the rows, layers and columns run in.
    base: IVec3,
    axes: [IVec3; 3],
    n: IVec3,
    /// Layer by layer.
    pub cubes: Vec<Option<Stored>>,
    /// Something else is built there.
    blocked: Vec<bool>,
    pub tray: Tray,
}
impl Pile {
    /// The middle of one of its places.
    pub fn middle(&self, i: usize) -> Vec3 {
        let (a, b) = self.place(i);
        (a + b + 1).as_vec3() * 0.5
    }
    /// Fills by itself, and takes nothing from anyone.
    pub fn outlet(&self) -> bool {
        self.tray != Tray::Pen
    }
    pub fn new(base: IVec3, axes: [IVec3; 3], n: IVec3, tray: Tray, v: &Volume) -> Self {
        let count = n.element_product() as usize;
        let mut p = Self {
            base,
            axes,
            n,
            cubes: (0..count).map(|_| None).collect(),
            blocked: vec![false; count],
            tray,
        };
        for i in 0..count {
            let taken = p.cells(i).any(|(_, c)| !crate::inside(c) || v.get(c) != 0);
            p.blocked[i] = taken;
        }
        p
    }
    /// The cell `p` cells from the lowest corner of a place.
    fn cell(&self, i: usize, p: IVec3) -> IVec3 {
        let i = i as i32;
        let at = IVec3::new(
            i % self.n.x,
            i / (self.n.x * self.n.z),
            i / self.n.x % self.n.z,
        );
        let p = at * CUBE + p;
        self.base + self.axes[0] * p.x + self.axes[1] * p.y + self.axes[2] * p.z
    }
    /// Corner cells of a place.
    pub fn place(&self, i: usize) -> (IVec3, IVec3) {
        let (a, b) = (
            self.cell(i, IVec3::ZERO),
            self.cell(i, IVec3::splat(CUBE - 1)),
        );
        (a.min(b), a.max(b))
    }
    /// Every cell of a place, as measured from its corner and in the hull.
    fn cells(&self, i: usize) -> impl Iterator<Item = (IVec3, IVec3)> + '_ {
        (0..CUBE.pow(3)).map(move |k| {
            let p = IVec3::new(k % CUBE, k / CUBE % CUBE, k / CUBE / CUBE);
            (p, self.cell(i, p))
        })
    }
    fn at(&self, cell: IVec3) -> Option<usize> {
        let to = cell - self.base;
        let k = IVec3::from_array(self.axes.map(|a| a.dot(to).div_euclid(CUBE)));
        (k.cmpge(IVec3::ZERO).all() && k.cmplt(self.n).all())
            .then(|| (k.x + self.n.x * (k.z + self.n.z * k.y)) as usize)
    }
    /// Every place in the same column, from the bottom up.
    fn column(&self, i: usize) -> impl Iterator<Item = usize> {
        let layer = (self.n.x * self.n.z) as usize;
        (i % layer..self.cubes.len()).step_by(layer)
    }
    /// Where the next cube in that column goes.
    pub fn next(&self, i: usize) -> Option<usize> {
        let free = self.column(i).find(|&k| self.cubes[k].is_none())?;
        (!self.blocked[free]).then_some(free)
    }
    /// The cube at the top of that column.
    pub fn top(&self, i: usize) -> Option<usize> {
        self.column(i)
            .take_while(|&k| self.cubes[k].is_some())
            .last()
    }
    /// How many are here, and how many would fit.
    pub fn count(&self) -> (usize, usize) {
        let room = (0..self.cubes.len()).filter(|&i| {
            self.column(i)
                .take_while(|k| *k <= i)
                .all(|k| !self.blocked[k])
        });
        (self.cubes.iter().flatten().count(), room.count())
    }
}
/// Materials from here on are the colors of the item catalog.
pub const PAINT: u8 = 100;
/// Material of a stored item at a cell of its place, measured from the lowest
/// corner. Smaller things stand in an open frame, so that anything can go on top.
pub(crate) fn look(kind: usize, p: IVec3) -> u8 {
    let spec = &catalog().items[kind];
    let faces = |p: IVec3, w: i32| {
        let rim = p.min(w - 1 - p);
        (0..3).filter(|k| rim[*k] == 0).count()
    };
    if let Some(ore) = ORES.iter().find(|o| o.cube == spec.id) {
        // Pressed nuggets, with some dirt left between them.
        let mix = p.x * p.y + p.y * p.z + 2 * p.x * p.z;
        return match (p.x * 7 + p.y * 13 + p.z * 5 + mix) % 7 {
            _ if faces(p, CUBE) > 1 => 4,
            0 => ROCK,
            _ => ore.material,
        };
    }
    if spec.id == "SCRAP_CUBE" {
        // Crushed sheet metal.
        let mix = p.x * p.y + p.y * p.z + 2 * p.x * p.z;
        return match (p.x * 7 + p.y * 13 + p.z * 5 + mix) % 9 {
            _ if faces(p, CUBE) > 1 => 4,
            0 => 9,
            1 | 2 => 3,
            3 => 1,
            _ => 2,
        };
    }
    let w = spec.width.min(CUBE);
    let side = (CUBE - w) / 2;
    let q = p - IVec3::new(side, (CUBE - w).min(1), side);
    if q.cmplt(IVec3::ZERO).any() || q.cmpge(IVec3::splat(w)).any() {
        let frame = p.y == 0 || faces(p, CUBE) > 1;
        return if frame { 3 } else { 0 };
    }
    // The same dark edges and pale cross as on a loose one.
    let off = (2 * q + 1 - w).abs();
    let near = off.min_element();
    let mid = off.element_sum() - near - off.max_element();
    match faces(q, w) {
        2.. => 4,
        1 if near <= 1 && mid * 2 < w => 1,
        _ => PAINT + kind as u8,
    }
}
/// The object for a cube of this worth, at rest.
pub fn cube(w: Worth, pos: Vec3) -> Option<Item> {
    let kind = item(match present(&w.metals).first() {
        _ if w.finds() => "PART_CRATE",
        Some(&k) => ORES[k].cube,
        None => "SCRAP_CUBE",
    })?;
    let mut i = Item::new(kind, pos);
    i.worth = Some(w);
    Some(i)
}
impl Sim {
    /// Tonnes waiting in the compactor and the most it takes.
    pub fn hoppers(&self) -> (f32, f32) {
        let pods = self.ship.pods.iter().filter(|p| p.connected);
        let most = pods.map(|p| p.stats.get(Stat::Scrap));
        (self.press.tonnes(), most.fold(0., |a, b| a + b))
    }
    /// Cubes in the pens, and how many fit.
    pub fn penned(&self) -> (usize, usize) {
        let pens = self.piles.iter().filter(|p| !p.outlet()).map(Pile::count);
        pens.fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
    }
    /// Feed a piece to the compactor.
    pub(crate) fn crush(&mut self, w: Worth) {
        self.press.idle = 0.;
        if w.finds() {
            self.press.crates.push(w);
        } else {
            self.press.scrap += w.scrap();
            for (a, b) in self.press.metals.iter_mut().zip(w.metals) {
                *a += b;
            }
        }
    }
    /// Whether nobody and nothing loose is in the way of a cube.
    pub(crate) fn vacant(&self, (lo, hi): (IVec3, IVec3)) -> bool {
        let (lo, hi) = (lo.as_vec3(), hi.as_vec3() + 1.);
        let middle = (lo + hi) * 0.5;
        self.crowd()
            .all(|p| p.distance(p.clamp(lo, hi)) > crate::sim::RADIUS)
            && !self
                .debris
                .blocks(&self.flight, middle, CUBE as f32 * 0.5 - 1.)
    }
    /// Draw an item into the hull at one of the places of a pile.
    pub fn place_item(&mut self, pile: usize, i: usize, item: Item) {
        let mut n = 0;
        for (p, c) in self.piles[pile].cells(i) {
            let m = look(item.kind, p);
            if m != 0 {
                self.hull.set(c, m);
                n += 1;
            }
        }
        let shown = n as f32 / DENSITY;
        self.piles[pile].cubes[i] = Some(Stored { item, shown });
        self.survey();
    }
    /// The next free place on the tray of a machine.
    pub(crate) fn free_tray(&self, tray: Tray, only: Option<usize>) -> Option<(usize, usize)> {
        let trays = self
            .piles
            .iter()
            .enumerate()
            .filter(|(k, p)| p.tray == tray && only.is_none_or(|o| o == *k));
        trays
            .flat_map(|(k, p)| (0..p.cubes.len()).map(move |i| (k, p, i)))
            .find(|(_, p, i)| p.next(*i) == Some(*i) && self.vacant(p.place(*i)))
            .map(|(k, _, i)| (k, i))
    }
    /// Cubes come out of the compactor for as long as there is room on its tray.
    pub(crate) fn step_press(&mut self) {
        self.press.wait = (self.press.wait - DT).max(0.);
        self.press.idle += DT;
        // Less than a gram is dust.
        let least = if self.press.idle > LAST {
            1e-6
        } else {
            f32::MAX
        };
        let metal = (0..ORES.len()).find(|k| self.press.metals[*k] >= ORES[*k].load.min(least));
        let crates = !self.press.crates.is_empty();
        let ready = crates || self.press.scrap >= LOAD || metal.is_some();
        if !ready || self.press.wait > 0. {
            return;
        }
        let Some((pile, i)) = self.free_tray(Tray::Cubes, None) else {
            return;
        };
        let w = if !self.press.crates.is_empty() {
            self.press.crates.remove(0)
        } else if self.press.scrap >= LOAD {
            self.press.scrap -= LOAD;
            Worth {
                tonnes: LOAD,
                ..Default::default()
            }
        } else {
            let k = metal.expect("something to press");
            let t = self.press.metals[k].min(ORES[k].load);
            self.press.metals[k] -= t;
            let mut metals = Metals::default();
            metals[k] = t;
            Worth {
                tonnes: t,
                metals,
                ..Default::default()
            }
        };
        self.press.wait = PRESS;
        if let Some(c) = cube(w, Vec3::ZERO) {
            self.place_item(pile, i, c);
            self.din("press", self.piles[pile].base.as_vec3(), 1.);
        }
    }
    /// Where the item in hand would go: a pen in view, and the place in it.
    pub fn stack_ahead(&self) -> Option<(usize, usize)> {
        let d = self.basis()[0];
        let wall = self.hull.pick_within(self.pos, d, REACH);
        // The last place the view passes through before something solid, or the
        // cube that it ends on.
        let far = wall.map_or(REACH, |h| h.distance(self.pos) + 1.);
        (0..far as i32).rev().find_map(|t| {
            let cell = (self.pos + d * t as f32).floor().as_ivec3();
            let pens = self.piles.iter().enumerate().filter(|(_, p)| !p.outlet());
            let mut hits = pens.filter_map(|(k, p)| Some((k, p, p.at(cell)?)));
            hits.find_map(|(k, p, i)| Some((k, p.next(i)?)))
        })
    }
    /// The item that a click takes: the top one of the stack in view.
    pub fn aimed_stored(&self) -> Option<(usize, usize)> {
        let hit = self.reach(self.pos, self.basis()[0], REACH)?;
        if hit.ship != self.slot || hit.body.is_some() {
            return None;
        }
        let cell = hit.at.floor().as_ivec3();
        self.piles.iter().enumerate().find_map(|(k, p)| {
            let i = p.at(cell)?;
            p.cubes[i].as_ref()?;
            Some((k, p.top(i)?))
        })
    }
    /// Put the item in hand on a stack.
    pub(crate) fn stack(&mut self, i: usize, pile: usize, at: usize) {
        if !self.vacant(self.piles[pile].place(at)) {
            self.carry = Some(i);
            self.notify("SOMETHING IS IN THE WAY");
            return;
        }
        let item = self.remove_item(i);
        self.place_item(pile, at, item);
        let (n, most) = self.penned();
        self.notify(format!("STACKED   /   {n} OF {most}"));
    }
    /// Pick the stacked item in view up. False if there is none.
    pub(crate) fn unstack(&mut self) -> bool {
        if self.mode != Mode::Suit || self.tool != Tool::Hands {
            return false;
        }
        let Some((pile, i)) = self.aimed_stored() else {
            return false;
        };
        let Some(item) = self.take_stored(pile, i) else {
            return false;
        };
        self.survey();
        let tag = self.item_tag(&item);
        let plain = item.spec().tool.is_none() && !self.fits_back(item.spec());
        self.items.push(item);
        self.pick_up(self.items.len() - 1);
        if plain {
            self.notify(tag);
        }
        true
    }
    /// Take an item out of a pile and the hull. Survey the ship afterwards.
    pub(crate) fn take_stored(&mut self, pile: usize, i: usize) -> Option<Item> {
        let (lo, hi) = self.piles[pile].place(i);
        let Stored { mut item, .. } = self.piles[pile].cubes[i].take()?;
        self.hull.rect(lo.into(), hi.into(), 0);
        item.pos = (lo + hi + 1).as_vec3() * 0.5;
        Some(item)
    }
    /// Name of an item and what it weighs, or what it sells for.
    pub fn item_tag(&self, i: &Item) -> String {
        match &i.worth {
            Some(w) => self.price_tag(w),
            None => {
                let part = i.fill.filter(|_| i.spec().foam);
                let left = part.map_or(String::new(), |n| {
                    format!("   {} % LEFT", (n * 100).div_ceil(crate::foam::FULL))
                });
                format!("{}   {:.0} KG{left}", i.spec().name, i.mass() * 1000.)
            }
        }
    }
    /// Forget things that were broken off with the hull under them.
    pub(crate) fn count_cubes(&mut self) {
        for p in &mut self.piles {
            for i in 0..p.cubes.len() {
                // Low enough to be inside of even the smallest box.
                let c = p.cell(i, IVec3::new(CUBE / 2, 4, CUBE / 2));
                if p.cubes[i].is_some() && self.hull.get(c) == 0 {
                    p.cubes[i] = None;
                }
            }
        }
    }
    /// What stacked items weigh beyond the cells they are drawn with, and what is
    /// in the compactor, with the places of both.
    pub(crate) fn ballast(&self) -> impl Iterator<Item = (f32, Vec3)> + '_ {
        let cubes = self.piles.iter().flat_map(move |p| {
            let all = p.cubes.iter().enumerate();
            all.filter_map(move |(i, w)| {
                let w = w.as_ref()?;
                let (lo, hi) = p.place(i);
                Some((w.item.mass() - w.shown, (lo + hi + 1).as_vec3() * 0.5))
            })
        });
        let hopper = self.ship.pods.iter().find(|p| p.stats.get(Stat::Scrap) > 0.).and_then(|p| p.mount.hopper);
        let inside = hopper.map(|(a, b)| (self.press.tonnes(), (a + b).as_vec3() * 0.5));
        let mut pods = self.ship.pods.iter();
        let crafter = pods.find(|p| p.system == System::Crafter);
        let stock = crafter.map(|p| (tonnes(&self.press.stock), p.center));
        cubes.chain(inside).chain(stock).chain(self.iced())
    }
}
/// Everything on a ship that sells, with what is stuck in its machines or without.
pub(crate) fn stored(press: &Press, piles: &[Pile], items: &[Item], stuck: bool) -> Vec<Worth> {
    let cubes = piles.iter().flat_map(|p| p.cubes.iter().flatten());
    let cubes = cubes.filter_map(|s| s.item.worth.as_ref());
    // Racks take them too.
    let racked = items.iter().filter(|i| i.slot.is_some());
    let racked = racked.filter_map(|i| i.worth.as_ref());
    // Whatever the crafter has not used yet still sells.
    let mut metals = press.metals;
    if stuck {
        for (a, b) in metals.iter_mut().zip(press.stock) {
            *a += b;
        }
    }
    let scrap = if stuck || press.scrap >= LOAD { press.scrap } else { 0. };
    let waiting = Worth {
        tonnes: scrap + tonnes(&metals),
        metals,
        ..Default::default()
    };
    let all = cubes.chain(racked).chain(&press.crates).cloned();
    all.chain((waiting.tonnes > 0.).then_some(waiting))
        .collect()
}
