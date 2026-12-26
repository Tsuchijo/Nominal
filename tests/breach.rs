//! Leaks measured from the damaged hull of real ships.
use glam::{Vec3, Vec3Swizzles};
use nominal::{
    flight::Input,
    modules::{all, System},
    parts::{Design, Part, PRESETS},
    pressure::Breach,
    ship::Role,
    sim::{Mode, Sim},
};
const PLAIN: &str = "BRIDGE 0 0 0 0\nHALLWAY 0 0 1 0\nREACTOR 0 0 2 0\nENGINE 0 0 3 0\n";
fn ship(text: &str) -> Sim {
    let mut s = Sim::from_design(&Design::from_text(text).expect("valid ship"));
    step(&mut s, 1);
    s
}
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default())
    }
}
fn air(s: &Sim, pod: usize) -> f32 {
    s.cabin.as_ref().unwrap().air.pressure(pod)
}
fn area(s: &Sim, pod: usize) -> u32 {
    let holes = s.cabin.as_ref().unwrap().holes.iter();
    holes.filter(|h| h.pod == pod).map(|h| h.area).sum()
}
fn size(s: &Sim, pod: usize) -> Option<Breach> {
    s.cabin
        .as_ref()
        .unwrap()
        .air
        .settings
        .classify(area(s, pod))
}
/// Sit down, so nothing moves the crew while the ship is being cut.
fn sit(s: &mut Sim) {
    s.pos = s.ship.pods[0].mount.seat;
    s.mode = Mode::Console(Role::Bridge);
}
/// Cut straight out through the side of a pod.
fn cut(s: &mut Sim, pod: usize, radius: f32) {
    let c = s.ship.pods[pod].center + Vec3::new(0.5, 0.5, 0.5);
    s.hull.cut(c + Vec3::X * 10., c + Vec3::X * 34., radius);
    s.fracture();
}
fn shut(s: &mut Sim) {
    for h in &mut s.hatches {
        h.closing = true;
    }
    step(s, 60);
}
#[test]
fn every_room_is_airtight() {
    for m in all().filter(|m| m.mount.is_none() && m.walkable) {
        let mut design = Design::default();
        design.parts = vec![Part::new(&m.id, [0; 3], 0)];
        let mut s = Sim::from_design(&design);
        step(&mut s, 2);
        assert!(air(&s, 0) > 0.199, "{m:?} does not hold air");
        assert_eq!(area(&s, 0), 0, "{m:?}");
    }
}
#[test]
fn preset_ships_hold_air_with_hatches_moving() {
    for (name, text) in PRESETS {
        let mut s = ship(text);
        sit(&mut s);
        let rooms: Vec<usize> = (0..s.design.as_ref().unwrap().parts.len())
            .filter(|&i| s.design.as_ref().unwrap().parts[i].module.walkable)
            .collect();
        let locks: Vec<bool> = s.hatches.iter().map(|h| h.closing).collect();
        shut(&mut s);
        for (h, lock) in s.hatches.iter_mut().zip(locks) {
            h.closing = lock;
        }
        s.survey();
        step(&mut s, 60);
        for i in rooms {
            let pod = s.ship.pods[i].spec.name;
            assert!(air(&s, i) > 0.199, "{name} {pod} leaks");
        }
    }
}
#[test]
fn holes_are_sized_from_the_cut() {
    for (radius, want) in [
        (2., Breach::Small),
        (4., Breach::Medium),
        (6., Breach::Large),
        (17., Breach::Large),
    ] {
        let mut s = ship(PLAIN);
        sit(&mut s);
        cut(&mut s, 2, radius);
        step(&mut s, 1);
        assert_eq!(size(&s, 2), Some(want), "radius {radius}: {}", area(&s, 2));
        let round = std::f32::consts::PI * radius * radius;
        assert!((area(&s, 2) as f32) < round * 1.5, "{} cells", area(&s, 2));
        assert_eq!(area(&s, 0), 0);
    }
}
#[test]
fn a_dent_is_not_a_hole() {
    let mut s = ship(PLAIN);
    sit(&mut s);
    let c = s.ship.pods[2].center + 0.5;
    // Inside only, then outside only.
    s.hull.cut(c + Vec3::Y * 20., c + Vec3::Y * 25., 0.8);
    s.hull.cut(
        c + Vec3::new(8., 0., 0.) + Vec3::Y * 28.5,
        c + Vec3::new(8., 34., 0.),
        0.8,
    );
    s.fracture();
    step(&mut s, 5);
    assert_eq!(area(&s, 2), 0);
}
#[test]
fn shut_hatches_keep_the_leak_in_one_pod() {
    let mut s = ship(PLAIN);
    sit(&mut s);
    shut(&mut s);
    cut(&mut s, 2, 4.);
    step(&mut s, 60 * 11);
    assert_eq!(air(&s, 2), 0.);
    for i in [0, 1, 3] {
        assert!(air(&s, i) > 0.199, "pod {i}");
    }
}
#[test]
fn open_hatches_share_the_leak() {
    let mut s = ship(PLAIN);
    sit(&mut s);
    cut(&mut s, 2, 4.);
    step(&mut s, 60 * 20);
    for i in 0..4 {
        assert!((air(&s, i) - 0.1).abs() < 0.02, "pod {i} {}", air(&s, i));
    }
}
#[test]
fn losing_a_section_empties_it_and_drains_the_next() {
    let mut s = ship(PLAIN);
    sit(&mut s);
    // The seam between the hallway and the reactor.
    let seam = s.ship.seams[1];
    s.hull.rect(seam.cut.0.into(), seam.cut.1.into(), 0);
    s.fracture();
    step(&mut s, 5);
    let gone = s
        .ship
        .pods
        .iter()
        .position(|p| p.system == System::Reactor)
        .unwrap();
    assert_eq!(air(&s, gone), 0.);
    assert!(air(&s, 1) > 0.1);
    step(&mut s, 60 * 11);
    assert_eq!((air(&s, 0), air(&s, 1)), (0., 0.));
}
/// Float in the reactor room with a hole of this size in the wall.
fn exposed(radius: f32, assist: bool) -> (Sim, f32) {
    let mut s = ship(PLAIN);
    shut(&mut s);
    let c = s.ship.pods[2].center + 0.5;
    cut(&mut s, 2, radius);
    s.pos = c + Vec3::X * 8.;
    s.velocity = Vec3::ZERO;
    s.assist = assist;
    step(&mut s, 60 * 3);
    let out = s.pos.x - c.x;
    (s, out)
}
#[test]
fn large_breach_throws_the_crew_out_and_small_ones_cannot() {
    for assist in [true, false] {
        let (s, out) = exposed(9., assist);
        assert!(out > 32., "still aboard at {out}, assist {assist}");
        assert_eq!(s.cabin.as_ref().unwrap().at(s.pos), None);
    }
    for radius in [2., 4.] {
        assert!(exposed(radius, false).1 < 28.);
    }
}
#[test]
fn stations_and_grips_hold() {
    let mut s = ship(PLAIN);
    cut(&mut s, 0, 9.);
    sit(&mut s);
    let seat = s.pos;
    step(&mut s, 120);
    assert_eq!(s.pos, seat);
    let mut s = ship(PLAIN);
    let c = s.ship.pods[2].center + 0.5;
    shut(&mut s);
    // Against the wall beside the hole.
    s.pos = c + Vec3::new(17., 0., 14.);
    s.velocity = Vec3::ZERO;
    cut(&mut s, 2, 7.);
    let i = Input {
        brake: true,
        ..Default::default()
    };
    for _ in 0..120 {
        s.step(i);
    }
    assert!(s.pos.x - c.x < 26., "lost the grip at {}", s.pos.x - c.x);
}
#[test]
fn loose_freight_goes_and_secured_freight_stays() {
    let mut s = Sim::from_design(&Design::from_text(PRESETS[3].1).unwrap());
    step(&mut s, 1);
    sit(&mut s);
    let i = s.items.iter().position(|i| i.slot.is_some()).unwrap();
    let j = (0..s.items.len()).rev().find(|&j| j != i).unwrap();
    s.items[i].slot = None;
    let (pod, rest) = (s.ship.tile_pod(s.items[i].pos).unwrap(), s.items[j].pos);
    let c = s.ship.pods[pod].center;
    let p = s.items[i].pos;
    s.hull.cut(c, c + Vec3::Y * 40., 9.);
    s.fracture();
    step(&mut s, 30);
    assert!(area(&s, pod) > 80);
    assert!(s.items[i].pos.distance(p) > 3.);
    assert_eq!(s.items[j].pos, rest);
}
#[test]
#[ignore = "prints timings"]
fn timing() {
    for (name, text) in PRESETS {
        let mut s = Sim::from_design(&Design::from_text(text).unwrap());
        sit(&mut s);
        let ms = |f: &mut dyn FnMut()| {
            let t = std::time::Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1e3
        };
        let first = ms(&mut || step(&mut s, 1));
        let idle = ms(&mut || step(&mut s, 200)) / 200.;
        cut(&mut s, 1, 9.);
        let scan = ms(&mut || step(&mut s, 1));
        let seam = s.ship.seams[0];
        s.hull.rect(seam.cut.0.into(), seam.cut.1.into(), 0);
        let split = ms(&mut || s.fracture());
        let lost = ms(&mut || step(&mut s, 1));
        println!("{name}: first {first:.1}  idle {idle:.3}  cut {scan:.1}  split {split:.1}  lost {lost:.1} ms");
    }
}
#[test]
fn leaks_are_marked_where_they_are() {
    let mut s = ship(PLAIN);
    sit(&mut s);
    assert!(s.leaks().is_empty());
    cut(&mut s, 0, 4.);
    step(&mut s, 1);
    let c = s.ship.pods[0].center + 0.5;
    let marks = s.leaks();
    assert_eq!(marks.len(), 1, "{marks:?}");
    let m = marks[0];
    assert!((m.radius - 4.).abs() < 1., "{m:?}");
    assert!((m.at - c).yz().length() < 2., "{m:?}");
    assert_eq!(m.size, size(&s, 0).unwrap());
    // In plain view from the middle of the room, but not from two rooms away.
    s.pos = c;
    assert!(s.leaks()[0].clear);
    s.pos = s.ship.pods[2].center + 0.5;
    assert!(!s.leaks()[0].clear);
    // The nearest comes first.
    cut(&mut s, 1, 2.);
    step(&mut s, 1);
    s.pos = c;
    let marks = s.leaks();
    assert_eq!(marks.len(), 2);
    assert!(marks[0].radius > marks[1].radius, "{marks:?}");
}
