//! Locked doors, and who they open for.
use glam::{IVec3, Vec3};
use nominal::{
    auth::Side,
    body::FOE,
    coop::Action,
    flight::Input,
    parts::{Design, PRESETS},
    sensors::{Key, DOORS, LOCK},
    ship::Role,
    sim::{Mode, Sim},
};
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default());
    }
}
fn design() -> Design {
    let text = PRESETS.iter().find(|p| p.0 == "GUNSHIP").unwrap().1;
    Design::from_text(text).unwrap()
}
/// In the room behind a door inside the ship, looking at it.
fn face_a_door(s: &mut Sim) -> usize {
    let i = s.hatches.iter().position(|h| h.axis == 2 && !h.outer);
    let i = i.unwrap();
    s.mode = Mode::Suit;
    s.pos = s.hatches[i].center.as_vec3() + 0.5 + Vec3::Z * 30.;
    s.head = Default::default();
    s.velocity = Vec3::ZERO;
    assert_eq!(s.near_hatch(), Some(i));
    i
}
/// Aboard a hostile ship whose crew is out of it.
fn aboard() -> Sim {
    let mut s = Sim::hunt(&design(), 7, 0, false);
    s.truce = 1e9;
    s.crew.suited = true;
    s.board();
    for f in &mut s.foes {
        f.person.crew.lost = true;
    }
    s
}
#[test]
fn a_locked_door_opens_for_its_crew_and_shuts_behind_them() {
    let mut s = Sim::from_design(&design());
    step(&mut s, 2);
    s.press(Key::LockAll);
    assert!(s.locked_up() && s.hatches.iter().all(|h| h.locked));
    let i = face_a_door(&mut s);
    assert!(s.bolted(i) && !s.barred(i));
    s.act(Action::Hatch);
    assert!(!s.hatches[i].closing);
    step(&mut s, 60 * 8);
    assert!(!s.hatches[i].closing, "not while somebody is near");
    s.pos = s.ship.pods[0].mount.seat;
    let far = s.pos.distance(s.hatches[i].center.as_vec3()) > 70.;
    if !far {
        s.pos += Vec3::Y * 900.;
    }
    step(&mut s, 60 * 6);
    assert!(s.hatches[i].closing);
    s.press(Key::LockAll);
    assert!(s.hatches.iter().all(|h| !h.locked));
}
#[test]
fn hostile_doors_keep_strangers_out_until_the_power_goes() {
    let mut s = aboard();
    let i = face_a_door(&mut s);
    assert_eq!(s.keys, Side::Hostile);
    s.act(Action::Hatch);
    assert!(s.hatches[i].closing, "locked");
    for p in &mut s.ship.pods {
        p.charge = 0.;
    }
    s.ship.tripped = true;
    s.act(Action::Hatch);
    assert!(!s.hatches[i].closing, "{}", s.message);
}
#[test]
fn a_big_enough_hole_breaks_the_lock() {
    let mut s = aboard();
    let i = face_a_door(&mut s);
    let c = s.hatches[i].center.as_vec3() + 0.5;
    s.hull.cut(c, c, 5.);
    assert!(s.barred(i), "only the window went");
    let side = Vec3::new(0., -12., 0.);
    s.hull.cut(c + side, c + side, 12.);
    assert!(!s.barred(i));
}
#[test]
fn boarders_can_take_over_the_doors() {
    let mut s = aboard();
    let i = face_a_door(&mut s);
    step(&mut s, 2);
    s.press(Key::LockAll);
    assert!(s.barred(i), "asks first");
    s.press(Key::TakeOver);
    assert!(!s.barred(i) && s.hatches[i].locked);
    // Now it is the other crew that is locked out.
    let c = s.hatches[i].center.as_vec3() + 0.5;
    let (a, b) = (c + Vec3::Z * 32., c - Vec3::Z * 32.);
    s.id = FOE;
    assert!(s.barred(i) && s.route(a, b).is_empty());
    s.id = 0;
    assert!(!s.route(a, b).is_empty());
}
#[test]
fn the_strip_shows_a_lock_that_holds() {
    let mut s = Sim::from_design(&design());
    step(&mut s, 60);
    let i = face_a_door(&mut s);
    let strip = s.hatches[i].center + IVec3::NEG_Y * 12;
    let free = s.hull.get(strip);
    s.press(Key::LockAll);
    step(&mut s, 60);
    assert_ne!(s.hull.get(strip), free);
    assert_eq!(s.hull.get(strip), s.blueprint[nominal::index(strip)]);
    s.press(Key::LockAll);
    step(&mut s, 2);
    assert_eq!(s.hull.get(strip), free);
}
#[test]
fn locks_are_on_the_glass() {
    let mut s = Sim::from_design(&design());
    let nav = s.ship.pods[0].mount.nav.unwrap();
    (s.pos, s.head, s.mode) = (nav.seat, nav.facing, Mode::Console(Role::Nav));
    step(&mut s, 2);
    s.act(Action::Draw(2));
    for r in s.rooms() {
        s.press(Key::Room(r));
        let ways = s.ways(r);
        for (n, w) in ways.iter().enumerate().take(2 * DOORS.1) {
            let row = (DOORS.0 + n % DOORS.1) as f32 + 0.5;
            let (door, lock) = match ways.len() > DOORS.1 {
                true => ((n / DOORS.1 * 16) as f32 + 4., 10.),
                false => (4., LOCK as f32 - 2.),
            };
            assert_eq!(s.nav_key(door, row), Some(Key::Door(w.hatch)));
            assert_eq!(s.nav_key(door + lock, row), Some(Key::Lock(w.hatch)));
        }
    }
    s.press(Key::Lock(s.ways(s.chosen().unwrap())[0].hatch));
    assert_eq!(s.hatches.iter().filter(|h| h.locked).count(), 1);
}
