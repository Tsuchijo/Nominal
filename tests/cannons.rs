//! The autocannon, artillery, pulse laser, burst railgun and frag cannon. These
//! check how they work, not how strong they are.
mod common;
use common::supplied;
use glam::{IVec3, Quat, Vec3};
use nominal::{
    flight::Input,
    items::Offer,
    modules::{all, item, module, Stat, System},
    parts::{Design, Gear},
    ship::Device,
    sim::{Mode, Sim},
    torpedo::Torpedo,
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
/// The farthest that anything gets near the middle of the sight.
fn deepest(s: &Sim) -> f32 {
    let g = &s.guns[0];
    let (d, up) = (g.ahead(), g.orientation() * Vec3::Y);
    let side = d.cross(up);
    let from = g.pivot + d * 60.;
    let near = (-8..=8).flat_map(|x| (-8..=8).map(move |y| (x as f32, y as f32)));
    let hits = near.map(|(x, y)| s.strike(from + side * x + up * y, d, 9000.));
    hits.flatten().map(|h| h.range).fold(0., f32::max)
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
/// Without power nothing comes out, and without rounds only the laser works.
#[test]
fn they_need_power_and_rounds() {
    for (id, kind) in NEW {
        let mut s = armed(id, 30.);
        let pod = s.guns[0].pod;
        s.ship.pods[pod].rounds = 0.;
        s.fire();
        assert_eq!(s.guns[0].pulse > 0., kind.ammo().is_none(), "{id}");
        let mut s = armed(id, 30.);
        for c in &mut s.ship.circuits {
            c.requested &= c.device != s.guns[0].device();
        }
        step(&mut s, 2);
        s.fire();
        assert!(s.guns[0].pulse == 0., "{id}");
        assert!(s.message.contains("BREAKER"), "{id} {}", s.message);
    }
}
/// A single one opens the wall of a room.
#[test]
fn an_explosive_round_goes_through_a_wall() {
    let mut s = armed("AUTOCANNON", 40.);
    let (far, before) = (deepest(&s), theirs(&s));
    s.fire();
    step(&mut s, 30);
    assert!(deepest(&s) > far + 7., "through: {far} to {}", deepest(&s));
    println!("{} cells", before - theirs(&s));
}
/// It burns off a spot, and staying on that never makes a hole.
#[test]
fn a_pulse_only_takes_the_surface() {
    let mut s = armed("PULSE_TURRET", 300.);
    let (far, before) = (deepest(&s), theirs(&s));
    s.fire();
    let one = before - theirs(&s);
    assert!(one > 0);
    // Both ships stay put, so that every pulse goes to the same place.
    let there = |s: &Sim| {
        let f = &s.other.as_ref().unwrap().flight;
        (s.flight.pos, s.flight.attitude, f.pos, f.attitude)
    };
    let held = there(&s);
    for _ in 0..20 {
        step(&mut s, 31);
        let o = s.other.as_mut().unwrap();
        (o.flight.pos, o.flight.attitude) = (held.2, held.3);
        (s.flight.pos, s.flight.attitude) = (held.0, held.1);
        s.fire();
    }
    println!("{one} cells, then {}", before - theirs(&s));
    assert!(before - theirs(&s) > one, "it goes on for a while");
    assert!(deepest(&s) < far + 7., "{far} to {}", deepest(&s));
}
#[test]
fn a_volley_is_one_click() {
    let mut s = armed("BURST_TURRET", 300.);
    let full = rounds(&s);
    s.fire();
    let mut most = s.ordnance.shots.len();
    for _ in 0..30 {
        step(&mut s, 1);
        most = most.max(s.ordnance.shots.len());
    }
    let used = full - rounds(&s);
    assert!(used >= 3. && most > 1, "{used} {most}");
    // It sends what there is.
    let mut s = armed("BURST_TURRET", 40.);
    let pod = s.guns[0].pod;
    s.ship.pods[pod].rounds = 2.;
    s.fire();
    step(&mut s, 60);
    assert_eq!(rounds(&s), 0.);
    // Nothing more once the gun is off.
    let mut s = armed("BURST_TURRET", 40.);
    s.fire();
    let pod = s.guns[0].pod;
    s.ship.pods[pod].terminal = false;
    let at = s.guns[0].pivot;
    s.hull.cut(at, at, 14.);
    s.fracture();
    step(&mut s, 60);
    assert_eq!(rounds(&s), full - 1.);
}
/// Two shots, and then a case at a time through the hatch.
#[test]
fn artillery_is_loaded_by_hand() {
    let mut s = armed("ARTILLERY", 200.);
    let mut fired = 0;
    for _ in 0..600 {
        let n = rounds(&s);
        s.fire();
        fired += (rounds(&s) < n) as usize;
        assert!(s.guiding().is_none(), "nobody steers it");
        step(&mut s, 1);
    }
    assert_eq!(fired, 2);
    assert!(s.message.contains("BY HAND") || s.message.contains("SHELL"));
    let pod = s.guns[0].pod;
    let (a, b) = s.ship.pods[pod].mount.port.expect("a hatch");
    let i = s.items.len() - 1;
    s.items[i].kind = item("HEAVY_SHELL").unwrap();
    s.items[i].slot = None;
    s.mode = Mode::Suit;
    s.carry = Some(i);
    s.pos = (a + b + 1).as_vec3() * 0.5 - Vec3::Y * 26.;
    s.head = nominal::camera::level(Vec3::Y);
    assert_eq!(s.offer(), Some(Offer::Load(pod)));
    s.click();
    assert_eq!(rounds(&s), 1.);
}
/// It flies straight, faster than a torpedo, and bursts just short of the hull.
#[test]
fn a_heavy_shell_bursts_into_fragments() {
    let mut s = armed("ARTILLERY", 150.);
    s.fire();
    let v = s.ordnance.torpedoes[0].velocity;
    let mut most = 0;
    for _ in 0..180 {
        step(&mut s, 1);
        if let Some(t) = s.ordnance.torpedoes.first() {
            assert!(t.velocity.distance(v) < 1e-3, "no motor");
        }
        most = most.max(s.ordnance.frags.iter().filter(|f| !f.splinter).count());
    }
    assert!(s.ordnance.torpedoes.is_empty() && most > 100, "{most}");
}
/// One turret that is awake stops at least some of those that come from far away.
#[test]
fn point_defense_goes_for_heavy_shells() {
    let mut down = 0;
    for n in 0..12 {
        let d = nominal::parts::HULLS
            .iter()
            .find(|p| p.0 == "GUNSHIP")
            .unwrap();
        let mut s = supplied(Sim::from_design(&Design::from_text(d.1).unwrap()));
        let pods = &s.ship.pods;
        let g = pods
            .iter()
            .position(|p| p.system == System::PointDefense)
            .unwrap();
        let up = pods[g].normal.as_vec3();
        let side = up.any_orthonormal_vector();
        let way = Quat::from_axis_angle(side, 0.05 * n as f32) * up;
        step(&mut s, 60);
        let target = s.global(s.ship.pods[g].center);
        let inbound = Quat::from_rotation_arc(Vec3::NEG_Z, -way);
        let full = s.ship.pods[g].rounds;
        s.ordnance.torpedoes.push(Torpedo {
            id: 900 + n,
            pos: target + way * 260.,
            velocity: way * -nominal::tune::HEAVY_SPEED.get(),
            rotation: inbound,
            aim: inbound,
            age: 1.,
            guided: false,
            operator: 0,
            owner: 1,
            base: Vec3::ZERO,
            shell: true,
        });
        let mut burst = false;
        while !s.ordnance.torpedoes.is_empty() {
            step(&mut s, 1);
            burst |= s.ordnance.frags.len() > 100;
        }
        assert!(s.ship.pods[g].rounds < full, "it opened fire");
        down += !burst as usize;
    }
    println!("{down} of 12 shot down");
    assert!(down > 0);
}
/// Anybody floating in front of it is gone, well off the line of fire too.
#[test]
fn the_frag_cannon_clears_the_outside() {
    for off in [0., 3.] {
        let mut s = armed("FRAG_CANNON", 200.);
        s.fire();
        let g = &s.guns[0];
        let (d, from) = (g.ahead(), g.pivot);
        // The gunner takes the place of somebody out there.
        s.mode = Mode::Suit;
        s.crew.suited = true;
        s.pos = from + d * 400. + d.any_orthonormal_vector() * off * 20.;
        s.velocity = Vec3::ZERO;
        for _ in 0..30 {
            s.step(Input::default());
        }
        assert!(s.crew.lost, "{off} m off");
    }
}
/// Fragments only scratch: a cell each at the most, and none gets through a wall.
#[test]
fn the_frag_cannon_scratches_the_hull() {
    let mut s = armed("FRAG_CANNON", 12.);
    let before = theirs(&s);
    s.fire();
    let all = s.ordnance.frags.len();
    step(&mut s, 60);
    let lost = before - theirs(&s);
    println!("{lost} cells for {all} fragments");
    assert!(lost > 0 && lost as usize <= all);
    assert!(s.other.as_ref().unwrap().fires.is_empty(), "nor does it set fire to the inside");
}
/// Far away it hits less.
#[test]
fn the_frag_cannon_fades_with_distance() {
    let hurt = |range: f32| {
        let mut s = armed("FRAG_CANNON", range);
        let before = theirs(&s);
        s.fire();
        step(&mut s, 60);
        before - theirs(&s)
    };
    let (near, far) = (hurt(12.), hurt(110.));
    println!("{near} near, {far} far");
    assert!(near > far * 2);
}
/// Heavy shells go into magazines, and files without any still load.
#[test]
fn magazines_hold_heavy_shells() {
    let k = nominal::modules::CASES
        .iter()
        .position(|c| *c == "HEAVY_SHELL");
    let text = |stock: &str| format!("BRIDGE 0 0 0 0\nHUB 0 0 1 0\nMAGAZINE 1 0 1 1 0{stock}");
    let read = |stock: &str| {
        (0..4).find_map(|r| {
            let t = text(stock).replace("MAGAZINE 1 0 1 1", &format!("MAGAZINE 1 0 1 {r}"));
            Design::from_text(&t)
        })
    };
    let mut d = read(" 1,1,1").expect("an older file");
    let i = d
        .parts
        .iter()
        .position(|p| p.module.id == "MAGAZINE")
        .unwrap();
    assert_eq!(d.parts[i].cases()[k.unwrap()], 0);
    assert!(d.to_text().contains(" 1,1,1\n"), "written as before");
    d.parts[i].restock(k.unwrap());
    assert_eq!(Design::from_text(&d.to_text()), Some(d.clone()));
    let s = Sim::from_design(&d);
    let shells = s.items.iter().filter(|i| i.spec().id == "HEAVY_SHELL");
    assert_eq!(shells.count(), 1);
}
/// Every weapon that takes rounds has something to be loaded with, and a name for it.
#[test]
fn there_is_ammunition_for_every_gun() {
    for m in all().filter(|m| m.system.weapon() && m.mount.is_some()) {
        let loads = m.stats(0).get(Stat::Rounds) >= 1.;
        assert_eq!(m.system.ammo().is_some(), loads, "{}", m.id);
        let items = &nominal::modules::catalog().items;
        let any = items.iter().any(|i| i.feeds.contains(&m.system));
        assert_eq!(any, loads, "{}", m.id);
    }
}
