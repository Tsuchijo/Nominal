//! The pressure switch in airlocks and loading bays.
use crate::common;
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
fn run(s: &mut Sim, seconds: f32) {
    let place = s.pos;
    for _ in 0..(seconds * 60.) as usize {
        s.step(Input::default());
        s.pos = place;
        s.velocity = Vec3::ZERO;
    }
}
fn press(s: &mut Sim, pod: usize) {
    let to = s.ship.pods[pod].mount.switch.unwrap().at;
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
#[test]
fn out_and_back_in() {
    let raider = include_str!("../../ships/armed_raider.txt");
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
