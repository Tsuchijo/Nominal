//! Switches thrown by hand, and what the main drive does to the power.
mod common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    flight::Input,
    modules::{Stat, System},
    parts::{Design, PRESETS},
    ship::{Device, START},
    sim::Sim,
    switches::{Switch, Work},
};
fn ship(name: &str) -> Sim {
    let text = PRESETS.iter().find(|p| p.0 == name).unwrap().1;
    Sim::from_design(&Design::from_text(text).unwrap())
}
/// Look straight at one from half a metre off.
fn face(s: &mut Sim, w: &Switch) {
    let out = w.plate.out();
    s.pos = w.plate.at + out * 12.;
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, -out);
}
fn find(s: &Sim, is: impl Fn(&Switch) -> bool) -> Switch {
    s.switches().into_iter().find(is).expect("a switch")
}
fn run(s: &mut Sim, seconds: f32, input: Input) {
    for _ in 0..(seconds * 60.) as usize {
        s.step(input);
    }
}
fn drive(s: &Sim) -> f32 {
    let all = s.ship.circuits.iter();
    all.filter(|c| c.device == Device::Propulsion)
        .map(|c| c.mw)
        .sum()
}
/// All of them, on every ship: in reach, on a wall, and with a name on them.
#[test]
fn every_switch_can_be_reached() {
    for (name, _) in PRESETS {
        let mut s = ship(name);
        let all = s.switches();
        let is = |w: Work| all.iter().any(|a| a.work == w);
        assert!(is(Work::Breaker), "{name}");
        for row in 0..s.ship.rows().len() {
            assert!(is(Work::Circuit(row)), "{name} row {row}");
        }
        for w in &all {
            assert!(!w.label.is_empty());
            let (r, u) = (w.plate.right, w.plate.up);
            assert!((r.length() - 1.).abs() < 1e-3 && r.dot(u).abs() < 1e-3);
            face(&mut s, w);
            let got = s.aimed_handle().map(|g| (g.pod, g.number));
            assert_eq!(
                got,
                Some((w.pod, w.number)),
                "{name} {} {:?}",
                w.label,
                w.work
            );
        }
    }
}
#[test]
fn breakers_work_by_hand() {
    let mut s = supplied(ship("SCOUT"));
    let breaker = |s: &Sim| find(s, |w| w.work == Work::Breaker);
    let w = breaker(&s);
    face(&mut s, &w);
    assert!(w.on && !s.ship.tripped);
    s.click();
    assert!(s.ship.tripped && !breaker(&s).on);
    s.click();
    assert!(!s.ship.tripped && breaker(&s).on);
    for row in 0..s.ship.rows().len() {
        let w = find(&s, |w| w.work == Work::Circuit(row));
        face(&mut s, &w);
        s.click();
        assert_ne!(s.ship.rows()[row].requested, w.on, "{}", w.label);
        assert_ne!(find(&s, |w| w.work == Work::Circuit(row)).on, w.on);
        s.click();
        assert_eq!(s.ship.rows()[row].requested, w.on, "{}", w.label);
    }
    // Gloves are too thick for it.
    s.crew.suited = true;
    let w = breaker(&s);
    face(&mut s, &w);
    s.click();
    assert!(!s.ship.tripped, "{}", s.message);
}
/// With the wall gone there is nothing left to throw.
#[test]
fn switches_go_with_the_wall() {
    let mut s = ship("SCOUT");
    let w = find(&s, |w| w.work == Work::Breaker);
    s.hull.cut(w.plate.at, w.plate.at, 5.);
    assert!(s.switches().iter().all(|w| w.work != Work::Breaker));
}
#[test]
fn drives_take_power_only_to_start() {
    let mut s = ship("SCOUT");
    run(&mut s, 1., Input::default());
    let idle = s.ship.capacity;
    assert_eq!(drive(&s), 0., "running");
    let row = s.ship.rows().iter().position(|r| r.label == "MAIN DRIVE");
    let row = row.expect("a drive");
    s.ship.switch(row);
    run(&mut s, 8., Input::default());
    s.ship.switch(row);
    s.step(Input::default());
    let need: f32 = {
        let engines = s.ship.pods.iter().filter(|p| p.system == System::Engine);
        engines.map(|p| p.stats.get(Stat::Draw)).sum()
    };
    assert!((drive(&s) - need).abs() < 1e-3 && s.ship.rows()[row].starting);
    // No thrust before it runs.
    let push = |s: &Sim| {
        s.ship
            .pods
            .iter()
            .all(|p| p.system != System::Engine || p.lit)
    };
    run(&mut s, START * 0.8, Input::default());
    assert!(!push(&s));
    run(&mut s, START * 0.4, Input::default());
    assert!(push(&s) && drive(&s) == 0.);
    assert!((s.ship.capacity - idle).abs() < 0.1, "none while it idles");
}
#[test]
fn drives_make_power_as_they_push() {
    let mut s = ship("SCOUT");
    s.pos = s.ship.pods[0].mount.seat;
    s.mode = nominal::sim::Mode::Console(nominal::ship::Role::Bridge);
    run(&mut s, 1., Input::default());
    let idle = s.ship.capacity;
    let ahead = Input {
        axes: Vec3::NEG_Z,
        ..Default::default()
    };
    run(&mut s, 3., ahead);
    let row = s.ship.rows().into_iter().find(|r| r.label == "MAIN DRIVE");
    let gives = row.unwrap().gives;
    println!(
        "{idle} MW, then {} with {gives} from the drive",
        s.ship.capacity
    );
    assert!(gives > 3. && s.ship.capacity > idle + 3.);
    run(&mut s, 6., Input::default());
    assert!(s.ship.capacity < idle + 1., "it stops with the thrust");
}
