//! Deterministic smoke route using the normal controls. No preset poses.
use super::*;
use nominal::flight::Input;
use std::f32::consts::FRAC_PI_2;
pub fn run(folder: &str, width: u32) {
    std::fs::create_dir_all(folder).unwrap();
    let mut app = setup(None, width, width, Sim::default());
    for t in 0..1260 {
        {
            let mut game = app.world_mut().resource_mut::<Game>();
            let s = &mut game.sim;
            input(s, t);
            if t % 120 == 0 {
                eprintln!(
                    "tick {t} {:?}, crew {:?}, ship {:?}",
                    s.mode, s.pos, s.flight.pos
                );
            }
        }
        if t % 4 == 0 {
            app.update();
            app.world()
                .resource::<Gpu>()
                .save(&format!("{folder}/{:04}.png", t / 4));
        }
    }
    assert!(app.world().resource::<Game>().sim.flight.pos.z < -90.);
}

fn input(s: &mut Sim, t: i32) {
    let mut i = Input::default();
    match t {
        0..=71 => i.axes = Vec3::Z,
        85..=132 => i.turn[0] = -FRAC_PI_2 / 48.,
        148 => {
            s.use_station();
            assert_eq!(s.mode, Mode::Console(Role::Distribution));
        }
        180 | 271 => s.toggle(2),
        209 | 251 => s.toggle(5),
        291 => s.use_station(),
        302..=361 => i.turn[0] = 2. * FRAC_PI_2 / 60.,
        362..=380 => i.turn[1] = -0.55 / 19.,
        390 => {
            // A hole wide enough to be worth drawing.
            let d = s.basis()[0];
            let hit = s.hull.pick(s.pos, d).expect("a wall");
            s.hull.cut(hit, hit + d * 17., 9.);
            s.fracture();
            assert!(!s.hull.dirty.is_empty());
        }
        478..=496 => i.turn[1] = 0.55 / 19.,
        497..=551 => i.turn[0] = -FRAC_PI_2 / 55.,
        560..=663 => i.axes = Vec3::NEG_Z,
        681..=710 => i.turn[1] = 0.50 / 30.,
        724 => {
            s.use_station();
            assert_eq!(s.mode, Mode::Console(Role::Bridge));
        }
        735..=1199 => i.axes = Vec3::NEG_Z,
        1200..=1259 => i.turn = [0.006, -0.002],
        _ => {}
    }
    s.step(i);
}
#[test]
fn flight_script() {
    let mut s = Sim::default();
    for t in 0..1260 {
        input(&mut s, t);
    }
    assert!(s.flight.pos.z < 0.);
}
