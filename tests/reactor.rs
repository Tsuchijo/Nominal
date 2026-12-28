//! The large reactor, two by two tiles with the vessel in the middle.
use glam::{IVec3, Vec3};
use nominal::{
    modules::{Stat, System},
    parts::{Design, Part},
    ship::Role,
    sim::Sim,
};
const SHIP: &str = "BRIDGE 0 0 0 0\nREACTOR_LARGE 0 0 1 0\nENGINE 0 0 3 0\nLIFE_SUPPORT 1 0 3 0\n";
fn ship(text: &str) -> (Sim, usize) {
    let s = Sim::from_design(&Design::from_text(text).unwrap());
    let i = s.ship.pods.iter().position(|p| p.system == System::Reactor);
    (s, i.unwrap())
}
#[test]
fn it_powers_the_ship_until_the_vessel_is_gone() {
    let (mut s, i) = ship(SHIP);
    s.step(Default::default());
    assert!(s.ship.supply && s.ship.pods.iter().all(|p| p.connected));
    assert_eq!(s.ship.capacity, s.ship.pods[i].stats.get(Stat::Power));
    let c = s.ship.pods[i].center;
    s.hull.cut(c, c + 0.1, 8.);
    s.fracture();
    s.step(Default::default());
    assert!(!s.ship.pods[i].online && !s.ship.supply);
}
#[test]
fn there_is_room_to_walk_around_it() {
    let (s, i) = ship(SHIP);
    let c = s.ship.pods[i].center.floor().as_ivec3();
    // All the way around, as wide as a suit. The breaker handle sticks out in front.
    for k in -32..=32 {
        for at in [(k, -38), (k, 32), (-32, k), (32, k)] {
            for (x, z) in [(-6, -6), (6, -6), (-6, 6), (6, 6), (0, 0)] {
                for y in -14..=14 {
                    let q = c + IVec3::new(at.0 + x, y, at.1 + z);
                    assert_eq!(s.hull.get(q), 0, "{:?}", q - c);
                }
            }
        }
    }
}
#[test]
fn the_breaker_is_on_the_front() {
    let (mut s, i) = ship(SHIP);
    let panel = s.ship.pods[i].mount.panel.unwrap();
    let mid = panel.corner + panel.across * 16. + panel.down * 12.;
    s.pos = mid - Vec3::Z * 24.;
    s.head = nominal::camera::level(Vec3::Z);
    assert_eq!(s.focus(), Some(Role::Distribution));
    let hit = s.hull.pick(s.pos, s.basis()[0]).unwrap();
    assert!(panel.locate(hit).is_some());
}
#[test]
fn it_works_whichever_way_it_is_turned() {
    for run in 0..4 {
        // Wherever it has to be to touch the bridge, but not overlap it.
        let spots = (-2..=3).flat_map(|x| (0..=3).map(move |z| [x, 0, z]));
        let mut docked = 0;
        for at in spots {
            let part = Part::new("REACTOR_LARGE", at, run);
            let own: Vec<IVec3> = part.tiles().collect();
            if own.iter().any(|t| t.z < 1) || !own.contains(&IVec3::Z) {
                continue;
            }
            docked += 1;
            let mut d = Design::from_text("BRIDGE 0 0 0 0\n").unwrap();
            d.parts.push(part);
            let mut s = Sim::from_design(&d);
            s.step(Default::default());
            let all = s.ship.pods.iter().all(|p| p.connected && p.online);
            assert!(all && s.ship.supply, "{run} {at:?}");
        }
        assert_eq!(docked, 2, "{run}");
    }
}
