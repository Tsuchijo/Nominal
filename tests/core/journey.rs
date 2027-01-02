//! A run through the galaxy: nobody gets stuck on the way, and both computers agree.
use glam::Vec3;
use nominal::{
    coop::Frame,
    journey::{End, Kind},
    sensors::Key,
    ship::Role,
    sim::{Mode, Sim},
    station::Dock,
};
fn sit(s: &mut Sim, nav: bool) {
    if s.slot != 0 {
        s.board();
    }
    let of = |p: &nominal::ship::Pod| match nav {
        true => p.mount.nav.map(|n| n.seat),
        false => (p.spec.role == Role::Bridge).then_some(p.mount.seat),
    };
    let (i, seat) = (0..s.ship.pods.len())
        .find_map(|i| Some((i, of(&s.ship.pods[i])?)))
        .unwrap();
    (s.station, s.pos) = (i, seat);
    s.mode = Mode::Console(if nav { Role::Nav } else { Role::Bridge });
}
/// Gate to gate and on to the last system, without any work and always in debt, by
/// one of the ways there.
fn run(seed: u32, way: usize) -> Vec<u64> {
    let mut s = Sim::station(&nominal::parts::starter(seed as usize), seed, true);
    s.swap_crew();
    sit(&mut s, true);
    s.swap_crew();
    let mut out = Vec::new();
    for _ in 0..150 {
        sit(&mut s, false);
        s.crew.health = Default::default();
        let job = s.job.as_mut().unwrap();
        job.fights.iter_mut().for_each(|f| f.won = true);
        if s.gate_ahead().is_some() {
            let job = s.job.as_mut().unwrap();
            // Fuel may take some of it first.
            job.bank = job.run.toll() + 20_000.;
            s.press(Key::Warp);
        } else if s.run().unwrap().dest.is_none() {
            let r = s.run().unwrap();
            let gates = (0..r.stops.len()).filter(|k| r.stops[*k].on.is_some());
            let all: Vec<_> = gates.filter(|k| r.stops[*k].kind == Kind::Gate).collect();
            let gate = all[way % all.len()];
            // One jump at a time, each to something that the sensors show from there.
            let next = r.path(r.at, gate).expect("a way")[0];
            assert!(r.open(next) && s.reaches(next), "no way on from {}", r.title(r.at));
            s.chart(next);
        }
        let from = (s.at_station(), s.timer);
        // Past the station first, and in to dock if there is not enough fuel.
        if from.0 && s.departure().is_err() {
            let j = s.job.as_mut().unwrap();
            j.dock = Dock::Away;
            let berth = j.berth.0;
            s.flight.pos = berth + Vec3::X * 14.;
            s.flight.velocity = Vec3::ZERO;
            while s.job.as_ref().unwrap().dock != Dock::Held {
                assert!(s.timer < from.1 + 60., "no dock: {}", s.message);
                s.step_both([&Frame::default(), &Frame::default()]);
            }
        }
        assert_eq!(s.departure(), Ok(()));
        let job = s.job.as_mut().unwrap();
        job.dock = Dock::Away;
        s.flight.pos = job.gate + Vec3::X;
        if s.leaves_through() {
            let out = nominal::wormhole::frame().1[2];
            s.flight.pos = s.wormhole_at() + out * (nominal::wormhole::sizes().1 + 15.);
        }
        s.flight.velocity = Vec3::ZERO;
        let end = s.timer + 60.;
        let mut left = false;
        while !left || s.trip().is_some() {
            assert!(s.timer < end, "stuck: {}", s.message);
            s.step_both([&Frame::default(), &Frame::default()]);
            left |= s.trip().is_some();
        }
        out.push(s.digest() as u64);
        if let Some(end) = s.run().unwrap().over {
            assert_eq!(end, End::Won);
            return out;
        }
    }
    panic!("no end to it");
}
#[test]
fn a_run_leads_to_the_last_system_and_is_the_same_on_both_computers() {
    let all = [(5, 0), (5, 0), (6, 1)].map(|(seed, way)| std::thread::spawn(move || run(seed, way)));
    let [a, b, _] = all.map(|t| t.join().unwrap());
    assert_eq!(a, b);
}
