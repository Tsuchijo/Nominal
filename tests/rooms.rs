//! Plain rooms, and equipment that stands anywhere inside them.
use glam::{IVec3, Vec3};
use nominal::{
    editor::{Editor, Ghost},
    flight::Input,
    life::Supply,
    modules::{catalog, module, spot, Stat, System},
    parts::{upright, Design, Gear, PRESETS},
    sim::{Mode, Sim},
};
fn gear(w: &[&str]) -> Gear {
    let n = |k: usize| w[k].parse::<i32>().unwrap();
    Gear {
        module: module(w[0]),
        tile: IVec3::new(n(1), n(2), n(3)),
        dir: nominal::parts::SIDES
            .iter()
            .find(|s| s.0 == w[4])
            .unwrap()
            .1,
        slot: n(5) as u16,
        turn: n(6) as u8,
        run: 0,
        stock: None,
    }
}
/// Why a ship cannot be read, line by line.
fn complain(text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut good = String::new();
    let mut out = Vec::new();
    for l in lines {
        let next = format!("{good}{l}\n");
        if Design::read(&next).is_none() {
            let why = Design::read(&good).unwrap();
            let g = l
                .strip_prefix('@')
                .map(|l| gear(&l.split_whitespace().collect::<Vec<_>>()));
            out.push(format!("{l}: {:?}", g.map(|g| why.fits_gear(g))));
        } else {
            good = next;
        }
    }
    out
}
#[test]
fn every_example_can_be_ordered() {
    assert!(catalog().errors.is_empty(), "{:?}", catalog().errors);
    for (name, text) in PRESETS {
        assert_eq!(complain(text), Vec::<String>::new(), "{name}");
        let d = Design::from_text(text).unwrap();
        assert_eq!(d.ready(), Ok(()), "{name}");
        assert_eq!(Design::from_text(&d.to_text()).unwrap(), d, "{name}");
        // Nothing on them is of a kind that is not for sale.
        for m in d.modules() {
            assert!(!m.retired, "{name}: {}", m.id);
        }
    }
}

const SMALL: &str = "COMMAND_DECK 0 0 0 0\nHUB 0 0 -1 0\nHUB 1 0 -1 0\n";
fn design(text: &str) -> Design {
    Design::from_text(text).expect(text)
}
fn on(id: &str, tile: [i32; 3], dir: IVec3, a: i32, b: i32) -> Gear {
    Gear {
        module: module(id),
        tile: tile.into(),
        dir,
        slot: spot(a, b),
        turn: upright(dir),
        run: 0,
        stock: None,
    }
}
/// The same on its side.
fn flat(id: &str, tile: [i32; 3], dir: IVec3, a: i32, b: i32) -> Gear {
    Gear {
        turn: 1,
        ..on(id, tile, dir, a, b)
    }
}
fn rest(s: &mut Sim, seconds: f32) {
    for _ in 0..(seconds * 60.) as usize {
        s.step(Input::default());
    }
}
/// Everybody can sit down at every desk, wherever it was put, and get up again.
#[test]
fn consoles_work_where_they_stand() {
    let mut kinds = 0;
    for (name, text) in PRESETS {
        let mut s = Sim::from_design(&design(text));
        rest(&mut s, 0.1);
        for i in 0..s.ship.pods.len() {
            let p = &s.ship.pods[i];
            if !p.inside || p.host.is_none() || !p.spec.capacity.is_normal() {
                continue;
            }
            let state = (p.connected, p.terminal, p.online, p.pack);
            assert_eq!(state, (true, true, true, true), "{name}: {}", p.spec.name);
            if p.mount.monitors.is_none() {
                continue;
            }
            let (seat, facing) = (p.mount.seat, p.mount.facing);
            assert!(!s.hull.solid_at(seat, 5.), "{name}: a free seat");
            s.pos = seat;
            s.head = facing;
            s.velocity = Vec3::ZERO;
            assert_eq!(s.screen_room().0, Some(i), "its own screens are lit");
            s.use_station();
            let role = s.ship.pods[i].spec.role;
            assert_eq!(s.mode, Mode::Console(role), "{name}: {}", s.message);
            assert_eq!(s.active(), Some(i));
            s.use_station();
            assert_eq!(s.mode, Mode::Suit);
            kinds += 1;
        }
    }
    assert!(kinds > 5, "{kinds}");
}
#[test]
fn equipment_inside_keeps_to_its_place() {
    let d = design(SMALL);
    let fore = IVec3::Z;
    let desk = on("WEAPONS_CONSOLE", [0, 0, -1], fore, 0, 0);
    assert_eq!(d.fits_gear(desk), Ok(()));
    // Not outside, not on the floor, and not on its side.
    assert!(d
        .fits_gear(Gear {
            slot: 0,
            dir: IVec3::Y,
            ..desk
        })
        .is_err());
    assert!(d
        .fits_gear(Gear {
            dir: IVec3::Y,
            ..desk
        })
        .is_err());
    assert!(d.fits_gear(Gear { turn: 1, ..desk }).is_err());
    // Not halfway into a wall, and not where there is no room at all.
    assert!(d
        .fits_gear(on("WEAPONS_CONSOLE", [0, 0, -1], fore, 12, 0))
        .is_err());
    assert!(d
        .fits_gear(on("WEAPONS_CONSOLE", [0, 0, -2], fore, 0, 0))
        .is_err());
    // What works outside only stays there.
    assert!(d
        .fits_gear(on("RADIATOR", [0, 0, -1], IVec3::Y, 0, 0))
        .is_err());
    // Two things cannot be in one place, but they can be side by side.
    let mut d = d;
    d.gear.push(flat("TANK_UNIT", [0, 0, -1], fore, 0, -12));
    assert!(d
        .fits_gear(on("SHELF_SMALL", [0, 0, -1], fore, 0, -8))
        .is_err());
    assert_eq!(
        d.fits_gear(on("SHELF_SMALL", [0, 0, -1], fore, 0, 12)),
        Ok(())
    );
    let text = d.to_text();
    assert_eq!(design(&text), d, "and it is saved");
}
/// A console against a wall leaves no door in it. That is fine unless it was the
/// only way in.
#[test]
fn consoles_close_doors() {
    let mut d = design(SMALL);
    let ways = |d: &Design| d.joints().iter().filter(|j| j.open).count();
    let shut = |d: &Design| d.ready() == Err("SOME ROOM HAS NO WAY IN");
    let whole = ways(&d);
    for more in ["REACTOR 0 0 3 0", "ENGINE 1 0 3 0"] {
        d = design(&format!("{}{more}\n", d.to_text()));
    }
    d.gear.push(on("CAMERA", [0, 0, -1], IVec3::Y, 0, 0));
    assert!(!shut(&d), "{:?}", d.ready());
    let more = ways(&d);
    assert!(more > whole);
    // The wall between the two rooms, from the far side.
    let desk = on("LIFE_UNIT", [1, 0, -1], IVec3::X, 0, 0);
    assert_eq!(d.fits_gear(desk), Ok(()));
    d.gear.push(desk);
    assert_eq!(ways(&d), more - 1);
    assert!(shut(&d), "{:?}", d.ready());
    let s = Sim::from_design(&d);
    assert_eq!(s.hatches.len(), more - 1, "no hatch is built there");
    d.gear.pop();
    assert_eq!(ways(&d), more);
}
/// Every kind of room is in one piece, lit, and open to the ones around it.
#[test]
fn every_kind_of_room_can_be_built() {
    let kinds = catalog().specs.iter().filter(|m| {
        let plain = m.system == System::None && m.fixtures.is_empty() && m.store.is_empty();
        m.group == "ROOMS" && !m.retired && plain
    });
    let mut n = 0;
    for m in kinds {
        let d = design(&format!("COMMAND_DECK 0 0 0 0\n{} 0 0 3 0\n", m.id));
        assert!(d.joints().iter().any(|j| j.open), "{}", m.id);
        let mut s = Sim::from_design(&d);
        s.fracture();
        assert!(s.debris.bodies.is_empty(), "{} falls apart", m.id);
        assert!(s.ship.pods[1].connected || !s.ship.supply, "{}", m.id);
        n += 1;
    }
    assert!(n >= 5, "{n}");
}
/// Look for a place with the mouse, as somebody at the yard would.
fn hunt(e: &mut Editor, good: impl Fn(&Editor) -> bool) -> bool {
    (0..1600).any(|n| {
        let (x, y) = (n % 40 - 20, n / 40 - 20);
        e.aim(Some([x as f32 / 20., y as f32 / 20.]));
        good(e)
    })
}
#[test]
fn the_yard_fits_out_rooms() {
    let mut e = Editor::new(design(SMALL));
    assert_eq!(e.cut, 0);
    // From further up, to see the floors.
    e.orbit(0., 0.6);
    for id in ["ARM_CONSOLE", "TANK_UNIT", "SHELF_SMALL"] {
        e.show(id);
        assert!(e.cut > 0, "the deck is open");
        let before = e.design.gear.len();
        let placed = |e: &Editor| matches!(e.ghost, Some(Ok(Ghost::Gear(g))) if g.loose());
        let why = std::cell::RefCell::new(Vec::new());
        let found = hunt(&mut e, |e| {
            if let Some(Err(w)) = e.ghost {
                if !why.borrow().contains(&w) {
                    why.borrow_mut().push(w);
                }
            }
            placed(e)
        });
        assert!(found, "{id}: {why:?}\n{}", e.design.to_text());
        assert!(e.frame().is_some());
        e.place();
        assert_eq!(e.design.gear.len(), before + 1, "{}", e.message);
        assert_eq!(e.design.gear[before].module.id, id);
    }
    // It can be pointed at and taken out again.
    let over = |e: &Editor| e.hover.is_some_and(|h| h.gear == Some(1));
    assert!(hunt(&mut e, over));
    e.remove();
    assert_eq!(e.design.gear.len(), 2, "{}", e.message);
    // The hull is back as soon as something for the outside is picked.
    e.show("RADIATOR");
    assert_eq!(e.cut, 0);
}
fn short(s: &Sim) -> usize {
    let all = s.valves();
    all.iter().filter(|v| v.supply == Supply::Short).count()
}
/// Many rooms in a row behind the deck, with power and fuel.
fn long(n: i32) -> String {
    let mut text = String::from("COMMAND_DECK 0 0 0 0\nREACTOR 0 0 3 0\nFUEL_TANK 0 0 4 0\n");
    for k in 0..n {
        let (x, y, z) = (k % 2 + 1, k / 6, k / 2 % 3 + 3);
        text += &format!("HUB {x} {y} {z} 0\n");
    }
    text
}
#[test]
fn the_deck_keeps_a_small_ship_in_air() {
    let mut s = Sim::from_design(&design(&long(2)));
    assert!(s.ship.pods.iter().all(|p| p.system != System::LifeSupport));
    rest(&mut s, 1.);
    assert_eq!(short(&s), 0, "{:?}", s.valves());
    let room = s.ship.pods.len() - 1;
    let full = s.cabin.as_ref().unwrap().air.pressure(room);
    s.cabin.as_mut().unwrap().air.add(room, -0.5);
    let low = s.cabin.as_ref().unwrap().air.pressure(room);
    rest(&mut s, 20.);
    let now = s.cabin.as_ref().unwrap().air.pressure(room);
    assert!(low < full && now > low, "{full} {low} {now}");
}
#[test]
fn more_rooms_take_a_life_support_console() {
    let text = long(14);
    let mut s = Sim::from_design(&design(&text));
    rest(&mut s, 0.1);
    let rooms = s.valves().len();
    let most = s.ship.pods[0].stats.get(Stat::Rooms) as usize;
    assert!(rooms > most, "{rooms} {most}");
    assert_eq!(short(&s), rooms - most);
    // Whoever shuts a valve leaves more for the rest.
    let open: Vec<usize> = s.valves().iter().map(|v| v.pod).collect();
    s.cabin.as_mut().unwrap().valves[open[1]] = false;
    rest(&mut s, 0.1);
    assert_eq!(short(&s), rooms - most - 1);
    // The console can stand in any of them.
    let mut d = design(&text);
    d.gear.push(on("LIFE_UNIT", [2, 0, 3], IVec3::NEG_X, 0, 0));
    let mut s = Sim::from_design(&design(&d.to_text()));
    rest(&mut s, 0.1);
    assert_eq!(short(&s), 0);
}
/// Nobody left a heap of tools in the middle of the station.
#[test]
fn nothing_lies_about_in_the_station() {
    let s = Sim::station(&design(PRESETS[0].1), 5, false);
    let hall = s.other.as_ref().unwrap();
    assert!(hall.items.iter().all(|i| i.slot.is_some()));
}
/// The breaker of a reactor that stands in a plain room, whichever wall it is on.
#[test]
fn a_reactor_inside_has_a_main_breaker() {
    use nominal::switches::Work;
    for dir in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        let mut d = design("COMMAND_DECK 0 0 0 0\nHUB 0 -1 1 0\n");
        let g = on("REACTOR_UNIT", [0, -1, 1], dir, 0, 0);
        assert_eq!(d.fits_gear(g), Ok(()));
        d.gear.push(g);
        assert_eq!(d.title(1), "REACTOR ROOM");
        let mut s = Sim::from_design(&d);
        let all = s.switches().into_iter();
        let w = all.filter(|w| w.work == Work::Breaker).last();
        let w = w.expect("a breaker on the cabinet");
        s.mode = Mode::Suit;
        s.pos = w.plate.at + w.plate.out() * 18.;
        s.head = glam::Quat::from_rotation_arc(Vec3::NEG_Z, -w.plate.out());
        let aimed = s.aimed_handle().map(|a| (a.pod, a.work));
        assert_eq!(aimed, Some((w.pod, Work::Breaker)), "{dir}");
        s.click();
        assert!(s.ship.tripped);
        s.click();
        assert!(!s.ship.tripped);
    }
}
#[test]
fn inspecting_closes_the_cutaway_that_building_opened() {
    use nominal::editor::Act;
    let mut e = Editor::new(design("COMMAND_DECK 0 0 0 0\nHUB 0 -1 1 0\n"));
    e.show("REACTOR_UNIT");
    assert_eq!(e.cut, 1);
    e.act(Act::Inspect);
    assert!(e.inspect && e.cut == 0);
    e.act(Act::Inspect);
    assert_eq!(e.cut, 1);
}
