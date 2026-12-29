//! What scans tell, with and without the sensors for it, and the ring on the radar.
use glam::Vec3;
use nominal::{
    flight::Input,
    modules::System,
    parts::{Design, HULLS},
    scan::EXAMPLE,
    sensors::{Key, Page},
    ship::{Device, Role},
    sim::{Mode, Sim},
    torpedo::Torpedo,
    track::{Target, RANGE},
};
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default());
    }
}
/// At the sensor station, with a crewed hostile ship around that keeps its peace.
fn seated(extra: &str) -> Sim {
    let text = HULLS.iter().find(|p| p.0 == "GUNSHIP").unwrap().1;
    let d = Design::from_text(&format!("{text}{extra}")).unwrap();
    let mut s = Sim::hunt(&d, 7, 0, false);
    s.truce = 1e9;
    let nav = s.ship.pods[0].mount.nav.unwrap();
    (s.pos, s.head, s.mode) = (nav.seat, nav.facing, Mode::Console(Role::Nav));
    s.press(Key::Page(Page::Scan));
    step(&mut s, 2);
    s
}
#[test]
fn any_ship_can_tell_a_name_and_a_number() {
    let mut s = seated("");
    assert_eq!(s.other_name(), "UNKNOWN SHIP");
    assert_eq!(s.head_count(), None);
    s.press(Key::Scan);
    step(&mut s, 60 * 5);
    assert_eq!(s.other_name(), s.other.as_ref().unwrap().name);
    assert_eq!(s.head_count(), Some(s.foes.len()));
    assert!(s.located().is_empty() && s.outlined(true).is_empty());
    assert!(s.survey_of_other().is_none());
    // The name stays when the rest has gone.
    step(&mut s, 60 * 32);
    assert_eq!(s.head_count(), None);
    assert_ne!(s.other_name(), "UNKNOWN SHIP");
}
#[test]
fn a_life_sensor_shows_where_they_are() {
    let mut s = seated(EXAMPLE);
    assert!(
        s.life_sensor() && s.outlined(false).is_empty(),
        "scan first"
    );
    s.press(Key::Scan);
    step(&mut s, 60 * 40);
    let n = s.foes.len();
    assert_eq!(s.located().len(), n, "it holds on to them");
    let seen = s.outlined(false);
    assert_eq!(seen.len(), n);
    assert!(seen.iter().all(|f| f.1));
    let link = s.link().unwrap();
    for (f, _) in &seen {
        let there = link.point(f.eye);
        let near = |p: &nominal::foe::Foe| p.person.pos.distance(there) < 1.;
        assert!(s.foes.iter().any(near));
    }
    s.foes[0].person.crew.lost = true;
    assert_eq!(s.outlined(false).len(), n - 1, "only the living");
    // One good hit puts the sensor out.
    let p = s.ship.pods.iter();
    let p = p.clone().find(|p| p.system == System::LifeSensor).unwrap();
    let (lo, hi) = p.bounds.unwrap();
    s.hull.rect(lo.into(), hi.into(), 0);
    s.survey();
    step(&mut s, 2);
    assert!(!s.life_sensor() && s.outlined(false).is_empty());
    assert!(s.system_sensor());
}
#[test]
fn a_system_sensor_lists_what_is_there() {
    let mut s = seated(EXAMPLE);
    s.press(Key::Scan);
    step(&mut s, 60 * 5);
    let v = s.survey_of_other().unwrap().clone();
    let theirs = &s.other.as_ref().unwrap().ship.pods;
    let guns = theirs.iter().filter(|p| p.system.weapon()).count();
    let listed = v.entries.iter().filter(|e| e.weapon);
    assert!(listed.map(|e| e.count).sum::<usize>() >= guns && guns > 0);
    assert!(v.entries[0].weapon, "weapons come first");
    assert!(v.entries.iter().all(|e| e.whole == e.count), "{v:?}");
    let worth: f32 = theirs.iter().map(|p| p.price).sum();
    assert!((v.total() - v.tonnes * 300. - worth).abs() < 1.);
    // Whatever is shot away is not worth anything.
    let gun = theirs.iter().find(|p| p.system.weapon()).unwrap();
    let (name, (lo, hi)) = (gun.spec.name, gun.bounds.unwrap());
    s.other.as_mut().unwrap().hull.rect(lo.into(), hi.into(), 0);
    step(&mut s, 90);
    let now = s.survey_of_other().unwrap();
    let e = now.entries.iter().find(|e| e.name == name).unwrap();
    assert_eq!(e.whole + 1, e.count);
    assert!(now.total() < v.total());
    // Lines can be picked on the glass and with T.
    let row = nominal::scan::ROWS.0 as f32;
    assert_eq!(s.nav_key(4., row + 1.5), Some(Key::Entry(1)));
    s.press(Key::Entry(1));
    s.leaf(1);
    assert_eq!(s.listed_part().0, 2);
}
#[test]
fn the_ring_is_on_the_radar_from_anywhere() {
    let mut s = seated("");
    s.press(Key::Page(Page::Radar));
    let gate = s.job.as_ref().unwrap().gate;
    for far in [0.1, 3., 40.] {
        s.flight.pos = gate + Vec3::new(0.3, 0.2, 0.9).normalize() * RANGE * far;
        let all = s.contacts();
        let b = all.iter().find(|b| b.target == Target::Gate).unwrap();
        assert!((b.range - RANGE * far).abs() < 5.);
        let scope = s.scope(&all);
        assert!(scope.scale <= RANGE);
        let (_, tip, _) = s.plot(b, &scope).unwrap();
        let tip = tip / 8.;
        assert_eq!(s.nav_key(tip.x, tip.y), Some(Key::Contact(Target::Gate)));
    }
    s.set_lock(Some(Target::Gate));
    step(&mut s, 5);
    assert_eq!(s.lock, Some(Target::Gate), "and it stays locked");
}
/// The picture has to agree with what the turret goes for.
#[test]
fn a_defense_sensor_shows_what_point_defense_can_hit() {
    let mut s = seated(EXAMPLE);
    // One turret is easier to follow than all she has.
    let pods = &mut s.other.as_mut().unwrap().ship.pods;
    let guards = pods.iter_mut().filter(|p| p.system == System::PointDefense);
    for p in guards.skip(1) {
        (p.rounds, p.terminal) = (0., false);
    }
    // And nobody to load them again.
    s.foes.clear();
    assert!(s.guards().is_empty(), "scan first");
    s.press(Key::Scan);
    step(&mut s, 60 * 5);
    assert_eq!(s.guards().len(), 1);
    let (mut hit, mut safe) = (0, 0);
    for k in 0..200 {
        // All around the turret, evenly.
        let y = 1. - (k as f32 + 0.5) / 100.;
        let turn = k as f32 * 2.4;
        let flat = (1. - y * y).sqrt();
        let way = Vec3::new(flat * turn.cos(), y, flat * turn.sin());
        let link = s.link().unwrap();
        let place = |s: &Sim, m: f32| link.back(s.guards()[0].muzzle() + way * m * 20.);
        let seen = s.guarded_from(place(&s, 60.));
        assert_eq!(seen, s.guarded_from(place(&s, 85.)).max(seen));
        let pos = s.global(place(&s, 60.));
        s.ordnance.torpedoes.push(Torpedo {
            id: 5000 + k,
            pos,
            velocity: s.flight.velocity,
            rotation: Default::default(),
            aim: Default::default(),
            age: 0.,
            guided: false,
            operator: 0,
            owner: 0,
            base: s.flight.velocity,
            shell: false,
        });
        step(&mut s, 1);
        let aimed = s.guards()[0].mark.is_some();
        assert_eq!(aimed, seen == 1, "{way}");
        hit += aimed as usize;
        safe += !aimed as usize;
        s.ordnance.torpedoes.clear();
        step(&mut s, 1);
    }
    assert!(hit > 30 && safe > 30, "{hit} {safe}");
    // An empty turret covers nothing, and neither does one that is switched off.
    let guard = |s: &mut Sim, rounds: f32| {
        let pods = s.other.as_mut().unwrap().ship.pods.iter_mut();
        for p in pods.filter(|p| p.system == System::PointDefense) {
            p.rounds = rounds;
        }
    };
    guard(&mut s, 0.);
    assert!(s.guards().is_empty());
    guard(&mut s, 50.);
    assert_eq!(s.guards().len(), 1);
    for c in &mut s.other.as_mut().unwrap().ship.circuits {
        c.requested &= c.device != Device::PointDefense;
    }
    step(&mut s, 5);
    assert!(s.guards().is_empty());
}
