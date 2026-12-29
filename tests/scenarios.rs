//! Every scenario in scenarios/ can be played, and the ones that ship with the game
//! go the way they are meant to. Only what happens is tested here, never how hard
//! any of it is.
use glam::Vec3;
use nominal::{
    coop::{Action, Frame},
    parts::{Design, HULLS},
    quest,
    ship::Role,
    sim::{Mode, Sim},
    station::{Dock, Place},
};
fn tug() -> Design {
    let p = HULLS.iter().find(|p| p.0 == "SALVAGE TUG").expect("the tug");
    Design::from_text(p.1).unwrap()
}
fn start(id: &str, stage: Option<&str>) -> Sim {
    Sim::scenario(&tug(), 5, id, stage, false).unwrap()
}
/// Name of the stage that a scenario is at, if it still goes on.
fn stage<'a>(s: &'a Sim, id: &str) -> Option<&'a str> {
    let all = &s.story()?.tasks;
    let t = all.iter().find(|t| t.plan().id == id)?;
    Some(&t.step().id)
}
fn wait(s: &mut Sim, most: f32, what: &str, done: impl Fn(&Sim) -> bool) {
    for _ in 0..(most * 60.) as u32 {
        if done(s) {
            return;
        }
        s.step(Default::default());
    }
    let task = s.story().unwrap().tasks.iter().map(|t| &t.step().id);
    let task: Vec<_> = task.collect();
    panic!("{what} never happened, at {task:?}: {}", s.message);
}
fn ringing(s: &Sim) -> bool {
    s.call().is_some_and(|c| !c.open)
}
/// Pick up, and give the answer that begins with these words.
fn say(s: &mut Sim, text: &str) {
    if ringing(s) {
        s.answer_call(0);
    }
    let (_, all) = s.heard().expect("somebody on the radio");
    let n = all.iter().position(|a| a.0.starts_with(&text.to_uppercase()));
    let n = n.unwrap_or_else(|| panic!("no answer {text:?} in {all:?}"));
    s.answer_call(n);
}
fn sit(s: &mut Sim, role: Role) {
    let i = s.ship.pods.iter().position(|p| p.spec.role == role);
    let i = i.expect("a station");
    s.pos = s.ship.pods[i].mount.seat;
    s.station = i;
    s.mode = Mode::Console(role);
}
/// Through the ring to wherever it leads.
fn travel(s: &mut Sim) {
    s.job.as_mut().unwrap().dock = Dock::Away;
    sit(s, Role::Bridge);
    s.flight.pos = s.job.as_ref().unwrap().gate;
    s.flight.velocity = Vec3::ZERO;
    wait(s, 10., "a trip", |s| s.trip().is_some());
    wait(s, 90., "an arrival", |s| s.trip().is_none());
}
/// Nobody of the crew nearby gets up again.
fn beat(s: &mut Sim) {
    for f in s.foes.iter_mut().filter(|f| f.person.slot == 1) {
        f.person.crew.lost = true;
    }
}
#[test]
fn every_file_is_sound() {
    let all: Vec<String> = quest::faults()
        .iter()
        .map(|(id, f)| format!("{id}: {}", f.text))
        .collect();
    assert!(all.is_empty(), "{all:#?}");
    for id in quest::ships() {
        let why = quest::ship_fault(&id);
        assert!(why.is_none(), "{id}: {why:?}");
    }
}
#[test]
fn people_can_get_on_and_off_every_ship_with_a_crew() {
    for q in quest::quests() {
        for p in q.sites.iter().filter(|p| p.crew > 0) {
            let d = quest::ship(&p.ship).flatten().unwrap();
            assert!(!d.attached().contains(&false), "{}: loose parts", p.ship);
            let mut s = Sim::from_design(&d);
            s.step(Default::default());
            assert!(s.way_out_there(), "{}: no airlock", p.ship);
        }
    }
}
/// Both computers have to come to the same, whatever is going on.
#[test]
fn every_stage_can_be_played_and_goes_the_same_way_twice() {
    let all = quest::quests().iter();
    let all = all.flat_map(|q| q.stages.iter().map(|s| (q.id.as_str(), s.id.as_str())));
    let all: Vec<_> = all.collect();
    std::thread::scope(|t| {
        // Four at a time.
        for part in 0..4 {
            let all = &all;
            t.spawn(move || {
                for (id, stage) in all.iter().skip(part).step_by(4) {
                    let run = |mate: bool| {
                        let mut s = Sim::scenario(&tug(), 5, id, Some(stage), true).unwrap();
                        for t in 0..60 * 12 {
                            // Say yes to everything.
                            if t % 90 == 80 {
                                s.answer_call(0);
                            }
                            s.step_both([&Frame::default(), &Frame::default()]);
                            if mate {
                                // Whatever is on the other screen changes nothing.
                                s.swap_crew();
                                let _ = (s.heard(), s.chatting(), s.agenda(), s.goal());
                                let _ = (s.aimed_person(), s.task(), s.signs(), s.digest());
                                s.swap_crew();
                            }
                        }
                        s.digest()
                    };
                    assert_eq!(run(false), run(true), "{id} at {stage}");
                }
            });
        }
    });
}
#[test]
fn raiders_take_things_and_go_if_they_are_let_in() {
    let mut s = start("raiders", None);
    let had = s.items.len();
    wait(&mut s, 10., "a call", ringing);
    assert!(!s.fighting() && s.enemies() == 0);
    say(&mut s, "All right");
    assert_eq!(stage(&s, "raiders"), Some("robbed"));
    wait(&mut s, 240., "boarding", |s| {
        s.foes.iter().any(|f| f.person.slot == 0)
    });
    assert!(!s.fighting());
    wait(&mut s, 400., "the end", |s| stage(s, "raiders").is_none());
    assert!(s.items.len() < had, "they took nothing");
    assert!(!s.fighting());
    assert!(s.foes.iter().all(|f| f.person.slot != 0));
}
#[test]
fn raiders_attack_when_refused_or_kept_waiting() {
    let mut s = start("raiders", None);
    wait(&mut s, 10., "a call", ringing);
    say(&mut s, "Come and try it");
    assert!(s.fighting() && s.enemies() > 0);
    assert_eq!(stage(&s, "raiders"), Some("fight"));
    beat(&mut s);
    wait(&mut s, 10., "the end", |s| stage(s, "raiders").is_none());
    let mut s = start("raiders", None);
    wait(&mut s, 80., "a fight", |s| s.fighting());
}
#[test]
fn raiders_turn_on_a_crew_that_strikes_after_giving_in() {
    let mut s = start("raiders", None);
    wait(&mut s, 10., "a call", ringing);
    say(&mut s, "All right");
    wait(&mut s, 240., "boarding", |s| {
        s.foes.iter().any(|f| f.person.slot == 0)
    });
    assert!(!s.fighting());
    let who = s.foes.iter().find(|f| f.person.slot == 0).unwrap();
    let who = who.person.id;
    s.wound(who, nominal::body::Part::Torso, 0.2, true, "A TEST");
    s.step(Default::default());
    assert!(s.fighting() && s.enemies() > 0);
    assert_eq!(stage(&s, "raiders"), Some("fight"));
}
#[test]
fn the_false_mayday_brings_a_raider() {
    let mut s = start("fake_distress", None);
    wait(&mut s, 10., "a call", ringing);
    say(&mut s, "We hear you");
    say(&mut s, "Hold on");
    assert_eq!(stage(&s, "fake_distress"), Some("go"));
    travel(&mut s);
    assert!(s.at_site() && !s.fighting());
    wait(&mut s, 10., "a call", ringing);
    say(&mut s, "We will wait");
    wait(&mut s, 60., "the trap", |s| s.fighting());
    assert_eq!(s.other.as_ref().unwrap().name, "RAIDER");
    assert_eq!(stage(&s, "fake_distress"), Some("trap"));
}
#[test]
fn people_in_need_ride_along_and_pay_at_the_station() {
    let mut s = start("real_distress", Some("go"));
    let bank = |s: &Sim| s.job.as_ref().unwrap().bank;
    let before = bank(&s);
    wait(&mut s, 200., "a rescue", |s| {
        stage(s, "real_distress") == Some("home")
    });
    let guests = |s: &Sim| s.foes.iter().filter(|f| f.rides && f.person.slot == 0).count();
    assert_eq!(guests(&s), 2);
    travel(&mut s);
    assert!(s.job.as_ref().unwrap().place == Place::Station);
    assert_eq!(guests(&s), 2, "they were left behind");
    assert_eq!(bank(&s), before, "paid before docking");
    s.job.as_mut().unwrap().dock = Dock::Held;
    wait(&mut s, 5., "the end", |s| stage(s, "real_distress").is_none());
    assert!(bank(&s) > before && guests(&s) == 0);
}
#[test]
fn the_beacon_leads_to_a_base_that_has_to_be_cleared_by_hand() {
    let mut s = start("pirate_outpost", Some("storm"));
    assert!(s.fighting() && s.other.as_ref().unwrap().stone);
    wait(&mut s, 20., "a call", ringing);
    beat(&mut s);
    wait(&mut s, 10., "the end", |s| {
        stage(s, "pirate_outpost").is_none()
    });
}
#[test]
fn an_item_in_hand_begins_its_scenario() {
    let mut s = Sim::station(&tug(), 5, false);
    let kind = nominal::modules::item("PIRATE_BEACON").unwrap();
    s.items.push(nominal::items::Item::new(kind, s.pos));
    s.step(Default::default());
    assert_eq!(stage(&s, "pirate_outpost"), None);
    s.carry = Some(s.items.len() - 1);
    s.step(Default::default());
    assert_eq!(stage(&s, "pirate_outpost"), Some("go"));
    // It is a choice. The ring leads there only once it is chosen.
    assert!(s.goal().is_none());
    let uid = s.agenda()[0];
    s.track(uid);
    assert!(s.goal().is_some());
    s.drop_task(uid.unwrap());
    assert!(s.goal().is_none() && s.agenda().is_empty());
}
#[test]
fn people_at_the_station_talk() {
    let mut s = Sim::station(&tug(), 5, false);
    s.step(Default::default());
    let who = s.foes.iter().find(|f| f.friend).expect("somebody");
    let id = who.person.id;
    let at = who.person.pos;
    // In front of them, whichever side has room.
    let side = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
    let free = side.map(|d| at + d * 14.);
    s.mode = Mode::Suit;
    s.pos = *free.iter().find(|p| !s.hull.solid_at(**p, 5.)).unwrap();
    s.head = glam::Quat::from_rotation_arc(Vec3::NEG_Z, (at - s.pos).normalize());
    assert_eq!(s.aimed_person().map(|p| p.0), Some(id));
    s.act(Action::Interact);
    let (_, first, all) = s.chatting().expect("a talk");
    let more = all.iter().position(|a| a.0.contains('?')).unwrap();
    s.act(Action::Draw(more as u8 + 1));
    let (_, second, _) = s.chatting().expect("more of it");
    assert_ne!(first, second);
    s.act(Action::Interact);
    assert!(s.chatting().is_none());
    // Nobody comes to harm here.
    s.wound(id, nominal::body::Part::Torso, 1., true, "A TEST");
    assert!(s.foes.iter().all(|f| f.able()) && s.enemies() == 0);
}
/// Whatever the crew flies, people find the way into it.
#[test]
fn people_come_aboard_every_example_ship() {
    std::thread::scope(|t| {
        for (name, text) in HULLS.iter() {
            let d = Design::from_text(text).unwrap();
            let lock = |p: &nominal::parts::Part| p.module.id == "AIRLOCK";
            if !d.parts.iter().any(lock) || d.ready().is_err() {
                continue;
            }
            t.spawn(move || {
                let mut s = Sim::scenario(&d, 5, "real_distress", Some("go"), false).unwrap();
                wait(&mut s, 240., name, |s| {
                    stage(s, "real_distress") == Some("home")
                });
                let own = s.foes.iter().filter(|f| f.rides && f.person.slot == 0);
                assert_eq!(own.count(), 2, "{name}");
                println!("{name} OK");
            });
        }
    });
}
/// The number of a ship here, by the name of its site.
fn slot(s: &Sim, name: &str) -> Option<usize> {
    s.sent().find(|e| e.1.place().id == name).map(|e| e.0)
}
fn beat_ship(s: &mut Sim, name: &str) {
    let n = slot(s, name).expect("the ship");
    for f in s.foes.iter_mut().filter(|f| f.home == n) {
        f.person.crew.lost = true;
    }
}
#[test]
fn a_convoy_can_be_saved() {
    let mut s = start("convoy", Some("fight"));
    let bank = s.job.as_ref().unwrap().bank;
    assert_eq!(s.others().count(), 5);
    assert_eq!(s.fights().count(), 2);
    beat_ship(&mut s, "wolf");
    wait(&mut s, 10., "the last raider", |s| stage(s, "convoy") == Some("last"));
    assert!(slot(&s, "late").is_some());
    beat_ship(&mut s, "jackal");
    beat_ship(&mut s, "late");
    wait(&mut s, 20., "peace", |s| stage(s, "convoy") == Some("over"));
    assert!(s.job.as_ref().unwrap().bank > bank);
    wait(&mut s, 90., "the way home", |s| slot(s, "lead").is_none());
    wait(&mut s, 90., "the end", |s| stage(s, "convoy").is_none());
}
#[test]
fn a_convoy_can_be_lost() {
    let mut s = start("convoy", Some("fight"));
    beat_ship(&mut s, "lead");
    wait(&mut s, 10., "a loss", |s| s.message.contains("IS LOST"));
    assert_eq!(stage(&s, "convoy"), Some("fight"));
    beat_ship(&mut s, "second");
    wait(&mut s, 10., "the end", |s| stage(s, "convoy").is_none());
}
#[test]
fn scavengers_can_be_paid_fooled_or_fought() {
    for (answer, left, end) in [("What if", 0, "ours"), ("Its fuel", 1, "ours"), ("It belongs", 3, "fight")] {
        let mut s = start("scavengers", None);
        wait(&mut s, 20., "a call", ringing);
        say(&mut s, answer);
        s.step(Default::default());
        assert_eq!(stage(&s, "scavengers"), Some(end), "{answer}");
        let flock = |s: &Sim| s.sent().filter(|e| e.1.place().team == "flock").count();
        let fight = end == "fight";
        assert_eq!(s.fights().count(), if fight { 3 } else { 0 });
        wait(&mut s, 60., "a way out", |s| flock(s) == left);
        // Nobody takes the wreck along.
        assert!(slot(&s, "wreck").is_some());
        if fight {
            for n in ["queen", "magpie", "crow"] {
                beat_ship(&mut s, n);
            }
            wait(&mut s, 20., "the end", |s| stage(s, "scavengers").is_none());
        }
    }
}
