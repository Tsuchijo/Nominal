//! Power ports, emergency lights, mending copper and pushing off walls.
mod common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    beacon::LAMP,
    flight::Input,
    items::{Item, Offer},
    locker::TANK,
    modules::{item, Shape},
    pack::Pack,
    parts::{Design, PRESETS},
    sim::{Sim, Tool},
    weld::SPOOL,
};
const PLAIN: &str =
    "BRIDGE 0 0 0 0\nLIFE_SUPPORT 0 0 1 0\nREACTOR 0 0 2 0\nHUB 0 0 3 0\nENGINE 0 0 4 0\n";
fn ship(text: &str) -> Sim {
    let mut s = supplied(Sim::from_design(&Design::from_text(text).unwrap()));
    for h in &mut s.hatches {
        h.closing = true;
    }
    run(&mut s, 60, Input::default());
    s
}
fn run(s: &mut Sim, n: usize, i: Input) {
    s.crew.suited = true;
    for _ in 0..n {
        s.crew.tank = TANK;
        s.step(i);
    }
}
fn look(s: &mut Sim, p: Vec3) {
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (p - s.pos).normalize());
}
fn hold(axes: Vec3, brake: bool) -> Input {
    Input {
        axes,
        brake,
        ..Default::default()
    }
}
#[test]
fn rooms_have_an_emergency_light() {
    for (name, text) in PRESETS {
        let d = Design::from_text(text).unwrap();
        let s = Sim::from_design(&d);
        for (i, part) in d.parts.iter().enumerate() {
            let m = part.module;
            if !m.walkable || m.shape == Shape::Hangar {
                continue;
            }
            let lamps = s.ship.beacons.iter();
            let n = lamps.filter(|b| s.ship.tiles[b.0] as usize == i).count();
            assert!(n > 0, "{name} {} has no emergency light", m.id);
        }
        for (_, c) in &s.ship.beacons {
            assert_eq!(s.hull.get(*c), LAMP);
        }
        assert!(s.ship.pods.iter().all(|p| p.connected), "{name}");
        assert!(s.flashing().is_empty(), "{name} starts in alarm");
    }
}
#[test]
fn ports_are_live_while_their_room_has_power() {
    // One in the hub and one in the reactor room, which has a battery.
    let mut s = ship(&format!(
        "{PLAIN}@POWER_PORT 0 0 3 starboard 8 0\n@POWER_PORT 0 0 2 port 8 0\n"
    ));
    let ports: Vec<usize> = (0..s.ship.pods.len())
        .filter(|i| s.ship.pods[*i].system == nominal::modules::System::Socket)
        .collect();
    let [hub, reactor] = ports[..] else {
        panic!("{ports:?}")
    };
    s.pos = s.ship.pods[3].center + 0.5;
    let to = s.ship.pods[hub].center;
    look(&mut s, to);
    assert_eq!(s.aimed_socket(), Some(hub));
    assert!(s.socket_live(hub) && s.socket_live(reactor));
    s.ship.tripped = true;
    assert!(!s.socket_live(hub) && s.socket_live(reactor));
    s.ship.reset();
    // Both have a wire of their own, and cutting one leaves the other.
    for port in [hub, reactor] {
        assert!(s.ship.pods[port].wired);
    }
    let whole = s.hull.cells.clone();
    let c = s.ship.pods[hub].mount.feed.0.as_vec3() + 0.5;
    s.hull.cut(c, c + 0.1, 1.2);
    s.fracture();
    assert!(!s.socket_live(hub) && s.socket_live(reactor));
    assert!(s.ship.pods[3].connected, "the room itself is fine");
    s.tool = Tool::Weld;
    s.pos = s.ship.pods[3].center + 0.5;
    look(&mut s, c);
    let fix = Input {
        trigger: true,
        ..hold(Vec3::ZERO, true)
    };
    run(&mut s, 60 * 5, fix);
    run(&mut s, 1, Input::default());
    assert!(s.socket_live(hub), "{}", s.message);
    let copper = |v: &[u8]| v.iter().filter(|m| **m == 9).count();
    assert_eq!(copper(&s.hull.cells), copper(&whole));
    s.hull.cut(to, to + 0.1, 5.);
    s.fracture();
    assert_eq!(s.aimed_socket(), None);
    assert!(!s.socket_live(hub));
}
/// Whether the lights of a pod come on at some point in a second.
fn flashes(s: &mut Sim, pod: usize) -> (bool, bool) {
    let (mut on, mut off) = (false, false);
    for _ in 0..60 {
        run(s, 1, Input::default());
        let lit = s.flashing();
        let lit = lit.iter().any(|t| s.ship.tiles[*t] as usize == pod);
        on |= lit;
        off |= !lit;
    }
    (on, off)
}
#[test]
fn emergency_lights_flash_for_trouble() {
    let mut s = ship(PLAIN);
    assert_eq!(flashes(&mut s, 3), (false, true));
    s.ship.tripped = true;
    assert_eq!(flashes(&mut s, 3), (true, true));
    s.ship.reset();
    assert_eq!(flashes(&mut s, 3), (false, true));
    // A leak only concerns that room.
    let c = s.ship.pods[3].center + 0.5;
    s.hull.cut(c + Vec3::X * 10., c + Vec3::X * 34., 5.);
    s.fracture();
    assert_eq!(flashes(&mut s, 3), (true, true));
    assert_eq!(flashes(&mut s, 0), (false, true));
    // A light that has been shot away stays dark.
    let at = s.ship.beacons.iter();
    let at = at.filter(|b| s.ship.tiles[b.0] == 3).map(|b| b.1);
    let at: Vec<_> = at.collect();
    for c in at {
        let c = c.as_vec3() + 0.5;
        s.hull.cut(c, c + 0.1, 3.);
    }
    s.fracture();
    assert_eq!(flashes(&mut s, 3), (false, true));
}
#[test]
fn the_repair_tool_restores_a_cut_trunk() {
    let mut s = ship(PLAIN);
    let whole = s.hull.cells.clone();
    let c = s.ship.pods[3].center.floor() + 0.5;
    let at = c + Vec3::new(0., -22., -8.);
    s.hull.cut(at - Vec3::Z * 3., at + Vec3::Z * 3., 4.);
    s.fracture();
    assert!(!s.ship.pods[4].connected);
    s.pos = c + Vec3::Y * 4.;
    look(&mut s, at);
    let place = s.pos;
    let work = |s: &mut Sim, n: usize| {
        s.tool = Tool::Weld;
        for _ in 0..n {
            s.pos = place;
            s.velocity = Vec3::ZERO;
            run(
                s,
                1,
                Input {
                    trigger: true,
                    brake: true,
                    ..Default::default()
                },
            );
        }
        run(s, 1, Input::default());
    };
    // Copper is free, even without plate.
    let mut free = ship(PLAIN);
    free.hull.cut(at - Vec3::Z * 3., at + Vec3::Z * 3., 4.);
    free.fracture();
    free.pos = place;
    look(&mut free, at);
    free.weld.wire_use = 0;
    work(&mut free, 60 * 40);
    assert!(free.ship.pods[4].connected, "{}", free.message);
    assert_eq!(free.weld.wire, SPOOL);
    let left = |s: &Sim| {
        let pairs = s.hull.cells.iter().zip(&whole);
        pairs.filter(|(a, b)| a != b).count()
    };
    assert!(left(&free) > 0, "the floor takes plate");
    // Or it can take wire, which is separate from the plate.
    s.back = Some(Pack::plate());
    s.weld.wire_use = 1;
    s.weld.wire = 10;
    work(&mut s, 60 * 40);
    assert_eq!(s.weld.wire, 0);
    assert!(s.back.unwrap().left < nominal::pack::FULL && !s.ship.pods[4].connected);
    s.belt[0] = Some(Tool::Weld);
    s.tool = Tool::Hands;
    s.items.push(Item::new(item("WIRE").unwrap(), s.pos));
    s.carry = Some(s.items.len() - 1);
    // Nothing nearer to put it in than the tool.
    s.slots.clear();
    assert_eq!(s.offer(), Some(Offer::Rewire));
    s.handle();
    assert_eq!(s.weld.wire, SPOOL);
    work(&mut s, 60 * 30);
    assert!(s.ship.pods[4].connected, "{}", s.message);
    assert!(s.weld.wire > 0 && s.weld.wire < SPOOL);
    assert_eq!(left(&s), 0);
}
/// In the hub, holding on to its left wall and looking across.
fn braced() -> Sim {
    let mut s = ship(PLAIN);
    s.pos = s.ship.pods[3].center + Vec3::new(0.5, 0.5, 0.5);
    for _ in 0..400 {
        run(&mut s, 1, hold(Vec3::NEG_X, false));
    }
    s.head = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    run(&mut s, 30, hold(Vec3::ZERO, true));
    assert!(s.braced());
    s
}
#[test]
fn pushing_off_a_wall_goes_straight_without_jets() {
    let mut s = braced();
    let from = s.pos;
    run(&mut s, 1, hold(Vec3::Y, true));
    assert!(s.coasting());
    let v = s.velocity;
    assert!(v.x > 40. && v.x > v.length() * 0.999, "{v}");
    // Letting go of the keys does not slow it down, as the jets would.
    run(&mut s, 12, Input::default());
    assert!(s.velocity.distance(v) < 0.5, "{} {v}", s.velocity);
    let gone = s.pos - from;
    assert!(gone.x > 8. && gone.yz_len() < 0.2, "{gone}");
    // Any key catches the drift.
    run(&mut s, 40, hold(Vec3::ZERO, true));
    assert!(!s.coasting() && s.velocity.length() < 5.);
    // The wall on the far side does too.
    let mut s = braced();
    run(&mut s, 1, hold(Vec3::Y, true));
    run(&mut s, 120, Input::default());
    assert!(!s.coasting());
    assert!(s.velocity.length() < 1., "{}", s.velocity);
}
#[test]
fn nobody_pushes_off_through_a_wall_or_from_nothing() {
    let mut s = braced();
    s.head = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    run(&mut s, 1, hold(Vec3::Y, true));
    assert!(!s.coasting());
    let mut s = ship(PLAIN);
    s.pos = s.ship.pods[3].center + 0.5;
    run(&mut s, 5, hold(Vec3::Y, true));
    assert!(!s.coasting());
}
trait Across {
    fn yz_len(self) -> f32;
}
impl Across for Vec3 {
    fn yz_len(self) -> f32 {
        self.with_x(0.).length()
    }
}
