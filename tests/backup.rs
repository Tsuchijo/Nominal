//! Emergency life support on a power port.
use glam::Vec3;
use nominal::{
    backup::TANK,
    coop::Action,
    flight::Input,
    items::{Item, Offer},
    life::Supply,
    modules::{item, System},
    pack::Pack,
    parts::Design,
    sim::{Sim, Tool},
};
/// A hub with a port on its wall, a hallway behind it, and no life support plant.
const SHIP: &str =
    "BRIDGE 0 0 0 0\nHUB 0 0 1 0\nHALLWAY 0 0 2 0\nREACTOR 0 0 3 0\n@POWER_PORT 0 0 1 starboard 8 0\n";
const HUB: usize = 1;
fn ship() -> (Sim, usize) {
    let s = Sim::from_design(&Design::from_text(SHIP).unwrap());
    let port = s.ship.pods.iter().position(|p| p.system == System::Socket);
    (s, port.unwrap())
}
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.crew.tank = nominal::locker::TANK;
        s.step(Input {
            brake: true,
            ..Default::default()
        });
    }
}
fn shut(s: &mut Sim, closing: bool) {
    for h in s.hatches.iter_mut().filter(|h| !h.outer) {
        h.closing = closing;
    }
    step(s, 90);
}
fn air(s: &Sim, pod: usize) -> f32 {
    s.cabin.as_ref().unwrap().air.pressure(pod)
}
fn drain(s: &mut Sim, pods: &[usize]) {
    for p in pods {
        s.cabin.as_mut().unwrap().air.add(*p, -0.1);
    }
}
fn face_port(s: &mut Sim, port: usize) {
    let p = &s.ship.pods[port];
    s.pos = p.center + p.normal.as_vec3() * 28.;
    s.velocity = Vec3::ZERO;
    s.head = nominal::camera::level(-p.normal.as_vec3());
}
#[test]
fn a_unit_fills_its_room_and_no_further_than_open_doors() {
    let (mut s, port) = ship();
    shut(&mut s, true);
    assert!(s.fit_unit(port, TANK), "{}", s.message);
    // A full room takes nothing out of the tank.
    step(&mut s, 60 * 5);
    assert_eq!(s.units[0].left, TANK);
    drain(&mut s, &[HUB, 2]);
    step(&mut s, 60);
    assert_eq!(s.units[0].rooms, 1);
    assert!(
        (TANK - s.units[0].left - 1.).abs() < 0.05,
        "a second for one room"
    );
    step(&mut s, 60 * 40);
    assert!(air(&s, HUB) > 0.199 && air(&s, 2) < 0.11);
    let supply = |s: &Sim, pod| s.valves().iter().find(|v| v.pod == pod).unwrap().supply;
    assert_eq!(supply(&s, HUB), Supply::Backup);
    assert_ne!(supply(&s, 2), Supply::Backup);
    // With the doors open it looks after all four, and lasts a quarter as long.
    shut(&mut s, false);
    let n = s.units[0].rooms;
    assert_eq!(n, 4);
    let before = s.units[0].left;
    step(&mut s, 30);
    assert!((before - s.units[0].left - 2.).abs() < 0.1);
    step(&mut s, 60 * 90);
    assert!((0..4).all(|i| air(&s, i) > 0.199));
}
#[test]
fn it_needs_power_and_something_in_the_tank() {
    let (mut s, port) = ship();
    shut(&mut s, true);
    assert!(s.fit_unit(port, 3.));
    drain(&mut s, &[HUB]);
    s.ship.tripped = true;
    s.ship.pods[HUB].charge = 0.;
    step(&mut s, 60);
    assert_eq!((s.units[0].ready, s.units[0].left), (false, 3.));
    let low = air(&s, HUB);
    s.ship.reset();
    step(&mut s, 60 * 6);
    assert!(air(&s, HUB) > low);
    assert_eq!((s.units[0].ready, s.units[0].left), (false, 0.));
    let stuck = air(&s, HUB);
    step(&mut s, 60 * 3);
    assert_eq!(air(&s, HUB), stuck);
    // A fresh tank gets it going again, and the empty one is gone.
    face_port(&mut s, port);
    s.tool = Tool::Hands;
    let n = s.items.len();
    let mut tank = Item::new(item("AIR_TANK").unwrap(), s.pos);
    tank.fill = Some(400);
    s.items.push(tank);
    s.carry = Some(n);
    assert_eq!(s.offer(), Some(Offer::Swap(0)));
    s.handle();
    assert_eq!((s.units[0].left, s.items.len()), (400., n));
    step(&mut s, 60 * 2);
    assert!(air(&s, HUB) > stuck);
}
#[test]
fn it_goes_from_the_back_to_the_port_and_home_again() {
    let (mut s, port) = ship();
    let bare = s.hull.cells.clone();
    let kind = item("BREATHER").unwrap();
    s.back = Some(Pack { kind, left: 200 });
    // Not on a bare wall.
    face_port(&mut s, port);
    s.head = nominal::camera::level(Vec3::NEG_Y);
    s.act(Action::Draw(4));
    assert!(s.back.is_some() && s.units.is_empty());
    face_port(&mut s, port);
    s.act(Action::Draw(4));
    assert!(s.back.is_none(), "{}", s.message);
    assert_eq!(s.units.len(), 1);
    assert!(s.hull.cells != bare);
    // Only one to a port, and it holds on.
    s.fracture();
    assert!(s.debris.bodies.is_empty());
    assert_eq!(s.free_socket(), None);
    s.click();
    assert_eq!(s.back.map(|p| p.left), Some(200), "{}", s.message);
    assert!(s.units.is_empty() && s.hull.cells == bare);
}
#[test]
fn shooting_it_puts_an_end_to_it() {
    let (mut s, port) = ship();
    assert!(s.fit_unit(port, TANK));
    let p = &s.ship.pods[port];
    let c = p.center + p.normal.as_vec3() * 4.;
    s.hull.cut(c, c + 0.1, 5.);
    s.fracture();
    step(&mut s, 2);
    assert!(s.units.is_empty());
}
#[test]
fn a_working_plant_leaves_it_on_standby() {
    let text = SHIP.replace("HALLWAY", "LIFE_SUPPORT");
    let mut s = Sim::from_design(&Design::from_text(&text).unwrap());
    let port = s.ship.pods.iter().position(|p| p.system == System::Socket);
    assert!(s.fit_unit(port.unwrap(), TANK));
    step(&mut s, 1);
    drain(&mut s, &[HUB]);
    step(&mut s, 60 * 5);
    assert_eq!(s.units[0].left, TANK);
}
