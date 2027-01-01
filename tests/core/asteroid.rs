//! Asteroids, taken apart and sold like scrap.
use crate::common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    asteroid::{self, value, Metals, ORES},
    flight::Input,
    parts::{Design, HULLS},
    press::cube,
    salvage::Worth,
    ship::Role,
    sim::{Mode, Sim},
    station::{Dock, Place},
};
const PAY: f32 = ORES[asteroid::METAL].pay;
/// So many tonnes of one metal.
fn only(k: usize, t: f32) -> Worth {
    let mut metals = Metals::default();
    metals[k] = t;
    Worth {
        tonnes: t,
        metals,
        ..Default::default()
    }
}
fn ship(name: &str, extra: &str) -> Design {
    let p = HULLS.iter().find(|p| p.0 == name).expect("example");
    Design::from_text(&format!("{}{extra}", p.1)).unwrap()
}
fn rest(s: &mut Sim, seconds: f32) {
    for _ in 0..(seconds * 60.) as usize {
        s.step(Input::default());
    }
}
/// Cut the asteroid in two and give the smaller part.
fn half(s: &mut Sim) -> usize {
    let o = s.other.as_mut().unwrap();
    let z = o.flight.pivot.z as i32 + 14;
    o.hull.rect([0, 0, z], [447, 447, z + 2], 0);
    s.visit(|s| s.fracture());
    s.step(Input::default());
    let all = 0..s.debris.bodies.len();
    all.max_by_key(|i| s.debris.bodies[*i].cells).expect("half")
}
/// Out to the rock, home with the metal and over to the buyer.
#[test]
fn a_rock_leads_to_metal_and_back() {
    // Some asteroids are only rock. Begin where the first one is not.
    let pays = |s: &Sim| {
        let first = s.run().unwrap().stops.iter().find(|t| t.kind == nominal::journey::Kind::Rock);
        first.and_then(|t| t.offer).is_some_and(|o| o.metals[asteroid::METAL] > 0.)
    };
    let all = (5..).map(|seed| Sim::station(&ship("SALVAGE TUG", ""), seed, false));
    let mut s = supplied(all.into_iter().find(pays).unwrap());
    let place = |s: &Sim| s.job.as_ref().unwrap().place;
    let travel = |s: &mut Sim| {
        let from = place(s);
        let gate = s.job.as_ref().unwrap().gate;
        s.flight.pos = gate + Vec3::X;
        s.flight.velocity = Vec3::ZERO;
        s.job.as_mut().unwrap().dock = Dock::Away;
        for _ in 0..60 * 60 {
            s.step(Input::default());
            if place(s) != from && s.trip().is_none() {
                return;
            }
        }
        panic!("{}", s.message);
    };
    common::lead(&mut s, nominal::journey::Kind::Rock);
    let run = s.run().unwrap();
    let deal = run.stops[run.dest.unwrap()].offer.unwrap();
    s.board();
    let deck = s.ship.pods.iter().position(|p| p.spec.role == Role::Bridge);
    s.station = deck.unwrap();
    s.pos = s.ship.pods[s.station].mount.seat;
    s.mode = Mode::Console(Role::Bridge);
    travel(&mut s);
    assert!(place(&s) == Place::Wreck && s.mining_here());
    let j = s.job.as_ref().unwrap();
    assert_eq!(j.name, deal.name);
    // Half of it goes home, on the magnets of the hangar.
    let i = half(&mut s);
    let hold = s.ship.pods.iter().find_map(|p| p.hold).unwrap();
    let middle = (hold.0 + hold.1).as_vec3() * 0.5;
    s.debris.bodies[i].rest = Some((0, middle, Quat::IDENTITY));
    let (id, price) = (s.debris.bodies[i].id, s.takings().1);
    assert!(price > 0. && s.metal_aboard() > 0.);
    let before = s.job.as_ref().unwrap().bank;
    common::lead(&mut s, nominal::journey::Kind::Station);
    travel(&mut s);
    assert!(place(&s) == Place::Station && !s.mining_here());
    // Looked at again, it is still a piece of that rock.
    let i = s.debris.find(id).expect("aboard");
    s.debris.bodies[i].worth = None;
    rest(&mut s, 0.1);
    assert!((s.takings().1 - price).abs() < 1.);
    s.board();
    s.mode = Mode::Suit;
    let bay = s.ship.pods.iter().find(|p| p.kind == nominal::station::BUYER);
    (s.pos, s.crew.suited) = (bay.unwrap().center, true);
    let hold = bay.and_then(|p| p.hold).unwrap();
    let i = s.debris.find(id).unwrap();
    s.debris.bodies[i].rest = Some((1, (hold.0 + hold.1).as_vec3() * 0.5, Quat::IDENTITY));
    // And a cube of it, from the pens.
    let w = only(asteroid::METAL, 0.25);
    s.place_item(0, 0, cube(w, Vec3::ZERO).unwrap());
    rest(&mut s, 0.1);
    s.sell();
    let j = s.job.as_ref().unwrap();
    let r = j.report.as_ref().expect("a sale");
    assert!((j.bank - before - price - 0.25 * PAY).abs() < 1., "{}", j.bank);
    assert!(r.scrap.abs() < 1. && value(&r.metals) > 0.);
}
