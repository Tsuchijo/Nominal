//! Every scenario in scenarios/ can be played, and the ones that ship with the game
//! go the way they are meant to. Only what happens is tested here, never how hard
//! any of it is.
use nominal::{
    coop::Frame,
    parts::{Design, HULLS},
    quest,
    sim::Sim,
};
fn tug() -> Design {
    let p = HULLS.iter().find(|p| p.0 == "SALVAGE TUG").expect("the tug");
    Design::from_text(p.1).unwrap()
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
