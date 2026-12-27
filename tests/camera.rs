//! The bridge in the middle of the ship, and the cameras its pilot flies by.
mod common;
use common::supplied;
use glam::{IVec3, Quat, Vec3};
use nominal::{
    camera::{MATERIAL, SCREENS},
    coop::Action,
    flight::Input,
    modules::System,
    parts::{Design, Part, PRESETS, SIDES},
    ship::Role,
    sim::{Mode, Sim},
    track::Target,
};
fn preset(name: &str) -> Sim {
    let text = PRESETS.iter().find(|p| p.0 == name).unwrap().1;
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
/// Pick the camera that faces a side.
fn watch(s: &mut Sim, side: IVec3) -> usize {
    let all = s.cameras();
    let n = all.iter().position(|&i| s.ship.pods[i].facing == side);
    let n = n.expect("a camera on that side");
    s.act(Action::Draw(n as u8 + 1));
    assert_eq!(s.watching(), Some(all[n]));
    all[n]
}
/// Every example ship can see all round, from outside its hull, past itself.
#[test]
fn cameras_cover_every_side() {
    for (name, _) in PRESETS {
        let mut s = preset(name);
        fly(&mut s);
        assert_eq!(s.cameras().len(), 6, "{name}");
        for (side, way) in SIDES {
            let i = watch(&mut s, way);
            assert!(s.on_air(i), "{name} {side}");
            let (eye, turn, _) = s.sight().unwrap();
            let ahead = turn * Vec3::NEG_Z;
            assert!(ahead.dot(way.as_vec3()) > 0.99, "{name} {side}");
            let clear = s.hull.pick_within(eye, ahead, 2000.).is_none();
            assert!(clear, "{name} {side} looks at its own hull");
        }
    }
}
/// The deck has a way out on every side, and none of them is blocked.
#[test]
fn every_side_of_the_bridge_opens() {
    let deck = Design::from_text("COMMAND_DECK 0 0 0 0").unwrap();
    let doors = [
        ([0, 0, -1], IVec3::Z),
        ([-1, 0, 0], IVec3::X),
        ([-1, 0, 1], IVec3::X),
        ([2, 0, 1], IVec3::NEG_X),
        ([0, 0, 3], IVec3::NEG_Z),
        ([1, 0, 3], IVec3::NEG_Z),
        ([0, 1, 1], IVec3::NEG_Y),
        ([1, 1, 1], IVec3::NEG_Y),
        ([0, -1, 1], IVec3::Y),
        ([1, -1, 1], IVec3::Y),
    ];
    for (at, way) in doors {
        let mut d = deck.clone();
        let hub = Part::new("HUB", at, 0);
        assert_eq!(d.fits(hub), Ok(()), "{at:?}");
        d.parts.push(hub);
        let mut s = Sim::from_design(&d);
        for h in s.hatches.iter_mut().filter(|h| !h.outer) {
            h.closing = false;
        }
        step(&mut s, 60, Input::default());
        let hub = s.ship.pods.iter().position(|p| p.spec.name == "HUB");
        s.pos = s.ship.pods[hub.unwrap()].center;
        s.head = Quat::IDENTITY;
        let axes = way.as_vec3();
        let push = Input {
            axes,
            ..Default::default()
        };
        for _ in 0..60 * 20 {
            if s.bay() == Some(0) {
                break;
            }
            s.step(push);
        }
        assert_eq!(s.bay(), Some(0), "{at:?} stopped at {}", s.pos);
    }
}
/// Keys pick a camera, and so does a click. There is nothing on the others.
#[test]
fn keys_and_clicks_change_the_feed() {
    let mut s = preset("GUNSHIP");
    fly(&mut s);
    assert_eq!(s.camera, 0);
    for n in [3, 6, 1] {
        s.act(Action::Draw(n));
        assert_eq!(s.camera, n as usize - 1);
    }
    for n in 1..=6 {
        s.act(Action::Primary);
        assert_eq!(s.camera, n % 6);
    }
    let m = s.monitors().unwrap();
    assert_eq!(m.len(), SCREENS);
    for m in m {
        let mid = m.corner + m.across * m.size.x * 0.5 + m.down * m.size.y * 0.5;
        let seat = s.ship.pods[0].mount.seat;
        let far = mid.distance(seat) + 4.;
        let hit = s.hull.pick_within(seat, (mid - seat).normalize(), far);
        assert_eq!(
            hit.map(|h| s
                .hull
                .get((h + (mid - seat).normalize() * 0.01).floor().as_ivec3())),
            Some(MATERIAL)
        );
    }
}
/// With a side camera up, the controls follow what is on the screen.
#[test]
fn a_side_camera_flies_a_broadside() {
    let mut s = preset("GUNSHIP");
    s.other = None;
    fly(&mut s);
    watch(&mut s, IVec3::X);
    let ahead = Input {
        axes: Vec3::NEG_Z,
        ..Default::default()
    };
    step(&mut s, 60, ahead);
    let v = s.flight.velocity;
    assert!(v.x > 0. && v.x > v.length() * 0.9, "{v}");

    let mut s = preset("GUNSHIP");
    fly(&mut s);
    s.other.as_mut().unwrap().autopilot = false;
    watch(&mut s, IVec3::X);
    let to = |s: &Sim| (s.other.as_ref().unwrap().flight.pos - s.flight.pos).normalize();
    // Straight off the starboard side, with the bow well away from it.
    s.flight.attitude = Quat::from_rotation_arc(Vec3::X, to(&s));
    s.act(Action::Lock);
    assert_eq!(s.lock, Some(Target::Ship), "{}", s.message);
    s.act(Action::Follow);
    s.other.as_mut().unwrap().flight.velocity = Vec3::new(0., 3., 6.);
    step(&mut s, 60 * 20, Input::default());
    let side = s.flight.attitude * Vec3::X;
    let off = side.angle_between(to(&s));
    assert!(off < 0.08, "{off}");
}
/// Lose one, and only that picture goes.
#[test]
fn a_lost_camera_takes_only_its_own_picture() {
    let mut s = preset("GUNSHIP");
    s.other = None;
    fly(&mut s);
    let i = watch(&mut s, IVec3::X);
    let at = s.ship.pods[i].center;
    s.hull.cut(at, at, 12.);
    s.fracture();
    step(&mut s, 2, Input::default());
    assert!(!s.on_air(i));
    assert!(s.sight().is_none(), "no signal");
    s.act(Action::Draw(1));
    assert!(s.sight().is_some(), "the others still work");
}
#[test]
fn no_launch_without_a_camera() {
    let mut d = Design::from_text(PRESETS[0].1).unwrap();
    d.gear.retain(|g| g.module.system != System::Camera);
    assert_eq!(d.ready(), Err("ADD A CAMERA SO THE PILOT CAN SEE"));
}
