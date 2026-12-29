//! Pointing the ship, locking on, the command deck and its lockers.
mod common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    coop::Action,
    flight::Input,
    items::Offer,
    parts::{Design, HULLS},
    ship::{Device, Role},
    sim::{Mode, Sim, Tool},
    track::Target,
};
fn preset(name: &str) -> Sim {
    let text = HULLS.iter().find(|p| p.0 == name).unwrap().1;
    supplied(Sim::from_design(&Design::from_text(text).expect("valid ship")).with_raider())
}
fn fly(s: &mut Sim) {
    s.mode = Mode::Console(Role::Bridge);
    s.pos = s.ship.pods[0].mount.seat;
    s.head = Quat::IDENTITY;
}
fn step(s: &mut Sim, n: usize, i: Input) {
    for _ in 0..n {
        s.step(i)
    }
}
fn turn(x: f32, y: f32) -> Input {
    Input {
        turn: [x, y],
        ..Default::default()
    }
}
fn look(s: &mut Sim, p: Vec3) {
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (p - s.pos).normalize());
}
fn nose(s: &Sim) -> Vec3 {
    s.flight.attitude * Vec3::NEG_Z
}
/// Every example ship turns to where the mouse points, stops there and stays.
#[test]
fn the_nose_goes_where_you_point() {
    for (name, _) in HULLS {
        for [x, y] in [[0.4, 0.], [-0.1, 0.35]] {
            let mut s = preset(name);
            fly(&mut s);
            step(&mut s, 10, turn(x / 10., y / 10.));
            let goal = s.flight.goal.expect("a heading") * Vec3::NEG_Z;
            assert!(goal.angle_between(Vec3::NEG_Z) > 0.3, "{name}");
            let (mut over, mut ticks) = (0f32, None);
            let side = goal.cross(Vec3::NEG_Z).cross(goal).normalize();
            for t in 0..60 * 60 {
                s.step(Input::default());
                over = over.max(-nose(&s).dot(side));
                let off = nose(&s).angle_between(goal);
                if off < 0.01 && s.flight.omega.length() < 0.01 {
                    ticks = ticks.or(Some(t));
                }
            }
            println!("{name} {x} {y}: {ticks:?} ticks, over by {over:.4}");
            assert!(ticks.is_some(), "{name} {ticks:?}");
            assert!(over < 0.03, "{name} overshoots by {over}");
            assert!(nose(&s).angle_between(goal) < 0.01, "{name} wandered off");
            let before = s.flight.velocity;
            step(&mut s, 600, Input::default());
            let crept = s.flight.velocity.distance(before);
            assert!(crept < 0.01, "{name} creeps {crept}");
        }
    }
}
/// Rolling stops when the key comes up, and the mark never leaves the window.
#[test]
fn steering_stops_when_you_do() {
    for mut s in [preset("GUNSHIP"), Sim::default()] {
        fly(&mut s);
        let roll = Input {
            roll: 1.,
            ..Default::default()
        };
        step(&mut s, 60, roll);
        assert!(s.flight.spin().z > 0.);
        step(&mut s, 60 * 60, Input::default());
        assert!(s.flight.omega.length() < 0.005, "{}", s.flight.omega);
        step(&mut s, 60, turn(0.2, 0.));
        let lead = s.flight.attitude.angle_between(s.flight.goal.unwrap());
        assert!(lead < 0.52, "{lead}");
    }
}
/// Coasting stays Newtonian. X and damping work against the stars or a lock.
#[test]
fn drift_is_yours_to_keep_or_kill() {
    let mut s = preset("GUNSHIP");
    fly(&mut s);
    s.flight.velocity = Vec3::new(1.5, 0., -2.);
    step(&mut s, 300, Input::default());
    assert!(s.flight.velocity.distance(Vec3::new(1.5, 0., -2.)) < 0.05);
    // Damping stops the sideways part while W keeps pushing forward.
    s.flight.damp = true;
    let ahead = Input {
        axes: Vec3::NEG_Z,
        ..Default::default()
    };
    for _ in 0..60 * 60 {
        step(&mut s, 1, ahead);
        if s.flight.velocity.x.abs() < 0.03 && s.flight.velocity.z < -3. {
            break;
        }
    }
    assert!(s.flight.velocity.x.abs() < 0.05, "{}", s.flight.velocity);
    assert!(s.flight.velocity.z < -2.);
    s.flight.damp = false;
    // Braking leaves the mouse free to steer.
    let brake = Input {
        brake: true,
        ..turn(0.002, 0.)
    };
    step(&mut s, 60, brake);
    assert!(s.flight.omega.length() > 0.);
    step(
        &mut s,
        60 * 180,
        Input {
            brake: true,
            ..Default::default()
        },
    );
    assert!(s.flight.velocity.length() < 0.05, "{}", s.flight.velocity);
}
/// Free spin is the old way: spin stays, even after leaving the helm.
#[test]
fn free_spin_keeps_turning() {
    let mut s = preset("SCOUT");
    fly(&mut s);
    s.flight.set_free(true);
    step(&mut s, 40, turn(0.01, 0.));
    step(&mut s, 120, Input::default());
    let rate = s.flight.omega.length();
    assert!(rate > 0.);
    s.use_station();
    step(&mut s, 300, Input::default());
    assert!((s.flight.omega.length() - rate).abs() < 0.03);
    // Back to pointing, and it comes to rest.
    fly(&mut s);
    s.flight.set_free(false);
    step(&mut s, 60 * 60, Input::default());
    assert!(s.flight.omega.length() < 0.005);
}
/// Lose the computer and the pilot is back on bare controls.
#[test]
fn pointing_needs_guidance() {
    let mut s = preset("SCOUT");
    fly(&mut s);
    for c in &mut s.ship.circuits {
        c.requested &= c.device != Device::Guidance;
    }
    step(&mut s, 2, Input::default());
    step(&mut s, 30, turn(0.01, 0.));
    step(&mut s, 60, Input::default());
    let rate = s.flight.omega.length();
    assert!(rate > 0.);
    step(&mut s, 300, Input::default());
    assert!(s.flight.omega.length() > rate * 0.8);
    s.lock_on();
    assert_eq!(s.lock, None);
}
/// Nothing is locked until someone looks at it. Then it is tracked wherever it goes.
#[test]
fn look_to_lock_then_track() {
    let mut s = preset("GUNSHIP");
    fly(&mut s);
    // The pilot sees through the camera, whichever way the ship is turned.
    let to = (s.other.as_ref().unwrap().flight.pos - s.flight.pos).normalize();
    s.flight.attitude = Quat::from_rotation_arc(Vec3::NEG_Z, -to);
    s.lock_on();
    assert_eq!(s.lock, None, "{}", s.message);
    s.flight.attitude = Quat::from_rotation_arc(Vec3::NEG_Z, to);
    s.lock_on();
    assert_eq!(s.lock, Some(Target::Ship(1)));
    let o = s.other.as_mut().unwrap();
    o.autopilot = false;
    o.flight.velocity = Vec3::new(0., 3., 6.);
    s.toggle_follow();
    // The nose keeps up, at the helm or away from it.
    for t in 0..60 * 25 {
        if t == 60 * 12 {
            s.use_station();
            assert_eq!(s.mode, Mode::Suit);
        }
        s.step(Input::default());
    }
    let b = s.locked().unwrap();
    let to = (s.other.as_ref().unwrap().flight.pos - s.flight.pos).normalize();
    assert!(
        nose(&s).angle_between(to) < 0.06,
        "{}",
        nose(&s).angle_between(to)
    );
    assert!((b.velocity - Vec3::new(0., 3., 6.)).length() < 0.1);
    // The mouse takes over, and T lets go.
    fly(&mut s);
    s.step(turn(0.01, 0.));
    assert!(!s.follow);
    s.lock_on();
    assert_eq!(s.lock, None);
}
#[test]
fn wreckage_and_lost_freight_show_up() {
    let mut s = preset("GUNSHIP");
    fly(&mut s);
    assert_eq!(s.contacts().len(), 1);
    let seam = *s
        .ship
        .seams
        .iter()
        .find(|m| {
            let c = (m.aim.0 + m.aim.1) * 0.5;
            let pod = s.ship.tile_pod(c - Vec3::X * 20.);
            pod.is_some_and(|p| s.ship.pods[p].spec.name == "AIRLOCK")
        })
        .unwrap();
    s.hull.rect(seam.cut.0.into(), seam.cut.1.into(), 0);
    s.fracture();
    let i = s.items.iter().position(|i| i.spec().id == "AMMO").unwrap();
    s.items[i].slot = None;
    s.items[i].pos = s.flight.pivot + Vec3::Y * 300.;
    s.items[i].velocity = Vec3::Y * 20.;
    let all = s.contacts();
    let wreck = all
        .iter()
        .find(|b| matches!(b.target, Target::Wreck(_)))
        .unwrap();
    let box_ = all
        .iter()
        .find(|b| matches!(b.target, Target::Item(_)))
        .unwrap();
    assert!((box_.range - 15.).abs() < 0.1 && (box_.closing + 1.).abs() < 0.1);
    // A lock ends when its target is gone.
    s.set_lock(Some(wreck.target));
    s.step(Input::default());
    assert!(s.locked().is_some());
    s.debris.bodies.clear();
    s.step(Input::default());
    assert_eq!(s.lock, None);
    assert_eq!(s.message, "CONTACT LOST");
}
/// Every ship but the old ones has the same deck: two seats, reachable from
/// where the crew starts, and a radar that picks what the helm is locked onto.
#[test]
fn the_deck_has_two_working_stations() {
    let mut s = preset("GUNSHIP");
    let mount = s.ship.pods[0].mount;
    let nav = mount.nav.unwrap();
    assert_eq!(s.bay(), Some(0));
    // The captain's chair takes you to the helm from the side.
    look(&mut s, mount.seat + Vec3::new(-9., -10., 2.));
    assert_eq!(s.focus(), Some(Role::Bridge));
    s.click();
    assert_eq!(s.mode, Mode::Console(Role::Bridge));
    s.click();
    assert_eq!(
        s.mode,
        Mode::Console(Role::Bridge),
        "a click does not get up"
    );
    s.use_station();
    s.pos = nav.seat + Vec3::new(-2., 4., 28.);
    look(&mut s, nav.seat + Vec3::new(-6., -5., 5.));
    assert_eq!(s.focus(), Some(Role::Nav));
    s.click();
    assert_eq!(s.mode, Mode::Console(Role::Nav));
    assert_eq!(s.pos, nav.seat);
    // Point at the raider on the disc, then at its line in the list.
    let all = s.contacts();
    let (_, tip, _) = s.plot(&all[0], &s.scope(&all)).unwrap();
    let list = nominal::track::LIST.0 as f32 + 0.5;
    for (u, v) in [(tip.x / 8., tip.y / 8.), (6., list)] {
        s.set_lock(None);
        let at = nav.panel.corner + nav.panel.across * u + nav.panel.down * v;
        let way = nav.facing.inverse() * (at - s.pos).normalize();
        s.glance = [(-way.x).atan2(-way.z), way.y.asin()];
        s.step(Input::default());
        assert_eq!(s.radar_aim(), Some(Target::Ship(1)), "{u} {v}");
        s.click();
        assert_eq!(s.lock, Some(Target::Ship(1)));
    }
    // Smash the radar. The helm goes on working.
    s.hull
        .rect((nav.console - 2).into(), (nav.console + 2).into(), 0);
    s.survey();
    s.step(Input::default());
    assert_eq!(s.mode, Mode::Suit);
    assert!(s.ship.pods[0].terminal);
}
/// Walk from the captain's chair past the bunks and out of both aft doors.
#[test]
fn quarters_are_passable() {
    for side in [0., 64.] {
        let mut s = preset("GUNSHIP");
        for h in s.hatches.iter_mut().filter(|h| !h.outer) {
            h.closing = false;
        }
        step(&mut s, 60, Input::default());
        let o = s.ship.pods[0].center - Vec3::new(32., 0., 64.);
        s.pos = o + Vec3::new(side + if side == 0. { 5. } else { -5. }, 2., 70.);
        let room = |s: &Sim| s.bay().map(|b| s.ship.pods[b].spec.name);
        for _ in 0..60 * 20 {
            if room(&s) == Some("ROOM") {
                break;
            }
            s.step(Input {
                axes: Vec3::Z,
                ..Default::default()
            });
        }
        let room = room(&s);
        assert_eq!(room, Some("ROOM"), "{side}: {}", s.pos - o);
    }
}
#[test]
fn tools_go_in_the_lockers() {
    let mut s = preset("GUNSHIP");
    let used: Vec<_> = s.items.iter().filter_map(|i| i.slot).collect();
    let k = (0..s.slots.len())
        .find(|i| {
            s.ship.tile_pod(s.slots[*i].pos) == Some(0)
                && !used.contains(i)
                && s.slots[*i].size == nominal::modules::Size::Small
        })
        .expect("an empty locker");
    let at = s.slots[k].pos;
    let mid = s.ship.pods[0].center.x;
    s.pos = at + Vec3::X * (at.x - mid).signum() * 22.;
    look(&mut s, at);
    let n = s.items.len();
    s.act(Action::Spin);
    assert_eq!(s.items.len(), n, "nothing in hand to stow");
    s.belt[0] = Some(Tool::Laser);
    s.act(Action::Draw(2));
    assert_eq!(s.tool, Tool::Laser);
    s.act(Action::Spin);
    assert_eq!(s.items.len(), n + 1);
    assert_eq!(s.items[n].slot, Some(k), "{}", s.message);
    assert_eq!((s.tool, s.belt), (Tool::Hands, [None; 2]));
    s.act(Action::Draw(2));
    assert_eq!(s.tool, Tool::Hands, "it is in the locker");
    s.click();
    assert_eq!(s.belt, [Some(Tool::Laser), None], "{}", s.message);
    assert_eq!(s.tool, Tool::Hands, "hands stay free");
    assert_eq!(s.items.len(), n);
    // Ordinary things fit too.
    let i = s
        .items
        .iter()
        .position(|i| i.spec().id == "PLATES")
        .unwrap();
    s.items[i].slot = None;
    s.carry = Some(i);
    assert_eq!(s.offer(), Some(Offer::Stow(k)));
}
/// The same hand movement turns less when zoomed in, at the helm and at a gun.
#[test]
fn zoom_steadies_the_aim() {
    let mut s = preset("GUNSHIP");
    let k = s.guns.iter().position(|g| !g.tube()).unwrap();
    s.take_gun(k);
    step(&mut s, 2, Input::default());
    s.step(turn(0.1, 0.));
    let plain = s.guns[k].yaw;
    let wide = s.sight().unwrap().2;
    s.magnify(20.);
    step(&mut s, 60, Input::default());
    let power = s.power;
    assert!(power > 1.);
    assert!((s.sight().unwrap().2 * power - wide).abs() < 1e-4);
    s.step(turn(0.1, 0.));
    assert!(((s.guns[k].yaw - plain) / plain * power - 1.).abs() < 1e-2);
    // Getting up puts the view back.
    s.use_station();
    step(&mut s, 60, Input::default());
    assert_eq!((s.zoom, s.power), (1., 1.));
    // At the helm Shift is enough, and the mark stays in the narrower view.
    fly(&mut s);
    let hold = Input {
        fast: true,
        ..turn(0.2, 0.)
    };
    step(&mut s, 60, hold);
    let power = s.power;
    assert!(power > 1.);
    let lead = s.flight.attitude.angle_between(s.flight.goal.unwrap());
    assert!(lead > 0. && lead.tan() < s.sight().unwrap().2, "{lead}");
    step(&mut s, 60, Input::default());
    assert_eq!(s.power, 1.);
    // On foot Shift still means hurry.
    s.use_station();
    step(
        &mut s,
        30,
        Input {
            fast: true,
            ..Default::default()
        },
    );
    assert_eq!(s.power, 1.);
    s.snap_zoom();
    step(&mut s, 60, Input::default());
    assert_eq!(s.power, power);
}
