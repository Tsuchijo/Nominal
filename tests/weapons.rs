//! Guns on the hull, the desk that works them, and loading them by hand.
mod common;
use common::supplied;
use glam::{IVec3, Vec3};
use nominal::{
    camera::Feed,
    coop::{Action, Frame},
    flight::Input,
    items::Offer,
    modules::{module, Stat, System},
    parts::{rotate, Design, Gear, Part, HULLS, SIDES},
    ship::Role,
    sim::{Mode, Sim},
};
fn preset(name: &str) -> Sim {
    let text = HULLS.iter().find(|p| p.0 == name).unwrap().1;
    supplied(Sim::from_design(
        &Design::from_text(text).expect("valid ship"),
    ))
}
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default())
    }
}
fn gear(id: &str, tile: IVec3, dir: IVec3) -> Gear {
    Gear {
        module: module(id),
        tile,
        dir,
        slot: 0,
        turn: 0,
        run: 0,
        stock: None,
    }
}
fn gun(s: &Sim, kind: System) -> usize {
    s.guns.iter().position(|g| g.kind == kind).unwrap()
}
fn turn(x: f32, y: f32) -> Input {
    Input {
        turn: [x, y],
        ..Default::default()
    }
}
/// A room with nothing around it but a hub behind.
fn plain() -> Design {
    Design::from_text(
        "COMMAND_DECK 0 0 0 0\nHUB 0 0 3 0\nREACTOR_HEAVY 0 0 4 0\nWEAPONS_STATION 1 0 3 3\n\
         HUB -1 0 3 0\nLIFE_SUPPORT -2 0 3 1",
    )
    .expect("valid")
}
#[test]
fn one_desk_works_every_gun() {
    let mut s = preset("GUNSHIP");
    step(&mut s, 2);
    let n = s.guns.len();
    assert_eq!(s.armament().count(), n);
    s.take_gun(0);
    for k in 0..n {
        s.act(Action::Draw(k as u8 + 1));
        assert_eq!(s.gunner(), Some(k));
        assert_eq!(s.shown(0).unwrap().1, Feed::Gun(k));
        let (eye, look, _) = s.sight().expect("a picture");
        let g = &s.guns[k];
        // The camera rides on the line of fire, so what it is centered on is hit.
        let to = eye - g.pivot;
        assert!(to.cross(g.ahead()).length() < 0.01);
        assert!((look * Vec3::NEG_Z).dot(g.ahead()) > 0.9999);
        let before: Vec<f32> = s.guns.iter().map(|g| g.yaw).collect();
        s.step(turn(0.1, 0.));
        for (j, g) in s.guns.iter().enumerate() {
            assert_eq!(g.yaw != before[j], j == k, "only the one in use turns");
        }
    }
    s.act(Action::Draw(n as u8 + 1));
    assert_eq!(s.gunner(), Some(n - 1), "nothing on that key");
}
/// Two desks, and never two people on one gun.
#[test]
fn two_gunners_take_different_guns() {
    let text = HULLS.iter().find(|p| p.0 == "GUNSHIP").unwrap().1;
    let mut s = Sim::salvage(&Design::from_text(text).unwrap(), 5, 1, true);
    let desks: Vec<usize> = (0..s.ship.pods.len())
        .filter(|&i| s.ship.pods[i].system == System::WeaponsStation)
        .collect();
    assert_eq!(desks.len(), 2);
    let sit = |s: &mut Sim, i: usize| {
        let m = s.ship.pods[i].mount;
        s.crew.suited = false;
        s.pos = m.seat + m.facing * Vec3::Y * 4.;
        let to = m.console.unwrap().as_vec3() + 0.5 - s.pos;
        s.head = glam::Quat::from_rotation_arc(Vec3::NEG_Z, to.normalize());
    };
    sit(&mut s, desks[0]);
    s.swap_crew();
    sit(&mut s, desks[1]);
    s.swap_crew();
    let press = |a: Action| Frame {
        actions: vec![a],
        ..Default::default()
    };
    let none = Frame::default();
    s.step_both([&press(Action::Primary), &none]);
    s.step_both([&none, &press(Action::Primary)]);
    assert_eq!(s.gunner(), Some(0), "{}", s.message);
    let theirs = |s: &mut Sim| {
        s.swap_crew();
        let k = s.gunner();
        s.swap_crew();
        k
    };
    assert_eq!(theirs(&mut s), Some(1));
    s.step_both([&none, &press(Action::Draw(1))]);
    assert_eq!(theirs(&mut s), Some(1), "taken");
    s.step_both([&press(Action::Draw(3)), &none]);
    s.step_both([&none, &press(Action::Draw(1))]);
    assert_eq!((s.gunner(), theirs(&mut s)), (Some(2), Some(0)));
}
/// On every side of a room there is a port inside, and a case goes in only there.
#[test]
fn loaded_by_hand_through_the_wall() {
    let room = IVec3::new(-2, 0, 3);
    for (id, case) in [
        ("RAIL_TURRET", "SLUGS"),
        ("CHAIN_TURRET", "SHELLS"),
        ("TORPEDO_LAUNCHER", "TORPEDO"),
        ("AUTOCANNON", "SHELLS"),
        ("BURST_TURRET", "SLUGS"),
        ("FRAG_CANNON", "SHELLS"),
    ] {
        for (side, dir) in SIDES {
            let mut d = plain();
            d.parts.pop();
            d.parts.push(Part::new("STORAGE_SMALL", room.into(), 1));
            let g = gear(id, room, dir);
            if d.fits_gear(g).is_err() {
                // The two ends are doors.
                assert_eq!(dir.y + dir.z, 0, "{side}");
                continue;
            }
            d.gear.push(g);
            let mut s = Sim::from_design(&d);
            let pod = s.guns[0].pod;
            let port = s.ship.pods[pod].mount.port;
            // Shelves cover both side walls, so there it goes in from anywhere.
            println!("{id} {side}: {}", port.is_some());
            assert!(port.is_some() || dir.y == 0, "{id} {side}");
            let port = port.map(|(a, b)| (a + b + 1).as_vec3() * 0.5);
            let kind = nominal::modules::item(case).unwrap();
            let i = s.items.len() - 1;
            s.items[i].kind = kind;
            s.items[i].slot = None;
            s.carry = Some(i);
            s.ship.pods[pod].rounds = 0.;
            let host = s.ship.pods[pod].host.unwrap();
            let middle = s.ship.pods[host].center + 0.5;
            s.pos = port.map_or(middle, |p| p - dir.as_vec3() * 26.);
            assert_eq!(s.bay(), s.ship.pods[pod].host, "{side}: in the room");
            s.head = nominal::camera::level(-dir.as_vec3());
            let n = s.items.len();
            if port.is_some() {
                assert!(!matches!(s.offer(), Some(Offer::Load(_))), "{side}: away");
                s.head = nominal::camera::level(dir.as_vec3());
            }
            assert_eq!(s.offer(), Some(Offer::Load(pod)), "{id} {side}");
            s.click();
            assert_eq!(s.items.len(), n - 1);
            assert!(s.ship.pods[pod].rounds > 0., "{}", s.message);
        }
    }
}
#[test]
fn the_wrong_case_does_not_go_in() {
    let mut s = preset("GUNSHIP");
    let k = gun(&s, System::Railgun);
    let pod = s.guns[k].pod;
    let (a, b) = s.ship.pods[pod].mount.port.unwrap();
    let dir = s.ship.pods[pod].normal.as_vec3();
    s.pos = (a + b + 1).as_vec3() * 0.5 - dir * 26.;
    s.head = nominal::camera::level(dir);
    assert_eq!(s.aimed_port(), Some(pod));
    let id = nominal::modules::item("SHELLS").unwrap();
    let i = s.items.iter().position(|i| i.kind == id).unwrap();
    s.items[i].slot = None;
    s.carry = Some(i);
    s.ship.pods[pod].rounds = 0.;
    assert!(!matches!(s.offer(), Some(Offer::Load(_))));
}
/// On every side a gun can fire, and never into its own ship.
#[test]
fn arcs_and_the_ship_itself() {
    for (side, dir) in SIDES {
        let mut d = plain();
        let at = IVec3::new(1, 0, 3);
        let g = gear("CHAIN_TURRET", at, dir);
        if d.fits_gear(g).is_err() {
            continue;
        }
        d.gear.push(g);
        let mut s = Sim::from_design(&d);
        step(&mut s, 2);
        s.take_gun(0);
        let own: u32 = s.hull.counts.iter().sum();
        let (mut fired, mut stopped) = (0, 0);
        for t in 0..900 {
            let y = if t % 300 < 150 { 0.02 } else { -0.02 };
            s.step(Input {
                trigger: true,
                ..turn(0.03, y)
            });
            if s.guns[0].pulse > 0. {
                fired += 1
            } else {
                stopped += 1
            }
            s.ship.pods.iter_mut().for_each(|p| p.temp = 20.);
            let pod = s.guns[0].pod;
            s.ship.pods[pod].rounds = 100.;
        }
        println!("{side}: fired {fired}, held {stopped}");
        assert!(fired > 0, "{side} {}", s.message);
        assert_eq!(s.hull.counts.iter().sum::<u32>(), own, "{side}");
    }
}
#[test]
fn a_gun_can_be_shot_off() {
    let mut s = preset("GUNSHIP");
    step(&mut s, 2);
    let k = gun(&s, System::Railgun);
    s.take_gun(k);
    assert!(s.sight().is_some());
    let at = s.guns[k].pivot;
    s.hull.cut(at, at, 14.);
    s.fracture();
    step(&mut s, 2);
    assert!(s.sight().is_none(), "no picture");
    s.fire();
    assert!(s.ordnance.shots.is_empty());
    assert_eq!(s.mode, Mode::Console(Role::Weapons));
    let other = gun(&s, System::Chaingun);
    s.act(Action::Draw(other as u8 + 1));
    assert!(s.sight().is_some(), "the rest still work");
    s.fire();
    assert_eq!(s.ordnance.shots.len(), 1, "{}", s.message);
}
#[test]
fn a_torpedo_is_flown_on_the_big_screen() {
    let mut s = preset("GUNSHIP");
    step(&mut s, 2);
    let k = gun(&s, System::Torpedo);
    s.take_gun(k);
    s.fire();
    assert!(s.guiding().is_some(), "{}", s.message);
    step(&mut s, 60);
    let (eye, ..) = s.sight().unwrap();
    assert!(eye.distance(s.pos) > 50.);
    assert_eq!(s.eye().0, s.pos, "still in the chair");
    let other = (k + 1) % s.guns.len();
    s.act(Action::Draw(other as u8 + 1));
    assert!(s.guiding().is_none() && s.ordnance.torpedoes.len() == 1);
}
#[test]
fn the_yard_knows_what_guns_need() {
    let mut d = plain();
    let room = IVec3::new(1, 0, 3);
    d.gear.push(gear("RAIL_TURRET", room, IVec3::Y));
    assert_ne!(d.ready(), Err("ADD A WEAPONS STATION TO WORK THE GUNS"));
    let i = d.parts.iter().position(|p| p.at == room).unwrap();
    d.parts[i] = Part::new("STORAGE_SMALL", room.into(), 3);
    d.gear.push(gear("CAMERA", IVec3::new(0, 0, 1), IVec3::Y));
    d.parts.push(Part::new("ENGINE", [0, 0, 5], 0));
    assert_eq!(d.ready(), Err("ADD A WEAPONS STATION TO WORK THE GUNS"));
    // Nobody can stand inside a truss.
    let mut d = plain();
    d.parts.pop();
    d.parts.push(Part::new("TRUSS", [-2, 0, 3], 1));
    let mount = |id| gear(id, IVec3::new(-2, 0, 3), IVec3::Y);
    let why = d.fits_gear(mount("RAIL_TURRET"));
    assert_eq!(why, Err("NEEDS A ROOM BEHIND IT TO LOAD FROM"));
    assert_eq!(d.fits_gear(mount("BEAM_TURRET")), Ok(()));
    // One more than there are keys for.
    let (mut d, mut n) = (plain(), 0);
    let ids = ["RAIL_TURRET", "CHAIN_TURRET", "BEAM_TURRET"];
    let sides = [IVec3::Y, IVec3::NEG_Y, rotate(IVec3::NEG_Z, 3)];
    let mut why = None;
    for (id, k) in ids.iter().flat_map(|i| (0..6).map(move |k| (i, k))) {
        let tile = IVec3::new([1, -2][k / 3], 0, 3);
        for slot in 0..2 {
            let g = Gear {
                slot,
                ..gear(id, tile, sides[k % 3])
            };
            match d.fits_gear(g) {
                Ok(()) => {
                    d.gear.push(g);
                    n += 1;
                }
                Err(e) if e.contains("SIX") => why = Some(e),
                _ => {}
            }
        }
    }
    assert_eq!((n, why), (6, Some("SIX WEAPONS IS THE MOST")));
}
#[test]
fn presets_have_working_guns() {
    for (name, _) in HULLS {
        let mut s = preset(name);
        step(&mut s, 60);
        for k in 0..s.guns.len() {
            let p = &s.ship.pods[s.guns[k].pod];
            let loads = p.stats.get(Stat::Rounds) >= 1.;
            assert_eq!(p.mount.port.is_some(), loads, "{name} {}", p.spec.name);
            assert!(p.connected && p.terminal);
            s.take_gun(k);
            assert_eq!(s.gunner(), Some(k), "{name}");
            for _ in 0..30 {
                s.step(Input {
                    trigger: true,
                    ..Default::default()
                });
            }
            s.fire();
            assert!(
                s.guns[k].pulse > 0. || s.guiding().is_some(),
                "{name} {}",
                s.message
            );
            s.cut_link();
            step(&mut s, 200);
        }
        let d = s.design.as_ref().unwrap();
        assert_eq!(d.ready(), Ok(()), "{name}");
    }
}
