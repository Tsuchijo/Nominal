//! Suits, lockers and running out of air.
use glam::{Quat, Vec3};
use nominal::{
    flight::Input,
    locker::{BREATH, CHANGE},
    parts::{Design, HULLS},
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
    let pod = s.ship.pods.iter().find(|p| p.mount.lockers[0].is_some());
    let pod = pod.expect("a locker");
    let (lo, hi) = pod.mount.lockers[0].unwrap();
    let to = (lo + hi + 1).as_vec3() * 0.5;
    if s.design.is_some() {
        s.pos = to + (pod.center + 0.5 - to).with_y(0.).normalize() * 26.;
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
    let mut s = Sim::from_design(&Design::from_text(HULLS[0].1).unwrap());
    for h in &mut s.hatches {
        h.closing = true;
    }
    step(&mut s, 60);
    s
}
#[test]
fn every_ship_has_a_locker_in_reach() {
    let raider = include_str!("../ships/raider.txt");
    for (_, text) in HULLS.iter().map(|p| (p.0, p.1)).chain([("", raider)]) {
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
fn nobody_lasts_long_without_air() {
    let mut s = scout();
    let c = s.ship.pods[0].center + 0.5;
    s.pos = c;
    step(&mut s, 60 * 5);
    assert_eq!(s.crew.left(), None, "the cabin is fine");
    // Outside, without a suit.
    s.pos = c + Vec3::Y * 60.;
    let out = s.pos;
    let breath = (BREATH * 60.) as usize;
    step(&mut s, breath / 2);
    assert!(!s.crew.lost);
    let left = s.crew.left().unwrap();
    assert!((left - BREATH * 0.5).abs() < 0.2, "{left}");
    // Back inside in time.
    s.pos = c;
    step(&mut s, breath);
    assert_eq!(s.crew.left(), None);
    s.pos = out;
    step(&mut s, breath + 60);
    assert!(s.crew.lost);
    // With one on there is no hurry.
    let mut s = scout();
    change(&mut s);
    s.pos = out;
    step(&mut s, breath + 60);
    assert!(!s.crew.lost && s.crew.left().is_none());
    // Fine aboard the stock ship, which has no air model.
    let mut s = Sim::default();
    step(&mut s, breath + 60);
    assert!(!s.crew.lost);
}
#[test]
fn walking_off_stops_the_change() {
    let mut s = scout();
    at_locker(&mut s);
    s.click();
    step(&mut s, 5);
    s.pos = s.ship.pods[2].center + 0.5;
    step(&mut s, (CHANGE * 60.) as usize + 60);
    assert!(!s.crew.suited && s.crew.changing.is_none());
}
#[test]
fn the_suit_comes_along_to_the_other_ship() {
    let mut s = scout().with_raider();
    change(&mut s);
    s.visit(|s| assert!(s.crew.suited));
    assert!(s.crew.suited);
}
/// Every locker works, and the room leads from the deck to the airlock.
#[test]
fn the_locker_room_holds_four_suits() {
    let gunship = HULLS.iter().find(|p| p.0 == "GUNSHIP").unwrap().1;
    let mut s = Sim::from_design(&Design::from_text(gunship).unwrap());
    let room = |s: &Sim, name: &str| {
        let mut pods = s.ship.pods.iter();
        pods.position(|p| p.spec.name == name).expect("aboard")
    };
    let k = room(&s, "SUIT LOCKERS");
    let c = s.ship.pods[k].center + 0.5;
    let own = s.ship.pods.iter().filter(|p| p.host == Some(k));
    let lockers: Vec<_> = own.flat_map(|p| p.mount.lockers).flatten().collect();
    assert_eq!(lockers.len(), 4);
    for (lo, hi) in lockers {
        let to = (lo + hi + 1).as_vec3() * 0.5;
        s.pos = c;
        look(&mut s, to);
        assert_eq!(s.aimed_locker(), Some(to));
    }
    // Straight through, from the deck to the airlock.
    let out = s.ship.pods[room(&s, "AIRLOCK")].center + 0.5;
    for h in s.hatches.iter_mut().filter(|h| !h.outer) {
        h.closing = false;
    }
    s.pos = c - (out - c).normalize() * 40.;
    assert_eq!(s.bay(), Some(0));
    look(&mut s, out);
    let place = s.pos;
    step(&mut s, 60);
    s.pos = place;
    for _ in 0..240 {
        s.step(Input {
            axes: Vec3::NEG_Z,
            ..Default::default()
        });
        if s.pos.distance(out) < 20. {
            return;
        }
    }
    panic!("stuck at {} on the way to {out}", s.pos);
}
