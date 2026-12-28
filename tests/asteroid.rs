//! Asteroids: metal in rock, taken apart and sold like scrap.
mod common;
use common::supplied;
use glam::{IVec3, Quat, Vec3};
use nominal::{
    asteroid::{self, tonnes, value, Metals, KINDS, ORES, RADIOACTIVE, ROCK},
    coop::Action,
    flight::Input,
    modules::System,
    parts::{Design, PRESETS},
    press::cube,
    salvage::Worth,
    scan::EXAMPLE,
    sensors::{Key, Page},
    ship::Role,
    sim::{Mode, Sim, Tool},
    station::{Dock, Place},
    systems::DENSITY,
};
const GOLD: u8 = ORES[asteroid::GOLD].material;
const PAY: f32 = ORES[asteroid::GOLD].pay;
/// So many tonnes of one metal.
fn only(k: usize, t: f32) -> Worth {
    let mut metals = Metals::default();
    metals[k] = t;
    Worth {
        tonnes: t,
        metals,
        ..Default::default()
    }
}
fn ship(name: &str, extra: &str) -> Design {
    let p = PRESETS.iter().find(|p| p.0 == name).expect("example");
    Design::from_text(&format!("{}{extra}", p.1)).unwrap()
}
fn mine() -> Sim {
    supplied(Sim::mining(&ship("SALVAGE TUG", ""), 7, 0, false))
}
fn rest(s: &mut Sim, seconds: f32) {
    for _ in 0..(seconds * 60.) as usize {
        s.step(Input::default());
    }
}
fn look(s: &mut Sim, at: Vec3, to: Vec3) {
    s.mode = Mode::Suit;
    s.crew.suited = true;
    s.pos = at;
    s.velocity = Vec3::ZERO;
    let d = (to - at).normalize();
    s.head = Quat::from_rotation_y((-d.x).atan2(-d.z)) * Quat::from_rotation_x(d.y.asin());
}
fn gold(w: &Worth) -> f32 {
    w.metals[asteroid::GOLD]
}
/// Tonnes of a material in the asteroid itself.
fn left(s: &Sim, m: u8) -> f32 {
    let v = if s.derelict {
        &s.hull
    } else {
        &s.other.as_ref().unwrap().hull
    };
    v.cells.iter().filter(|c| **c == m).count() as f32 / DENSITY
}
/// Cut the asteroid in two and give the smaller part.
fn half(s: &mut Sim) -> usize {
    let o = s.other.as_mut().unwrap();
    let z = o.flight.pivot.z as i32 + 14;
    o.hull.rect([0, 0, z], [447, 447, z + 2], 0);
    s.visit(|s| s.fracture());
    s.step(Input::default());
    let all = 0..s.debris.bodies.len();
    all.max_by_key(|i| s.debris.bodies[*i].cells).expect("half")
}
#[test]
fn an_asteroid_holds_the_metal_it_was_sold_with() {
    let tug = ship("SALVAGE TUG", "");
    let make = |seed, n| Sim::mining(&tug, seed, n, false).digest();
    assert_eq!(make(7, 0), make(7, 0));
    assert_ne!(make(7, 0), make(8, 0));
    let mut seen = Metals::default();
    for n in 0..7 {
        let s = Sim::mining(&tug, 3 + n % 2, n, false);
        let j = s.job.as_ref().unwrap();
        println!("{} {:.0} T, {:?}", j.name, j.tonnes, j.metals);
        assert!(s.mining_here() && j.finds.is_empty());
        let all = tonnes(&j.metals);
        assert!(all > 0. && all < j.tonnes * 0.3, "mostly rock");
        assert!(s.debris.bodies.len() < 5, "it hangs together");
        let mut sum = left(&s, ROCK);
        for k in 0..KINDS {
            let t = left(&s, ORES[k].material);
            assert!((t - j.metals[k]).abs() < 0.1, "{}", ORES[k].name);
            sum += t;
            seen[k] += t;
        }
        assert!((sum - s.wreck_left()).abs() < 0.1);
    }
    assert!(
        seen.iter().all(|t| *t > 0.),
        "every kind somewhere {seen:?}"
    );
}
/// Rock pays nothing, and the gold is counted wherever the cuts go.
#[test]
fn only_the_gold_pays() {
    let mut s = mine();
    let whole = left(&s, GOLD);
    let i = half(&mut s);
    let w = s.debris.bodies[i].worth.clone().expect("a price");
    assert!(gold(&w) > 0. && w.rock > w.metal() && w.scrap() < 1e-3);
    assert!((s.price(&w) - gold(&w) * PAY).abs() < 1.);
    assert!(gold(&w) + left(&s, GOLD) <= whole + 1e-3);
    assert!(s.describe(&s.debris.bodies[i]).contains("GOLD"));
    // Cut once more, and what was not burnt away is still there.
    let c = s.debris.bodies[i].middle();
    let far = Vec3::X * 300.;
    s.debris.cut(i, c - far, c + far, 3.);
    let id = s.debris.bodies[i].id;
    rest(&mut s, 0.5);
    let i = s.debris.find(id).unwrap();
    let less = s.debris.bodies[i].worth.as_ref().unwrap();
    assert!(gold(less) <= gold(&w) && less.rock < w.rock);
}
/// The compactor keeps the metals apart, down to the last of them, and no rock.
#[test]
fn only_metal_comes_out_of_the_compactor() {
    let mut s = mine();
    // A block cut out around some gold, in hand in front of the compactor.
    let o = s.other.as_mut().unwrap();
    let c = o.flight.pivot.as_ivec3();
    let near = (0..40i32.pow(3)).map(|n| c - 20 + IVec3::new(n % 40, n / 40 % 40, n / 1600));
    let mut nuggets = near.filter(|p| o.hull.get(*p) == GOLD);
    let c = nuggets.next().expect("gold near the middle");
    let (lo, hi) = (c - 20, c + 20);
    for k in 0..3 {
        for side in [lo[k] - 2, hi[k] + 1] {
            let (mut a, mut b) = (lo - 2, hi + 2);
            (a[k], b[k]) = (side, side + 1);
            o.hull.rect(a.into(), b.into(), 0);
        }
    }
    s.visit(|s| s.fracture());
    s.step(Input::default());
    let mut all = s.debris.bodies.iter();
    let i = all.position(|b| b.origin == lo).expect("a block");
    let id = s.debris.bodies[i].id;
    let w = s.debris.bodies[i].worth.clone().unwrap();
    assert!(gold(&w) > 0. && w.rock > 0., "{w:?}");
    let pod = s.ship.pods.iter().find_map(|p| p.mount.hopper).unwrap();
    let mouth = (pod.0 + pod.1).as_vec3() * 0.5;
    look(&mut s, mouth - Vec3::Z * 60., mouth);
    let at = s.pos + Vec3::NEG_Y * 5.;
    s.debris.bodies[i].pos = s.global(at);
    s.debris.bodies[i].velocity = Vec3::ZERO;
    s.tool = Tool::Hands;
    s.act(Action::Primary);
    assert!(s.grab.is_some(), "{}", s.message);
    s.act(Action::Primary);
    assert!(s.debris.find(id).is_none(), "{}", s.message);
    assert!((s.hoppers().0 - gold(&w)).abs() < 1e-4, "the rock is gone");
    s.press.metals[asteroid::GOLD] += 0.1;
    s.press.metals[asteroid::IRON] += 1.3;
    let gold = gold(&w) + 0.1;
    rest(&mut s, 20.);
    println!("{gold} T of gold, {} T left", s.hoppers().0);
    assert!(s.hoppers().0 < 1e-5, "nothing stays behind");
    let cubes = s.piles.iter().flat_map(|p| p.cubes.iter().flatten());
    let cubes: Vec<Worth> = cubes.filter_map(|c| c.item.worth.clone()).collect();
    for w in &cubes {
        let k = asteroid::present(&w.metals);
        assert!(k.len() == 1 && w.metal() == w.tonnes, "{w:?}");
        assert!(w.tonnes <= ORES[k[0]].load);
    }
    let sum = |k: usize| cubes.iter().map(|w| w.metals[k]).sum::<f32>();
    assert!((sum(asteroid::GOLD) - gold).abs() < 1e-3);
    assert!((sum(asteroid::IRON) - 1.3).abs() < 1e-3);
    assert!((s.metal_aboard() - gold - 1.3).abs() < 1e-3);
    let iron = 1.3 * ORES[asteroid::IRON].pay;
    assert!((s.takings().1 - gold * PAY - iron).abs() < 2.);
}
/// The same tools work on it as on a wreck, and it can be walked around on.
#[test]
fn people_cut_it_by_hand() {
    let mut s = mine();
    s.visit(|s| {
        let c = s.flight.pivot;
        look(s, c + Vec3::X * 170., c);
        // Straight down to the surface.
        let hit = s.scrap_ahead(400.).expect("rock ahead");
        look(s, hit.at + Vec3::X * 25., hit.at);
    });
    let at = s.other.as_ref().unwrap();
    let (c, turn) = (at.flight.pivot, at.flight.attitude);
    let hit = at.hull.pick_within(c + Vec3::X * 200., Vec3::NEG_X, 400.);
    let hit = hit.expect("the surface");
    let space = |p: Vec3| at.flight.pos + turn * (p - c) * 0.05;
    let (a, b) = (space(hit + Vec3::X * 25.), space(hit));
    let (a, b) = (s.local(a), s.local(b));
    look(&mut s, a, b);
    let before = left(&s, ROCK) + left(&s, GOLD);
    s.tool = Tool::Laser;
    for _ in 0..90 {
        s.step(Input {
            trigger: true,
            turn: [0.01, 0.],
            ..Default::default()
        });
    }
    assert!(left(&s, ROCK) + left(&s, GOLD) < before, "{}", s.message);
    s.tool = Tool::Hands;
    rest(&mut s, 5.);
    assert!(s.derelict, "it is the nearer of the two");
    assert!(s.bay().is_none() && s.pressure().is_none());
}
/// A sweep with the cutter on the bow takes a chunk off, solid as the rock is.
#[test]
fn the_beam_cutter_takes_a_chunk_off() {
    let mut s = mine();
    let k = s.guns.iter().position(|g| g.kind == System::Beam).unwrap();
    let (out, from) = (s.guns[k].base * Vec3::NEG_Z, s.guns[k].pivot);
    let there = s.global(from) + s.flight.attitude * out * 20.;
    s.other.as_mut().unwrap().flight.pos = there;
    s.take_gun(k);
    let side = out.any_orthonormal_vector();
    let up = side.cross(out);
    let mut best = 0;
    // From one edge to the other, higher up each time until one comes loose.
    for high in [2.6, 2.2, 1.8, 1.4] {
        for n in 0..=240 {
            let across = n as f32 / 24. - 5.;
            let goal = (out * 20. + side * across + up * high).normalize();
            let g = &mut s.guns[k];
            let to = g.base.inverse() * goal;
            (g.yaw, g.pitch) = ((-to.x).atan2(-to.z), to.y.asin());
            s.step(Input {
                trigger: true,
                ..Default::default()
            });
        }
        rest(&mut s, 0.5);
        best = s.debris.bodies.iter().map(|b| b.cells).max().unwrap_or(0);
        println!("{high} m up: {:.1} T, {}", best as f32 / DENSITY, s.message);
        if best as f32 > DENSITY {
            break;
        }
    }
    assert!(best as f32 > DENSITY, "over a tonne: {}", s.message);
}
/// From the board to the rock, home with the gold and over to the buyer.
#[test]
fn a_contract_leads_to_gold_and_back() {
    let mut s = supplied(Sim::station(&ship("SALVAGE TUG", ""), 5, false));
    let place = |s: &Sim| s.job.as_ref().unwrap().place;
    let travel = |s: &mut Sim| {
        let from = place(s);
        let gate = s.job.as_ref().unwrap().gate;
        s.flight.pos = gate + Vec3::X;
        s.flight.velocity = Vec3::ZERO;
        s.job.as_mut().unwrap().dock = Dock::Away;
        for _ in 0..60 * 60 {
            s.step(Input::default());
            if place(s) != from && s.trip().is_none() {
                return;
            }
        }
        panic!("{}", s.message);
    };
    let offers = &s.job.as_ref().unwrap().offers;
    let k = offers.iter().position(|c| c.rock()).expect("a rock");
    let deal = offers[k];
    let p = s.ship.pods.iter().find(|p| p.spec.name == "CONTRACTS");
    let p = p.unwrap();
    let panel = p.mount.panel.unwrap();
    let (first, tall) = nominal::station::BOARD;
    let row = (first + k * tall) as f32 + 1.5;
    let to = panel.corner + panel.across * 12. + panel.down * row;
    let out = panel.normal() * (p.center - to).dot(panel.normal()).signum();
    s.pos = to + out * 26.;
    s.head = Quat::from_rotation_arc(Vec3::NEG_Z, -out);
    s.act(Action::Primary);
    assert_eq!(s.job.as_ref().unwrap().chosen, Some(k), "{}", s.message);
    s.board();
    let deck = s.ship.pods.iter().position(|p| p.spec.role == Role::Bridge);
    s.station = deck.unwrap();
    s.pos = s.ship.pods[s.station].mount.seat;
    s.mode = Mode::Console(Role::Bridge);
    travel(&mut s);
    assert!(place(&s) == Place::Wreck && s.mining_here());
    let j = s.job.as_ref().unwrap();
    assert_eq!(j.name, deal.name);
    assert!(
        (tonnes(&j.metals) - tonnes(&deal.metals)).abs() < 0.01,
        "as promised"
    );
    // Half of it goes home, on the magnets of the hangar.
    let i = half(&mut s);
    let hold = s.ship.pods.iter().find_map(|p| p.hold).unwrap();
    let middle = (hold.0 + hold.1).as_vec3() * 0.5;
    s.debris.bodies[i].rest = Some((0, middle, Quat::IDENTITY));
    let (id, price) = (s.debris.bodies[i].id, s.takings().1);
    assert!(price > 0. && s.metal_aboard() > 0.);
    travel(&mut s);
    assert!(place(&s) == Place::Station && !s.mining_here());
    // Looked at again, it is still a piece of that rock.
    let i = s.debris.find(id).expect("aboard");
    s.debris.bodies[i].worth = None;
    rest(&mut s, 0.1);
    assert!((s.takings().1 - price).abs() < 1.);
    s.board();
    s.mode = Mode::Suit;
    let hold = s.ship.pods.iter().find_map(|p| p.hold).unwrap();
    let i = s.debris.find(id).unwrap();
    s.debris.bodies[i].rest = Some((1, (hold.0 + hold.1).as_vec3() * 0.5, Quat::IDENTITY));
    // And a cube of it, from the pens.
    let w = only(asteroid::GOLD, 0.25);
    s.place_item(0, 0, cube(w, Vec3::ZERO).unwrap());
    s.sell();
    let j = s.job.as_ref().unwrap();
    let r = j.report.as_ref().expect("a sale");
    assert!((j.bank - price - 0.25 * PAY).abs() < 1., "{}", j.bank);
    assert!(r.scrap.abs() < 1. && value(&r.metals) > 0. && r.rock > tonnes(&r.metals));
}
#[test]
fn a_system_sensor_finds_the_seams() {
    let mut s = Sim::mining(&ship("GUNSHIP", EXAMPLE), 7, 1, false);
    let nav = s.ship.pods[0].mount.nav.unwrap();
    (s.pos, s.head, s.mode) = (nav.seat, nav.facing, Mode::Console(Role::Nav));
    s.press(Key::Page(Page::Scan));
    rest(&mut s, 0.1);
    s.press(Key::Scan);
    rest(&mut s, 5.);
    let v = s.survey_of_other().expect("a scan");
    let all = value(&s.job.as_ref().unwrap().metals);
    println!("{} seams, {:.0} of {all:.0} CR", v.entries.len(), v.total());
    assert!(v.entries.len() > 3);
    assert!(v.total() <= all + 1. && v.total() > all * 0.7);
    let (lo, hi) = s.other_rooms()[0];
    for e in &v.entries {
        let at = e.at[0] / 64.;
        assert!(at.cmpge(lo).all() && at.cmple(hi).all(), "in the box");
    }
}
/// Radioactives are only another metal for now.
#[test]
fn radioactives_hurt_nobody() {
    let mut s = mine();
    s.place_item(0, 0, cube(only(RADIOACTIVE, 0.25), Vec3::ZERO).unwrap());
    let before = s.crew.health.clone();
    rest(&mut s, 10.);
    assert_eq!(format!("{before:?}"), format!("{:?}", s.crew.health));
}
/// Both of a crew see the same rock.
#[test]
fn two_can_mine_together() {
    let run = || {
        let mut s = Sim::mining(&ship("SALVAGE TUG", ""), 9, 2, true);
        half(&mut s);
        rest(&mut s, 3.);
        s.digest()
    };
    assert_eq!(run(), run());
}
/// Small ones drift about near wrecks and in fights too, clear of the ships.
#[test]
fn small_asteroids_turn_up_elsewhere() {
    use nominal::asteroid::STRAY;
    let tug = ship("SALVAGE TUG", "");
    let strays = |s: &Sim| -> Vec<usize> {
        let all = 0..s.debris.bodies.len();
        all.filter(|i| s.debris.bodies[*i].owner == STRAY).collect()
    };
    let (mut some, mut none, mut rich) = (0, 0, 0);
    for seed in 0..12 {
        let mut s = match seed % 2 {
            0 => Sim::salvage(&tug, seed, 1, false),
            _ => Sim::hunt(&tug, seed, 0, false),
        };
        assert!(strays(&s).is_empty());
        s.strew();
        rest(&mut s, 0.1);
        let all = strays(&s);
        assert!(all.len() <= 6);
        *(if all.is_empty() { &mut none } else { &mut some }) += 1;
        for i in all {
            let b = &s.debris.bodies[i];
            let w = b.worth.as_ref().expect("a price");
            assert!(w.rock > w.metal() && w.scrap() < 1e-3 && w.parts.is_empty());
            assert!(s.describe(b).contains("ROCK"));
            rich += (w.metal() > 0.) as u32;
            let other = s.other.as_ref().unwrap();
            for f in [&s.flight, &other.flight] {
                assert!(b.pos.distance(f.pos) > 25., "clear of the ships");
            }
        }
        assert!(!s.mining_here(), "it is still a wreck or a fight");
    }
    assert!(some > 3 && none > 0 && rich > 3, "{some} {none} {rich}");
}
/// One can be brought home and sold from anywhere.
#[test]
fn a_small_asteroid_pays_for_its_metal() {
    use nominal::asteroid::STRAY;
    let run = |seed: u32| {
        let mut s = Sim::salvage(&ship("SALVAGE TUG", ""), seed, 1, false);
        s.strew();
        s
    };
    let rich = |s: &Sim| {
        let mut all = s.debris.bodies.iter();
        all.position(|b| b.owner == STRAY && b.worth.as_ref().is_some_and(|w| w.metal() > 0.))
    };
    let seed = (0..20).find(|n| rich(&run(*n)).is_some()).expect("metal");
    assert_eq!(run(seed).digest(), run(seed).digest());
    let mut s = run(seed);
    let i = rich(&s).unwrap();
    let hold = s.ship.pods.iter().find_map(|p| p.hold).unwrap();
    let middle = (hold.0 + hold.1).as_vec3() * 0.5;
    s.debris.bodies[i].rest = Some((0, middle, Quat::IDENTITY));
    let w = s.debris.bodies[i].worth.clone().unwrap();
    assert!((s.takings().1 - value(&w.metals)).abs() < 1.);
    assert!((s.metal_aboard() - w.metal()).abs() < 1e-3);
}
/// Closing in while the gunner sweeps fast, so that the cut lags behind the aim. The
/// beam must not start inside the ship that it is mounted on.
#[test]
fn the_beam_cutter_spares_its_own_ship() {
    for speed in [6., 8., 10.] {
        let mut s = mine();
        let k = s.guns.iter().position(|g| g.kind == System::Beam).unwrap();
        let (out, from) = (s.guns[k].base * Vec3::NEG_Z, s.guns[k].pivot);
        let there = s.global(from) + s.flight.attitude * out * 20.;
        let o = s.other.as_mut().unwrap();
        o.flight.pos = there;
        o.flight.omega = Vec3::Y * 0.15;
        s.take_gun(k);
        let cells = |v: &nominal::Volume| v.counts.iter().sum::<u32>();
        let (ship, rock) = (cells(&s.hull), left(&s, ROCK));
        for t in 0..(660. / speed) as usize {
            let v = s.other.as_ref().unwrap().flight.velocity;
            s.flight.velocity = v + s.flight.attitude * out * speed;
            let way = if (t + 20) / 40 % 2 == 0 { 0.06 } else { -0.06 };
            s.step(Input {
                trigger: true,
                turn: [way, 0.],
                ..Default::default()
            });
            assert_eq!(cells(&s.hull), ship, "{speed} m/s, tick {t}: {}", s.message);
        }
        assert!(left(&s, ROCK) < rock - 1., "it still cuts the rock");
    }
}
