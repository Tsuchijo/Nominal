//! The gun range. None of this depends on what the numbers are.
use nominal::{
    coop::Action,
    flight::Input,
    range::{Arm, Key, Row, Setup, TARGET},
    sim::{Mode, Sim, Tool},
    tune,
};
use glam::Vec3;
use std::sync::{Mutex, MutexGuard};
/// The numbers belong to the whole program, so one test at a time.
static ONE: Mutex<()> = Mutex::new(());
fn alone() -> MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}
fn range(arm: &str) -> Sim {
    let arm = Arm::find(arm).expect("that weapon");
    Sim::begin_range(Setup::new(arm, "raider"), None).expect("a range").0
}
fn fire(s: &mut Sim, seconds: f32) {
    for n in 0..(seconds * 60.) as usize {
        if n % 20 == 0 && s.mode != Mode::Suit {
            s.act(Action::Primary);
        }
        s.step(Input { trigger: true, ..Default::default() });
    }
}
fn wait(s: &mut Sim, seconds: f32) {
    (0..(seconds * 60.) as usize).for_each(|_| s.step(Input::default()));
}
#[test]
fn every_weapon_begins_ready_to_use() {
    let _one = alone();
    let all = Arm::all();
    for system in ["RAILGUN", "CHAIN GUN", "BEAM CUTTER", "AUTOCANNON", "HEAVY ARTILLERY", "PULSE LASER", "BURST RAILGUN", "FRAG CANNON", "PISTOL", "BREACHING CHARGE"] {
        assert!(all.iter().any(|a| a.name() == system), "{system}");
    }
    let mut s = range(all[0].name());
    for _ in &all {
        let r = s.range.as_ref().unwrap();
        let arm = r.setup.arm;
        assert!(!r.dummies.is_empty() && !r.rows.is_empty(), "{arm:?}");
        match arm {
            Arm::Gun(_) => assert!(s.slot == 0 && s.gunner().is_some(), "{arm:?}"),
            Arm::Hand(t) => assert!(s.slot == TARGET && s.tool == t, "{arm:?}"),
            Arm::Charge => {
                wait(&mut s, 0.1);
                assert!(s.back.is_some());
            }
        }
        assert!(!s.hull.solid_at(s.pos, 3.), "{arm:?} stands in a wall");
        s = s.range_key(Key::Arm(1)).expect("the next one");
    }
    assert_eq!(s.range.as_ref().unwrap().setup.arm, all[0]);
}
#[test]
fn ship_weapons_reach_the_target() {
    let _one = alone();
    let guns = Arm::all().into_iter().filter(|a| matches!(a, Arm::Gun(_)));
    for arm in guns {
        let mut s = Sim::begin_range(Setup::new(arm, "raider"), None).unwrap().0;
        fire(&mut s, 4.);
        let r = s.range.as_ref().unwrap();
        assert!(r.shots > 0, "{arm:?} did not fire: {}", s.message);
        assert!(r.toll.cells > 0, "{arm:?} hit nothing: {}", s.message);
    }
}
#[test]
fn hand_tools_do_their_work() {
    let _one = alone();
    for t in ["PISTOL", "SHOTGUN"] {
        let mut s = range(t);
        fire(&mut s, 6.);
        let r = s.range.as_ref().unwrap();
        assert!(r.shots > 0 && r.dummies.iter().any(|d| d.left < 1. || d.limbs > 0), "{t}");
    }
    let mut s = range("laser");
    fire(&mut s, 1.);
    assert!(s.range.as_ref().unwrap().toll.cells > 0, "laser: {}", s.message);
    let mut s = range("saw");
    assert!(s.aimed_mount().is_some());
    let n = s.debris.bodies.len();
    fire(&mut s, 2.);
    assert!(s.debris.bodies.len() > n, "saw: {}", s.message);
    let s = range("extinguisher");
    assert!(!s.fires.is_empty());
    let mut s2 = range("breaching");
    wait(&mut s2, 0.1);
    s2.act(Action::Draw(4));
    assert_eq!(s2.charges.len(), 1, "{}", s2.message);
    wait(&mut s2, 8.);
    let r = s2.range.as_ref().unwrap();
    assert!(r.toll.cells > 0 && s2.back.is_some(), "a charge, and the next one");
    // Something is broken for these.
    for t in ["repair", "foam"] {
        let mut s = range(t);
        let r = s.range.as_ref().unwrap().toll.cells;
        assert!(r > 0, "{t}");
        fire(&mut s, 5.);
        assert!(s.range.as_ref().unwrap().toll.cells < r, "{t}: {}", s.message);
    }
}
#[test]
fn dummies_and_ships_stay_where_they_are() {
    let _one = alone();
    let mut s = range("railgun");
    let ship = s.vessel(TARGET).unwrap().flight.pos;
    let people: Vec<_> = s.foes.iter().map(|f| f.person.pos).collect();
    wait(&mut s, 10.);
    for (f, p) in s.foes.iter().zip(&people) {
        assert!(f.person.pos.distance(*p) < 4., "wandered off");
        assert!(f.able());
        assert_eq!(f.person.tool, Tool::Hands);
    }
    fire(&mut s, 6.);
    assert_eq!(s.vessel(TARGET).unwrap().flight.pos, ship);
    assert!(!s.crew.lost);
}
#[test]
fn there_and_back_and_a_whole_target_again() {
    let _one = alone();
    let mut s = range("railgun");
    fire(&mut s, 5.);
    let lost = s.range.as_ref().unwrap().toll.cells;
    s.range_key(Key::Switch);
    assert!(s.slot == TARGET && s.mode == Mode::Suit);
    assert!(!s.hull.solid_at(s.pos, 3.));
    wait(&mut s, 2.);
    assert!(s.range.as_ref().unwrap().toll.cells >= lost, "the damage is still there");
    s.range_key(Key::Switch);
    assert!(s.slot == 0 && s.gunner().is_some());
    let shots = s.range.as_ref().unwrap().shots;
    fire(&mut s, 3.);
    assert!(s.range.as_ref().unwrap().shots > shots);
    let s = s.range_key(Key::Reset).unwrap();
    let r = s.range.as_ref().unwrap();
    assert_eq!((r.toll.cells, r.shots), (0, 0));
    assert!(r.dummies.iter().all(|d| d.dead.is_none()));
}
#[test]
fn numbers_change_last_through_a_reset_and_save() {
    let _one = alone();
    let root = std::env::temp_dir().join(format!("nominal-range-{}", std::process::id()));
    std::fs::create_dir_all(root.join("modules")).unwrap();
    std::fs::write(root.join("balance.toml"), tune::BUILT).unwrap();
    let own = "[[module]]\nid = \"RAIL_TURRET\"\nstats = { mass = 4 }\n";
    std::fs::write(root.join("modules/a.toml"), own).unwrap();
    let setup = Setup::new(Arm::find("railgun").unwrap(), "raider");
    let (mut s, faults) = Sim::begin_range(setup.clone(), Some(root.clone())).unwrap();
    assert!(faults.is_empty());
    let was = tune::RAIL_HOLE.get();
    let rows = s.range.as_ref().unwrap().rows.clone();
    let go = |s: &mut Sim, row: Row| {
        while s.range.as_ref().unwrap().rows[s.range.as_ref().unwrap().row] != row {
            s.range_key(Key::Row(1));
        }
    };
    go(&mut s, Row::Num(tune::RAIL_HOLE));
    s.range_key(Key::Change(5));
    let now = tune::RAIL_HOLE.get();
    assert!(now > was);
    let stat = rows.iter().copied().find(|r| matches!(r, Row::Stat(_))).unwrap();
    go(&mut s, stat);
    s.range_key(Key::Change(1));
    let mut s = s.range_key(Key::Reset).unwrap();
    assert_eq!(tune::RAIL_HOLE.get(), now);
    assert!(s.range.as_ref().unwrap().unsaved);
    s.range_key(Key::Save);
    assert!(!s.range.as_ref().unwrap().unsaved, "{}", s.message);
    assert!(std::fs::read_to_string(root.join("modules/a.toml")).unwrap().contains(", rounds = "));
    // The next visit has them, and going back to what was built works.
    let (mut s, _) = Sim::begin_range(setup.clone(), Some(root.clone())).unwrap();
    assert!((tune::RAIL_HOLE.get() - now).abs() < 1e-4);
    go(&mut s, Row::Num(tune::RAIL_HOLE));
    s.range_key(Key::Undo);
    assert_eq!(tune::RAIL_HOLE.get(), was);
    Sim::begin_range(setup, None).unwrap();
    for f in ["modules/a.toml", "balance.toml"] {
        std::fs::remove_file(root.join(f)).unwrap();
    }
    std::fs::remove_dir(root.join("modules")).unwrap();
    std::fs::remove_dir(root).unwrap();
}
/// Shells that a hull stops fly off to every side, and are only there to be seen.
#[test]
fn shells_glance_off_a_hull() {
    let _one = alone();
    let mut s = range("chain gun");
    let mut ways = Vec::new();
    for _ in 0..120 {
        s.step(Input { trigger: true, ..Default::default() });
        // The barrel points along -Z.
        let off = s.ordnance.shots.iter().filter(|x| x.spent);
        ways.extend(off.map(|x| x.velocity.normalize()));
    }
    assert!(ways.len() > 20);
    // Not on into the ship.
    assert!(ways.iter().filter(|w| w.z > -0.7).count() * 10 > ways.len() * 9);
    for side in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
        assert!(ways.iter().any(|w| w.dot(side) > 0.5), "none toward {side}");
    }
    wait(&mut s, 2.);
    assert!(s.ordnance.shots.iter().all(|x| !x.spent), "they do not last");
}
