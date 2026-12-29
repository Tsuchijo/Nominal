//! A look only changes how a ship is made up. It must not shake anything loose, cut
//! power or change what is aboard.
use nominal::{
    dress,
    parts::{middle, Design, Gear, HULLS},
    sim::Sim,
    yard::assemble,
};
use std::sync::Mutex;
/// The look is the same for a whole program, so only one test at a time.
static LOOK: Mutex<()> = Mutex::new(());
#[test]
fn looks_leave_ships_whole() {
    let _turn = LOOK.lock().unwrap_or_else(|e| e.into_inner());
    let summary = |text: &str| {
        let d = Design::from_text(text).unwrap();
        let mut s = Sim::from_design(&d);
        s.hull.cut(glam::Vec3::splat(-9.), glam::Vec3::splat(-9.), 1.);
        s.fracture();
        for _ in 0..30 {
            s.step(Default::default());
        }
        let pods: Vec<_> = s.ship.pods.iter().map(|p| (p.connected, p.terminal)).collect();
        (s.debris.bodies.len(), pods, s.items.len(), s.slots.len())
    };
    for (name, text) in HULLS {
        assert!(dress::choose("classic"));
        let plain = summary(text);
        for (look, _) in &dress::LOOKS[1..] {
            assert!(dress::choose(look));
            assert!(summary(text) == plain, "{look} breaks {name}");
        }
    }
}
/// Every place on the outside of a ship where a slab of armor fits, one by one.
fn armored(d: &mut Design) -> Vec<Gear> {
    let module = nominal::modules::module("ARMOR");
    let spots: Vec<_> = d.parts.iter().flat_map(|p| p.hardpoints()).filter(|h| !h.inside()).collect();
    let mut on = Vec::new();
    for h in spots {
        let g = Gear { module, tile: h.tile, dir: h.dir, slot: h.slot, turn: 0, run: 0, stock: None };
        if d.fits_gear(g).is_ok() {
            d.gear.push(g);
            on.push(g);
        }
    }
    on
}
#[test]
fn armor_leaves_no_gap() {
    let _turn = LOOK.lock().unwrap_or_else(|e| e.into_inner());
    assert!(dress::choose("cassette"));
    let mut seams = 0;
    for (name, text) in HULLS {
        let mut d = Design::from_text(text).unwrap();
        d.gear.clear();
        let on = armored(&mut d);
        let hull = assemble(&d).hull;
        for (a, b) in on.iter().flat_map(|a| on.iter().map(move |b| (a, b))) {
            let way = b.tile - a.tile;
            if a.dir != b.dir || way.length_squared() != 1 || way.element_sum() < 0 {
                continue;
            }
            // From the middle of one to that of the other, just under the top.
            let from = middle(a.tile + d.offset()) + a.dir * 32;
            let open = (0..64).filter(|n| hull.get(from + way * *n) == 0).count();
            assert_eq!(open, 0, "{name} {:?} {:?}", a.tile, way);
            seams += 1;
        }
    }
    assert!(seams > 10);
}
/// Equipment moves nothing but what is around it, and what was built before makes no
/// difference, or two players would not have the same ship.
#[test]
fn a_hull_stays_put_while_it_is_fitted_out() {
    let _turn = LOOK.lock().unwrap_or_else(|e| e.into_inner());
    assert!(dress::choose("cassette"));
    for (name, text) in &HULLS[..3] {
        let full = Design::from_text(text).unwrap();
        let mut bare = full.clone();
        let slab = armored(&mut bare);
        let Some(last) = slab.last() else { continue };
        let with = assemble(&bare).hull;
        bare.gear.retain(|g| g != last);
        let without = assemble(&bare).hull;
        let all = with.counts.iter().sum::<u32>() as usize;
        let moved = with.cells.iter().zip(&without.cells).filter(|(a, b)| a != b).count();
        assert!(moved > 0 && moved < all / 20, "{name}: {moved} of {all} cells");
        // Long enough for it to be forgotten.
        for (_, other) in HULLS {
            assemble(&Design::from_text(other).unwrap());
        }
        assert!(assemble(&bare).hull.cells == without.cells, "{name}");
    }
}
/// The shipyard only makes a new preview for what is not on the screen yet.
#[test]
fn placing_what_is_shown_builds_nothing() {
    let mut e = nominal::editor::Editor::new(Design::from_text(HULLS[0].1).unwrap());
    assert!(e.changed().is_some());
    assert!(e.changed().is_none());
    e.stale = true;
    assert!(e.changed().is_none());
    e.reroll(5);
    assert!(e.changed().is_some());
}
