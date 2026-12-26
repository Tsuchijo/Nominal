//! Spraying foam at real holes, with the air rushing out.
use glam::{Quat, Vec3};
use nominal::{
    flight::Input,
    foam::FULL,
    items::Offer,
    modules::item,
    parts::Design,
    pressure::Breach,
    sim::{Sim, Tool},
};
const PLAIN: &str = "BRIDGE 0 0 0 0\nHALLWAY 0 0 1 0\nREACTOR 0 0 2 0\nENGINE 0 0 3 0\n";
const ROOM: usize = 2;
fn step(s: &mut Sim, n: usize, trigger: bool) {
    for _ in 0..n {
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
fn foam(s: &Sim) -> usize {
    s.hull.cells.iter().filter(|c| **c == 14).count()
}
/// Go round the rim of the hole until it is shut. Ticks taken, if it worked.
fn seal(s: &mut Sim, c: Vec3, radius: f32) -> Option<usize> {
    let place = s.pos;
    for t in 0..60 * 20 {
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
        let used = FULL - s.foam.left;
        println!(
            "radius {radius}: {t:?} ticks, {used} globs, air {:.3}",
            air(&s)
        );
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
fn a_small_leak_can_be_saved_in_time() {
    let (mut s, c) = ready();
    hole(&mut s, c, 4.);
    step(&mut s, 60 * 3, false);
    s.pos = c - Vec3::X * 14.;
    assert!(seal(&mut s, c, 4.).is_some());
    assert!(air(&s) > 0.08, "{}", air(&s));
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
fn a_patch_is_lumpy_and_stays_near_the_hole() {
    let (mut s, c) = ready();
    hole(&mut s, c, 5.);
    let plan = Sim::from_design(s.design.as_ref().unwrap()).hull;
    seal(&mut s, c, 5.).unwrap();
    let mut proud = 0;
    let mut open = 0;
    for x in 8..40 {
        for y in -24..24 {
            for z in -24..24 {
                let p = c.floor().as_ivec3() + glam::IVec3::new(x, y, z);
                let far = ((y * y + z * z) as f32).sqrt();
                match (s.hull.get(p), plan.get(p)) {
                    (14, was) => {
                        assert!(far < 5. + 7., "foam strayed {far} cells");
                        proud += (was == 0) as u32;
                    }
                    (0, was) if was != 0 => open += 1,
                    _ => {}
                }
            }
        }
    }
    println!("proud {proud}, unfilled {open}, foam {}", foam(&s));
    assert!(proud > 30, "should bulge past the old surface");
}
#[test]
fn bigger_holes_take_more_foam_but_nothing_forbids_them() {
    let used = |radius: f32| {
        let (mut s, c) = ready();
        hole(&mut s, c, radius);
        let mut spent = 0;
        let mut ticks = 0;
        for _ in 0..4 {
            let t = seal(&mut s, c, radius);
            spent += FULL - s.foam.left;
            ticks += t.unwrap_or(60 * 20);
            if t.is_some() {
                break;
            }
            s.refill();
        }
        println!(
            "radius {radius}: {spent} globs, {ticks} ticks, {} open, air {:.3}",
            area(&s),
            air(&s)
        );
        assert_eq!(area(&s), 0, "radius {radius}");
        spent
    };
    let all: Vec<u32> = [4., 8., 12., 17.].map(used).into();
    assert!(all.is_sorted() && all[3] > all[0] * 5, "{all:?}");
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
    assert!(pulled > still + 1.);
}
#[test]
fn the_sprayer_runs_dry_and_a_canister_refills_it() {
    let (mut s, _) = ready();
    step(&mut s, 60 * 8, true);
    assert_eq!(s.foam.left, 0);
    let shown = s.message.clone();
    assert!(shown.contains("EMPTY"), "{shown}");
    s.tool = Tool::Hands;
    let kind = item("FOAM").unwrap();
    let ahead = s.basis()[0];
    s.items.push(nominal::items::Item {
        id: 0,
        kind,
        pos: s.pos + ahead * 14.,
        velocity: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        spin: Vec3::ZERO,
        slot: None,
    });
    s.click();
    assert_eq!(s.offer(), Some(Offer::Refill));
    s.click();
    assert_eq!(s.foam.left, FULL);
    assert!(s.items.is_empty());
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
#[test]
fn a_breach_shrinks_as_it_fills() {
    let (mut s, c) = ready();
    hole(&mut s, c, 6.);
    step(&mut s, 1, false);
    let rank = |s: &Sim| s.cabin.as_ref().unwrap().air.settings.classify(area(s));
    assert_eq!(rank(&s), Some(Breach::Large));
    let mut seen = vec![];
    let place = s.pos;
    for t in 0..600 {
        s.pos = place;
        s.velocity = Vec3::ZERO;
        let a = t as f32 * 0.12;
        let rest = s
            .cabin
            .as_ref()
            .unwrap()
            .holes
            .first()
            .filter(|h| h.area < 30);
        let rim = c + Vec3::new(26., a.cos() * 6., a.sin() * 6.);
        let aim = rest.map_or(rim, |h| h.at);
        look(&mut s, aim);
        step(&mut s, 1, true);
        if seen.last() != Some(&rank(&s)) {
            seen.push(rank(&s));
        }
        if area(&s) == 0 {
            break;
        }
    }
    println!("{seen:?}");
    assert!(seen.contains(&Some(Breach::Medium)) && seen.contains(&None));
}
