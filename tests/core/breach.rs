//! Leaks measured from the damaged hull of real ships.
use nominal::{
    flight::Input,
    parts::{Design, HULLS},
    ship::Role,
    sim::{Mode, Sim},
};
fn ship(text: &str) -> Sim {
    let mut s = Sim::from_design(&Design::from_text(text).expect("valid ship"));
    step(&mut s, 1);
    s
}
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default())
    }
}
fn air(s: &Sim, pod: usize) -> f32 {
    s.cabin.as_ref().unwrap().air.pressure(pod)
}
/// Sit down, so nothing moves the crew while the ship is being cut.
fn sit(s: &mut Sim) {
    // The computer would hold the heading against the push of a leak.
    s.flight.set_free(true);
    s.pos = s.ship.pods[0].mount.seat;
    s.mode = Mode::Console(Role::Bridge);
}
fn open(s: &mut Sim) {
    for h in s.hatches.iter_mut().filter(|h| !h.outer) {
        h.closing = false;
    }
    step(s, 60);
}
fn shut(s: &mut Sim) {
    for h in &mut s.hatches {
        h.closing = true;
    }
    step(s, 60);
}
#[test]
fn preset_ships_hold_air_with_hatches_moving() {
    for (name, text) in HULLS {
        let mut s = ship(text);
        sit(&mut s);
        let rooms: Vec<usize> = (0..s.design.as_ref().unwrap().parts.len())
            .filter(|&i| {
                let m = s.design.as_ref().unwrap().parts[i].module;
                // A hangar is open to space.
                m.walkable && m.shape != nominal::modules::Shape::Hangar
            })
            .collect();
        open(&mut s);
        shut(&mut s);
        open(&mut s);
        s.survey();
        step(&mut s, 60);
        for i in rooms {
            let pod = s.ship.pods[i].spec.name;
            assert!(air(&s, i) > 0.199, "{name} {pod} leaks");
        }
    }
}
