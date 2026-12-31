//! The station: getting a contract and a ship there, the trip out and back, and
//! selling what came home.
use glam::{Quat, Vec3};
use nominal::{
    journey::Kind,
    coop::{Action, Frame},
    flight::Input,
    parts::{Design, HULLS},
    press::cube,
    salvage::Worth,
    ship::Role,
    sim::{Mode, Sim},
    station::{Dock, Place},
};
use crate::common;
use common::{lead, supplied};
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
        // As if they had docked first.
        for p in &mut s.ship.pods {
            p.fuel = p.stats.get(nominal::modules::Stat::Fuel);
        }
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
                rest(&mut s, 0.5);
                let berth = s.job.as_ref().unwrap().berth;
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
#[test]
fn the_load_comes_home_and_is_sold() {
    let mut s = port(false);
    s.job.as_mut().unwrap().bank = 1e5;
    let bay = s.ship.pods.iter().position(|p| p.hold.is_some()).unwrap();
    // Something that is not for sale, left on the station.
    let ammo = nominal::modules::item("AMMO").unwrap();
    let at = s.ship.pods[bay].center;
    s.items.push(nominal::items::Item::new(ammo, at));
    lead(&mut s, Kind::Wreck);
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
    lead(&mut s, Kind::Station);
    travel(&mut s);
    assert_eq!(place(&s), Place::Station);
    assert!((worth(&s) - whole).abs() < 1., "{} {whole}", worth(&s));
    assert_eq!(pieces(&s), 1, "the rest stays behind");
    // A different wreck next time does not change what this one is worth.
    lead(&mut s, Kind::Wreck);
    travel(&mut s);
    let b = s.debris.find(id).expect("still aboard");
    s.debris.bodies[b].worth = None;
    rest(&mut s, 0.1);
    assert!((worth(&s) - whole).abs() < 1.);
    lead(&mut s, Kind::Station);
    travel(&mut s);
    let bank = s.job.as_ref().unwrap().bank;
    // Over to the buyer.
    s.board();
    s.mode = Mode::Suit;
    s.crew.suited = true;
    let shop = s.ship.pods.iter().find(|p| p.hold.is_some());
    s.pos = shop.unwrap().center;
    let left = s.items.len();
    s.sell();
    assert_eq!(s.job.as_ref().unwrap().bank, bank, "nothing in the bay yet");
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
    // Fuel has been paid for in the meantime.
    let bank = s.job.as_ref().unwrap().bank;
    s.sell();
    let j = s.job.as_ref().unwrap();
    assert!((j.bank - bank - due).abs() < 1., "{} {due} {:?}", j.bank, j.report);
    assert_eq!(j.report.as_ref().unwrap().tonnes, tonnes);
    assert!((pieces(&s) == 0) && solid(&s) < before);
    assert_eq!((s.on_offer().0, s.items.len()), (0., left));
    s.sell();
    assert!((s.job.as_ref().unwrap().bank - bank - due).abs() < 1., "only once");
}
#[test]
fn both_computers_agree_all_the_way() {
    let runs = [false, true].map(|guest| {
        std::thread::spawn(move || {
            let mut s = port(true);
            lead(&mut s, Kind::Wreck);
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
