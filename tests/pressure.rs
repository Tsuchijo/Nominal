use glam::Vec3;
use nominal::pressure::{Air, Breach, Burst, Leak, Settings};
const DT: f32 = 1. / 60.;
/// Fixed numbers of our own, so that the game's can be tuned freely.
fn settings() -> Settings {
    let leak = |area, seconds, pull| Leak {
        area,
        seconds,
        pull,
    };
    Settings {
        full: 0.2,
        small: leak(1, 180., 30.),
        medium: leak(17, 45., 90.),
        large: leak(81, 15., 400.),
        wall: leak(1600, 0., 600.),
        mixing: 0.5,
        reach: 30.,
        gust: 150.,
        thrust: 1.,
        refill: 20.,
        pump: 6.,
        dump: 8.,
        vent: 6.,
        ..Default::default()
    }
}
fn air(n: usize) -> Air {
    Air::new(settings(), &vec![true; n])
}
/// Seconds until every listed pod is empty.
fn drain(a: &mut Air, holes: &[u32], open: &[(usize, usize, u32)], pods: &[usize]) -> f32 {
    for i in 0..60 * 600 {
        if pods.iter().all(|&p| a.pressure(p) <= 0.) {
            return i as f32 * DT;
        }
        a.step(DT, holes, open);
    }
    panic!("never emptied");
}
fn near(a: f32, b: f32) {
    assert!((a - b).abs() < 0.1, "{a} is not close to {b}");
}
#[test]
fn holes_fall_into_sizes() {
    let s = settings();
    for (area, size) in [
        (0, None),
        (1, Some(Breach::Small)),
        (16, Some(Breach::Small)),
        (17, Some(Breach::Medium)),
        (80, Some(Breach::Medium)),
        (81, Some(Breach::Large)),
        (1509, Some(Breach::Large)),
        (1599, Some(Breach::Large)),
        (1600, Some(Breach::Wall)),
    ] {
        assert_eq!(s.classify(area), size, "{area} cells");
    }
}
#[test]
fn sealed_pod_holds_air() {
    let mut a = air(1);
    for _ in 0..60 * 60 {
        a.step(DT, &[0], &[]);
    }
    assert_eq!(a.pressure(0), 0.2);
}
#[test]
fn leaks_empty_on_time_in_a_straight_line() {
    for (area, seconds) in [(1, 180.), (17, 45.), (81, 15.)] {
        near(drain(&mut air(1), &[area], &[], &[0]), seconds);
        let mut a = air(1);
        for _ in 0..(seconds * 30.) as usize {
            a.step(DT, &[area], &[]);
        }
        assert!((a.pressure(0) - 0.1).abs() < 0.001);
    }
}
#[test]
fn times_are_adjustable() {
    let mut s = settings();
    s.small.seconds = 90.;
    s.wall.seconds = 2.;
    near(drain(&mut Air::new(s, &[true]), &[1], &[], &[0]), 90.);
    near(drain(&mut Air::new(s, &[true]), &[2000], &[], &[0]), 2.);
}
#[test]
fn sealing_stops_the_leak() {
    let mut a = air(1);
    for _ in 0..300 {
        a.step(DT, &[17], &[]);
    }
    let left = a.pressure(0);
    for _ in 0..300 {
        a.step(DT, &[0], &[]);
    }
    assert!(left > 0. && a.pressure(0) == left);
}
#[test]
fn shared_air_lasts_longer_and_a_hatch_saves_the_rest() {
    let chain = [(0, 1, 1301), (1, 2, 1301)];
    near(drain(&mut air(3), &[17, 0, 0], &chain, &[0, 1, 2]), 135.);
    let mut a = air(3);
    near(drain(&mut a, &[17, 0, 0], &[(1, 2, 1301)], &[0]), 45.);
    assert!((a.pressure(1) - 0.2).abs() < 1e-5 && (a.pressure(2) - 0.2).abs() < 1e-5);
}
#[test]
fn missing_wall_empties_one_pod_at_once() {
    let mut a = air(3);
    let holes = [1600, 0, 0];
    let burst = a.step(DT, &holes, &[(0, 1, 1301)]);
    assert_eq!(
        burst,
        [Burst {
            pod: 0,
            pressure: 0.2
        }]
    );
    assert_eq!(a.pressure(0), 0.);
    assert!(a.pressure(1) > 0.19);
    assert!(
        a.step(DT, &holes, &[(0, 1, 1301)]).is_empty(),
        "bursts once"
    );
    near(drain(&mut a, &holes, &[(0, 1, 1301)], &[1]), 15.);
    assert_eq!(a.pressure(2), 0.2);
}
#[test]
fn opening_a_hatch_evens_out_without_making_air() {
    let mut a = air(2);
    a.step(DT, &[1600, 0], &[]);
    for _ in 0..600 {
        a.step(DT, &[0, 0], &[(0, 1, 1301)]);
        assert!((a.pressure(0) + a.pressure(1) - 0.2).abs() < 1e-4);
    }
    assert!((a.pressure(0) - 0.1).abs() < 1e-3);
}
#[test]
fn truss_holds_and_passes_no_air() {
    let mut a = Air::new(settings(), &[true, false, true]);
    for _ in 0..1000 {
        a.step(DT, &[81, 0, 0], &[(0, 1, 1301), (1, 2, 1301)]);
    }
    assert_eq!((a.pressure(0), a.pressure(1), a.pressure(2)), (0., 0., 0.2));
}
#[test]
fn pull_points_at_the_hole_and_fades() {
    let s = settings();
    let to = |d| Vec3::X * d;
    let near = s.pull(81, 0.2, to(5.));
    assert!(near.x > 0. && near.y == 0. && near.z == 0.);
    assert!(s.pull(81, 0.2, to(40.)).x < near.x);
    assert!((s.pull(81, 0.1, to(5.)).x - near.x / 2.).abs() < 0.01);
    assert!(s.pull(1, 0.2, to(5.)).x < s.pull(17, 0.2, to(5.)).x);
    assert_eq!(s.pull(81, 0., to(5.)), Vec3::ZERO);
    assert_eq!(s.pull(0, 0.2, to(5.)), Vec3::ZERO);
    assert_eq!(s.pull(81, 0.2, Vec3::ZERO), Vec3::ZERO);
}
#[test]
fn escaped_air_is_counted_where_it_left() {
    // Every leak size vents the same amount in the end. A shared pod adds its own.
    for area in [1, 20, 100, 2000] {
        let mut a = air(2);
        a.volumes = vec![30., 10.];
        let mut out = [0.; 2];
        for _ in 0..400 * 60 {
            a.step(1. / 60., &[area, 0], &[(0, 1, 1000)]);
            out[0] += a.vented[0];
            out[1] += a.vented[1];
        }
        let all: f32 = out.iter().sum();
        assert!((all - 0.2 * 40.).abs() < 0.3, "{area}: {out:?}");
        if area < 1600 {
            assert_eq!(out[1], 0., "{area}");
        }
    }
    // Five times the pressure, five times the push.
    let s = settings();
    assert!((s.recoil(5.) - 5. * s.recoil(1.)).abs() < 1e-4);
}
