//! The raider: shooting it, boarding it, and bumping into it.
use glam::{Quat, Vec3};
use nominal::{
    flight::Input,
    modules::System,
    parts::{Design, PRESETS},
    ship::{Device, Role},
    sim::{Mode, Sim, Tool, DT},
    torpedo::ARM,
};
fn preset(name: &str) -> Sim {
    let text = PRESETS.iter().find(|p| p.0 == name).unwrap().1;
    Sim::from_design(&Design::from_text(text).expect("valid ship")).with_raider()
}
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default())
    }
}
fn cells(s: &Sim) -> u32 {
    s.other.as_ref().unwrap().hull.counts.iter().sum()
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
    s.station = s.guns[k].pod;
    s.pos = s.guns[k].pivot;
    s.head = s.guns[k].orientation();
    s.mode = Mode::Console(Role::Weapons);
    k
}
/// Steer toward a point in space for one tick, as someone with a mouse would.
fn chase(s: &mut Sim, goal: Vec3) {
    let t = s.guiding().expect("a torpedo to steer");
    let to = t.aim.inverse() * (goal - t.pos);
    let turn = [to.x.atan2(-to.z) * 0.1, -to.y.atan2(-to.z) * 0.1];
    s.step(Input {
        turn,
        ..Default::default()
    });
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
    step(&mut s, 60 * 20);
    let f = &s.other.as_ref().unwrap().flight;
    assert!(f.velocity.length() < 0.06 && f.omega.length() < 0.02);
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
    for _ in 0..80 {
        s.step(ahead);
    }
    assert_eq!(s.bay(), Some(lock));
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
    assert!(s.flight.pos.distance(from) > 5.);
    let home = s.other.as_ref().unwrap();
    assert!(home.mine && home.flight.velocity.length() < 1e-3);
    // A reset still brings back your own ship.
    let fresh = s.rebuild();
    assert!(fresh
        .design
        .unwrap()
        .parts
        .iter()
        .any(|p| p.module.id == "TORPEDO_ROOM"));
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
    s.station = s.guns[k].pod;
    s.pos = s.guns[k].pivot;
    s.mode = Mode::Console(Role::Weapons);
    let to = s.guns[k].base.inverse() * (s.local(at) - s.pos).normalize();
    s.guns[k].yaw = (-to.x).atan2(-to.z);
    s.guns[k].pitch = to.y.asin();
    s.head = s.guns[k].orientation();
    k
}
/// Put the ship so that a kind of gun looks at the raider from `range` metres.
fn bear(s: &mut Sim, kind: System, range: f32) -> usize {
    let g = s.guns.iter().find(|g| g.kind == kind).unwrap();
    let out = g.base * Vec3::NEG_Z;
    s.other.as_mut().unwrap().flight.pos = s.flight.pos + out * range;
    s.flight.attitude = Quat::IDENTITY;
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
/// A slug takes time to arrive, goes through several walls and leaves a narrow
/// hole. It does not go through everything.
#[test]
fn railgun_punches_a_narrow_hole() {
    let mut s = preset("GUNSHIP");
    step(&mut s, 5);
    let k = bear(&mut s, System::Railgun, 90.);
    // Lengthways through the raider.
    s.other.as_mut().unwrap().flight.attitude = Quat::from_rotation_y(1.57);
    // Above the doorways, where every bulkhead is solid.
    let at = target(&s) + Vec3::Y * 1.15;
    aim(&mut s, System::Railgun, at);
    let pod = s.guns[k].pod;
    let before = cells(&s);
    let hull = s.other.as_ref().unwrap().hull.cells.clone();
    s.fire();
    assert_eq!(s.ship.pods[pod].rounds, 5.);
    step(&mut s, 5);
    assert_eq!(cells(&s), before, "still on its way");
    step(&mut s, 60);
    let gone = before - cells(&s);
    let o = s.other.as_ref().unwrap();
    // How far the hole goes, and how wide it is.
    let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for (i, (a, b)) in hull.iter().zip(&o.hull.cells).enumerate() {
        if a != b {
            let c = nominal::brick_origin(i / 512)
                + glam::IVec3::new(i as i32 % 8, i as i32 / 8 % 8, i as i32 / 64 % 8);
            lo = lo.min(c.as_vec3());
            hi = hi.max(c.as_vec3());
        }
    }
    println!("{gone} cells, box {}, {}", hi - lo, s.message);
    assert!((150..4000).contains(&gone), "{gone}");
    let mut size = (hi - lo).to_array();
    size.sort_by(f32::total_cmp);
    assert!(size[2] > 100., "through more than one room");
    assert!(size[2] < 330., "but not the whole ship");
    assert!(size[1] < 24., "narrow");
}
/// A plain ship with no magazine is out after what is in the gun.
#[test]
fn guns_reload_from_a_magazine() {
    for stocked in [true, false] {
        let mut s = preset("GUNSHIP");
        s.other = None;
        step(&mut s, 2);
        let k = man(&mut s, false);
        let pod = s.guns[k].pod;
        let kind = s.guns[k].kind;
        assert_eq!(kind, System::Railgun);
        if !stocked {
            s.items.retain(|i| i.spec().id != "SLUGS");
        }
        let cases = s.reserve(pod).count();
        assert_eq!(cases, if stocked { 4 } else { 0 });
        s.ship.pods[pod].rounds = 0.;
        s.fire();
        assert!(s.message.contains("EMPTY"), "{}", s.message);
        assert!(s.ordnance.shots.is_empty());
        step(&mut s, 60 * 5);
        assert_eq!(s.ship.pods[pod].rounds, if stocked { 6. } else { 0. });
        assert_eq!(s.reserve(pod).count(), cases.saturating_sub(1));
    }
}
#[test]
fn magazines_are_stocked_in_the_yard() {
    let text = PRESETS.iter().find(|p| p.0 == "GUNSHIP").unwrap().1;
    let mut d = Design::from_text(text).unwrap();
    let i = d
        .parts
        .iter()
        .position(|p| p.module.id == "MAGAZINE")
        .unwrap();
    assert_eq!(d.parts[i].cases(), [4, 3, 3]);
    for _ in 0..4 {
        d.parts[i].restock(2);
    }
    let cases = d.parts[i].cases();
    assert_eq!(cases[2], 7);
    assert_eq!(cases.iter().sum::<u8>(), 10);
    let again = Design::from_text(&d.to_text()).unwrap();
    assert_eq!(again, d);
    let s = Sim::from_design(&again);
    let count = |id: &str| s.items.iter().filter(|i| i.spec().id == id).count();
    assert_eq!(count("TORPEDO"), 7);
    assert_eq!(count("SLUGS"), cases[0] as usize);
    // Only magazines take a load, and never more than fits.
    assert!(Design::from_text("BRIDGE 0 0 0 0 0 1,1,1").is_none());
    let full = text.replace("MAGAZINE 1 1 2 0", "MAGAZINE 1 1 2 0 0 9,9,9");
    assert!(Design::from_text(&full).is_none());
}
/// Launch, steer, hit. Shrapnel holes several rooms but does not kill the ship.
#[test]
fn guided_torpedo_peppers_the_raider() {
    let mut s = preset("GUNSHIP");
    disarm(&mut s);
    s.other.as_mut().unwrap().flight.attitude = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    let k = man(&mut s, true);
    let pod = s.guns[k].pod;
    let rounds = s.ship.pods[pod].rounds;
    let before = cells(&s);
    s.fire();
    assert_eq!(s.ship.pods[pod].rounds, rounds - 1.);
    let (eye, _) = s.eye();
    assert!(eye.distance(s.pos) > 50., "the view is from the torpedo");
    let mut ticks = 0;
    while s.guiding().is_some() {
        let goal = target(&s);
        chase(&mut s, goal);
        ticks += 1;
        assert!(ticks < 60 * 9, "it never arrived");
    }
    assert_eq!(s.message, "TORPEDO HIT");
    assert!(s.ordnance.frags.len() > 100);
    let start = std::time::Instant::now();
    step(&mut s, 90);
    println!(
        "impact {ticks} ticks, {:?} for 90 ticks after",
        start.elapsed()
    );
    assert!(s.ordnance.frags.is_empty());
    let gone = before - cells(&s);
    let o = s.other.as_ref().unwrap();
    let holes = &o.cabin.as_ref().unwrap().holes;
    let rooms: std::collections::HashSet<_> = holes.iter().map(|h| h.pod).collect();
    let widest = holes.iter().map(|h| h.area).max().unwrap();
    println!(
        "{gone} of {before} cells gone, {} holes in {} rooms, widest {widest}, {} pieces, {}",
        holes.len(),
        rooms.len(),
        s.debris.bodies.len(),
        s.message
    );
    assert!(holes.len() >= 8 && rooms.len() >= 3);
    assert!(widest < 150, "no big hole: {widest}");
    assert!((1_000..20_000).contains(&gone), "{gone}");
    assert!(o.vital()[0].1, "still has power");
    // The one who fired it is fine.
    assert!(s.ship.pods.iter().all(|p| p.connected));
}
/// Point defense stops what it can see, and nothing on its blind side.
#[test]
fn point_defense_shoots_torpedoes_down() {
    let run = |below: bool, armed: bool| {
        let mut s = preset("GUNSHIP");
        if !armed {
            disarm(&mut s);
        }
        // Its only turret is on top.
        s.other.as_mut().unwrap().flight.pos.y = if below { 40. } else { -10. };
        man(&mut s, true);
        s.fire();
        let mut closest = f32::INFINITY;
        while let Some(t) = s.guiding() {
            let at = target(&s);
            let far = t.pos.distance(at);
            closest = closest.min(far);
            chase(&mut s, at);
        }
        println!(
            "below {below} armed {armed}: {} at {closest:.0} m",
            s.message
        );
        s.message.clone()
    };
    assert_eq!(run(false, true), "TORPEDO SHOT DOWN");
    assert_eq!(run(true, true), "TORPEDO HIT");
    assert_eq!(run(false, false), "TORPEDO HIT");
}
/// It has no answer to a slug.
#[test]
fn point_defense_ignores_slugs() {
    let mut s = preset("GUNSHIP");
    bear(&mut s, System::Railgun, 60.);
    let before = cells(&s);
    s.step(Input::default());
    s.fire();
    step(&mut s, 30);
    assert!(cells(&s) < before);
    let o = s.other.as_ref().unwrap();
    let guard = o
        .ship
        .pods
        .iter()
        .find(|p| p.system == System::PointDefense);
    assert_eq!(guard.unwrap().rounds, 180.);
}
#[test]
fn chain_gun_fires_while_held() {
    let mut s = preset("GUNSHIP");
    let k = bear(&mut s, System::Chaingun, 60.);
    let pod = s.guns[k].pod;
    let before = cells(&s);
    let start = std::time::Instant::now();
    for _ in 0..180 {
        s.step(holding());
    }
    let left = s.ship.pods[pod].rounds;
    println!(
        "{} shells, {} cells, {:?}, {:.0} C",
        240. - left,
        before - cells(&s),
        start.elapsed(),
        s.ship.pods[pod].temp
    );
    assert!((170. ..190.).contains(&left), "{left}");
    assert!(before - cells(&s) > 500);
    step(&mut s, 30);
    assert_eq!(s.ship.pods[pod].rounds, left, "stops when released");
}
/// The cutter reaches 30 m, drinks more than the reactors make, and cooks itself.
#[test]
fn beam_cutter_is_short_hot_and_hungry() {
    let mut s = preset("GUNSHIP");
    bear(&mut s, System::Beam, 60.);
    let before = cells(&s);
    for _ in 0..30 {
        s.step(holding());
    }
    assert_eq!(cells(&s), before, "out of reach");
    let mut s = preset("GUNSHIP");
    let k = bear(&mut s, System::Beam, 24.);
    let pod = s.guns[k].pod;
    step(&mut s, 60);
    let idle = s.ship.load;
    s.step(holding());
    s.step(holding());
    assert!(s.ship.load > idle + 20., "{} {idle}", s.ship.load);
    let charge = |s: &Sim| s.ship.pods.iter().map(|p| p.charge).sum::<f32>();
    let (full, mut ticks) = (charge(&s), 0);
    while s.guns[k].pulse > 0. && ticks < 60 * 60 {
        // Sweep slowly across the hull.
        s.step(Input {
            turn: [if ticks % 400 < 200 { 0.0008 } else { -0.0008 }, 0.],
            ..holding()
        });
        ticks += 1;
    }
    println!(
        "ran {:.1} s, {:.0} C, {:.0} of {full:.0} MJ left, {} cells, {} (load {} of {})",
        ticks as f32 / 60.,
        s.ship.pods[pod].temp,
        charge(&s),
        before - cells(&s),
        s.message,
        idle,
        s.ship.capacity
    );
    assert!(
        (60 * 3..60 * 30).contains(&ticks),
        "it has to stop: {ticks}"
    );
    assert!(before - cells(&s) > 1000);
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
    step(&mut s, 60 * 40);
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
        assert_eq!(p < 0.02, i == hit, "{} {p}", s.ship.pods[i].spec.name);
    }
}
/// Set off by hand beside the hull, fragments pepper it without a crater.
#[test]
fn air_burst_throws_fragments() {
    let mut s = preset("GUNSHIP");
    disarm(&mut s);
    man(&mut s, true);
    s.fire();
    s.fire();
    assert_eq!(s.message, "NOT ARMED YET");
    while s
        .guiding()
        .is_some_and(|t| t.pos.distance(target(&s)) > 22.)
    {
        let goal = target(&s) + Vec3::Y * 9.;
        chase(&mut s, goal);
    }
    let before = cells(&s);
    s.fire();
    assert_eq!(s.message, "TORPEDO DETONATED");
    assert_eq!(cells(&s), before, "too far off for the blast itself");
    step(&mut s, 60);
    let gone = before - cells(&s);
    println!("{gone} cells to fragments");
    assert!(gone > 1000 && gone < 40_000, "{gone}");
}
#[test]
fn torpedo_needs_room_to_arm() {
    let mut s = preset("GUNSHIP");
    disarm(&mut s);
    // Park the raider right in front of the tubes.
    let ahead = s.global(s.guns.iter().find(|g| g.tube()).unwrap().pivot);
    let o = s.other.as_mut().unwrap();
    o.flight.pos = ahead + Vec3::new(0., -1., -21.);
    o.flight.attitude = Quat::from_rotation_y(1.57);
    let before = cells(&s);
    man(&mut s, true);
    s.fire();
    assert!(s.guiding().is_some(), "{}", s.message);
    step(&mut s, (ARM * 60.) as usize + 30);
    assert!(s.message.starts_with("DUD"), "{}", s.message);
    assert_eq!(cells(&s), before);
}
#[test]
fn letting_go_leaves_it_flying() {
    let mut s = preset("GUNSHIP");
    disarm(&mut s);
    man(&mut s, true);
    s.fire();
    step(&mut s, 50);
    s.use_station();
    step(&mut s, 5);
    assert_eq!(s.mode, Mode::Suit);
    assert!(s.guiding().is_none());
    assert_eq!(s.ordnance.torpedoes.len(), 1);
    step(&mut s, 60 * 15);
    assert!(
        s.ordnance.torpedoes.is_empty(),
        "blows itself up in the end"
    );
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
    s.pos = s.ship.pods[g].center;
    let i = s
        .items
        .iter()
        .position(|i| i.spec().id == "TORPEDO")
        .unwrap();
    s.items[i].slot = None;
    s.items[i].pos = s.pos + Vec3::Z * 15.;
    s.carry = Some(i);
    s.click();
    assert_eq!(s.message, "TORPEDO ROOM LOADED");
    assert_eq!(s.ship.pods[g].rounds, 1.);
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
        assert!(o.flight.velocity.z < -0.2, "it was pushed");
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
    for _ in 0..600 {
        s.step(Input {
            brake: true,
            ..Default::default()
        });
    }
    assert!(
        s.flight.velocity.distance(drift) < 0.03,
        "{}",
        s.flight.velocity
    );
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
    assert!(air(&s.other.as_ref().unwrap().cabin) < 0.1);
    assert!(air(&s.cabin) > 0.199);
    let start = target(&s) + Vec3::Y * 17.;
    s.pos = s.local(start);
    s.step(Input::default());
    assert_eq!(s.name, "RAIDER");
    assert!(air(&s.cabin) < 0.1);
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
        s.foam.left < 50 && foam(&s) > 50,
        "{} {}",
        s.foam.left,
        foam(&s)
    );
}
