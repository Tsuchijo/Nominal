//! The raider: shooting it, boarding it, and bumping into it.
mod common;
use common::supplied;
use glam::{Quat, Vec3};
use nominal::{
    flight::Input,
    modules::System,
    parts::{Design, PRESETS},
    ship::{Device, Role},
    sim::{Mode, Sim, Tool, DT},
};
fn preset(name: &str) -> Sim {
    let text = PRESETS.iter().find(|p| p.0 == name).unwrap().1;
    supplied(Sim::from_design(&Design::from_text(text).expect("valid ship")).with_raider())
}
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default())
    }
}
/// Run until something is true, or give up. How long it takes is up to balance.
fn until(s: &mut Sim, i: Input, seconds: usize, done: impl Fn(&Sim) -> bool) -> bool {
    (0..seconds * 60).any(|_| {
        s.step(i);
        done(s)
    })
}
fn target(s: &Sim) -> Vec3 {
    s.other.as_ref().unwrap().flight.pos
}
fn man(s: &mut Sim, tube: bool) -> usize {
    let kind = if tube {
        System::Torpedo
    } else {
        System::Railgun
    };
    let k = s.guns.iter().position(|g| g.kind == kind).unwrap();
    s.take_gun(k);
    k
}
#[test]
fn raider_waits_under_power() {
    let mut s = preset("GUNSHIP");
    let at = target(&s);
    step(&mut s, 60 * 90);
    let o = s.other.as_ref().unwrap();
    assert!(o.flight.pos.distance(at) < 0.5);
    assert!(o.vital().iter().all(|v| v.1), "{:?}", o.vital());
    assert!(o.debris_free());
    assert!(!s.ship.tripped);
}
trait Whole {
    fn debris_free(&self) -> bool;
}
impl Whole for nominal::encounter::Vessel {
    fn debris_free(&self) -> bool {
        self.ship
            .pods
            .iter()
            .all(|p| (p.terminal || p.system == System::None) && p.connected)
    }
}
/// It stops itself after a push, until its helm is dead.
#[test]
fn raider_holds_station_while_it_can() {
    let mut s = preset("GUNSHIP");
    s.other.as_mut().unwrap().flight.velocity = Vec3::X * 2.;
    s.other.as_mut().unwrap().flight.omega = Vec3::Y * 0.2;
    let still = |s: &Sim| {
        let f = &s.other.as_ref().unwrap().flight;
        f.velocity.length() < 0.06 && f.omega.length() < 0.02
    };
    assert!(until(&mut s, Input::default(), 300, still));
    let o = s.other.as_mut().unwrap();
    for c in &mut o.ship.circuits {
        c.requested &= !matches!(c.device, Device::Rcs | Device::Guidance);
        c.requested &= c.device != Device::Propulsion;
    }
    step(&mut s, 2);
    s.other.as_mut().unwrap().flight.velocity = Vec3::X * 2.;
    step(&mut s, 300);
    assert!((s.other.as_ref().unwrap().flight.velocity.x - 2.).abs() < 1e-3);
}
/// Moving between frames must not move anyone in space.
#[test]
fn going_aboard_keeps_place_and_speed() {
    let mut s = preset("GUNSHIP");
    s.assist = false;
    s.flight.velocity = Vec3::new(1., -2., 0.5);
    s.flight.omega = Vec3::new(0.02, 0.05, -0.03);
    let o = s.other.as_mut().unwrap();
    o.autopilot = false;
    o.flight.omega = Vec3::new(0.1, -0.06, 0.04);
    let start = o.flight.pos + Vec3::new(1., 17., 0.);
    s.pos = s.local(start);
    let world = |s: &Sim| s.global(s.pos);
    let gaze = |s: &Sim| s.flight.attitude * s.head;
    let look = gaze(&s);
    // The first tick hands over, since the raider is much closer.
    s.step(Input::default());
    assert!(!s.mine && s.name == "RAIDER");
    assert!(world(&s).distance(start) < 0.1, "{}", world(&s) - start);
    assert!(gaze(&s).angle_between(look) < 1e-3);
    let (a, n) = (world(&s), 20);
    step(&mut s, n);
    let v = (world(&s) - a) / (n as f32 * DT);
    step(&mut s, n);
    let w = (world(&s) - a) / (2. * n as f32 * DT);
    assert!(v.distance(w) < 0.02, "a straight line, {v} {w}");
}
/// Leave through space, open the airlock, take the helm and fly off in it.
#[test]
fn board_and_steal_the_raider() {
    let mut s = preset("GUNSHIP");
    let o = s.other.as_ref().unwrap();
    let lock = o
        .ship
        .pods
        .iter()
        .position(|p| p.spec.name == "AIRLOCK")
        .unwrap();
    let pod = &o.ship.pods[lock];
    let out = pod.facing.as_vec3();
    let door = pod.center + out * 60.;
    // Drift in from a few metres off the airlock.
    let link = nominal::encounter::Link::new(&o.flight, &s.flight);
    s.pos = link.point(door);
    s.step(Input::default());
    assert_eq!(s.name, "RAIDER");
    assert!(s.bay().is_none());
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, -out);
    let ahead = Input {
        axes: Vec3::NEG_Z,
        ..Default::default()
    };
    for _ in 0..90 {
        s.step(ahead);
    }
    assert!(s.bay().is_none(), "the outer hatch is shut");
    s.hatch();
    step(&mut s, 60);
    assert!(until(&mut s, ahead, 20, |s| s.bay() == Some(lock)));
    // Its own machinery works for whoever is aboard.
    s.pos = s.ship.pods[0].mount.seat;
    s.head = Quat::from_rotation_x(-0.6);
    s.velocity = Vec3::ZERO;
    s.use_station();
    assert_eq!(s.mode, Mode::Console(Role::Bridge));
    assert!(!s.autopilot);
    let from = s.flight.pos;
    for _ in 0..240 {
        s.step(ahead);
    }
    assert!(s.flight.pos.distance(from) > 0.1);
    let home = s.other.as_ref().unwrap();
    assert!(home.mine && home.flight.velocity.length() < 1e-3);
    // A reset still brings back your own ship.
    let fresh = s.rebuild();
    assert!(fresh
        .design
        .unwrap()
        .parts
        .iter()
        .any(|p| p.module.id == "WEAPONS_STATION"));
}
#[test]
fn carried_things_come_along() {
    let mut s = preset("GUNSHIP");
    let i = s.items.iter().position(|i| i.spec().id == "AMMO").unwrap();
    s.items[i].slot = None;
    s.carry = Some(i);
    let (ours, theirs) = (s.items.len(), s.other.as_ref().unwrap().items.len());
    let start = target(&s) + Vec3::Y * 17.;
    s.pos = s.local(start);
    s.items[i].pos = s.pos + Vec3::X * 10.;
    s.step(Input::default());
    assert_eq!(s.name, "RAIDER");
    assert_eq!(s.items.len(), theirs + 1);
    assert_eq!(s.other.as_ref().unwrap().items.len(), ours - 1);
    let held = &s.items[s.carry.expect("still in hand")];
    assert!(held.spec().id == "AMMO" && held.pos.distance(s.pos) < 40.);
}
/// Man the first gun of a kind, aimed at a point in space.
fn aim(s: &mut Sim, kind: System, at: Vec3) -> usize {
    let k = s.guns.iter().position(|g| g.kind == kind).unwrap();
    let goal = s.local(at);
    s.take_gun(k);
    let g = &mut s.guns[k];
    let to = g.base.inverse() * (goal - g.pivot).normalize();
    g.yaw = (-to.x).atan2(-to.z);
    g.pitch = to.y.asin();
    k
}
/// Put the ship so that a kind of gun looks at the raider from `range` metres.
fn bear(s: &mut Sim, kind: System, range: f32) -> usize {
    let g = s.guns.iter().find(|g| g.kind == kind).unwrap();
    let out = g.base * Vec3::NEG_Z;
    let from = g.pivot;
    s.flight.attitude = Quat::IDENTITY;
    s.other.as_mut().unwrap().flight.pos = s.global(from) + out * range;
    let at = target(s);
    aim(s, kind, at)
}
fn disarm(s: &mut Sim) {
    for c in &mut s.other.as_mut().unwrap().ship.circuits {
        c.requested &= c.device != Device::PointDefense;
    }
}
fn holding() -> Input {
    Input {
        trigger: true,
        ..Default::default()
    }
}
/// Nothing brings slugs to a gun outside, however full the magazine is.
#[test]
fn guns_wait_for_somebody_to_load_them() {
    let mut s = preset("GUNSHIP");
    s.other = None;
    step(&mut s, 2);
    let k = man(&mut s, false);
    let pod = s.guns[k].pod;
    let stock = s.reserve(pod).count();
    assert!(stock > 0);
    s.ship.pods[pod].rounds = 0.;
    s.fire();
    assert!(s.message.contains("PORT"), "{}", s.message);
    assert!(s.ordnance.shots.is_empty());
    step(&mut s, 60 * 8);
    assert_eq!(s.ship.pods[pod].rounds, 0.);
    assert_eq!(s.reserve(pod).count(), stock);
}
/// A ship saved with guns in rooms of their own still works as it did.
#[test]
fn old_gun_rooms_still_work() {
    let text = "COMMAND_DECK 0 0 0 0\nHUB 0 0 3 0\nREACTOR_HEAVY 0 0 4 0\n\
        RAILGUN 1 0 3 3\nMAGAZINE 0 -1 3 16";
    let mut s = Sim::from_design(&Design::from_text(text).expect("loads"));
    step(&mut s, 2);
    s.take_gun(0);
    assert_eq!(s.gunner(), Some(0));
    assert!(!s.on_screens());
    s.step(Input {
        turn: [0.1, 0.],
        ..Default::default()
    });
    assert!(s.guns[0].yaw != 0. && s.head == s.guns[0].orientation());
    s.fire();
    assert_eq!(s.ordnance.shots.len(), 1, "{}", s.message);
}
#[test]
fn magazines_are_stocked_in_the_yard() {
    let text = "BRIDGE 0 0 0 0\nHUB 0 0 1 0\nREACTOR 0 0 2 0\nMAGAZINE 1 0 1 0";
    let mut d = (0..4)
        .find_map(|rot| Design::from_text(&text.replace("1 0 1 0", &format!("1 0 1 {rot}"))))
        .expect("a way to dock it");
    let i = d
        .parts
        .iter()
        .position(|p| p.module.id == "MAGAZINE")
        .unwrap();
    let before = d.parts[i].cases();
    for _ in 0..4 {
        d.parts[i].restock(2);
    }
    let cases = d.parts[i].cases();
    assert!(cases[2] > before[2]);
    assert_eq!(cases.iter().sum::<u8>(), before.iter().sum());
    let again = Design::from_text(&d.to_text()).unwrap();
    assert_eq!(again, d);
    let s = Sim::from_design(&again);
    let count = |id: &str| s.items.iter().filter(|i| i.spec().id == id).count();
    assert_eq!(count("TORPEDO"), cases[2] as usize);
    assert_eq!(count("SLUGS"), cases[0] as usize);
    // Only magazines take a load, and never more than fits.
    assert!(Design::from_text("BRIDGE 0 0 0 0 0 1,1,1").is_none());
    let [a, b, c] = cases;
    let mine = d.to_text();
    let full = mine.replace(&format!("{a},{b},{c}"), "99,99,99");
    assert_ne!(full, mine);
    assert!(Design::from_text(&full).is_none());
}
/// Point blank, the beam stops where it hits.
#[test]
fn the_beam_does_not_show_through_what_it_hits() {
    let mut s = preset("GUNSHIP");
    let k = bear(&mut s, System::Beam, 24.);
    let d = s.guns[k].orientation() * Vec3::NEG_Z;
    let near = |s: &Sim| s.strike(s.guns[k].pivot + d * 60., d, 2000.).unwrap().range;
    // Close enough that the beam used to begin beyond the hull.
    let gap = near(&s) - 1.;
    let way = s.flight.attitude * d;
    s.other.as_mut().unwrap().flight.pos -= way * gap * 0.05;
    s.step(holding());
    let beams: Vec<_> = s.ordnance.flashes.iter().filter(|f| f.a != f.b).collect();
    assert!(!beams.is_empty(), "{}", s.message);
    for f in beams {
        assert!((f.b - f.a).dot(way) > 0., "runs backward");
    }
}
/// With hatches shut, a hole empties one room and leaves the rest alone.
#[test]
fn shut_hatches_contain_a_leak() {
    let mut s = preset("GUNSHIP");
    assert!(s.hatches.iter().all(|h| h.closing), "all shut at the start");
    let glass = s.hatches.iter().filter(|h| s.hull.get(h.center) == 10);
    assert_eq!(glass.count(), s.hatches.len(), "a window in each");
    s.mode = Mode::Console(Role::Bridge);
    s.pos = s.ship.pods[0].mount.seat;
    step(&mut s, 5);
    let hit = s
        .ship
        .pods
        .iter()
        .position(|p| p.system == System::Reactor)
        .unwrap();
    let wall = s.ship.pods[hit].center + Vec3::X * 28.;
    s.hull.cut(wall - Vec3::X * 8., wall + Vec3::X * 8., 8.);
    s.fracture();
    step(&mut s, 60 * 75);
    let air = &s.cabin.as_ref().unwrap().air;
    let walkable: Vec<bool> = s
        .design
        .as_ref()
        .unwrap()
        .parts
        .iter()
        .map(|p| p.module.walkable)
        .collect();
    for (i, _) in walkable.iter().enumerate().filter(|w| *w.1) {
        let p = air.pressure(i);
        assert_eq!(p < 0.19, i == hit, "{} {p}", s.ship.pods[i].spec.name);
    }
}
#[test]
fn letting_go_leaves_it_flying() {
    let mut s = preset("GUNSHIP");
    disarm(&mut s);
    man(&mut s, true);
    s.fire();
    step(&mut s, 5);
    s.use_station();
    step(&mut s, 5);
    assert_eq!(s.mode, Mode::Suit);
    assert!(s.guiding().is_none());
    assert_eq!(s.ordnance.torpedoes.len(), 1);
    let gone = |s: &Sim| s.ordnance.torpedoes.is_empty();
    let wait = Input::default();
    assert!(until(&mut s, wait, 300, gone), "blows itself up in the end");
}
#[test]
fn torpedoes_are_loaded_by_hand() {
    let mut s = preset("GUNSHIP");
    let g = s
        .ship
        .pods
        .iter()
        .position(|p| p.system == System::Torpedo)
        .unwrap();
    s.ship.pods[g].rounds = 0.;
    man(&mut s, true);
    s.fire();
    assert!(s.message.contains("EMPTY"), "{}", s.message);
    s.mode = Mode::Suit;
    s.tool = Tool::Hands;
    // Facing the port in the ceiling, under the launcher.
    let (a, b) = s.ship.pods[g].mount.port.unwrap();
    s.pos = (a + b + 1).as_vec3() * 0.5 - Vec3::Y * 26.;
    s.head = nominal::camera::level(Vec3::Y);
    let i = s
        .items
        .iter()
        .position(|i| i.spec().id == "TORPEDO")
        .unwrap();
    s.items[i].slot = None;
    s.items[i].pos = s.pos + Vec3::Y * 15.;
    s.carry = Some(i);
    s.click();
    assert_eq!(s.message, "TORPEDO LAUNCHER LOADED");
    assert!(s.ship.pods[g].rounds > 0.);
}
/// Ramming pushes the raider away. The hulls never end up inside each other.
#[test]
fn hulls_collide() {
    for speed in [1.5, 6.] {
        let mut s = preset("SCOUT");
        s.pos = s.ship.pods[0].mount.seat;
        let o = s.other.as_mut().unwrap();
        o.autopilot = false;
        o.flight.pos = Vec3::new(1., 0.5, -20.);
        o.flight.attitude = Quat::from_rotation_y(1.4);
        s.flight.velocity = Vec3::NEG_Z * speed;
        let momentum = |s: &Sim| {
            let o = s.other.as_ref().unwrap();
            s.flight.velocity * s.mass + o.flight.velocity * o.mass
        };
        let before = momentum(&s);
        let mut deepest = 0;
        for _ in 0..60 * 14 {
            s.step(Input::default());
            let o = s.other.as_ref().unwrap();
            let link = s.link().unwrap();
            // Every eighth cell is enough to see how deep they go.
            let n: usize = s
                .shell
                .iter()
                .filter(|b| {
                    let p = b.as_vec3() + 4.;
                    s.hull.get(p.as_ivec3()) != 0
                        && o.hull.get(link.point(p).floor().as_ivec3()) != 0
                })
                .count();
            deepest = deepest.max(n);
        }
        let o = s.other.as_ref().unwrap();
        println!(
            "{speed} m/s: overlap {deepest}, now {} and {}",
            s.flight.velocity, o.flight.velocity
        );
        assert!(o.flight.velocity.z < 0., "it was pushed");
        assert!(s.flight.velocity.z > -speed * 0.9);
        assert!((momentum(&s) - before).length() < before.length() * 0.02);
        assert!(deepest < 12, "{deepest}");
        assert!(o.flight.pos.distance(s.flight.pos) > 8.);
    }
}
#[test]
fn braking_matches_the_raider() {
    let mut s = preset("GUNSHIP");
    s.mode = Mode::Console(Role::Bridge);
    s.pos = s.ship.pods[0].mount.seat;
    let drift = Vec3::new(0.4, 0., -0.3);
    let o = s.other.as_mut().unwrap();
    o.autopilot = false;
    o.flight.velocity = drift;
    s.set_lock(Some(nominal::track::Target::Ship));
    let brake = Input {
        brake: true,
        ..Default::default()
    };
    let matched = |s: &Sim| s.flight.velocity.distance(drift) < 0.03;
    assert!(until(&mut s, brake, 300, matched), "{}", s.flight.velocity);
}
#[test]
fn two_ships_are_cheap_to_run() {
    let mut s = preset("GUNSHIP");
    step(&mut s, 10);
    let t = std::time::Instant::now();
    step(&mut s, 3000);
    let each = t.elapsed().as_secs_f64() / 3000.;
    println!("{:.1} us a tick", each * 1e6);
    assert!(each < 0.002);
}
/// Each ship keeps its own air, whichever one the crew is on.
#[test]
fn air_stays_with_its_ship() {
    let mut s = preset("GUNSHIP");
    step(&mut s, 5);
    let hub = 1;
    let air = |c: &Option<nominal::breach::Cabin>| c.as_ref().unwrap().air.pressure(hub);
    // Open the raider's middle to space.
    let o = s.other.as_ref().unwrap();
    let wall = o.ship.pods[hub].center + Vec3::Y * 28.;
    s.visit(|s| {
        s.hull.cut(wall - Vec3::Y * 8., wall + Vec3::Y * 8., 14.);
        s.fracture();
    });
    step(&mut s, 60 * 40);
    assert!(air(&s.other.as_ref().unwrap().cabin) < 0.19);
    assert!(air(&s.cabin) > 0.199);
    let start = target(&s) + Vec3::Y * 17.;
    s.pos = s.local(start);
    s.step(Input::default());
    assert_eq!(s.name, "RAIDER");
    assert!(air(&s.cabin) < 0.19);
    assert!(air(&s.other.as_ref().unwrap().cabin) > 0.199);
}
/// The sprayer stays with the crew, and foam works on whichever ship they are on.
#[test]
fn foam_goes_aboard_with_the_crew() {
    let mut s = preset("GUNSHIP");
    s.foam.left = 50;
    step(&mut s, 5);
    assert_eq!(s.foam.left, 50, "running the other ship leaves it alone");
    let start = target(&s) + Vec3::Y * 17.;
    s.pos = s.local(start);
    s.step(Input::default());
    assert_eq!(s.name, "RAIDER");
    assert_eq!(s.foam.left, 50);
    let room = 1;
    let c = s.ship.pods[room].center + 0.5;
    // Up through the roof, beside the turret.
    let roof = c + Vec3::new(20., 0., 20.);
    s.hull.cut(roof + Vec3::Y * 16., roof + Vec3::Y * 34., 2.);
    s.fracture();
    s.pos = c;
    s.velocity = Vec3::ZERO;
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (roof + Vec3::Y * 27. - c).normalize());
    s.tool = Tool::Foam;
    let foam = |s: &Sim| s.hull.cells.iter().filter(|c| **c == 14).count();
    for _ in 0..60 {
        s.pos = c;
        s.velocity = Vec3::ZERO;
        s.step(holding());
    }
    assert!(
        s.foam.left < 50 && foam(&s) > 0,
        "{} {}",
        s.foam.left,
        foam(&s)
    );
}

/// No glass at the guns, and every gun fires clear of its own ship.
#[test]
fn stations_are_behind_armor_with_screens() {
    use nominal::ship::FEED;
    let mut s = preset("GUNSHIP");
    disarm(&mut s);
    for p in &s.ship.pods {
        let Some((a, b)) = p.mount.plate else {
            continue;
        };
        let mut screen = 0;
        for x in a.x..=b.x {
            for y in a.y..=b.y {
                for z in a.z..=b.z {
                    let m = s.hull.get(glam::IVec3::new(x, y, z));
                    assert_ne!(m, 10, "glass in {}", p.spec.name);
                    screen += (m == FEED) as u32;
                }
            }
        }
        assert!(screen > 500, "{} {screen}", p.spec.name);
    }
    // Every kind of gun still reaches the outside.
    for k in 0..s.guns.len() {
        let kind = s.guns[k].kind;
        let mut t = preset("GUNSHIP");
        bear(&mut t, kind, 24.);
        let own = cells_of(&t);
        let mut away = 0;
        for _ in 0..20 {
            t.step(holding());
            away += t.ordnance.shots.len();
        }
        t.fire();
        away += t.ordnance.shots.len() + t.ordnance.torpedoes.len();
        assert!(away > 0 || kind == System::Beam, "{kind:?} {}", t.message);
        assert_ne!(t.message, "BARREL OBSTRUCTED");
        assert_eq!(cells_of(&t), own, "{kind:?} hit its own ship");
    }
}
fn cells_of(s: &Sim) -> u32 {
    s.hull.counts.iter().sum()
}
/// A screen needs its console, and power from the ship or the room's own pack.
#[test]
fn screens_go_dark_without_a_console_or_power() {
    let mut s = preset("GUNSHIP");
    step(&mut s, 2);
    assert!(s.ship.picture(0));
    s.ship.tripped = true;
    assert!(s.ship.picture(0), "on the pack");
    s.ship.pods[0].charge = 0.;
    assert!(!s.ship.picture(0));
    let mut s = preset("GUNSHIP");
    let c = s.ship.pods[0].mount.console.unwrap().as_vec3();
    s.hull.cut(c, c, 4.);
    s.fracture();
    step(&mut s, 2);
    assert!(!s.ship.picture(0));
}
