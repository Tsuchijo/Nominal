//! The pressure switch in airlocks and loading bays.
mod common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    airlock::Phase,
    flight::Input,
    life::Supply,
    parts::{Design, HULLS},
    sim::Sim,
};
/// A shut ship with the crew in front of the first pressure switch.
fn ready(text: &str) -> (Sim, usize) {
    let mut s = supplied(Sim::from_design(&Design::from_text(text).unwrap()));
    for h in &mut s.hatches {
        h.closing = true;
    }
    let pod = s.ship.pods.iter().position(|p| p.mount.switch.is_some());
    let pod = pod.expect("a switch");
    s.pos = s.ship.pods[pod].center + 0.5;
    s.crew.suited = true;
    run(&mut s, 1.);
    (s, pod)
}
/// Long enough for the pump, or for the tank to let the air back in.
fn cycle(s: &mut Sim) {
    let air = &s.cabin.as_ref().unwrap().air.settings;
    let time = air.pump.max(air.vent) + 1.;
    run(s, time);
}
fn scout() -> (Sim, usize) {
    ready(HULLS.iter().find(|p| p.0 == "SCOUT").unwrap().1)
}
fn run(s: &mut Sim, seconds: f32) {
    let place = s.pos;
    for _ in 0..(seconds * 60.) as usize {
        s.step(Input::default());
        s.pos = place;
        s.velocity = Vec3::ZERO;
    }
}
fn press(s: &mut Sim, pod: usize) {
    let (lo, hi) = s.ship.pods[pod].mount.switch.unwrap();
    let to = (lo + hi + 1).as_vec3() * 0.5;
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (to - s.pos).normalize());
    assert_eq!(s.aimed_switch(), Some(pod), "in reach");
    s.click();
}
fn air(s: &Sim, pod: usize) -> f32 {
    s.cabin.as_ref().unwrap().air.pressure(pod)
}
fn phase(s: &Sim, pod: usize) -> Phase {
    s.airlock(pod).unwrap().0
}
fn swing(s: &mut Sim, pod: usize, outer: bool, shut: bool) {
    let c = s.ship.pods[pod].center;
    let near =
        |h: &&mut nominal::hatch::Hatch| h.outer == outer && h.center.as_vec3().distance(c) < 40.;
    let h = s.hatches.iter_mut().find(near).unwrap();
    h.closing = shut;
    run(s, 1.);
}
#[test]
fn out_and_back_in() {
    let raider = include_str!("../ships/raider.txt");
    let gunship = HULLS.iter().find(|p| p.0 == "GUNSHIP").unwrap().1;
    for text in [HULLS[0].1, gunship, raider] {
        let (mut s, pod) = ready(text);
        assert!(!s.switch_fills(pod));
        press(&mut s, pod);
        run(&mut s, 0.5);
        assert_eq!(phase(&s, pod), Phase::Emptying);
        cycle(&mut s);
        assert_eq!(phase(&s, pod), Phase::Empty);
        // Life support leaves it alone, and does not call it a fault.
        run(&mut s, 60.);
        assert_eq!(air(&s, pod), 0.);
        let v = s.valves().into_iter().find(|v| v.pod == pod).unwrap();
        assert_eq!(v.supply, Supply::Pumped);
        for v in s.valves().iter().filter(|v| v.pod != pod) {
            assert!(v.air > 0.199, "the rest of the ship keeps its air");
        }
        press(&mut s, pod);
        run(&mut s, 0.5);
        assert_eq!(phase(&s, pod), Phase::Filling);
        cycle(&mut s);
        assert_eq!(phase(&s, pod), Phase::Normal);
        assert!(air(&s, pod) > 0.199);
    }
}
#[test]
fn pressing_again_turns_it_around() {
    let (mut s, pod) = scout();
    press(&mut s, pod);
    run(&mut s, 0.5);
    press(&mut s, pod);
    assert_eq!(phase(&s, pod), Phase::Filling);
    run(&mut s, 0.1);
    press(&mut s, pod);
    assert_eq!(phase(&s, pod), Phase::Emptying);
}
/// Going out without the switch still works, and so does coming back.
#[test]
fn the_switch_is_optional() {
    let (mut s, pod) = scout();
    swing(&mut s, pod, true, false);
    run(&mut s, 14.);
    assert!(air(&s, pod) < 0.19, "{}", air(&s, pod));
    press(&mut s, pod);
    assert_eq!(phase(&s, pod), Phase::Normal, "{}", s.message);
    swing(&mut s, pod, true, true);
    run(&mut s, 120.);
    assert!(air(&s, pod) > 0.199, "life support fills it anyway");
}
#[test]
fn a_calm_way_out() {
    let (mut s, pod) = scout();
    press(&mut s, pod);
    cycle(&mut s);
    let speed = s.flight.velocity;
    swing(&mut s, pod, true, false);
    run(&mut s, 5.);
    assert!(s.flight.velocity.distance(speed) < 1e-4, "no air to escape");
    // Open to space, it holds rather than wasting oxygen.
    assert_eq!(phase(&s, pod), Phase::Empty);
    press(&mut s, pod);
    assert_eq!(phase(&s, pod), Phase::Empty, "{}", s.message);
    swing(&mut s, pod, true, true);
    press(&mut s, pod);
    cycle(&mut s);
    assert!(air(&s, pod) > 0.199);
}
#[test]
fn inner_hatch_and_power() {
    let (mut s, pod) = scout();
    swing(&mut s, pod, false, false);
    press(&mut s, pod);
    assert_eq!(phase(&s, pod), Phase::Normal, "would drain the ship");
    swing(&mut s, pod, false, true);
    press(&mut s, pod);
    run(&mut s, 0.5);
    // Opened half way through, it stops and the ship shares its air.
    swing(&mut s, pod, false, false);
    assert_eq!(phase(&s, pod), Phase::Normal);
    swing(&mut s, pod, false, true);
    run(&mut s, 120.);
    press(&mut s, pod);
    cycle(&mut s);
    // The tank needs no power to let air in, but the pump does.
    s.ship.tripped = true;
    press(&mut s, pod);
    cycle(&mut s);
    assert!(air(&s, pod) > 0.199, "{}", air(&s, pod));
    press(&mut s, pod);
    assert_eq!(phase(&s, pod), Phase::Normal, "{}", s.message);
}
#[test]
fn no_suit_is_dangerous() {
    let (mut s, pod) = scout();
    s.crew.suited = false;
    press(&mut s, pod);
    cycle(&mut s);
    assert!(s.crew.left().is_some() && !s.crew.lost);
    // There is time to change your mind.
    press(&mut s, pod);
    cycle(&mut s);
    run(&mut s, 4.);
    assert!(s.crew.left().is_none() && !s.crew.lost);
}
/// From both sides of an airlock, so nobody has to be inside to work it.
#[test]
fn buttons_outside_the_hatches() {
    for (name, _) in HULLS {
        let text = HULLS.iter().find(|p| p.0 == name).unwrap().1;
        let s = Sim::from_design(&Design::from_text(text).unwrap());
        for p in s.ship.pods.iter().filter(|p| p.mount.switch.is_some()) {
            let n = p.mount.buttons.iter().flatten().count();
            println!("{name} {} {n} buttons", p.spec.name);
            let c = p.center.as_ivec3();
            let hatches = s.hatches.iter().filter(|h| {
                let mut to = (h.center - c).abs();
                let out = to[h.axis];
                to[h.axis] = 0;
                to == glam::IVec3::ZERO && out < 33
            });
            assert!(n >= hatches.count(), "{name} {}", p.spec.name);
        }
    }
    let (mut s, pod) = scout();
    let c = s.ship.pods[pod].center;
    for b in s.ship.pods[pod].mount.buttons.into_iter().flatten() {
        let to = (b.0 + b.1 + 1).as_vec3() * 0.5;
        // Straight out from the thin side of it.
        let flat = (b.1 - b.0).to_array().iter().position(|n| *n == 0).unwrap();
        let mut out = Vec3::ZERO;
        out[flat] = (to[flat] - c[flat]).signum();
        s.pos = to + out * 20.;
        s.head = Quat::from_rotation_arc(Vec3::NEG_Z, -out);
        assert_eq!(s.aimed_switch(), Some(pod), "{b:?}");
        let was = phase(&s, pod);
        s.click();
        assert_ne!(phase(&s, pod), was, "{}", s.message);
        cycle(&mut s);
    }
}
/// The outer door of a lock at full pressure, or one that was pumped out first, and
/// how fast somebody goes after it opens.
fn opened(emptied: bool, outside: bool) -> (Sim, usize, Vec3, Vec3) {
    let (mut s, pod) = scout();
    s.crew.suited = true;
    if emptied {
        press(&mut s, pod);
        cycle(&mut s);
    }
    let c = s.ship.pods[pod].center;
    let near = |h: &nominal::hatch::Hatch| h.outer && (h.center.as_vec3() - c).length() < 40.;
    let i = s.hatches.iter().position(near).expect("an outer hatch");
    let out = (s.hatches[i].center.as_vec3() - c).normalize();
    s.pos = if outside { c + out * 75. } else { c };
    s.velocity = Vec3::ZERO;
    s.hatches[i].closing = false;
    (s, pod, c, out)
}
/// Without holding on, unlike `run`.
fn float(s: &mut Sim, seconds: f32) {
    for _ in 0..(seconds * 60.) as usize {
        s.step(Input::default());
    }
}
#[test]
fn a_lock_with_air_in_it_blows_out_at_once() {
    for outside in [false, true] {
        let (mut s, pod, c, out) = opened(false, outside);
        let from = (s.pos - c).dot(out);
        let mut left = 0.;
        while s.cabin.as_ref().unwrap().air.pressure(pod) > 0.01 {
            float(&mut s, 0.1);
            left += 0.1;
            assert!(left < 1.5, "still venting");
        }
        float(&mut s, 0.5);
        let gone = (s.pos - c).dot(out) - from;
        println!("outside {outside}: empty in {left:.1} s, moved {gone:.0} cells");
        assert!(gone > 40., "outside {outside}: {gone}");
        // Without air there is nothing to throw anyone.
        let (mut s, _, c, out) = opened(true, outside);
        let from = (s.pos - c).dot(out);
        float(&mut s, 1.);
        assert!(((s.pos - c).dot(out) - from).abs() < 10.);
    }
}
#[test]
fn lamps_outside_show_the_pressure() {
    use nominal::hatch::{AIR, VACUUM};
    let (mut s, pod) = scout();
    let shown = |s: &Sim, m: u8| {
        s.ship.pods[pod]
            .mount
            .buttons
            .into_iter()
            .flatten()
            .all(|(a, b)| s.hull.get((a + b) / 2) == m)
    };
    run(&mut s, 0.1);
    assert!(shown(&s, AIR));
    press(&mut s, pod);
    cycle(&mut s);
    run(&mut s, 0.1);
    assert!(shown(&s, VACUUM));
}
