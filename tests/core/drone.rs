//! Drones: getting them out of their bay and back, what they do out there, and
//! putting them back together.
use glam::Vec3;
use nominal::{
    coop::Action,
    drone::BATTERY_LIFE,
    flight::Input,
    parts::{Design, HULLS},
    ship::Role,
    sim::{Mode, Sim},
};
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default());
    }
}
fn design() -> Design {
    let text = HULLS.iter().find(|p| p.0 == "DRONE SHIP").unwrap().1;
    Design::from_text(text).unwrap()
}
fn sit(s: &mut Sim) {
    let desk = s.ship.pods.iter().position(|p| p.spec.role == Role::Drone);
    s.station = desk.unwrap();
    s.pos = s.ship.pods[s.station].mount.seat;
    s.mode = Mode::Console(Role::Drone);
    s.camera = 0;
    step(s, 1);
}
/// At the desk, with everything quiet.
fn carrier() -> Sim {
    let mut s = Sim::from_design(&design());
    step(&mut s, 2);
    sit(&mut s);
    s
}
fn bay(s: &Sim) -> usize {
    s.cradles()[0].0
}
/// Where a drone is, in cells of the ship.
fn spot(s: &Sim, k: usize) -> Vec3 {
    s.drone_body(k).unwrap().relative(&s.flight).0
}
fn open(s: &mut Sim) {
    s.act(Action::Spin);
    step(s, 60 * 20);
    assert!(s.bay_open(bay(s)), "{}", s.message);
}
fn hold(s: &mut Sim, axes: Vec3, n: usize) {
    for _ in 0..n {
        s.step(Input {
            axes,
            ..Default::default()
        });
    }
}
/// Out in the open, some way ahead of the bay.
fn launched() -> Sim {
    let mut s = carrier();
    open(&mut s);
    s.act(Action::Hatch);
    let from = spot(&s, 0);
    hold(&mut s, Vec3::NEG_Z, 60 * 4);
    step(&mut s, 90);
    let out = spot(&s, 0) - from;
    assert!(out.z < -150., "it only got {out}");
    s
}
#[test]
fn one_flies_out_and_comes_home() {
    let mut s = launched();
    assert!(s.fleet.all[0].state.whole > 0.99);
    assert!(s.docked(1));
    // It keeps still beside a ship that moves off.
    let was = spot(&s, 0);
    s.flight.velocity += Vec3::new(0., 1., 0.);
    s.use_station();
    step(&mut s, 60 * 5);
    assert!(spot(&s, 0).distance(was) < 30., "{}", spot(&s, 0) - was);
    let used = BATTERY_LIFE - s.fleet.all[0].charge;
    assert!(used > 1.);
    sit(&mut s);
    // Too far off to dock.
    s.act(Action::Hatch);
    assert!(!s.fleet.all[0].docking(), "{}", s.message);
    // Back the way it came, by eye.
    let home = s.cradles()[0].1;
    for _ in 0..60 * 30 {
        let to = home - spot(&s, 0);
        if to.length() < 50. {
            break;
        }
        // Line up first.
        let side = to.with_z(0.);
        let way = if side.length() > 2. { side } else { to };
        let axes = way.map(|v| if v.abs() > 1. { v.signum() } else { 0. });
        hold(&mut s, axes * Vec3::splat(0.3), 1);
    }
    s.act(Action::Hatch);
    assert!(s.fleet.all[0].docking(), "{}", home - spot(&s, 0));
    step(&mut s, 60 * 9);
    assert!(s.docked(0), "{} {}", s.message, home - spot(&s, 0));
    step(&mut s, 60 * 10);
    assert!((s.fleet.all[0].charge - BATTERY_LIFE).abs() < 0.01);
}
