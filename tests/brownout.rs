//! Cabin lights that show the load on the power grid.
use nominal::{
    brownout::{chance, flicker},
    parts::Design,
    ship::Device,
    sim::Sim,
};
const SHIP: &str = "BRIDGE 0 0 0 0\nHUB 0 0 1 0\nHALLWAY 0 0 2 0\nREACTOR 0 0 3 0\n";
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Default::default());
    }
}
/// Dips in ten minutes at a steady load.
fn dips(strain: f32) -> usize {
    let on: Vec<bool> = (0..36_000)
        .map(|i| flicker(strain, i as f32 / 60.) < 1.)
        .collect();
    on.windows(2).filter(|w| !w[0] && w[1]).count()
}
#[test]
fn flicker_sets_in_sharply() {
    assert_eq!(dips(0.5), 0);
    // Rare up to 95 %, then more and more.
    assert!(dips(0.9) < 10 && dips(0.95) < 10 * 12, "{}", dips(0.95));
    let more: Vec<usize> = [0.9, 0.95, 0.97, 0.99, 1.].map(dips).to_vec();
    assert!(more.windows(2).all(|w| w[0] < w[1]), "{more:?}");
    assert!(chance(0.95) < 0.1 && chance(1.) == 1.);
    // Never more than three in a second.
    assert!(dips(1.) <= 3 * 600 + 1);
    assert_eq!(dips(5.), dips(1.));
    let low = (0..36_000).map(|i| flicker(1., i as f32 / 60.));
    assert!(low.fold(1., f32::min) > 0.1, "never quite dark");
}
/// Smallest brightness, leaving flicker out.
fn sag(s: &Sim) -> f32 {
    s.ship.sag
}
#[test]
fn a_gun_dims_the_lights_until_it_is_done() {
    let mut s = Sim::default();
    step(&mut s, 5);
    assert_eq!(sag(&s), 0.);
    let before = s.ship.brightness(0.3);
    let id = s
        .ship
        .pods
        .iter()
        .find(|p| p.spec.role == nominal::ship::Role::Weapons);
    let id = id.unwrap().spec.id;
    s.ship.set_load(Device::Rail, id, 16.);
    step(&mut s, 12);
    assert!(sag(&s) > 0.3, "{}", sag(&s));
    assert!(s.ship.brightness(0.3) < before);
    s.ship.set_load(Device::Rail, id, 0.);
    step(&mut s, 180);
    assert_eq!(sag(&s), 0.);
}
#[test]
fn the_lights_give_warning_before_the_batteries_run_out() {
    let mut s = Sim::from_design(&Design::from_text(SHIP).unwrap());
    step(&mut s, 2);
    let id = s.ship.pods[1].spec.id;
    // More than the reactor makes, but the batteries can carry it for now.
    let rest = s.ship.capacity * 1.2 - s.ship.load;
    s.ship.set_load(Device::Light(id), id, rest);
    step(&mut s, 2);
    assert_eq!(chance(s.ship.strain()), 0.);
    let mut warned = 0;
    for _ in 0..60 * 600 {
        step(&mut s, 1);
        if s.ship.tripped {
            break;
        }
        warned += (chance(s.ship.strain()) > 0.5) as usize;
    }
    assert!(s.ship.tripped && warned > 60, "{warned} ticks");
}
#[test]
fn the_limit_is_where_the_breaker_trips() {
    for (part, trips) in [(0.98, false), (1.05, true)] {
        let mut s = Sim::from_design(&Design::from_text(SHIP).unwrap());
        step(&mut s, 2);
        let id = s.ship.pods[1].spec.id;
        let rest = s.ship.limit() * part - s.ship.load;
        s.ship.set_load(Device::Light(id), id, rest);
        step(&mut s, 60);
        assert_eq!(s.ship.tripped, trips, "{part}");
        if trips {
            assert_eq!((s.ship.limit(), s.ship.strain()), (0., 0.));
        } else {
            assert!((s.ship.strain() - part).abs() < 0.02);
        }
    }
}
