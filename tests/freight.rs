//! Deliveries: containers from a depot to an outpost.
mod common;
use common::supplied;
use glam::Vec3;
use nominal::{
    parts::{Design, HULLS},
    sim::Sim,
    station::Place,
};
fn design(name: &str) -> Design {
    let p = HULLS.iter().find(|p| p.0 == name).expect("example");
    Design::from_text(p.1).unwrap()
}
fn place(s: &Sim) -> Place {
    s.job.as_ref().unwrap().place
}
fn bank(s: &Sim) -> f32 {
    s.job.as_ref().unwrap().bank
}
fn run(s: &mut Sim, seconds: f32) {
    for _ in 0..(seconds * 60.) as u32 {
        s.step(Default::default());
    }
}
/// Put containers in the bay, still, for the magnets to take.
fn load(s: &mut Sim, count: usize) {
    let (lo, hi) = s
        .ship
        .pods
        .iter()
        .find(|p| p.spec.name == "CARGO BAY")
        .and_then(|p| p.hold)
        .expect("a bay");
    for (k, id) in s
        .haul()
        .unwrap()
        .crates
        .clone()
        .into_iter()
        .take(count)
        .enumerate()
    {
        let i = s.debris.find(id).unwrap();
        let k = k as i32;
        let at =
            lo.as_vec3() + Vec3::new(28. + 56. * (k % 3) as f32, 24., 40. + 60. * (k / 3) as f32);
        assert!(at.cmple(hi.as_vec3()).all());
        let (f, b) = (&s.flight, &mut s.debris.bodies[i]);
        b.rest = None;
        b.pos = f.pos + f.attitude * ((at - f.pivot) * 0.05);
        b.rotation = f.attitude;
        b.velocity = f.velocity;
        b.spin = Vec3::ZERO;
    }
    run(s, 3.);
}
/// Into the ring with the pilot at the helm, and wait for the other end.
fn travel(s: &mut Sim) {
    let from = s.job.as_ref().unwrap().number;
    let p = s
        .ship
        .pods
        .iter()
        .find(|p| p.spec.role == nominal::ship::Role::Bridge);
    s.pos = p.unwrap().mount.spawn.unwrap();
    s.mode = nominal::sim::Mode::Console(nominal::ship::Role::Bridge);
    s.flight.pos = s.job.as_ref().unwrap().gate;
    s.flight.velocity = Vec3::ZERO;
    for _ in 0..60 * 60 {
        s.step(Default::default());
        let j = s.job.as_ref().unwrap();
        if s.trip().is_none() && (j.number != from || j.place == Place::Station) {
            return;
        }
    }
    panic!("still here: {:?}", s.departure());
}
#[test]
fn containers_go_from_the_depot_to_the_outpost_and_pay_there() {
    let mut s = supplied(Sim::deliver(&design("FREIGHTER"), 7, 0, false));
    let all = s.haul().unwrap().crates.len();
    assert!(all > 2 && s.stowed() == 0 && s.at_depot());
    // They wait on the racks, and the place stays put.
    run(&mut s, 2.);
    assert!(s
        .debris
        .bodies
        .iter()
        .all(|b| b.rest.is_some_and(|r| r.0 == 1)));
    load(&mut s, 2);
    assert_eq!(s.stowed(), 2);
    assert_eq!(s.takings().1, 0., "freight is not scrap");
    assert!(s.onward());
    let before = bank(&s);
    travel(&mut s);
    let h = s.haul().unwrap();
    assert!(place(&s) == Place::Wreck && h.unloading && h.crates.len() == 2);
    assert_eq!(bank(&s), before);
    // Onto the first rack, and let go.
    let (id, pay) = (h.crates[0], h.pay);
    let o = s.other.as_ref().unwrap();
    let (at, spin) = {
        let p = o.ship.pods.iter().find(|p| p.hold.is_some()).unwrap();
        let (lo, hi) = p.hold.unwrap();
        let c = (lo + hi + 1).as_vec3() * 0.5 + p.normal.as_vec3() * 2.;
        let turn = glam::Quat::from_rotation_arc(Vec3::Y, p.normal.as_vec3());
        (
            o.flight.pos + o.flight.attitude * ((c - o.flight.pivot) * 0.05),
            o.flight.attitude * turn,
        )
    };
    let i = s.debris.find(id).unwrap();
    let b = &mut s.debris.bodies[i];
    (b.rest, b.pos, b.rotation) = (None, at, spin);
    b.velocity = Vec3::ZERO;
    run(&mut s, 3.);
    assert_eq!(s.haul().unwrap().paid, [id]);
    assert!((bank(&s) - before - pay).abs() < pay * 0.02);
    // Only once, and never for the one still aboard.
    let now = bank(&s);
    run(&mut s, 2.);
    assert_eq!(bank(&s), now);
    travel(&mut s);
    assert!(place(&s) == Place::Station && s.haul().is_none());
    assert!(s
        .debris
        .bodies
        .iter()
        .all(|b| b.owner != nominal::freight::FREIGHT));
    assert_eq!(bank(&s), now);
}
#[test]
fn an_empty_ship_goes_straight_home() {
    let mut s = supplied(Sim::deliver(&design("FREIGHTER"), 7, 1, false));
    assert!(!s.onward());
    travel(&mut s);
    assert!(place(&s) == Place::Station);
}
/// The arm lifts a container off its rack and carries it into the bay.
#[test]
fn the_arm_can_take_a_container() {
    use nominal::arm::Held;
    let mut s = supplied(Sim::deliver(&design("FREIGHTER"), 7, 0, false));
    let id = s.haul().unwrap().crates[0];
    let p = s
        .ship
        .pods
        .iter()
        .find(|p| p.spec.role == nominal::ship::Role::Arm)
        .unwrap();
    s.pos = p.center;
    s.mode = nominal::sim::Mode::Console(nominal::ship::Role::Arm);
    run(&mut s, 0.1);
    // Bring the ship to where the gripper faces it.
    let b = &s.debris.bodies[s.debris.find(id).unwrap()];
    let (f, a) = (&s.flight, s.arm.as_ref().unwrap());
    let grip = a.at + a.turn * Vec3::NEG_Z * 45.;
    let from = f.attitude * ((grip - f.pivot) * 0.05);
    s.flight.pos = b.pos - from;
    s.flight.velocity = Vec3::ZERO;
    s.click();
    assert_eq!(
        s.arm.as_ref().unwrap().hold.map(|h| h.what),
        Some(Held::Piece(id)),
        "{}",
        s.message
    );
    assert!(s.debris.bodies[s.debris.find(id).unwrap()].rest.is_none());
    assert_eq!(s.stowed(), 1);
}
