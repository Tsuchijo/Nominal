mod common;
use common::supplied;
use glam::{IVec3, Quat, Vec3};
use nominal::{
    editor::{Act, Editor},
    flight::Input,
    modules::{all, module, Class, System},
    parts::{rotate, Basis, Design, Gear, Part, HULLS, TURNS},
    ship::{Device, Role},
    sim::{Mode, Sim, Tool},
    yard, BRICKS,
};
/// A ship saved before there were command decks.
fn scout() -> Design {
    Design::from_text(include_str!("old_scout.txt")).unwrap()
}
/// Just its one-tile bridge.
fn bare() -> Design {
    Design::from_text("BRIDGE 0 0 0 0").unwrap()
}
fn preset(i: usize) -> Design {
    Design::from_text(HULLS[i].1).unwrap()
}
fn step(s: &mut Sim, n: usize, axes: Vec3) {
    for _ in 0..n {
        s.step(Input {
            axes,
            ..Default::default()
        })
    }
}
fn look(s: &mut Sim, p: Vec3) {
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (p - s.pos).normalize());
}
fn pods(s: &Sim, r: Role) -> Vec<usize> {
    (0..s.ship.pods.len())
        .filter(|&i| s.ship.pods[i].spec.role == r)
        .collect()
}
fn whole(s: &mut Sim, what: &str) {
    let before = s.hull.counts.iter().sum::<u32>();
    s.fracture();
    assert_eq!(
        before,
        s.hull.counts.iter().sum::<u32>(),
        "{what} has loose pieces: {:?}",
        s.debris
            .bodies
            .iter()
            .map(|b| (b.origin % 64, b.size))
            .collect::<Vec<_>>()
    );
}
/// Every hull module, docked every way up it can be, holds together and gets power.
fn sound(tilt: u8) {
    for m in all().filter(|m| m.mount.is_none() && m.system != System::Helm) {
        let mut fitted = 0;
        for host in ["HUB", "LOADING_BAY", "HOLD"] {
            // Freight rooms are only needed as hosts for cargo ports.
            let cargo = m.ports.iter().any(|p| p.class == Class::Cargo);
            if host != "HUB" && !cargo {
                continue;
            }
            let mut d = bare();
            d.parts.push(Part::new("HUB", [0, 0, 1], 0));
            d.parts.push(Part::new("REACTOR", [-1, 0, 1], 3));
            if host != "HUB" {
                let tiles = &module(host).tiles.clone();
                let p = (0..4)
                    .flat_map(|rot| {
                        tiles
                            .iter()
                            .map(move |t| Part::new(host, [0, 0, 2], rot).shifted(-rotate(*t, rot)))
                    })
                    .find(|p| d.fits(*p).is_ok())
                    .unwrap();
                d.parts.push(p);
            }
            let base = d.parts.len();
            let ports: Vec<_> = d.parts.iter().flat_map(|p| p.ports()).collect();
            for to in ports {
                for rot in tilt * 4..tilt * 4 + 4 {
                    for from in m.ports.iter() {
                        let part = Part {
                            module: m,
                            at: to.tile + to.dir - rotate(from.tile, rot),
                            rot,
                            run: 0,
                            stock: None,
                        };
                        if rotate(from.dir, rot) == -to.dir && d.fits(part).is_ok() {
                            d.parts.push(part);
                        }
                    }
                }
            }
            if d.parts.len() > base {
                fitted += d.parts.len() - base;
                let mut s = Sim::from_design(&d);
                for p in &s.ship.pods {
                    assert!(p.connected, "{m:?} tilt {tilt} has no power");
                }
                whole(&mut s, m.id);
            }
        }
        // Some straight parts only face ports at certain tilts.
        assert!(fitted > 0 || tilt > 0, "{m:?} never fits");
    }
}
#[test]
fn parts_are_sound_upright() {
    sound(0);
    sound(3);
}
#[test]
fn parts_are_sound_pitched() {
    sound(1);
    sound(2);
}
#[test]
fn parts_are_sound_rolled() {
    sound(4);
    sound(5);
}
#[test]
fn presets_are_powered_and_whole() {
    for (name, text) in HULLS {
        let d = Design::from_text(text).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(d.ready(), Ok(()), "{name}");
        assert_eq!(Design::from_text(&d.to_text()), Some(d.clone()));
        let mut s = Sim::from_design(&d);
        for p in &s.ship.pods {
            assert!(p.connected, "{name} {}", p.spec.name);
            assert!(
                p.terminal || p.system == System::None,
                "{name} {}",
                p.spec.name
            );
            assert!(p.fault.is_none());
        }
        let n = s.hull.counts.iter().sum::<u32>();
        s.fracture();
        assert_eq!(n, s.hull.counts.iter().sum::<u32>(), "{name}");
        let a = s.rig.authority;
        assert!(a.weakest_push() > 0., "{name} cannot strafe");
        assert!(a.weakest_turn() > 0., "{name} cannot turn");
    }
}
#[test]
fn walk_to_engine_and_use_it() {
    let mut s = supplied(Sim::from_design(&scout()));
    open(&mut s);
    assert_eq!(s.bay(), Some(0));
    let engine = pods(&s, Role::Engine)[0];
    for _ in 0..60 * 30 {
        if s.pos.z > s.ship.pods[engine].center.z - 4. {
            break;
        }
        step(&mut s, 1, Vec3::Z);
    }
    step(&mut s, 30, Vec3::ZERO);
    assert_eq!(s.bay(), Some(engine), "stopped at {:?}", s.pos);
    s.head = Quat::from_rotation_y(std::f32::consts::PI);
    assert_eq!(s.focus(), Some(Role::Engine));
    let panel = s.ship.pods[engine].mount.panel.unwrap();
    // The first switch on the glass is the main drive.
    let p = panel.corner + panel.across * 10. - Vec3::Y * 4.5;
    look(&mut s, p);
    assert!(s.ship.live(Device::Propulsion));
    s.click();
    assert!(!s.ship.live(Device::Propulsion));
}
#[test]
fn take_helm_and_fly() {
    let mut s = Sim::from_design(&scout());
    let bridge = s.ship.pods[0].mount;
    look(
        &mut s,
        bridge.lever.unwrap().base.as_vec3() + Vec3::new(0.5, -4., 5.),
    );
    assert_eq!(s.point().map(|p| p.0), Some(19));
    s.click();
    assert_eq!(s.mode, Mode::Console(Role::Bridge));
    step(&mut s, 120, Vec3::NEG_Z);
    assert!(s.flight.velocity.z < 0.);
}
/// Dock `id` in the given orientation to a powered hub.
fn docked(id: &str, rot: u8) -> Sim {
    let mut d = bare();
    d.parts.push(Part::new("HUB", [0, 0, 1], 0));
    d.parts.push(Part::new("REACTOR", [0, 0, 2], 0));
    d.parts.push(Part::new("HUB", [0, 0, 3], 0));
    let hosts: Vec<_> = d.parts.iter().flat_map(|p| p.ports()).collect();
    let part = hosts
        .iter()
        .flat_map(|to| {
            module(id).ports.clone().into_iter().map(move |from| Part {
                module: module(id),
                at: to.tile + to.dir - rotate(from.tile, rot),
                rot,
                run: 0,
                stock: None,
            })
        })
        .find(|p| d.fits(*p).is_ok())
        .unwrap_or_else(|| panic!("{id} {rot}"));
    d.parts.push(part);
    Sim::from_design(&d)
}
#[test]
fn guns_work_facing_any_way() {
    for rot in 0..TURNS {
        // The gun stands on the front of the station.
        let d = docked("WEAPONS_STATION", rot).design.unwrap();
        let p = *d.parts.last().unwrap();
        let mut d = d;
        let g = Gear {
            module: module("RAIL_TURRET"),
            tile: p.at,
            dir: rotate(IVec3::NEG_Z, rot),
            slot: 0,
            turn: 0,
            run: 0,
            stock: None,
        };
        d.fits_gear(g).unwrap();
        d.gear.push(g);
        let mut s = Sim::from_design(&d);
        let desk = s.ship.pods[pods(&s, Role::Weapons)[0]].mount;
        s.pos = desk.seat + desk.facing * Vec3::Y * 4.;
        look(&mut s, desk.console.unwrap().as_vec3() + 0.5);
        s.click();
        assert_eq!(s.mode, Mode::Console(Role::Weapons), "turn {rot}");
        s.click();
        assert!(s.guns[0].cooldown > 0., "turn {rot}: {}", s.message);
        let push = s.flight.velocity;
        let rear = -s.guns[0].ahead();
        assert!(push.normalize().dot(rear) > 0.99, "{rot} {push}");
    }
}
#[test]
fn engine_panels_work_any_way_up() {
    for rot in 0..TURNS {
        let mut s = docked("ENGINE", rot);
        let e = pods(&s, Role::Engine)[0];
        let g = s.ship.pods[e].mount.panel.unwrap();
        let glass = g.corner + g.across * 10. + g.down * 4.5;
        s.pos = glass + g.normal() * 14.;
        look(&mut s, glass);
        assert!(s.ship.live(Device::Propulsion), "{rot}");
        s.click();
        assert!(!s.ship.live(Device::Propulsion), "{rot}: {:?}", s.point());
    }
}
#[test]
fn orientations_are_distinct_and_never_mirrored() {
    let mut seen = std::collections::HashSet::new();
    for rot in 0..TURNS {
        let b = Basis::of(rot).0;
        assert_eq!(b[0].cross(b[1]), b[2], "{rot}");
        assert!(seen.insert(b.map(|v| v.to_array())));
        assert!((Basis::of(rot).quat() * Vec3::Y).distance(b[1].as_vec3()) < 1e-5);
    }
}
/// Open every hatch that does not lead outside.
fn open(s: &mut Sim) {
    for h in s.hatches.iter_mut().filter(|h| !h.outer) {
        h.closing = false;
    }
}
/// Float up a tower of tipped hallways, through every hatch.
#[test]
fn towers_are_walkable() {
    let up = (0..TURNS)
        .find(|r| rotate(IVec3::NEG_Z, *r) == IVec3::Y)
        .unwrap();
    let mut d = bare();
    for p in [
        Part::new("HUB", [0, 0, 1], 0),
        Part::new("REACTOR", [0, 0, 2], 0),
        Part::new("HALLWAY", [0, 1, 1], up),
        Part::new("STORAGE_SMALL", [0, 2, 1], up),
        Part::new(
            "LOADING_BAY",
            [0, 3, 1],
            (0..TURNS)
                .find(|r| rotate(IVec3::Z, *r) == IVec3::NEG_Y)
                .unwrap(),
        ),
    ] {
        if d.fits(p).is_ok() {
            d.parts.push(p);
        }
    }
    let storage = d.parts.iter().any(|p| p.module.id == "STORAGE_SMALL");
    assert!(storage, "crew port should face down");
    let mut s = Sim::from_design(&d);
    open(&mut s);
    let hub = s.ship.pods[1].center + 0.5;
    s.pos = hub;
    let top = s.ship.pods.last().unwrap().center.y;
    step(&mut s, 400, Vec3::Y);
    assert!(s.pos.y > top - 5., "stopped at {} of {top}", s.pos.y);
}
/// A loop keeps power through one cut. Two free the piece between them.
#[test]
fn ring_survives_one_cut() {
    // Two halls side by side.
    let ring = "\
        COMMAND_DECK 0 0 0 0\n\
        HALLWAY 0 0 3 0\n\
        HALLWAY 1 0 3 0\n\
        HUB 0 0 4 0\n\
        HUB 1 0 4 0\n\
        REACTOR_HEAVY 0 0 5 0\n\
        BATTERY 1 0 5 0\n\
        ENGINE 0 0 6 0\n\
        ENGINE 1 0 6 0";
    let mut s = Sim::from_design(&Design::from_text(ring).unwrap());
    let hall = s
        .ship
        .pods
        .iter()
        .position(|p| p.spec.name == "HALLWAY")
        .unwrap();
    let seams: Vec<_> = s
        .ship
        .seams
        .iter()
        .filter(|m| {
            let c = (m.aim.0 + m.aim.1) * 0.5;
            [-20., 20.]
                .iter()
                .any(|z| s.ship.tile_pod(c + Vec3::Z * *z) == Some(hall))
        })
        .copied()
        .collect();
    assert_eq!(seams.len(), 2);
    let cut = |s: &mut Sim, i: usize| {
        s.hull.rect(seams[i].cut.0.into(), seams[i].cut.1.into(), 0);
        s.fracture();
    };
    cut(&mut s, 0);
    assert!(s.debris.bodies.is_empty());
    assert!(s.ship.pods.iter().all(|p| p.connected));
    // Some looks brace the two halls to each other.
    let side = s.ship.pods[hall].center.as_ivec3() + glam::IVec3::X * 32;
    let reach = glam::IVec3::new(1, 31, 31);
    s.hull.rect((side - reach).into(), (side + reach).into(), 0);
    let mass = s.mass;
    cut(&mut s, 1);
    assert!(!s.debris.bodies.is_empty());
    assert!(!s.ship.pods[hall].connected);
    assert!(s
        .ship
        .pods
        .iter()
        .enumerate()
        .all(|(i, p)| i == hall || p.connected));
    assert!(s.mass < mass);
}
#[test]
fn a_cut_collar_severs_the_drive() {
    let mut s = Sim::from_design(&scout());
    // The seam is behind the hatch, out of reach while that is shut.
    open(&mut s);
    step(&mut s, 60, Vec3::ZERO);
    let engine = pods(&s, Role::Engine)[0];
    let ahead = |m: &&nominal::ship::Seam| {
        s.ship.tile_pod((m.aim.0 + m.aim.1) * 0.5 + Vec3::Z * 20.) == Some(engine)
    };
    let seam = *s.ship.seams.iter().find(ahead).unwrap();
    s.pos = (seam.aim.0 + seam.aim.1) * 0.5 - Vec3::Z * 15.;
    let p = s.pos + Vec3::new(0., 20., 15.);
    look(&mut s, p);
    s.hull.rect(seam.cut.0.into(), seam.cut.1.into(), 0);
    s.fracture();
    assert!(!s.ship.pods[engine].terminal, "{}", s.message);
    assert!(!s.ship.live(Device::Propulsion));
    let place = s.pos;
    step(&mut s, 60, Vec3::ZERO);
    // Escaping air has dragged the crew along by now. Climb back.
    s.pos = place;
    s.velocity = Vec3::ZERO;
    s.tool = Tool::Foam;
    for _ in 0..90 {
        s.step(Input {
            trigger: true,
            brake: true,
            ..Default::default()
        });
    }
    assert!(s.ship.pods[engine].terminal, "foam should tack it back");
    assert!(!s.ship.pods[engine].connected);
}
#[test]
fn airlock_opens_to_space() {
    let mut s = Sim::from_design(&scout());
    let lock = s
        .ship
        .pods
        .iter()
        .position(|p| p.spec.name == "AIRLOCK")
        .unwrap();
    let outer = s.hatches.iter().position(|h| h.outer).unwrap();
    let c = s.hatches[outer].center.as_vec3() + 0.5;
    s.pos = c - Vec3::X * 24.;
    assert_eq!(s.bay(), Some(lock));
    look(&mut s, c);
    step(&mut s, 60, Vec3::NEG_Z);
    assert!(s.pos.x < c.x, "the outer hatch starts shut");
    s.hatch();
    step(&mut s, 45, Vec3::ZERO);
    for _ in 0..60 * 20 {
        if s.pos.x > c.x + 21. {
            break;
        }
        step(&mut s, 1, Vec3::NEG_Z);
    }
    assert!(s.pos.x > c.x + 20.);
    assert_eq!(s.bay(), None);
}
#[test]
fn second_reactor_adds_power_and_takes_over() {
    let mut s = Sim::from_design(
        &Design::from_text("BRIDGE 0 0 0 0\nREACTOR 0 0 1 0\nREACTOR 0 0 2 0\nENGINE 0 0 3 0")
            .unwrap(),
    );
    let both = s.ship.capacity;
    let r = pods(&s, Role::Distribution);
    for (i, left) in [(0, true), (1, false)] {
        let core = s.ship.pods[r[i]].mount.core.unwrap();
        s.hull.set(core, 0);
        s.survey();
        s.step(Input::default());
        assert_eq!(s.ship.supply, left);
        assert!((s.ship.capacity / both - 0.5).abs() < 0.1);
    }
}
#[test]
fn placement_rules() {
    let mut d = scout();
    let at = |id, x, y, z, rot| Part::new(id, [x, y, z], rot);
    assert!(d.fits(at("BRIDGE", 1, 0, 0, 0)).is_err());
    assert!(d.fits(at("HALLWAY", 0, 0, 1, 0)).is_err());
    // Behind the exhaust, and in front of the airlock.
    assert!(d.fits(at("HALLWAY", 0, 0, 5, 0)).is_err());
    assert!(d.fits(at("HALLWAY", 2, 0, 2, 1)).is_err());
    // A hallway end meets a wall without a port.
    assert!(d.fits(at("HALLWAY", 1, 0, 1, 1)).is_err());
    d.parts.retain(|p| p.module.id != "HALLWAY");
    assert_eq!(d.ready(), Err("RECONNECT THE LOOSE PARTS"));
    assert!(Design::from_text("BRIDGE 0 0 0 0\nHUB 0 0 0 0").is_none());
    assert!(Design::from_text("BRIDGE 0 0 0 9").is_none());
    assert!(Design::from_text("HUB 0 0 0 0").is_none());
    assert!(Design::from_text("BRIDGE 0 0").is_none());
}
/// Build a flyable ship with nothing but mouse positions and clicks.
#[test]
fn build_by_mouse() {
    let mut e = Editor::new(bare());
    for id in ["HALLWAY", "REACTOR", "ENGINE"] {
        e.show(id);
        while e.glide() {}
        // Sweep the view for a spot that offers a mate on the aft side.
        let mut found = false;
        'sweep: for y in -20..20 {
            for x in -30..30 {
                e.aim(Some([x as f32 / 20., y as f32 / 20.]));
                let aft = e.hover.is_some_and(|h| h.dir == IVec3::Z);
                if aft && matches!(e.ghost, Some(Ok(_))) {
                    found = true;
                    break 'sweep;
                }
            }
        }
        assert!(found, "nowhere to put {id}");
        e.place();
    }
    assert_eq!(e.design.ready(), Ok(()));
    let full = e.design.clone();
    e.act(Act::Clear);
    assert_eq!(e.design.parts.len(), 1);
    e.act(Act::Undo);
    assert_eq!(e.design, full);
    e.hover = Some(nominal::editor::Hover {
        part: 3,
        tile: IVec3::ZERO,
        dir: IVec3::Y,
        slot: None,
        gear: None,
    });
    e.remove();
    assert_eq!(e.design.count(module("ENGINE")), 0);
}
#[test]
fn swapping_ships_uploads_only_changes() {
    let mut a = yard::assemble(&scout()).hull;
    let mut same = yard::assemble(&scout()).hull;
    a.dirty.clear();
    same.succeed(&a);
    assert!(same.dirty.is_empty());
    let mut b = yard::assemble(&preset(1)).hull;
    b.succeed(&a);
    assert_eq!(b.id, a.id);
    let marked: std::collections::HashSet<_> = b.dirty.sorted().into_iter().collect();
    for k in 0..BRICKS {
        let r = k * 512..(k + 1) * 512;
        assert_eq!(marked.contains(&k), a.cells[r.clone()] != b.cells[r]);
    }
}
/// Aim at a side of the ship facing `dir` where the picked part fits.
fn aim_at(e: &mut Editor, dir: IVec3) {
    while e.glide() {}
    for y in -40..40 {
        for x in -60..60 {
            e.aim(Some([x as f32 / 40., y as f32 / 40.]));
            if e.hover.is_some_and(|h| h.dir == dir) && matches!(e.ghost, Some(Ok(_))) {
                return;
            }
        }
    }
    panic!("nowhere to put {}", e.module().id);
}
fn ghost(e: &Editor) -> Part {
    match e.ghost {
        Some(Ok(nominal::editor::Ghost::Part(p))) => p,
        g => panic!("{g:?}"),
    }
}
/// Build upward by mouse, and roll parts through every way they fit.
#[test]
fn build_a_tower_by_mouse() {
    let mut d = bare();
    d.parts.push(Part::new("HUB", [0, 0, 1], 0));
    let mut e = Editor::new(d);
    // An ordinary hallway stands on end when it docks to the top of something.
    e.show("HALLWAY");
    aim_at(&mut e, IVec3::Y);
    e.place();
    e.show("CORNER");
    aim_at(&mut e, IVec3::Y);
    let arms = |e: &mut Editor| {
        (0..8)
            .map(|_| {
                e.act(Act::Tip);
                let p = ghost(e);
                let arm = p.ports().find(|p| p.dir != IVec3::NEG_Y).unwrap();
                arm.dir.to_array()
            })
            .collect::<std::collections::HashSet<_>>()
    };
    assert_eq!(arms(&mut e).len(), 4, "a corner can lead off any way");
    e.place();
    assert_eq!(e.design.core().1.y, 2);
    // A corner on a wall can also lead up or down.
    e.show("CORNER");
    aim_at(&mut e, IVec3::X);
    let mut up = false;
    for _ in 0..4 {
        e.act(Act::Tip);
        up |= ghost(&e).ports().any(|p| p.dir == IVec3::Y);
    }
    assert!(up);
    // Engines take on every heading that the port allows.
    e.show("ENGINE");
    aim_at(&mut e, IVec3::X);
    let mut ways = std::collections::HashSet::new();
    for _ in 0..3 {
        e.act(Act::Turn);
        for _ in 0..4 {
            e.act(Act::Tip);
            ways.insert(rotate(IVec3::NEG_Z, ghost(&e).rot).to_array());
        }
    }
    assert!(ways.len() >= 4, "{ways:?}");
    let text = e.design.to_text();
    assert_eq!(Design::from_text(&text), Some(e.design.clone()));
}

/// A hangar is never full of air, so only something that pumps out may lead to it.
#[test]
fn hangars_only_go_on_airlocks() {
    let lock = Design::from_text("COMMAND_DECK 0 0 0 0\nBAY_LOCK 0 -1 1 0\n").unwrap();
    let hangar = Part::new("HANGAR", [-1, -2, -2], 0);
    assert_eq!(lock.fits(hangar), Ok(()));
    assert_eq!(lock.sealed(hangar), Ok(()));
    let hall = Design::from_text("COMMAND_DECK 0 0 0 0\nHUB 0 -1 1 0\n").unwrap();
    assert_eq!(hall.fits(hangar), Ok(()));
    assert!(hall.sealed(hangar).unwrap_err().contains("BAY LOCK"));
    // Nor may a room be put on the other door of a hangar.
    let mut d = lock;
    d.parts.push(hangar);
    let room = Part::new("HUB", [0, -2, 1], 0);
    assert_eq!(d.fits(room), Ok(()));
    assert!(d.sealed(room).unwrap_err().contains("OPEN TO SPACE"));
    // Every ship that comes with the game keeps to it.
    for (name, text) in HULLS {
        let d = Design::from_text(text).unwrap();
        for i in 0..d.parts.len() {
            let mut rest = d.clone();
            let part = rest.parts.remove(i);
            assert_eq!(rest.sealed(part), Ok(()), "{name} {}", part.module.name);
        }
    }
    // Ships from before the rule still load.
    let old = "COMMAND_DECK 0 0 0 0\nHUB 0 -1 1 0\nHANGAR -1 -2 -2 0\n";
    assert!(Design::from_text(old).is_some());
}
#[test]
fn rooms_can_be_inspected() {
    use nominal::editor::Act;
    let text = HULLS.iter().find(|p| p.0 == "SCOUT").unwrap().1;
    let mut e = Editor::new(Design::from_text(text).unwrap());
    let before = e.design.clone();
    assert!(e.inspect, "nothing in hand at first");
    let tags = e.tags();
    assert!(tags.len() > 3, "{tags:?}");
    // Each name is on the room that it belongs to.
    for (uv, name, _) in &tags {
        e.aim(Some(*uv));
        let h = e.hover.expect("a room");
        assert!(h.gear.is_some() || e.design.parts[h.part].module.name == *name);
    }
    let uv = tags[0].0;
    let start = e.pose();
    e.aim(Some(uv));
    let seen = e.target().unwrap();
    assert!(e.ghost.is_none() && e.frame().is_some());
    e.place();
    while e.glide() {}
    assert!(e.close_up() && e.design == before);
    e.aim(None);
    assert_eq!(e.target(), Some(seen), "it stays up with the mouse away");
    e.place();
    while e.glide() {}
    assert!(!e.close_up() && e.cut == 0);
    assert!(e.pose().0.distance(start.0) < 5.);
    // Picking a part goes back to building.
    e.show("HALLWAY");
    assert!(!e.inspect && e.tags().is_empty());
    e.act(Act::Inspect);
    assert!(e.inspect);
}
