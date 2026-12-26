use glam::{IVec3, Quat, Vec3};
use nominal::{
    editor::{Act, Editor},
    flight::Input,
    parts::{Design, Kind, Part, CATALOG, PRESETS},
    ship::{Device, Role},
    sim::{Mode, Sim, Tool, DT},
    yard, BRICKS,
};
fn preset(i: usize) -> Design {
    Design::from_text(PRESETS[i].1).unwrap()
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
/// Every part, mated to a hub on each side it can be, holds together.
#[test]
fn parts_are_sound() {
    for kind in CATALOG {
        if kind == Kind::Bridge {
            continue;
        }
        let mut d = Design::default();
        d.parts.push(Part {
            kind: Kind::Hub,
            at: IVec3::Z,
            rot: 0,
        });
        for rot in 0..4 {
            for &(t, p) in kind.ports() {
                for dir in IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
                    if nominal::parts::rotate(p, rot) == -dir {
                        let at = IVec3::Z + dir - nominal::parts::rotate(t, rot);
                        let part = Part { kind, at, rot };
                        if d.fits(part).is_ok() {
                            d.parts.push(part);
                        }
                    }
                }
            }
        }
        assert!(d.parts.len() > 2, "{kind:?} never fits");
        let mut s = Sim::from_design(&d);
        let before = s.hull.counts.iter().sum::<u32>();
        s.fracture();
        assert_eq!(
            before,
            s.hull.counts.iter().sum::<u32>(),
            "{kind:?} has loose pieces: {:?}",
            s.debris
                .bodies
                .iter()
                .map(|b| (b.origin % 64, b.size))
                .collect::<Vec<_>>()
        );
    }
}
#[test]
fn presets_are_powered_and_whole() {
    for (name, text) in PRESETS {
        let d = Design::from_text(text).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(d.ready(), Ok(()), "{name}");
        assert_eq!(Design::from_text(&d.to_text()), Some(d.clone()));
        let mut s = Sim::from_design(&d);
        for p in &s.ship.pods {
            assert!(p.connected, "{name} {}", p.spec.name);
            assert_eq!(
                p.terminal,
                p.mount.console.is_some(),
                "{name} {}",
                p.spec.name
            );
        }
        let n = s.hull.counts.iter().sum::<u32>();
        s.fracture();
        assert_eq!(n, s.hull.counts.iter().sum::<u32>(), "{name}");
        eprintln!(
            "{name}: mass {} agility {:.2} thrust {:.2} load {:.1}/{}",
            s.mass, s.flight.agility, s.flight.thrust, s.ship.load, s.ship.capacity
        );
        step(&mut s, 120, Vec3::ZERO);
        assert!(!s.ship.tripped, "{name}");
    }
}
#[test]
fn walk_to_engine_and_use_it() {
    let mut s = Sim::from_design(&preset(0));
    assert_eq!(s.bay(), Some(0));
    step(&mut s, 235, Vec3::Z);
    step(&mut s, 30, Vec3::ZERO);
    let engine = pods(&s, Role::Engine)[0];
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
    let mut s = Sim::from_design(&preset(0));
    let bridge = s.ship.pods[0].mount;
    look(
        &mut s,
        bridge.lever.unwrap().base.as_vec3() + Vec3::new(0.5, -4., 5.),
    );
    assert_eq!(s.point().map(|p| p.0), Some(19));
    s.click();
    assert_eq!(s.mode, Mode::Console(Role::Bridge));
    step(&mut s, 120, Vec3::NEG_Z);
    assert!(s.flight.velocity.z < -2.);
}
#[test]
fn guns_work_facing_any_way() {
    for rot in 0..4u8 {
        let mut d = Design::default();
        for (kind, at, rot) in [
            (Kind::Hub, IVec3::Z, 0),
            (Kind::Lift, IVec3::new(0, 1, 1), 0),
            (Kind::Reactor, IVec3::new(0, 0, 2), 0),
            (Kind::Hub, IVec3::new(0, 1, 2), 0),
        ] {
            let p = Part { kind, at, rot };
            assert_eq!(d.fits(p), Ok(()));
            d.parts.push(p);
        }
        // Hang the gun off whichever hub side its rear port faces.
        let rear = nominal::parts::rotate(IVec3::Z, rot);
        let host = if rear == IVec3::Z {
            IVec3::new(0, 1, 1)
        } else {
            IVec3::new(0, 1, 2)
        };
        let part = Part {
            kind: Kind::Rail,
            at: host - rear,
            rot,
        };
        assert_eq!(d.fits(part), Ok(()));
        d.parts.push(part);
        let mut s = Sim::from_design(&d);
        let gun = pods(&s, Role::Weapons)[0];
        s.pos = s.ship.pods[gun].mount.seat;
        let g = s.ship.pods[gun].mount.panel.unwrap();
        let glass = g.corner + g.across * 16. - Vec3::Y * 5.;
        look(&mut s, glass);
        s.click();
        assert_eq!(s.mode, Mode::Console(Role::Weapons), "turn {rot}");
        s.click();
        assert!(s.guns[0].cooldown > 0., "turn {rot}: {}", s.message);
        let push = s.flight.velocity;
        assert!(push.normalize().dot(rear.as_vec3()) > 0.99, "{rot} {push}");
    }
}
/// A loop keeps power through one cut. Two free the piece between them.
#[test]
fn ring_survives_one_cut() {
    let mut s = Sim::from_design(&preset(1));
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
fn saw_severs_the_drive() {
    let mut s = Sim::from_design(&preset(0));
    let engine = pods(&s, Role::Engine)[0];
    let ahead = |m: &&nominal::ship::Seam| {
        s.ship.tile_pod((m.aim.0 + m.aim.1) * 0.5 + Vec3::Z * 20.) == Some(engine)
    };
    let seam = *s.ship.seams.iter().find(ahead).unwrap();
    s.pos = (seam.aim.0 + seam.aim.1) * 0.5 - Vec3::Z * 15.;
    let p = s.pos + Vec3::new(0., 20., 15.);
    look(&mut s, p);
    s.tool = Tool::Saw;
    s.click();
    assert!(!s.ship.pods[engine].terminal, "{}", s.message);
    assert!(!s.ship.live(Device::Propulsion));
    step(&mut s, 60, Vec3::ZERO);
    s.tool = Tool::Foam;
    s.click();
    assert!(s.ship.pods[engine].terminal, "foam should tack it back");
    assert!(!s.ship.pods[engine].connected);
}
#[test]
fn airlock_opens_to_space() {
    let mut s = Sim::from_design(&preset(0));
    let lock = s
        .ship
        .pods
        .iter()
        .position(|p| p.spec.name == "AIRLOCK")
        .unwrap();
    let outer = s.hatches.iter().position(|h| h.closing).unwrap();
    let c = s.hatches[outer].center.as_vec3() + 0.5;
    s.pos = c - Vec3::X * 24.;
    assert_eq!(s.bay(), Some(lock));
    look(&mut s, c);
    step(&mut s, 60, Vec3::NEG_Z);
    assert!(s.pos.x < c.x, "the outer hatch starts shut");
    s.hatch();
    step(&mut s, 45, Vec3::ZERO);
    step(&mut s, 90, Vec3::NEG_Z);
    assert!(s.pos.x > c.x + 20.);
    assert_eq!(s.bay(), None);
}
#[test]
fn second_reactor_adds_power_and_takes_over() {
    let mut s = Sim::from_design(&preset(2));
    assert_eq!(s.ship.capacity, 20.);
    let r = pods(&s, Role::Distribution);
    for (i, left) in [(0, true), (1, false)] {
        let core = s.ship.pods[r[i]].mount.core.unwrap();
        s.hull.set(core, 0);
        s.ship.inspect(&s.hull);
        s.ship.solve(DT);
        assert_eq!(s.ship.supply, left);
        assert_eq!(s.ship.capacity, 10.);
    }
}
#[test]
fn placement_rules() {
    let mut d = preset(0);
    let at = |kind, x, y, z, rot| Part {
        kind,
        at: IVec3::new(x, y, z),
        rot,
    };
    assert!(d.fits(at(Kind::Bridge, 1, 0, 0, 0)).is_err());
    assert!(d.fits(at(Kind::Hall, 0, 0, 1, 0)).is_err());
    // Behind the exhaust, and in front of the airlock.
    assert!(d.fits(at(Kind::Hall, 0, 0, 5, 0)).is_err());
    assert!(d.fits(at(Kind::Hall, 2, 0, 2, 1)).is_err());
    // A hallway end meets a wall without a port.
    assert!(d.fits(at(Kind::Hall, 1, 0, 1, 1)).is_err());
    d.parts.retain(|p| p.kind != Kind::Hall);
    assert_eq!(d.ready(), Err("RECONNECT THE LOOSE PARTS"));
    assert!(Design::from_text("BRIDGE 0 0 0 0\nHUB 0 0 0 0").is_none());
    assert!(Design::from_text("BRIDGE 0 0 0 9").is_none());
    assert!(Design::from_text("HUB 0 0 0 0").is_none());
    assert!(Design::from_text("BRIDGE 0 0").is_none());
}
/// Build a flyable ship with nothing but mouse positions and clicks.
#[test]
fn build_by_mouse() {
    let mut e = Editor::new(Design::default());
    for kind in [Kind::Hall, Kind::Reactor, Kind::Engine] {
        e.select(CATALOG.iter().position(|k| *k == kind).unwrap());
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
        assert!(found, "nowhere to put {kind:?}");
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
    });
    e.remove();
    assert_eq!(e.design.count(Kind::Engine), 0);
}
#[test]
fn swapping_ships_uploads_only_changes() {
    let mut a = yard::assemble(&preset(0)).hull;
    let mut same = yard::assemble(&preset(0)).hull;
    a.dirty.clear();
    same.succeed(&a);
    assert!(same.dirty.is_empty());
    let mut b = yard::assemble(&preset(1)).hull;
    b.succeed(&a);
    let marked: std::collections::HashSet<_> = b.dirty.sorted().into_iter().collect();
    for k in 0..BRICKS {
        let r = k * 512..(k + 1) * 512;
        assert_eq!(marked.contains(&k), a.cells[r.clone()] != b.cells[r]);
    }
}
