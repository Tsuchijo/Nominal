//! The crafter in a hangar: what goes in, what comes out, and what that takes.
mod common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    asteroid::{GOLD, ICE, METAL, ORES},
    coop::Action,
    craft::{State, RECIPES},
    flight::Input,
    items::Offer,
    modules::{item, Stat, System},
    parts::{Design, HULLS},
    press::{cube, Tray},
    salvage::Worth,
    ship::Device,
    sim::{Mode, Sim, Tool},
};
fn tug() -> Sim {
    let p = HULLS.iter().find(|p| p.0 == "SALVAGE TUG").expect("a tug");
    supplied(Sim::mining(&Design::from_text(p.1).unwrap(), 7, 0, false))
}
fn rest(s: &mut Sim, seconds: f32) {
    for _ in 0..(seconds * 60.) as usize {
        s.step(Input::default());
    }
}
fn look(s: &mut Sim, at: Vec3, to: Vec3) {
    s.mode = Mode::Suit;
    s.crew.suited = true;
    s.tool = Tool::Hands;
    s.pos = at;
    s.velocity = Vec3::ZERO;
    let d = (to - at).normalize();
    s.head = Quat::from_rotation_y((-d.x).atan2(-d.z)) * Quat::from_rotation_x(d.y.asin());
}
/// In front of the crafter, looking at it.
fn face(s: &mut Sim) -> usize {
    let i = s.ship.pods.iter().position(|p| p.system == System::Crafter);
    let i = i.expect("a crafter on the tug");
    let (lo, hi) = s.ship.pods[i].bounds.unwrap();
    let to = (lo + hi).as_vec3() * 0.5;
    let out = s.ship.pods[i].normal.as_vec3();
    look(s, to + out * 45., to);
    assert_eq!(s.aimed_crafter(), Some(i));
    i
}
/// The tug with one cube of something in hand, in front of the crafter.
fn holding(ore: usize) -> (Sim, usize) {
    let mut s = tug();
    let mut w = Worth {
        tonnes: ORES[ore].load,
        ..Default::default()
    };
    w.metals[ore] = ORES[ore].load;
    s.items.push(cube(w, s.pos).unwrap());
    s.carry = Some(s.items.len() - 1);
    let i = face(&mut s);
    (s, i)
}
/// The same with that inside, set to make one of the things on its list.
fn fed(product: usize) -> (Sim, usize) {
    let (mut s, i) = holding(RECIPES[product].ore);
    s.act(Action::Primary);
    assert!(s.carry.is_none(), "{}", s.message);
    s.set_product(product);
    (s, i)
}
fn made(s: &Sim) -> usize {
    let trays = s.piles.iter().filter(|p| p.tray == Tray::Made);
    trays.map(|p| p.count().0).sum()
}
fn find(name: &str) -> usize {
    let all = RECIPES.iter().position(|r| r.item == Some(name));
    all.expect("a recipe")
}
fn draw(s: &Sim) -> f32 {
    let mut all = s.ship.circuits.iter();
    all.find(|c| c.device == Device::Crafter).unwrap().mw
}
#[test]
fn metal_and_ice_go_in_and_gold_does_not() {
    for ore in [METAL, ICE] {
        let (mut s, _) = holding(ore);
        let worth = s.takings().1;
        let own = ORES[ore].pay * ORES[ore].load;
        s.act(Action::Primary);
        assert!(s.carry.is_none(), "{}", s.message);
        assert_eq!(s.press.stock[ore], ORES[ore].load);
        assert_eq!(s.recipe().ore, ore, "set to something that takes it");
        let after = s.takings().1;
        assert!(after >= worth && after >= own - 1., "it still sells");
    }
    let (mut s, _) = holding(GOLD);
    assert!(!matches!(s.offer(), Some(Offer::Feed(_))));
    s.act(Action::Primary);
    assert_eq!(s.press.stock, [0.; 3]);
}
/// Everything on the list comes out on the tray, weighs what went in, and is of use.
#[test]
fn it_makes_everything_on_its_list() {
    for (k, r) in RECIPES.iter().enumerate() {
        let Some(id) = r.item else { continue };
        let (mut s, i) = fed(k);
        let before = s.press.stock[r.ore];
        rest(&mut s, r.time * 0.8);
        assert_eq!(made(&s), 0, "{id}");
        rest(&mut s, r.time * 0.3);
        assert_eq!(made(&s), 1, "{id}: {:?}", s.craft_state());
        assert!((before - s.press.stock[r.ore] - r.need).abs() < 1e-3);
        let spec = &nominal::modules::catalog().items[item(id).unwrap()];
        assert!((spec.mass - r.need).abs() < 1e-3, "{id} out of nothing");
        // Off the tray and into the hand.
        let k = s.piles.iter().position(|p| p.tray == Tray::Made).unwrap();
        let (lo, hi) = s.piles[k].place(0);
        let to = (lo + hi + 1).as_vec3() * 0.5;
        let out = s.ship.pods[i].normal.as_vec3();
        look(&mut s, to + out * 30., to);
        s.act(Action::Primary);
        let held = s.carry.expect(id);
        assert_eq!(s.items[held].spec().id, id);
    }
}
/// Water becomes as much fuel, in the tanks. With those full it waits.
#[test]
fn ice_becomes_fuel() {
    let k = RECIPES.iter().position(|r| r.item.is_none()).unwrap();
    let r = &RECIPES[k];
    let (mut s, _) = fed(k);
    let fill = |s: &mut Sim, part: f32| {
        let pods = s.ship.pods.iter_mut();
        pods.for_each(|p| p.fuel = p.stats.get(Stat::Fuel) * part);
    };
    fill(&mut s, 1.);
    rest(&mut s, 1.);
    assert_eq!((s.craft_state(), draw(&s)), (State::Full, 0.));
    fill(&mut s, 0.5);
    let sum = |s: &Sim| s.ship.fuel() + s.press.stock[ICE];
    let (before, tanks) = (sum(&s), s.ship.fuel());
    rest(&mut s, r.time * 4.2);
    assert!(s.press.stock[ICE] < ORES[ICE].load - 3. * r.need);
    assert!(s.ship.fuel() > tanks);
    // Life support burns a trace of it.
    assert!((sum(&s) - before).abs() < 0.03);
}
/// A click with empty hands goes on to the next thing, all the way around.
#[test]
fn empty_hands_pick_what_it_makes() {
    let (mut s, _) = fed(0);
    rest(&mut s, 1.);
    let mut seen = Vec::new();
    for _ in 0..RECIPES.len() {
        seen.push(s.press.product);
        s.act(Action::Primary);
        assert!(s.message.contains(s.recipe().name));
        assert_eq!(s.press.work, 0., "it starts over");
    }
    assert_eq!(s.press.product, 0);
    seen.sort_unstable();
    assert_eq!(seen, (0..RECIPES.len()).collect::<Vec<_>>());
}
/// It draws power while it works, and none otherwise.
#[test]
fn the_crafter_is_hungry() {
    let k = find("SLUGS");
    let (mut s, i) = fed(k);
    let most = s.ship.pods[i].stats.get(Stat::Draw);
    rest(&mut s, 0.1);
    assert!((draw(&s) - most * RECIPES[k].effort).abs() < 1e-3);
    // Without its circuit it stops, and goes on later.
    let row = s.ship.circuits.iter().find(|c| c.device == Device::Crafter);
    let row = row.unwrap().row;
    s.ship.switch(row);
    rest(&mut s, 0.1);
    let work = s.press.work;
    rest(&mut s, 1.);
    assert_eq!((s.press.work, s.craft_state()), (work, State::NoPower));
    s.ship.switch(row);
    rest(&mut s, RECIPES[k].time);
    assert_eq!(made(&s), 1);
    rest(&mut s, 0.1);
    assert_eq!((s.craft_state(), draw(&s)), (State::Empty, 0.));
}
/// A ship without that much to spare trips its breaker.
#[test]
fn a_weak_ship_cannot_run_the_crafter() {
    let (mut s, _) = fed(find("SLUGS"));
    let spare = s.ship.load + 1.;
    for p in &mut s.ship.pods {
        if p.system == System::Reactor {
            p.stats.set(Stat::Power, spare * 0.5);
        }
        p.charge = 0.;
    }
    for _ in 0..60 {
        s.step(Input::default());
        for p in &mut s.ship.pods {
            p.charge = 0.;
        }
    }
    assert!(s.ship.tripped);
}
/// With nowhere to put the next piece it waits, and draws nothing.
#[test]
fn a_full_tray_stops_the_crafter() {
    let k = find("PLATES");
    let (mut s, _) = fed(k);
    rest(&mut s, RECIPES[k].time * 4.2);
    assert_eq!((s.craft_state(), draw(&s)), (State::Full, 0.));
    assert_eq!(made(&s), 3);
}
/// Whichever hangar it is and however it is turned, there is a crafter in it.
#[test]
fn every_hangar_has_a_crafter() {
    let (mut tried, mut done) = (0, None);
    for rot in 0..24 {
        for x in -3..=3 {
            for (y, z) in (-3..=3).flat_map(|y| (-3..=5).map(move |z| (y, z))) {
                let text = format!("COMMAND_DECK 0 0 0 0\nHUB 0 0 3 0\nREACTOR 0 0 4 0\nHANGAR {x} {y} {z} {rot}\n");
                // One place for each way round is enough.
                let d = Design::from_text(&text).filter(|_| done != Some(rot));
                let Some(d) = d.filter(|d| !d.attached().contains(&false)) else {
                    continue;
                };
                done = Some(rot);
                tried += 1;
                let mut s = Sim::from_design(&d);
                let mut pods = s.ship.pods.iter();
                let p = pods.find(|p| p.system == System::Crafter).unwrap();
                let state = (p.connected, p.terminal, p.inside);
                assert_eq!(state, (true, true, true), "{text}");
                let pile = s.piles.iter().find(|p| p.tray == Tray::Made).unwrap();
                assert_eq!(pile.count().1, 3, "room on the tray, {rot}");
                s.fracture();
                assert!(s.debris.bodies.is_empty(), "loose, {rot}");
            }
        }
    }
    println!("{tried} ways round");
    assert!(tried > 3);
}
/// A ship saved with something where the crafter is now still loads.
#[test]
fn older_hangars_still_load() {
    let text = "COMMAND_DECK 0 0 0 0\nBAY_LOCK 0 -1 1 0\nHANGAR -1 -2 -2 0\n";
    let d = Design::from_text(&format!("{text}@SCRAP_CAGE 1 -2 0 fore 8 0 0\n"));
    assert!(d.expect("a ship").gear.is_empty());
}
