//! Boarding, wounds, fire, wrecks and the crews that fight back. These check how
//! things work, not how strong they are.
use nominal::{
    flight::Input,
    parts::{Design, HULLS},
    ship::Role,
    sim::Sim,
};
use crate::common;
use common::supplied;
fn design(name: &str) -> Design {
    let text = HULLS.iter().find(|p| p.0 == name).unwrap().1;
    Design::from_text(text).unwrap()
}
fn hunt(two: bool) -> Sim {
    supplied(Sim::hunt(&design("GUNSHIP"), 7, 0, two))
}
/// The same with a hostile crew that keeps its peace.
fn calm() -> Sim {
    let mut s = hunt(false);
    s.truce = 1e9;
    s
}
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default());
    }
}
fn until(s: &mut Sim, i: Input, seconds: usize, done: impl Fn(&Sim) -> bool) -> bool {
    (0..seconds * 60).any(|_| {
        s.step(i);
        done(s)
    })
}
#[test]
fn a_beaten_crew_leaves_a_wreck() {
    let mut s = calm();
    step(&mut s, 5);
    let bank = s.job.as_ref().unwrap().bank;
    assert!(s.fighting() && s.enemies() == s.foes.len() && s.enemies() > 0);
    // Stunned is not beaten.
    for f in &mut s.foes {
        f.person.crew.health.dark = true;
        f.person.crew.health.daze = 1.1;
    }
    step(&mut s, 5);
    assert!(s.fighting());
    assert!(!until(&mut s, Input::default(), 10, |s| !s.fighting()));
    for f in &mut s.foes {
        f.person.crew.lost = true;
    }
    assert!(until(&mut s, Input::default(), 10, |s| !s.fighting()));
    assert!(s.other.as_ref().unwrap().derelict);
    assert!(s.job.as_ref().unwrap().bank > bank);
}
#[test]
fn a_lost_ship_is_towed_home() {
    let mut s = calm();
    for p in &mut s.ship.pods {
        p.wrecked |= p.spec.role == Role::Bridge;
    }
    assert!(until(&mut s, Input::default(), 30, |s| s.at_station()));
    assert!(s.enemies() == 0 && !s.fighting());
    assert!(!s.crew.lost);
    step(&mut s, 60);
    let o = s.other.as_ref().unwrap();
    let own = if s.mine { &s.ship } else { &o.ship };
    assert!(own.pods.iter().all(|p| !p.wrecked), "a new one");
}
/// Both computers have to see the same fight.
#[test]
fn a_fight_is_the_same_on_both_computers() {
    let run = || {
        let mut s = hunt(true);
        s.truce = 0.;
        (0..60 * 40)
            .map(|k| {
                let turn = if k % 90 < 45 { 0.01 } else { -0.01 };
                let i = Input {
                    turn: [turn, 0.],
                    trigger: k % 50 < 25,
                    ..Default::default()
                };
                s.step(i);
                if k % 60 == 0 {
                    s.digest()
                } else {
                    0
                }
            })
            .collect::<Vec<_>>()
    };
    let other = std::thread::spawn(run);
    assert_eq!(run(), other.join().unwrap());
}
