//! The raider: shooting it, boarding it, and bumping into it.
use crate::common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    flight::Input,
    modules::System,
    parts::{Design, HULLS},
    ship::Role,
    sim::{Mode, Sim},
};
fn preset(name: &str) -> Sim {
    let text = HULLS.iter().find(|p| p.0 == name).unwrap().1;
    supplied(Sim::from_design(&Design::from_text(text).expect("valid ship")).with_raider())
}
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default())
    }
}
/// Run until something is true, or give up. How long it takes is up to balance.
fn until(s: &mut Sim, i: Input, seconds: usize, done: impl Fn(&Sim) -> bool) -> bool {
    (0..seconds * 60).any(|_| {
        s.step(i);
        done(s)
    })
}
/// Leave through space, open the airlock, take the helm and fly off in it.
#[test]
fn board_and_steal_the_raider() {
    let mut s = preset("GUNSHIP");
    let o = s.other.as_ref().unwrap();
    let lock = o
        .ship
        .pods
        .iter()
        .position(|p| p.spec.name == "AIRLOCK")
        .unwrap();
    let pod = &o.ship.pods[lock];
    let out = pod.facing.as_vec3();
    let door = pod.center + out * 60.;
    // Drift in from a few metres off the airlock.
    let link = nominal::encounter::Link::new(&o.flight, &s.flight);
    s.pos = link.point(door);
    s.step(Input::default());
    assert_eq!(s.name, "RAIDER");
    assert!(s.bay().is_none());
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, -out);
    let ahead = Input {
        axes: Vec3::NEG_Z,
        ..Default::default()
    };
    for _ in 0..90 {
        s.step(ahead);
    }
    let deep = |s: &Sim| s.pos.distance(s.ship.pods[lock].center);
    assert!(deep(&s) > 30., "the outer hatch is shut");
    s.hatch();
    step(&mut s, 60);
    assert!(until(&mut s, ahead, 20, |s| s.bay() == Some(lock) && deep(s) < 20.));
    // Its own machinery works for whoever is aboard.
    s.pos = s.ship.pods[0].mount.seat;
    s.head = Quat::from_rotation_x(-0.6);
    s.velocity = Vec3::ZERO;
    s.use_station();
    assert_eq!(s.mode, Mode::Console(Role::Bridge));
    assert!(!s.autopilot);
    let from = s.flight.pos;
    for _ in 0..240 {
        s.step(ahead);
    }
    assert!(s.flight.pos.distance(from) > 0.1);
    let home = s.other.as_ref().unwrap();
    assert!(home.mine && home.flight.velocity.length() < 1e-3);
    // A reset still brings back your own ship.
    let fresh = s.rebuild();
    assert!(fresh.design.unwrap().with(System::WeaponsStation) > 0);
}
