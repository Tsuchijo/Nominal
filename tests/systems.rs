//! Modules, equipment, fuel, heat, thrusters and freight.
use glam::{IVec3, Quat, Vec3};
use nominal::torpedo::Torpedo;
use nominal::{
    editor::{Act, Editor, Ghost},
    flight::Input,
    items::Offer,
    modules::{all, catalog, item, module, Catalog, Stat, System, STATS},
    parts::{Basis, Design, Gear, Part, PRESETS},
    ship::Device,
    sim::{Sim, Tool},
    systems::Fault,
};
fn ship(text: &str) -> Sim {
    Sim::from_design(&Design::from_text(text).expect("valid ship"))
}
const PLAIN: &str = "BRIDGE 0 0 0 0\nREACTOR 0 0 1 0\nFUEL_TANK 0 0 2 0\nENGINE 0 0 3 0\n";
/// Just the one-tile bridge that older ships have.
fn bare() -> Design {
    Design::from_text("BRIDGE 0 0 0 0").unwrap()
}
fn preset(name: &str) -> Design {
    if name == "SCOUT" {
        return Design::from_text(include_str!("old_scout.txt")).unwrap();
    }
    let p = PRESETS.iter().find(|p| p.0 == name).unwrap();
    Design::from_text(p.1).unwrap()
}
fn step(s: &mut Sim, n: usize, i: Input) {
    for _ in 0..n {
        s.step(i)
    }
}
fn pod(s: &Sim, system: System) -> usize {
    s.ship.pods.iter().position(|p| p.system == system).unwrap()
}
/// Flip every breaker row that feeds a kind of device.
fn toggle(s: &mut Sim, device: Device) {
    let row = s
        .ship
        .circuits
        .iter()
        .find(|c| c.device == device)
        .unwrap()
        .row;
    s.ship.switch(row);
}
fn look(s: &mut Sim, p: Vec3) {
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, (p - s.pos).normalize());
}
/// Sit at the helm so inputs fly the ship.
fn fly(s: &mut Sim) {
    s.mode = nominal::sim::Mode::Console(nominal::ship::Role::Bridge);
    s.pos = s.ship.pods[0].mount.seat;
}
#[test]
fn catalog_is_clean() {
    assert!(catalog().errors.is_empty(), "{:#?}", catalog().errors);
    for m in all() {
        assert!(!m.note.is_empty(), "{m:?} needs a note");
        assert!(m.name.len() <= 16, "{m:?} name is cut off in the yard");
        assert!(m.name.is_ascii() && m.note.is_ascii());
    }
}
/// A new module is a few lines of data, and mistakes are explained.
#[test]
fn modules_come_from_data() {
    let read = |text: &str| Catalog::read(&[("test".into(), text.into())]);
    let base = "[[module]]\nid='A'\nname='A'\ngroup='G'\nshape='room'\nports=['fore','aft']\n\
                stats={mass=2,fuel=4}\n";
    let c = read(&format!(
        "{base}[[module]]\nid='B'\nlike='A'\nname='B'\nstats={{fuel=9}}\n"
    ));
    assert!(c.errors.is_empty(), "{:?}", c.errors);
    let b = c.specs[1].stats(0);
    assert_eq!((b.get(Stat::Mass), b.get(Stat::Fuel)), (2., 9.));
    assert_eq!(c.specs[1].ports.len(), 2);
    for (extra, why) in [
        ("stats={fule=1}", "fule"),
        ("shape='blob'", "blob"),
        ("ports=['left']", "left"),
        ("fixtures=['sofa']", "sofa"),
        ("colour='red'", "colour"),
        ("like='NOPE'", "NOPE"),
        ("like='X'", "itself"),
    ] {
        let like = if extra.contains("like") {
            ""
        } else {
            "like='A'"
        };
        let c = read(&format!(
            "{base}[[module]]\nid='X'\nname='X'\ngroup='G'\n{like}\n{extra}\n"
        ));
        assert_eq!(c.specs.len(), 1, "{extra}");
        assert!(c.errors[0].contains(why), "{extra}: {:?}", c.errors);
    }
}
#[test]
fn stats_vary_by_run_and_repeat() {
    let mut moved = 0;
    for m in all() {
        let plain = m.stats(0);
        for run in 1..200 {
            let s = m.stats(run);
            assert_eq!(s, m.stats(run));
            for info in STATS {
                let (v, base) = (s.get(info.stat), plain.get(info.stat));
                assert!(
                    (v - base).abs() <= base * info.spread + 1e-4,
                    "{m:?} {}",
                    info.key
                );
                moved += (v != base) as usize;
            }
        }
    }
    assert!(moved > 1000);
    // The run is saved with the ship and changes how it flies.
    let mut e = Editor::new(preset("SCOUT"));
    let before = e.preview().rig.authority.forward();
    e.reroll(77);
    let again = Design::from_text(&e.design.to_text()).unwrap();
    assert_eq!(again, e.design);
    assert!(again.parts.iter().all(|p| p.run == 77));
    assert_ne!(Sim::from_design(&again).rig.authority.forward(), before);
    e.act(Act::Undo);
    assert_eq!(e.preview().rig.authority.forward(), before);
}
/// Ships saved before equipment and runs existed.
#[test]
fn old_saves_load() {
    let d = Design::from_text("BRIDGE 0 0 0 0\nHALLWAY 0 0 1 0\nREACTOR 0 0 2 0\nENGINE 0 0 3 0");
    assert_eq!(d.unwrap().ready(), Ok(()));
}
/// Every piece of equipment, on every side, holds together and stays in bounds.
#[test]
fn equipment_is_sound() {
    for m in all().filter(|m| m.mount.is_some()) {
        for host in ["HUB", "TRUSS", "HALLWAY"] {
            let mut d = bare();
            d.parts.push(Part::new("HUB", [0, 0, 1], 0));
            d.parts.push(Part::new(host, [0, 0, 2], 0));
            // Something has to energize the feeds.
            d.parts.push(Part::new("REACTOR", [1, 0, 1], 1));
            let points: Vec<_> = d.parts[2].hardpoints().collect();
            let mut n = 0;
            for h in points {
                let gear = Gear {
                    module: m,
                    tile: h.tile,
                    dir: h.dir,
                    slot: h.slot,
                    turn: n % 4,
                    run: 0,
                };
                if d.fits_gear(gear).is_ok() {
                    d.gear.push(gear);
                    n += 1;
                }
            }
            if host != "HALLWAY" && m.system.limit() > 4 {
                assert!(n > 0, "{m:?} never fits a {host}");
            }
            let mut s = Sim::from_design(&d);
            for p in s.ship.pods.iter().skip(4) {
                assert!(p.connected, "{m:?} on {host} has no feed");
                let (lo, hi) = p.bounds.unwrap();
                assert!(lo.cmpge(IVec3::ZERO).all() && hi.cmplt(nominal::DIM).all());
            }
            let before: u32 = s.hull.counts.iter().sum();
            s.fracture();
            let after: u32 = s.hull.counts.iter().sum();
            assert_eq!(before, after, "{m:?} is loose on {host}");
        }
    }
}
#[test]
fn mounts_stand_square_on_every_side() {
    for dir in IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
        for turn in 0..4 {
            let b = Basis::mount(dir, turn);
            assert_eq!(b.0[1], dir);
            assert_eq!(b.0[0].cross(b.0[1]), b.0[2], "mirrored on {dir} {turn}");
        }
    }
}
#[test]
fn hardpoint_rules() {
    let mut d = Design::from_text(PLAIN).unwrap();
    let gear = |id, tile: [i32; 3], dir, slot| Gear {
        module: module(id),
        tile: tile.into(),
        dir,
        slot,
        turn: 0,
        run: 0,
    };
    let up = IVec3::Y;
    assert_eq!(d.fits_gear(gear("RADIATOR", [0, 0, 1], up, 0)), Ok(()));
    // Small things go on large mounts, not the other way around.
    assert_eq!(d.fits_gear(gear("RCS_QUAD", [0, 0, 1], up, 0)), Ok(()));
    assert_eq!(
        d.fits_gear(gear("RADIATOR", [0, 0, 2], IVec3::X, 0)),
        Err("NEEDS A LARGER HARDPOINT")
    );
    assert_eq!(
        d.fits_gear(gear("RADIATOR", [0, 0, 1], up, 3)),
        Err("NO HARDPOINT HERE")
    );
    d.gear.push(gear("RADIATOR", [0, 0, 1], up, 0));
    assert_eq!(
        d.fits_gear(gear("RCS_QUAD", [0, 0, 1], up, 0)),
        Err("HARDPOINT IN USE")
    );
    assert!(d.fits(Part::new("HUB", [0, 1, 1], 0)).is_err());
    assert_eq!(
        d.fits(Part {
            module: module("RADIATOR"),
            ..Part::new("HUB", [3, 0, 0], 0)
        }),
        Err("THIS GOES ON A HARDPOINT")
    );
    // Equipment leaves with the part that carries it.
    d.remove(1);
    assert!(d.gear.is_empty());
}
#[test]
fn mount_equipment_by_mouse() {
    let mut e = Editor::new(preset("SCOUT"));
    let before = e.design.gear.len();
    e.show("RADIATOR");
    let mut spot = None;
    'sweep: for y in -20..20 {
        for x in -30..30 {
            let uv = [x as f32 / 20., y as f32 / 20.];
            e.aim(Some(uv));
            if matches!(e.ghost, Some(Ok(Ghost::Gear(_)))) {
                spot = Some(uv);
                break 'sweep;
            }
        }
    }
    assert!(spot.is_some(), "no free mount in view");
    e.act(Act::Turn);
    e.place();
    assert_eq!(e.design.gear.len(), before + 1);
    assert_eq!(e.design.gear.last().unwrap().turn, 1);
    // It is now under the mouse, and can be taken off again.
    e.hover = e.hover.map(|h| nominal::editor::Hover {
        gear: Some(before),
        ..h
    });
    e.remove();
    assert_eq!(e.design.gear.len(), before);
}
#[test]
fn parts_list_scales() {
    let mut e = Editor::new(bare());
    let mut seen = std::collections::HashSet::new();
    let offered = catalog().specs.iter().filter(|m| !m.retired).count();
    for _ in 0..offered {
        assert!(e.lines().contains(&nominal::editor::Line::Module(e.pick)));
        seen.insert(e.pick);
        e.walk(1);
    }
    assert_eq!(seen.len(), offered);
    assert!(!seen.iter().any(|i| catalog().specs[*i].retired));
    for c in "large thermal".chars() {
        e.typed(Some(c));
    }
    assert_eq!(e.module().id, "RADIATOR");
}
#[test]
fn engines_burn_fuel_until_dry() {
    let mut s = ship(PLAIN);
    fly(&mut s);
    let full = s.ship.fuel();
    assert!(full > 1.);
    let burn = s.ship.pods[pod(&s, System::Engine)].stats.get(Stat::Burn);
    let ahead = Input {
        axes: Vec3::NEG_Z,
        ..Default::default()
    };
    let heavy = s.mass;
    step(&mut s, 120, ahead);
    let used = full - s.ship.fuel();
    assert!((used - burn * 0.002).abs() < burn * 0.0002, "{used} {burn}");
    assert!(s.mass < heavy, "burned fuel is lost mass");
    assert!(s.flight.velocity.z < -1.);
    for p in &mut s.ship.pods {
        if p.system != System::Reactor {
            p.fuel = 0.;
        }
    }
    step(&mut s, 3, ahead);
    let engine = pod(&s, System::Engine);
    assert_eq!(s.ship.pods[engine].fault, Some(Fault::Dry));
    let v = s.flight.velocity;
    step(&mut s, 60, ahead);
    assert!(s.flight.velocity.distance(v) < 1e-4);
    // Reactors keep their own supply, so the lights stay on.
    assert!(s.ship.supply);
    s.ship.pods[1].fuel = 0.;
    step(&mut s, 3, Input::default());
    assert!(!s.ship.supply);
}
#[test]
fn losing_a_tank_loses_its_fuel() {
    let mut s = ship(PLAIN);
    let before = s.ship.fuel();
    let tank = pod(&s, System::Tank);
    let held = s.ship.pods[tank].fuel;
    s.ship.pods[tank].connected = false;
    assert!((before - s.ship.fuel() - held).abs() < 1e-3);
}
#[test]
fn thrusters_strafe_turn_and_stop() {
    let bare = ship(PLAIN);
    let a = bare.rig.authority;
    assert_eq!(a.push[..5], [0.; 5], "one engine pushes one way");
    assert!(a.push[5] > 1. && a.weakest_turn() < 0.2);
    let mut s = Sim::from_design(&preset("SCOUT"));
    fly(&mut s);
    let fuel = s.ship.fuel();
    let right = Input {
        axes: Vec3::X,
        ..Default::default()
    };
    step(&mut s, 60, right);
    assert!(s.flight.velocity.x > 0.1, "{}", s.flight.velocity);
    assert!(s.ship.fuel() < fuel);
    let turn = Input {
        turn: [0.02, 0.],
        ..Default::default()
    };
    step(&mut s, 10, turn);
    assert!(s.flight.omega.y < -0.01, "{}", s.flight.omega);
    let brake = Input {
        brake: true,
        ..Default::default()
    };
    step(&mut s, 900, brake);
    assert!(s.flight.velocity.length() < 0.01);
    assert!(s.flight.omega.length() < 0.001);
    // Cut every cluster off and the ship cannot strafe.
    toggle(&mut s, Device::Rcs);
    step(&mut s, 60, right);
    assert!(s.flight.velocity.length() < 0.01);
}
/// Far from the middle a thruster turns the ship harder.
#[test]
fn thruster_placement_matters() {
    let at = |z| {
        let s = ship(&format!(
            "{PLAIN}@RCS_QUAD 0 0 {z} port 0 0\n@RCS_QUAD 0 0 {z} starboard 0 0"
        ));
        s.rig.authority.turn[0]
    };
    assert!(at(0) > at(2) * 1.3, "{} {}", at(0), at(2));
}
#[test]
fn heat_needs_radiators() {
    let hot = |text: &str| {
        let mut s = ship(text);
        for p in &mut s.ship.pods {
            // Endless fuel, so only heat matters.
            p.stats.set(Stat::Burn, 0.);
        }
        fly(&mut s);
        let mut tripped = false;
        for _ in 0..60 * 180 {
            s.step(Input {
                axes: Vec3::NEG_Z,
                ..Default::default()
            });
            tripped |= s.ship.pods.iter().any(|p| p.fault == Some(Fault::Hot));
        }
        (tripped, s.coolant)
    };
    let without = hot(PLAIN);
    assert!(without.0, "coolant only reached {}", without.1);
    let with = hot(&format!(
        "{PLAIN}@RADIATOR 0 0 1 up 0 0\n@RADIATOR 0 0 2 up 0 0\n@RADIATOR 0 0 2 down 0 0"
    ));
    assert!(!with.0, "shut down at {}", with.1);
}
#[test]
fn equipment_recovers_after_cooling() {
    let mut s = Sim::from_design(&preset("SCOUT"));
    let e = pod(&s, System::Engine);
    s.ship.pods[e].temp = 130.;
    step(&mut s, 2, Input::default());
    assert_eq!(s.ship.pods[e].fault, Some(Fault::Hot));
    assert!(!s.ship.live(Device::Propulsion));
    step(&mut s, 60 * 120, Input::default());
    assert_eq!(s.ship.pods[e].fault, None);
    assert!(s.ship.live(Device::Propulsion));
}
#[test]
fn evaporator_trades_fuel_for_cooling() {
    // The reactor also sips from the tanks, so compare rates.
    let burned = |on: bool| {
        let mut s = ship(&format!("{PLAIN}@EVAPORATOR 0 0 2 up 0 0"));
        if on {
            toggle(&mut s, Device::Evaporator);
        }
        s.coolant = 90.;
        let fuel = s.ship.fuel();
        step(&mut s, 120, Input::default());
        (fuel - s.ship.fuel(), 90. - s.coolant)
    };
    let (off, on) = (burned(false), burned(true));
    assert!(on.0 > off.0 + 0.02, "starts switched off: {off:?} {on:?}");
    assert!(on.1 > off.1 + 0.5, "{off:?} {on:?}");
}
#[test]
fn solar_needs_sun() {
    let mut s = ship(&format!("{PLAIN}@SOLAR 0 0 2 up 0 0"));
    step(&mut s, 1, Input::default());
    let sunny = s.ship.capacity;
    s.flight.attitude = Quat::from_rotation_z(std::f32::consts::PI);
    step(&mut s, 1, Input::default());
    assert!(sunny > s.ship.capacity + 1.);
}
#[test]
fn armor_resists_cutting() {
    let cut = |text: &str| {
        let mut s = ship(text);
        let tank = s.ship.pods[2].center;
        s.pos = tank + Vec3::new(9., 60., 9.);
        look(&mut s, tank + Vec3::new(9., 0., 9.));
        s.tool = Tool::Laser;
        let n: u32 = s.hull.counts.iter().sum();
        s.click();
        n - s.hull.counts.iter().sum::<u32>()
    };
    let (soft, hard) = (cut(PLAIN), cut(&format!("{PLAIN}@ARMOR 0 0 2 up 0 0")));
    assert!(soft > 0 && hard > 0 && hard * 3 < soft * 2, "{soft} {hard}");
}
/// Every slot in every store is clear of the hull, whatever is put there.
#[test]
fn stored_items_have_room() {
    let mut bad = Vec::new();
    let mut check = |name: &str, s: &Sim| {
        for slot in &s.slots {
            let c = slot.pos.floor().as_ivec3();
            let h = nominal::modules::slot_half(slot.size) - 1;
            assert_ne!(s.hull.get(slot.root), 0, "{name} has no tray");
            let hit = (-h..=h)
                .flat_map(|x| (-h..=h).flat_map(move |y| (-h..=h).map(move |z| (x, y, z))))
                .find(|&(x, y, z)| s.hull.get(c + IVec3::new(x, y, z)) != 0);
            if let Some(o) = hit {
                bad.push(format!("{name} slot at {} blocked at {o:?}", c % 64 - 32));
            }
        }
    };
    for (name, text) in PRESETS {
        check(name, &Sim::from_design(&Design::from_text(text).unwrap()));
    }
    for id in ["STORAGE_SMALL", "STORAGE_MEDIUM", "HOLD"] {
        let mut d = bare();
        d.parts.push(Part::new("HUB", [0, 0, 1], 0));
        let p = (0..4)
            .flat_map(|rot| {
                (-2..3).flat_map(move |x| (-2..4).map(move |z| Part::new(id, [x, 0, z], rot)))
            })
            .find(|p| d.fits(*p).is_ok())
            .unwrap();
        d.parts.push(p);
        check(id, &Sim::from_design(&d));
    }
    assert!(bad.is_empty(), "{bad:#?}");
    for i in &catalog().items {
        assert!(
            i.width <= 2 * nominal::modules::slot_half(i.size),
            "{}",
            i.id
        );
    }
}
#[test]
fn take_carry_and_stow() {
    let mut s = Sim::from_design(&preset("GUNSHIP"));
    let i = s.items.iter().position(|i| i.spec().id == "AMMO").unwrap();
    let from = s.items[i].slot.unwrap();
    let at = s.items[i].pos;
    let room = s.ship.pods[s.ship.tile_pod(at).unwrap()].center;
    s.pos = room + Vec3::Y * 4.;
    look(&mut s, at);
    assert_eq!(s.aimed_item(), Some(i));
    s.click();
    assert_eq!(s.carry, Some(i));
    assert_eq!(s.items[i].slot, None);
    step(&mut s, 60, Input::default());
    assert!(s.items[i].pos.distance(at) > 3., "it should follow");
    let Some(Offer::Stow(back)) = s.offer() else {
        panic!("{:?}", s.offer())
    };
    s.click();
    assert_eq!(s.items[i].slot, Some(back));
    assert_eq!(s.carry, None);
    assert_eq!(back, from);
}
#[test]
fn loose_items_shift_under_thrust() {
    let mut s = Sim::from_design(&preset("FREIGHTER"));
    let i = s.items.iter().position(|i| i.spec().id == "AMMO").unwrap();
    let bay = s
        .ship
        .pods
        .iter()
        .position(|p| p.spec.name == "LOADING BAY")
        .unwrap();
    s.items[i].slot = None;
    s.items[i].pos = s.ship.pods[bay].center;
    fly(&mut s);
    let z = s.items[i].pos.z;
    let ahead = Input {
        axes: Vec3::NEG_Z,
        ..Default::default()
    };
    step(&mut s, 90, ahead);
    assert!(s.items[i].pos.z > z + 5., "it should slide aft");
    let held: Vec<_> = s.items.iter().filter(|i| i.slot.is_some()).collect();
    assert!(!held.is_empty());
    assert!(held.iter().all(|i| i.velocity == Vec3::ZERO));
}
#[test]
fn a_broken_tray_lets_go() {
    let mut s = Sim::from_design(&preset("FREIGHTER"));
    let i = s.items.iter().position(|i| i.slot.is_some()).unwrap();
    let root = s.slots[s.items[i].slot.unwrap()].root;
    s.hull.set(root, 0);
    step(&mut s, 1, Input::default());
    assert_eq!(s.items[i].slot, None);
}
/// The largest container passes through the bay door and into the hold.
#[test]
fn freight_fits_through_cargo_ports() {
    let mut s = Sim::from_design(&preset("FREIGHTER"));
    let bay = s
        .ship
        .pods
        .iter()
        .position(|p| p.spec.name == "LOADING BAY")
        .unwrap();
    let center = s.ship.pods[bay].center;
    let i = s
        .items
        .iter()
        .position(|i| i.kind == item("CONTAINER").unwrap())
        .unwrap();
    // Keep the walker out of the way.
    s.pos = s.ship.pods[0].mount.seat;
    s.items[i].slot = None;
    s.items[i].pos = center - Vec3::Z * 70. + Vec3::Y * 1.5;
    s.items[i].velocity = Vec3::Z * 20.;
    step(&mut s, 180, Input::default());
    assert!(s.items[i].pos.z < center.z - 30., "the door starts shut");
    for h in &mut s.hatches {
        h.closing = false;
    }
    // Air rushing out would blow the container back, so let it all go first.
    let rest = s.items[i].pos;
    for _ in 0..60 * 120 {
        s.step(Input::default());
        s.items[i].pos = rest;
        s.items[i].velocity = Vec3::ZERO;
        if s.cabin.as_ref().unwrap().air.pressure(bay) == 0. {
            break;
        }
    }
    s.items[i].velocity = Vec3::Z * 25.;
    for _ in 0..300 {
        // Nothing else pushes it, so counter the drag of cabin air.
        s.items[i].velocity.z = s.items[i].velocity.z.max(0.1);
        s.step(Input::default());
    }
    let p = s.items[i].pos;
    assert!(p.z > center.z + 40., "stuck at {} of {center}", p);
}
#[test]
fn cargo_and_crew_ports_do_not_mate() {
    let d = Design::from_text("BRIDGE 0 0 0 0\nHUB 0 0 1 0").unwrap();
    // The cargo port faces the hub, or the crew port does.
    assert!(d.fits(Part::new("STORAGE_SMALL", [0, 0, 2], 0)).is_err());
    assert_eq!(d.fits(Part::new("STORAGE_SMALL", [0, 0, 2], 2)), Ok(()));
}
#[test]
fn point_defense_fires_and_is_reloaded_by_hand() {
    let mut s = Sim::from_design(&preset("GUNSHIP"));
    let g = pod(&s, System::PointDefense);
    let rounds = s.ship.pods[g].rounds;
    step(&mut s, 200, Input::default());
    assert_eq!(s.ship.pods[g].rounds, rounds, "nothing to shoot at");
    // Its own torpedoes are left alone. Someone else's are not.
    let top = s.ship.pods[g].center;
    for owner in [s.slot, 1] {
        let pos = s.global(top) + s.ship.pods[g].normal.as_vec3() * 60.;
        s.ordnance.torpedoes.push(Torpedo {
            id: 0,
            pos,
            velocity: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            aim: Quat::IDENTITY,
            age: 1.,
            guided: false,
            operator: 0,
            owner,
            base: Vec3::ZERO,
        });
        step(&mut s, 90, Input::default());
        assert_eq!(s.ordnance.torpedoes.len(), (owner == s.slot) as usize);
        s.ordnance.torpedoes.clear();
    }
    assert!(s
        .ship
        .pods
        .iter()
        .any(|p| p.rounds < rounds && p.system == System::PointDefense));
    // Nothing in the magazine, so somebody has to carry a box.
    s.items.retain(|i| i.spec().id != "SHELLS");
    s.ship.pods[g].rounds = 0.;
    let host = s.ship.pods[g].host.unwrap();
    s.pos = s.ship.pods[host].center;
    let i = s.items.iter().position(|i| i.spec().id == "AMMO").unwrap();
    s.items[i].slot = None;
    s.items[i].pos = s.pos + Vec3::NEG_Z * 15.;
    s.carry = Some(i);
    s.head = Quat::IDENTITY;
    let n = s.items.len();
    assert!(matches!(s.offer(), Some(Offer::Load(_))), "{:?}", s.offer());
    s.tool = Tool::Hands;
    s.click();
    assert_eq!(s.items.len(), n - 1);
    assert_eq!(s.carry, None);
}
/// Number keys change the magazine about to be placed.
#[test]
fn stock_keys_apply_to_new_magazines() {
    let mut e = Editor::new(preset("SCOUT"));
    e.show("REACTOR");
    e.stock(0);
    assert!(e.cases.is_none() && e.message.contains("POINT AT"));
    e.show("MAGAZINE");
    for _ in 0..20 {
        e.stock(1);
    }
    assert_eq!(e.cases, Some([0, 10, 0]));
    assert_eq!(e.magazine().unwrap().cases(), [0, 10, 0]);
}
