//! Taking wrecks apart: loose pieces, the holds that keep them, the robot arm,
//! and what it all pays.
mod common;
use common::supplied;
use glam::{IVec3, Quat, Vec3};
use nominal::{
    arm::Held,
    coop::Action,
    flight::Input,
    items::{Item, Offer},
    modules::System,
    parts::{Design, HULLS},
    salvage::SCRAP,
    ship::Role,
    sim::{Mode, Sim, Tool, DT},
};
fn tug() -> Design {
    let p = HULLS.iter().find(|p| p.0 == "SALVAGE TUG").expect("a tug");
    Design::from_text(p.1).unwrap()
}
fn job() -> Sim {
    supplied(Sim::salvage(&tug(), 7, 1, false))
}
fn rest(s: &mut Sim, seconds: f32) {
    for _ in 0..(seconds / DT) as usize {
        s.step(Input::default());
    }
}
fn sit(s: &mut Sim, role: Role) -> usize {
    let mut pods = s.ship.pods.iter();
    let i = pods.position(|p| p.spec.role == role).unwrap();
    s.pos = s.ship.pods[i].mount.seat;
    s.station = i;
    s.mode = Mode::Console(role);
    i
}
fn look(s: &mut Sim, at: Vec3, to: Vec3) {
    s.mode = Mode::Suit;
    s.crew.suited = true;
    s.pos = at;
    s.velocity = Vec3::ZERO;
    let d = (to - at).normalize();
    s.head = Quat::from_rotation_y((-d.x).atan2(-d.z)) * Quat::from_rotation_x(d.y.asin());
}
/// Middle of the hangar and its corners.
fn bay(s: &Sim) -> (Vec3, Vec3, Vec3) {
    let p = s.ship.pods.iter().find(|p| p.spec.name == "SALVAGE HANGAR");
    let (a, b) = p.unwrap().hold.unwrap();
    let (a, b) = (a.as_vec3(), b.as_vec3() + 1.);
    ((a + b) * 0.5, a, b)
}
/// Cut the wreck across, aft of the last bulkhead, and give the piece with a
/// whole engine in it.
fn engine(s: &mut Sim) -> u32 {
    let f = s.job.as_ref().unwrap().finds.iter();
    assert!(f.clone().any(|f| f.name == "MAIN ENGINE"));
    let o = s.other.as_mut().unwrap();
    // Down the middle too, so that the two come off apart.
    o.hull.rect([0, 0, 456], [447, 447, 459], 0);
    o.hull.rect([254, 0, 456], [258, 447, 511], 0);
    s.visit(|s| s.fracture());
    s.step(Input::default());
    let named = |b: &&nominal::fracture::Body| s.describe(b).starts_with("MAIN ENGINE");
    s.debris.bodies.iter().find(named).expect("an engine").id
}
/// What the main engine sells for.
fn worth(s: &Sim) -> f32 {
    let mut finds = s.job.as_ref().unwrap().finds.iter();
    finds.find(|f| f.name == "MAIN ENGINE").unwrap().price
}
/// Put a piece somewhere in cells of the ship, at rest.
fn put(s: &mut Sim, id: u32, at: Vec3) {
    let (pos, turn) = (s.global(at), s.flight.attitude);
    let i = s.debris.find(id).unwrap();
    let b = &mut s.debris.bodies[i];
    (b.pos, b.rotation) = (pos, turn);
    (b.velocity, b.spin) = (s.flight.velocity, Vec3::ZERO);
}
/// Put it so that something solid is right there, since engines are hollow.
fn face(s: &mut Sim, id: u32, at: Vec3) {
    let b = &s.debris.bodies[s.debris.find(id).unwrap()];
    let c = b.middle();
    let mut best = Vec3::splat(1e6);
    for n in 0..b.size.element_product() {
        let p = b.origin
            + IVec3::new(
                n % b.size.x,
                n / b.size.x % b.size.y,
                n / b.size.x / b.size.y,
            );
        let to = p.as_vec3() + 0.5 - c;
        if s.debris.cell(b, p) != 0 && to.length() < best.length() {
            best = to;
        }
    }
    put(s, id, at - best);
}
fn place(s: &Sim, id: u32) -> Vec3 {
    s.local(s.debris.bodies[s.debris.find(id).expect("gone")].pos)
}
fn clamped(s: &Sim, id: u32) -> bool {
    let b = &s.debris.bodies[s.debris.find(id).expect("gone")];
    b.rest.is_some_and(|r| r.0 == 0)
}
#[test]
fn the_tug_is_ready_for_work() {
    let d = tug();
    assert_eq!(d.ready(), Ok(()));
    let mut s = job();
    let own = s.debris.bodies.iter().filter(|b| b.owner == 0).count();
    assert_eq!(own, 0, "loose cells");
    rest(&mut s, 20.);
    assert!(s.arm_live(), "{}", s.message);
    assert_eq!(s.flight.velocity, Vec3::ZERO, "holds still");
    assert!(s.hoppers().1 > 0.);
    assert!(s.guns.iter().any(|g| g.kind == System::Beam));
    assert!(s.ship.pods.iter().all(|p| p.connected));
}
#[test]
fn a_wreck_comes_from_its_seed() {
    let make = |seed, n| Sim::salvage(&tug(), seed, n, false).digest();
    assert_eq!(make(7, 1), make(7, 1));
    assert_ne!(make(7, 1), make(8, 1));
    // Each kind of wreck has parts worth finding, and no power, fuel or air.
    for n in 1..=7 {
        let s = Sim::salvage(&tug(), 3, n, false);
        let j = s.job.as_ref().unwrap();
        let worth: f32 = j.finds.iter().map(|f| f.price).sum();
        println!(
            "{n} {} {:.0} t, {} parts, {worth} cr, {} loose",
            j.name,
            j.tonnes,
            j.finds.len(),
            s.debris.bodies.len()
        );
        assert!(!j.finds.is_empty() && j.tonnes > 0.);
        assert!(s.debris.bodies.len() < 12, "it hangs together");
        assert!(s.wreck_left() > j.tonnes * 0.8);
        let o = s.other.as_ref().unwrap();
        assert!(o.ship.pods.iter().all(|p| p.fuel == 0. && p.charge == 0.));
    }
}
/// Cut free a part pays in full. Buried it pays a share, and broken nothing.
#[test]
fn working_parts_pay_when_cut_free() {
    let mut s = job();
    let id = engine(&mut s);
    let i = s.debris.find(id).unwrap();
    let price = |s: &Sim, i: usize| s.price(s.debris.bodies[i].worth.as_ref().unwrap());
    let t = s.debris.bodies[i].mass();
    let whole = price(&s, i);
    assert!((whole - t * SCRAP - worth(&s)).abs() < 1., "{t}");
    // Through the middle of it.
    let c = s.debris.bodies[i].middle();
    s.debris.cut(i, c - Vec3::X * 60., c + Vec3::X * 60., 24.);
    rest(&mut s, 0.5);
    let i = s.debris.find(id).unwrap();
    assert!(s.debris.bodies[i].worth.as_ref().unwrap().parts.is_empty());
    assert!(price(&s, i) < whole);
    // A third of the ship in one piece has parts in it, but they are buried.
    let mut s = job();
    let o = s.other.as_mut().unwrap();
    o.hull.rect([0, 0, 300], [447, 447, 303], 0);
    s.visit(|s| s.fracture());
    s.step(Input::default());
    let w = s.debris.bodies.iter().filter_map(|b| b.worth.as_ref());
    let w = w.max_by(|a, b| a.tonnes.total_cmp(&b.tonnes)).unwrap();
    assert!(w.parts.len() > 3 && w.parts.iter().all(|p| !p.1), "{w:?}");
    let full: f32 = w
        .parts
        .iter()
        .map(|p| s.job.as_ref().unwrap().finds[p.0].price)
        .sum();
    let paid = s.price(w) - w.tonnes * SCRAP;
    assert!(paid > 0. && paid < full);
}
/// Steer the gripper to a place, as an operator would.
fn drive(s: &mut Sim, to: Vec3, seconds: f32) -> f32 {
    let mut off = 0.;
    for _ in 0..(seconds / DT) as usize {
        let a = s.arm.as_ref().unwrap();
        let d = to - a.at;
        off = d.length();
        if off < 3. {
            break;
        }
        let axes = a.turn.inverse() * (d / 30.).clamp_length_max(1.);
        s.step(Input {
            axes,
            ..Default::default()
        });
    }
    off
}
#[test]
fn the_arm_puts_an_engine_in_the_hangar() {
    let mut s = job();
    let id = engine(&mut s);
    sit(&mut s, Role::Arm);
    let a = s.arm.as_ref().unwrap();
    assert!(s.in_grasp().is_none());
    let ahead = a.at + a.ahead() * 46.;
    put(&mut s, id, ahead);
    assert_eq!(s.in_grasp(), Some(Held::Piece(id)));
    s.act(Action::Primary);
    assert!(s.arm.as_ref().unwrap().hold.is_some(), "{}", s.message);
    assert!(s.takings().1 > 0., "what the arm holds counts");
    let (middle, lo, _) = bay(&s);
    // Round the front of the hangar and straight in.
    let door = Vec3::new(middle.x, middle.y, lo.z - 20.);
    let far = drive(&mut s, door - Vec3::Z * 30., 120.);
    assert!(far < 5., "{far} {}", s.message);
    let far = drive(&mut s, Vec3::new(middle.x, middle.y, 150.), 120.);
    assert!(
        far < 5.,
        "{far} {:?} {}",
        s.arm.as_ref().unwrap().at,
        s.message
    );
    rest(&mut s, 2.);
    assert!(s.arm.as_ref().unwrap().hold.is_some(), "{}", s.message);
    assert!(place(&s, id).z > lo.z, "{}", place(&s, id));
    s.act(Action::Primary);
    rest(&mut s, 3.);
    assert!(clamped(&s, id), "magnets have it at {}", place(&s, id));
    // It stays put however the ship is flown.
    let at = place(&s, id);
    sit(&mut s, Role::Bridge);
    for _ in 0..300 {
        s.step(Input {
            axes: Vec3::NEG_Z,
            roll: 1.,
            ..Default::default()
        });
    }
    assert!(s.flight.velocity.length() > 0.);
    assert!(clamped(&s, id) && place(&s, id).distance(at) < 5.);
    assert!(s.takings().1 > 0.);
}
/// Pulling on something pulls on the ship just as hard.
#[test]
fn the_arm_takes_hold_of_the_wreck_itself() {
    let mut s = job();
    s.autopilot = false;
    sit(&mut s, Role::Arm);
    // Side on, a little ahead of the fingers.
    let a = s.arm.as_ref().unwrap();
    let (tip, ahead) = (a.at, a.ahead());
    let mut far = 400.;
    while s.in_grasp().is_none() && far > 0. {
        let at = s.global(tip + ahead * far);
        s.other.as_mut().unwrap().flight.pos = at;
        far -= 8.;
    }
    assert_eq!(s.in_grasp(), Some(Held::Ship(1)));
    let both = |s: &mut Sim| {
        let (a, b) = (s.mass, s.visit(|o| o.mass).unwrap());
        let o = &s.other.as_ref().unwrap().flight;
        (s.flight.velocity * a + o.velocity * b, o.velocity)
    };
    s.act(Action::Primary);
    assert_eq!(s.arm.as_ref().unwrap().hold.unwrap().what, Held::Ship(1));
    let before = both(&mut s).0;
    for _ in 0..240 {
        s.step(Input {
            axes: Vec3::X,
            ..Default::default()
        });
    }
    let (after, moved) = both(&mut s);
    assert!(moved.length() > 0., "{moved}");
    assert!((after - before).length() < 3., "{after} from {before}");
    s.act(Action::Primary);
    assert!(s.arm.as_ref().unwrap().hold.is_none());
}
/// A piece small enough for the hoppers, from the wreck.
fn chip(s: &mut Sim) -> u32 {
    let id = engine(s);
    let i = s.debris.find(id).unwrap();
    // Take the end off.
    let c = s.debris.bodies[i].middle();
    let (o, n) = (s.debris.bodies[i].origin, s.debris.bodies[i].size);
    let z = (o.z + 24) as f32;
    for k in 0..=(n.y / 4) {
        let y = (o.y + k * 4) as f32;
        let i = s.debris.find(id).unwrap();
        s.debris.cut(
            i,
            Vec3::new(c.x - 60., y, z),
            Vec3::new(c.x + 60., y, z),
            2.5,
        );
        let i = s.debris.find(id).unwrap();
        for x in [-14., 14.] {
            let (a, b) = (o.z as f32 - 2., z + 40.);
            s.debris
                .cut(i, Vec3::new(c.x + x, y, a), Vec3::new(c.x + x, y, b), 2.5);
        }
    }
    rest(s, 0.5);
    let small = |b: &&nominal::fracture::Body| {
        b.owner == 1 && b.size.max_element() <= nominal::haul::MOUTH && b.cells > 300
    };
    let b = s.debris.bodies.iter().filter(small).max_by_key(|b| b.cells);
    b.expect("a small piece").id
}
#[test]
fn hands_carry_scrap_to_the_compactor() {
    let mut s = job();
    let id = chip(&mut s);
    let (middle, lo, _) = bay(&s);
    let at = Vec3::new(middle.x, lo.y + 50., 150.);
    look(&mut s, at, at - Vec3::Z * 30.);
    face(&mut s, id, at - Vec3::Z * 34.);
    s.act(Action::Primary);
    assert!(s.grab.is_some_and(|g| g.id == id), "{}", s.message);
    // Turning brings it round.
    let hopper = s.ship.pods.iter().find_map(|p| p.mount.hopper).unwrap();
    let mouth = (hopper.0 + hopper.1).as_vec3() * 0.5;
    let start = place(&s, id);
    look(&mut s, at, mouth.with_y(at.y));
    rest(&mut s, 1.5);
    assert!(s.grab.is_some(), "{}", s.message);
    assert!(place(&s, id).distance(start) > 1.);
    let stand = mouth + (at - mouth).normalize() * 95.;
    look(&mut s, stand, mouth);
    assert!(s.hopper_ahead().is_some());
    put(&mut s, id, stand + (mouth - stand).normalize() * 34.);
    s.step(Input::default());
    let (before, n) = (s.mass, s.debris.bodies.len());
    let w = s.debris.bodies[s.debris.find(id).unwrap()].mass();
    s.act(Action::Primary);
    assert_eq!(s.debris.bodies.len(), n - 1, "{}", s.message);
    assert!((s.takings().0 - w).abs() < 1e-3 && s.hoppers().0 > 0.);
    rest(&mut s, 0.1);
    assert!(s.mass > before, "it still weighs something");
}
/// The compactor only takes small pieces, and one stays in hand when refused.
#[test]
fn an_engine_does_not_fit_the_compactor() {
    let mut s = job();
    let id = engine(&mut s);
    assert!(s.hopper_takes(id).unwrap_err().contains("TOO BIG"));
}
/// Outside too, where the push goes both ways only through the suit's jets.
#[test]
fn hands_take_hold_in_open_space() {
    let mut s = job();
    let id = chip(&mut s);
    let out = s.flight.pivot + Vec3::new(500., 0., -500.);
    look(&mut s, out, out - Vec3::Z);
    face(&mut s, id, out - Vec3::Z * 34.);
    s.act(Action::Primary);
    assert!(s.grab.is_some(), "{}", s.message);
    let start = s.pos;
    for _ in 0..240 {
        s.step(Input {
            axes: Vec3::NEG_Z,
            ..Default::default()
        });
    }
    let went = s.pos.distance(start);
    assert!(went > 1., "{went}");
    assert!(s.grab.is_some(), "{}", s.message);
    assert!(place(&s, id).distance(s.pos) < 60.);
    // Taking out a tool lets go.
    s.belt[0] = Some(Tool::Laser);
    s.act(Action::Draw(2));
    s.step(Input::default());
    assert!(s.grab.is_none());
}
/// Hold a tool on something for a while.
fn work(s: &mut Sim, tool: Tool, ticks: usize, turn: [f32; 2]) {
    s.belt[0] = Some(tool);
    s.act(Action::Draw(2));
    for _ in 0..ticks {
        s.step(Input {
            trigger: true,
            turn,
            brake: true,
            ..Default::default()
        });
    }
}
#[test]
fn the_laser_cuts_loose_pieces_in_place() {
    let mut s = job();
    let id = engine(&mut s);
    let (middle, _, _) = bay(&s);
    put(&mut s, id, middle);
    rest(&mut s, 1.5);
    assert!(clamped(&s, id));
    let before = s.debris.bodies[s.debris.find(id).unwrap()].cells;
    let at = Vec3::new(middle.x, middle.y + 10., 170.);
    look(&mut s, at, middle + Vec3::new(0., 20., 0.));
    let n = s.debris.bodies.len();
    // One sweep straight across takes a slice off.
    look(&mut s, at, middle + Vec3::new(-60., 20., 0.));
    work(&mut s, Tool::Laser, 120, [0.015, 0.]);
    rest(&mut s, 0.5);
    let left = s.debris.bodies[s.debris.find(id).unwrap()].cells;
    println!("{before} to {left}, {} more", s.debris.bodies.len() - n);
    assert!(left < before, "{}", s.message);
    assert!(s.debris.bodies[s.debris.find(id).unwrap()].rest.is_some());
}
/// Cells of the crew's ship and of the wreck, whichever they are closer to.
fn mass(s: &Sim) -> (u32, u32) {
    let n = |v: &nominal::Volume| v.counts.iter().sum::<u32>();
    let (here, there) = (n(&s.hull), n(&s.other.as_ref().unwrap().hull));
    if s.derelict {
        (there, here)
    } else {
        (here, there)
    }
}
#[test]
fn the_laser_spares_the_ship() {
    for tool in [Tool::Laser, Tool::Saw] {
        let mut s = job();
        let (middle, _, _) = bay(&s);
        look(&mut s, middle, middle - Vec3::Y * 50.);
        let before = mass(&s).0;
        work(&mut s, tool, 120, [0.02, 0.01]);
        assert_eq!(mass(&s).0, before);
        // Indoors too, and from outside.
        s.pos = s.ship.pods[0].center;
        work(&mut s, tool, 120, [0.02, 0.01]);
        assert_eq!(mass(&s).0, before);
    }
}
/// In front of equipment on the wreck, looking at it from straight out.
fn meet(s: &mut Sim, k: usize) {
    let m = s.job.as_ref().unwrap().mounts[k].clone();
    let flight = if s.derelict {
        &s.flight
    } else {
        &s.other.as_ref().unwrap().flight
    };
    let mid = (m.lo + m.hi + 1).as_vec3() * 0.5;
    let space = |f: &nominal::flight::Flight, p: Vec3| f.pos + f.attitude * (p - f.pivot) * 0.05;
    let top = mid + m.out.as_vec3() * 45.;
    let (a, b) = (space(flight, top), space(flight, mid));
    let (at, to) = (s.local(a), s.local(b));
    look(s, at, to);
}
#[test]
fn the_laser_cuts_the_wreck() {
    let mut s = job();
    // Let its hatches come to rest first.
    rest(&mut s, 5.);
    meet(&mut s, 0);
    let before = mass(&s);
    assert!(s.scrap_ahead(s.torch()).is_some());
    work(&mut s, Tool::Laser, 30, [0.01, 0.]);
    let after = mass(&s);
    assert!(after.1 < before.1);
    assert_eq!(after.0, before.0, "only the wreck");
}
/// Equipment comes off a wreck in one piece, and still works.
#[test]
fn the_saw_frees_equipment_whole() {
    let mut s = job();
    let mounts = s.job.as_ref().unwrap().mounts.clone();
    let mut freed = 0;
    for name in ["HEAVY RCS BLOCK", "RADIATOR WING"] {
        let all = (0..mounts.len()).filter(|k| mounts[*k].name == name);
        // One that is out in the open.
        for k in all {
            meet(&mut s, k);
            s.velocity = Vec3::ZERO;
            if s.aimed_mount().is_none_or(|(_, n)| n != k) {
                continue;
            }
            let n = s.debris.bodies.len();
            let ticks = (nominal::tune::SAW_TIME.get() / DT) as usize + 3;
            work(&mut s, Tool::Saw, ticks, [0.; 2]);
            assert!(s.message.contains("IS FREE"), "{}", s.message);
            assert!(s.debris.bodies.len() > n);
            let size = mounts[k].hi - mounts[k].lo + 1;
            let b = s.debris.bodies.iter().rev().find(|b| b.size == size);
            let b = b.expect("all of it");
            assert!(s.describe(b).starts_with(name), "{}", s.describe(b));
            assert!(size.max_element() <= nominal::haul::MOUTH, "{name} fits");
            freed += 1;
            break;
        }
    }
    assert_eq!(freed, 2);
}
/// The same from a piece that has been cut off already.
#[test]
fn the_saw_works_on_loose_pieces() {
    let mut s = job();
    let o = s.other.as_mut().unwrap();
    o.hull.rect([0, 0, 376], [447, 447, 379], 0);
    s.visit(|s| s.fracture());
    s.step(Input::default());
    let mounts = s.job.as_ref().unwrap().mounts.clone();
    let mut done = false;
    'all: for i in 0..s.debris.bodies.len() {
        let b = &s.debris.bodies[i];
        let (id, lo, hi) = (b.id, b.origin, b.origin + b.size - 1);
        for (k, m) in mounts.iter().enumerate() {
            if m.lo.cmplt(lo).any() || m.hi.cmpgt(hi).any() {
                continue;
            }
            let b = &s.debris.bodies[i];
            let mid = (m.lo + m.hi + 1).as_vec3() * 0.5;
            let space = |p: Vec3| b.pos + b.rotation * (p - b.middle()) * 0.05;
            let (a, c) = (space(mid + m.out.as_vec3() * 45.), space(mid));
            let (at, to) = (s.local(a), s.local(c));
            look(&mut s, at, to);
            if s.aimed_mount()
                .is_none_or(|(h, n)| h.body != Some(id) || n != k)
            {
                continue;
            }
            let cells = s.debris.bodies[i].cells;
            let ticks = (nominal::tune::SAW_TIME.get() / DT) as usize + 3;
            work(&mut s, Tool::Saw, ticks, [0.; 2]);
            assert!(s.message.contains("IS FREE"), "{}", s.message);
            let left = s.debris.bodies[s.debris.find(id).unwrap()].cells;
            assert!(left < cells);
            done = true;
            break 'all;
        }
    }
    assert!(done);
}
/// Scrap goes in, cubes come out, and nothing is lost on the way.
#[test]
fn scrap_becomes_cubes_that_stack() {
    let mut s = job();
    let filled = |s: &Sim, tray: bool| -> usize {
        let p = s.piles.iter().filter(|p| p.outlet() == tray);
        p.map(|p| p.count().0).sum()
    };
    let (_, room) = s.penned();
    assert!(room > 0);
    s.press.scrap = 12.4 * nominal::press::LOAD;
    let (t, cr) = s.takings();
    rest(&mut s, 30.);
    let tray = filled(&s, true);
    assert!(
        tray > 1 && s.hoppers().0 > 0.,
        "the tray fills up, then it waits"
    );
    assert!((s.takings().0 - t).abs() < 1e-3);
    let hull = s.hull.counts.iter().sum::<u32>();
    // Carry some over, one on top of the other.
    let pen = s.piles.iter().position(|p| !p.outlet()).unwrap();
    for n in 0..3 {
        let from = s.piles.iter().position(|p| p.outlet()).unwrap();
        let k = (0..s.piles[from].cubes.len())
            .rev()
            .find(|&k| s.piles[from].top(k) == Some(k))
            .unwrap();
        let (lo, hi) = s.piles[from].place(k);
        let mid = (lo + hi + 1).as_vec3() * 0.5;
        look(&mut s, mid - Vec3::Z * 40., mid);
        assert_eq!(s.aimed_stored(), Some((from, k)));
        s.act(Action::Primary);
        assert!(s.carry.is_some(), "{}", s.message);
        // With one in hand there is no taking another.
        let held = s.carry;
        // Down onto the first place.
        let (lo, hi) = s.piles[pen].place(0);
        let floor = ((lo + hi + 1).as_vec3() * 0.5).with_y(lo.y as f32);
        look(
            &mut s,
            floor + Vec3::new(30., 60., 0.),
            floor + Vec3::Y * 14. * n as f32,
        );
        let (p, at) = s.stack_ahead().expect("a place");
        assert_eq!(p, pen);
        assert_eq!(s.offer(), Some(Offer::Stack(p, at)));
        assert_eq!(s.carry, held);
        s.act(Action::Primary);
        assert_eq!(filled(&s, false), n + 1, "{}", s.message);
        assert!(s.carry.is_none());
        let (lo, _) = s.piles[pen].place(at);
        let (base, _) = s.piles[pen].place(0);
        assert_eq!(lo.y - base.y, n as i32 * nominal::press::CUBE, "on top");
    }
    rest(&mut s, 10.);
    assert_eq!(filled(&s, true), tray, "and more come out");
    assert!(s.hull.counts.iter().sum::<u32>() > hull);
    let (t2, cr2) = s.takings();
    assert!((t2 - t).abs() < 1e-2 && (cr2 - cr).abs() < 2., "{t} {t2}");
    // They hold together with the ship.
    let n = s.debris.bodies.iter().filter(|b| b.owner == 0).count();
    s.fracture();
    assert_eq!(s.debris.bodies.iter().filter(|b| b.owner == 0).count(), n);
}
/// Empty hands and nothing else in the pens.
fn hand(s: &mut Sim, item: Item) {
    s.items.push(item);
    s.carry = Some(s.items.len() - 1);
    s.tool = Tool::Hands;
}
fn scrap_cube() -> Item {
    let w = nominal::salvage::Worth {
        tonnes: 1.,
        ..Default::default()
    };
    nominal::press::cube(w, Vec3::ZERO).unwrap()
}
/// Pens take one of everything on top of each other, and give it back unchanged.
#[test]
fn anything_stacks_in_a_pen() {
    use nominal::modules::catalog;
    let mut s = job();
    let pen = s.piles.iter().position(|p| !p.outlet()).unwrap();
    let (lo, hi) = s.piles[pen].place(0);
    let floor = ((lo + hi + 1).as_vec3() * 0.5).with_y(lo.y as f32);
    let eye = floor + Vec3::new(30., 58., 0.);
    let mut left = Vec::new();
    for (kind, spec) in catalog().items.iter().enumerate() {
        // Tools go on the belt instead.
        if spec.tool.is_none() {
            left.push(kind);
        }
    }
    for kinds in left.chunks(3) {
        let mass = s.mass;
        for (n, &kind) in kinds.iter().enumerate() {
            look(&mut s, eye, floor + Vec3::Y * (14 * n) as f32);
            hand(&mut s, Item::new(kind, eye));
            let Some(Offer::Stack(p, at)) = s.offer() else {
                panic!("{:?}", s.offer())
            };
            assert_eq!(p, pen);
            s.click();
            assert!(s.carry.is_none(), "{}", s.message);
            assert!(s.piles[p].cubes[at].is_some());
        }
        rest(&mut s, 0.1);
        let load: f32 = kinds.iter().map(|k| catalog().items[*k].mass).sum();
        assert!((s.mass - mass - load).abs() < 0.05, "{} {mass}", s.mass);
        let n = s.debris.bodies.len();
        s.fracture();
        assert_eq!(s.debris.bodies.len(), n, "stands on what is below");
        for (n, &kind) in kinds.iter().enumerate().rev() {
            look(&mut s, eye, floor + Vec3::Y * (14 * n + 6) as f32);
            s.click();
            let i = s.carry.expect("the top one");
            assert_eq!(s.items[i].kind, kind);
            s.carry = None;
            s.items.remove(i);
        }
    }
}
/// Slots take cubes, even on a rack that hangs over a pen.
#[test]
fn cubes_go_on_cargo_racks() {
    let mut s = job();
    let used: Vec<usize> = s.items.iter().filter_map(|i| i.slot).collect();
    let (_, lo, hi) = bay(&s);
    let medium = |p: &nominal::items::Slot| {
        p.size == nominal::modules::Size::Medium && p.pos.cmpgt(lo).all() && p.pos.cmplt(hi).all()
    };
    let i = (0..s.slots.len()).find(|i| !used.contains(i) && medium(&s.slots[*i]));
    let i = i.expect("a rack in the bay");
    let slot = s.slots[i];
    let eye = slot.pos + slot.up.as_vec3() * 40.;
    look(&mut s, eye, slot.pos);
    let before = s.takings();
    hand(&mut s, scrap_cube());
    let Some(Offer::Stow(k)) = s.offer() else {
        panic!("{:?}", s.offer())
    };
    s.click();
    assert_eq!(s.items.last().unwrap().slot, Some(k));
    assert!(s.takings().1 > before.1, "it counts there too");
    // And back off again.
    s.click();
    assert!(s.carry.is_some());
}
/// The magnets outside hold loose items as well as chunks.
#[test]
fn scrap_racks_take_items() {
    let mut s = job();
    let p = s.ship.pods.iter().find(|p| p.spec.name == "SCRAP RACK");
    let (lo, hi) = p.unwrap().hold.unwrap();
    let on = |c: IVec3| c.cmpge(lo - 2).all() && c.cmple(hi).all();
    let k = s.piles.iter().position(|p| on(p.place(0).0)).expect("room");
    assert!(s.piles[k].count().1 > 0);
    let plates = nominal::modules::item("PLATES").unwrap();
    s.place_item(k, 0, Item::new(plates, Vec3::ZERO));
    let place = s.piles[k].next(0).expect("room on top");
    s.place_item(k, place, scrap_cube());
    let n = s.debris.bodies.len();
    s.fracture();
    assert_eq!(s.debris.bodies.len(), n);
}
/// Nothing aboard is there just to be carried around.
#[test]
fn every_item_has_a_use() {
    for i in &nominal::modules::catalog().items {
        let sells = ["SCRAP_CUBE", "PART_CRATE"].contains(&i.id.as_str())
            || nominal::asteroid::ORES.iter().any(|o| o.cube == i.id);
        let used = !i.feeds.is_empty() || i.foam || i.plate || i.tool.is_some();
        let used =
            used || i.arms || i.heals || i.oxygen || i.charge || i.wire || i.breather || i.tank;
        // Or somebody who picks it up has something new to do.
        let all = nominal::quest::quests().iter();
        let begins = all.filter_map(|q| q.start.item.as_ref()).any(|b| *b == i.id);
        assert!(used || sells || begins, "{}", i.name);
    }
}
/// A working part keeps its price in a crate of its own.
#[test]
fn working_parts_are_crated() {
    let mut s = job();
    let w = nominal::salvage::Worth {
        tonnes: 0.9,
        parts: vec![(0, true)],
        ..Default::default()
    };
    let price = s.price(&w);
    s.press.crates.push(w);
    let before = s.takings().1;
    rest(&mut s, 3.);
    assert!(s.press.crates.is_empty());
    assert_eq!(s.takings().1, before);
    assert!(before >= price && price > 0.9 * SCRAP);
}
/// Suits fill up beside the station in the hangar, and not elsewhere in it.
/// The station hangs off the same pipe as the doors, and the open front has none.
#[test]
fn the_oxygen_station_needs_its_pipe() {
    use nominal::{
        life::{BAND, PIPE},
        parts::{Design, HULLS},
    };
    let text = HULLS.iter().find(|p| p.0 == "SALVAGE TUG").unwrap().1;
    let mut s = Sim::from_design(&Design::from_text(text).unwrap());
    s.step(Default::default());
    let k = s.ship.pods.iter().position(|p| p.mount.hose.is_some());
    let k = k.expect("a hangar");
    let (lo, hi) = s.ship.pods[k].mount.oxygen.unwrap();
    s.pos = ((lo + hi).as_vec3() * 0.5).with_z(lo.z as f32 - 20.);
    assert!(s.near_oxygen() == Some(k) && s.at_oxygen());
    let c = s.ship.pods[k].center;
    let front = (0..60).any(|z| {
        let p = Vec3::new(c.x, c.y + 55., c.z - 30. - z as f32);
        matches!(s.hull.get(p.as_ivec3()), PIPE | BAND)
    });
    assert!(!front, "a pipe across the front");
    let (a, b) = s.ship.pods[k].mount.hose.unwrap();
    let at = (a + b).as_vec3() * 0.5 + 0.5;
    s.hull.cut(at, at + 0.1, 3.);
    s.fracture();
    s.step(Default::default());
    assert!(s.hose_cut(k) && !s.at_oxygen());
    assert!(s
        .valves()
        .iter()
        .all(|v| v.supply != nominal::life::Supply::Cut));
}
#[test]
fn the_hangar_has_oxygen() {
    let mut s = job();
    let mut pods = s.ship.pods.iter();
    let (lo, hi) = pods.find_map(|p| p.mount.oxygen).expect("a station");
    let at = (lo + hi + 1).as_vec3() * 0.5 - Vec3::Z * 30.;
    s.crew.tank = 60.;
    look(&mut s, at, at + Vec3::Z);
    assert!(s.at_oxygen());
    rest(&mut s, 1.);
    assert!(s.crew.tank > 60.);
    let (_, lo, _) = bay(&s);
    look(&mut s, at.with_z(lo.z), at);
    s.crew.tank = 60.;
    rest(&mut s, 1.);
    assert!(s.crew.tank < 60.);
}
/// Pieces knock against hulls instead of passing through them.
#[test]
fn pieces_do_not_pass_through_walls() {
    let mut s = job();
    let id = engine(&mut s);
    let (middle, lo, hi) = bay(&s);
    put(&mut s, id, middle);
    // Too fast for the magnets, at the back wall.
    let i = s.debris.find(id).unwrap();
    let rush = s.flight.attitude * Vec3::Z * 6.;
    s.debris.bodies[i].velocity += rush;
    for _ in 0..240 {
        s.step(Input::default());
        let p = place(&s, id);
        assert!(p.z < hi.z && p.y > lo.y && p.y < hi.y, "{p}");
    }
    assert!(clamped(&s, id), "caught in the end");
}
/// And neither does the crew.
#[test]
fn pieces_are_solid_to_people() {
    let mut s = job();
    let id = engine(&mut s);
    let (middle, _, _) = bay(&s);
    put(&mut s, id, middle);
    rest(&mut s, 1.5);
    let at = Vec3::new(middle.x + 20., middle.y, 172.);
    look(&mut s, at, at - Vec3::Z);
    for _ in 0..240 {
        s.step(Input {
            axes: Vec3::NEG_Z,
            ..Default::default()
        });
        let i = s.debris.find(id).unwrap();
        let b = &s.debris.bodies[i];
        let p = b.back(s.global(s.pos)).floor().as_ivec3();
        assert_eq!(s.debris.cell(b, p), 0);
    }
}
/// Down to the last bit, a wreck can be brought in whole.
#[test]
fn the_last_of_a_wreck_comes_loose() {
    let mut s = job();
    let o = s.other.as_mut().unwrap();
    o.hull.rect([0, 0, 0], [447, 447, 340], 0);
    o.hull.rect([0, 0, 380], [447, 447, 511], 0);
    s.visit(|s| s.fracture());
    // Somebody was aboard.
    s.board();
    assert!(!s.mine);
    s.step(Input::default());
    assert!(s.other.is_none() && s.mine, "{}", s.message);
    assert_eq!(s.wreck_left(), 0.);
    assert!(s.debris.bodies.iter().any(|b| b.owner == 1));
    // The way home does not need it.
    sit(&mut s, Role::Bridge);
    s.flight.pos = s.job.as_ref().unwrap().gate;
    rest(&mut s, 30.);
    assert!(s.at_station() && s.other.is_some(), "{}", s.message);
}
#[test]
fn blacking_out_costs_a_fee() {
    let mut s = job();
    s.pos = s.flight.pivot + Vec3::Y * 500.;
    s.crew.suited = false;
    rest(&mut s, nominal::locker::BREATH + 6.);
    assert!(!s.crew.lost && s.crew.suited, "{}", s.message);
    assert!(s.job.as_ref().unwrap().fees > 0.);
    let c = s.pos.floor().as_ivec3();
    assert!(s.hull.get(c) == 0 && s.pressure().unwrap() > 0.1);
}
/// Many pieces lying about must not slow the game down.
#[test]
fn a_full_hangar_is_no_strain() {
    let mut s = job();
    let o = s.other.as_mut().unwrap();
    for z in [140, 190, 240, 290, 340, 390, 440] {
        o.hull.rect([0, 0, z], [447, 447, z + 3], 0);
    }
    for x in [190, 222, 256, 290] {
        o.hull.rect([x, 0, 0], [x + 2, 447, 511], 0);
    }
    o.hull.rect([0, 222, 0], [447, 225, 511], 0);
    s.visit(|s| s.fracture());
    // The middle one, since other tests run at the same time.
    let mut spent: Vec<f32> = (0..600)
        .map(|_| {
            let start = std::time::Instant::now();
            s.step(Input::default());
            start.elapsed().as_secs_f32() * 1000.
        })
        .collect();
    spent.sort_by(f32::total_cmp);
    let spent = spent[300];
    println!("{} pieces, {spent:.2} ms a tick", s.debris.bodies.len());
    assert!(s.debris.bodies.len() > 15);
    assert!(spent < 5., "{spent}");
    assert!(s.debris.bodies.iter().all(|b| b.pos.is_finite()));
}
/// The way to work: from the deck down into the lock, and out into the hangar.
#[test]
fn the_hangar_can_be_reached_on_foot() {
    let mut s = job();
    let room = |s: &Sim, name: &str| {
        let p = s.ship.pods.iter().find(|p| p.spec.name == name);
        p.unwrap().center
    };
    let lock = room(&s, "BAY LOCK");
    let go = |s: &mut Sim, from: Vec3, to: Vec3| {
        look(s, from, to);
        s.act(Action::Hatch);
        rest(s, 1.5);
        for _ in 0..600 {
            if s.pos.distance(to) < 14. {
                break;
            }
            let d = s.head.inverse() * (to - s.pos).normalize();
            s.step(Input {
                axes: d,
                ..Default::default()
            });
        }
        assert!(s.pos.distance(to) < 20., "{} to {to}: {}", s.pos, s.message);
        s.velocity = Vec3::ZERO;
    };
    let above = lock + Vec3::Y * 64.;
    go(&mut s, above + Vec3::new(3., 0., 0.), lock);
    let bay = lock - Vec3::Z * 70.;
    let at = s.pos;
    go(&mut s, at, bay);
    assert!(s.in_hangar(), "{}", s.pos);
    let deck = s.ship.pods.iter().position(|p| p.spec.role == Role::Bridge);
    println!(
        "deck {:.3}",
        s.cabin.as_ref().unwrap().air.pressure(deck.unwrap())
    );
}
/// Hold one key down and see how far the gripper gets, second by second.
fn haul(s: &mut Sim, axes: Vec3, seconds: usize) -> Vec<f32> {
    (0..seconds)
        .map(|_| {
            let from = s.arm.as_ref().unwrap().at;
            for _ in 0..60 {
                s.step(Input {
                    axes,
                    ..Default::default()
                });
            }
            s.arm.as_ref().unwrap().at.distance(from)
        })
        .collect()
}
/// A held key keeps the arm moving, whatever it carries, and it still answers
/// after letting go in the middle of a move.
#[test]
fn the_arm_keeps_moving_while_a_key_is_held() {
    for tonnes in [0., 5., 60.] {
        let mut s = job();
        sit(&mut s, Role::Arm);
        if tonnes > 0. {
            let id = if tonnes < 10. {
                engine(&mut s)
            } else {
                let o = s.other.as_mut().unwrap();
                o.hull.rect([0, 0, 300], [447, 447, 303], 0);
                s.visit(|s| s.fracture());
                s.step(Input::default());
                let b = s.debris.bodies.iter().max_by_key(|b| b.cells);
                b.unwrap().id
            };
            let a = s.arm.as_ref().unwrap();
            let mut far = 400.;
            let (at, ahead) = (a.at, a.ahead());
            while s.in_grasp().is_none() && far > 0. {
                put(&mut s, id, at + ahead * far);
                far -= 4.;
            }
            s.act(Action::Primary);
            assert!(s.arm.as_ref().unwrap().hold.is_some(), "{}", s.message);
        }
        let went = haul(&mut s, Vec3::X, 3);
        let back = haul(&mut s, Vec3::NEG_X, 6);
        // Let go in the middle of a move, with the key still down.
        if tonnes > 0. {
            assert!(s.arm.as_ref().unwrap().hold.is_some(), "{}", s.message);
            s.act(Action::Primary);
            assert!(s.arm.as_ref().unwrap().hold.is_none());
        }
        let free = haul(&mut s, Vec3::Y, 2);
        println!("KEY {tonnes} t right {went:.0?} left {back:.0?} let go, up {free:.0?}");
        assert!(went[1..].iter().all(|w| *w > 1.), "{went:?}");
        // It takes a while to turn a heavy load around.
        assert!(back[2..].iter().all(|w| *w > 1.), "{back:?}");
        assert!(free[1] > 1., "{free:?}");
    }
}
/// At full stretch it slides around instead of stopping dead, and comes back.
#[test]
fn the_arm_is_not_stuck_at_the_end_of_its_reach() {
    let mut s = job();
    sit(&mut s, Role::Arm);
    haul(&mut s, Vec3::NEG_Z, 20);
    assert!(s.arm.as_ref().unwrap().stretched);
    let along = haul(&mut s, Vec3::new(1., 0., -0.3), 2);
    let back = haul(&mut s, Vec3::Z, 2);
    println!("KEY end along {along:.0?} back {back:.0?}");
    assert!(along[1] > 1. && back[1] > 1.);
    assert!(!s.arm.as_ref().unwrap().stretched);
}
/// Swinging a chunk around on the end of the arm keeps hold of it.
#[test]
fn the_arm_turns_what_it_holds() {
    let mut s = job();
    sit(&mut s, Role::Arm);
    let id = engine(&mut s);
    let a = s.arm.as_ref().unwrap();
    let ahead = a.at + a.ahead() * 46.;
    let start = a.turn;
    put(&mut s, id, ahead);
    s.act(Action::Primary);
    for _ in 0..360 {
        s.step(Input {
            turn: [0.01, 0.],
            ..Default::default()
        });
    }
    let a = s.arm.as_ref().unwrap();
    let turned = a.turn.angle_between(start);
    println!("KEY turned {turned:.2}");
    assert!(a.hold.is_some() && turned > 0.1, "{turned} {}", s.message);
}
/// Ships without a hangar bring a piece home in a cage on the outside.
#[test]
fn cages_bring_pieces_home() {
    for (name, text) in HULLS {
        let d = Design::from_text(text).unwrap();
        let bay = |p: &nominal::parts::Part| p.module.shape == nominal::modules::Shape::Hangar;
        if d.parts.iter().any(bay) {
            continue;
        }
        let mut s = supplied(Sim::salvage(&d, 7, 1, false));
        let cage = s.ship.pods.iter().find(|p| p.spec.name == "SALVAGE CAGE");
        let (a, b) = cage.expect(name).hold.unwrap();
        let middle = (a + b + 1).as_vec3() * 0.5;
        // A block out of the wreck.
        let o = s.other.as_mut().unwrap();
        let room = o.ship.pods.iter().rfind(|p| p.bounds.is_some());
        let p = room.unwrap().center.as_ivec3() - IVec3::Y * 28;
        for d in [-20, 20] {
            for k in 0..3 {
                let (mut lo, mut hi) = (p - 22, p + 22);
                (lo[k], hi[k]) = (p[k] + d - 1, p[k] + d + 1);
                o.hull.rect(lo.to_array(), hi.to_array(), 0);
            }
        }
        s.visit(|s| s.fracture());
        s.step(Input::default());
        let small = s.debris.bodies.iter();
        let small = small.filter(|b| !b.drone && b.size.max_element() <= 50);
        let id = small.max_by_key(|b| b.cells).expect("a piece").id;
        let size = s.debris.bodies[s.debris.find(id).unwrap()].size;
        assert!(size.max_element() > 30, "{name}: a crumb of {size}");
        let before = s.takings().1;
        put(&mut s, id, middle);
        rest(&mut s, 2.);
        let held = |s: &Sim| s.debris.bodies[s.debris.find(id).unwrap()].rest;
        assert_eq!(held(&s).map(|r| r.0), Some(0), "{name}: not held");
        let at = held(&s).unwrap().1;
        assert!(at.distance(middle) < 6., "{name}: something is in the way");
        assert!(s.takings().1 > before, "{name}: worth nothing");
        // It stays put when the ship moves.
        s.flight.velocity += Vec3::X * 8.;
        s.flight.omega = Vec3::Y * 0.5;
        rest(&mut s, 2.);
        assert_eq!(held(&s).unwrap().1, at, "{name}: it came off");
    }
}
