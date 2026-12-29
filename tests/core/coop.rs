//! Two people on one ship: the same shift on both computers, and two games
//! talking over a real connection.
use glam::Vec3;
use nominal::{
    coop::{Action, Frame},
    flight::Input,
    net::{Event, Net},
    parts::{Design, HULLS},
    sim::Sim,
};
use std::time::{Duration, Instant};
fn ship(name: &str) -> Design {
    let p = HULLS.iter().find(|p| p.0 == name).expect("example");
    Design::from_text(p.1).unwrap()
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
