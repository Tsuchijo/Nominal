//! Life support refilling rooms through pipes along the ceiling.
mod common;
use common::supplied;
use glam::{IVec3, Quat, Vec3};
use nominal::{
    flight::Input,
    life::{Supply, BAND, PIPE},
    modules::System,
    parts::{Design, Part, HULLS},
    ship::Device,
    sim::Sim,
};
const LINE: &str =
    "BRIDGE 0 0 0 0\nLIFE_SUPPORT 0 0 1 0\nREACTOR 0 0 2 0\nHALLWAY 0 0 3 0\nENGINE 0 0 4 0\n";
fn ship(text: &str) -> Sim {
    let mut s = supplied(Sim::from_design(
        &Design::from_text(text).expect("valid ship"),
    ));
    for h in &mut s.hatches {
        h.closing = true;
    }
    step(&mut s, 60);
    s
}
fn step(s: &mut Sim, n: usize) {
    let place = s.pos;
    for _ in 0..n {
        s.step(Input::default());
        s.pos = place;
        s.velocity = Vec3::ZERO;
    }
}
fn air(s: &Sim, pod: usize) -> f32 {
    s.cabin.as_ref().unwrap().air.pressure(pod)
}
fn supply(s: &Sim, pod: usize) -> Supply {
    s.valves().iter().find(|v| v.pod == pod).unwrap().supply
}
fn cut(s: &mut Sim, pod: usize, radius: f32) {
    let c = s.ship.pods[pod].center + 0.5;
    s.hull.cut(c + Vec3::X * 10., c + Vec3::X * 34., radius);
    s.fracture();
}
/// Put back everything that was cut.
fn mend(s: &mut Sim) {
    let plan = Sim::from_design(s.design.as_ref().unwrap()).hull;
    for (i, m) in plan.cells.iter().enumerate() {
        // Hatches have moved since.
        if *m != 0 && s.hull.cells[i] == 0 {
            let b = nominal::brick_origin(i / nominal::CELLS);
            let k = (i % nominal::CELLS) as i32;
            let p = b + glam::IVec3::new(k % 8, k / 8 % 8, k / 64);
            s.hull.set(p, *m);
        }
    }
    s.survey();
}
#[test]
fn an_empty_room_fills_again() {
    let mut s = ship(LINE);
    cut(&mut s, 0, 9.);
    s.cabin.as_mut().unwrap().air.settings.large.seconds = 5.;
    step(&mut s, 60 * 20);
    assert_eq!(supply(&s, 0), Supply::Fault);
    let low = air(&s, 0);
    assert!(low < 0.1);
    mend(&mut s);
    let filled = (0..60 * 600).any(|_| {
        step(&mut s, 1);
        air(&s, 0) > 0.1999
    });
    assert!(filled, "{low} to {}", air(&s, 0));
}
#[test]
fn a_shut_valve_stops_the_supply() {
    let mut s = ship(LINE);
    cut(&mut s, 2, 2.);
    step(&mut s, 60 * 5);
    assert_eq!(supply(&s, 2), Supply::Leaking);
    touch(&mut s, 2);
    assert!(!s.cabin.as_ref().unwrap().valves[2], "{}", s.message);
    let before = air(&s, 2);
    step(&mut s, 60 * 30);
    assert!(air(&s, 2) < before);
    assert!(air(&s, 0) > 0.199);
    touch(&mut s, 2);
    assert!(s.cabin.as_ref().unwrap().valves[2]);
}
/// Stand at the panel and press the row for a pod.
fn touch(s: &mut Sim, pod: usize) {
    let plant = s
        .ship
        .pods
        .iter()
        .position(|p| p.system == System::LifeSupport)
        .unwrap();
    let row = s.valves().iter().position(|v| v.pod == pod).unwrap();
    let p = s.ship.pods[plant].mount.panel.unwrap();
    let to = p.corner + p.across * 12. + p.down * (nominal::life::TOP as f32 + row as f32 + 0.5);
    let place = (s.pos, s.head);
    s.pos = to + p.normal() * 20.;
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, -p.normal());
    s.click();
    (s.pos, s.head) = place;
}
#[test]
fn alarm_when_it_stops() {
    let mut s = ship(LINE);
    assert_eq!(s.alarm(), None);
    let off = |s: &mut Sim, on: bool| {
        let c = s.ship.circuits.iter_mut();
        for c in c.filter(|c| c.device == Device::LifeSupport) {
            c.requested = on;
        }
    };
    off(&mut s, false);
    step(&mut s, 2);
    assert_eq!(s.alarm(), Some("SWITCHED OFF"));
    // Air already aboard stays, but nothing replaces what is lost.
    step(&mut s, 60 * 30);
    assert!(air(&s, 0) > 0.199);
    cut(&mut s, 0, 9.);
    step(&mut s, 60 * 16);
    mend(&mut s);
    let left = air(&s, 0);
    assert!(left < 0.19);
    step(&mut s, 60 * 30);
    assert!(air(&s, 0) <= left);
    off(&mut s, true);
    step(&mut s, 2);
    assert_eq!(s.alarm(), None);
    s.ship.tripped = true;
    step(&mut s, 2);
    assert_eq!(s.alarm(), Some("NO POWER"));
    s.ship.reset();
    step(&mut s, 2);
    let c = s.ship.pods[1].mount.console.unwrap().as_vec3() + 0.5;
    s.hull.cut(c, c + Vec3::Y * 0.1, 3.);
    s.fracture();
    step(&mut s, 2);
    assert_eq!(s.alarm(), Some("DAMAGED"));
    // Ships without a plant have nothing to sound.
    let s = ship("BRIDGE 0 0 0 0\nREACTOR 0 0 1 0\nENGINE 0 0 2 0\n");
    assert_eq!(s.alarm(), None);
}
fn is_pipe(s: &Sim, p: IVec3) -> bool {
    matches!(s.hull.get(p), PIPE | BAND)
}
fn cut_off(s: &Sim) -> Vec<usize> {
    let all = s.valves().into_iter();
    all.filter(|v| v.supply == Supply::Cut)
        .map(|v| v.pod)
        .collect()
}
/// Break the pipe in the reactor's room, and in the door frame behind it.
#[test]
fn a_broken_pipe_cuts_off_what_is_beyond() {
    for z in [28., 32.] {
        let mut s = ship(LINE);
        assert!(cut_off(&s).is_empty());
        let c = s.ship.pods[2].center.floor() + Vec3::new(0.5, 23.5, z + 0.5);
        assert!(is_pipe(&s, c.floor().as_ivec3()));
        // The floor has nothing to do with it.
        let low = c - Vec3::Y * 45.;
        s.hull.cut(low, low + Vec3::Z * 0.1, 4.);
        s.fracture();
        step(&mut s, 2);
        assert!(cut_off(&s).is_empty());
        s.ship.reset();
        mend(&mut s);
        s.hull.cut(c, c + Vec3::Z * 0.1, 3.);
        s.fracture();
        step(&mut s, 2);
        assert_eq!(cut_off(&s), [3, 4]);
        mend(&mut s);
        step(&mut s, 2);
        assert!(cut_off(&s).is_empty());
    }
}
/// Foam holds air in, but does not carry it.
#[test]
fn foam_does_not_mend_a_pipe() {
    let mut s = ship(LINE);
    let c = s.ship.pods[3].center.floor().as_ivec3() + IVec3::new(0, 23, 0);
    for p in (-2..=2).flat_map(|x| (-2..=2).map(move |y| c + IVec3::new(x, y, 0))) {
        s.hull.set(p, 14);
    }
    s.survey();
    step(&mut s, 2);
    assert_eq!(cut_off(&s), [4]);
}
/// Pipes and copper cross without touching, on decks above each other too.
#[test]
#[ignore = "slow: run after changes to rooms, air pipes or the trunk"]
fn pipes_and_copper_keep_clear() {
    for module in nominal::modules::all().filter(|m| m.mount.is_none()) {
        for rot in 0..24 {
            for at in [[0, 0, 2], [0, 1, 1], [0, -1, 1], [0, -2, 1], [1, 0, 1]] {
                let mut d = Design::from_text(
                    "BRIDGE 0 0 -2 0\nREACTOR 0 0 -1 0\nLIFE_SUPPORT 0 0 0 0\nHUB 0 0 1 0\n",
                )
                .unwrap();
                let p = Part::new(module.id, at, rot);
                if d.fits(p).is_err() {
                    continue;
                }
                d.parts.push(p);
                let s = Sim::from_design(&d);
                let ship = &s.ship;
                assert!(ship.pods.iter().all(|p| p.connected), "{} {rot}", module.id);
                let net = |p: IVec3| is_pipe(&s, p);
                let mut seen: std::collections::HashSet<IVec3> = Default::default();
                let mut next = vec![(ship.pods[2].mount.air.0 + ship.pods[2].mount.air.1) / 2];
                while let Some(p) = next.pop() {
                    if net(p) && seen.insert(p) {
                        next.extend(IVec3::AXES.into_iter().flat_map(|a| [p + a, p - a]));
                    }
                }
                for p in &ship.pods {
                    let mid = (p.mount.air.0 + p.mount.air.1) / 2;
                    assert!(seen.contains(&mid), "{} {at:?} {rot}", module.id);
                }
            }
        }
    }
}
#[test]
fn every_example_ship_is_supplied_in_full() {
    let raider = include_str!("../ships/raider.txt");
    for (name, text) in HULLS.iter().map(|p| (p.0, p.1)).chain([("RAIDER", raider)]) {
        let s = ship(text);
        assert_eq!(s.alarm(), None, "{name}");
        for v in s.valves() {
            let pod = s.ship.pods[v.pod].spec.name;
            assert_eq!(v.supply, Supply::Good, "{name} {pod}");
        }
    }
}
#[test]
fn lines_meet_however_parts_are_turned() {
    let mut n = 0;
    for rot in 0..24 {
        for at in [[0, 0, 3], [0, 1, 2], [0, -1, 2], [1, 0, 2], [-1, 0, 2]] {
            let mut d =
                Design::from_text("BRIDGE 0 0 0 0\nLIFE_SUPPORT 0 0 1 0\nREACTOR 0 0 2 0\n")
                    .unwrap();
            let p = Part::new("HUB", at, rot);
            if d.fits(p).is_err() {
                continue;
            }
            d.parts.push(p);
            let mut s = Sim::from_design(&d);
            step(&mut s, 2);
            let v = s.valves().into_iter().find(|v| v.pod == 3).unwrap();
            assert_ne!(v.supply, Supply::Cut, "{at:?} {rot}");
            n += 1;
        }
    }
    assert!(n > 20, "{n}");
}
/// The raider's troubles are not ours, until we board it.
#[test]
fn the_other_ship_does_not_sound_our_alarm() {
    let mut s = ship(HULLS[0].1).with_raider();
    step(&mut s, 2);
    s.message.clear();
    // The deck would keep its own going on its battery.
    s.visit(|s| {
        s.ship.tripped = true;
        s.ship.pods.iter_mut().for_each(|p| p.charge = 0.);
    });
    step(&mut s, 2);
    assert_eq!(s.alarm(), None);
    assert!(!s.message.contains("LIFE SUPPORT"), "{}", s.message);
    s.visit(|s| assert_eq!(s.alarm(), Some("NO POWER")));
}
/// The slice of a doorway that the hatch slides through has air like the rest.
#[test]
fn doorways_have_air() {
    let raider = include_str!("../ships/raider.txt");
    for (name, text) in HULLS.iter().map(|p| (p.0, p.1)).chain([("RAIDER", raider)]) {
        let mut s = ship(text);
        for h in s.hatches.iter_mut().filter(|h| !h.outer) {
            h.closing = false;
        }
        step(&mut s, 60);
        let doors: Vec<_> = s.hatches.iter().filter(|h| !h.outer).collect();
        let mut spots = Vec::new();
        for h in doors {
            for (a, b) in [(0., 0.), (10., -8.), (-12., 6.)] {
                for k in -40..=40 {
                    let mut p = Vec3::splat(0.5);
                    p[h.axis] += k as f32 * 0.25;
                    p[(h.axis + 1) % 3] += a;
                    p[(h.axis + 2) % 3] += b;
                    spots.push(h.center.as_vec3() + p);
                }
            }
        }
        for p in spots {
            // Some of these are inside furniture.
            if s.hull.get(p.floor().as_ivec3()) != 0 {
                continue;
            }
            s.pos = p;
            assert!(s.pressure().unwrap() > 0.19, "{name} no air at {p}");
            assert!(s.breathable());
        }
    }
}
/// Rooms that hold air have a vent, which hangs on the pipe and leaves it whole.
#[test]
fn rooms_with_air_have_vents() {
    let (mut none, mut tried) = (Vec::new(), 0);
    for m in nominal::modules::all().filter(|m| m.mount.is_none()) {
        // Docked wherever it fits, since some rooms are open on their own.
        let text = "BRIDGE 0 0 -2 0\nREACTOR 0 0 -1 0\nLIFE_SUPPORT 0 0 0 0\nHUB 0 0 1 0\n";
        let mut d = Design::from_text(text).unwrap();
        let spots = [[0, 0, 2], [0, 1, 1], [0, -1, 1], [1, 0, 1], [-1, 0, 1]];
        let mut parts = spots.map(|at| Part::new(m.id, at, 0)).into_iter();
        let Some(part) = parts.find(|p| d.fits(*p).is_ok()) else {
            continue;
        };
        d.parts.push(part);
        let mut s = Sim::from_design(&d);
        let vents: Vec<_> = s.ship.vents.iter().filter(|v| v.0 == 4).copied().collect();
        // An open hallway still has one, for when something is docked to it.
        if !m.walkable || m.shape == nominal::modules::Shape::Hangar {
            assert!(vents.is_empty(), "{}", m.id);
            continue;
        }
        tried += 1;
        if vents.is_empty() {
            none.push(m.id);
        }
        for (_, p) in vents {
            assert_ne!(s.hull.get(p), 0);
            assert_eq!(s.hull.get(p - IVec3::Y), 0, "{} is blocked", m.id);
            let c = nominal::parts::middle(p.div_euclid(IVec3::splat(64)));
            assert!(is_pipe(&s, p.with_y(c.y + 23)), "{}", m.id);
        }
        s.fracture();
        assert!(s.debris.bodies.is_empty(), "loose in {}", m.id);
    }
    assert!(tried > 20, "{tried}");
    // The pipe is behind the ladder walls there.
    assert_eq!(none, ["SHAFT"]);
}
