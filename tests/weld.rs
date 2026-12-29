//! Rebuilding damage with the repair tool.
mod common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    flight::Input,
    locker::TANK,
    modules::item,
    pack::{Pack, FULL},
    parts::Design,
    sim::{Sim, Tool},
};
const PLAIN: &str = "BRIDGE 0 0 0 0\nHALLWAY 0 0 1 0\nREACTOR 0 0 2 0\nENGINE 0 0 3 0\n";
const ROOM: usize = 2;
fn step(s: &mut Sim, n: usize, trigger: bool) {
    // Nobody runs out of breath here, however slow the tool is.
    s.crew.suited = true;
    for _ in 0..n {
        s.crew.tank = TANK;
        s.step(Input {
            trigger,
            brake: true,
            ..Default::default()
        })
    }
}
fn look(s: &mut Sim, p: Vec3) {
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (p - s.pos).normalize());
}
/// A hull plate with this much left.
fn plate(left: u32) -> Option<Pack> {
    Some(Pack {
        left,
        ..Pack::plate()
    })
}
/// In the reactor room facing the right wall, with a hole in it.
fn ready(radius: f32) -> (Sim, Vec<u8>, Vec3) {
    let mut s = supplied(Sim::from_design(&Design::from_text(PLAIN).unwrap()));
    for h in &mut s.hatches {
        h.closing = true;
    }
    step(&mut s, 60, false);
    let whole = s.hull.cells.clone();
    let c = s.ship.pods[ROOM].center + 0.5;
    s.pos = c - Vec3::X * 14.;
    s.velocity = Vec3::ZERO;
    s.hull.cut(c + Vec3::X * 10., c + Vec3::X * 34., radius);
    s.fracture();
    look(&mut s, c + Vec3::X * 26.);
    s.tool = Tool::Weld;
    s.back = plate(FULL);
    (s, whole, c)
}
fn area(s: &Sim) -> u32 {
    s.cabin.as_ref().unwrap().holes.iter().map(|h| h.area).sum()
}
fn air(s: &Sim) -> f32 {
    s.cabin.as_ref().unwrap().air.pressure(ROOM)
}
/// Cells that differ from the ship as built.
fn wrong(s: &Sim, whole: &[u8]) -> usize {
    let pairs = s.hull.cells.iter().zip(whole);
    pairs.filter(|(a, b)| a != b).count()
}
/// Hold the trigger without moving until nothing is left.
fn weld(s: &mut Sim) {
    let place = s.pos;
    for t in 0..60 * 900 {
        s.pos = place;
        s.velocity = Vec3::ZERO;
        step(s, 1, true);
        if t > 10 && s.weld.arc.is_none() {
            return;
        }
    }
    panic!("still welding, {} cells to go", s.weld.todo);
}
#[test]
fn the_repair_tool_puts_back_what_was_cut() {
    let (mut s, whole, _) = ready(9.);
    let (n, cut) = (wrong(&s, &whole), s.hull.cells.clone());
    s.back = plate(100_000);
    weld(&mut s);
    assert_eq!(wrong(&s, &whole), 0);
    assert_eq!(area(&s), 0);
    let used = 100_000 - s.back.unwrap().left;
    let copper = whole
        .iter()
        .zip(&cut)
        .filter(|(a, b)| a != b && matches!(a, 9 | 13))
        .count();
    assert_eq!(used as usize, n - copper, "one cell for each");
}
#[test]
fn welding_replaces_foam_without_letting_the_air_out() {
    let (mut s, whole, c) = ready(5.);
    s.tool = Tool::Foam;
    let place = s.pos;
    s.foam.left = 100_000;
    for t in 0..3600 {
        if t > 0 && area(&s) == 0 {
            break;
        }
        let a = t as f32 * 0.12;
        s.pos = place;
        s.velocity = Vec3::ZERO;
        look(&mut s, c + Vec3::new(26., a.cos() * 4., a.sin() * 4.));
        step(&mut s, 1, true);
    }
    step(&mut s, 60, false);
    assert_eq!(area(&s), 0);
    let before = air(&s);
    assert!(before > 0.);
    s.tool = Tool::Weld;
    look(&mut s, c + Vec3::X * 26.);
    s.pos = place;
    for _ in 0..60 * 60 {
        s.pos = place;
        s.velocity = Vec3::ZERO;
        step(&mut s, 1, true);
        assert_eq!(area(&s), 0);
    }
    assert!(!s.hull.cells.contains(&14), "foam left over");
    assert_eq!(wrong(&s, &whole), 0);
    assert!((air(&s) - before).abs() < 1e-4);
}
#[test]
#[ignore = "slow: run after changes to welding or hull plates"]
fn the_plate_on_the_back_becomes_the_hull() {
    let (mut s, whole, _) = ready(5.);
    let n = wrong(&s, &whole);
    s.back = plate(100);
    let mut most = 0;
    for _ in 0..60 * 30 {
        // Every cell is on the plate, in flight or in the hull.
        let left = s.back.map_or(0, |p| p.left) as usize;
        assert_eq!(left + s.weld.chips.len() + n - wrong(&s, &whole), 100);
        most = most.max(s.weld.chips.len());
        step(&mut s, 1, true);
    }
    assert!(most > 10, "{most}");
    assert!(s.back.is_none() && s.weld.chips.is_empty());
    assert_eq!(n - wrong(&s, &whole), 100);
    // Nothing more happens until there is another one.
    step(&mut s, 60, true);
    assert_eq!(n - wrong(&s, &whole), 100);
    let kind = item("PLATES").expect("hull plates");
    let at = s.pos + s.basis()[0] * 15.;
    s.items.push(nominal::items::Item::new(kind, at));
    s.tool = Tool::Hands;
    s.slots.clear();
    let i = s.items.len();
    s.click();
    assert_eq!((s.back, s.items.len()), (plate(FULL), i - 1));
    s.tool = Tool::Weld;
    weld(&mut s);
    assert_eq!(wrong(&s, &whole), 0);
    assert_eq!(s.back.unwrap().left as usize, FULL as usize + 100 - n);
    // It goes back over the shoulder.
    assert!(s.weld.out > 0.);
    step(&mut s, 60, false);
    assert_eq!(s.weld.out, 0.);
}
/// Measuring the holes of a wreck takes milliseconds, so not after every pass.
#[test]
fn holes_are_not_measured_again_for_every_pass() {
    let (mut s, _, _) = ready(5.);
    step(&mut s, 30, false);
    let before = s.scans();
    step(&mut s, 60, true);
    let n = s.scans() - before;
    assert!((1..=6).contains(&n), "{n} times in a second");
    weld(&mut s);
    step(&mut s, 30, false);
    assert_eq!(area(&s), 0);
    // Damage does not wait.
    let before = s.scans();
    s.fracture();
    step(&mut s, 1, false);
    assert_eq!(s.scans(), before + 1);
}
/// The more of a ship is missing, the less often: the crew of a wreck can weld for
/// minutes, and every cut makes measuring it slower.
#[test]
fn a_wreck_is_measured_less_often() {
    let (mut s, _, c) = ready(5.);
    let count = |s: &mut Sim| {
        let before = s.scans();
        for _ in 0..240 {
            s.fracture();
            step(s, 1, false);
        }
        s.scans() - before
    };
    assert_eq!(count(&mut s), 240);
    for n in -3..=3 {
        let at = c + Vec3::Z * 8. * n as f32;
        // Wide enough for the corners too, where a merged skin would still hold.
        s.hull.cut(at - Vec3::X * 60., at + Vec3::X * 60., 44.);
    }
    let n = count(&mut s);
    assert!((2..=24).contains(&n), "{n} times in four seconds");
}
#[test]
fn a_wide_hole_is_worked_from_the_edge() {
    let (mut s, whole, c) = ready(17.);
    s.back = plate(100_000);
    // The air goes long before the job is done.
    s.crew.suited = true;
    let place = s.pos;
    for t in 0..60 * 240 {
        let a = t as f32 * 0.01;
        s.pos = place;
        s.velocity = Vec3::ZERO;
        let mut aim = c + Vec3::new(26., a.cos() * 10., a.sin() * 10.);
        // The air vent on the ceiling loses a corner too.
        if t > 60 * 180 {
            aim = s.ship.vents[ROOM].1.as_vec3() + 0.5;
        }
        look(&mut s, aim);
        step(&mut s, 1, true);
        if t % 60 == 0 && wrong(&s, &whole) == 0 {
            println!("wide hole {} s", t / 60);
            break;
        }
    }
    assert_eq!(wrong(&s, &whole), 0);
}
#[test]
fn consoles_and_cut_wiring_work_again() {
    let mut s = supplied(Sim::from_design(&Design::from_text(PLAIN).unwrap()));
    step(&mut s, 5, false);
    let whole = s.hull.cells.clone();
    let console = s.ship.pods[0].mount.console.unwrap().as_vec3() + 0.5;
    s.pos = s.ship.pods[0].center + Vec3::new(0.5, 4., 8.);
    s.velocity = Vec3::ZERO;
    s.hull.cut(console, console + Vec3::Y * 0.1, 4.);
    s.fracture();
    assert!(!s.ship.pods[0].terminal);
    s.back = plate(FULL);
    s.tool = Tool::Weld;
    look(&mut s, console);
    weld(&mut s);
    assert!(s.ship.pods[0].terminal);
    assert_eq!(wrong(&s, &whole), 0);
    // Cut the trunk in the reactor room.
    let live = s.ship.pods[0].connected;
    assert!(live);
    let wire = whole.iter().filter(|m| matches!(m, 9 | 13)).count();
    let (mut s, ..) = ready(3.);
    let feed = s.ship.pods[1].mount.feed.0.as_vec3() + 0.5;
    s.hull.cut(feed - Vec3::X * 3., feed + Vec3::X * 3., 5.);
    s.fracture();
    s.pos = s.ship.pods[1].center + Vec3::new(0.5, 4., 0.5);
    s.back = plate(100_000);
    look(&mut s, feed);
    weld(&mut s);
    let now = s.hull.cells.iter().filter(|m| matches!(m, 9 | 13)).count();
    assert_eq!(now, wire);
}
#[test]
fn nobody_gets_welded_into_a_wall() {
    let (mut s, whole, c) = ready(9.);
    // Floating in the hole itself.
    s.pos = c + Vec3::X * 25.;
    let place = s.pos;
    look(&mut s, c + Vec3::new(25., 12., 0.));
    for _ in 0..60 * 60 {
        s.pos = place;
        s.velocity = Vec3::ZERO;
        step(&mut s, 1, true);
    }
    assert!(!s.hull.solid_at(place, 5.));
    assert!(wrong(&s, &whole) > 0);
}
