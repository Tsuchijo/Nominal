//! Spraying foam at real holes, with the air rushing out.
use glam::{Quat, Vec3};
use nominal::{
    flight::Input,
    foam::FULL,
    items::Offer,
    locker::TANK,
    modules::item,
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
/// In the reactor room with foam in hand, hatches shut, facing the right wall.
fn ready() -> (Sim, Vec3) {
    let mut s = Sim::from_design(&Design::from_text(PLAIN).unwrap());
    for h in &mut s.hatches {
        h.closing = true;
    }
    step(&mut s, 60, false);
    let c = s.ship.pods[ROOM].center + 0.5;
    s.pos = c - Vec3::X * 14.;
    s.velocity = Vec3::ZERO;
    s.tool = Tool::Foam;
    look(&mut s, c + Vec3::X * 26.);
    (s, c)
}
fn hole(s: &mut Sim, c: Vec3, radius: f32) {
    s.hull.cut(c + Vec3::X * 10., c + Vec3::X * 34., radius);
    s.fracture();
    s.hull.discard_undo();
}
fn area(s: &Sim) -> u32 {
    let holes = s.cabin.as_ref().unwrap().holes.iter();
    holes.filter(|h| h.pod == ROOM).map(|h| h.area).sum()
}
fn air(s: &Sim) -> f32 {
    s.cabin.as_ref().unwrap().air.pressure(ROOM)
}
/// Go round the rim of the hole until it is shut. Ticks taken, if it worked.
fn seal(s: &mut Sim, c: Vec3, radius: f32) -> Option<usize> {
    let place = s.pos;
    s.foam.left = 100_000;
    for t in 0..60 * 120 {
        if t > 0 && area(s) == 0 {
            step(s, 30, false);
            return Some(t);
        }
        // Work inward as the hole closes.
        let r = ((area(s).max(1) as f32) / std::f32::consts::PI)
            .sqrt()
            .min(radius);
        let a = t as f32 * 0.12;
        s.pos = place;
        s.velocity = Vec3::ZERO;
        let rest = s.cabin.as_ref().unwrap().holes.iter();
        let rest = rest.filter(|h| h.pod == ROOM).max_by_key(|h| h.area);
        let mid = rest.map_or(c, |h| h.at).with_x(c.x);
        let r = if area(s) < 30 { 0. } else { r };
        look(s, mid + Vec3::new(26., a.cos() * r, a.sin() * r));
        step(s, 1, true);
    }
    None
}
#[test]
fn foam_shuts_a_hole_for_good() {
    for radius in [2., 3., 4., 5., 6., 7.] {
        let (mut s, c) = ready();
        hole(&mut s, c, radius);
        step(&mut s, 1, false);
        assert!(area(&s) > 0);
        let t = seal(&mut s, c, radius);
        assert!(
            t.is_some(),
            "radius {radius}, {} cells still open",
            area(&s)
        );
        let left = air(&s);
        step(&mut s, 60 * 90, false);
        assert_eq!(area(&s), 0, "foam should not wear off");
        assert!((air(&s) - left).abs() < 1e-4);
    }
}
#[test]
fn misses_clean_themselves_up() {
    let (mut s, c) = ready();
    let before = s.hull.cells.clone();
    look(&mut s, c + Vec3::new(26., 0., 0.));
    step(&mut s, 60, true);
    assert!(s.foam.left < FULL);
    assert!(s.foam.globs.iter().any(|g| g.missed));
    step(&mut s, 60 * 5, false);
    assert!(s.foam.globs.is_empty());
    assert!(s.hull.cells == before, "a miss should leave nothing behind");
}
#[test]
fn debug_refill() {
    let (mut s, _) = ready();
    step(&mut s, 60, true);
    assert!(s.foam.left < FULL);
    s.refill();
    assert_eq!(s.foam.left, FULL);
}
#[test]
fn escaping_air_carries_the_spray() {
    // Aim straight at the wall, well beside a large hole.
    let drift = |cut: bool| {
        let (mut s, c) = ready();
        if cut {
            hole(&mut s, c, 9.);
        }
        s.pos = c + Vec3::new(-14., 0., -14.);
        look(&mut s, c + Vec3::new(26., 0., -14.));
        step(&mut s, 1, true);
        let mut z = 0f32;
        for _ in 0..60 {
            step(&mut s, 1, false);
            if let Some(g) = s.foam.globs.first() {
                z = g.pos.z - (c.z - 14.);
            }
        }
        z
    };
    let (still, pulled) = (drift(false), drift(true));
    println!("still {still} pulled {pulled}");
    assert!(pulled > still);
}
#[test]
fn the_sprayer_runs_dry_and_a_canister_refills_it() {
    let (mut s, _) = ready();
    s.foam.left = 5;
    step(&mut s, 60 * 8, true);
    assert_eq!(s.foam.left, 0);
    let shown = s.message.clone();
    assert!(shown.contains("EMPTY"), "{shown}");
    s.tool = Tool::Hands;
    let kind = item("FOAM").unwrap();
    let ahead = s.basis()[0];
    let before = s.items.len();
    let at = s.pos + ahead * 14.;
    s.items.push(nominal::items::Item::new(kind, at));
    s.click();
    assert_ne!(s.offer(), Some(Offer::Refill), "no sprayer on the belt");
    s.belt[0] = Some(Tool::Foam);
    assert_eq!(s.offer(), Some(Offer::Refill));
    s.click();
    assert_eq!(s.foam.left, FULL);
    assert_eq!(s.items.len(), before);
}
#[test]
fn foam_does_not_bury_the_crew() {
    let (mut s, c) = ready();
    hole(&mut s, c, 9.);
    s.pos = c + Vec3::X * 25.;
    s.velocity = Vec3::ZERO;
    look(&mut s, c + Vec3::new(26., 9., 0.));
    for _ in 0..120 {
        s.pos = c + Vec3::X * 25.;
        s.velocity = Vec3::ZERO;
        step(&mut s, 1, true);
    }
    assert!(!s.hull.solid_at(s.pos, 5.));
}
/// Foam finds the damage without perfect aim: beside a hole, and straight through the
/// middle of one that is 1 m across. The middle of a larger one catches nothing.
#[test]
fn foam_finds_the_rim() {
    let held = |radius: f32, off: f32| {
        let (mut s, c) = ready();
        hole(&mut s, c, radius);
        let place = s.pos;
        for t in 0..180 {
            s.pos = place;
            s.velocity = Vec3::ZERO;
            look(&mut s, c + Vec3::new(26., off * 0.6, off * 0.8));
            step(&mut s, 1, t < 60);
        }
        let cells = s.hull.cells.iter().filter(|c| **c == 14).count();
        cells as f32 / ((FULL - s.foam.left) * nominal::tune::FOAM_SWELL.count() as u32) as f32
    };
    assert!(held(7., 0.) > 0.5 && held(10., 0.) > 0.5, "the middle");
    assert!(held(10., 20.) > 0.3, "half a metre beside it");
    assert_eq!(held(14., 0.), 0., "nothing to hold on to");
    assert_eq!(held(4., 28.), 0., "too far away");
}
