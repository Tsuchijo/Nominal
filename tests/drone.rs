//! Drones: getting them out of their bay and back, what they do out there, and
//! putting them back together.
use glam::{Quat, Vec3};
use nominal::{
    coop::Action,
    drone::{Fit, Hold, BATTERY_LIFE},
    flight::Input,
    modules::item,
    pack::Pack,
    parts::{Design, HULLS},
    ship::Role,
    sim::{Mode, Sim, Tool},
};
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default());
    }
}
fn design() -> Design {
    let text = HULLS.iter().find(|p| p.0 == "DRONE SHIP").unwrap().1;
    Design::from_text(text).unwrap()
}
fn sit(s: &mut Sim) {
    let desk = s.ship.pods.iter().position(|p| p.spec.role == Role::Drone);
    s.station = desk.unwrap();
    s.pos = s.ship.pods[s.station].mount.seat;
    s.mode = Mode::Console(Role::Drone);
    s.camera = 0;
    step(s, 1);
}
/// At the desk, with everything quiet.
fn carrier() -> Sim {
    let mut s = Sim::from_design(&design());
    step(&mut s, 2);
    sit(&mut s);
    s
}
fn bay(s: &Sim) -> usize {
    s.cradles()[0].0
}
/// Where a drone is, in cells of the ship.
fn spot(s: &Sim, k: usize) -> Vec3 {
    s.drone_body(k).unwrap().relative(&s.flight).0
}
fn open(s: &mut Sim) {
    s.act(Action::Spin);
    step(s, 60 * 20);
    assert!(s.bay_open(bay(s)), "{}", s.message);
}
fn hold(s: &mut Sim, axes: Vec3, n: usize) {
    for _ in 0..n {
        s.step(Input {
            axes,
            ..Default::default()
        });
    }
}
/// Out in the open, some way ahead of the bay.
fn launched() -> Sim {
    let mut s = carrier();
    open(&mut s);
    s.act(Action::Hatch);
    let from = spot(&s, 0);
    hold(&mut s, Vec3::NEG_Z, 60 * 4);
    step(&mut s, 90);
    let out = spot(&s, 0) - from;
    assert!(out.z < -150., "it only got {out}");
    s
}
/// Put something in a mount without walking over there.
fn fit(s: &mut Sim, k: usize, tool: Tool) {
    stand(s, k, 1.);
    s.belt = [Some(tool), None];
    s.arms.take_full(tool);
    s.tool = tool;
    s.act(Action::Spin);
    assert!(s.fleet.all[k].has(tool), "{}", s.message);
    assert_eq!((s.belt[0], s.tool), (None, Tool::Hands));
}
/// In the bay without a suit, above a drone and a little to one side of it.
fn stand(s: &mut Sim, k: usize, side: f32) {
    s.mode = Mode::Suit;
    let at = spot(s, k);
    let to = at + Vec3::new(8.5 * side, -2.5, -15.5);
    s.pos = at + Vec3::new(9. * side, 18., -16.);
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (to - s.pos).normalize());
    s.velocity = Vec3::ZERO;
    assert_eq!(s.aimed_drone().map(|d| d.0), Some(k));
}
#[test]
fn drones_wait_in_their_cradles() {
    let mut s = carrier();
    assert_eq!(s.fleet.all.len(), 2);
    assert_eq!(s.my_drone(), Some(0));
    step(&mut s, 120);
    for k in 0..2 {
        assert!(s.docked(k) && s.drone_linked(k));
        assert!((s.fleet.all[k].charge - BATTERY_LIFE).abs() < 0.01);
        // Nothing of the room reaches into it.
        let b = s.drone_body(k).unwrap();
        let (c, turn) = b.relative(&s.flight);
        for z in 0..b.size.z {
            for y in 0..b.size.y {
                for x in 0..b.size.x {
                    let p = glam::IVec3::new(x, y, z);
                    let at = c + turn * (p.as_vec3() + 0.5 - b.middle());
                    let clear = s.hull.get(at.floor().as_ivec3()) == 0;
                    assert!(clear || s.debris.cell(b, p) == 0, "{p} {at}");
                }
            }
        }
    }
    let i = s.debris.bodies.iter().filter(|b| b.drone).count();
    assert_eq!(i, 2);
}
#[test]
fn the_bay_is_an_airlock() {
    let mut s = carrier();
    let bay = bay(&s);
    let air = |s: &Sim| s.cabin.as_ref().unwrap().air.pressure(bay);
    let full = air(&s);
    assert!(full > 0.15);
    // Nobody gets pumped out with the air.
    stand(&mut s, 0, 1.);
    s.mode = Mode::Console(Role::Drone);
    s.act(Action::Spin);
    step(&mut s, 120);
    assert!(!s.bay_open(bay) && air(&s) > full * 0.95, "{}", s.message);
    sit(&mut s);
    open(&mut s);
    assert!(air(&s) < 0.01);
    s.act(Action::Spin);
    step(&mut s, 60 * 40);
    assert!(!s.bay_open(bay));
    assert!(air(&s) > full * 0.9, "{}", air(&s));
}
#[test]
fn one_flies_out_and_comes_home() {
    let mut s = launched();
    assert!(s.fleet.all[0].state.whole > 0.99);
    assert!(s.docked(1));
    // It keeps still beside a ship that moves off.
    let was = spot(&s, 0);
    s.flight.velocity += Vec3::new(0., 1., 0.);
    s.use_station();
    step(&mut s, 60 * 5);
    assert!(spot(&s, 0).distance(was) < 30., "{}", spot(&s, 0) - was);
    let used = BATTERY_LIFE - s.fleet.all[0].charge;
    assert!(used > 1.);
    sit(&mut s);
    // Too far off to dock.
    s.act(Action::Hatch);
    assert!(!s.fleet.all[0].docking(), "{}", s.message);
    // Back the way it came, by eye.
    let home = s.cradles()[0].1;
    for _ in 0..60 * 30 {
        let to = home - spot(&s, 0);
        if to.length() < 50. {
            break;
        }
        // Line up first.
        let side = to.with_z(0.);
        let way = if side.length() > 2. { side } else { to };
        let axes = way.map(|v| if v.abs() > 1. { v.signum() } else { 0. });
        hold(&mut s, axes * Vec3::splat(0.3), 1);
    }
    s.act(Action::Hatch);
    assert!(s.fleet.all[0].docking(), "{}", home - spot(&s, 0));
    step(&mut s, 60 * 9);
    assert!(s.docked(0), "{} {}", s.message, home - spot(&s, 0));
    step(&mut s, 60 * 10);
    assert!((s.fleet.all[0].charge - BATTERY_LIFE).abs() < 0.01);
}
#[test]
fn tools_go_on_and_come_off_by_hand() {
    let mut s = carrier();
    fit(&mut s, 0, Tool::Pistol);
    let left = s.fleet.all[0].kit.arms.pistol.all();
    assert!(left > 0);
    // The other mount takes a breaching charge off somebody's back.
    let kind = item("CHARGE").unwrap();
    s.back = Some(Pack { kind, left: 0 });
    s.act(Action::Spin);
    assert!(s.back.is_none(), "{}", s.message);
    let d = &s.fleet.all[0];
    assert_eq!(d.mounts, [Some(Fit::Charge), Some(Fit::Tool(Tool::Pistol))]);
    assert!(d.state.whole > 0.99);
    // There is no room for a third.
    s.belt[0] = Some(Tool::Saw);
    s.tool = Tool::Saw;
    s.act(Action::Spin);
    assert_eq!(s.tool, Tool::Saw);
    // With empty hands they come off again, each from its own side.
    s.belt[0] = None;
    s.tool = Tool::Hands;
    s.act(Action::Spin);
    assert_eq!(s.belt[0], Some(Tool::Pistol), "{}", s.message);
    assert_eq!(s.arms.pistol.all(), left);
    stand(&mut s, 0, -1.);
    s.act(Action::Spin);
    assert_eq!(s.back.map(|p| p.kind), Some(kind), "{}", s.message);
    assert_eq!(s.fleet.all[0].mounts, [None; 2]);
}
#[test]
fn a_box_of_rounds_goes_into_the_drone() {
    let mut s = carrier();
    fit(&mut s, 0, Tool::Pistol);
    s.fleet.all[0].kit.arms.pistol = Default::default();
    s.belt = [None; 2];
    let at = s.pos;
    s.items
        .push(nominal::items::Item::new(item("ROUNDS").unwrap(), at));
    s.carry = Some(s.items.len() - 1);
    assert!(s.handle());
    assert!(s.fleet.all[0].kit.arms.pistol.all() > 0, "{}", s.message);
}
/// The part of a drone that lies in a box goes.
fn wound(s: &mut Sim, k: usize, a: Vec3, b: Vec3, r: f32) {
    let i = s.debris.find(s.fleet.all[k].id).unwrap();
    assert!(s.debris.cut(i, a, b, r) > 0);
    step(s, 20);
}
#[test]
fn damage_takes_parts_out_and_the_welder_puts_them_back() {
    let mut s = carrier();
    let whole = s.drone_body(0).unwrap().cells;
    // Off with one thruster, at both of its struts.
    for z in [13., 33.] {
        wound(
            &mut s,
            0,
            Vec3::new(24., 7., z - 4.),
            Vec3::new(24., 7., z + 4.),
            5.,
        );
    }
    let hurt = s.fleet.all[0].state;
    assert!(hurt.thrust < 0.8 && hurt.brain, "{hurt:?}");
    let before = s.drone_body(0).unwrap().cells;
    assert!(before < whole);
    assert!(s.docked(0));
    // From above, with plenty of plate.
    let c = s.cradles()[0].1;
    s.belt[0] = Some(Tool::Weld);
    s.tool = Tool::Weld;
    s.mode = Mode::Suit;
    let mut plates = 0;
    for n in 0..60 * 150 {
        if s.back.is_none() {
            s.back = Some(Pack::plate());
            plates += 1;
        }
        let along = [-6., 3., 13.][n / 120 % 3];
        let side = [8., 13.][n / 360 % 2];
        s.pos = c + Vec3::new(side, 24., along);
        s.velocity = Vec3::ZERO;
        s.head = Quat::from_rotation_arc(Vec3::NEG_Z, Vec3::NEG_Y);
        s.step(Input {
            trigger: true,
            ..Default::default()
        });
        if s.drone_body(0).unwrap().cells == whole {
            break;
        }
    }
    let d = &s.fleet.all[0];
    let now = s.drone_body(0).unwrap().cells;
    // All but a few cells on the underside.
    assert!(now as f32 > whole as f32 * 0.99, "{before} {now} {whole}");
    assert!(plates < 4);
    assert_eq!(d.state.thrust, 1.);
    // Still where it was clamped.
    assert!(spot(&s, 0).distance(c) < 0.01, "{}", spot(&s, 0) - c);
}
#[test]
fn one_without_a_brain_answers_nobody() {
    let mut s = launched();
    wound(
        &mut s,
        0,
        Vec3::new(15., 7., 17.),
        Vec3::new(15., 7., 25.),
        4.5,
    );
    assert!(!s.fleet.all[0].state.brain);
    assert_eq!(s.flying(), None);
    let v = s.drone_body(0).unwrap().velocity;
    hold(&mut s, Vec3::X, 60);
    assert!(s.drone_body(0).unwrap().velocity.distance(v) < 0.01);
}
#[test]
fn it_shoots_and_gets_shot() {
    let mut s = carrier();
    fit(&mut s, 0, Tool::Pistol);
    sit(&mut s);
    open(&mut s);
    s.act(Action::Hatch);
    hold(&mut s, Vec3::NEG_Z, 60 * 4);
    s.act(Action::Secondary);
    s.act(Action::Secondary);
    assert_eq!(s.fleet.all[0].hold, Hold::Mount(1));
    let left = s.fleet.all[0].kit.arms.pistol.all();
    let own = s.arms.pistol.all();
    for _ in 0..60 {
        s.step(Input {
            trigger: true,
            ..Default::default()
        });
    }
    assert!(s.fleet.all[0].kit.arms.pistol.all() < left);
    assert_eq!(s.arms.pistol.all(), own);
    assert_eq!(s.mode, Mode::Console(Role::Drone));
    // Its own rounds do not hit it.
    let b = s.drone_body(0).unwrap();
    let cells = b.cells;
    assert!(s.fleet.all[0].state.whole > 0.99);
    // A shell from ahead does.
    let (at, way) = (b.pos, b.rotation * Vec3::NEG_Z);
    let v = b.velocity;
    let shell = nominal::gunnery::Shot::shell(at + way * 20., v - way * 300., 1);
    s.ordnance.shots.push(shell);
    step(&mut s, 30);
    assert!(s.drone_body(0).unwrap().cells < cells);
}
#[test]
fn it_plants_a_breaching_charge() {
    let mut s = carrier();
    s.back = Some(Pack {
        kind: item("CHARGE").unwrap(),
        left: 0,
    });
    stand(&mut s, 0, 1.);
    s.act(Action::Spin);
    assert_eq!(s.fleet.all[0].mounts[1], Some(Fit::Charge));
    sit(&mut s);
    s.act(Action::Hatch);
    s.act(Action::Secondary);
    s.act(Action::Secondary);
    // Up to the inside of the door, which is shut.
    hold(&mut s, Vec3::NEG_Z, 30);
    let before: u32 = s.hull.counts.iter().sum();
    s.act(Action::Primary);
    assert_eq!(s.charges.len(), 1, "{}", s.message);
    assert_eq!(s.fleet.all[0].mounts[1], None);
    step(&mut s, 60 * 6);
    assert!(s.charges.is_empty());
    assert!(s.hull.counts.iter().sum::<u32>() < before);
}
#[test]
fn the_manipulator_carries_things() {
    let mut s = launched();
    // The other drone will do for something to carry.
    let (eye, way) = {
        let b = s.drone_body(0).unwrap();
        (b.pos, b.rotation * Vec3::NEG_Z)
    };
    let id = s.fleet.all[1].id;
    let i = s.debris.find(id).unwrap();
    let v = s.drone_body(0).unwrap().velocity;
    let b = &mut s.debris.bodies[i];
    b.rest = None;
    (b.pos, b.velocity) = (eye + way * 2.9, v);
    s.fleet.all[1].charge = 0.;
    assert_eq!(s.drone_grasp().map(|g| g.0), Some(false));
    s.act(Action::Primary);
    assert_eq!(s.drone_grasp().map(|g| g.0), Some(true), "{}", s.message);
    let from = s.drone_body(1).unwrap().pos;
    hold(&mut s, Vec3::X, 60 * 4);
    let gap = |s: &Sim| {
        let (a, b) = (s.drone_body(0).unwrap(), s.drone_body(1).unwrap());
        a.pos.distance(b.pos)
    };
    assert!(s.drone_body(1).unwrap().pos.distance(from) > 3.);
    assert!(gap(&s) < 4.5, "{}", gap(&s));
    s.act(Action::Primary);
    hold(&mut s, Vec3::Z, 60 * 2);
    assert!(gap(&s) > 4.5, "{}", gap(&s));
}
#[test]
fn two_computers_agree() {
    let run = || {
        let mut s = launched();
        hold(&mut s, Vec3::new(1., 0.5, 0.), 200);
        s.digest()
    };
    assert_eq!(run(), run());
}
#[test]
fn new_ones_come_with_a_new_ship() {
    let mut s = Sim::salvage(&design(), 3, 1, false);
    step(&mut s, 5);
    assert_eq!(s.fleet.all.len(), 2);
    let name = s.describe(s.drone_body(1).unwrap());
    assert_eq!(name, "DRONE 2");
    // They are nobody's scrap.
    assert_eq!(s.takings(), (0., 0.));
}
/// One in front of the outside of its own ship, with something to do there.
fn beside_the_hull(tool: Tool) -> Sim {
    let mut s = carrier();
    fit(&mut s, 0, tool);
    if tool == Tool::Weld {
        s.back = Some(Pack::plate());
        s.act(Action::Spin);
        assert!(s.fleet.all[0].kit.back.is_some(), "{}", s.message);
    }
    sit(&mut s);
    s.act(Action::Hatch);
    s.act(Action::Secondary);
    s.act(Action::Secondary);
    // The shut door of the bay is right ahead.
    step(&mut s, 30);
    s
}
fn trigger(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input {
            trigger: true,
            ..Default::default()
        });
    }
}
#[test]
fn it_welds_and_sprays_the_hull() {
    let mut s = beside_the_hull(Tool::Weld);
    let plate = s.fleet.all[0].kit.back.unwrap().left;
    let whole: u32 = s.hull.counts.iter().sum();
    let hit = s
        .strike(spot(&s, 0) - Vec3::Z * 13., Vec3::NEG_Z, 60.)
        .unwrap();
    // Beside the leaf of the door, which is not part of the plan as it moves.
    s.hull.cut(hit.at, hit.at - Vec3::Z * 2., 2.5);
    let cut: u32 = s.hull.counts.iter().sum();
    assert!(cut < whole);
    trigger(&mut s, 60 * 6);
    step(&mut s, 60);
    let now: u32 = s.hull.counts.iter().sum();
    assert!(now > cut, "{cut} {now} {whole} {}", s.message);
    assert!(s.fleet.all[0].kit.back.unwrap().left < plate);
    // Nothing of that was the operator's.
    assert!(s.back.is_none());

    let mut s = beside_the_hull(Tool::Foam);
    let (own, left) = (s.foam.left, s.fleet.all[0].kit.foam);
    trigger(&mut s, 60);
    assert!(s.fleet.all[0].kit.foam < left);
    assert_eq!(s.foam.left, own);
}
/// Two people at the desks of a ship with two of them fly a drone each.
#[test]
fn two_people_fly_two_drones() {
    use nominal::coop::Frame;
    let mut s = Sim::salvage(&design(), 3, 1, true);
    let none = Frame::default();
    s.step_both([&none, &none]);
    let mut k = 0;
    s.each_player(|s| {
        sit_quietly(s);
        s.camera = k;
        k += 1;
    });
    s.step_both([&none, &none]);
    let away = Frame {
        input: Input {
            axes: Vec3::Y,
            ..Default::default()
        },
        actions: vec![Action::Hatch],
    };
    let on = Frame {
        actions: vec![],
        ..away.clone()
    };
    let from = [spot(&s, 0), spot(&s, 1)];
    s.step_both([&away, &away]);
    for _ in 0..20 {
        s.step_both([&on, &none]);
    }
    let moved = [0, 1].map(|k| spot(&s, k).distance(from[k]));
    assert!(!s.docked(0) && !s.docked(1));
    assert!(moved[0] > 4. && moved[1] < 1., "{moved:?}");
}
fn sit_quietly(s: &mut Sim) {
    let desk = s.ship.pods.iter().position(|p| p.spec.role == Role::Drone);
    s.station = desk.unwrap();
    s.pos = s.ship.pods[s.station].mount.seat;
    s.mode = Mode::Console(Role::Drone);
}
/// The bay is small, but people get in past the drone and along above it.
#[test]
fn people_get_around_the_drone() {
    let mut s = carrier();
    for (pod, at, _) in s.cradles() {
        let (_, inner) = s.bay_doors(pod);
        assert!(!inner.is_empty());
        for h in &inner {
            s.hatches[*h].closing = false;
        }
        step(&mut s, 120);
        let room = s.ship.pods[pod].center.with_y(at.y + 15.);
        let nose = room - Vec3::Z * 16.;
        for h in inner {
            // From the middle of the doorway, over the drone, to its nose.
            let door = s.hatches[h].center.as_vec3() + 0.5;
            let door = door.with_y(room.y);
            for (a, b) in [(door, room), (room, nose)] {
                for n in 0..=40 {
                    let p = a.lerp(b, n as f32 / 40.);
                    assert!(!s.hull.solid_at(p, 5.2), "{}", p - room);
                    assert!(!s.debris.blocks(&s.flight, p, 5.2), "{}", p - room);
                }
            }
        }
    }
}
/// A drone comes through the hole that a charge makes, and the room is still there.
#[test]
fn a_breaching_charge_makes_way_for_a_drone() {
    let mut s = carrier();
    // A small room, and a wall of it with nothing but space behind.
    let ways = [Vec3::Y, Vec3::NEG_Y, Vec3::X, Vec3::NEG_X];
    let (room, c, out) = (1..s.ship.pods.len())
        .filter(|i| s.ship.pods[*i].bounds.is_none())
        .flat_map(|i| ways.map(|d| (i, s.ship.pods[i].center + 0.5, d)))
        .find(|(i, c, d)| {
            let lit = |k: i32| s.ship.tile_pod(*c + *d * k as f32);
            let clear =
                |k: i32| lit(k).is_none() && s.hull.get((*c + *d * k as f32).as_ivec3()) == 0;
            lit(28) == Some(*i) && (36..90).all(clear)
        })
        .expect("an outer wall");
    let at = s.hull.pick(c, out).expect("a wall");
    s.charges.push(nominal::arms::Charge {
        slot: 0,
        at: at - out,
        dir: out,
        left: 0.05,
    });
    step(&mut s, 60);
    assert!(!s.ship.pods[room].wrecked);
    let size = nominal::drone::SIZE.as_vec3() * 0.5;
    let up = if out.x.abs() > 0.5 { Vec3::Z } else { Vec3::X };
    let side = out.cross(up);
    for k in 0..24 {
        for x in -(size.x as i32)..=size.x as i32 {
            for y in -(size.y as i32)..=size.y as i32 {
                let p = at + out * k as f32 + up * x as f32 + side * y as f32;
                assert_eq!(s.hull.get(p.floor().as_ivec3()), 0, "{k} {x} {y}");
            }
        }
    }
}
