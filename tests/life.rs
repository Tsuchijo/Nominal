//! Life support refilling rooms through the lines in the door frames.
use glam::{Quat, Vec3};
use nominal::{
    flight::Input,
    life::Supply,
    modules::System,
    parts::{Design, PRESETS},
    ship::Device,
    sim::Sim,
};
const LINE: &str =
    "BRIDGE 0 0 0 0\nLIFE_SUPPORT 0 0 1 0\nREACTOR 0 0 2 0\nHALLWAY 0 0 3 0\nENGINE 0 0 4 0\n";
fn ship(text: &str) -> Sim {
    let mut s = Sim::from_design(&Design::from_text(text).expect("valid ship"));
    for h in &mut s.hatches {
        h.closing = true;
    }
    step(&mut s, 60);
    s
}
fn step(s: &mut Sim, n: usize) {
    let place = s.pos;
    for _ in 0..n {
        s.step(Input::default());
        s.pos = place;
        s.velocity = Vec3::ZERO;
    }
}
fn air(s: &Sim, pod: usize) -> f32 {
    s.cabin.as_ref().unwrap().air.pressure(pod)
}
fn supply(s: &Sim, pod: usize) -> Supply {
    s.valves().iter().find(|v| v.pod == pod).unwrap().supply
}
fn cut(s: &mut Sim, pod: usize, radius: f32) {
    let c = s.ship.pods[pod].center + 0.5;
    s.hull.cut(c + Vec3::X * 10., c + Vec3::X * 34., radius);
    s.fracture();
}
/// Put back everything that was cut.
fn mend(s: &mut Sim) {
    let plan = Sim::from_design(s.design.as_ref().unwrap()).hull;
    for (i, m) in plan.cells.iter().enumerate() {
        // Hatches have moved since.
        if *m != 0 && s.hull.cells[i] == 0 {
            let b = nominal::brick_origin(i / nominal::CELLS);
            let k = (i % nominal::CELLS) as i32;
            let p = b + glam::IVec3::new(k % 8, k / 8 % 8, k / 64);
            s.hull.set(p, *m);
        }
    }
    s.survey();
}
fn seconds_to_fill(s: &mut Sim, pods: &[usize]) -> f32 {
    for t in 0..60 * 200 {
        if pods.iter().all(|p| air(s, *p) > 0.1999) {
            return t as f32 / 60.;
        }
        step(s, 1);
    }
    panic!("never filled");
}
#[test]
fn an_empty_room_fills_in_twenty_seconds() {
    let mut s = ship(LINE);
    cut(&mut s, 0, 9.);
    step(&mut s, 60 * 8);
    assert!(air(&s, 0) < 0.02, "a large hole wins: {}", air(&s, 0));
    assert_eq!(supply(&s, 0), Supply::Fault);
    let fuel = s.ship.fuel();
    mend(&mut s);
    let t = seconds_to_fill(&mut s, &[0]);
    let mut used = (fuel - s.ship.fuel()) * 1000.;
    // The reactor burns some as well. Take off what it uses with nothing to fill.
    let before = s.ship.fuel();
    step(&mut s, (t * 60.) as usize);
    used -= (before - s.ship.fuel()) * 1000.;
    println!("one room {t:.1} s, {used:.2} kg");
    assert!((17. ..22.).contains(&t), "{t}");
    assert!((1. ..12.).contains(&used), "{used}");
    // Two rooms share the output.
    cut(&mut s, 0, 9.);
    cut(&mut s, 2, 9.);
    step(&mut s, 60 * 10);
    mend(&mut s);
    let t = seconds_to_fill(&mut s, &[0, 2]);
    println!("two rooms {t:.1} s");
    assert!((35. ..43.).contains(&t), "{t}");
}
#[test]
fn it_keeps_up_with_a_small_leak_until_the_valve_is_shut() {
    let mut s = ship(LINE);
    cut(&mut s, 2, 2.);
    step(&mut s, 60 * 90);
    assert!(air(&s, 2) > 0.19, "{}", air(&s, 2));
    assert_eq!(supply(&s, 2), Supply::Leaking);
    touch(&mut s, 2);
    assert!(!s.cabin.as_ref().unwrap().valves[2], "{}", s.message);
    step(&mut s, 60 * 65);
    assert!(air(&s, 2) < 0.01, "{}", air(&s, 2));
    assert!(air(&s, 0) > 0.199);
    touch(&mut s, 2);
    assert!(s.cabin.as_ref().unwrap().valves[2]);
}
/// Stand at the panel and press the row for a pod.
fn touch(s: &mut Sim, pod: usize) {
    let plant = s
        .ship
        .pods
        .iter()
        .position(|p| p.system == System::LifeSupport)
        .unwrap();
    let row = s.valves().iter().position(|v| v.pod == pod).unwrap();
    let p = s.ship.pods[plant].mount.panel.unwrap();
    let to = p.corner + p.across * 12. + p.down * (nominal::life::TOP as f32 + row as f32 + 0.5);
    let place = (s.pos, s.head);
    s.pos = to + p.normal() * 20.;
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, -p.normal());
    s.click();
    (s.pos, s.head) = place;
}
#[test]
fn alarm_when_it_stops() {
    let mut s = ship(LINE);
    assert_eq!(s.alarm(), None);
    let off = |s: &mut Sim, on: bool| {
        let c = s.ship.circuits.iter_mut();
        for c in c.filter(|c| c.device == Device::LifeSupport) {
            c.requested = on;
        }
    };
    off(&mut s, false);
    step(&mut s, 2);
    assert_eq!(s.alarm(), Some("SWITCHED OFF"));
    // Air already aboard stays, but nothing replaces what is lost.
    step(&mut s, 60 * 30);
    assert!(air(&s, 0) > 0.199);
    cut(&mut s, 0, 9.);
    step(&mut s, 60 * 10);
    mend(&mut s);
    step(&mut s, 60 * 30);
    assert!(air(&s, 0) < 0.01);
    off(&mut s, true);
    step(&mut s, 2);
    assert_eq!(s.alarm(), None);
    s.ship.tripped = true;
    step(&mut s, 2);
    assert_eq!(s.alarm(), Some("NO POWER"));
    s.ship.reset();
    step(&mut s, 2);
    let c = s.ship.pods[1].mount.console.unwrap().as_vec3() + 0.5;
    s.hull.cut(c, c + Vec3::Y * 0.1, 3.);
    s.fracture();
    step(&mut s, 2);
    assert_eq!(s.alarm(), Some("DAMAGED"));
    // Ships without a plant have nothing to sound.
    let s = ship("BRIDGE 0 0 0 0\nREACTOR 0 0 1 0\nENGINE 0 0 2 0\n");
    assert_eq!(s.alarm(), None);
}
#[test]
fn one_whole_line_is_enough() {
    let mut s = ship(LINE);
    let seam = s.ship.pods[2].center.with_z(s.ship.pods[2].center.z + 32.) + 0.5;
    // Bore out the corners of the door frame behind the reactor, one at a time.
    let corners = [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)];
    for (n, (x, y)) in corners.into_iter().enumerate() {
        let c = seam + Vec3::new(x * 16., y * 16., 0.);
        s.hull.cut(c, c + Vec3::Z * 0.1, 4.);
        s.fracture();
        step(&mut s, 2);
        let cut_off = n == 3;
        for pod in [3, 4] {
            let v = s.valves().into_iter().find(|v| v.pod == pod).unwrap();
            assert_eq!(v.supply == Supply::Cut, cut_off, "{n}: {v:?}");
        }
    }
}
#[test]
fn every_example_ship_is_supplied_in_full() {
    let raider = include_str!("../ships/raider.txt");
    for (name, text) in PRESETS
        .iter()
        .map(|p| (p.0, p.1))
        .chain([("RAIDER", raider)])
    {
        let s = ship(text);
        assert_eq!(s.alarm(), None, "{name}");
        for v in s.valves() {
            let pod = s.ship.pods[v.pod].spec.name;
            assert_eq!(v.supply, Supply::Good, "{name} {pod}");
        }
    }
}
#[test]
fn lines_meet_however_parts_are_turned() {
    use nominal::parts::Part;
    let mut n = 0;
    for rot in 0..24 {
        for at in [[0, 0, 3], [0, 1, 2], [0, -1, 2], [1, 0, 2], [-1, 0, 2]] {
            let mut d =
                Design::from_text("BRIDGE 0 0 0 0\nLIFE_SUPPORT 0 0 1 0\nREACTOR 0 0 2 0\n")
                    .unwrap();
            let p = Part::new("HUB", at, rot);
            if d.fits(p).is_err() {
                continue;
            }
            d.parts.push(p);
            let mut s = Sim::from_design(&d);
            step(&mut s, 2);
            let v = s.valves().into_iter().find(|v| v.pod == 3).unwrap();
            assert_ne!(v.supply, Supply::Cut, "{at:?} {rot}");
            n += 1;
        }
    }
    assert!(n > 20, "{n}");
}
/// The raider's troubles are not ours, until we board it.
#[test]
fn the_other_ship_does_not_sound_our_alarm() {
    let mut s = ship(PRESETS[0].1).with_raider();
    step(&mut s, 2);
    s.message.clear();
    s.visit(|s| s.ship.tripped = true);
    step(&mut s, 2);
    assert_eq!(s.alarm(), None);
    assert!(!s.message.contains("LIFE SUPPORT"), "{}", s.message);
    s.visit(|s| assert_eq!(s.alarm(), Some("NO POWER")));
}
/// The slice of a doorway that the hatch slides through has air like the rest.
#[test]
fn doorways_have_air() {
    let raider = include_str!("../ships/raider.txt");
    for (name, text) in PRESETS
        .iter()
        .map(|p| (p.0, p.1))
        .chain([("RAIDER", raider)])
    {
        let mut s = ship(text);
        for h in s.hatches.iter_mut().filter(|h| !h.outer) {
            h.closing = false;
        }
        step(&mut s, 60);
        let doors: Vec<_> = s.hatches.iter().filter(|h| !h.outer).collect();
        let mut spots = Vec::new();
        for h in doors {
            for (a, b) in [(0., 0.), (10., -8.), (-12., 6.)] {
                for k in -40..=40 {
                    let mut p = Vec3::splat(0.5);
                    p[h.axis] += k as f32 * 0.25;
                    p[(h.axis + 1) % 3] += a;
                    p[(h.axis + 2) % 3] += b;
                    spots.push(h.center.as_vec3() + p);
                }
            }
        }
        for p in spots {
            // Some of these are inside furniture.
            if s.hull.get(p.floor().as_ivec3()) != 0 {
                continue;
            }
            s.pos = p;
            assert!(s.pressure().unwrap() > 0.19, "{name} no air at {p}");
            assert!(s.breathable());
        }
    }
}
