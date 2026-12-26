//! Two players: the rules, and two games talking over a real connection.
use glam::Vec3;
use nominal::{
    duel::{Action, Frame, GRACE},
    flight::Input,
    net::{Event, Net},
    parts::{Design, PRESETS},
    ship::Role,
    sim::{Mode, Sim, DT},
};
use std::time::{Duration, Instant};
fn ship(name: &str) -> Design {
    let p = PRESETS.iter().find(|p| p.0 == name).expect("example");
    Design::from_text(p.1).unwrap()
}
/// Put whoever is in front at a station of their own ship.
fn sit(s: &mut Sim, role: Role) {
    let i = match role {
        Role::Weapons => s.guns[0].pod,
        _ => 0,
    };
    s.pos = s.ship.pods[i].mount.seat;
    s.station = i;
    s.mode = Mode::Console(role);
}
fn idle() -> Frame {
    Frame::default()
}
fn acts(actions: &[Action]) -> Frame {
    Frame {
        actions: actions.to_vec(),
        ..idle()
    }
}
/// Busy hands: wandering controls and a bit of everything else.
fn script(who: u32, t: u32) -> Frame {
    let n = t * 7 + who * 131;
    let wave = |k: u32| ((n / k) % 3) as f32 - 1.;
    let mut f = Frame {
        input: Input {
            axes: Vec3::new(wave(40), wave(55), wave(70)),
            roll: wave(90),
            turn: [wave(20) * 0.013, wave(33) * 0.007],
            brake: n % 400 < 60,
            fast: n % 300 < 40,
            trigger: n % 200 < 120,
            ..Default::default()
        },
        actions: Vec::new(),
    };
    match t % 97 {
        5 => f.actions.push(Action::Lock),
        20 => f.actions.push(Action::Primary),
        40 => f.actions.push(Action::Wheel(0.7)),
        60 if who == 1 => f.actions.push(Action::Draw(3)),
        80 => f.actions.push(Action::Snap),
        _ => {}
    }
    f
}
/// Close together, one at a gun and the other at the helm.
fn brawl() -> Sim {
    let (a, b) = (ship("GUNSHIP"), ship("GUNSHIP"));
    let mut s = Sim::duel([&a, &b]);
    sit(&mut s, Role::Weapons);
    let g = &s.guns[0];
    let aim = s.flight.attitude * (g.base * Vec3::NEG_Z);
    let at = s.flight.pos + aim * 60.;
    s.other.as_mut().unwrap().flight.pos = at;
    s.swap_crew();
    sit(&mut s, Role::Bridge);
    s.swap_crew();
    s
}
fn hull(s: &Sim) -> [u32; 2] {
    let o = s.other.as_ref().unwrap();
    [
        s.hull.counts.iter().sum::<u32>(),
        o.hull.counts.iter().sum::<u32>(),
    ]
}
#[test]
fn changing_seats_twice_changes_nothing() {
    let mut s = brawl();
    s.foam.left = 17;
    for t in 0..30 {
        s.step_duel([&script(0, t), &script(1, t)]);
    }
    let (before, name) = (s.digest(), s.name);
    s.swap_crew();
    assert_eq!((s.id, s.slot, s.name), (1, 1, "YOUR SHIP"));
    assert_eq!(s.other.as_ref().unwrap().name, "ENEMY SHIP");
    assert_ne!(s.foam.left, 17);
    s.swap_crew();
    assert_eq!((s.digest(), s.name, s.foam.left), (before, name, 17));
}
/// Prints a fingerprint, so separate runs of the test can be compared too.
#[test]
fn the_same_controls_give_the_same_battle() {
    let runs = [false, true].map(|guest| {
        std::thread::spawn(move || {
            let mut s = brawl();
            let whole = hull(&s);
            for t in 0..600 {
                s.step_duel([&script(0, t), &script(1, t)]);
                if guest {
                    // What the guest's screen does in between.
                    s.swap_crew();
                    let _ = (s.eye(), s.contacts(), s.leaks());
                    s.swap_crew();
                }
            }
            assert!(hull(&s)[1] < whole[1], "nobody was hit");
            s.digest()
        })
    });
    let [a, b] = runs.map(|r| r.join().unwrap());
    println!("DIGEST {a:016x}");
    assert_eq!(a, b);
}
#[test]
fn controls_survive_the_trip() {
    for t in 0..200 {
        let f = script(1, t);
        let g = Frame::decode(&f.encode()).unwrap();
        assert_eq!(f.actions, g.actions);
        assert_eq!((f.input.axes, f.input.turn), (g.input.axes, g.input.turn));
        assert_eq!(f.input.trigger, g.input.trigger);
    }
    let good = script(0, 20).encode();
    assert!(Frame::decode(&good[..good.len() - 1]).is_none());
    assert!(Frame::decode(&[]).is_none());
    let mut bad = good.clone();
    bad[5..9].copy_from_slice(&f32::NAN.to_le_bytes());
    assert!(Frame::decode(&bad).is_none());
    let mut bad = good;
    bad[13] = 200;
    assert!(Frame::decode(&bad).is_none());
}
#[test]
fn a_helpless_ship_loses() {
    let mut s = Sim::duel([&ship("GUNSHIP"), &ship("GUNSHIP")]);
    s.step_duel([&idle(), &idle()]);
    assert_eq!(s.duel.as_ref().unwrap().down, [0.; 2]);
    // The chain gun would work without main power. Without it, a tripped
    // breaker is a race to the panel.
    s.other.as_mut().unwrap().guns.clear();
    s.other.as_mut().unwrap().ship.tripped = true;
    for _ in 0..300 {
        s.step_duel([&idle(), &idle()]);
    }
    assert!(s.duel.as_ref().unwrap().down[1] > 4.);
    s.other.as_mut().unwrap().ship.reset();
    for _ in 0..5 {
        s.step_duel([&idle(), &idle()]);
    }
    assert_eq!(s.duel.as_ref().unwrap().down, [0.; 2]);
    // Losing every reactor and battery is for good.
    s.swap_crew();
    let rooms: Vec<_> = s.ship.pods.iter().map(|p| p.center.as_ivec3()).collect();
    let design = s.design.clone().unwrap();
    for (part, c) in design.parts.iter().zip(rooms) {
        let id = part.module.id;
        if id.contains("REACTOR") || id.contains("BATTERY") || id.contains("DECK") {
            s.hull.rect((c - 29).into(), (c + 29).into(), 0);
        }
    }
    s.fracture();
    s.swap_crew();
    for _ in 0..(GRACE / DT) as usize + 10 {
        s.step_duel([&idle(), &idle()]);
    }
    assert_eq!(s.duel.as_ref().unwrap().over, Some(Some(0)));
}
/// Suits, air and plate belong to each player, and fainting loses.
#[test]
fn running_out_of_air_loses() {
    let mut s = Sim::duel([&ship("GUNSHIP"), &ship("GUNSHIP")]);
    s.crew.suited = true;
    s.weld.left = 5;
    s.swap_crew();
    assert!(!s.crew.suited && s.weld.left > 5);
    // Outside with nothing on.
    s.pos = s.flight.pivot + Vec3::new(0., 400., 0.);
    s.swap_crew();
    s.pos = s.flight.pivot + Vec3::new(0., 400., 0.);
    for _ in 0..(nominal::locker::BREATH / DT) as usize + 10 {
        s.step_duel([&idle(), &idle()]);
    }
    let d = s.duel.as_ref().unwrap();
    assert_eq!((d.over, d.blackout), (Some(Some(0)), true));
    assert!(!s.crew.lost && s.weld.left == 5);
}
#[test]
fn the_click_that_takes_a_gun_does_not_fire_it() {
    let mut s = Sim::duel([&ship("GUNSHIP"), &ship("GUNSHIP")]);
    let pod = s.guns.iter().find(|g| !g.tube()).unwrap().pod;
    let panel = s.ship.pods[pod].mount.panel.expect("a console");
    let to = panel.corner + panel.across * 16. + panel.down * 10.;
    s.pos = to + panel.normal() * 20.;
    s.head = glam::Quat::from_rotation_arc(Vec3::NEG_Z, -panel.normal());
    let held = Frame {
        input: Input {
            trigger: true,
            ..Default::default()
        },
        ..idle()
    };
    let mut press = held.clone();
    press.actions.push(Action::Primary);
    s.step_duel([&press, &idle()]);
    assert_eq!(s.mode, Mode::Console(Role::Weapons));
    let gun = s.gunner().unwrap();
    s.guns[gun].kind = nominal::modules::System::Chaingun;
    for _ in 0..20 {
        s.step_duel([&held, &idle()]);
    }
    assert!(s.latched());
    s.step_duel([&idle(), &idle()]);
    s.step_duel([&held, &idle()]);
    assert!(!s.latched());
}
/// Each fires a torpedo and steers only their own.
#[test]
fn two_torpedo_operators() {
    let mut s = Sim::duel([&ship("GUNSHIP"), &ship("GUNSHIP")]);
    s.each_player(|s| {
        let k = s.guns.iter().position(|g| g.tube()).expect("a tube");
        s.station = s.guns[k].pod;
        s.pos = s.guns[k].pivot;
        s.mode = Mode::Console(Role::Weapons);
    });
    let fire = acts(&[Action::Primary]);
    s.step_duel([&fire, &fire]);
    assert_eq!(s.ordnance.torpedoes.len(), 2);
    let aim: Vec<_> = s.ordnance.torpedoes.iter().map(|t| t.aim).collect();
    let turn = Frame {
        input: Input {
            turn: [0.1, 0.],
            ..Default::default()
        },
        ..idle()
    };
    s.step_duel([&turn, &idle()]);
    assert!(s.ordnance.torpedoes[0].aim.angle_between(aim[0]) > 0.05);
    assert!(s.ordnance.torpedoes[1].aim.angle_between(aim[1]) < 0.01);
    let first = s.guiding().unwrap().owner;
    s.swap_crew();
    assert_ne!(s.guiding().unwrap().owner, first);
    s.swap_crew();
    // Letting go leaves the other link alone.
    s.step_duel([&acts(&[Action::Secondary]), &idle()]);
    assert!(s.guiding().is_none());
    s.swap_crew();
    assert!(s.guiding().is_some());
}
/// After boarding, both share a ship and what is in it.
#[test]
fn two_people_on_one_ship() {
    let mut s = Sim::duel([&ship("GUNSHIP"), &ship("GUNSHIP")]);
    let (seat, middle) = (s.ship.pods[0].mount.seat, s.ship.pods[0].center + 0.5);
    let m = s.mate.as_mut().unwrap();
    m.slot = 0;
    m.pos = middle;
    s.pos = seat;
    s.mode = Mode::Console(Role::Bridge);
    let ahead = Frame {
        input: Input {
            axes: Vec3::NEG_Z,
            ..Default::default()
        },
        ..idle()
    };
    let start = s.flight.pos;
    for _ in 0..120 {
        s.step_duel([&ahead, &idle()]);
    }
    assert!(s.flight.pos.distance(start) > 1., "the pilot flies");
    let m = s.mate.as_ref().unwrap();
    assert_eq!((m.slot, m.mode), (0, Mode::Suit));
    // The seat is taken.
    s.swap_crew();
    assert_eq!((s.id, s.slot, s.name), (1, 0, "ENEMY SHIP"));
    let loose = s.items.iter().position(|i| i.slot.is_some()).unwrap();
    s.items[loose].slot = None;
    s.items[loose].pos = s.pos + Vec3::X * 14.;
    s.carry = Some(loose);
    s.swap_crew();
    let id = s.items[loose].id;
    // Taking another item away must not change what they hold.
    s.items[loose].slot = None;
    for _ in 0..30 {
        s.step_duel([&idle(), &idle()]);
    }
    let held = s.mate.as_ref().unwrap().carry.expect("still in hand");
    assert_eq!(s.items[held].id, id);
}
/// Poll both ends until something is true.
fn until(a: &mut Net, b: &mut Net, mut done: impl FnMut(&mut Net, &mut Net) -> bool) {
    let start = Instant::now();
    while !done(a, b) {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "nothing happened"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}
fn begin(host: &mut Net, guest: &mut Net) -> [Sim; 2] {
    let mut sims = [None, None];
    until(host, guest, |a, b| {
        for (k, n) in [a, b].into_iter().enumerate() {
            for e in n.poll() {
                match e {
                    Event::Begin(d) => {
                        let mut s = Sim::duel([&d[0], &d[1]]);
                        if k == 1 {
                            s.swap_crew();
                        }
                        sims[k] = Some(s);
                    }
                    Event::Ended(w) | Event::Lost(w) => panic!("{w}"),
                }
            }
        }
        sims.iter().all(Option::is_some)
    });
    sims.map(Option::unwrap)
}
#[test]
fn two_games_over_a_connection() {
    let mut host = Net::host(0).unwrap();
    let mut guest = Net::join(&format!("127.0.0.1:{}", host.port().unwrap()));
    until(&mut host, &mut guest, |a, b| {
        a.poll();
        b.poll();
        a.linked() && b.linked()
    });
    let (one, two) = (ship("GUNSHIP"), ship("SCOUT"));
    for round in 0..2 {
        // Changing your mind is allowed.
        guest.set_ready(Some(&one));
        guest.set_ready(None);
        guest.set_ready(Some(&two));
        assert!(guest.offers(&two) && !guest.offers(&one));
        host.set_ready(Some(&one));
        let mut sims = begin(&mut host, &mut guest);
        assert_eq!((sims[0].id, sims[1].id), (0, 1));
        assert_eq!(sims[0].design.as_ref().unwrap().to_text(), one.to_text());
        assert_eq!(sims[1].design.as_ref().unwrap().to_text(), two.to_text());
        let mut ticks = [0u32; 2];
        let mut asked = [0u32; 2];
        let mut over = Vec::new();
        until(&mut host, &mut guest, |a, b| {
            for (k, n) in [a, b].into_iter().enumerate() {
                for e in n.poll() {
                    if let Event::Ended(w) | Event::Lost(w) = e {
                        over.push(w);
                    }
                }
                // The guest's computer stutters.
                if ticks[k] >= 200 || k == 1 && ticks[0] % 50 == 49 && ticks[1] % 7 == 0 {
                    std::thread::sleep(Duration::from_millis(2));
                }
                let t = &mut asked[k];
                if ticks[k] < 200
                    && n.advance(&mut sims[k], || {
                        *t += 1;
                        script(k as u32, *t)
                    })
                {
                    ticks[k] += 1;
                }
            }
            ticks == [200; 2]
        });
        assert!(over.is_empty(), "{over:?}");
        assert_eq!((sims[0].id, sims[1].id), (0, 1));
        sims[1].swap_crew();
        let [a, b] = &mut sims;
        assert_eq!(a.digest(), b.digest(), "round {round}");
        assert_ne!(a.flight.pos, Vec3::ZERO);
        // Either one can go back to the shipyard, and both do.
        let mut ended = false;
        if round == 0 {
            guest.leave();
        } else {
            host.leave();
        }
        until(&mut host, &mut guest, |a, b| {
            let other = if round == 0 { a } else { b };
            ended |= other.poll().iter().any(|e| matches!(e, Event::Ended(_)));
            ended
        });
        host.poll();
        guest.poll();
        assert!(host.linked() && guest.linked());
        assert!(!host.is_ready() && !guest.is_ready());
    }
    drop(guest);
    let start = Instant::now();
    while !host.poll().iter().any(|e| matches!(e, Event::Lost(_))) {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(host.over());
}
/// A simulation that has gone its own way is noticed within a second or so.
#[test]
fn disagreement_ends_the_fight() {
    let mut host = Net::host(0).unwrap();
    let mut guest = Net::join(&format!("127.0.0.1:{}", host.port().unwrap()));
    until(&mut host, &mut guest, |a, b| {
        a.poll();
        b.poll();
        a.linked() && b.linked()
    });
    let d = ship("SCOUT");
    host.set_ready(Some(&d));
    guest.set_ready(Some(&d));
    let mut sims = begin(&mut host, &mut guest);
    sims[1].flight.pos.x += 1e-3;
    let mut seen = false;
    until(&mut host, &mut guest, |a, b| {
        for (n, s) in [a, b].into_iter().zip(&mut sims) {
            n.advance(s, idle);
            for e in n.poll() {
                if let Event::Ended(w) = e {
                    seen |= w.contains("STOPPED AGREEING");
                }
            }
        }
        seen
    });
}
#[test]
fn strangers_are_turned_away() {
    use std::io::Write;
    let mut host = Net::host(0).unwrap();
    let mut s = std::net::TcpStream::connect(("127.0.0.1", host.port().unwrap())).unwrap();
    s.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
    let start = Instant::now();
    while !host.over() {
        host.poll();
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!host.linked());
}
/// The guest may be quicker to start than the host.
#[test]
fn an_early_guest_keeps_calling() {
    let port = Net::host(0).unwrap().port().unwrap();
    let mut guest = Net::join(&format!("127.0.0.1:{port}"));
    let start = Instant::now();
    while !guest.note().contains("NO ANSWER") {
        guest.poll();
        assert!(start.elapsed() < Duration::from_secs(6));
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut host = Net::host(port).unwrap();
    until(&mut host, &mut guest, |a, b| {
        a.poll();
        b.poll();
        a.linked() && b.linked()
    });
}
