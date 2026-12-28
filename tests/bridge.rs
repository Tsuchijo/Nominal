//! The airbridge between the station and the ship in the berth.
use glam::{IVec3, Vec3};
use nominal::{
    flight::Input,
    parts::{Basis, Design, PRESETS, TURNS},
    ship::Role,
    sim::{Mode, Sim},
    station::Dock,
};
mod common;
use common::supplied;
const TUG: &str = "SALVAGE TUG";
fn port(text: &str, two: bool) -> Sim {
    supplied(Sim::station(&Design::from_text(text).unwrap(), 5, two))
}
fn preset(name: &str) -> &'static str {
    PRESETS.iter().find(|p| p.0 == name).unwrap().1
}
fn ready(s: &Sim) -> bool {
    s.job.as_ref().unwrap().bridge.ready()
}
fn reach(s: &Sim) -> f32 {
    s.job.as_ref().unwrap().bridge.reach()
}
fn dock(s: &Sim) -> Dock {
    s.job.as_ref().unwrap().dock
}
fn until(s: &mut Sim, i: Input, seconds: usize, done: impl Fn(&Sim) -> bool) -> bool {
    (0..seconds * 60).any(|_| {
        s.step(i);
        done(s)
    })
}
const IDLE: Input = Input {
    axes: Vec3::ZERO,
    roll: 0.,
    turn: [0.; 2],
    brake: false,
    fast: false,
    look: false,
    trigger: false,
};
/// Put whoever is in front in the station's airlock, looking at the ship.
fn in_airlock(s: &mut Sim) {
    let mut pods = s.ship.pods.iter();
    s.pos = pods.find(|p| p.spec.name == "AIRLOCK").unwrap().center + 0.5;
    s.velocity = Vec3::ZERO;
    s.head = nominal::camera::level(Vec3::X);
}
/// Float ahead without a suit until aboard the ship. The least pressure on the way,
/// or None if they do not get there.
fn cross(s: &mut Sim) -> Option<f32> {
    in_airlock(s);
    let ahead = Input {
        axes: Vec3::NEG_Z,
        ..IDLE
    };
    let mut least = f32::INFINITY;
    let mut between = false;
    for _ in 0..60 * 40 {
        s.step(ahead);
        least = least.min(s.pressure().unwrap());
        between |= s.on_bridge();
        if s.slot == 0 && s.bay().is_some() {
            return between.then_some(least);
        }
    }
    None
}
#[test]
fn every_airlock_can_be_reached_without_a_suit() {
    let mut all: Vec<(String, String)> = PRESETS
        .iter()
        .map(|p| (p.0.to_owned(), p.1.to_owned()))
        .collect();
    // An airlock on every side, the roof and the belly included, turned any way that
    // the yard allows.
    let mut sides = std::collections::BTreeSet::new();
    for rot in 0..TURNS {
        let out = Basis::of(rot).apply(IVec3::NEG_Z);
        let at = IVec3::Z * if out.z < 0 { 0 } else { 3 } + out;
        let lock = format!("AIRLOCK {} {} {} {rot}", at.x, at.y, at.z);
        let text = format!("COMMAND_DECK 0 0 0 0\nHUB 0 0 3 0\n{lock}");
        if Design::from_text(&text).is_some() {
            sides.insert(out.to_array());
            all.push((lock, text));
        }
    }
    assert_eq!(sides.len(), 6);
    std::thread::scope(|t| {
        for (name, text) in &all {
            t.spawn(move || {
                let Some(design) = Design::from_text(text) else {
                    panic!("{name} is no design");
                };
                let own = Sim::from_design(&design);
                let has = own.ship.pods.iter().any(|p| {
                    ["AIRLOCK", "LOADING BAY"].contains(&p.spec.name) && p.bounds.is_none()
                });
                let mut s = port(text, false);
                if !has {
                    until(&mut s, IDLE, 10, |_| false);
                    assert!(!ready(&s) && reach(&s) == 0., "{name}");
                    return;
                }
                assert!(until(&mut s, IDLE, 15, ready), "{name}: {}", s.message);
                until(&mut s, IDLE, 2, |_| false);
                let least = cross(&mut s);
                assert!(
                    least.is_some_and(|p| p > 0.15),
                    "{name}: {least:?} {}",
                    s.pos
                );
                assert!(!s.crew.suited && s.crew.health.whole(), "{name}");
            });
        }
    });
}
#[test]
fn its_walls_keep_people_in() {
    let mut s = port(preset(TUG), false);
    assert!(until(&mut s, IDLE, 15, ready));
    in_airlock(&mut s);
    let ahead = Input {
        axes: Vec3::NEG_Z,
        ..IDLE
    };
    assert!(until(&mut s, ahead, 20, |s| s.on_bridge()));
    for way in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y] {
        let push = Input { axes: way, ..IDLE };
        until(&mut s, push, 4, |_| false);
        assert!(s.on_bridge() || s.bay().is_some(), "{way} {}", s.pos);
        assert!(s.breathable());
    }
    // And nobody can trade the ship away under them.
    assert!(s.berthed().is_err());
}
fn helm(s: &mut Sim) {
    if s.slot != 0 {
        s.board();
    }
    let mut pods = s.ship.pods.iter();
    let i = pods.position(|p| p.spec.role == Role::Bridge).unwrap();
    s.pos = s.ship.pods[i].mount.seat;
    s.station = i;
    s.mode = Mode::Console(Role::Bridge);
}
const PUSH: Input = Input {
    axes: Vec3::NEG_Z,
    ..IDLE
};
/// The hatches shut and the bridge goes in before the clamps let go, and no air
/// gets lost on either side.
#[test]
fn it_gets_out_of_the_way() {
    let mut s = port(preset(TUG), false);
    assert!(until(&mut s, IDLE, 15, ready));
    helm(&mut s);
    s.step(PUSH);
    assert_eq!(dock(&s), Dock::Held, "not yet");
    assert!(until(&mut s, IDLE, 15, |s| dock(s) != Dock::Held));
    assert_eq!(reach(&s), 0.);
    for h in s.hatches.iter().chain(&s.other.as_ref().unwrap().hatches) {
        assert!(!h.outer || h.closing);
    }
    let mut pods = s.ship.pods.iter();
    let lock = pods.find(|p| p.spec.name == "AIRLOCK").unwrap().center + 0.5;
    until(&mut s, PUSH, 3, |_| false);
    s.mode = Mode::Suit;
    s.pos = lock;
    assert!(s.breathable());
    // It comes back once the ship does.
    s.flight.velocity = Vec3::ZERO;
    s.flight.omega = Vec3::ZERO;
    assert!(until(&mut s, IDLE, 60, |s| dock(s) == Dock::Held));
    assert!(until(&mut s, IDLE, 15, ready));
}
#[test]
fn it_waits_for_whoever_is_inside() {
    let mut s = port(preset(TUG), true);
    assert!(until(&mut s, IDLE, 15, ready));
    helm(&mut s);
    s.swap_crew();
    in_airlock(&mut s);
    s.pos += Vec3::X * 58.;
    assert!(s.on_bridge(), "{}", s.pos);
    s.swap_crew();
    until(&mut s, PUSH, 6, |_| false);
    assert_eq!(dock(&s), Dock::Held);
    s.swap_crew();
    assert!(s.on_bridge() && s.breathable() && !s.crew.lost);
    in_airlock(&mut s);
    s.pos -= Vec3::X * 64.;
    s.swap_crew();
    assert!(until(&mut s, PUSH, 15, |s| dock(s) != Dock::Held));
}
/// Tear the airlock off, or most of its frame.
#[test]
fn a_ruined_airlock_is_left_alone() {
    for part in [false, true] {
        let mut s = port(preset(TUG), false);
        let hurt = |s: &mut Sim| {
            let mut pods = s.ship.pods.iter();
            let c = pods.find(|p| p.spec.name == "AIRLOCK").unwrap().center;
            let h = s
                .hatches
                .iter()
                .find(|h| h.outer && h.center.as_vec3().distance(c) < 40.);
            let at = h.unwrap().center.as_vec3();
            let (a, b) = if part {
                (at - Vec3::new(8., 30., 30.), at + Vec3::new(8., 0., 30.))
            } else {
                (c - 32., c + 31.)
            };
            let [a, b] = [a, b].map(|p| p.floor().as_ivec3().to_array());
            s.hull.rect(a, b, 0);
            s.fracture();
        };
        s.visit(hurt);
        until(&mut s, IDLE, 10, |_| false);
        assert!(!ready(&s) && reach(&s) == 0., "{part}");
        in_airlock(&mut s);
        assert!(s.breathable(), "the station keeps its air");
        // Nor does that keep the ship in the berth.
        helm(&mut s);
        assert!(until(&mut s, PUSH, 5, |s| dock(s) != Dock::Held));
    }
}
/// With one airlock gone the ship turns the other one to the station.
#[test]
fn another_airlock_will_do() {
    let text = "COMMAND_DECK 0 0 0 0\nHUB 0 0 3 0\nAIRLOCK -1 0 3 1\nAIRLOCK 0 0 4 2";
    let mut s = port(text, false);
    let first = s.job.as_ref().unwrap().berth;
    s.visit(|s| {
        let c = s.ship.pods[2].center;
        let [a, b] = [c - 32., c + 31.].map(|p| p.floor().as_ivec3().to_array());
        s.hull.rect(a, b, 0);
        s.fracture();
    });
    s.find_berth();
    assert_ne!(s.job.as_ref().unwrap().berth, first);
    assert!(until(&mut s, IDLE, 15, ready), "{}", s.message);
}
#[test]
fn a_new_ship_gets_one_too() {
    let mut s = port(preset(TUG), false);
    assert!(until(&mut s, IDLE, 15, ready));
    let next = Design::from_text(preset("GUNSHIP")).unwrap();
    assert_eq!(s.refit(&next), Ok(()));
    assert!(!ready(&s));
    s.step(IDLE);
    in_airlock(&mut s);
    until(&mut s, IDLE, 1, |s| {
        assert!(s.breathable());
        false
    });
    assert!(until(&mut s, IDLE, 15, ready));
    assert!(cross(&mut s).is_some_and(|p| p > 0.15));
}
#[test]
fn both_computers_see_the_same_bridge() {
    let run = || {
        let mut s = port(preset(TUG), true);
        (0..60 * 12)
            .map(|k| {
                let mut i = PUSH;
                i.turn = [(k % 7) as f32 * 0.001, 0.];
                s.step(i);
                s.digest()
            })
            .collect::<Vec<_>>()
    };
    let other = std::thread::spawn(run);
    assert_eq!(run(), other.join().unwrap());
}
