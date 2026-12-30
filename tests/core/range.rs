//! The gun range. None of this depends on what the numbers are.
use nominal::{
    flight::Input,
    range::{Arm, Key, Setup, TARGET},
    sim::Sim,
};
use std::sync::{Mutex, MutexGuard};
/// The numbers belong to the whole program, so one test at a time.
static ONE: Mutex<()> = Mutex::new(());
fn alone() -> MutexGuard<'static, ()> {
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}
fn range(arm: &str) -> Sim {
    let arm = Arm::find(arm).expect("that weapon");
    Sim::begin_range(Setup::new(arm, "armed_raider"), None).expect("a range").0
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
