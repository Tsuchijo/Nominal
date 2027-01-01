//! The depot: a screen on the wall of a room with everything that is aboard, what it is
//! worth, and how much of it there should be. Whatever is short of that, the repair bots
//! have a crafter make if they are allowed to, and at a station the rest can be ordered from here.
//! It waits in crates in the cargo bay there, and the bots bring it over through the
//! airbridge. See parcel.rs and bots.rs.
//! There may always be more than that. Nobody takes away what is over.
use crate::{
    asteroid::{self, ORES},
    items::Item,
    modules::{catalog, ItemSpec, System},
    press::{stored, Tray},
    salvage::{Worth, SCRAP},
    shop::{self, STOCK},
    sim::Sim,
    station::Dock,
};
use glam::Vec3;
/// On the screen: rows of the names of its pages, the first thing on a list, how many
/// rows each takes, and the row from which a touch buys what is short.
pub const TABS: (usize, usize) = (2, 2);
pub const LIST: (usize, usize) = (4, 2);
pub const MOST: usize = 9;
pub const BUY: usize = 22;
/// Columns of the button for less, of how many there should be, and of the one for more.
pub const LESS: usize = 20;
pub const LEVEL: usize = 23;
pub const MORE: usize = 29;
/// The most there can be meant to be.
const CAP: usize = 24;
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Page {
    #[default]
    Supplies,
    Ammo,
    Tools,
    Metals,
}
pub const PAGES: [(Page, &str); 4] = [
    (Page::Supplies, "GOODS"),
    (Page::Ammo, "AMMO"),
    (Page::Tools, "TOOLS"),
    (Page::Metals, "METALS"),
];
pub struct Depot {
    /// How many of each kind of item to keep aboard.
    pub keep: Vec<usize>,
    /// What every storage slot is meant for, and which way it faces. See labels.rs.
    pub labels: Vec<Option<usize>>,
    pub fronts: Vec<glam::IVec3>,
    pub page: Page,
}
impl Default for Depot {
    fn default() -> Self {
        Self {
            keep: catalog().items.iter().map(|i| i.keep).collect(),
            labels: Vec::new(),
            fronts: Vec::new(),
            page: Page::default(),
        }
    }
}
impl Depot {
    /// Never ask for less than there are slots locked for.
    pub(crate) fn keep_labelled(&mut self) {
        for (k, keep) in self.keep.iter_mut().enumerate() {
            *keep = (*keep).max(self.labels.iter().filter(|l| **l == Some(k)).count());
        }
    }
    pub(crate) fn digest(&self) -> Vec<f32> {
        let keep = self.keep.iter().map(|n| *n as f32);
        let labels = self.labels.iter().map(|l| l.map_or(-1., |k| k as f32));
        keep.chain(labels).chain([self.page as u8 as f32]).collect()
    }
}
/// Something that sells by weight: its name, how many cubes or crates, tonnes, and what
/// they fetch.
pub struct Bulk {
    pub name: &'static str,
    pub count: usize,
    pub tonnes: f32,
    pub value: f32,
}
/// The page that a kind of item is on, if any. Metals and scrap are counted by weight.
pub(crate) fn page_of(i: &ItemSpec) -> Option<Page> {
    if i.tool.is_some() {
        Some(Page::Tools)
    } else if !i.feeds.is_empty() {
        Some(Page::Ammo)
    } else if i.wire {
        (crate::weld::WIRE_USE > 0).then_some(Page::Supplies)
    } else {
        let of_use = i.foam || i.plate || i.ported() || i.tank || i.arms || i.heals || i.oxygen || i.charge || i.seal;
        of_use.then_some(Page::Supplies)
    }
}
/// What the shop asks for one.
pub fn cost(kind: usize) -> Option<f32> {
    let id = &catalog().items[kind].id;
    STOCK.iter().find(|s| s.0 == id).map(|s| s.1)
}
/// What an item is worth as it is, by what a new one costs.
fn value(i: &Item) -> f32 {
    let spec = i.spec();
    let full = if spec.foam { Some(crate::foam::FULL) } else { crate::pack::full(spec) };
    let left = full.zip(i.fill).map_or(1., |(full, n)| n.min(full) as f32 / full as f32);
    cost(i.kind).unwrap_or(0.) * left
}
impl Sim {
    /// The depot whose screen has `p` on it, and where: column and row.
    pub fn depot_panel(&self, p: Vec3) -> Option<(usize, (f32, f32))> {
        let mut pods = self.ship.pods.iter().enumerate().filter(|(_, q)| q.system == System::Depot);
        pods.find_map(|(i, q)| Some((i, q.mount.panel?.locate(p)?)))
    }
    /// Kinds of items on the page that shows.
    pub fn depot_list(&self) -> impl Iterator<Item = usize> + '_ {
        let all = catalog().items.iter().enumerate();
        let here = all.filter(|(_, i)| page_of(i) == Some(self.depot.page));
        here.map(|(k, _)| k).take(MOST)
    }
    /// Everything that is put away on this ship, on shelves, racks and stacks.
    pub fn stores(&self) -> impl Iterator<Item = &Item> {
        let piled = self.piles.iter().flat_map(|p| p.cubes.iter().flatten());
        let shelved = self.items.iter().filter(|i| i.slot.is_some());
        shelved.chain(piled.map(|s| &s.item))
    }
    /// Those of the items that somebody has in their hands.
    pub(crate) fn hands(&self) -> [Option<usize>; 2] {
        let mate = self.mate.as_ref().filter(|m| m.slot == self.slot);
        [self.carry, mate.and_then(|m| m.carry)]
    }
    /// How many of a kind the crew has on them and in their hands.
    pub fn carried(&self, kind: usize) -> usize {
        // What strangers take along is no longer ours.
        if self.slot != 0 {
            return 0;
        }
        let held = |i: &usize| self.items[*i].kind == kind && self.items[*i].slot.is_none();
        self.worn(kind) + self.hands().into_iter().flatten().filter(held).count()
    }
    /// How many of a kind there are aboard: put away, in crates, lying about, and with the
    /// crew and the bots.
    pub fn in_stock(&self, kind: usize) -> usize {
        let hands = self.hands();
        let loose = self.items.iter().enumerate().filter(|(n, i)| {
            i.kind == kind && i.slot.is_none() && !hands.contains(&Some(*n)) && self.ship.tile_pod(i.pos).is_some()
        });
        let bots = self.bots.all.iter().filter(|b| b.load.is_some_and(|l| l.kind == kind));
        let put = self.stores().filter(|i| i.kind == kind);
        self.carried(kind) + self.in_crates(kind) + loose.count() + bots.count() + put.count()
    }
    /// What all of a kind is worth.
    pub fn worth_of(&self, kind: usize) -> f32 {
        let put = || self.stores().filter(|i| i.kind == kind);
        let away = put().count();
        let rest = self.in_stock(kind) - away;
        put().map(value).fold(0., |a, b| a + b) + rest as f32 * cost(kind).unwrap_or(0.)
    }
    /// Metals, scrap and crates of parts, with what waits in the machines.
    pub fn bulk(&self) -> Vec<Bulk> {
        let count = |id: &str| self.stores().chain(self.crated_goods()).filter(|i| i.spec().id == id).count();
        let mut all = stored(&self.press, &self.piles, &self.items, true);
        all.extend(self.crated_goods().filter_map(|i| i.worth.clone()));
        let sum = |f: &dyn Fn(&Worth) -> f32| all.iter().map(f).fold(0., |a, b| a + b);
        let metal = |k: usize| {
            let tonnes = sum(&|w| if w.finds() { 0. } else { w.metals[k] });
            Bulk { name: ORES[k].name, count: count(ORES[k].cube), tonnes, value: tonnes * ORES[k].pay }
        };
        let scrap = sum(&|w| if w.finds() { 0. } else { w.scrap() });
        let mut out: Vec<Bulk> = (0..ORES.len()).map(metal).collect();
        out.push(Bulk { name: "SCRAP", count: count("SCRAP_CUBE"), tonnes: scrap, value: scrap * SCRAP });
        out.push(Bulk {
            name: "PARTS",
            count: count("PART_CRATE"),
            tonnes: sum(&|w| if w.finds() { w.tonnes } else { 0. }),
            value: sum(&|w| if w.finds() { self.price(w).max(asteroid::value(&w.metals)) } else { 0. }),
        });
        out
    }
    /// Everything on all pages together.
    pub fn depot_total(&self) -> f32 {
        let goods = (0..catalog().items.len()).filter(|k| page_of(&catalog().items[*k]).is_some());
        let goods = goods.map(|k| self.worth_of(k)).fold(0., |a, b| a + b);
        goods + self.bulk().iter().map(|b| b.value).fold(0., |a, b| a + b)
    }
    /// How many are missing of a kind, and have not been bought yet.
    pub fn short_of(&self, kind: usize) -> usize {
        self.depot.keep[kind].saturating_sub(self.in_stock(kind) + self.on_order(kind))
    }
    /// How many things are missing altogether, and what those cost that the shop has.
    pub fn shortage(&self) -> (usize, f32) {
        let all = (0..catalog().items.len()).map(|k| (self.short_of(k), cost(k).unwrap_or(0.)));
        all.fold((0, 0.), |a, (n, price)| (a.0 + n, a.1 + n as f32 * price))
    }
    /// Whether the ship is in its berth beside a shop.
    pub fn shop_beside(&self) -> bool {
        let held = self.job.as_ref().is_some_and(|j| j.dock == Dock::Held && j.trip.is_none());
        let shop = |o: &crate::encounter::Vessel| o.ship.pods.iter().any(|p| p.spec.name == shop::ROOM);
        held && self.slot == 0 && self.other.as_deref().is_some_and(shop)
    }
    /// Touch the screen.
    pub(crate) fn touch_depot(&mut self, (u, v): (f32, f32)) {
        let (col, row) = (u.max(0.) as usize, v.max(0.) as usize);
        if row < TABS.0 {
            let on = &mut self.bots.orders.stock;
            *on = !*on;
            let text = if *on { "ALLOWED   /   REPAIR BOTS HAVE A CRAFTER MAKE WHAT IS SHORT" } else { "OFF" };
            return self.notify(format!("CRAFTING ORDERS   /   {text}"));
        }
        if (TABS.0..TABS.0 + TABS.1).contains(&row) {
            self.depot.page = PAGES[(col / 8).min(PAGES.len() - 1)].0;
            return;
        }
        if row >= BUY {
            return self.buy_short(None);
        }
        let line = row.checked_sub(LIST.0).map(|r| r / LIST.1);
        let Some(kind) = line.and_then(|n| self.depot_list().nth(n)) else { return };
        if col < LESS && self.short_of(kind) > 0 && cost(kind).is_some() && self.shop_beside() {
            return self.buy_short(Some(kind));
        }
        if col < LESS || (LEVEL..MORE).contains(&col) {
            return self.tell_where(kind);
        }
        let n = &mut self.depot.keep[kind];
        *n = if col < MORE { n.saturating_sub(1) } else { (*n + 1).min(CAP.max(*n)) };
        let (n, name) = (*n, &catalog().items[kind].name);
        self.notify(match n {
            0 => format!("{name}   /   NONE NEEDED"),
            _ => format!("{name}   /   KEEP {n} ABOARD"),
        });
    }
    /// Say which rooms have some of a kind.
    fn tell_where(&mut self, kind: usize) {
        let mut rooms: Vec<(usize, usize)> = Vec::new();
        let holds = |i: &Item| i.pack.iter().any(|p| p.kind == kind);
        let places = self.items.iter().filter(|i| i.slot.is_some() && i.kind == kind || holds(i)).map(|i| i.pos);
        let piled = self.piles.iter().flat_map(|p| {
            let here = (0..p.cubes.len()).filter(|i| p.cubes[*i].as_ref().is_some_and(|c| c.item.kind == kind || holds(&c.item)));
            here.map(|i| p.place(i).0.as_vec3() + 0.5)
        });
        for at in places.chain(piled) {
            let Some(pod) = self.ship.tile_pod(at) else { continue };
            match rooms.iter_mut().find(|r| r.0 == pod) {
                Some(r) => r.1 += 1,
                None => rooms.push((pod, 1)),
            }
        }
        rooms.sort_by_key(|r| std::cmp::Reverse(r.1));
        let mut text: Vec<String> = Vec::new();
        text.extend(rooms.iter().take(3).map(|(pod, n)| format!("{n} IN {}", self.room_name(*pod))));
        if rooms.len() > 3 {
            text.push("MORE ELSEWHERE".into());
        }
        if self.carried(kind) > 0 {
            text.push(format!("{} WITH THE CREW", self.carried(kind)));
        }
        if text.is_empty() {
            text.push("NONE PUT AWAY".into());
        }
        self.notify(format!("{}   /   {}", catalog().items[kind].name, text.join("   ")));
    }
    /// Order whatever is short from the shop, or just what is of one kind, for as long as the
    /// money lasts.
    fn buy_short(&mut self, only: Option<usize>) {
        if self.shortage().0 == 0 {
            return self.notify("NOTHING IS SHORT");
        }
        if !self.shop_beside() {
            return self.notify("YOU CAN BUY WHILE YOU ARE DOCKED AT A STATION");
        }
        let bank = self.job.as_ref().map_or(0., |j| j.bank);
        let (mut list, mut bill, mut lack) = (Vec::new(), 0., None);
        for kind in (0..catalog().items.len()).filter(|k| only.is_none_or(|o| o == *k)) {
            let Some(price) = cost(kind).filter(|_| self.withheld(kind).is_none()) else { continue };
            for _ in 0..self.short_of(kind) {
                if bill + price > bank {
                    lack = Some("NOT ENOUGH CREDITS FOR THE REST");
                    break;
                }
                list.push(shop::goods(kind));
                bill += price;
            }
        }
        let n = list.len();
        let rest = self.ship_out(list);
        for i in &rest {
            bill -= cost(i.kind).unwrap_or(0.);
            lack = Some("NO ROOM THERE FOR THE REST");
        }
        self.job.as_mut().unwrap().bank -= bill;
        let how = match self.bots_deliver() {
            true => "REPAIR BOTS BRING IT ABOARD",
            false => "IN CRATES IN THE CARGO BAY OF THE STATION",
        };
        let mut text = format!("{} FOR {bill:.0} CR   /   {how}", n - rest.len());
        if let Some(why) = lack {
            text += &format!("   /   {why}");
        }
        self.announce(text);
    }
    /// Pens and trays that bots may take supplies from: the place of each top one.
    pub(crate) fn piled(&self) -> impl Iterator<Item = (usize, usize, Vec3, &Item)> {
        let pens = self.piles.iter().enumerate().filter(|(_, p)| p.tray == Tray::Pen);
        pens.flat_map(|(n, p)| {
            let tops = (0..p.cubes.len()).filter(|i| p.top(*i) == Some(*i));
            tops.filter_map(move |i| {
                let (lo, hi) = p.place(i);
                Some((n, i, (lo + hi + 1).as_vec3() * 0.5, &p.cubes[i].as_ref()?.item))
            })
        })
    }
}
