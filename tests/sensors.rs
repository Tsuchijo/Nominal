//! The sensor station beside the helm.
use glam::Vec3;
use nominal::{
    coop::Action,
    flight::Input,
    life::Supply,
    modules::System,
    parts::{Design, PRESETS},
    sensors::{Key, Page, DOORS, VALVE},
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
    let at = nav.panel.corner + nav.panel.across * u + nav.panel.down * v;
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
        (2, 16., Page::Rooms),
        (3, 27., Page::Camera),
        (1, 4., Page::Radar),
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
fn rooms_are_picked_off_the_plan() {
    let mut s = seated(SHIP);
    s.act(Action::Draw(2));
    for r in s.rooms() {
        let plan = s.plan().unwrap();
        let tile = s.room_tiles().find(|t| t.1 == r).unwrap().0;
        let at = plan.place((tile.as_vec3() + 0.5) * 64.) / 8.;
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
    let hub = room(&s, "HUB");
    s.act(Action::Draw(2));
    s.press(Key::Room(hub));
    touch(&mut s, 20., VALVE as f32 + 0.5);
    assert!(!s.valve_of(hub).unwrap().open);
    touch(&mut s, 20., VALVE as f32 + 0.5);
    assert!(s.valve_of(hub).unwrap().open);
    let ways = s.ways(hub);
    assert!(ways.len() >= 3 && ways.iter().all(|w| !w.space), "{ways:?}");
    let was = ways[0].open;
    touch(&mut s, 4., DOORS.0 as f32 + 0.5);
    assert_eq!(s.ways(hub)[0].open, !was, "{}", s.message);
    s.press(Key::ShutAll);
    step(&mut s, 90);
    assert!(s.ways(hub).iter().all(|w| !w.open));
}
#[test]
fn venting_takes_two_clicks_and_empties_one_room() {
    let mut s = seated(SHIP);
    let (hub, deck) = (room(&s, "HUB"), 0);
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
    let hub = room(&s, "HUB");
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
    let hub = room(&s, "HUB");
    s.press(Key::Room(hub));
    s.ship.pods[hub].connected = false;
    s.press(Key::Valve);
    assert!(s.valve_of(hub).unwrap().open);
    assert!(s.troubled(hub, &s.valves()) && s.room_view(hub).is_none());
}
#[test]
fn every_room_has_a_camera_that_can_be_shot_out() {
    let mut bad = Vec::new();
    for (name, text) in PRESETS {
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
        assert!(s.debris.bodies.is_empty(), "{name}: they hold on");
        let r = s.rooms()[0];
        let cell = s.ship.eyes.iter().find(|e| e.pod == r).unwrap().cell;
        s.hull.cut(cell.as_vec3() + 0.5, cell.as_vec3() + 0.6, 3.);
        assert!(s.room_view(r).is_none());
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
#[test]
fn a_life_scan_counts_who_is_where() {
    let mut s = seated(SHIP).with_raider();
    let ship = |s: &Sim| {
        let all = s.contacts();
        all.into_iter().find(|b| b.target == Target::Ship).unwrap()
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
