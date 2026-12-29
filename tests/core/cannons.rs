//! The autocannon, artillery, pulse laser, burst railgun and frag cannon. These
//! check how they work, not how strong they are.
use crate::common;
use common::supplied;
use glam::{IVec3, Vec3};
use nominal::{
    flight::Input,
    modules::{module, System},
    parts::{Design, Gear},
    ship::Device,
    sim::Sim,
};
const NEW: [(&str, System); 5] = [
    ("AUTOCANNON", System::Autocannon),
    ("ARTILLERY", System::Artillery),
    ("PULSE_TURRET", System::Pulse),
    ("BURST_TURRET", System::Burstrail),
    ("FRAG_CANNON", System::Fragcannon),
];
/// A ship with one gun on its roof, and a raider `range` metres ahead of that.
fn armed(id: &str, range: f32) -> Sim {
    let mut d = Design::from_text(
        "COMMAND_DECK 0 0 0 0\nHUB 0 0 3 0\nREACTOR_HEAVY 0 0 4 0\nWEAPONS_STATION 1 0 3 3\n\
         HUB -1 0 3 0\nLIFE_SUPPORT -2 0 3 1",
    )
    .unwrap();
    let g = Gear {
        module: module(id),
        tile: IVec3::new(1, 0, 3),
        dir: IVec3::Y,
        slot: 0,
        turn: 0,
        run: 0,
        stock: None,
    };
    assert_eq!(d.fits_gear(g), Ok(()), "{id}");
    d.gear.push(g);
    let mut s = supplied(Sim::from_design(&d).with_raider());
    for c in &mut s.other.as_mut().unwrap().ship.circuits {
        c.requested &= c.device != Device::PointDefense;
    }
    step(&mut s, 2);
    s.take_gun(0);
    let g = &s.guns[0];
    let ahead = (g.base * Vec3::NEG_Z + Vec3::Y * 0.1).normalize();
    let from = s.global(g.pivot);
    let turn = s.flight.attitude;
    let o = s.other.as_mut().unwrap();
    // Broadside, a room in the middle of the sight.
    let room = o.ship.pods[1].center;
    let arm = o.flight.attitude * ((room - o.flight.pivot) * 0.05);
    o.flight.pos = from + turn * ahead * range - arm;
    let way = s.guns[0].base.inverse() * ahead;
    s.guns[0].yaw = (-way.x).atan2(-way.z);
    s.guns[0].pitch = way.y.asin();
    s
}
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default())
    }
}
fn theirs(s: &Sim) -> u32 {
    s.other.as_ref().unwrap().hull.counts.iter().sum()
}
fn own(s: &Sim) -> u32 {
    s.hull.counts.iter().sum()
}
fn rounds(s: &Sim) -> f32 {
    s.ship.pods[s.guns[0].pod].rounds
}
/// Every one of them fires, takes a round if it needs any, waits for the next, and
/// leaves its own ship alone.
#[test]
fn all_of_them_fire() {
    for (id, kind) in NEW {
        let mut s = armed(id, 30.);
        assert_eq!(s.guns[0].kind, kind);
        let (before, mine, held) = (theirs(&s), own(&s), rounds(&s));
        s.fire();
        assert!(s.guns[0].pulse > 0., "{id} {}", s.message);
        assert_eq!(rounds(&s) < held, kind.ammo().is_some(), "{id}");
        let (left, gone) = (rounds(&s), s.ordnance.shots.len());
        s.fire();
        assert_eq!(
            (rounds(&s), s.ordnance.shots.len()),
            (left, gone),
            "{id}: waits"
        );
        step(&mut s, 60);
        println!("{id}: {} cells", before - theirs(&s));
        assert!(theirs(&s) < before, "{id} {}", s.message);
        assert_eq!(own(&s), mine, "{id}");
    }
}
