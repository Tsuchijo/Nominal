//! Energy plugs: what reactors run on, how they are swapped, and where they come
//! from.
mod common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    asteroid::{Metals, ALUMINUM, ICE, IRON, ORES, RADIOACTIVE, TUNGSTEN},
    coop::Action,
    craft::RECIPES,
    flight::Input,
    modules::{item, Stat, System},
    parts::{Design, PRESETS},
    plugs::{output, FULL},
    press::{cube, Tray},
    salvage::Worth,
    ship::Device,
    sim::{Mode, Sim, Tool},
};
fn ship(reactor: &str) -> (Sim, usize) {
    let (big, z) = (reactor == "REACTOR_LARGE", 1);
    let end = if big { 3 } else { 2 };
    let text = format!("BRIDGE 0 0 0 0\n{reactor} 0 0 {z} 0\nENGINE 0 0 {end} 0\n");
    let s = Sim::from_design(&Design::from_text(&text).unwrap());
    let i = s.ship.pods.iter().position(|p| p.system == System::Reactor);
    (s, i.unwrap())
}
fn tug() -> Sim {
    let p = PRESETS
        .iter()
        .find(|p| p.0 == "SALVAGE TUG")
        .expect("a tug");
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
/// In front of a socket, looking into it.
fn face(s: &mut Sim, pod: usize, k: usize) {
    let p = s.ship.pods[pod].mount.plugs[k].expect("a socket");
    let to = p.base.as_vec3() + 0.5;
    // From the middle of the room, as somebody floating there would.
    let at = (to + p.out.as_vec3() * 24.).with_y(s.ship.pods[pod].center.y);
    look(s, at, to);
    let hit = s.hull.pick(s.pos, s.basis()[0]);
    let name = s.ship.pods[pod].spec.name;
    assert_eq!(s.aimed_plug(), Some((pod, k)), "{name} {at} {to} {hit:?}");
}
fn power(s: &mut Sim) -> f32 {
    s.step(Input::default());
    if s.ship.supply {
        s.ship.capacity
    } else {
        0.
    }
}
const SLUGS: usize = 4;
const CHARGE: f32 = RECIPES[0].need;
const COOK: f32 = RECIPES[0].time;
const ALL: [&str; 4] = [
    "REACTOR_COMPACT",
    "REACTOR",
    "REACTOR_HEAVY",
    "REACTOR_LARGE",
];
#[test]
fn bigger_reactors_take_more_plugs() {
    let mut last = 0;
    for id in ALL {
        let (mut s, i) = ship(id);
        let n = s.ship.pods[i].sockets();
        assert_eq!(n, s.ship.pods[i].stats.get(Stat::Plugs) as usize, "{id}");
        assert!(n > last, "{id}");
        last = n;
        let rated = s.ship.pods[i].stats.get(Stat::Power);
        assert_eq!(power(&mut s), rated, "{id} is new");
    }
}
/// Plugs are all they need.
#[test]
fn reactors_burn_no_fuel() {
    for id in ALL {
        let (mut s, i) = ship(id);
        for p in &mut s.ship.pods {
            p.fuel = 0.;
        }
        rest(&mut s, 0.5);
        assert!(s.ship.supply && s.ship.pods[i].running(), "{id}");
        assert_eq!(s.ship.pods[i].stats.get(Stat::Burn), 0., "{id}");
    }
}
/// Every one of them can be reached, pulled out, and put back.
#[test]
fn plugs_come_out_and_go_in() {
    for id in ALL {
        let (mut s, i) = ship(id);
        let n = s.ship.pods[i].sockets();
        let full = power(&mut s);
        for k in 0..n {
            let before = s.hull.cells.clone();
            face(&mut s, i, k);
            s.act(Action::Primary);
            assert!(s.ship.pods[i].plugs[k].is_none(), "{id} {k} {}", s.message);
            let held = s.carry.expect("a plug in hand");
            assert!(s.items[held].spec().plug);
            let less = power(&mut s);
            let share = full * (n - 1) as f32 / n as f32;
            assert!((less - share).abs() < 0.01, "{id}: {less} of {full}");
            face(&mut s, i, k);
            s.act(Action::Primary);
            assert!(s.carry.is_none() && s.ship.pods[i].plugs[k].is_some());
            assert!(s.hull.cells == before, "{id} {k} looks as it did");
            assert!((power(&mut s) - full).abs() < 0.01);
        }
        assert!(s.ship.pods.iter().all(|p| p.connected && p.online), "{id}");
    }
}
/// A click with a new one in hand trades it for the old one.
#[test]
fn a_worn_plug_is_swapped() {
    let (mut s, i) = ship("REACTOR");
    let full = power(&mut s);
    s.set_plug(i, 0, Some(0.));
    let low = power(&mut s);
    assert!(
        low < full && low > full * 0.5,
        "a spent one still gives a little"
    );
    let new = nominal::items::Item::new(item("ENERGY_PLUG").unwrap(), s.pos);
    s.items.push(new);
    s.carry = Some(s.items.len() - 1);
    face(&mut s, i, 0);
    s.act(Action::Primary);
    assert!((power(&mut s) - full).abs() < 0.01);
    let old = &s.items[s.carry.expect("the old one")];
    assert_eq!(old.fill, Some(0));
    assert!(s.item_tag(old).contains("0 % LEFT"));
}
/// They wear with the load, and only then.
#[test]
fn plugs_wear_with_the_load() {
    let left = |s: &Sim, i: usize| s.ship.pods[i].plugs[0].unwrap();
    let (mut s, i) = ship("REACTOR");
    rest(&mut s, 5.);
    let used = FULL - left(&s, i);
    assert!(used > 0. && used < 5.1, "{used}");
    s.ship.tripped = true;
    let before = left(&s, i);
    s.step(Input::default());
    assert_eq!(left(&s, i), before);
    assert!(output(FULL) == 1. && output(FULL * 0.5) == 1.);
    assert!(output(0.) > 0. && output(FULL * 0.1) < 1.);
}
/// Shooting one to pieces takes its power, and the gauge goes dark.
#[test]
fn a_plug_can_be_destroyed() {
    let (mut s, i) = ship("REACTOR_HEAVY");
    let full = power(&mut s);
    let c = s.ship.pods[i].mount.plugs[1].unwrap().base.as_vec3();
    s.hull.cut(c - Vec3::X * 6., c + Vec3::X * 3., 4.);
    s.fracture();
    power(&mut s);
    assert!(power(&mut s) < full);
    assert!(s.ship.pods[i].plugs[1].is_none(), "{}", s.message);
    assert!(s.ship.pods[i].plugs[3].is_some());
}
/// A radioactive cube goes in, and a plug comes out on the tray.
#[test]
fn the_crafter_makes_plugs() {
    let mut s = tug();
    let i = s.ship.pods.iter().position(|p| p.system == System::Crafter);
    let i = i.expect("a crafter on the tug");
    let metals = {
        let mut m = Metals::default();
        m[RADIOACTIVE] = 2. * CHARGE;
        m
    };
    let w = Worth {
        tonnes: 2. * CHARGE,
        metals,
        ..Default::default()
    };
    let worth = s.price(&w);
    s.items.push(cube(w, s.pos).unwrap());
    s.carry = Some(s.items.len() - 1);
    let (lo, hi) = s.ship.pods[i].bounds.unwrap();
    let to = (lo + hi).as_vec3() * 0.5;
    let out = s.ship.pods[i].normal.as_vec3();
    look(&mut s, to + out * 45., to);
    assert_eq!(s.aimed_crafter(), Some(i));
    s.act(Action::Primary);
    assert!(
        s.carry.is_none() && s.press.vats[0].held > 0.,
        "{}",
        s.message
    );
    assert!((s.takings().1 - worth).abs() < 1., "it still sells");
    let plugs = |s: &Sim| {
        let trays = s.piles.iter().filter(|p| p.tray == Tray::Made);
        trays.map(|p| p.count().0).sum::<usize>()
    };
    rest(&mut s, COOK * 0.5);
    assert_eq!(plugs(&s), 0);
    rest(&mut s, COOK * 2.);
    assert_eq!(plugs(&s), 2);
    assert!(s.press.vats[0].held < 1e-4);
    // Off the tray and into a reactor.
    let k = s.piles.iter().position(|p| p.tray == Tray::Made).unwrap();
    let (lo, hi) = s.piles[k].place(0);
    let to = (lo + hi + 1).as_vec3() * 0.5;
    let out = s.ship.pods[i].normal.as_vec3();
    look(&mut s, to + out * 30., to);
    s.act(Action::Primary);
    let held = s.carry.expect("a plug");
    assert!(s.items[held].spec().plug && s.items[held].fill.is_none());
}
/// Nothing else goes in.
#[test]
fn the_crafter_leaves_other_metals() {
    let mut s = tug();
    let i = s.ship.pods.iter().position(|p| p.system == System::Crafter);
    let i = i.unwrap();
    for k in (0..ORES.len()).filter(|k| RECIPES.iter().all(|r| r.ore != *k)) {
        let mut w = Worth {
            tonnes: 0.25,
            ..Default::default()
        };
        w.metals[k] = 0.25;
        s.items.push(cube(w, s.pos).unwrap());
        s.carry = Some(s.items.len() - 1);
        let (lo, hi) = s.ship.pods[i].bounds.unwrap();
        let to = (lo + hi).as_vec3() * 0.5;
        let out = s.ship.pods[i].normal.as_vec3();
        look(&mut s, to + out * 45., to);
        let offer = s.offer();
        assert!(!matches!(offer, Some(nominal::items::Offer::Feed(_))));
        s.act(Action::Primary);
        assert!(s.press.vats.iter().all(|v| v.held == 0.));
        s.carry = None;
    }
}
/// The tug with one tungsten cube in the crafter, and the crafter.
fn rolling() -> (Sim, usize) {
    fed(TUNGSTEN)
}
fn fed(ore: usize) -> (Sim, usize) {
    let mut s = tug();
    let i = s.ship.pods.iter().position(|p| p.system == System::Crafter);
    let i = i.expect("a crafter on the tug");
    let load = ORES[ore].load;
    let mut w = Worth {
        tonnes: load,
        ..Default::default()
    };
    w.metals[ore] = load;
    s.items.push(cube(w, s.pos).unwrap());
    s.carry = Some(s.items.len() - 1);
    let (lo, hi) = s.ship.pods[i].bounds.unwrap();
    let to = (lo + hi).as_vec3() * 0.5;
    let out = s.ship.pods[i].normal.as_vec3();
    look(&mut s, to + out * 45., to);
    s.act(Action::Primary);
    assert!(s.carry.is_none(), "{}", s.message);
    (s, i)
}
/// One cube is enough for a case that a railgun takes. It weighs as much.
#[test]
fn the_crafter_rolls_slugs() {
    let (mut s, _) = rolling();
    let r = &RECIPES[SLUGS];
    let made = |s: &Sim| {
        let trays = s.piles.iter().filter(|p| p.tray == Tray::Made);
        trays.map(|p| p.count().0).sum::<usize>()
    };
    rest(&mut s, r.time * 0.8);
    assert_eq!(made(&s), 0);
    rest(&mut s, r.time * 0.4);
    assert_eq!(made(&s), 1);
    assert!(s.press.vats[SLUGS].held < 1e-4);
    let spec = &nominal::modules::catalog().items[item(r.item.unwrap()).unwrap()];
    assert!(spec.feeds.contains(&System::Railgun));
    assert!((spec.mass - r.need).abs() < 1e-3, "nothing out of nothing");
}
/// It draws a lot of power while it works, and none otherwise.
#[test]
fn the_crafter_is_hungry() {
    let (mut s, i) = rolling();
    let draw = s.ship.pods[i].stats.get(Stat::Draw);
    let others = s
        .ship
        .circuits
        .iter()
        .filter(|c| c.device != Device::Crafter);
    let most = others.map(|c| c.mw).fold(0., f32::max);
    assert!(
        draw > most,
        "more than anything else that runs: {draw} {most}"
    );
    let before = s.ship.load;
    rest(&mut s, 0.1);
    assert!((s.ship.load - before - draw).abs() < 0.5);
    // Without its circuit it stops, and goes on later.
    let row = s.ship.circuits.iter().find(|c| c.device == Device::Crafter);
    let row = row.unwrap().row;
    s.ship.switch(row);
    rest(&mut s, 0.1);
    let work = s.press.vats[SLUGS].work;
    rest(&mut s, 1.);
    assert_eq!(s.press.vats[SLUGS].work, work);
    assert_eq!(s.craft_state(), nominal::craft::State::NoPower);
    s.ship.switch(row);
    rest(&mut s, RECIPES[SLUGS].time);
    assert_eq!(s.press.vats[SLUGS].held, 0.);
    rest(&mut s, 0.1);
    assert!((s.ship.load - before).abs() < 0.5);
}
/// A ship without that much to spare trips its breaker.
#[test]
fn a_weak_ship_cannot_run_the_crafter() {
    let (mut s, _) = rolling();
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
/// The tug can run its own, as it comes from the yard and at rest.
#[test]
fn the_tug_has_the_power_for_it() {
    let p = PRESETS
        .iter()
        .find(|p| p.0 == "SALVAGE TUG")
        .expect("a tug");
    let mut s = Sim::mining(&Design::from_text(p.1).unwrap(), 7, 0, false);
    rest(&mut s, 1.);
    println!("{:.1} of {:.1} MW before", s.ship.load, s.ship.capacity);
    s.press.vats[SLUGS].held = RECIPES[SLUGS].need;
    rest(&mut s, RECIPES[SLUGS].time * 0.5);
    println!("{:.1} of {:.1} MW rolling", s.ship.load, s.ship.capacity);
    rest(&mut s, RECIPES[SLUGS].time * 0.6);
    assert!(!s.ship.tripped && s.press.vats[SLUGS].held < 1e-4);
    assert!(s.coolant < 90., "{}", s.coolant);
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
/// Worn plugs and a half rolled case must not leave a ship stuck: plugs go first and
/// take little power, and the case is finished afterwards.
#[test]
fn plugs_go_before_slugs() {
    let (mut s, i) = rolling();
    let full = s.ship.pods[i].stats.get(Stat::Draw);
    let draw = |s: &Sim| {
        let mut all = s.ship.circuits.iter();
        all.find(|c| c.device == Device::Crafter).unwrap().mw
    };
    rest(&mut s, 5.);
    assert_eq!((s.job(), draw(&s)), (Some(SLUGS), full));
    let work = s.press.vats[SLUGS].work;
    s.press.vats[0].held = CHARGE;
    rest(&mut s, 1.);
    assert_eq!(s.job(), Some(0));
    assert!(draw(&s) > 0. && draw(&s) < full * 0.2);
    rest(&mut s, COOK - 1.5);
    assert_eq!(s.press.vats[SLUGS].work, work, "the case waits");
    rest(&mut s, 1. + RECIPES[SLUGS].time - work);
    let tray = s.piles.iter().find(|p| p.tray == Tray::Made).unwrap();
    assert_eq!(tray.count().0, 2, "a plug and a case");
    rest(&mut s, 0.1);
    assert_eq!((s.job(), draw(&s)), (None, 0.));
}
/// With nowhere to put the next piece it waits, and draws nothing.
#[test]
fn a_full_tray_stops_the_crafter() {
    let mut s = tug();
    s.press.vats[0].held = CHARGE * 4.;
    rest(&mut s, COOK * 4.2);
    assert_eq!(s.craft_state(), nominal::craft::State::Full);
    let mut all = s.ship.circuits.iter();
    assert_eq!(all.find(|c| c.device == Device::Crafter).unwrap().mw, 0.);
    let k = s.piles.iter().position(|p| p.tray == Tray::Made).unwrap();
    assert_eq!(s.piles[k].count().0, 3);
}
/// A cube of iron becomes as many tonnes of hull plates, a tray at a time.
#[test]
fn the_crafter_makes_hull_plates() {
    let (mut s, i) = fed(IRON);
    let r = RECIPES.iter().find(|r| r.ore == IRON).unwrap();
    let kind = item(r.item.unwrap()).unwrap();
    let spec = &nominal::modules::catalog().items[kind];
    assert!(spec.plate && (spec.mass - r.need).abs() < 1e-3);
    let k = s.piles.iter().position(|p| p.tray == Tray::Made).unwrap();
    let mut made = 0;
    for _ in 0..2 {
        rest(&mut s, r.time * 3.2);
        for j in 0..3 {
            if s.piles[k].cubes[j].is_none() {
                continue;
            }
            // Into the hand, and away.
            let (lo, hi) = s.piles[k].place(j);
            let to = (lo + hi + 1).as_vec3() * 0.5;
            let out = s.ship.pods[i].normal.as_vec3();
            look(&mut s, to + out * 30., to);
            s.act(Action::Primary);
            let c = s.carry.take().expect("plates in hand");
            assert_eq!(s.items[c].kind, kind);
            s.items[c].pos += out * 60.;
            made += 1;
        }
    }
    assert_eq!(made, (ORES[IRON].load / r.need).round() as usize);
    assert_eq!(s.craft_state(), nominal::craft::State::Empty);
}
/// Aluminum becomes full canisters of foam that weigh as much.
#[test]
fn the_crafter_makes_foam() {
    let (mut s, _) = fed(ALUMINUM);
    let r = RECIPES.iter().find(|r| r.ore == ALUMINUM).unwrap();
    let kind = item(r.item.unwrap()).unwrap();
    let spec = &nominal::modules::catalog().items[kind];
    assert!(spec.foam && (spec.mass - r.need).abs() < 1e-3);
    rest(&mut s, r.time * 3.2);
    let tray = s.piles.iter().find(|p| p.tray == Tray::Made).unwrap();
    assert_eq!(tray.count().0, 3);
    let mut made = tray.cubes.iter().flatten();
    assert!(made.all(|c| c.item.kind == kind && c.item.fill.is_none()));
    let left = s.press.vats.iter().map(|v| v.held).sum::<f32>();
    assert!((left - (ORES[ALUMINUM].load - 3. * r.need)).abs() < 1e-3);
}
/// In order of power, or a ship that is short of it could get stuck.
#[test]
fn recipes_go_from_the_least_power_to_the_most() {
    assert!(RECIPES.windows(2).all(|r| r[0].effort < r[1].effort));
}
/// Ice becomes as much fuel, in the tanks. Full tanks hold up nothing else.
#[test]
fn the_crafter_makes_fuel_from_ice() {
    let (mut s, _) = fed(ICE);
    let k = RECIPES.iter().position(|r| r.ore == ICE).unwrap();
    let r = &RECIPES[k];
    let full = s.ship.tankage();
    s.ship
        .pods
        .iter_mut()
        .for_each(|p| p.fuel = p.stats.get(Stat::Fuel));
    rest(&mut s, 1.);
    assert_eq!(s.craft_state(), nominal::craft::State::Full);
    s.press.vats[SLUGS].held = RECIPES[SLUGS].need;
    rest(&mut s, RECIPES[SLUGS].time + 1.);
    assert_eq!(s.press.vats[SLUGS].held, 0., "slugs in the meantime");
    assert_eq!(s.press.vats[k].held, ORES[ICE].load);
    // Now there is room. A full tray is not in the way.
    for p in &mut s.ship.pods {
        p.fuel *= 0.5;
    }
    s.press.vats[0].held = CHARGE * 3.;
    let mass = |s: &Sim| s.ship.fuel() + s.press.vats[k].held;
    rest(&mut s, COOK * 2.1);
    let before = mass(&s);
    rest(&mut s, r.time * 4.2);
    let made = s.ship.fuel() - full * 0.5;
    println!("{made} T of fuel, {full} T fit");
    assert!(s.press.vats[k].held < 1e-3 && s.press.vats[0].held > 0.);
    // Life support burns a trace of it.
    assert!((mass(&s) - before).abs() < 0.02);
    assert!((made - ORES[ICE].load).abs() < 0.03);
}
