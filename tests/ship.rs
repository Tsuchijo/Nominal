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
/// Go one way until in a room, and stop there.
fn walk(s: &mut Sim, axes: Vec3, room: usize, line: impl Fn(Vec3) -> bool) {
    for _ in 0..60 * 30 {
        if s.bay() == Some(room) && line(s.pos) {
            break;
        }
        step(s, 1, axes);
    }
    s.velocity = Vec3::ZERO;
    assert_eq!(s.bay(), Some(room), "at {}", s.pos);
}
/// Make a hole a person fits through in whatever is ahead.
fn blow(s: &mut Sim) {
    let d = s.basis()[0];
    let hit = s.hull.pick(s.pos, d).unwrap();
    s.hull.cut(hit, hit + d * 17., 9.);
    s.fracture();
}
#[test]
fn walk_route() {
    let mut s = Sim::default();
    assert_eq!(s.bay(), Some(0));
    assert_eq!(s.focus(), None);
    walk(&mut s, Vec3::Z, 1, |p| p.z > 140.);
    s.head = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    s.use_station();
    assert_eq!(s.mode, Mode::Console(Role::Distribution));
    s.toggle(4);
    assert!(!s.ship.live(Device::Propulsion));
    s.toggle(4);
    s.use_station();
    s.head = Quat::IDENTITY;
    walk(&mut s, Vec3::Z, 2, |p| p.z > 245.);
    s.head = Quat::from_rotation_y(std::f32::consts::PI);
    s.use_station();
    assert_eq!(s.mode, Mode::Console(Role::Engine));
}
#[test]
fn window_is_solid_until_cut() {
    let mut s = Sim::default();
    step(&mut s, 120, Vec3::NEG_Z);
    assert!(s.pos.z >= 30. && s.pos.z < 31.);
    blow(&mut s);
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
    blow(&mut s);
    // Jets take a moment to reverse, and the hatch will not close on anyone.
    step(&mut s, 24, Vec3::Z);
    step(&mut s, 30, Vec3::ZERO);
    s.hatch();
    step(&mut s, 45, Vec3::ZERO);
    s.hatch();
    step(&mut s, 45, Vec3::ZERO);
    assert_eq!(s.hatches[0].travel, 39);
    assert_eq!(s.hull.get(IVec3::new(96, 64, 102)), 0);
    for _ in 0..600 {
        if s.pos.z > 111. {
            break;
        }
        step(&mut s, 1, Vec3::NEG_Z);
    }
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
    blow(&mut s);
    assert!(!s.ship.pod(Role::Engine).connected);
    assert!(s.ship.pod(Role::Bridge).connected);
    assert!(s.ship.live(Device::Propulsion));
    // Its own battery runs down.
    for _ in 0..60 * 600 {
        if !s.ship.live(Device::Propulsion) {
            break;
        }
        step(&mut s, 1, Vec3::ZERO);
    }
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
    assert!(s.ship.load > s.ship.capacity);
    for _ in 0..60 * 600 {
        if s.ship.tripped {
            break;
        }
        step(&mut s, 1, Vec3::ZERO);
    }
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
    assert!(s.flight.velocity.z < 0.);
    s.use_station();
    let at = s.flight.pos.z;
    step(&mut s, 180, Vec3::ZERO);
    assert!(s.flight.pos.z < at);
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
    assert_eq!(s.ship.circuits.len(), 8);
    s.mode = Mode::Console(Role::Distribution);
    s.toggle(6);
    step(&mut s, 2, Vec3::ZERO);
    assert!(s.ship.live(Device::Boost));
}
fn look(s: &mut Sim, point: Vec3) {
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (point - s.pos).normalize());
}
#[test]
fn actual_grips_and_touch() {
    let mut s = Sim::default();
    s.pos = Vec3::new(96., 66., 65.);
    let stick = s.ship.pods.iter().find(|p| p.spec.role == Role::Bridge);
    let stick = stick.unwrap().mount.sticks[1].unwrap();
    look(&mut s, stick.at + stick.out() * 3.);
    assert!(s.aimed_stick().is_some());
    s.click();
    assert_eq!(s.mode, Mode::Console(Role::Bridge));
    s.use_station();
    s.pos = Vec3::new(103., 64., 150.);
    look(&mut s, Vec3::new(76., 63.5, 147.));
    s.click();
    assert!(!s.ship.live(Device::Propulsion));
    assert_eq!(s.mode, Mode::Suit);
    look(&mut s, Vec3::new(76., 65., 167.5));
    s.click();
    assert!(s.ship.tripped);
    look(&mut s, Vec3::new(76., 63., 167.5));
    s.click();
    assert!(!s.ship.tripped);
}
#[test]
fn turret_walk_fire_cycle() {
    let mut s = Sim::default().with_raider();
    walk(&mut s, Vec3::Z, 1, |p| p.z > 140.);
    walk(&mut s, Vec3::X, 3, |p| p.x > 190.);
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
    let idle = s.ship.load;
    s.click();
    assert!(s.ship.load > idle);
    assert!(s.guns[0].cooldown > 0.);
    // The slug needs a moment to get there.
    for _ in 0..600 {
        if s.message.starts_with("HIT") {
            break;
        }
        step(&mut s, 1, Vec3::ZERO);
    }
    assert!(s.message.starts_with("HIT"), "{}", s.message);
    let after = s.other.as_ref().unwrap().hull.counts.iter().sum::<u32>();
    assert!(after < cells);
    assert!(s.flight.velocity.x < 0.);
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
        .any(|b| b.size.y > 50 && b.pos.distance(p) > 0.01));
}
#[test]
fn part_and_tack() {
    let mut s = Sim::default();
    s.pos = Vec3::new(138., 63., 150.);
    look(&mut s, Vec3::new(152., 45., 150.));
    let at = Vec3::new(152., 45., 150.);
    let near = |m: &&nominal::ship::Seam| at.cmpge(m.aim.0).all() && at.cmple(m.aim.1).all();
    let cut = s.ship.seams.iter().find(near).expect("a collar").cut;
    s.hull.rect(cut.0.into(), cut.1.into(), 0);
    s.fracture();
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
