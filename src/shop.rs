//! The supply shop on the station. What is bought there waits in crates in the cargo bay,
//! to be carried or carted to the ship. See parcel.rs.
use glam::Vec3;
use crate::{asteroid::ORES, items::Item, modules::catalog, salvage::Worth, sim::Sim};
/// What there is to buy, by item id, and the price of each. A metal always costs
/// more than the buyer next door pays for it.
pub const STOCK: [(&str, f32); 34] = [
    ("FOAM", 150.),
    ("PLATES", 300.),
    ("MEDKIT", 250.),
    ("OXYGEN_PACK", 150.),
    ("DOOR_SEAL", 250.),
    ("METAL_CUBE", 900.),
    ("AMMO", 400.),
    ("SHELLS", 700.),
    ("SLUGS", 900.),
    ("TORPEDO", 1500.),
    ("HEAVY_SHELL", 1300.),
    ("CHARGE", 600.),
    ("BLASTING_CHARGE", 900.),
    ("ROUNDS", 150.),
    ("PISTOL", 500.),
    ("SHOTGUN", 900.),
    ("AIR_TANK", 200.),
    ("BREATHER", 800.),
    ("QUENCHER", 700.),
    ("WELDER", 400.),
    ("CUTTER", 600.),
    ("SPRAYER", 300.),
    ("SAW", 500.),
    ("DRILL", 700.),
    ("EXTINGUISHER", 200.),
    ("GRAPPLE", 400.),
    ("JETS", 1800.),
    ("EXOSKELETON", 2400.),
    ("BIO_ARM", 800.),
    ("ROBOT_ARM", 1400.),
    ("CLAW_ARM", 1400.),
    ("BIO_LEG", 800.),
    ("ROBOT_LEG", 1400.),
    ("CLAW_LEG", 1400.),
];
/// On the screen: how many to a page, the first row, how many rows each takes,
/// and the row from which a touch turns the page.
pub const PAGE: usize = 10;
pub const LIST: (usize, usize) = (1, 2);
pub const TURN: usize = 22;
pub const ROOM: &str = "SUPPLY SHOP";
/// A new one of a kind. It is on its way, so where does not matter yet.
pub(crate) fn goods(kind: usize) -> Item {
    let mut item = Item::new(kind, Vec3::ZERO);
    let ore = ORES.iter().position(|o| o.cube == item.spec().id);
    item.worth = ore.map(Worth::pure);
    item
}
impl Sim {
    /// Whoever has to clear the crew for an item first.
    pub fn withheld(&self, kind: usize) -> Option<&'static str> {
        let i = &catalog().items[kind];
        i.locked.as_deref().filter(|_| !self.unlocked(&i.id))
    }
    /// What is on the page of the price list that shows: number, name, price, and who has to
    /// clear the crew for it first.
    pub fn price_list(&self) -> impl Iterator<Item = (usize, &'static str, f32, Option<&'static str>)> + '_ {
        let page = self.job.as_ref().map_or(0, |j| j.page);
        let all = STOCK.iter().enumerate().filter_map(|(k, (id, price))| {
            let kind = crate::modules::item(id)?;
            Some((k, catalog().items[kind].name.as_str(), *price, self.withheld(kind)))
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
        if let Some(who) = self.withheld(kind) {
            return self.notify(format!("{}   /   THE {who} HAS TO CLEAR YOU FOR IT", spec.name));
        }
        let bank = self.job.as_ref().map_or(0., |j| j.bank);
        if bank < price {
            let text = format!("{} COSTS {price:.0} CR   /   YOU HAVE {bank:.0}", spec.name);
            return self.notify(text);
        }
        if !self.ship_out(vec![goods(kind)]).is_empty() {
            return self.notify("NO ROOM IN THE CARGO BAY   /   TAKE YOUR CRATES FIRST");
        }
        self.job.as_mut().unwrap().bank -= price;
        self.notify(format!(
            "{}   /   {price:.0} CR   /   IN A CRATE IN THE CARGO BAY, BY THE SCRAP BUYER",
            spec.name
        ));
    }
}
