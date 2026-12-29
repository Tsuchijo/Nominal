use glam::{IVec3, Quat, Vec3};
use nominal::{
    editor::{Act, Editor},
    flight::Input,
    modules::{module, System},
    parts::{Design, HULLS},
    ship::Role,
    sim::{Mode, Sim},
};
/// A ship saved before there were command decks.
fn scout() -> Design {
    Design::from_text(include_str!("old_scout.txt")).unwrap()
}
/// Just its one-tile bridge.
fn bare() -> Design {
    Design::from_text("BRIDGE 0 0 0 0").unwrap()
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
fn take_helm_and_fly() {
    let mut s = Sim::from_design(&scout());
    let bridge = s.ship.pods[0].mount;
    look(
        &mut s,
        bridge.sticks[1].unwrap().at + Vec3::Y * 3.,
    );
    assert!(s.aimed_stick().is_some());
    s.click();
    assert_eq!(s.mode, Mode::Console(Role::Bridge));
    step(&mut s, 120, Vec3::NEG_Z);
    assert!(s.flight.velocity.z < 0.);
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
