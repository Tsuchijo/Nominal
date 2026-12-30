//! The supply shop on the station. What is bought there lands on its shelves, to
//! be carried to the ship like anything else.
use crate::{asteroid::ORES, items::Item, modules::catalog, salvage::Worth, sim::Sim};
/// What there is to buy, by item id, and the price of each. A metal always costs
/// more than the buyer next door pays for it.
pub const STOCK: [(&str, f32); 22] = [
    ("FOAM", 150.),
    ("PLATES", 300.),
    ("DOOR_SEAL", 250.),
    ("METAL_CUBE", 2600.),
    ("AMMO", 400.),
    ("SHELLS", 700.),
    ("SLUGS", 900.),
    ("TORPEDO", 1500.),
    ("HEAVY_SHELL", 1300.),
    ("CHARGE", 600.),
    ("ROUNDS", 150.),
    ("PISTOL", 500.),
    ("SHOTGUN", 900.),
    ("MEDKIT", 250.),
    ("OXYGEN_PACK", 150.),
    ("AIR_TANK", 200.),
    ("BREATHER", 800.),
    ("WELDER", 400.),
    ("CUTTER", 600.),
    ("SPRAYER", 300.),
    ("SAW", 500.),
    ("EXTINGUISHER", 200.),
];
/// On the screen: how many to a page, the first row, how many rows each takes,
/// and the row from which a touch turns the page.
pub const PAGE: usize = 10;
pub const LIST: (usize, usize) = (1, 2);
pub const TURN: usize = 22;
pub const ROOM: &str = "SUPPLY SHOP";
impl Sim {
    /// What is on the page of the price list that shows.
    pub fn price_list(&self) -> impl Iterator<Item = (usize, &'static str, f32)> {
        let page = self.job.as_ref().map_or(0, |j| j.page);
        let all = STOCK.iter().enumerate().filter_map(|(k, (id, price))| {
            let kind = crate::modules::item(id)?;
            Some((k, catalog().items[kind].name.as_str(), *price))
        });
        all.skip(page * PAGE).take(PAGE)
    }
    pub fn price_pages(&self) -> usize {
        STOCK.len().div_ceil(PAGE)
    }
    /// A row of the price list was touched.
    pub(crate) fn touch_shop(&mut self, row: usize) {
        if row >= TURN {
            let pages = self.price_pages();
            if let Some(j) = &mut self.job {
                j.page = (j.page + 1) % pages;
            }
            return;
        }
        let line = row.checked_sub(LIST.0).map(|r| r / LIST.1);
        let pick = line.and_then(|n| self.price_list().nth(n)).map(|l| l.0);
        match pick {
            Some(k) => self.buy(k),
            None => {}
        }
    }
    /// Buy one of something. From the station.
    pub fn buy(&mut self, k: usize) {
        if !self.on_station_deck() {
            return;
        }
        let Some((id, price)) = STOCK.get(k).copied() else {
            return;
        };
        let Some(kind) = crate::modules::item(id) else {
            return;
        };
        let spec = &catalog().items[kind];
        let bank = self.job.as_ref().map_or(0., |j| j.bank);
        if bank < price {
            let text = format!("{} COSTS {price:.0} CR   /   YOU HAVE {bank:.0}", spec.name);
            return self.notify(text);
        }
        let shop = self.ship.pods.iter().position(|p| p.spec.name == ROOM);
        let taken = |i: usize| self.items.iter().any(|o| o.slot == Some(i));
        let free = self.slots.iter().enumerate().position(|(i, s)| {
            s.takes(kind) && !taken(i) && self.ship.tile_pod(s.pos) == shop
        });
        let Some(i) = free.filter(|_| shop.is_some()) else {
            return self.notify("THE SHELVES ARE FULL   /   TAKE WHAT YOU BOUGHT FIRST");
        };
        let slot = self.slots[i];
        let mut item = Item::new(kind, slot.pos);
        item.secure(i, &slot);
        if let Some(o) = ORES.iter().position(|o| o.cube == id) {
            item.worth = Some(Worth::pure(o));
        }
        self.items.push(item);
        self.job.as_mut().unwrap().bank -= price;
        self.notify(format!(
            "{}   /   {price:.0} CR   /   ON THE SHELF",
            spec.name
        ));
    }
}
