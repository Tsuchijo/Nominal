//! Switches thrown by hand, and what the main drive does to the power.
mod common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    flight::Input,
    modules::{Stat, System},
    parts::{Design, HULLS},
    ship::{Device, Role, START},
    sim::{Mode, Sim},
    switches::{Knob, Switch, Work},
};
fn ship(name: &str) -> Sim {
    let text = HULLS.iter().find(|p| p.0 == name).unwrap().1;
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
    for (name, _) in HULLS {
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
#[test]
fn the_controllers_follow_the_pilot() {
    let mut s = Sim::from_design(&nominal::parts::Design::from_text(include_str!("../ships/tug.txt")).unwrap());
    let deck = s.ship.pods.iter().position(|p| p.mount.knobs.is_some()).unwrap();
    let helm = |s: &Sim| -> Vec<_> { s.sticks().into_iter().filter(|w| w.pod == deck).collect() };
    let at_rest = |s: &Sim| s.sticks().iter().all(|w| w.way == [0.; 4]);
    assert_eq!(helm(&s).len(), 2);
    let pushed = Input {
        axes: Vec3::new(1., 0., -1.),
        turn: [0.03, 0.],
        ..Default::default()
    };
    // Nobody is flying yet.
    s.step(pushed);
    assert!(at_rest(&s));
    s.pos = s.ship.pods[deck].mount.seat;
    s.mode = Mode::Console(Role::Bridge);
    s.step(pushed);
    let way = |turns| helm(&s).iter().find(|w| w.turns == turns).unwrap().way;
    assert_eq!(way(false), [1., 1., 0., 0.]);
    assert!(way(true)[0] > 0.9 && way(true)[1] == 0.);
    s.step(Input::default());
    assert!(at_rest(&s));
    // They stand on the desk, and go with it.
    let at = helm(&s)[0].plate.at.as_ivec3();
    for d in 1..4 {
        s.hull.set(at - glam::IVec3::Y * d, 0);
    }
    assert_eq!(helm(&s).len(), 1);
}
/// In the captain's seat of a ship with another one ahead.
fn captain() -> Sim {
    let mut s = Sim::from_design(&Design::from_text(include_str!("../ships/tug.txt")).unwrap()).with_raider();
    let deck = s.ship.pods.iter().position(|p| p.mount.knobs.is_some()).unwrap();
    s.pos = s.ship.pods[deck].mount.seat;
    s.mode = Mode::Console(Role::Bridge);
    s
}
/// Turn the eyes to a place, with hands off the stick.
fn glance(s: &mut Sim, at: Vec3) {
    for _ in 0..3 {
        let to = s.head.inverse() * (at - s.pos).normalize();
        let turn = [to.x.atan2(-to.z), -to.y.atan2(-to.z)];
        s.step(Input { look: true, turn, ..Default::default() });
    }
}
#[test]
fn the_captain_can_throw_what_the_keys_do() {
    let mut s = captain();
    let knob = |s: &Sim, k| find(s, |w| w.work == Work::Helm(k));
    for k in [Knob::Path, Knob::Spin, Knob::Damp, Knob::Stop, Knob::Lock] {
        let w = knob(&s, k);
        glance(&mut s, w.plate.at);
        assert_eq!(s.aimed_handle().map(|a| a.work), Some(w.work), "{k:?}");
        s.click();
        assert_ne!(knob(&s, k).on, w.on, "{k:?}");
    }
    assert!(s.flight.free && s.lock.is_some() && s.autopilot);
    // Moving the controls ends a full stop. Looking around does not.
    glance(&mut s, Vec3::ZERO);
    assert!(s.autopilot);
    s.step(Input { axes: Vec3::X, ..Default::default() });
    assert!(!s.autopilot);
}
#[test]
fn looking_at_a_ship_and_clicking_locks_onto_it() {
    let mut s = captain();
    let nose = s.flight.attitude;
    // Off to one side of the picture from the bow camera.
    let (eye, turn, lens) = s.sight().unwrap();
    let way = turn * Vec3::new(0.6 * lens, -0.3 * lens, -1.).normalize();
    let middle = s.ship.pods[0].mount.monitors.unwrap()[0];
    let half = middle.size * 0.5;
    let at = middle.corner + middle.across * (half.x + 0.6 * half.y) + middle.down * 1.3 * half.y;
    let place = s.flight.pos + s.flight.attitude * ((eye + way * 4000. - s.flight.pivot) * 0.05);
    let far = s.other.as_mut().unwrap();
    far.flight.pos = place;
    far.flight.velocity = s.flight.velocity;
    s.step(Input::default());
    glance(&mut s, at);
    let seen = s.aimed_contact().expect("the ship");
    assert_eq!(seen.target, nominal::track::Target::Ship(1));
    s.click();
    assert_eq!(s.lock, Some(seen.target));
    assert!(s.flight.attitude.angle_between(nose) < 0.02);
    // Again lets go, and a small screen changes the camera.
    glance(&mut s, at);
    s.click();
    assert_eq!(s.lock, None);
    let small = s.ship.pods[0].mount.monitors.unwrap()[2];
    glance(&mut s, small.corner + small.across * 4. + small.down * 2.);
    s.click();
    assert_eq!(s.camera, 1);
}

#[test]
fn every_desk_has_the_controllers_it_needs() {
    // Guns only turn. Whatever moves has something to push it with too.
    let desks = [("tug", Role::Weapons, 1), ("tug", Role::Arm, 2), ("drone_ship", Role::Drone, 2)];
    for (ship, role, count) in desks {
        let text = std::fs::read_to_string(format!("ships/{ship}.txt")).unwrap();
        let mut s = Sim::from_design(&Design::from_text(&text).unwrap());
        s.camera = 0;
        let is = |p: &nominal::ship::Pod| p.spec.role == role && p.mount.monitors.is_some();
        s.station = s.ship.pods.iter().position(is).unwrap();
        s.pos = s.ship.pods[s.station].mount.seat;
        s.mode = Mode::Console(role);
        s.step(Input { turn: [0.02, 0.], ..Default::default() });
        let here: Vec<_> = s.sticks().into_iter().filter(|w| w.pod == s.station).collect();
        assert_eq!(here.len(), count, "{role:?}");
        let turning = here.iter().find(|w| w.turns).unwrap();
        assert!(turning.way[0] > 0., "{role:?}");
        // Nobody moves the others.
        let rest = s.sticks().into_iter().filter(|w| w.pod != s.station);
        assert!(rest.into_iter().all(|w| w.way == [0.; 4]));
    }
}
