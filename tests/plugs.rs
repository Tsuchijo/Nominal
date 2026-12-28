//! Energy plugs: what reactors run on, how they are swapped, and where they come
//! from.
mod common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    asteroid::{Metals, ORES, RADIOACTIVE},
    coop::Action,
    flight::Input,
    modules::{item, Stat, System},
    parts::{Design, PRESETS},
    plugs::{output, CHARGE, COOK, FULL},
    press::{cube, Tray},
    salvage::Worth,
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
fn the_refinery_makes_plugs() {
    let mut s = tug();
    let i = s
        .ship
        .pods
        .iter()
        .position(|p| p.system == System::Refinery);
    let i = i.expect("a refinery on the tug");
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
    assert_eq!(s.aimed_refinery(), Some(i));
    s.act(Action::Primary);
    assert!(s.carry.is_none() && s.press.hot > 0., "{}", s.message);
    assert!((s.takings().1 - worth).abs() < 1., "it still sells");
    let plugs = |s: &Sim| {
        let trays = s.piles.iter().filter(|p| p.tray == Tray::Plugs);
        trays.map(|p| p.count().0).sum::<usize>()
    };
    rest(&mut s, COOK * 0.5);
    assert_eq!(plugs(&s), 0);
    rest(&mut s, COOK * 2.);
    assert_eq!(plugs(&s), 2);
    assert!(s.press.hot < 1e-4);
    // Off the tray and into a reactor.
    let k = s.piles.iter().position(|p| p.tray == Tray::Plugs).unwrap();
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
fn the_refinery_wants_radioactives() {
    let mut s = tug();
    let i = s
        .ship
        .pods
        .iter()
        .position(|p| p.system == System::Refinery);
    let i = i.unwrap();
    for k in (0..ORES.len()).filter(|k| *k != RADIOACTIVE) {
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
        assert_ne!(s.offer(), Some(nominal::items::Offer::Refine));
        s.act(Action::Primary);
        assert_eq!(s.press.hot, 0.);
        s.carry = None;
    }
}
