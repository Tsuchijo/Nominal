//! Taking wrecks apart: loose pieces, the holds that keep them, the robot arm,
//! and what it all pays.
use crate::common;
use common::supplied;
use nominal::{
    flight::Input,
    parts::{Design, HULLS},
    ship::Role,
    sim::{Mode, Sim, DT},
};
fn tug() -> Design {
    let p = HULLS.iter().find(|p| p.0 == "SALVAGE TUG").expect("a tug");
    Design::from_text(p.1).unwrap()
}
fn job() -> Sim {
    supplied(Sim::salvage(&tug(), 7, 1, false))
}
fn rest(s: &mut Sim, seconds: f32) {
    for _ in 0..(seconds / DT) as usize {
        s.step(Input::default());
    }
}
fn sit(s: &mut Sim, role: Role) -> usize {
    let mut pods = s.ship.pods.iter();
    let i = pods.position(|p| p.spec.role == role).unwrap();
    s.pos = s.ship.pods[i].mount.seat;
    s.station = i;
    s.mode = Mode::Console(role);
    i
}
/// Down to the last bit, a wreck can be brought in whole.
#[test]
fn the_last_of_a_wreck_comes_loose() {
    let mut s = job();
    let o = s.other.as_mut().unwrap();
    o.hull.rect([0, 0, 0], [447, 447, 340], 0);
    o.hull.rect([0, 0, 380], [447, 447, 511], 0);
    s.visit(|s| s.fracture());
    // Somebody was aboard.
    s.board();
    assert!(!s.mine);
    s.step(Input::default());
    assert!(s.other.is_none() && s.mine, "{}", s.message);
    assert_eq!(s.wreck_left(), 0.);
    assert!(s.debris.bodies.iter().any(|b| b.owner == 1));
    // The way on does not need it.
    crate::common::lead(&mut s, nominal::journey::Kind::Station);
    sit(&mut s, Role::Bridge);
    s.flight.pos = s.job.as_ref().unwrap().gate;
    rest(&mut s, 30.);
    assert!(s.at_station() && s.other.is_some(), "{}", s.message);
}
