//! The sensor station beside the helm.
use glam::Vec3;
use nominal::{
    coop::Action,
    flight::Input,
    life::Supply,
    modules::System,
    parts::{Design, HULLS},
    sensors::{Key, Page, DOOR, LEAF, ORDERS},
    ship::Role,
    sim::{Mode, Sim},
    track::Target,
};
const SHIP: &str = "COMMAND_DECK 0 0 0 0\nHUB 0 0 3 0\nLIFE_SUPPORT 0 0 4 0\nREACTOR 0 0 5 0\n\
    AIRLOCK 1 0 3 3\n";
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default());
    }
}
fn seated(text: &str) -> Sim {
    let mut s = Sim::from_design(&Design::from_text(text).unwrap());
    let nav = s.ship.pods[0].mount.nav.unwrap();
    (s.pos, s.head, s.mode) = (nav.seat, nav.facing, Mode::Console(Role::Nav));
    step(&mut s, 2);
    s
}
fn room(s: &Sim, name: &str) -> usize {
    let mut all = s.ship.pods.iter();
    all.position(|p| p.spec.name == name).unwrap()
}
fn air(s: &Sim, pod: usize) -> f32 {
    s.valve_of(pod).unwrap().air
}
/// Click a place on the glass, the way a player does.
fn touch(s: &mut Sim, u: f32, v: f32) {
    let nav = s.ship.pods[0].mount.nav.unwrap();
    let at = nav.panel.place(glam::Vec2::new(u, v));
    let way = nav.facing.inverse() * (at - s.pos).normalize();
    s.glance = [(-way.x).atan2(-way.z), way.y.asin()];
    step(s, 1);
    s.act(Action::Primary);
}
#[test]
fn the_pages_flip_by_key_and_by_click() {
    let mut s = seated(SHIP);
    assert_eq!(s.nav.page, Page::Radar);
    for (key, u, page) in [
        (2, 9., Page::Rooms),
        (3, 14., Page::Camera),
        (4, 18., Page::Scan),
        (5, 24., Page::Tasks),
        (6, 29., Page::Comms),
        (1, 3., Page::Radar),
    ] {
        s.nav.page = Page::Radar;
        s.act(Action::Draw(key));
        assert_eq!(s.nav.page, page);
        s.nav.page = Page::Radar;
        touch(&mut s, u, 0.5);
        assert_eq!(s.nav.page, page);
    }
}
#[test]
fn rooms_are_picked_off_the_model() {
    let mut s = seated(SHIP);
    s.act(Action::Draw(2));
    s.press(Key::Zoom);
    for r in s.rooms() {
        let tile = s.room_tiles().find(|t| t.1 == r).unwrap().0;
        let at = s.model().unwrap().place(tile.as_vec3() + 0.5).0 / 8.;
        touch(&mut s, at.x, at.y);
        assert_eq!(s.chosen(), Some(r));
    }
    // T goes through all of them and comes back around.
    let first = s.chosen();
    for _ in s.rooms() {
        s.act(Action::Lock);
    }
    assert_eq!(s.chosen(), first);
}
#[test]
fn valves_and_doors_answer_to_the_glass() {
    let mut s = seated(SHIP);
    let hub = room(&s, "ROOM");
    s.act(Action::Draw(2));
    s.press(Key::Room(hub));
    touch(&mut s, 4., ORDERS as f32 + 0.5);
    assert!(!s.valve_of(hub).unwrap().open);
    touch(&mut s, 4., ORDERS as f32 + 0.5);
    assert!(s.valve_of(hub).unwrap().open);
    let ways = s.ways(hub);
    assert!(ways.len() >= 3 && ways.iter().all(|w| !w.space), "{ways:?}");
    let was = ways[0].open;
    touch(&mut s, 4., LEAF as f32 + 0.5);
    assert_eq!(s.ways(hub)[0].open, !was, "{}", s.message);
    s.press(Key::ShutAll);
    step(&mut s, 90);
    assert!(s.ways(hub).iter().all(|w| !w.open));
}
/// From every side, a click on a door chooses it and the next one works it.
#[test]
fn doors_are_worked_on_the_model() {
    let mut s = seated(SHIP);
    s.act(Action::Draw(2));
    let hub = room(&s, "ROOM");
    for k in 0..16 {
        s.press(Key::Turn);
        if k == 8 {
            s.press(Key::Zoom);
        }
        for w in s.ways(hub) {
            s.press(Key::Room(hub));
            let c = (s.hatches[w.hatch].center.as_vec3() + 0.5) / 64.;
            let at = s.model().unwrap().place(c).0 / 8.;
            assert!(at.x > 0. && at.x < 32. && at.y > 1. && at.y < 16., "{at}");
            assert_eq!(s.nav_key(at.x, at.y), Some(Key::Pick(w.hatch)));
            s.press(Key::Pick(w.hatch));
            assert_eq!(s.door().unwrap().hatch, w.hatch);
            let was = s.hatches[w.hatch].closing;
            s.press(Key::Pick(w.hatch));
            assert_eq!(s.hatches[w.hatch].closing, !was, "{}", s.message);
        }
    }
}
#[test]
fn the_arrows_go_through_the_doors_and_keys_turn_the_model() {
    let mut s = seated(SHIP);
    s.act(Action::Draw(2));
    let hub = room(&s, "ROOM");
    s.press(Key::Room(hub));
    let mut seen = Vec::new();
    for _ in s.ways(hub) {
        seen.push(s.door().unwrap().hatch);
        touch(&mut s, 30., DOOR as f32 + 0.5);
    }
    let first = seen[0];
    assert_eq!(s.door().unwrap().hatch, first);
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(seen.len(), s.ways(hub).len());
    let at = |s: &Sim| s.model().unwrap().place(Vec3::ZERO).0;
    let (was, pos) = (at(&s), s.flight.pos);
    for _ in 0..30 {
        s.step(Input {
            axes: Vec3::X,
            ..Default::default()
        });
    }
    assert!(at(&s).distance(was) > 1.);
    assert!(s.flight.pos.distance(pos) < 1e-3, "the ship does not move");
}
#[test]
fn venting_takes_two_clicks_and_empties_one_room() {
    let mut s = seated(SHIP);
    let (hub, deck) = (room(&s, "ROOM"), 0);
    s.press(Key::Room(hub));
    s.press(Key::ShutAll);
    step(&mut s, 90);
    s.press(Key::Vent);
    assert!(!s.dumping(hub), "asks first");
    // It forgets after a while.
    step(&mut s, 60 * 6);
    s.press(Key::Vent);
    assert!(!s.dumping(hub));
    s.press(Key::Vent);
    assert!(s.dumping(hub), "{}", s.message);
    step(&mut s, 60 * 10);
    assert!(air(&s, hub) < 0.001);
    assert!(air(&s, deck) > 0.19, "shut doors hold");
    assert_eq!(s.valve_of(hub).unwrap().supply, Supply::Vented);
    // Opening a door onto that asks too.
    let door = s.ways(hub)[0].hatch;
    s.press(Key::Door(door));
    assert!(s.hatches[door].closing);
    s.press(Key::Vent);
    assert!(!s.dumping(hub));
    step(&mut s, 60 * 40);
    assert!(air(&s, hub) > 0.19, "life support brings it back");
}
#[test]
fn venting_puts_out_a_fire() {
    let mut s = seated(SHIP);
    let hub = room(&s, "ROOM");
    s.press(Key::Room(hub));
    s.press(Key::ShutAll);
    step(&mut s, 90);
    let c = s.ship.pods[hub].center + Vec3::new(6., -6., 6.);
    assert!(s.ignite(c, Vec3::NEG_Y));
    assert!(s.burning(hub) && s.troubled(hub, &s.valves()));
    s.press(Key::Vent);
    s.press(Key::Vent);
    step(&mut s, 60 * 12);
    assert!(s.fires.is_empty());
}
#[test]
fn an_airlock_keeps_its_air_in_the_tank() {
    let mut s = seated(SHIP);
    let lock = room(&s, "AIRLOCK");
    s.press(Key::Room(lock));
    s.press(Key::ShutAll);
    step(&mut s, 90);
    s.press(Key::Vent);
    s.press(Key::Vent);
    step(&mut s, 60 * 3);
    assert_eq!(s.valve_of(lock).unwrap().supply, Supply::Pumped);
    assert!(!s.dumping(lock));
}
#[test]
fn a_room_that_is_cut_off_does_not_answer() {
    let mut s = seated(SHIP);
    let hub = room(&s, "ROOM");
    s.press(Key::Room(hub));
    s.ship.pods[hub].connected = false;
    s.press(Key::Valve);
    assert!(s.valve_of(hub).unwrap().open);
    assert!(s.troubled(hub, &s.valves()) && s.room_view(hub).is_none());
}
#[test]
fn every_room_has_a_camera_that_can_be_shot_out() {
    let mut bad = Vec::new();
    for (name, text) in HULLS {
        let mut s = Sim::from_design(&Design::from_text(text).unwrap());
        step(&mut s, 1);
        if s.ship.pods[0].mount.nav.is_none() {
            continue;
        }
        for r in s.rooms() {
            let at = s.room_view(r);
            let what = s.ship.pods[r].spec.name;
            let Some((eye, turn)) = at else {
                bad.push(format!("{name}: no camera in {what}"));
                continue;
            };
            assert_eq!(s.ship.tile_pod(eye), Some(r), "{name} {what}");
            // It looks at something farther off than its own mount.
            let hit = s.hull.pick(eye, turn * Vec3::NEG_Z).unwrap();
            assert!(hit.distance(eye) > 8., "{name} {what}");
        }
        s.fracture();
        // Drones in their cradles are not part of the hull.
        let loose = s.debris.bodies.iter().filter(|b| !b.drone).count();
        assert_eq!(loose, 0, "{name}: they hold on");
        let r = s.rooms()[0];
        let cell = s.ship.eyes.iter().find(|e| e.pod == r).unwrap().cell;
        s.hull.cut(cell.as_vec3() + 0.5, cell.as_vec3() + 0.6, 3.);
        assert!(s.room_view(r).is_none());
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
/// Whichever way it is turned, a contact stays on the glass and can be clicked.
#[test]
fn the_radar_turns_and_zooms() {
    let mut s = seated(SHIP).with_raider();
    let hold = |axes: Vec3| Input {
        axes,
        ..Default::default()
    };
    for way in [Vec3::Y, Vec3::NEG_Y, Vec3::X, Vec3::new(0.5, 0.9, -0.6)] {
        let at = s.flight.pos + way.normalize() * 180.;
        s.other.as_mut().unwrap().flight.pos = at;
        for axes in [Vec3::X, Vec3::NEG_Z, Vec3::NEG_X, Vec3::Z] {
            for _ in 0..25 {
                s.step(hold(axes));
            }
            let all = s.contacts();
            let b = all.iter().find(|b| b.target == Target::Ship(1)).unwrap();
            let tip = s.plot(b, &s.scope(&all)).unwrap().1 / 8.;
            assert!(
                tip.x > 0. && tip.x < 32. && tip.y > 2. && tip.y < 16.,
                "{tip}"
            );
            assert_eq!(s.nav_key(tip.x, tip.y), Some(Key::Contact(Target::Ship(1))));
        }
    }
    let scale = |s: &Sim| s.scale(&s.contacts());
    let start = scale(&s);
    for _ in 0..40 {
        s.step(hold(Vec3::Y));
    }
    assert!(scale(&s) < start * 0.8);
    for _ in 0..60 * 8 {
        s.step(hold(Vec3::NEG_Y));
    }
    assert_eq!(scale(&s), nominal::track::RANGE);
    // It does not go on past the end, so the way back starts at once.
    s.step(hold(Vec3::Y));
    assert!(scale(&s) < nominal::track::RANGE);
    s.set_lock(Some(Target::Ship(1)));
    assert_eq!(scale(&s), start, "a new lock is fitted again");
}
#[test]
fn a_life_scan_counts_who_is_where() {
    let mut s = seated(SHIP).with_raider();
    let ship = |s: &Sim| {
        let all = s.contacts();
        all.into_iter().find(|b| b.target == Target::Ship(1)).unwrap()
    };
    assert_eq!(ship(&s).life, None);
    s.press(Key::Scan);
    assert_eq!(ship(&s).life, None, "it takes a moment to get there");
    step(&mut s, 60 * 5);
    // The raider was built without a crew, and there is one person here.
    assert_eq!(ship(&s).life, Some(0));
    assert_eq!((s.living_in(0), s.living().len()), (1, 1));
    // Somebody adrift is a contact of their own, and only while it lasts.
    let drift = |s: &Sim| {
        let all = s.contacts();
        all.iter().any(|b| matches!(b.target, Target::Person(_)))
    };
    assert!(!drift(&s));
    let seat = s.pos;
    s.pos += Vec3::Y * 300.;
    assert!(drift(&s) && s.living_in(0) == 0);
    s.crew.lost = true;
    assert!(!drift(&s), "only the living");
    s.crew.lost = false;
    s.pos = seat;
    step(&mut s, 60 * 40);
    assert_eq!(ship(&s).life, None);
    s.press(Key::Scan);
    assert!(s.scanned().is_some());
    let helm = s.ship.pods.iter().position(|p| p.system == System::Helm);
    s.ship.pods[helm.unwrap()].connected = false;
}
