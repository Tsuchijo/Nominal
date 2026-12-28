//! The supply shop, and gold in the storerooms of raiders.
use nominal::{
    asteroid::ORES,
    items::Item,
    parts::{Design, HULLS},
    shop::{PAGE, ROOM, STOCK},
    sim::Sim,
};
fn tug() -> Design {
    let p = HULLS.iter().find(|p| p.0 == "SALVAGE TUG").unwrap();
    Design::from_text(p.1).unwrap()
}
fn station(credits: f32) -> Sim {
    let mut s = Sim::station(&tug(), 7, true);
    s.job.as_mut().unwrap().bank = credits;
    s
}
fn bank(s: &Sim) -> f32 {
    s.job.as_ref().unwrap().bank
}
fn shelved(s: &Sim) -> Vec<&Item> {
    let shop = s.ship.pods.iter().position(|p| p.spec.name == ROOM);
    let there = |i: &&Item| i.slot.is_some() && s.ship.tile_pod(i.pos) == shop;
    s.items.iter().filter(there).collect()
}
#[test]
fn credits_buy_things_that_land_on_the_shelf() {
    let mut s = station(1e6);
    assert!(shelved(&s).is_empty());
    let (id, price) = STOCK[0];
    s.buy(0);
    assert_eq!(bank(&s), 1e6 - price);
    let all = shelved(&s);
    assert!(all.len() == 1 && all[0].spec().id == id);
}
#[test]
fn nobody_buys_on_credit_or_onto_full_shelves() {
    let mut s = station(STOCK[0].1 - 1.);
    s.buy(0);
    assert!(shelved(&s).is_empty() && bank(&s) == STOCK[0].1 - 1.);
    s.job.as_mut().unwrap().bank = 1e6;
    for _ in 0..40 {
        s.buy(0);
    }
    let n = shelved(&s).len();
    assert!(n > 0 && n < 40);
    assert_eq!(bank(&s), 1e6 - n as f32 * STOCK[0].1);
}
#[test]
fn everything_in_stock_can_be_had_and_nothing_sells_back_at_a_profit() {
    for (k, (id, price)) in STOCK.iter().enumerate() {
        let mut s = station(1e6);
        s.buy(k);
        let all = shelved(&s);
        assert!(all.len() == 1 && all[0].spec().id == *id, "{id}");
        let worth = all[0].worth.as_ref().map_or(0., |w| s.price(w));
        assert!(worth < *price, "{id}");
        assert_eq!(worth > 0., ORES.iter().any(|o| o.cube == *id), "{id}");
    }
}
/// Look at each row of the price list from in front of it, and click.
#[test]
fn a_touch_on_the_price_list_buys_and_turns_the_page() {
    let mut s = station(1e6);
    let shop = s.ship.pods.iter().find(|p| p.spec.name == ROOM).unwrap();
    let panel = shop.mount.panel.unwrap();
    let touch = |s: &mut Sim, row: f32| {
        let at = panel.corner + panel.across * 16. + panel.down * (row + 0.5);
        s.pos = panel.corner + panel.across * 16. + panel.down * 12. + panel.normal() * 24.;
        s.head = glam::Quat::from_rotation_arc(glam::Vec3::NEG_Z, (at - s.pos).normalize());
        s.click();
    };
    touch(&mut s, 3.);
    assert_eq!(shelved(&s).len(), 1, "{}", s.message);
    assert_eq!(shelved(&s)[0].spec().id, STOCK[1].0);
    touch(&mut s, 22.);
    assert_eq!(s.price_list().next().unwrap().0, PAGE);
    assert_eq!(shelved(&s).len(), 1);
}
#[test]
fn raiders_keep_gold_in_a_storeroom_that_sells() {
    for s in [
        Sim::hunt(&tug(), 7, 0, false),
        Sim::hunt_heavy(&tug(), 7, false),
    ] {
        let o = s.other.as_ref().unwrap();
        let gold: Vec<&Item> = o
            .items
            .iter()
            .filter(|i| i.spec().id == "GOLD_CUBE")
            .collect();
        assert!(!gold.is_empty(), "{}", o.name);
        for g in gold {
            assert!(g.slot.is_some() && s.price(g.worth.as_ref().unwrap()) > 0.);
        }
    }
}
