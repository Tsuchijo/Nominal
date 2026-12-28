//! Tools are things: they lie in storage, two fit on a belt, and one is in hand.
mod common;
use common::supplied;
use glam::{IVec3, Vec3};
use nominal::{
    camera::{Desk, Feed},
    coop::Action,
    items::Item,
    modules::{all, catalog, find, item, Shape, Size, System},
    parts::{rotate, Design, Gear, Part, HULLS, SIDES},
    sim::{Sim, Tool},
};
fn preset(name: &str) -> Sim {
    supplied(Sim::from_design(&design(name)))
}
fn design(name: &str) -> Design {
    let text = HULLS.iter().find(|p| p.0 == name).unwrap().1;
    Design::from_text(text).expect("valid ship")
}
/// Look at a place from arm's length, from a side where it is in plain view.
fn face(s: &mut Sim, at: Vec3, seen: impl Fn(&Sim) -> bool) {
    // Straight on, or else looking down a little.
    let sides = SIDES.map(|d| d.1.as_vec3());
    let above = sides.map(|d| (d + Vec3::Y * 0.5).normalize());
    for way in sides.into_iter().chain(above) {
        s.pos = at + way * 24.;
        s.velocity = Vec3::ZERO;
        s.head = nominal::camera::level(-way);
        if !s.hull.solid_at(s.pos, 5.2) && seen(s) {
            return;
        }
    }
    panic!("no way to reach {at}");
}
fn reach(s: &mut Sim, i: usize) {
    let at = s.items[i].pos;
    face(s, at, |s| s.aimed_item() == Some(i));
}
fn take(s: &mut Sim, id: &str) {
    let kind = item(id).unwrap();
    let i = s.items.iter().position(|i| i.kind == kind).expect(id);
    reach(s, i);
    s.click();
}
fn stow(s: &mut Sim, size: Size) {
    let used: Vec<_> = s.items.iter().filter_map(|i| i.slot).collect();
    let k = (0..s.slots.len()).find(|k| s.slots[*k].size == size && !used.contains(k));
    let k = k.expect("a free slot");
    let at = s.slots[k].pos;
    face(s, at, |s| s.free_slot(size) == Some(k));
}
/// Nobody starts with a tool, and every ship has one of each put away somewhere.
#[test]
fn ships_carry_their_tools_in_storage() {
    let old = "BRIDGE 0 0 0 0";
    let ships = HULLS
        .iter()
        .map(|p| p.1)
        .chain([old, "COMMAND_DECK 0 0 0 0"]);
    for text in ships {
        let s = Sim::from_design(&Design::from_text(text).unwrap());
        assert_eq!((s.tool, s.belt), (Tool::Hands, [None; 2]));
        for spec in catalog().items.iter().filter(|i| i.tool.is_some()) {
            let mut all = s.items.iter().filter(|i| i.spec().id == spec.id);
            let one = all
                .next()
                .unwrap_or_else(|| panic!("{} in {text}", spec.id));
            assert!(one.slot.is_some() || text == old, "{} in {text}", spec.id);
        }
    }
}
#[test]
fn two_tools_fit_on_a_belt() {
    let mut s = preset("SALVAGE TUG");
    let n = s.items.len();
    take(&mut s, "CUTTER");
    assert_eq!(s.belt, [Some(Tool::Laser), None], "{}", s.message);
    assert_eq!(s.tool, Tool::Hands);
    take(&mut s, "CUTTER");
    assert_eq!(s.belt, [Some(Tool::Laser), None], "one of a kind");
    take(&mut s, "SAW");
    assert_eq!(s.belt, [Some(Tool::Laser), Some(Tool::Saw)]);
    assert_eq!(s.items.len(), n - 2);
    take(&mut s, "WELDER");
    assert_eq!(
        s.belt,
        [Some(Tool::Laser), Some(Tool::Saw)],
        "{}",
        s.message
    );
    assert_eq!(s.items.len(), n - 2);
    // One in hand at a time. Putting it away takes a slot.
    s.act(Action::Draw(3));
    assert_eq!(s.tool, Tool::Saw);
    s.act(Action::Draw(2));
    assert_eq!(s.tool, Tool::Laser);
    let free = s.head;
    s.pos = s.ship.pods[0].center + Vec3::Z * 6.;
    s.head = nominal::camera::level(Vec3::Y);
    if s.free_slot(Size::Small).is_none() {
        s.act(Action::Spin);
        assert_eq!(s.belt[0], Some(Tool::Laser), "not into thin air");
    }
    s.head = free;
    stow(&mut s, Size::Small);
    s.act(Action::Spin);
    assert_eq!(s.belt, [None, Some(Tool::Saw)], "{}", s.message);
    assert_eq!(s.items.len(), n - 1);
    assert!(s.items.last().unwrap().slot.is_some());
    take(&mut s, "WELDER");
    assert_eq!(s.belt, [Some(Tool::Weld), Some(Tool::Saw)]);
}
/// With a tool in hand, nothing else can be picked up.
#[test]
fn moving_things_takes_empty_hands() {
    let mut s = preset("SALVAGE TUG");
    s.belt[0] = Some(Tool::Saw);
    s.act(Action::Draw(2));
    take(&mut s, "PLATES");
    assert_eq!(s.carry, None);
    s.act(Action::Secondary);
    // A second one stays in the hands.
    s.back = Some(nominal::pack::Pack::plate());
    s.click();
    assert!(s.carry.is_some(), "{}", s.message);
    s.act(Action::Draw(2));
    s.step(Default::default());
    assert_eq!(s.carry, None, "it is let go to use a tool");
}
/// A plate goes from its slot to the back and into a slot again, with what is left.
#[test]
fn plates_are_carried_on_the_back() {
    let mut s = preset("SALVAGE TUG");
    let n = s.items.len();
    take(&mut s, "PLATES");
    let full = nominal::pack::FULL;
    assert_eq!(s.back.map(|p| p.left), Some(full), "{}", s.message);
    assert_eq!((s.carry, s.items.len()), (None, n - 1));
    s.back.as_mut().unwrap().left = 70;
    stow(&mut s, Size::Small);
    s.act(Action::Spin);
    assert_eq!((s.back, s.items.len()), (None, n), "{}", s.message);
    let i = n - 1;
    assert!(s.items[i].slot.is_some() && s.items[i].fill == Some(70));
    reach(&mut s, i);
    s.click();
    assert_eq!(s.back.map(|p| p.left), Some(70));
}
/// One press sets it, with a gun still in hand.
#[test]
fn a_charge_on_the_back_goes_straight_on_a_wall() {
    let mut s = preset("SALVAGE TUG");
    take(&mut s, "CHARGE");
    assert!(s.back.is_some_and(|p| p.spec().charge), "{}", s.message);
    s.belt[0] = Some(Tool::Pistol);
    s.act(Action::Draw(2));
    s.pos = s.ship.pods[0].center + 0.5;
    s.head = nominal::camera::level(Vec3::NEG_Y);
    assert!(s.aimed_wall().is_some());
    s.act(Action::Draw(4));
    assert_eq!((s.charges.len(), s.back), (1, None));
    assert_eq!(s.tool, Tool::Pistol);
    s.act(Action::Draw(4));
    assert_eq!(s.charges.len(), 1, "there was only one");
}
/// However much is left, it is drawn cell for cell, and the next cell to come off
/// is one that is there.
#[test]
fn a_plate_is_drawn_to_the_last_cell() {
    use nominal::pack::{boxes, edge, model, FULL, PLATE};
    assert_eq!(model().len(), FULL as usize);
    for left in 0..=FULL {
        let all: Vec<_> = boxes(left).collect();
        let cells: i32 = all.iter().map(|b| b.0.element_product()).sum();
        assert_eq!(cells, left as i32);
        assert!(all.iter().all(|b| b.1 % 4 == 0));
        if left == 0 {
            continue;
        }
        let e = edge(left);
        let on = all.iter().filter(|(size, _, mid)| {
            let d = (e - *mid).abs() * 2.;
            d.cmple(size.as_vec3()).all()
        });
        assert_eq!(on.count(), 1, "{left}");
        assert!(e.abs().cmple(PLATE.as_vec3() * 0.5).all());
    }
}
/// What is left in a sprayer stays in that sprayer.
#[test]
fn a_sprayer_keeps_its_level() {
    let mut s = preset("SALVAGE TUG");
    s.belt[0] = Some(Tool::Foam);
    s.foam.left = 7;
    s.act(Action::Draw(2));
    stow(&mut s, Size::Small);
    s.act(Action::Spin);
    let i = s.items.len() - 1;
    assert_eq!(s.items[i].fill, Some(7));
    // Another one is full.
    let other = Item::new(item("SPRAYER").unwrap(), s.pos + s.basis()[0] * 5.);
    s.items.push(other);
    s.click();
    assert_eq!(s.belt[0], Some(Tool::Foam), "{}", s.message);
    assert_eq!(s.foam.left, nominal::foam::FULL);
    s.belt[0] = None;
    let i = s.items.iter().position(|i| i.fill.is_some()).unwrap();
    reach(&mut s, i);
    s.click();
    assert_eq!(s.foam.left, 7);
}
fn bay() -> (Design, IVec3) {
    let text = "COMMAND_DECK 0 0 0 0\nBAY_LOCK 0 -1 1 0\nHANGAR -1 -2 -2 0";
    (
        Design::from_text(text).expect("a ship"),
        IVec3::new(-1, -2, -2),
    )
}
fn gear(id: &str, h: &nominal::modules::Hardpoint) -> Gear {
    Gear {
        module: find(id).unwrap(),
        tile: h.tile,
        dir: h.dir,
        slot: h.slot,
        turn: 0,
        run: 0,
        stock: None,
    }
}
/// Every place inside takes what it is meant for, holds on to it, and can be saved.
#[test]
fn racks_and_cameras_fit_inside_the_hangar() {
    let (d, at) = bay();
    let hangar = d.parts.iter().find(|p| p.at == at).unwrap();
    let inside: Vec<_> = hangar.hardpoints().filter(|h| h.inside()).collect();
    assert!(!inside.is_empty());
    for h in &inside {
        for m in all().filter(|m| m.indoors() && m.mount.unwrap() <= h.size) {
            let mut d = d.clone();
            let g = gear(m.id, h);
            assert_eq!(d.fits_gear(g), Ok(()), "{} on {h:?}", m.id);
            d.gear.push(g);
            assert_eq!(d.fits_gear(g), Err("HARDPOINT IN USE"));
            assert_eq!(Design::from_text(&d.to_text()), Some(d.clone()));
            // Only the first wall for all of them, which is slow.
            if m.id != "TOOL_RACK" {
                continue;
            }
            let mut s = Sim::from_design(&d);
            let pod = s.ship.pods.last().unwrap();
            let (lo, hi) = pod.bounds.unwrap();
            assert!(pod.inside && pod.terminal);
            let host = &s.ship.pods[pod.host.unwrap()];
            assert_eq!(host.system, System::None);
            let room = s.ship.tile_pod(((lo + hi) / 2).as_vec3());
            assert_eq!(room, pod.host, "{h:?}");
            let held = s.items.iter().filter(|i| {
                i.pos.cmpge(lo.as_vec3()).all() && i.pos.cmple(hi.as_vec3() + 1.).all()
            });
            assert_eq!(held.count(), 4, "{h:?}");
            s.fracture();
            assert!(s.debris.bodies.is_empty(), "loose on {h:?}");
        }
        for id in ["RAIL_TURRET", "RCS_HEAVY", "SCRAP_RACK"] {
            assert!(d.fits_gear(gear(id, h)).is_err(), "{id}");
        }
    }
}
/// Wherever a cage goes, cubes of scrap stack up in it and hold on to the ship.
#[test]
fn scrap_cages_take_cubes() {
    let (d, _) = bay();
    let before = Sim::from_design(&d).penned().1;
    let mut tried = [0; 2];
    let points: Vec<_> = d.parts.iter().flat_map(|p| p.hardpoints()).collect();
    for h in points {
        let g = gear("SCRAP_CAGE", &h);
        let n = &mut tried[h.inside() as usize];
        if *n > 1 || d.fits_gear(g).is_err() {
            continue;
        }
        *n += 1;
        let mut d = d.clone();
        d.gear.push(g);
        assert_eq!(Design::from_text(&d.to_text()), Some(d.clone()));
        let mut s = Sim::from_design(&d);
        assert!(s.penned().1 > before, "{h:?}");
        let k = s.piles.len() - 1;
        for i in 0..s.piles[k].cubes.len() {
            if s.piles[k].next(i) == Some(i) {
                let w = nominal::salvage::Worth {
                    tonnes: 1.,
                    ..Default::default()
                };
                s.place_item(k, i, nominal::press::cube(w, Vec3::ZERO).unwrap());
            }
        }
        assert_eq!(s.penned().0, s.piles[k].count().1);
        s.fracture();
        assert!(s.debris.bodies.is_empty(), "loose on {h:?}");
    }
    assert!(tried.iter().all(|n| *n > 0), "{tried:?}");
}
/// The arm's desk shows the bay first. The helm keeps to the outside.
#[test]
fn a_bay_camera_helps_the_arm() {
    let s = preset("SALVAGE TUG");
    let inside = |i: usize| s.ship.pods[i].inside;
    assert!(s.cameras().into_iter().all(|i| !inside(i)));
    let feeds = s.feeds(Desk::Arm);
    assert_eq!(feeds[0], Feed::Wrist);
    let Feed::Hull(i) = feeds[1] else {
        panic!("{feeds:?}")
    };
    assert!(inside(i));
    let (eye, turn) = s.ship.pods[i].view;
    assert!(!s.hull.solid_at(eye, 0.4), "the lens is clear");
    let floor = s.hull.pick(eye, turn * Vec3::NEG_Z).expect("a wall");
    assert!(floor.distance(eye) > 40.);
}
/// In the yard, the mouse finds places inside through a cutaway and through the
/// open front.
#[test]
fn the_yard_reaches_inside() {
    use nominal::editor::{Act, Editor, Ghost};
    let (d, _) = bay();
    let hits = |e: &mut Editor| {
        let mut walls = std::collections::HashSet::new();
        for n in 0..3600 {
            let (x, y) = (n % 60 - 30, n / 60 - 30);
            e.aim(Some([x as f32 / 30., y as f32 / 30.]));
            if let Some(Ok(Ghost::Gear(g))) = e.ghost {
                if g.inside() {
                    walls.insert(g.dir.to_array());
                }
            }
        }
        walls.len()
    };
    let mut e = Editor::new(d);
    e.show("TOOL_RACK");
    // Above the deck, looking down into the bay.
    e.orbit(0.3, 0.35);
    assert_eq!(hits(&mut e), 0, "closed from above");
    e.act(Act::Cut);
    e.act(Act::Cut);
    assert!(hits(&mut e) > 1);
    let mut e = Editor::new(e.design.clone());
    e.show("TOOL_RACK");
    e.orbit(0.7 - std::f32::consts::PI, -0.55);
    assert!(hits(&mut e) > 1, "through the front");
    // One goes on, and comes off again.
    let spot = |e: &mut Editor, found: &dyn Fn(&Editor) -> bool| {
        let mut all = (0..3600).map(|n| [(n % 60 - 30) as f32 / 30., (n / 60 - 30) as f32 / 30.]);
        let hit = all.any(|uv| {
            e.aim(Some(uv));
            found(e)
        });
        assert!(hit);
    };
    spot(
        &mut e,
        &|e| matches!(e.ghost, Some(Ok(Ghost::Gear(g))) if g.inside()),
    );
    e.place();
    assert_eq!(e.design.gear.len(), 1);
    spot(&mut e, &|e| e.hover.and_then(|h| h.gear) == Some(0));
    e.remove();
    assert!(e.design.gear.is_empty());
}
/// Rooms have places too, but only for power ports.
#[test]
#[ignore = "slow: run after changes to rooms, power ports, vents or the trunk"]
fn rooms_take_power_ports_inside() {
    let mut n = 0;
    for m in all().filter(|m| m.mount.is_none() && m.shape != Shape::Hangar) {
        for h in m.hardpoints.iter().filter(|h| h.inside()) {
            // Upright twice, then on a side, upside down and on its nose.
            for rot in [0, 1, 5, 7, 12, 4] {
                if m.fixed && rot != 0 {
                    continue;
                }
                let mut d = Design {
                    parts: vec![Part::new(m.id, [0; 3], rot)],
                    gear: Vec::new(),
                };
                let h = d.parts[0]
                    .hardpoints()
                    .find(|q| q.inside() && q.slot == h.slot && q.dir == rotate(h.dir, rot))
                    .unwrap();
                let g = gear("POWER_PORT", &h);
                assert!(d.fits_gear(gear("FLOODLIGHT", &h)).is_err());
                assert_eq!(d.fits_gear(g), Ok(()), "{} {rot}", m.id);
                // The trunk only runs where there is another room to go to.
                let own: Vec<_> = d.parts[0].tiles().collect();
                let next = own.iter().flat_map(|t| SIDES.map(|s| *t + s.1));
                let hub = next
                    .map(|t| Part::new("HUB", t.to_array(), 0))
                    .find(|hub| {
                        let mut d = d.clone();
                        let docks = d.fits(*hub).is_ok();
                        d.parts.push(*hub);
                        docks && d.fits_gear(g).is_ok()
                    })
                    .unwrap();
                d.parts.push(hub);
                let plain = Sim::from_design(&d);
                d.gear.push(g);
                let s = Sim::from_design(&d);
                let mut copper = 0;
                for (i, new) in s.hull.cells.iter().enumerate() {
                    let old = plain.hull.cells[i];
                    // It takes up free space only, flat against a wall. The
                    // emergency light and the vent may have moved over for it.
                    let (b, k) = (i / 512, i as i32 % 512);
                    let at = nominal::brick_origin(b) + IVec3::new(k % 8, k / 8 % 8, k / 64);
                    let vent = plain.ship.vents.iter().any(|(_, v)| {
                        let d = at - *v;
                        d.x.abs() <= 3 && d.z.abs() <= 3 && (0..12).contains(&d.y)
                    });
                    if old != *new && old != 0 && old != 12 && *new != 12 && !vent {
                        panic!("{} {rot} changes {old} to {new}", m.id);
                    }
                    copper += (old != *new && *new == 9) as i32;
                }
                let port = &s.ship.pods[2];
                assert!(port.wired, "{} {rot} is cut off", m.id);
                // Machines may bury the trunk of a room that is not upright.
                assert!(copper > 0 || rot > 3, "{} {rot} has no wire", m.id);
                let (a, b) = port.bounds.unwrap();
                let back = (a + b) / 2 - h.dir;
                assert_ne!(s.hull.get(back), 0, "{} {rot} hangs loose", m.id);
                n += 1;
            }
        }
    }
    assert!(n > 60, "{n}");
}
#[test]
fn doors_and_power_ports_keep_apart() {
    let text = "BRIDGE 0 0 0 0\nHUB 0 0 1 0\nREACTOR 0 0 2 0\n";
    let mut d = Design::from_text(text).unwrap();
    let side = |d: &Design| {
        let mut all = d.parts[1].hardpoints();
        all.find(|h| h.inside() && h.dir == IVec3::NEG_X).unwrap()
    };
    let g = gear("POWER_PORT", &side(&d));
    let hall = Part::new("HALLWAY", [1, 0, 1], 1);
    let mut docked = d.clone();
    assert_eq!(docked.fits(hall), Ok(()));
    docked.parts.push(hall);
    assert_eq!(docked.fits_gear(g), Err("THERE IS A DOOR IN THIS WALL"));
    d.gear.push(g);
    assert_eq!(Design::from_text(&d.to_text()), Some(d.clone()));
    assert_eq!(d.fits(hall), Err("A POWER PORT IS IN THE WAY"));
    let outside = d.parts[1].hardpoints().find(|h| !h.inside()).unwrap();
    assert!(d.fits_gear(gear("POWER_PORT", &outside)).is_err());
}
/// With the deck above cut away, the mouse finds the walls of a room.
#[test]
fn the_yard_puts_ports_in_rooms() {
    use nominal::editor::{Act, Editor, Ghost};
    let text = "BRIDGE 0 0 0 0\nHUB 0 0 1 0\nREACTOR 0 0 2 0\n";
    let mut e = Editor::new(Design::from_text(text).unwrap());
    e.show("POWER_PORT");
    e.orbit(0.3, 0.35);
    let find = |e: &mut Editor| {
        (0..14400).any(|n| {
            let (x, y) = (n % 120 - 60, n / 120 - 60);
            e.aim(Some([x as f32 / 60., y as f32 / 60.]));
            matches!(e.ghost, Some(Ok(Ghost::Gear(g))) if g.inside())
        })
    };
    assert!(!find(&mut e), "closed from above");
    e.act(Act::Cut);
    assert!(find(&mut e));
    e.place();
    assert_eq!(e.design.gear.len(), 1, "{}", e.message);
}
