//! Many ships in one place. The scenarios are in tests/fleet/.
use nominal::{
    body::Part,
    coop::Frame,
    encounter::SHIPS,
    parts::{Design, HULLS},
    quest::{self, Folder},
    sim::Sim,
    track::Target,
};
use std::path::Path;
fn start(id: &str, stage: &str, mate: bool) -> Sim {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        assert!(quest::work_in(Folder {
            scenarios: root.join("tests/fleet"),
            ships: root.join("ships"),
        }));
        let all: Vec<_> = quest::faults().iter().filter(|f| f.1.fatal).collect();
        assert!(all.is_empty(), "{all:#?}");
    });
    let p = HULLS.iter().find(|p| p.0 == "GUNSHIP").expect("a gunship");
    let ship = Design::from_text(p.1).unwrap();
    Sim::scenario(&ship, 5, id, Some(stage), mate).unwrap()
}
fn run(s: &mut Sim, seconds: f32) {
    for _ in 0..(seconds * 60.) as u32 {
        s.step(Default::default());
    }
}
fn flag(s: &Sim, name: &str) -> bool {
    let all = &s.story().unwrap().tasks;
    all.iter().any(|t| t.flags.contains(name))
}
fn slot(s: &Sim, name: &str) -> usize {
    let found = s.sent().find(|e| e.1.place().id == name);
    found.unwrap_or_else(|| panic!("{name} is not here")).0
}
/// Somebody of a ship's crew is hurt a little by the player.
fn hurt(s: &mut Sim, slot: usize) {
    let who = s.foes.iter().find(|f| f.home == slot).unwrap().person.id;
    s.wound(who, Part::LeftArm, 0.05, true, "A TEST");
}
fn beat(s: &mut Sim, slot: usize) {
    for f in s.foes.iter_mut().filter(|f| f.home == slot) {
        f.person.crew.lost = true;
    }
}
#[test]
fn looking_from_another_ship_leaves_everything_as_it_was() {
    let mut s = start("crowd", "all", false);
    run(&mut s, 2.);
    let all = s.slots_beside();
    assert_eq!(all, [1, 2, 3, 4, 5, 6]);
    let was = s.digest();
    for a in all.clone() {
        let seen = s.try_aboard(a, |s| {
            assert_eq!(s.slot, a);
            assert_eq!(s.other.as_ref().unwrap().slot, 0);
            for b in s.slots_beside() {
                assert_eq!(s.try_aboard(b, |s| s.slot), Some(b));
            }
            s.others().count()
        });
        assert_eq!(seen, Some(6));
        assert_eq!(s.digest(), was, "after a look from {a}");
    }
    // The crew can move over to any of them, and home again.
    s.board_ship(5);
    assert_eq!((s.slot, s.others().count()), (5, 6));
    assert!(s.vessel(0).is_some_and(|o| o.mine));
    s.board();
    assert_eq!(s.slot, 0);
}
#[test]
fn a_crowd_goes_the_same_way_on_both_computers() {
    for stage in ["all", "more"] {
        let run = || {
            let mut s = start("crowd", stage, true);
            for _ in 0..60 * 25 {
                s.step_both([&Frame::default(), &Frame::default()]);
            }
            s.digest()
        };
        let other = std::thread::spawn(run);
        assert_eq!(run(), other.join().unwrap(), "{stage}");
    }
}
#[test]
fn ships_go_for_those_they_are_at_war_with() {
    let mut s = start("crowd", "all", false);
    run(&mut s, 3.);
    let prey = |s: &Sim, n: &str| s.vessel(slot(s, n)).unwrap().prey;
    let (foe, friend) = (slot(&s, "a"), slot(&s, "d"));
    // The friendly one is closer to it than the crew.
    assert_eq!(prey(&s, "a"), Some(friend));
    assert_eq!(prey(&s, "d"), Some(foe));
    for n in ["b", "c", "e", "f"] {
        assert_eq!(prey(&s, n), None, "{n}");
    }
    assert_eq!((s.fights().count(), s.enemies()), (1, 3));
    beat(&mut s, friend);
    run(&mut s, 12.);
    assert_eq!(prey(&s, "a"), Some(0));
    beat(&mut s, foe);
    run(&mut s, 12.);
    assert!(!s.fighting() && flag(&s, "a"));
}
#[test]
fn a_team_stands_together_and_others_stay_out_of_it() {
    let mut s = start("crowd", "all", false);
    run(&mut s, 1.);
    let [b, c, f] = ["b", "c", "f"].map(|n| slot(&s, n));
    hurt(&mut s, b);
    run(&mut s, 0.1);
    assert!(!s.peace_of(b) && !s.peace_of(c) && s.peace_of(f));
    assert!(flag(&s, "b") && !flag(&s, "c"));
    assert_eq!(s.fights().count(), 3);
    // One less leaves the others at it.
    beat(&mut s, b);
    run(&mut s, 12.);
    let won: Vec<_> = s.fights().filter(|f| f.won).map(|f| f.slot).collect();
    assert_eq!(won, [b]);
    assert!(s.fighting() && s.enemies_of(c) == 1);
}
#[test]
fn ships_come_and_go_up_to_the_most() {
    let mut s = start("crowd", "more", false);
    run(&mut s, 0.5);
    // There is only room for the first of the two that want to come.
    assert_eq!(s.others().count(), SHIPS - 1);
    assert!(s.sent().any(|e| e.1.place().id == "g"));
    assert!(!s.sent().any(|e| e.1.place().id == "h"));
    let leaves = slot(&s, "f");
    s.lock = Some(Target::Ship(leaves));
    run(&mut s, 30.);
    assert!(flag(&s, "gone"));
    assert!(!s.sent().any(|e| e.1.place().id == "f"));
    // Its number is free for the next one, which is not what was locked on to.
    assert_eq!(slot(&s, "h"), leaves);
    assert_eq!(s.lock, None);
}
#[test]
fn people_come_over_from_several_ships_at_once() {
    let mut s = start("party", "wait", false);
    let mut both = false;
    let had = s.items.len();
    for _ in 0..60 * 400 {
        s.step(Default::default());
        let story = s.story().unwrap();
        both |= story.tasks.len() == 1 && s.foes.iter().filter(|f| f.home != f.person.slot).count() > 1;
        if story.tasks.iter().any(|t| t.step().id == "end") {
            break;
        }
    }
    let at = s.story().unwrap().tasks.first().map(|t| t.step().id.clone());
    assert_eq!(at.as_deref(), Some("end"));
    assert!(both || s.items.len() < had, "nobody was on the way");
    let guest = s.foes.iter().find(|f| f.rides).expect("a passenger");
    assert_eq!((guest.home, guest.person.slot), (0, 0));
    // Everybody else is where they belong, and nobody is angry.
    let astray = s.foes.iter().filter(|f| f.home != f.person.slot).count();
    assert_eq!(astray, 0);
    assert!(!s.fighting());
}
#[test]
fn the_check_knows_which_ships_can_be_together() {
    let text = std::fs::read_to_string("tests/fleet/crowd.toml").unwrap();
    let faults = |from: &str, to: &str| {
        assert!(text.contains(from));
        let text = text.replacen(from, to, 1);
        let files = [("crowd".to_owned(), text)];
        let all = quest::compile(&files).1;
        let all: Vec<String> = all.into_iter().filter(|f| f.1.fatal).map(|f| f.1.text).collect();
        all.join("\n")
    };
    assert_eq!(faults("\"f\"]", "\"f\"]"), "");
    let more = faults("\"f\"]", "\"f\", \"g\", \"h\"]");
    assert!(more.contains("at most 7"), "{more}");
    let close = faults("at = [100, 0, -300]", "at = [10, 0, -300]");
    assert!(close.contains("m apart"), "{close}");
    let unknown = faults("beaten = \"a\"", "beaten = \"nobody\"");
    assert!(unknown.contains("nobody"), "{unknown}");
    assert!(faults("\"f\"]", "\"x\"]").contains('x'));
}
