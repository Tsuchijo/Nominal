//! The viewing room: screens on the walls without a door, and seats to strap into.
use glam::{Quat, Vec3};
use nominal::{
    camera::Feed,
    coop::Action,
    flight::Input,
    parts::{Design, Part, PRESETS},
    ship::Role,
    sim::{Mode, Sim},
};
fn carrier() -> Sim {
    let text = PRESETS.iter().find(|p| p.0 == "CARRIER").unwrap().1;
    let mut s = Sim::from_design(&Design::from_text(text).unwrap());
    step(&mut s, 5, Input::default());
    s
}
fn room(s: &Sim) -> usize {
    let mut pods = s.ship.pods.iter();
    pods.position(|p| p.mount.seats[0].is_some()).unwrap()
}
fn step(s: &mut Sim, n: usize, i: Input) {
    for _ in 0..n {
        s.step(i);
    }
}
fn look(s: &mut Sim, at: Vec3) {
    s.head = nominal::camera::level((at - s.pos).normalize());
}
/// Out in the open above the seats.
fn stand(s: &mut Sim) -> usize {
    let r = room(s);
    s.mode = Mode::Suit;
    s.velocity = Vec3::ZERO;
    s.pos = s.ship.pods[r].center + Vec3::Y * 14.;
    r
}
fn aim(s: &mut Sim, k: usize) {
    let r = s.viewing().unwrap();
    let m = s.wall_screens(r)[k].at;
    look(
        s,
        m.corner + (m.across * m.size.x + m.down * m.size.y) * 0.5,
    );
    assert_eq!(s.aimed_screen(), Some(k));
}
fn sit(s: &mut Sim, k: usize) {
    let r = stand(s);
    let seat = s.ship.pods[r].mount.seats[k].unwrap();
    s.pos = seat + Vec3::Y * 8. - Vec3::Z * 12.;
    look(s, seat - Vec3::Y * 12.);
    assert_eq!(s.aimed_seat(), Some((r, k)));
    s.act(Action::Primary);
    assert_eq!(s.mode, Mode::Console(Role::Passenger), "{}", s.message);
}
/// Every way to dock it: a wall has a screen or a door, never both or neither.
#[test]
fn walls_without_a_door_are_screens() {
    for rot in [0, 1, 2, 3, 5, 12] {
        let mut d = Design {
            parts: vec![Part::new("VIEWING_ROOM", [0; 3], rot)],
            gear: Vec::new(),
        };
        let count = |d: &Design| {
            let s = Sim::from_design(d);
            for m in s.ship.pods[0].mount.walls.iter().flatten().flatten() {
                for (u, v) in [(0.5, 0.5), (24.5, 15.5), (48.5, 29.5)] {
                    let at = m.corner + m.across * u + m.down * v;
                    let into = m.across.cross(m.down);
                    let cell = (at + into * 0.5).floor().as_ivec3();
                    assert_eq!(s.hull.get(cell), nominal::camera::MATERIAL, "{rot} {u} {v}");
                }
            }
            let walls = s.ship.pods[0].mount.walls;
            walls.iter().flatten().flatten().count()
        };
        assert_eq!(count(&d), 8);
        let ports: Vec<_> = d.parts[0].ports().collect();
        assert_eq!(ports.len(), 6);
        let mut n = 0;
        for p in ports {
            for turn in 0..24 {
                let at = p.tile + p.dir;
                let hub = Part::new("HUB", at.to_array(), turn);
                if d.fits(hub).is_ok() {
                    let was = count(&d);
                    d.parts.push(hub);
                    n += 1;
                    assert_eq!(count(&d), was - 1, "{rot}");
                    break;
                }
            }
        }
        assert!(n >= 4, "{rot} {n}");
        // The front is always there.
        let s = Sim::from_design(&d);
        assert!(s.ship.pods[0].mount.walls[0].iter().all(|m| m.is_some()));
    }
}
#[test]
fn screens_change_and_join() {
    let mut s = carrier();
    let r = stand(&mut s);
    assert_eq!(s.viewing(), Some(r));
    let all = s.wall_screens(r);
    // Seven of the eight walls are free, and the front two are one.
    assert_eq!(all.len(), 6);
    assert!(all[0].joined && all[0].at.size.x > 90.);
    // They start out with something different on each, and all of it live.
    let shown: Vec<Feed> = (0..6).map(|k| s.shown(k).unwrap().1).collect();
    for (k, f) in shown.iter().enumerate() {
        assert!(!shown[..k].contains(f), "{k}");
        assert!(s.lit(*f), "{k}");
    }
    aim(&mut s, 0);
    s.act(Action::Primary);
    assert_ne!(s.shown(0).unwrap().1, shown[0]);
    s.act(Action::Secondary);
    assert_eq!(s.shown(0).unwrap().1, shown[0]);
    // The rest stay as they were.
    assert_eq!(s.shown(1).unwrap().1, shown[1]);
    s.act(Action::Spin);
    let split = s.wall_screens(r);
    assert_eq!(split.len(), 7);
    assert!(split[0].at.size.x < 50. && split[1].at.size.x < 50.);
    // The one that is picked is the one that fills the wall.
    aim(&mut s, 1);
    let right = s.shown(1).unwrap().1;
    s.act(Action::Spin);
    assert_eq!(s.wall_screens(r).len(), 6);
    assert_eq!(s.shown(0).unwrap().1, right);
    // One beside a door stays as it is.
    let alone = s.wall_screens(r).iter().position(|w| {
        let pair = s.ship.pods[r].mount.walls[w.wall];
        pair.iter().any(|m| m.is_none())
    });
    aim(&mut s, alone.unwrap());
    s.act(Action::Spin);
    assert_eq!(s.wall_screens(r).len(), 6, "{}", s.message);
}
/// Walls and station show pages of their own, and every wall another if need be.
#[test]
fn walls_show_the_pages_of_the_station() {
    use nominal::sensors::Page;
    let mut s = carrier();
    let r = stand(&mut s);
    let list = s.feeds(nominal::camera::Desk::Viewing);
    let all = [Page::Radar, Page::Rooms, Page::Camera, Page::Scan];
    for (k, p) in all.into_iter().enumerate() {
        let n = list.iter().position(|f| *f == Feed::Page(p)).unwrap();
        let w = s.wall_screens(r)[k];
        s.ship.pods[r].walls.feed[2 * w.wall + w.half] = n as u8;
    }
    let up = s.wall_pages();
    assert!(all.iter().all(|p| up.contains(p)));
    assert_eq!(s.nav.page, Page::Radar);
    // That of the camera has a picture in it.
    assert!(s.sees(Feed::Page(Page::Camera)).is_some());
    // A ship without the station has none.
    let old = Design::from_text("BRIDGE 0 0 0 0\nHUB 0 0 1 0\nVIEWING_ROOM 1 0 1 0").unwrap();
    let s = Sim::from_design(&old);
    let list = s.feeds(nominal::camera::Desk::Viewing);
    assert!(!list.iter().any(|f| matches!(f, Feed::Page(_))));
}
/// Round once through everything that sends a picture.
#[test]
fn every_picture_can_be_chosen() {
    let mut s = carrier();
    stand(&mut s);
    aim(&mut s, 0);
    let mut seen = Vec::new();
    loop {
        let f = s.shown(0).unwrap().1;
        if seen.contains(&f) {
            break;
        }
        seen.push(f);
        s.act(Action::Primary);
    }
    assert!(seen.iter().any(|f| matches!(f, Feed::Gun(_))));
    assert!(seen.iter().any(|f| matches!(f, Feed::Drone(_))));
    assert_eq!(seen.len(), 6 + 4 + s.guns.len() + 2);
}
#[test]
fn seats_hold_on_through_a_maneuver() {
    let mut s = carrier();
    for k in 0..6 {
        sit(&mut s, k);
        s.act(Action::Interact);
        assert_eq!(s.mode, Mode::Suit);
    }
    // The thrusters swing the ship half way around.
    let swing = |s: &mut Sim| {
        let (from, was) = (s.pos, s.flight.attitude);
        s.flight.goal = Some(was * Quat::from_rotation_y(2.5));
        let mut far = 0f32;
        for _ in 0..600 {
            s.step(Input::default());
            far = far.max(s.pos.distance(from));
        }
        assert!(s.flight.attitude.angle_between(was) > 0.5);
        far
    };
    stand(&mut s);
    let far = swing(&mut s);
    assert!(far > 5., "{far}");
    let mut s = carrier();
    sit(&mut s, 4);
    assert_eq!(swing(&mut s), 0.);
    // They can look around, and set the screens from there.
    let ahead = s.head;
    step(
        &mut s,
        30,
        Input {
            turn: [0.03, 0.],
            ..Default::default()
        },
    );
    assert!(s.head.angle_between(ahead) > 0.5);
    let r = room(&s);
    let facing: Quat = s.ship.pods[r].mount.facing;
    s.glance = [0.; 2];
    s.head = facing;
    assert_eq!(s.aimed_screen(), Some(0));
    s.act(Action::Draw(3));
    assert_eq!(s.shown(0).unwrap().0, 2);
    // Without a chair there is nothing to hold on to.
    let under = s.pos - Vec3::Y * 14.;
    s.hull.cut(under, under + Vec3::Y, 5.);
    step(&mut s, 2, Input::default());
    assert_eq!(s.mode, Mode::Suit);
}
#[test]
fn screens_need_the_box_that_feeds_them() {
    let mut s = carrier();
    let r = stand(&mut s);
    let c = s.ship.pods[r].mount.console.unwrap().as_vec3() + 0.5;
    s.hull.cut(c, c + Vec3::Y, 4.);
    s.ship.inspect(&s.hull);
    step(&mut s, 60, Input::default());
    stand(&mut s);
    assert!(s.shown(0).is_some_and(|f| !s.lit(f.1)));
    aim(&mut s, 0);
    let was = s.shown(0).unwrap().0;
    s.act(Action::Primary);
    assert_eq!(s.shown(0).unwrap().0, was);
}
/// Two people do not share a chair, and both see the same walls.
#[test]
fn two_people_watch_together() {
    let text = PRESETS.iter().find(|p| p.0 == "CARRIER").unwrap().1;
    let mut s = Sim::salvage(&Design::from_text(text).unwrap(), 3, 1, true);
    let none = nominal::coop::Frame::default();
    s.step_both([&none, &none]);
    let mut n = 0;
    s.each_player(|s| {
        if n == 0 {
            sit(s, 1);
            s.head = s.ship.pods[s.station].mount.facing;
            s.act(Action::Primary);
        } else {
            let r = stand(s);
            let seat = s.ship.pods[r].mount.seats[1].unwrap();
            s.pos = seat + Vec3::Y * 8. - Vec3::Z * 12.;
            look(s, seat - Vec3::Y * 12.);
            s.act(Action::Primary);
            assert_eq!(s.mode, Mode::Suit, "{}", s.message);
            assert_eq!(s.shown(0).unwrap().0, 1);
            sit(s, 2);
        }
        n += 1;
    });
    assert_eq!(n, 2);
}
