//! Engines in every direction, rigid body rotation and free floating crew.
use glam::{IVec3, Mat3, Quat, Vec3};
use nominal::{
    flight::Input,
    parts::{rotate, Design, Part, PRESETS, TURNS},
    ship::Role,
    sim::{Mode, Sim, DT},
    thrust::way,
};
fn ship(text: &str) -> Sim {
    Sim::from_design(&Design::from_text(text).expect("valid ship"))
}
/// Just the one-tile bridge that older ships have.
fn bare() -> Design {
    Design::from_text("BRIDGE 0 0 0 0").unwrap()
}
fn preset(name: &str) -> Sim {
    // Many of these want a long, slim ship.
    if name == "SCOUT" {
        return ship(include_str!("old_scout.txt"));
    }
    ship(PRESETS.iter().find(|p| p.0 == name).unwrap().1)
}
fn fly(s: &mut Sim) {
    s.mode = Mode::Console(Role::Bridge);
    s.pos = s.ship.pods[0].mount.seat;
}
fn step(s: &mut Sim, n: usize, i: Input) {
    for _ in 0..n {
        s.step(i)
    }
}
fn stick(axes: Vec3) -> Input {
    Input {
        axes,
        ..Default::default()
    }
}
/// Where the crew member is among the stars, in metres.
fn world(s: &Sim) -> Vec3 {
    s.flight.pos + s.flight.attitude * ((s.pos - s.flight.pivot) * 0.05)
}
/// Set the ship spinning, with the crew at rest relative to the hull.
fn spin(s: &mut Sim, omega: Vec3) {
    s.flight.omega = omega;
    s.velocity = Vec3::ZERO;
}
/// A lone engine pushes the ship along its own axis, whatever way it is built in.
#[test]
fn engines_push_the_way_they_face() {
    let mut seen = std::collections::HashSet::new();
    for rot in 0..TURNS {
        let mut d = bare();
        d.parts.push(Part::new("HUB", [0, 0, 1], 0));
        d.parts.push(Part::new("REACTOR", [0, 0, 2], 0));
        d.parts.push(Part::new("HUB", [0, 0, 3], 0));
        let ports: Vec<_> = d.parts.iter().flat_map(|p| p.ports()).collect();
        let engine = nominal::modules::module("ENGINE");
        let part = ports
            .iter()
            .flat_map(|to| {
                engine.ports.iter().map(move |from| {
                    Part::new(
                        "ENGINE",
                        (to.tile + to.dir - rotate(from.tile, rot)).into(),
                        rot,
                    )
                })
            })
            .find(|p| d.fits(*p).is_ok())
            .unwrap();
        d.parts.push(part);
        let mut s = Sim::from_design(&d);
        fly(&mut s);
        let front = rotate(IVec3::NEG_Z, rot).as_vec3();
        seen.insert(front.as_ivec3().to_array());
        let k = (0..6).find(|&k| way(k) == front).unwrap();
        assert_eq!(s.rig.gives(4).0.iter().filter(|b| **b).count(), 1);
        assert!(s.rig.gives(4).0[k], "{rot}");
        assert!(s.rig.authority.push[k] > 0.5, "{rot} {:?}", s.rig.authority);
        step(&mut s, 6, stick(front));
        let v = s.flight.velocity;
        assert!(v.normalize().dot(front) > 0.95, "{rot} {v}");
        // Nothing on board pushes the other way.
        let mut s = Sim::from_design(&d);
        fly(&mut s);
        step(&mut s, 6, stick(-front));
        assert!(s.flight.velocity.length() < 0.01, "{rot}");
    }
    assert_eq!(seen.len(), 6);
}
/// An engine off to one side turns the ship, unless something balances it.
#[test]
fn off_center_thrust_turns_the_ship() {
    let lopsided = "BRIDGE 0 0 0 0\nHUB 0 0 1 0\nREACTOR 0 0 2 0\nHALLWAY 1 0 1 1\n\
                    CORNER 2 0 1 2\nENGINE 2 0 2 0\n";
    let mut s = ship(lopsided);
    fly(&mut s);
    let gives = s.rig.gives(5);
    assert!(gives.1[2] && !gives.1[3], "a starboard engine yaws left");
    assert!(s.rig.authority.drift[5] > 0.05);
    step(&mut s, 120, stick(Vec3::NEG_Z));
    assert!(s.flight.omega.y > 0.05, "{}", s.flight.omega);
    // The same engine on both sides cancels out.
    let mut s = ship(&format!(
        "{lopsided}HALLWAY -1 0 1 1\nCORNER -2 0 1 3\nENGINE -2 0 2 0\n"
    ));
    fly(&mut s);
    step(&mut s, 120, stick(Vec3::NEG_Z));
    assert!(s.flight.velocity.z < -1.);
    assert!(s.flight.omega.length() < 0.02, "{}", s.flight.omega);
}
/// Six engines on three axes move the ship every way without any RCS.
#[test]
fn engines_alone_give_every_direction() {
    let mut d = Design::from_text(PRESETS.iter().find(|p| p.0 == "COMPASS").unwrap().1).unwrap();
    d.gear.retain(|g| g.module.id != "RCS_HEAVY");
    let mut s = Sim::from_design(&d);
    fly(&mut s);
    let a = s.rig.authority;
    assert!(a.weakest_push() > 0.2, "{a:?}");
    for k in 0..6 {
        let mut s = Sim::from_design(&d);
        fly(&mut s);
        step(&mut s, 60, stick(way(k)));
        let v = s.flight.velocity;
        assert!(v.dot(way(k)) > 0.15, "{k} {v}");
    }
}
/// Switch off the flight computer and its flywheels.
fn kill_guidance(s: &mut Sim) {
    for c in &mut s.ship.circuits {
        if c.device == nominal::ship::Device::Guidance {
            c.requested = false;
        }
    }
    s.step(Input::default());
}
/// With nothing firing, angular momentum and energy stay put while the ship tumbles.
#[test]
fn free_rotation_conserves_momentum() {
    let mut s = preset("FREIGHTER");
    fly(&mut s);
    kill_guidance(&mut s);
    s.flight.omega = Vec3::new(0.9, 0.5, 0.7);
    let state = |s: &Sim| {
        let f = &s.flight;
        let r = Mat3::from_quat(f.attitude);
        let l = r * (f.inertia * (r.transpose() * f.omega));
        (l, l.dot(f.omega))
    };
    let (l, e) = state(&s);
    let start = s.flight.omega;
    let mut wander = 0f32;
    step(&mut s, 1, Input::default());
    for _ in 0..60 * 60 {
        s.step(Input::default());
        wander = wander.max(s.flight.omega.distance(start));
    }
    let (l2, e2) = state(&s);
    assert!((l2 - l).length() < l.length() * 0.01, "{l} {l2}");
    assert!((e2 - e).abs() < e * 0.02, "{e} {e2}");
    assert!(wander > 0.1, "a lopsided ship should tumble");
}
/// Let go inside a spinning ship and you travel straight, so the hull comes to you.
#[test]
fn floating_crew_move_in_straight_lines() {
    for mut s in [Sim::default(), preset("SCOUT")] {
        s.assist = false;
        // Outside, clear of everything.
        s.pos = s.flight.pivot + Vec3::new(20., 330., 0.);
        spin(&mut s, Vec3::new(0.3, 0., 1.2));
        s.flight.velocity = Vec3::new(3., -1., 2.);
        let from = world(&s);
        let r = from - s.flight.pos;
        let v = s.flight.velocity + s.flight.omega.cross(r);
        let n = 40;
        step(&mut s, n, Input::default());
        let expect = from + v * n as f32 * DT;
        assert!(world(&s).distance(expect) < 0.05, "{} {expect}", world(&s));
        assert!(
            s.pos.distance(s.flight.pivot) < 650.,
            "the line is not taut"
        );
    }
}
#[test]
fn view_stays_with_the_stars_when_assist_is_off() {
    let mut s = preset("SCOUT");
    s.assist = false;
    s.pos = s.flight.pivot + Vec3::Y * 330.;
    spin(&mut s, Vec3::new(0., 0.8, 0.));
    let facing = |s: &Sim| s.flight.attitude * s.head;
    let before = facing(&s);
    step(&mut s, 60, Input::default());
    assert!(facing(&s).angle_between(before) < 0.01);
    assert!(s.head.angle_between(Quat::IDENTITY) > 0.7);
}
fn stern(s: &Sim) -> f32 {
    (s.pos - s.flight.pivot).z.abs()
}
/// Slow spin can be fought with the jets. Fast spin throws you to the end of the ship.
#[test]
fn fast_spin_pins_the_crew() {
    let run = |rate: f32| {
        let mut s = preset("SCOUT");
        for h in s.hatches.iter_mut().filter(|h| !h.outer) {
            h.closing = false;
        }
        // In the bridge, facing the middle of the ship.
        s.head = Quat::from_rotation_y(std::f32::consts::PI);
        s.pos = s.ship.pods[0].center + 0.5;
        spin(&mut s, Vec3::Y * rate);
        let start = stern(&s);
        step(&mut s, 90, stick(Vec3::NEG_Z));
        (stern(&s) - start, s.spin_pull())
    };
    let (still, none) = run(0.);
    let (slow, _) = run(0.3);
    let (fast, pull) = run(2.5);
    assert_eq!(none, 0.);
    assert!(still < -40. && slow < -25., "{still} {slow}");
    assert!(fast > 5. && pull > 1.5, "{fast} {pull}");
}
/// Even at rest, assist gives way a little, so spin can be felt.
#[test]
fn spin_drifts_a_resting_crew_member_outward() {
    let mut s = preset("SCOUT");
    s.pos = s.ship.pods[1].center + 0.5;
    let before = stern(&s);
    spin(&mut s, Vec3::Y * 0.7);
    step(&mut s, 60, Input::default());
    assert!(stern(&s) > before + 1.5, "{} {before}", stern(&s));
    let mut s = preset("SCOUT");
    let at = s.pos;
    step(&mut s, 600, Input::default());
    assert_eq!(s.pos, at, "nothing moves in a ship that does not");
}
#[test]
fn loose_freight_is_flung_outward() {
    let mut s = preset("FREIGHTER");
    fly(&mut s);
    let i = s.items.iter().position(|i| i.spec().id == "AMMO").unwrap();
    let bay = s
        .ship
        .pods
        .iter()
        .position(|p| p.spec.name == "LOADING BAY")
        .unwrap();
    s.items[i].slot = None;
    s.items[i].pos = s.ship.pods[bay].center;
    s.flight.omega = Vec3::Y * 1.5;
    let far = |s: &Sim| s.items[i].pos.distance(s.flight.pivot);
    let before = far(&s);
    step(&mut s, 60, Input::default());
    assert!(far(&s) > before + 8., "{} {before}", far(&s));
    let shelf: Vec<_> = s.items.iter().filter(|i| i.slot.is_some()).collect();
    assert!(shelf.iter().all(|i| i.velocity == Vec3::ZERO));
}
/// The ship turns about its center of mass, which moves when pieces come off.
#[test]
fn losing_a_section_moves_the_center() {
    let mut s = preset("SCOUT");
    s.flight.omega = Vec3::Y * 0.5;
    let old = s.flight.pivot;
    let bridge = s.ship.pods[0].center;
    let speed = |s: &Sim| {
        let arm = s.flight.attitude * ((bridge - s.flight.pivot) * 0.05);
        s.flight.velocity + s.flight.omega.cross(arm)
    };
    let before = speed(&s);
    let seam = s.ship.seams.last().unwrap().cut;
    s.hull.rect(seam.0.into(), seam.1.into(), 0);
    s.fracture();
    assert!(!s.debris.bodies.is_empty());
    assert!(s.flight.pivot.distance(old) > 5.);
    assert!(
        speed(&s).distance(before) < 1e-3,
        "the bridge does not jump"
    );
}
/// Spin the ship end over end so that a crew member in this room feels `g`.
fn wheel(s: &mut Sim, pod: usize, g: f32) {
    s.pos = s.ship.pods[pod].center + 0.5;
    let arm = (s.pos - s.flight.pivot).z.abs() * 0.05;
    spin(s, Vec3::X * (9.81 * g / arm).sqrt());
}
fn upright(s: &Sim) -> f32 {
    -s.basis()[2].dot(s.gravity().expect("there is a down"))
}
/// Whatever way the crew were floating, they end up on their feet and stay there.
#[test]
fn steady_spin_becomes_gravity() {
    for g in [0.2, 0.7, 1., 2.] {
        for head in [
            Quat::IDENTITY,
            Quat::from_rotation_x(1.4),
            Quat::from_rotation_y(2.) * Quat::from_rotation_z(2.5),
            Quat::from_rotation_y(std::f32::consts::PI),
        ] {
            let mut s = preset("SCOUT");
            s.head = head;
            wheel(&mut s, 0, g);
            step(&mut s, 240, Input::default());
            assert!(s.footing.grounded, "{g}");
            assert!(upright(&s) > 0.05, "{g} {}", upright(&s));
            let side = s.basis()[1].dot(s.gravity().unwrap());
            assert!(side.abs() < 0.01, "the horizon is level, {side}");
            let at = s.pos;
            let look = s.head;
            step(&mut s, 600, Input::default());
            assert!(s.pos.distance(at) < 0.5, "{g} {at} {}", s.pos);
            assert!(s.head.angle_between(look) < 0.02);
        }
    }
}
/// Forward follows the floor even while looking down at it.
#[test]
fn walking_follows_the_floor() {
    let mut s = preset("SCOUT");
    wheel(&mut s, 0, 0.9);
    step(&mut s, 120, Input::default());
    // Face starboard, looking somewhat down.
    let down = s.gravity().unwrap();
    s.head = Quat::from_mat3(&Mat3::from_cols(Vec3::X.cross(-down), -down, -Vec3::X))
        * Quat::from_rotation_x(-0.9);
    let from = s.pos;
    let height = from.dot(down);
    // Stop on open floor, short of the suit locker overhead.
    step(&mut s, 12, stick(Vec3::NEG_Z));
    let went = s.pos - from;
    assert!(went.x > 6., "{went}");
    assert!((s.pos.dot(down) - height).abs() < 2., "{went}");
    step(&mut s, 30, Input::default());
    let rest = s.pos;
    // A jump goes up and comes back to the same place.
    step(&mut s, 1, stick(Vec3::Y));
    let mut top = 0f32;
    for _ in 0..90 {
        s.step(Input::default());
        top = top.max((rest - s.pos).dot(s.gravity().unwrap()));
    }
    assert!(top > 8. && top < 26., "{top}");
    assert!(
        s.footing.grounded && s.pos.distance(rest) < 9.,
        "{rest} {}",
        s.pos
    );
    // Crouching lowers the eyes.
    step(&mut s, 60, stick(Vec3::NEG_Y));
    assert!((s.pos - rest).dot(s.gravity().unwrap()) > 8.);
}
/// Too heavy for the jets, the way back up is hand over hand.
#[test]
fn climb_out_of_a_spinning_bow() {
    let mut s = preset("SCOUT");
    for h in s.hatches.iter_mut().filter(|h| !h.outer) {
        h.closing = false;
    }
    wheel(&mut s, 0, 1.3);
    step(&mut s, 120, Input::default());
    let bow = s.pos.z;
    step(&mut s, 120, stick(Vec3::Y));
    step(&mut s, 120, Input::default());
    assert!(s.pos.z < bow + 20., "jumping is not enough, {}", s.pos);
    let middle = s.ship.pods[0].center;
    let mut climb = |goal: Vec3, n: usize| {
        for _ in 0..n {
            let to = goal - s.pos;
            let axes = s.head.inverse() * (to * 0.3).clamp_length_max(1.);
            s.step(Input {
                axes,
                brake: true,
                ..Default::default()
            });
        }
        s.pos
    };
    // Up the wall, along the ceiling to the hatch, and through.
    climb(middle + Vec3::new(20., 0., -14.), 120);
    climb(middle + Vec3::new(20., 0., 18.), 120);
    climb(middle + Vec3::new(8., 0., 20.), 60);
    let end = climb(middle + Vec3::new(8., 0., 55.), 120);
    assert!(end.z > middle.z + 40., "{middle} {end}");
}
/// Nothing changes for a gentle turn, a brief one, or with assist off.
#[test]
fn gravity_needs_a_steady_pull() {
    let mut s = preset("SCOUT");
    wheel(&mut s, 0, 0.03);
    step(&mut s, 240, Input::default());
    assert!(s.gravity().is_none());
    wheel(&mut s, 0, 0.5);
    step(&mut s, 5, Input::default());
    spin(&mut s, Vec3::ZERO);
    step(&mut s, 5, Input::default());
    assert!(s.gravity().is_none(), "a flick of the ship does not count");
    wheel(&mut s, 0, 0.5);
    s.assist = false;
    step(&mut s, 60, Input::default());
    assert!(s.gravity().is_none());
    s.assist = true;
    step(&mut s, 60, Input::default());
    assert!(s.gravity().is_some());
    spin(&mut s, Vec3::ZERO);
    step(&mut s, 180, Input::default());
    assert!(s.gravity().is_none(), "stopping the spin lets go again");
}
/// Spin up at the helm, get up, and the ship goes on turning.
#[test]
fn gravity_is_waiting_when_you_leave_the_helm() {
    let mut s = preset("SCOUT");
    fly(&mut s);
    s.flight.set_free(true);
    for _ in 0..60 * 20 {
        if s.flight.omega.length() > 1.2 {
            break;
        }
        s.step(Input {
            turn: [0., -0.02],
            ..Default::default()
        });
    }
    assert!(s.flight.omega.length() > 1.2, "{}", s.flight.omega);
    s.use_station();
    step(&mut s, 180, Input::default());
    assert!(s.footing.grounded && s.flight.omega.length() > 0.9);
}
/// Left alone, most ships flip over when spun nose over tail. A working bridge
/// holds the spin, and a dead one does not.
#[test]
fn the_bridge_holds_a_spin() {
    for (name, text) in PRESETS {
        for axis in [Vec3::X, Vec3::Y] {
            let mut s = ship(text);
            fly(&mut s);
            s.flight.set_free(true);
            s.flight.omega = axis * 1.2;
            let fuel = |s: &Sim| s.ship.pods.iter().map(|p| p.fuel).sum::<f32>();
            let mut idle = ship(text);
            fly(&mut idle);
            idle.flight.set_free(true);
            step(&mut idle, 60 * 45, Input::default());
            step(&mut s, 60 * 15, Input::default());
            let settled = s.flight.spin();
            let mut worst = 0f32;
            for _ in 0..60 * 30 {
                s.step(Input::default());
                worst = worst.max(s.flight.spin().angle_between(settled));
            }
            assert!(worst < 0.03, "{name} {axis} {settled} {worst}");
            assert!(settled.length() > 0.9, "{name} {axis} {settled}");
            let used = fuel(&idle) - fuel(&s);
            assert!(used < fuel(&idle) * 0.05, "{name} {axis} burned {used} t");
            let later = fuel(&s);
            let mark = fuel(&idle);
            step(&mut s, 600, Input::default());
            step(&mut idle, 600, Input::default());
            let more = (later - fuel(&s)) - (mark - fuel(&idle));
            assert!(more < 0.002, "holding is up to the flywheels, {more}");
        }
    }
    let mut s = preset("SCOUT");
    fly(&mut s);
    kill_guidance(&mut s);
    s.flight.omega = Vec3::X * 1.2;
    let mut least = 1f32;
    for _ in 0..60 * 40 {
        s.step(Input::default());
        least = least.min(s.flight.spin().normalize().x);
    }
    assert!(least < -0.5, "{least}");
}
