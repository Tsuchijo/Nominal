//! The station: getting a contract and a ship there, the trip out and back, and
//! selling what came home.
use glam::{Quat, Vec3};
use nominal::{
    coop::{Action, Frame},
    flight::Input,
    parts::{Design, HULLS},
    press::cube,
    salvage::Worth,
    ship::Role,
    sim::{Mode, Sim},
    station::{Dock, Leg, Place},
    track::Target,
};
mod common;
use common::supplied;
fn ship(name: &str) -> Design {
    let p = HULLS.iter().find(|p| p.0 == name).expect("example");
    Design::from_text(p.1).unwrap()
}
fn port(two: bool) -> Sim {
    supplied(Sim::station(&ship("SALVAGE TUG"), 5, two))
}
fn place(s: &Sim) -> Place {
    s.job.as_ref().unwrap().place
}
fn dock(s: &Sim) -> Dock {
    s.job.as_ref().unwrap().dock
}
fn sit(s: &mut Sim, role: Role) {
    if s.slot != 0 {
        s.board();
    }
    let on = |p: &nominal::ship::Pod| match role {
        Role::Nav => p.mount.nav.is_some(),
        r => p.spec.role == r,
    };
    let i = s.ship.pods.iter().position(on).unwrap();
    let m = s.ship.pods[i].mount;
    s.pos = m
        .nav
        .filter(|_| role == Role::Nav)
        .map_or(m.seat, |n| n.seat);
    s.station = i;
    s.mode = Mode::Console(role);
}
fn wait(s: &mut Sim, most: f32, mut done: impl FnMut(&Sim) -> bool) {
    let end = s.timer + most;
    while !done(s) {
        assert!(s.timer < end, "{}", s.message);
        s.step(Input::default());
    }
}
fn rest(s: &mut Sim, seconds: f32) {
    let end = s.timer + seconds;
    wait(s, seconds + 1., |s| s.timer >= end);
}
/// Into the ring, without the flight there.
fn gate(s: &mut Sim) {
    s.visit_own(|s| {
        let gate = s.job.as_ref().unwrap().gate;
        s.flight.pos = gate + Vec3::X;
        s.flight.velocity = Vec3::ZERO;
    });
    s.job.as_mut().unwrap().dock = Dock::Away;
}
trait Own {
    fn visit_own(&mut self, f: impl FnOnce(&mut Sim));
}
impl Own for Sim {
    fn visit_own(&mut self, f: impl FnOnce(&mut Sim)) {
        if self.slot == 0 {
            f(self)
        } else {
            self.visit(f);
        }
    }
}
fn travel(s: &mut Sim) {
    let from = place(s);
    gate(s);
    wait(s, 60., |s| place(s) != from && s.trip().is_none());
}
fn scrap(tonnes: f32) -> Worth {
    Worth {
        tonnes,
        ..Default::default()
    }
}
/// Fill the first free places in the pens of whatever ship is in front.
fn stack(s: &mut Sim, w: Worth) {
    let (k, i) = (0..s.piles.len())
        .filter(|k| !s.piles[*k].outlet())
        .find_map(|k| {
            let p = &s.piles[k];
            let free = (0..p.cubes.len()).find(|i| p.next(*i) == Some(*i));
            free.map(|i| (k, i))
        })
        .expect("room");
    s.place_item(k, i, cube(w, Vec3::ZERO).unwrap());
}
/// Loose pieces, not counting the station's cart.
fn pieces(s: &Sim) -> usize {
    let all = s.debris.bodies.iter();
    all.filter(|b| b.owner != nominal::cart::CART).count()
}
fn worth(s: &Sim) -> f32 {
    s.takings().1
}
fn solid(s: &Sim) -> u32 {
    s.hull.counts.iter().sum()
}
#[test]
fn the_crew_starts_on_a_station_that_runs() {
    let mut s = port(true);
    assert!(s.on_station_deck() && place(&s) == Place::Station);
    assert!(s.other.as_ref().unwrap().mine && !s.mine);
    // The airbridge comes out and opens the airlock.
    wait(&mut s, 15., |s| s.job.as_ref().unwrap().bridge.ready());
    rest(&mut s, 3.);
    let (whole, air) = (solid(&s), s.pressure().unwrap());
    assert!(air > 0.1 && s.bay().is_some());
    rest(&mut s, 20.);
    assert!((s.pressure().unwrap() - air).abs() < 0.01);
    assert!(s.ship.supply && !s.ship.tripped && s.alarm().is_none());
    assert_eq!((solid(&s), s.flight.pos), (whole, Vec3::ZERO));
    let m = s.mate.as_ref().unwrap();
    assert!(m.slot == 1 && m.pos.distance(s.pos) > 10.);
    assert!(!s.hull.solid_at(m.pos, 5.));
}
#[test]
fn every_ship_finds_a_berth() {
    std::thread::scope(|t| {
        for p in &HULLS {
            t.spawn(move || {
                let mut s = Sim::station(&Design::from_text(p.1).unwrap(), 5, false);
                let berth = s.job.as_ref().unwrap().berth;
                rest(&mut s, 0.5);
                let o = s.other.as_ref().unwrap();
                assert_eq!((o.flight.pos, o.flight.attitude), berth, "{}", p.0);
                // Nothing of it reaches into the station.
                let link = s.link().unwrap();
                for b in &o.shell {
                    let at = link.back(b.as_vec3() + 4.);
                    assert!(!s.hull.solid_at(at, 8.), "{} {at}", p.0);
                }
            });
        }
    });
}
/// Point at a row of the screen in a room from in front of it, and click.
fn touch(s: &mut Sim, room: &str, row: usize) {
    let p = s.ship.pods.iter().find(|p| p.spec.name == room).unwrap();
    let panel = p.mount.panel.unwrap();
    let to = panel.corner + panel.across * 12. + panel.down * (row as f32 + 0.5);
    let out = panel.normal() * (p.center - to).dot(panel.normal()).signum();
    s.pos = to + out * 26.;
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, -out);
    s.act(Action::Primary);
}
#[test]
fn a_contract_is_taken_at_the_board() {
    let mut s = port(false);
    let (first, tall) = nominal::station::BOARD;
    for k in [2, 0] {
        touch(&mut s, "CONTRACTS", first + k * tall + 1);
        let chosen = s.job.as_ref().unwrap().chosen;
        assert_eq!(chosen, Some(k), "{}", s.message);
    }
}
#[test]
fn the_desks_work_with_gloves_on() {
    let mut s = port(false);
    s.crew.suited = true;
    assert!(!s.desk);
    touch(&mut s, "SHIPYARD", 4);
    assert!(s.desk, "{}", s.message);
    stack(&mut s, scrap(3.));
    touch(&mut s, "SCRAP BUYER", 5);
    assert!(s.job.as_ref().unwrap().bank > 0., "{}", s.message);
}
/// From the hall to every room, out of the airlock and into the buyer's bay.
#[test]
fn every_room_can_be_reached() {
    let mut s = port(false);
    for h in &s.hatches {
        for c in h.plane(h.class()).collect::<Vec<_>>() {
            for t in -3..=3 {
                s.hull.set(c + glam::IVec3::AXES[h.axis] * t, 0);
            }
        }
    }
    const STEP: i32 = 6;
    let start = s.pos.floor().as_ivec3() / STEP;
    let mut seen = std::collections::HashSet::from([start]);
    let mut todo = vec![start];
    while let Some(at) = todo.pop() {
        for d in glam::IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
            let next = at + d;
            let p = (next * STEP).as_vec3() + 0.5;
            let near = next.cmpge(glam::IVec3::ZERO).all() && nominal::inside(next * STEP);
            if near && !s.hull.solid_at(p, 5.2) && seen.insert(next) {
                todo.push(next);
            }
        }
    }
    let rooms: Vec<usize> = seen
        .iter()
        .filter_map(|p| s.ship.tile_pod((*p * STEP).as_vec3()))
        .collect();
    for (i, p) in s.ship.pods.iter().enumerate() {
        if p.bounds.is_none() && p.spec.name != "TRUSS" {
            assert!(rooms.contains(&i), "{} is cut off", p.spec.name);
        }
    }
    let out = |p: &glam::IVec3| s.ship.tile_pod((*p * STEP).as_vec3()).is_none();
    assert!(seen.iter().any(out));
}
#[test]
fn nobody_leaves_without_a_contract_or_a_seat() {
    let mut s = port(false);
    sit(&mut s, Role::Bridge);
    gate(&mut s);
    rest(&mut s, 1.);
    assert!(s.trip().is_none() && s.departure().is_err());
    s.choose(0);
    s.mode = Mode::Suit;
    gate(&mut s);
    rest(&mut s, 1.);
    assert!(s.trip().is_none(), "nobody at the helm");
    // Any other chair will not do.
    sit(&mut s, Role::Nav);
    gate(&mut s);
    rest(&mut s, 1.);
    assert!(s.trip().is_none());
    sit(&mut s, Role::Bridge);
    gate(&mut s);
    rest(&mut s, 1.);
    assert_eq!(s.trip().unwrap().leg, Leg::Spool);
    // There is still time to change your mind.
    s.act(Action::Interact);
    rest(&mut s, 0.1);
    assert!(s.trip().is_none() && place(&s) == Place::Station);
    sit(&mut s, Role::Bridge);
    wait(&mut s, 30., |s| s.under_way());
    // But not any more.
    s.act(Action::Interact);
    assert_eq!(s.mode, Mode::Console(Role::Bridge));
    wait(&mut s, 60., |s| place(s) == Place::Wreck);
}
/// The bounty on the board leads to a ship with a crew, and what is left of it
/// goes home like any other wreck.
#[test]
fn a_bounty_leads_to_a_fight() {
    let mut s = port(false);
    let offers = &s.job.as_ref().unwrap().offers;
    let k = offers.iter().position(|c| c.bounty > 0.).unwrap();
    assert!(offers.iter().any(|c| c.bounty == 0.));
    s.choose(k);
    sit(&mut s, Role::Bridge);
    travel(&mut s);
    assert!(place(&s) == Place::Wreck && s.fighting() && s.enemies() > 0);
    for f in &mut s.foes {
        f.person.crew.lost = true;
    }
    wait(&mut s, 10., |s| !s.fighting());
    travel(&mut s);
    assert!(place(&s) == Place::Station && s.foes.is_empty());
    assert!(s.job.as_ref().unwrap().bank > 0.);
}
#[test]
fn a_friend_has_to_be_aboard_and_seated() {
    let mut s = port(true);
    s.choose(1);
    sit(&mut s, Role::Bridge);
    assert!(s.departure().unwrap_err().contains("ABOARD"));
    s.swap_crew();
    sit(&mut s, Role::Bridge);
    s.mode = Mode::Suit;
    s.swap_crew();
    assert!(s.departure().unwrap_err().contains("SEATED"));
    s.swap_crew();
    sit(&mut s, Role::Nav);
    s.swap_crew();
    assert_eq!(s.departure(), Ok(()));
    travel(&mut s);
    assert!(place(&s) == Place::Wreck && s.other.as_ref().unwrap().derelict);
}
#[test]
fn a_ship_comes_to_rest_at_the_other_end() {
    let mut s = port(false);
    s.choose(1);
    let deal = s.job.as_ref().unwrap().offers[1];
    sit(&mut s, Role::Bridge);
    gate(&mut s);
    wait(&mut s, 60., |s| {
        s.trip().is_some_and(|t| t.leg == Leg::Brake)
    });
    let j = s.job.as_ref().unwrap();
    assert_eq!((j.name, j.number), (deal.name, deal.number));
    // Slower all the time, and closer.
    let mut last = (s.trip_speed(), s.trip_left());
    while s.trip().is_some() {
        rest(&mut s, 0.5);
        if s.trip().is_none() {
            break;
        }
        let now = (s.trip_speed(), s.trip_left());
        assert!(now.0 < last.0 && now.1 < last.1);
        last = now;
    }
    assert!(s.flight.velocity.length() < 0.01);
    let away = s.flight.pos.distance(s.other.as_ref().unwrap().flight.pos);
    assert!((40. ..300.).contains(&away), "{away}");
    let seen = s.contacts();
    assert!(seen.iter().any(|b| b.target == Target::Gate));
}
#[test]
fn the_load_comes_home_and_is_sold() {
    let mut s = port(false);
    let bay = s.ship.pods.iter().position(|p| p.hold.is_some()).unwrap();
    // Something that is not for sale, left on the station.
    let ammo = nominal::modules::item("AMMO").unwrap();
    let at = s.ship.pods[bay].center;
    s.items.push(nominal::items::Item::new(ammo, at));
    let left = s.items.len();
    s.choose(0);
    sit(&mut s, Role::Bridge);
    travel(&mut s);
    // A cube, a crate with a part of this wreck in it, and a raw piece of it.
    stack(&mut s, scrap(1.));
    let part = Worth {
        tonnes: 2.,
        parts: vec![(0, true)],
        ..Default::default()
    };
    stack(&mut s, part);
    s.visit(|s| {
        s.hull.rect([0, 0, 300], [447, 447, 303], 0);
        s.fracture();
    });
    let id = s.debris.bodies.last().unwrap().id;
    let hold = s.ship.pods.iter().find_map(|p| p.hold).unwrap();
    let middle = (hold.0 + hold.1).as_vec3() * 0.5;
    let b = s.debris.bodies.last_mut().unwrap();
    b.rest = Some((0, middle, Quat::IDENTITY));
    rest(&mut s, 0.2);
    let whole = worth(&s);
    assert!(whole > 0.);
    let price = s.job.as_ref().unwrap().finds[0].price;
    travel(&mut s);
    assert_eq!(place(&s), Place::Station);
    assert!((worth(&s) - whole).abs() < 1., "{} {whole}", worth(&s));
    assert_eq!(pieces(&s), 1, "the rest stays behind");
    // A different wreck next time does not change what this one is worth.
    s.choose(2);
    travel(&mut s);
    let b = s.debris.find(id).expect("still aboard");
    s.debris.bodies[b].worth = None;
    rest(&mut s, 0.1);
    assert!((worth(&s) - whole).abs() < 1.);
    travel(&mut s);
    // Over to the buyer.
    s.board();
    s.mode = Mode::Suit;
    s.crew.suited = true;
    let shop = s.ship.pods.iter().find(|p| p.hold.is_some());
    s.pos = shop.unwrap().center;
    assert_eq!(s.items.len(), left);
    s.sell();
    assert_eq!(s.job.as_ref().unwrap().bank, 0., "nothing in the bay yet");
    let own = s.other.as_mut().unwrap();
    let mut load = Vec::new();
    for p in &mut own.piles {
        load.extend(p.cubes.iter_mut().filter_map(Option::take));
    }
    assert_eq!(load.len(), 2);
    for c in load {
        stack(&mut s, c.item.worth.unwrap());
    }
    let hold = s.ship.pods.iter().find_map(|p| p.hold).unwrap();
    let b = s.debris.find(id).unwrap();
    s.debris.bodies[b].rest = Some((1, (hold.0 + hold.1).as_vec3() * 0.5, Quat::IDENTITY));
    rest(&mut s, 0.1);
    let (tonnes, due) = s.on_offer();
    assert!((due - whole).abs() < 1. && due > price && tonnes > 3.);
    let before = solid(&s);
    s.sell();
    let j = s.job.as_ref().unwrap();
    assert!((j.bank - due).abs() < 1., "{} {due} {:?}", j.bank, j.report);
    assert_eq!(j.report.as_ref().unwrap().tonnes, tonnes);
    assert!((pieces(&s) == 0) && solid(&s) < before);
    assert_eq!((s.on_offer().0, s.items.len()), (0., left));
    s.sell();
    assert!((s.job.as_ref().unwrap().bank - due).abs() < 1., "only once");
}
/// Without a hangar, a piece in the cage outside makes the trip and is sold.
#[test]
fn a_caged_piece_comes_home_and_is_sold() {
    let mut s = supplied(Sim::station(&ship("SCOUT"), 5, false));
    s.choose(0);
    sit(&mut s, Role::Bridge);
    travel(&mut s);
    // A block out of the wreck, let go of in the cage.
    let o = s.other.as_mut().unwrap();
    let room = o.ship.pods.iter().rfind(|p| p.bounds.is_some());
    let p = room.unwrap().center.as_ivec3() - glam::IVec3::Y * 28;
    for d in [-20, 20] {
        for k in 0..3 {
            let (mut lo, mut hi) = (p - 22, p + 22);
            (lo[k], hi[k]) = (p[k] + d - 1, p[k] + d + 1);
            o.hull.rect(lo.to_array(), hi.to_array(), 0);
        }
    }
    s.visit(|s| s.fracture());
    rest(&mut s, 0.1);
    let small = s.debris.bodies.iter();
    let small = small.filter(|b| !b.drone && b.size.max_element() <= 50);
    let id = small.max_by_key(|b| b.cells).unwrap().id;
    let middle = |s: &Sim| {
        let hold = s.ship.pods.iter().find_map(|p| p.hold).unwrap();
        (hold.0 + hold.1).as_vec3() * 0.5
    };
    let put = |s: &mut Sim| {
        let (pos, still) = (s.global(middle(s)), s.flight.velocity);
        let i = s.debris.find(id).unwrap();
        let b = &mut s.debris.bodies[i];
        (b.rest, b.pos, b.velocity, b.spin) = (None, pos, still, Vec3::ZERO);
    };
    let held = |s: &Sim| s.debris.bodies[s.debris.find(id).unwrap()].rest;
    put(&mut s);
    rest(&mut s, 2.);
    assert_eq!(held(&s).map(|r| r.0), Some(0));
    travel(&mut s);
    assert_eq!(place(&s), Place::Station);
    assert_eq!(held(&s).map(|r| r.0), Some(0), "still in the cage");
    assert_eq!(pieces(&s), 1, "the rest stays behind");
    // Carried over to the buyer.
    s.board();
    s.mode = Mode::Suit;
    s.crew.suited = true;
    s.pos = middle(&s);
    s.sell();
    assert_eq!(s.job.as_ref().unwrap().bank, 0., "not from out there");
    put(&mut s);
    rest(&mut s, 2.);
    assert_eq!(held(&s).map(|r| r.0), Some(1), "in the buyer's bay");
    s.sell();
    assert!(s.job.as_ref().unwrap().bank > 0. && (pieces(&s) == 0));
}
#[test]
fn the_clamps_let_go_and_take_hold() {
    let mut s = port(false);
    s.board();
    rest(&mut s, 0.5);
    assert_eq!(dock(&s), Dock::Held);
    sit(&mut s, Role::Bridge);
    let ahead = Input {
        axes: Vec3::NEG_Z,
        ..Default::default()
    };
    s.step(ahead);
    // Once the airbridge is out of the way.
    wait(&mut s, 15., |s| dock(s) == Dock::Free);
    let end = s.timer + 120.;
    while dock(&s) != Dock::Away {
        s.step(ahead);
        assert!(s.timer < end, "{}", s.message);
    }
    // Drift back beside the berth.
    let berth = s.job.as_ref().unwrap().berth;
    s.flight.pos = berth.0 + Vec3::new(20., 3., -10.);
    s.flight.velocity = Vec3::ZERO;
    s.flight.omega = Vec3::ZERO;
    for p in &mut s.ship.pods {
        p.fuel *= 0.5;
    }
    let fuel = s.ship.fuel();
    wait(&mut s, 30., |s| dock(s) == Dock::Held);
    assert_eq!((s.flight.pos, s.flight.attitude), berth);
    assert!(s.ship.fuel() > fuel);
}
#[test]
fn a_new_ship_takes_the_place_of_the_old_one() {
    let mut s = port(false);
    let (tug, scout) = (ship("SALVAGE TUG"), ship("SCOUT"));
    s.visit(|s| {
        s.hull.rect([0, 0, 300], [447, 447, 340], 0);
    });
    let name = |s: &Sim| s.home().0.unwrap().to_text();
    // Not with scrap aboard, and not with somebody in it.
    s.visit(|s| stack(s, scrap(1.)));
    assert!(s.refit(&scout).is_err());
    s.visit(|s| {
        for p in &mut s.piles {
            p.cubes.iter_mut().for_each(|c| *c = None);
        }
    });
    s.board();
    assert!(s.refit(&scout).is_err());
    s.board();
    assert!(s.on_station_deck());
    let hurt: u32 = s.other.as_ref().unwrap().hull.counts.iter().sum();
    assert_eq!(s.refit(&tug), Ok(()));
    let whole: u32 = s.other.as_ref().unwrap().hull.counts.iter().sum();
    assert!(whole > hurt);
    assert_eq!(s.refit(&scout), Ok(()));
    assert_eq!(name(&s), scout.to_text());
    let berth = s.job.as_ref().unwrap().berth;
    rest(&mut s, 0.5);
    assert_eq!(s.other.as_ref().unwrap().flight.pos, berth.0);
    // It cannot be traded while it is out.
    s.choose(0);
    sit(&mut s, Role::Bridge);
    travel(&mut s);
    assert!(s.refit(&tug).is_err());
    assert_eq!(name(&s), scout.to_text());
}
#[test]
fn an_order_reaches_the_yard_in_pieces() {
    let mut s = port(true);
    let d = ship("GUNSHIP");
    let text = d.to_text();
    let mut all: Vec<Action> = text
        .as_bytes()
        .chunks(4)
        .map(|c| {
            let mut four = [0; 4];
            four[..c.len()].copy_from_slice(c);
            Action::Paper(four)
        })
        .collect();
    all.push(Action::Order);
    for part in all.chunks(nominal::coop::BUSY) {
        let f = Frame {
            actions: part.to_vec(),
            ..Default::default()
        };
        let there = Frame::decode(&f.encode()).unwrap();
        assert_eq!(there.actions, f.actions);
        s.step_both([&Frame::default(), &there]);
    }
    assert_eq!(s.home().0.unwrap().to_text(), text);
    // Nonsense changes nothing.
    s.act(Action::Paper([255; 4]));
    s.act(Action::Order);
    assert_eq!(s.home().0.unwrap().to_text(), text);
}
#[test]
fn both_computers_agree_all_the_way() {
    let runs = [false, true].map(|guest| {
        std::thread::spawn(move || {
            let mut s = port(true);
            s.choose(1);
            sit(&mut s, Role::Bridge);
            s.swap_crew();
            sit(&mut s, Role::Nav);
            s.swap_crew();
            gate(&mut s);
            let mut out = Vec::new();
            for t in 0..1500 {
                let look = Frame {
                    input: Input {
                        turn: [0.01, 0.002],
                        ..Default::default()
                    },
                    actions: vec![Action::Cycle(1)],
                };
                s.step_both([&Frame::default(), &look]);
                if guest {
                    s.swap_crew();
                    let _ = (s.eye(), s.contacts(), s.task(), s.signs(), s.on_offer());
                    s.swap_crew();
                }
                if t % 100 == 0 {
                    out.push(s.digest());
                }
            }
            assert_eq!(place(&s), Place::Wreck);
            out
        })
    });
    let [a, b] = runs.map(|r| r.join().unwrap());
    assert_eq!(a, b);
}
#[test]
fn guns_stay_quiet_around_the_station() {
    let mut s = port(false);
    let whole = solid(&s);
    s.board();
    let g = s.guns.iter().position(|g| g.outside).unwrap();
    s.take_gun(g);
    for _ in 0..60 {
        s.fire();
        s.step(Input::default());
    }
    assert!(s.message.contains("LOCKED"), "{}", s.message);
    s.board();
    assert_eq!(solid(&s), whole);
}
#[test]
#[ignore = "prints timings"]
fn timing() {
    let t = std::time::Instant::now();
    let mut s = port(false);
    println!("arrive {:?}", t.elapsed());
    let t = std::time::Instant::now();
    for _ in 0..300 {
        s.step(Input::default());
    }
    println!("tick {:?}", t.elapsed() / 300);
    let t = std::time::Instant::now();
    let d = ship("SALVAGE TUG");
    s.refit(&d).unwrap();
    println!("refit {:?}", t.elapsed());
    s.choose(2);
    sit(&mut s, Role::Bridge);
    gate(&mut s);
    let mut worst = 0f32;
    while place(&s) == Place::Station {
        let t = std::time::Instant::now();
        s.step(Input::default());
        worst = worst.max(t.elapsed().as_secs_f32());
    }
    println!("swap {worst} s");
}
/// Nothing but pushing forward, there and back.
#[test]
fn the_way_out_and_in_is_clear() {
    let mut s = port(false);
    s.choose(0);
    sit(&mut s, Role::Bridge);
    let push = |s: &mut Sim, top: f32| {
        let on = s.flight.velocity.length() < top;
        s.step(Input {
            axes: if on { Vec3::NEG_Z } else { Vec3::ZERO },
            ..Default::default()
        });
        assert!(!s.message.contains("COLLISION"), "{}", s.message);
        assert!(s.timer < 400., "{} {}", s.message, s.flight.pos);
    };
    while s.trip().is_none() {
        push(&mut s, 12.);
    }
    println!("in the ring after {:.0} s", s.timer);
    wait(&mut s, 60., |s| {
        place(s) == Place::Wreck && s.trip().is_none()
    });
    travel(&mut s);
    let start = s.timer;
    while dock(&s) != Dock::Held {
        push(&mut s, 6.);
    }
    println!("docked after {:.0} s", s.timer - start);
}
/// How far a piece in the bay comes along in two seconds, with the arm or by hand.
fn haul(s: &mut Sim, id: u32, arm: bool) -> f32 {
    let hold = s.ship.pods.iter().find_map(|p| p.hold).unwrap();
    let middle = (hold.0 + hold.1).as_vec3() * 0.5;
    // Something solid of it right there, since pieces are hollow.
    let b = &s.debris.bodies[s.debris.find(id).unwrap()];
    let n = b.size;
    let cells = (0..n.element_product())
        .map(|i| b.origin + glam::IVec3::new(i % n.x, i / n.x % n.y, i / n.x / n.y));
    let off = cells
        .filter(|c| s.debris.cell(b, *c) != 0)
        .map(|c| c.as_vec3() + 0.5 - b.middle())
        .min_by(|a, b| a.length().total_cmp(&b.length()))
        .unwrap();
    let b = s.debris.find(id).unwrap();
    s.debris.bodies[b].rest = Some((0, middle - off, Quat::IDENTITY));
    s.grab = None;
    if arm {
        sit(s, Role::Arm);
    } else {
        s.mode = Mode::Suit;
        s.crew.suited = true;
        s.velocity = Vec3::ZERO;
        s.head = Quat::IDENTITY;
        s.pos = middle + Vec3::Z * 40.;
    }
    s.step(Input::default());
    if arm {
        let a = s.arm.as_mut().unwrap();
        a.hold = None;
        a.turn = Quat::IDENTITY;
        a.at = middle + Vec3::Z * 40.;
    }
    s.act(Action::Primary);
    let held = s.arm.as_ref().unwrap().hold.is_some();
    assert!(if arm { held } else { s.grab.is_some() }, "{}", s.message);
    let at = |s: &Sim| s.local(s.debris.bodies[s.debris.find(id).unwrap()].pos);
    let start = at(s);
    for _ in 0..240 {
        s.step(Input {
            axes: if arm { Vec3::NEG_Z } else { Vec3::ZERO },
            ..Default::default()
        });
        if !arm {
            // Hold it out farther, a little at a time.
            s.pos.z = (s.pos.z - 0.2).max(middle.z);
            s.velocity = Vec3::ZERO;
        }
    }
    start.z - at(s).z
}
/// The clamps hold the ship, not what somebody is moving about in it.
#[test]
fn scrap_moves_as_freely_in_the_berth_as_at_a_wreck() {
    for arm in [true, false] {
        let mut s = port(false);
        s.choose(0);
        sit(&mut s, Role::Bridge);
        travel(&mut s);
        s.visit(|s| {
            s.hull.rect([0, 0, 420], [447, 447, 423], 0);
            s.hull.rect([0, 0, 450], [447, 447, 453], 0);
            s.fracture();
        });
        let bodies = s.debris.bodies.iter();
        let small = bodies.filter(|b| b.cells > 300 && b.radius() < 2.5);
        let b = small.max_by_key(|b| b.cells).expect("a piece");
        let (id, tonnes) = (b.id, b.mass());
        s.autopilot = false;
        let there = haul(&mut s, id, arm);
        s.grab = None;
        s.arm.as_mut().unwrap().hold = None;
        let hold = s.ship.pods.iter().find_map(|p| p.hold).unwrap();
        let middle = (hold.0 + hold.1).as_vec3() * 0.5;
        let b = s.debris.find(id).unwrap();
        s.debris.bodies[b].rest = Some((0, middle, Quat::IDENTITY));
        sit(&mut s, Role::Bridge);
        travel(&mut s);
        s.flight.pos = s.job.as_ref().unwrap().berth.0 + Vec3::new(20., 3., -10.);
        wait(&mut s, 30., |s| dock(s) == Dock::Held);
        let berth = s.job.as_ref().unwrap().berth;
        let here = haul(&mut s, id, arm);
        println!("arm {arm}: {tonnes} t, {there} at the wreck, {here} docked");
        assert!(there > 1., "{there}");
        assert!(here > there * 0.7, "{here} docked, {there} at the wreck");
        assert_eq!((s.flight.pos, s.flight.attitude), berth);
    }
}
/// Not even by an autopilot that still wants the heading from before.
#[test]
fn nothing_pushes_a_ship_in_the_clamps() {
    let mut s = port(false);
    sit(&mut s, Role::Bridge);
    s.flight.goal = Some(Quat::from_rotation_y(2.));
    let ammo = nominal::modules::item("AMMO").unwrap();
    let hold = s.ship.pods.iter().find_map(|p| p.hold).unwrap();
    let at = (hold.0 + hold.1).as_vec3() * 0.5;
    s.items.push(nominal::items::Item::new(ammo, at));
    let fuel = s.ship.fuel();
    rest(&mut s, 3.);
    let i = s.items.last().unwrap();
    assert!(i.pos.distance(at) < 0.1, "{} from {at}", i.pos);
    assert!(s.rig.throttle.iter().all(|t| *t == 0.));
    assert!(s.ship.fuel() >= fuel * 0.999);
}
