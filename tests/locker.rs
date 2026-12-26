//! Suits, lockers and running out of air.
use glam::{Quat, Vec3};
use nominal::{
    flight::Input,
    locker::{BREATH, CHANGE},
    parts::{Design, PRESETS},
    ship::Role,
    sim::{Mode, Sim, Tool},
};
fn step(s: &mut Sim, n: usize) {
    let place = s.pos;
    for _ in 0..n {
        s.step(Input::default());
        if s.mode == Mode::Suit {
            s.pos = place;
            s.velocity = Vec3::ZERO;
        }
    }
}
fn look(s: &mut Sim, p: Vec3) {
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (p - s.pos).normalize());
}
/// In front of the first locker aboard.
fn at_locker(s: &mut Sim) {
    let pod = s.ship.pods.iter().find(|p| p.mount.locker.is_some());
    let pod = pod.expect("a locker");
    let (lo, hi) = pod.mount.locker.unwrap();
    let to = (lo + hi + 1).as_vec3() * 0.5;
    if s.design.is_some() {
        s.pos = pod.center + 0.5;
    }
    look(s, to);
}
fn change(s: &mut Sim) {
    at_locker(s);
    let was = s.crew.suited;
    assert!(s.aimed_locker().is_some());
    s.click();
    step(s, (CHANGE * 60.) as usize - 10);
    assert_eq!(s.crew.suited, was);
    step(s, 20);
    assert_eq!(s.crew.suited, !was);
}
fn scout() -> Sim {
    let mut s = Sim::from_design(&Design::from_text(PRESETS[0].1).unwrap());
    for h in &mut s.hatches {
        h.closing = true;
    }
    step(&mut s, 60);
    s
}
#[test]
fn every_ship_has_a_locker_in_reach() {
    let raider = include_str!("../ships/raider.txt");
    for (_, text) in PRESETS.iter().map(|p| (p.0, p.1)).chain([("", raider)]) {
        change(&mut Sim::from_design(&Design::from_text(text).unwrap()));
    }
    change(&mut Sim::default());
}
#[test]
fn a_suit_keeps_you_off_the_controls_but_not_the_tools() {
    let mut s = scout();
    change(&mut s);
    let k = s
        .ship
        .pods
        .iter()
        .position(|p| p.spec.role == Role::Distribution);
    for pod in [0, k.unwrap()] {
        let p = s.ship.pods[pod].mount.panel.unwrap();
        let to = p.corner + p.across * 16. + p.down * 10.;
        s.pos = to + p.normal() * 20.;
        look(&mut s, to);
        s.use_station();
        assert_eq!(s.mode, Mode::Suit, "{}", s.message);
        let on: Vec<bool> = s.ship.circuits.iter().map(|c| c.requested).collect();
        s.click();
        assert_eq!(s.mode, Mode::Suit);
        assert!(s.ship.circuits.iter().map(|c| c.requested).eq(on));
    }
    s.tool = Tool::Foam;
    let left = s.foam.left;
    for _ in 0..30 {
        s.step(Input {
            trigger: true,
            ..Default::default()
        });
    }
    assert!(s.foam.left < left);
    s.tool = Tool::Hands;
    change(&mut s);
    let p = s.ship.pods[0].mount.panel.unwrap();
    s.pos = p.corner + p.across * 16. + p.down * 10. + p.normal() * 20.;
    look(&mut s, p.corner + p.across * 16. + p.down * 10.);
    s.use_station();
    assert_eq!(s.mode, Mode::Console(Role::Bridge));
}
#[test]
fn thirty_seconds_without_air() {
    let mut s = scout();
    let c = s.ship.pods[0].center + 0.5;
    s.pos = c;
    step(&mut s, 60 * 40);
    assert_eq!(s.crew.left(), None, "the cabin is fine");
    // Outside, without a suit.
    s.pos = c + Vec3::Y * 60.;
    let out = s.pos;
    step(&mut s, 60 * 20);
    assert!(!s.crew.lost);
    let left = s.crew.left().unwrap();
    assert!((left - (BREATH - 20.)).abs() < 0.2, "{left}");
    // Back inside in time.
    s.pos = c;
    step(&mut s, 60 * 8);
    assert_eq!(s.crew.left(), None);
    s.pos = out;
    step(&mut s, 60 * 31);
    assert!(s.crew.lost);
    // With one on there is no hurry.
    let mut s = scout();
    change(&mut s);
    s.pos = out;
    step(&mut s, 60 * 120);
    assert!(!s.crew.lost && s.crew.left().is_none());
    // Fine aboard the stock ship, which has no air model.
    let mut s = Sim::default();
    step(&mut s, 60 * 40);
    assert!(!s.crew.lost);
}
#[test]
fn walking_off_stops_the_change() {
    let mut s = scout();
    at_locker(&mut s);
    s.click();
    step(&mut s, 60);
    s.pos = s.ship.pods[2].center + 0.5;
    step(&mut s, 60 * 6);
    assert!(!s.crew.suited && s.crew.changing.is_none());
}
#[test]
fn the_suit_comes_along_to_the_other_ship() {
    let mut s = scout().with_raider();
    change(&mut s);
    s.visit(|s| assert!(s.crew.suited));
    assert!(s.crew.suited);
}
