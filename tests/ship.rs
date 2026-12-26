use glam::{IVec3, Quat, Vec3};
use nominal::{
    flight::{Flight, Input},
    ship::{Device, Role},
    sim::{Mode, Sim, DT},
};
fn step(s: &mut Sim, n: usize, axes: Vec3) {
    for _ in 0..n {
        s.step(Input {
            axes,
            ..Default::default()
        })
    }
}
#[test]
fn walk_route() {
    let mut s = Sim::default();
    assert_eq!(s.bay(), Some(0));
    assert_eq!(s.focus(), None);
    step(&mut s, 76, Vec3::Z);
    step(&mut s, 50, Vec3::ZERO);
    assert_eq!(s.bay(), Some(1));
    s.head = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    s.use_station();
    assert_eq!(s.mode, Mode::Console(Role::Distribution));
    s.toggle(4);
    assert!(!s.ship.live(Device::Propulsion));
    s.toggle(4);
    s.use_station();
    s.head = Quat::IDENTITY;
    step(&mut s, 140, Vec3::Z);
    step(&mut s, 50, Vec3::ZERO);
    assert_eq!(s.bay(), Some(2));
    s.head = Quat::from_rotation_y(std::f32::consts::PI);
    s.use_station();
    assert_eq!(s.mode, Mode::Console(Role::Engine));
}
#[test]
fn window_is_solid_until_cut() {
    let mut s = Sim::default();
    step(&mut s, 120, Vec3::NEG_Z);
    assert!(s.pos.z >= 30. && s.pos.z < 31.);
    s.edit();
    step(&mut s, 45, Vec3::NEG_Z);
    assert!(s.pos.z < 10.);
}
#[test]
fn hatch_blocks_and_retains_damage() {
    let mut s = Sim::default();
    s.hatch();
    step(&mut s, 45, Vec3::ZERO);
    assert_eq!(s.hatches[0].travel, 39);
    step(&mut s, 16, Vec3::Z);
    assert!(s.pos.z < 97.);
    s.head = Quat::from_rotation_y(std::f32::consts::PI);
    s.edit();
    // Jets take a moment to reverse, and the hatch will not close on anyone.
    step(&mut s, 24, Vec3::Z);
    step(&mut s, 30, Vec3::ZERO);
    s.hatch();
    step(&mut s, 45, Vec3::ZERO);
    s.hatch();
    step(&mut s, 45, Vec3::ZERO);
    assert_eq!(s.hatches[0].travel, 39);
    assert_eq!(s.hull.get(IVec3::new(96, 64, 102)), 0);
    step(&mut s, 45, Vec3::NEG_Z);
    assert!(s.pos.z > 110.);
}
/// Hold down the foam sprayer.
fn spray(s: &mut Sim, n: usize) {
    s.tool = nominal::sim::Tool::Foam;
    for _ in 0..n {
        s.step(Input {
            trigger: true,
            ..Default::default()
        })
    }
    step(s, 60, Vec3::ZERO);
}
#[test]
fn foam_does_not_rewire_trunk() {
    let mut s = Sim::default();
    s.pos = Vec3::new(96., 60., 218.);
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (Vec3::new(67., 49., 218.) - s.pos).normalize());
    s.edit();
    assert!(!s.ship.pod(Role::Engine).connected);
    assert!(s.ship.pod(Role::Bridge).connected);
    assert!(s.ship.live(Device::Propulsion));
    step(&mut s, 990, Vec3::ZERO);
    assert!(!s.ship.live(Device::Propulsion));
    // Foam needs an edge to stick to, so aim beside the middle of the cut.
    look(&mut s, Vec3::new(67., 49., 227.));
    spray(&mut s, 60);
    assert!(!s.ship.pod(Role::Engine).connected);
    assert!(!s.ship.live(Device::Propulsion));
    assert!(s.hull.cells.contains(&14));
}
#[test]
fn pack_loss_is_local() {
    let mut s = Sim::default();
    let pod = s.ship.pod(Role::Engine).spec;
    s.hull.set(pod.battery(), 0);
    s.hull.rect([66, 48, 217], [68, 50, 218], 0);
    s.ship.inspect(&s.hull);
    s.ship.solve(DT);
    assert!(!s.ship.live(Device::Light(pod.id)));
    assert!(!s.ship.live(Device::Propulsion));
    assert!(s.ship.live(Device::Guidance));
}
#[test]
fn overload_and_recovery() {
    let mut s = Sim::default();
    s.mode = Mode::Console(Role::Distribution);
    s.toggle(5);
    assert_eq!(s.ship.load, 13.);
    step(&mut s, 5200, Vec3::ZERO);
    assert!(s.ship.tripped);
    s.toggle(5);
    s.toggle(0);
    s.ship.reset();
    step(&mut s, 100, Vec3::ZERO);
    assert!(s.ship.live(Device::Propulsion));
    assert!(s.ship.pod(Role::Bridge).charge > 0.);
}
#[test]
fn board_fly_coast() {
    let mut s = Sim::default();
    step(&mut s, 30, Vec3::NEG_Z);
    s.head = Quat::from_rotation_x(-0.37);
    s.use_station();
    assert_eq!(s.mode, Mode::Console(Role::Bridge));
    step(&mut s, 300, Vec3::NEG_Z);
    assert!(s.flight.velocity.z < -17.);
    s.use_station();
    step(&mut s, 180, Vec3::ZERO);
    assert!(s.flight.pos.z < -90.);
}
#[test]
fn hatch_reverses_when_blocked() {
    let mut s = Sim::default();
    s.pos.z = 101.;
    s.hatch();
    step(&mut s, 20, Vec3::ZERO);
    assert!(!s.hatches[0].closing);
    assert_eq!(s.hatches[0].travel, 0);
}
#[test]
fn alternate_fit_uses_same_systems() {
    let mut s = Sim::build(true);
    assert_eq!(s.hatches.len(), 3);
    assert_eq!(s.ship.load, 10.);
    assert_eq!(s.ship.circuits.len(), 8);
    s.mode = Mode::Console(Role::Distribution);
    s.toggle(6);
    step(&mut s, 4300, Vec3::ZERO);
    assert!(!s.ship.tripped);
    assert!(s.ship.live(Device::Boost));
}
fn look(s: &mut Sim, point: Vec3) {
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (point - s.pos).normalize());
}
#[test]
fn actual_grips_and_touch() {
    let mut s = Sim::default();
    s.pos = Vec3::new(96., 66., 65.);
    look(&mut s, Vec3::new(115., 45., 43.));
    assert_eq!(s.point().unwrap().0, 19);
    s.click();
    assert_eq!(s.mode, Mode::Console(Role::Bridge));
    s.use_station();
    s.pos = Vec3::new(103., 64., 150.);
    look(&mut s, Vec3::new(76., 63.5, 147.));
    s.click();
    assert!(!s.ship.live(Device::Propulsion));
    assert_eq!(s.mode, Mode::Suit);
    look(&mut s, Vec3::new(81., 70., 167.));
    s.click();
    assert!(s.ship.tripped);
    look(&mut s, Vec3::new(81., 58., 167.));
    s.click();
    assert!(!s.ship.tripped);
}
#[test]
fn turret_walk_fire_cycle() {
    let mut s = Sim::default().with_raider();
    step(&mut s, 76, Vec3::Z);
    step(&mut s, 50, Vec3::ZERO);
    step(&mut s, 133, Vec3::X);
    step(&mut s, 50, Vec3::ZERO);
    assert_eq!(s.bay(), Some(3));
    look(&mut s, Vec3::new(227., 51., 150.));
    s.click();
    assert_eq!(s.mode, Mode::Console(Role::Weapons));
    // Aim at the raider's middle.
    let o = s.other.as_ref().unwrap();
    let (goal, cells) = (o.flight.pos, o.hull.counts.iter().sum::<u32>());
    // The gun is on the starboard side, so turn that way.
    s.flight.attitude = Quat::from_rotation_arc(Vec3::X, goal.normalize());
    let at = s.local(goal);
    look(&mut s, at);
    s.click();
    assert_eq!(s.ship.load, 26.);
    // The slug needs a moment to get there.
    step(&mut s, 20, Vec3::ZERO);
    assert!(s.message.starts_with("HIT"), "{}", s.message);
    let after = s.other.as_ref().unwrap().hull.counts.iter().sum::<u32>();
    assert!(after < cells);
    step(&mut s, 60, Vec3::ZERO);
    assert_eq!(s.ship.load, 10.);
    assert!(s.ship.pod(Role::Bridge).charge < 72.);
    assert!(!s.ship.tripped);
    assert!(s.flight.velocity.x < 0.);
    assert!(s.guns[0].cooldown > 0.);
}
#[test]
fn no_spurious_breaks() {
    let mut s = Sim::default();
    s.fracture();
    let b = &s.debris.bodies;
    assert!(
        b.is_empty(),
        "{:?}",
        b.iter()
            .map(|p| (p.size, p.relative(&s.flight).0))
            .collect::<Vec<_>>()
    );
}
#[test]
fn angular_coast() {
    let mut f = Flight::default();
    f.advance(
        Input {
            turn: [0.3, 0.3],
            roll: 1.,
            ..Default::default()
        },
        true,
        false,
        DT,
    );
    let w = f.omega;
    assert!(w.abs().min_element() > 0. && w.length() < 0.1);
    let start = f.attitude;
    for _ in 0..60 {
        f.advance(Input::default(), false, false, DT);
    }
    assert_eq!(w, f.omega);
    assert!(f.attitude.angle_between(start) > 0.02);
    for _ in 0..60 {
        f.advance(
            Input {
                brake: true,
                ..Default::default()
            },
            true,
            false,
            DT,
        );
    }
    assert_eq!(f.omega, Vec3::ZERO);
}
#[test]
fn load_bearing_patch() {
    let mut s = Sim::default();
    s.hull.rect([150, 0, 0], [155, 127, 319], 0);
    s.pos = Vec3::new(145., 63., 150.);
    look(&mut s, Vec3::new(153., 44., 150.));
    spray(&mut s, 60);
    s.fracture();
    assert!(s.ship.pod(Role::Weapons).terminal);
    assert!(!s.ship.pod(Role::Weapons).connected);
    step(&mut s, 2710, Vec3::ZERO);
    s.fracture();
    assert!(s.ship.pod(Role::Weapons).terminal, "foam holds for good");
    // Cutting the foam lets the section go again.
    s.hull.rect([150, 0, 0], [155, 127, 319], 0);
    s.fracture();
    assert!(!s.ship.pod(Role::Weapons).terminal);
    let b = s.debris.bodies.iter().find(|b| b.size.y > 50).unwrap();
    let p = b.pos;
    step(&mut s, 120, Vec3::ZERO);
    assert!(s
        .debris
        .bodies
        .iter()
        .any(|b| b.size.y > 50 && b.pos.distance(p) > 0.4));
}
#[test]
fn saw_and_tack() {
    let mut s = Sim::default();
    s.pos = Vec3::new(138., 63., 150.);
    look(&mut s, Vec3::new(152., 45., 150.));
    s.tool = nominal::sim::Tool::Saw;
    s.click();
    assert!(!s.ship.pod(Role::Weapons).terminal);
    step(&mut s, 60, Vec3::ZERO);
    spray(&mut s, 60);
    assert!(s.ship.pod(Role::Weapons).terminal);
    assert!(!s.ship.pod(Role::Weapons).connected);
    assert!(s.debris.bodies.is_empty());
    s.fracture();
    step(&mut s, 2710, Vec3::ZERO);
    assert!(s.ship.pod(Role::Weapons).terminal);
}
