//! Two people on one ship: the same shift on both computers, and two games
//! talking over a real connection.
use glam::Vec3;
use nominal::{
    coop::{Action, Frame},
    flight::Input,
    net::{Event, Net},
    parts::{Design, HULLS},
    ship::Role,
    sim::{Mode, Sim, Tool, DT},
};
use std::time::{Duration, Instant};
fn ship(name: &str) -> Design {
    let p = HULLS.iter().find(|p| p.0 == name).expect("example");
    Design::from_text(p.1).unwrap()
}
/// Put whoever is in front at a station.
fn sit(s: &mut Sim, role: Role) {
    let mut pods = s.ship.pods.iter();
    let i = pods.position(|p| p.spec.role == role).unwrap();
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
fn shift() -> Sim {
    Sim::salvage(&ship("SALVAGE TUG"), 11, 1, true)
}
/// Close to the wreck, one at the beam and the other at the helm.
fn busy() -> Sim {
    let mut s = shift();
    sit(&mut s, Role::Weapons);
    let g = &s.guns[0];
    let at = s.global(g.pivot + g.orientation() * Vec3::NEG_Z * 330.);
    let f = &mut s.other.as_mut().unwrap().flight;
    f.pos = at;
    s.swap_crew();
    sit(&mut s, Role::Bridge);
    s.belt = [Some(Tool::Laser), Some(Tool::Foam)];
    s.swap_crew();
    s
}
fn wreck(s: &Sim) -> u32 {
    s.other.as_ref().unwrap().hull.counts.iter().sum()
}
#[test]
fn changing_seats_twice_changes_nothing() {
    let mut s = busy();
    s.foam.left = 17;
    for t in 0..30 {
        s.step_both([&script(0, t), &script(1, t)]);
    }
    let before = s.digest();
    s.swap_crew();
    assert_eq!((s.id, s.slot, s.name), (1, 0, "YOUR SHIP"));
    assert_ne!(s.foam.left, 17);
    s.swap_crew();
    assert_eq!((s.digest(), s.name, s.foam.left), (before, "YOUR SHIP", 17));
}
/// Prints a fingerprint, so separate runs of the test can be compared too. The
/// roles change half way, so that the arm gets a turn.
#[test]
fn the_same_controls_give_the_same_shift() {
    let runs = [false, true].map(|guest| {
        std::thread::spawn(move || {
            let mut s = busy();
            let whole = wreck(&s);
            for t in 0..900 {
                if t == 450 {
                    s.swap_crew();
                    sit(&mut s, Role::Arm);
                    s.swap_crew();
                }
                s.step_both([&script(0, t), &script(1, t)]);
                if guest {
                    // What the guest's screen does in between.
                    s.swap_crew();
                    let _ = (s.eye(), s.contacts(), s.leaks(), s.takings());
                    s.swap_crew();
                }
            }
            assert!(wreck(&s) < whole, "nothing was cut");
            assert!(!s.debris.bodies.is_empty());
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
/// Suits, air and plate belong to each of them. Whoever faints is pulled back
/// aboard for a fee, and the other carries on.
#[test]
fn running_out_of_air_costs_a_rescue() {
    let mut s = shift();
    s.crew.suited = true;
    s.back = Some(nominal::pack::Pack {
        left: 5,
        ..nominal::pack::Pack::plate()
    });
    s.swap_crew();
    assert!(!s.crew.suited && s.back.is_none());
    // Outside with nothing on.
    s.pos = s.flight.pivot + Vec3::new(0., 500., 0.);
    s.swap_crew();
    let here = s.pos;
    let press = acts(&[Action::Draw(3)]);
    let mut out = false;
    for _ in 0..((nominal::locker::BREATH + 6.) / DT) as usize {
        s.step_both([&idle(), &press]);
        out |= s.mate.as_ref().unwrap().crew.lost;
    }
    let m = s.mate.as_ref().unwrap();
    assert!(out && !m.crew.lost && m.crew.suited, "{}", m.message);
    assert!(!s.crew.lost && s.back.is_some_and(|p| p.left == 5) && s.pos.distance(here) < 1.);
    assert!(s.job.as_ref().unwrap().fees > 0.);
}
/// Each has a belt of their own, filled from the same shelves.
#[test]
fn the_crew_shares_the_tools_aboard() {
    let mut s = shift();
    let kind = nominal::modules::item("CUTTER").unwrap();
    let i = s.items.iter().position(|i| i.kind == kind).unwrap();
    s.items[i].slot = None;
    s.items[i].pos = s.pos + s.basis()[0] * 9.;
    let n = s.items.len();
    let click = acts(&[Action::Primary]);
    s.step_both([&click, &idle()]);
    assert_eq!(s.belt, [Some(Tool::Laser), None], "{}", s.message);
    assert_eq!(s.items.len(), n - 1);
    assert_eq!(s.mate.as_ref().unwrap().belt, [None; 2]);
    s.step_both([&acts(&[Action::Draw(2)]), &acts(&[Action::Draw(2)])]);
    assert_eq!(s.tool, Tool::Laser);
    assert_eq!(s.mate.as_ref().unwrap().tool, Tool::Hands);
}
/// Both can have hold of something, but not of the same piece.
#[test]
fn a_piece_changes_hands() {
    let mut s = shift();
    let o = s.other.as_mut().unwrap();
    o.hull.rect([0, 0, 456], [447, 447, 459], 0);
    s.visit(|s| s.fracture());
    let out = s.flight.pivot + Vec3::new(600., 0., -300.);
    let i = (0..s.debris.bodies.len())
        .max_by_key(|i| s.debris.bodies[*i].cells)
        .unwrap();
    let half = s.debris.bodies[i].size.as_vec3() * 0.5;
    let at = s.global(out);
    let turn = s.flight.attitude;
    let b = &mut s.debris.bodies[i];
    (b.pos, b.rotation, b.velocity) = (at, turn, s.flight.velocity);
    let id = b.id;
    // One on each side, facing it, at the rim of a bell.
    let mut side = 1.;
    s.each_player(|s| {
        s.crew.suited = true;
        s.mode = Mode::Suit;
        s.pos = out + Vec3::new(side * (half.x + 20.), 0., 0.);
        s.head = glam::Quat::from_rotation_y(side * std::f32::consts::FRAC_PI_2);
        side = -side;
    });
    let grab = acts(&[Action::Primary]);
    s.step_both([&grab, &idle()]);
    assert!(s.grab.is_some_and(|g| g.id == id), "{}", s.message);
    s.step_both([&idle(), &grab]);
    let theirs = s.mate.as_ref().unwrap().grab;
    assert!(s.grab.is_none() && theirs.is_some_and(|g| g.id == id));
}
#[test]
fn the_click_that_takes_a_gun_does_not_fire_it() {
    let mut s = shift();
    let mut pods = s.ship.pods.iter();
    let desk = pods.find(|p| p.spec.role == Role::Weapons).unwrap().mount;
    s.pos = desk.seat + desk.facing * Vec3::Y * 4.;
    let to = desk.console.unwrap().as_vec3() - s.pos;
    s.head = glam::Quat::from_rotation_arc(Vec3::NEG_Z, to.normalize());
    let held = Frame {
        input: Input {
            trigger: true,
            ..Default::default()
        },
        ..idle()
    };
    let mut press = held.clone();
    press.actions.push(Action::Primary);
    s.step_both([&press, &idle()]);
    assert_eq!(s.mode, Mode::Console(Role::Weapons));
    let gun = s.gunner().unwrap();
    s.guns[gun].kind = nominal::modules::System::Chaingun;
    for _ in 0..20 {
        s.step_both([&held, &idle()]);
    }
    assert!(s.latched());
    s.step_both([&idle(), &idle()]);
    s.step_both([&held, &idle()]);
    assert!(!s.latched());
}
/// Both share the ship and what is in it.
#[test]
fn two_people_on_one_ship() {
    let mut s = shift();
    let (seat, middle) = (s.ship.pods[0].mount.seat, s.ship.pods[0].center + 0.5);
    let m = s.mate.as_mut().unwrap();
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
        s.step_both([&ahead, &idle()]);
    }
    assert!(s.flight.pos.distance(start) > 0., "the pilot flies");
    let m = s.mate.as_ref().unwrap();
    assert_eq!((m.slot, m.mode), (0, Mode::Suit));
    s.swap_crew();
    assert_eq!((s.id, s.slot, s.name), (1, 0, "YOUR SHIP"));
    let loose = s.items.iter().position(|i| i.slot.is_some()).unwrap();
    s.items[loose].slot = None;
    s.items[loose].pos = s.pos + Vec3::X * 14.;
    s.carry = Some(loose);
    s.swap_crew();
    let id = s.items[loose].id;
    // Taking another item away must not change what they hold.
    s.items[loose].slot = None;
    for _ in 0..30 {
        s.step_both([&idle(), &idle()]);
    }
    let held = s.mate.as_ref().unwrap().carry.expect("still in hand");
    assert_eq!(s.items[held].id, id);
}
/// Games that look for each other find those of other tests too.
fn alone() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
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
                    Event::Begin(d, seed) => {
                        let mut s = Sim::station(&d, seed, true);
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
    let _alone = alone();
    let mut host = Net::host(0).unwrap();
    let mut guest = Net::join(&format!("127.0.0.1:{}", host.port().unwrap()));
    until(&mut host, &mut guest, |a, b| {
        a.poll();
        b.poll();
        a.linked() && b.linked()
    });
    // The host's ship is the one they fly.
    let (one, two) = (ship("SALVAGE TUG"), ship("SCOUT"));
    for round in 0..2 {
        // Changing your mind is allowed.
        guest.set_ready(Some(&one));
        guest.set_ready(None);
        guest.set_ready(Some(&two));
        assert!(guest.offers(&two) && !guest.offers(&one));
        host.set_ready(Some(&one));
        let mut sims = begin(&mut host, &mut guest);
        assert_eq!((sims[0].id, sims[1].id), (0, 1));
        for s in &sims {
            assert_eq!(s.home().0.unwrap().to_text(), one.to_text());
            assert!(s.on_station_deck() && s.mate.is_some());
        }
        let seeds = [0, 1].map(|k: usize| sims[k].job.as_ref().unwrap().seed);
        assert_eq!(seeds[0], seeds[1]);
        let start = [sims[0].pos, sims[1].pos];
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
                if ticks[k] < 200 {
                    ticks[k] += n.advance(&mut sims[k], || {
                        *t += 1;
                        script(k as u32, *t)
                    }) as u32;
                }
            }
            ticks == [200; 2]
        });
        assert!(over.is_empty(), "{over:?}");
        assert_eq!((sims[0].id, sims[1].id), (0, 1));
        sims[1].swap_crew();
        let [a, b] = &mut sims;
        assert_eq!(a.digest(), b.digest(), "round {round}");
        assert_ne!(a.pos, start[0], "nobody moved");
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
fn disagreement_ends_the_shift() {
    let _alone = alone();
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
    sims[1].pos.x += 1e-3;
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
    let _alone = alone();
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
    let _alone = alone();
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
/// Two games in a crew, on the station.
fn crewed() -> (Net, Net, [Sim; 2]) {
    let mut host = Net::host(0).unwrap();
    let mut guest = Net::join(&format!("127.0.0.1:{}", host.port().unwrap()));
    let sims = meet(&mut host, &mut guest);
    (host, guest, sims)
}
fn meet(host: &mut Net, guest: &mut Net) -> [Sim; 2] {
    until(host, guest, |a, b| {
        a.poll();
        b.poll();
        a.linked() && b.linked()
    });
    host.set_ready(Some(&ship("SALVAGE TUG")));
    guest.set_ready(Some(&ship("SCOUT")));
    begin(host, guest)
}
/// The host plays on while the guest's computer hangs. Afterwards the guest catches
/// up to the same tick, and its controls still count.
#[test]
fn one_slow_computer_does_not_hold_up_the_other() {
    let _alone = alone();
    let (mut host, mut guest, mut sims) = crewed();
    let mut t = [0u32; 2];
    let mut go = |n: &mut Net, sims: &mut [Sim; 2], k: usize| {
        assert!(n.poll().is_empty());
        n.advance(&mut sims[k], || {
            t[k] += 1;
            script(k as u32, t[k])
        })
    };
    let mut done = [0, 0];
    for _ in 0..300 {
        assert_eq!(go(&mut host, &mut sims, 0), 1, "the host waited");
        done[0] += 1;
    }
    let start = Instant::now();
    while done != [500; 2] {
        assert!(start.elapsed() < Duration::from_secs(20), "{done:?}");
        if done[0] < 500 {
            done[0] += go(&mut host, &mut sims, 0);
        }
        if done[1] < done[0] {
            done[1] += go(&mut guest, &mut sims, 1);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(host.poll().is_empty() && guest.poll().is_empty());
    sims[1].swap_crew();
    assert_eq!(sims[0].digest(), sims[1].digest());
}
/// While the host's computer hangs, the guest can still look around and move, and
/// none of that upsets the real game.
#[test]
fn the_guest_is_never_frozen() {
    let _alone = alone();
    let (_host, mut guest, mut sims) = crewed();
    let s = &mut sims[1];
    let (digest, pos, head) = (s.digest(), s.pos, s.head);
    for _ in 0..40 {
        guest.advance(s, || Frame {
            input: Input {
                axes: Vec3::X,
                turn: [0.01, 0.],
                ..Default::default()
            },
            actions: Vec::new(),
        });
    }
    let now = s.foresee(guest.pending());
    assert!(s.pos.distance(pos) > 3., "{}", s.pos.distance(pos));
    assert!(s.head.angle_between(head) > 0.3);
    s.recall(now);
    assert_eq!((s.digest(), s.pos, s.head), (digest, pos, head));
}
/// What the guest sees ahead of time is where they end up.
#[test]
fn looking_ahead_comes_true() {
    let mut s = Sim::station(&ship("SALVAGE TUG"), 5, true);
    let walk = Input {
        axes: Vec3::new(0.3, 0., -1.),
        turn: [0.004, 0.001],
        ..Default::default()
    };
    let now = s.foresee([walk; 30].iter());
    let (pos, head) = (s.pos, s.head);
    s.recall(now);
    let f = Frame {
        input: walk,
        actions: Vec::new(),
    };
    for _ in 0..30 {
        s.step_both([&f, &idle()]);
    }
    assert!(s.pos.distance(pos) < 0.5, "{}", s.pos.distance(pos));
    assert!(s.head.angle_between(head) < 0.01);
}
/// Through the public relays, so it needs the internet.
#[test]
#[ignore]
fn a_code_is_enough_to_find_a_friend() {
    let _alone = alone();
    let mut host = Net::invite(0).unwrap();
    let start = Instant::now();
    while host.code().is_none() {
        host.poll();
        assert!(
            start.elapsed() < Duration::from_secs(25),
            "{:?}",
            host.status()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut guest = Net::search();
    // However it is written.
    guest.paste(&host.code().unwrap().to_lowercase());
    let mut sims = meet(&mut host, &mut guest);
    let mut done = [0, 0];
    until(&mut host, &mut guest, |a, b| {
        for (k, n) in [a, b].into_iter().enumerate() {
            assert!(n.poll().is_empty());
            if done[k] < 120 {
                done[k] += n.advance(&mut sims[k], idle);
            }
        }
        done == [120; 2]
    });
    sims[1].swap_crew();
    assert_eq!(sims[0].digest(), sims[1].digest());
}
