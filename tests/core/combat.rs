//! Boarding, wounds, fire, wrecks and the crews that fight back. These check how
//! things work, not how strong they are.
use nominal::{
    journey::End,
    flight::Input,
    parts::{Design, HULLS},
    ship::Role,
    sim::{Mode, Sim},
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
fn a_lost_ship_ends_the_run() {
    let mut s = calm();
    for p in &mut s.ship.pods {
        p.wrecked |= p.spec.role == Role::Bridge;
    }
    let over = |s: &Sim| s.run().unwrap().over == Some(End::Sunk);
    assert!(until(&mut s, Input::default(), 30, over));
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
/// Or nobody could fly on after the pilot died.
#[test]
fn a_dead_pilot_leaves_the_helm() {
    let mut s = hunt(true);
    s.truce = 1e9;
    let sit = |s: &mut Sim| {
        let (at, _) = s.ship.pods.iter().enumerate().find(|p| p.1.spec.role == Role::Bridge).unwrap();
        let m = s.ship.pods[at].mount;
        // Looking at the console from right behind the seat.
        (s.pos, s.head) = (m.seat, m.facing);
        s.use_station();
        s.mode
    };
    assert_eq!(sit(&mut s), Mode::Console(Role::Bridge));
    s.crew.lost = true;
    step(&mut s, 2);
    assert_eq!(s.mode, Mode::Suit);
    s.swap_crew();
    assert_eq!(sit(&mut s), Mode::Console(Role::Bridge), "{}", s.message);
}
