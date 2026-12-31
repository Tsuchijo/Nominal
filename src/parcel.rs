//! Crates that hold several things. What is bought at a station waits in them on the pens
//! of its cargo bay, where the cart can take them all at once. Anybody can take things out
//! of one or put them in. An empty one folds up and is gone.
use crate::{
    items::Item,
    modules::{catalog, item, ItemSpec, Size},
    press::CUBE,
    sim::{Mode, Sim, Tool},
};
use glam::{IVec3, Vec3};
/// Its name in the catalog.
pub const CRATE: &str = "SUPPLY_CRATE";
/// How many small things fit in one.
pub const ROOM: usize = 8;
/// Where a crate is that somebody looks at.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Spot {
    /// By the number of the item, on a shelf or adrift.
    Loose(u32),
    /// On top of a stack: which pile, and its place there.
    Piled(usize, usize),
}
/// How much of the room something takes. A case or a cube fills it up.
fn bulk(spec: &ItemSpec) -> usize {
    match spec.width {
        ..=8 => 1,
        9..CUBE => 2,
        _ => ROOM,
    }
}
impl Item {
    fn crate_of(first: Item) -> Self {
        let mut c = Item::new(item(CRATE).expect("in the catalog"), first.pos);
        c.pack.push(first);
        c
    }
    pub fn crated(&self) -> bool {
        self.spec().id == CRATE
    }
    /// Whether it is a crate that one of these still fits in.
    pub fn room_for(&self, kind: usize) -> bool {
        let spec = &catalog().items[kind];
        let used: usize = self.pack.iter().map(|i| bulk(i.spec())).sum();
        self.crated() && spec.id != CRATE && used + bulk(spec) <= ROOM
    }
    /// What is in it, in a few words.
    pub fn contents(&self) -> String {
        let mut all: Vec<(usize, usize)> = Vec::new();
        for i in &self.pack {
            match all.iter_mut().find(|a| a.0 == i.kind) {
                Some(a) => a.1 += 1,
                None => all.push((i.kind, 1)),
            }
        }
        let one = |(k, n): &(usize, usize)| format!("{n} {}", catalog().items[*k].name);
        let mut text: Vec<String> = all.iter().take(3).map(one).collect();
        if all.len() > 3 {
            text.push("MORE".into());
        }
        text.join(", ")
    }
}
impl Sim {
    /// The crate that somebody looks at, past what they have in hand.
    pub fn aimed_crate(&self) -> Option<Spot> {
        if self.mode != Mode::Suit {
            return None;
        }
        if let Some(i) = self.aimed_past(self.carry) {
            let item = &self.items[i];
            return item.crated().then_some(Spot::Loose(item.id));
        }
        let (pile, i) = self.aimed_stored()?;
        let there = self.piles[pile].cubes[i].as_ref()?;
        there.item.crated().then_some(Spot::Piled(pile, i))
    }
    pub fn crate_at(&self, at: Spot) -> Option<&Item> {
        match at {
            Spot::Loose(id) => self.items.iter().find(|i| i.id == id),
            Spot::Piled(pile, i) => Some(&self.piles[pile].cubes[i].as_ref()?.item),
        }
    }
    fn crate_mut(&mut self, at: Spot) -> Option<&mut Item> {
        match at {
            Spot::Loose(id) => self.items.iter_mut().find(|i| i.id == id),
            Spot::Piled(pile, i) => Some(&mut self.piles[pile].cubes[i].as_mut()?.item),
        }
    }
    /// The crate ahead, if one of these fits in it.
    pub fn crate_for(&self, kind: usize) -> Option<Spot> {
        self.aimed_crate().filter(|at| self.crate_at(*at).is_some_and(|c| c.room_for(kind)))
    }
    /// Put something in at the bottom, since the top one comes out first.
    pub(crate) fn put_in(&mut self, at: Spot, item: Item) {
        if let Some(c) = self.crate_mut(at) {
            c.pack.insert(0, item);
        }
    }
    /// Take the next thing out of the crate ahead: onto the belt or the back if it goes
    /// there, and else in hand. False without a crate.
    pub(crate) fn take_out(&mut self) -> bool {
        if self.tool != Tool::Hands || self.carry.is_some() || self.grab.is_some() {
            return false;
        }
        let Some(at) = self.aimed_crate() else { return false };
        if self.maimed() {
            return true;
        }
        let pos = self.pos;
        let next = self.crate_mut(at).and_then(|c| c.pack.pop());
        if let Some(mut item) = next {
            item.pos = pos;
            item.slot = None;
            self.items.push(item);
            self.pick_up(self.items.len() - 1);
        }
        self.fold(at);
        true
    }
    /// Kinds of things in the crates in the cargo bay of the station.
    pub(crate) fn waiting(&self) -> Vec<usize> {
        let piled = self.vessel(1).into_iter().flat_map(|o| o.piles.iter().flat_map(|p| p.cubes.iter().flatten()));
        let mut kinds: Vec<usize> = piled.flat_map(|c| &c.item.pack).map(|i| i.kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    }
    /// Somebody at the station hands one of them to a bot.
    pub(crate) fn pass_on(&mut self, kind: usize) -> Option<Item> {
        self.aboard(1, |s| {
            let at = s.piles.iter().enumerate().find_map(|(n, p)| {
                let has = |c: &crate::press::Stored| c.item.pack.iter().any(|i| i.kind == kind);
                p.cubes.iter().position(|c| c.as_ref().is_some_and(has)).map(|i| Spot::Piled(n, i))
            })?;
            s.unpack_one(at, kind)
        })
    }
    /// Take one of a kind out of a crate.
    pub(crate) fn unpack_one(&mut self, at: Spot, kind: usize) -> Option<Item> {
        let c = self.crate_mut(at)?;
        let n = c.pack.iter().position(|i| i.kind == kind)?;
        let item = c.pack.remove(n);
        self.fold(at);
        Some(item)
    }
    /// An empty crate is gone.
    fn fold(&mut self, at: Spot) {
        if self.crate_at(at).is_some_and(|c| c.pack.is_empty()) {
            match at {
                Spot::Loose(id) => {
                    let i = self.items.iter().position(|i| i.id == id).expect("just seen");
                    self.remove_item(i);
                }
                Spot::Piled(pile, i) => {
                    self.take_stored(pile, i);
                    self.survey();
                }
            }
        }
    }
    /// The best free place in a room for something: a bracket or hook for it, or else the
    /// smallest slot that takes it.
    fn free_shelf(&self, kind: usize, room: usize) -> Option<usize> {
        let size = |s: Size| [Size::Small, Size::Medium, Size::Large].iter().position(|o| *o == s);
        let here = |i: &usize| {
            let s = &self.slots[*i];
            s.takes(kind) && self.empty_slot(*i) && self.ship.tile_pod(s.pos) == Some(room)
        };
        let free = (0..self.slots.len()).filter(here);
        // Those that are labelled for it before others, and those for something else last.
        let meant = |i: usize| self.label(i).map_or(1, |k| if k == kind { 0 } else { 2 });
        free.min_by_key(|i| (self.slots[*i].only.is_none(), meant(*i), size(self.slots[*i].size)))
    }
    /// The hold of a room, if it is one.
    fn hold_of(&self, room: usize) -> Option<(IVec3, IVec3)> {
        self.ship.pods[room].hold
    }
    /// Whether R would put away something from the crate in hand, in this room.
    pub fn can_unpack(&self) -> bool {
        let Some(c) = self.carry.map(|i| &self.items[i]).filter(|c| c.crated()) else {
            return false;
        };
        // Those at the station belong to others.
        let Some(room) = self.bay().filter(|_| !self.on_station_deck()) else {
            return false;
        };
        let pen = || self.hold_of(room).is_some_and(|h| self.free_pen(Some((self.pos, h))).is_some());
        c.pack.iter().any(|i| self.free_shelf(i.kind, room).is_some() || i.spec().width == CUBE && pen())
    }
    /// Put away all that fits in this room from the crate in hand. Cubes and cases may go
    /// on the pens of a hangar as well.
    pub(crate) fn unpack_crate(&mut self) -> bool {
        if !self.can_unpack() {
            return false;
        }
        let (i, room) = (self.carry.expect("a crate"), self.bay().expect("a room"));
        let pack = std::mem::take(&mut self.items[i].pack);
        let (all, mut rest) = (pack.len(), Vec::new());
        for mut item in pack {
            if let Some(s) = self.free_shelf(item.kind, room) {
                item.secure(s, &self.slots[s]);
                self.items.push(item);
                continue;
            }
            let hold = self.hold_of(room).filter(|_| item.spec().width == CUBE);
            match hold.and_then(|h| self.free_pen(Some((self.pos, h)))) {
                Some((pile, n)) => self.place_item(pile, n, item),
                None => rest.push(item),
            }
        }
        let n = all - rest.len();
        if rest.is_empty() {
            self.remove_item(i);
            self.notify(format!("{n} PUT AWAY   /   CRATE FOLDED UP"));
        } else {
            self.notify(format!("{n} PUT AWAY   /   {} LEFT IN THE CRATE", rest.len()));
            self.items[i].pack = rest;
        }
        true
    }
    /// Have goods brought to the cargo bay of the station, in crates that still have room
    /// or in new ones. Returns those that there was no place for.
    pub(crate) fn ship_out(&mut self, goods: Vec<Item>) -> Vec<Item> {
        self.aboard(1, |s| {
            let mut rest = Vec::new();
            for item in goods {
                if let Some(c) = s.piled_crates().find(|c| c.room_for(item.kind)) {
                    c.pack.push(item);
                    continue;
                }
                let new = if item.crated() { item } else { Item::crate_of(item) };
                match s.berth_pen() {
                    Some((pile, i)) => s.place_item(pile, i, new),
                    None if new.pack.len() == 1 => rest.extend(new.pack),
                    None => rest.push(new),
                }
            }
            rest
        })
    }
    fn piled_crates(&mut self) -> impl Iterator<Item = &mut Item> {
        let all = self.piles.iter_mut().flat_map(|p| p.cubes.iter_mut().flatten());
        all.map(|s| &mut s.item).filter(|i| i.crated())
    }
    /// The free place on a pen nearest to the way into the station.
    fn berth_pen(&self) -> Option<(usize, usize)> {
        let bay = self.ship.pods.iter().find(|p| p.hold.is_some())?;
        let (lo, hi) = bay.hold?;
        let at = (lo + hi + 1).as_vec3() * 0.5 + bay.mount.facing * Vec3::new(0., -30., 60.);
        self.free_pen(Some((at, (lo, hi))))
    }
    /// The crates left at a station that the crew sets off from. They come after them.
    pub(crate) fn forward_crates(&mut self) {
        let Some(o) = self.other.as_mut().filter(|o| o.slot == 1) else { return };
        let mut all: Vec<Item> = Vec::new();
        for c in o.piles.iter_mut().flat_map(|p| &mut p.cubes) {
            if c.as_ref().is_some_and(|c| c.item.crated()) {
                all.extend(c.take().map(|s| s.item));
            }
        }
        let (crates, items) = std::mem::take(&mut o.items).into_iter().partition(|i: &Item| i.crated());
        o.items = items;
        all.extend::<Vec<Item>>(crates);
        self.job.as_mut().expect("a job").parcels.extend(all);
    }
    /// And at the next one they are there.
    pub(crate) fn receive_crates(&mut self) {
        let all = std::mem::take(&mut self.job.as_mut().expect("a job").parcels);
        let rest = self.ship_out(all);
        self.job.as_mut().expect("a job").parcels = rest;
    }
    /// How many of a kind are in crates on this ship.
    pub(crate) fn in_crates(&self, kind: usize) -> usize {
        self.crated_goods().filter(|i| i.kind == kind).count()
    }
    /// Everything that is in crates on this ship.
    pub(crate) fn crated_goods(&self) -> impl Iterator<Item = &Item> {
        let piled = self.piles.iter().flat_map(|p| p.cubes.iter().flatten()).map(|s| &s.item);
        self.items.iter().chain(piled).flat_map(|c| &c.pack)
    }
    /// How many of a kind the crew has bought that are not aboard yet.
    pub fn on_order(&self, kind: usize) -> usize {
        let Some(job) = &self.job else { return 0 };
        let station = self.vessel(1).filter(|_| self.at_station());
        let there = station.map_or(0, |o| {
            let piled = o.piles.iter().flat_map(|p| p.cubes.iter().flatten()).map(|s| &s.item);
            packed(o.items.iter().chain(piled), kind)
        });
        there + packed(job.parcels.iter().chain(&job.cart.load), kind)
    }
}
fn packed<'a>(all: impl Iterator<Item = &'a Item>, kind: usize) -> usize {
    all.flat_map(|c| &c.pack).filter(|i| i.kind == kind).count()
}
