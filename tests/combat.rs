//! Boarding, wounds, fire, wrecks and the crews that fight back. These check how
//! things work, not how strong they are.
use glam::{IVec3, Quat, Vec3};
use nominal::{
    arms::{Charge, Rounds},
    body::{Around, Frame, Health, Part, Posture, FOE, PARTS, STAND},
    fire::STARVE,
    flight::Input,
    foe::Duty,
    gunnery::Shot,
    items::Offer,
    modules::{catalog, System},
    parts::{Design, HULLS},
    ship::{Device, Role},
    sim::{Mode, Sim, Tool},
    torpedo::{open, Torpedo, COVER},
};
mod common;
use common::supplied;
fn design(name: &str) -> Design {
    let text = HULLS.iter().find(|p| p.0 == name).unwrap().1;
    Design::from_text(text).unwrap()
}
fn hunt(two: bool) -> Sim {
    supplied(Sim::hunt(&design("GUNSHIP"), 7, 0, two))
}
/// The same with a hostile crew that keeps its peace.
fn calm() -> Sim {
    let mut s = hunt(false);
    s.truce = 1e9;
    s
}
fn step(s: &mut Sim, n: usize) {
    for _ in 0..n {
        s.step(Input::default());
    }
}
fn until(s: &mut Sim, i: Input, seconds: usize, done: impl Fn(&Sim) -> bool) -> bool {
    (0..seconds * 60).any(|_| {
        s.step(i);
        done(s)
    })
}
const PULL: Input = Input {
    axes: Vec3::ZERO,
    roll: 0.,
    turn: [0.; 2],
    brake: true,
    fast: false,
    look: false,
    trigger: true,
};
fn face(s: &mut Sim, at: Vec3) {
    s.head = nominal::camera::level((at - s.pos).normalize());
}
fn part(s: &Sim, p: Part) -> f32 {
    s.crew.health.part(p)
}
/// Stand somewhere in the deck with nothing in the way.
fn on_deck(s: &mut Sim) {
    s.mode = Mode::Suit;
    s.pos = s.ship.pods[0].mount.spawn.unwrap();
    s.velocity = Vec3::ZERO;
    step(s, 30);
}
/// Everybody over there stays where they are but one, who is put at `at`.
fn alone(s: &mut Sim, at: Vec3) {
    for f in &mut s.foes[1..] {
        f.person.crew.lost = true;
    }
    let p = &mut s.foes[0].person;
    p.mode = Mode::Suit;
    p.pos = at;
}
#[test]
fn shots_hurt_whatever_they_hit() {
    for p in PARTS {
        let mut s = calm();
        on_deck(&mut s);
        let f = Frame::new(s.pos, s.head, s.crew.posture);
        let (_, a, b, _) = f.bones()[p as usize];
        let at = (a + b) * 0.5;
        // From the front, where no other part is in the way.
        let way = f.trunk * Vec3::Z;
        let from = s.global(at - way * 9.);
        let speed = s.flight.attitude * way * 200.;
        s.ordnance.shots.push(Shot {
            harm: Some(0.2),
            radius: 0.2,
            gunner: FOE,
            ..Shot::shell(from, speed, 1)
        });
        step(&mut s, 2);
        assert!(part(&s, p) < 0.95, "{} {:?}", p.name(), s.crew.health.parts);
        let most = PARTS.iter().filter(|q| part(&s, **q) < 0.95).count();
        assert_eq!(most, 1, "only the {}", p.name());
        assert!(s.crew.health.bleed > 0.);
    }
}
/// Hits in one place that it takes to kill somebody.
fn hits_to_kill(suited: bool, p: Part, slug: bool, harm: Option<f32>) -> usize {
    let mut s = calm();
    on_deck(&mut s);
    s.crew.suited = suited;
    for n in 1..60 {
        let f = Frame::new(s.pos, s.head, s.crew.posture);
        let (_, a, b, _) = f.bones()[p as usize];
        let way = f.trunk * Vec3::Z;
        let from = s.global((a + b) * 0.5 - way * 9.);
        let speed = s.flight.attitude * way * 200.;
        s.ordnance.shots.push(Shot {
            harm,
            slug,
            radius: 0.2,
            gunner: FOE,
            ..Shot::shell(from, speed, 1)
        });
        step(&mut s, 2);
        if s.crew.lost {
            return n;
        }
        assert!(part(&s, p) < 1., "missed");
    }
    panic!("they do not die")
}
/// A suit helps against what people carry, and not at all against what ships do.
#[test]
fn suits_help_against_small_arms() {
    for p in [Part::Head, Part::Torso] {
        let hits = |suited, harm| hits_to_kill(suited, p, false, harm);
        assert!(hits(true, Some(0.2)) > hits(false, Some(0.2)), "{}", p.name());
        assert_eq!(hits(false, None), hits(true, None), "cannon fire");
    }
}
#[test]
fn head_and_torso_kill_and_limbs_cripple() {
    for p in PARTS {
        let mut h = Health::default();
        while h.part(p) > 0. {
            h.hit(p, 0.05, false, "A TEST");
        }
        let vital = matches!(p, Part::Head | Part::Torso);
        assert_eq!(h.dead(), vital, "{}", p.name());
        assert_eq!(h.cause == "A TEST", vital);
        let fit = Health::default();
        match p {
            Part::LeftArm | Part::RightArm => {
                assert_eq!(h.hands(), 1);
                assert!(h.pace(false) < fit.pace(false) && h.tremor() > fit.tremor());
            }
            Part::LeftLeg | Part::RightLeg => {
                assert_eq!(h.feet(), 1);
                assert!(h.pace(true) < fit.pace(true));
            }
            _ => {}
        }
    }
}
#[test]
fn no_hands_no_tools() {
    let mut s = calm();
    on_deck(&mut s);
    s.belt[0] = Some(Tool::Pistol);
    s.tool = Tool::Pistol;
    s.arms.pistol = Rounds { clip: 5, spare: 0 };
    s.crew.health.parts[Part::LeftArm as usize] = 0.;
    s.crew.health.parts[Part::RightArm as usize] = 0.;
    until(&mut s, PULL, 1, |_| false);
    assert_eq!(s.arms.pistol.clip, 5);
    s.crew.health.treat();
    until(&mut s, PULL, 1, |_| false);
    assert!(s.arms.pistol.clip < 5);
}
/// Oxygen alone is not enough outside, and a suit is.
#[test]
fn open_space_needs_a_suit() {
    let out = |suited: bool, mask: f32| {
        let mut s = calm();
        s.crew.suited = suited;
        s.crew.mask = mask;
        s.pos = s.flight.pivot + Vec3::Y * 200.;
        until(&mut s, Input::default(), 120, |s| s.crew.lost);
        (s.crew.lost, s.crew.health.whole(), s.crew.health.cause)
    };
    assert_eq!(out(true, 0.), (false, true, ""));
    let (lost, _, cause) = out(false, 1e6);
    assert!(lost && cause.contains("SPACE"), "{cause}");
}
/// In thin air a mask is all it takes.
#[test]
fn a_mask_is_enough_for_thin_air() {
    let hold = |mask: f32| {
        let mut s = calm();
        on_deck(&mut s);
        s.crew.mask = mask;
        for _ in 0..60 * 90 {
            let air = &mut s.cabin.as_mut().unwrap().air;
            for k in 0..air.volumes.len() {
                let extra = air.pressure(k) - 0.06;
                air.add(k, -extra);
            }
            s.step(Input::default());
            if s.crew.lost {
                break;
            }
        }
        s.crew.lost
    };
    assert!(hold(0.));
    assert!(!hold(1e6));
}
fn calm_air() -> Around {
    Around {
        pressure: 0.2,
        heat: 20.,
        flames: 0.,
        load: 0.,
    }
}
#[test]
fn a_hard_turn_blacks_out_and_then_kills() {
    let mut h = Health::default();
    let hard = Around {
        load: STAND * 3.,
        ..calm_air()
    };
    let mut grew = 0.;
    while !h.out() {
        h.suffer(hard, true);
        assert!(h.strain > grew, "it comes on slowly");
        grew = h.strain;
    }
    assert!(!h.dead(), "out before dead");
    let mut same = h.clone();
    while !h.dead() {
        h.suffer(hard, true);
    }
    assert!(h.cause.contains("G FORCES"));
    while same.out() {
        same.suffer(calm_air(), true);
    }
    assert!(same.whole());
}
#[test]
fn a_spinning_ship_knocks_out_its_pilot() {
    let mut s = calm();
    s.mode = Mode::Console(Role::Bridge);
    s.pos = s.ship.pods[0].mount.seat;
    s.flight.free = true;
    s.flight.omega = s.flight.attitude * Vec3::X * 6.;
    let out = |s: &Sim| s.crew.health.out();
    assert!(until(&mut s, Input::default(), 60, out));
    assert!(s.senseless());
}
#[test]
fn heat_burns_and_a_suit_helps() {
    let hurt = |a: Around, suited| {
        let mut h = Health::default();
        for _ in 0..120 {
            h.suffer(a, suited);
        }
        1. - h.part(Part::Torso)
    };
    let hot = Around {
        heat: 300.,
        ..calm_air()
    };
    let lit = Around {
        flames: 1.,
        ..calm_air()
    };
    for a in [hot, lit] {
        assert!(hurt(a, false) > hurt(a, true) && hurt(a, true) > 0.);
    }
    assert_eq!(hurt(calm_air(), false), 0.);
    let thin = Around {
        pressure: 0.,
        ..hot
    };
    assert_eq!(hurt(thin, true), 0., "nothing hot to touch");
}
#[test]
fn medkits_and_ammo_are_used_up() {
    let mut s = calm();
    on_deck(&mut s);
    s.head = nominal::camera::level(Vec3::new(0.3, 0.9, 0.1).normalize());
    s.belt[0] = Some(Tool::Pistol);
    s.arms.pistol = Rounds::default();
    s.crew.health.hit(Part::LeftArm, 0.8, true, "");
    let uses = [
        ("MEDKIT", Offer::Heal),
        ("ROUNDS", Offer::Rearm),
        ("OXYGEN_PACK", Offer::Breathe),
    ];
    for (id, what) in uses {
        let i = s.items.iter().position(|i| i.spec().id == id).unwrap();
        s.items[i].slot = None;
        s.carry = Some(i);
        let n = s.items.len();
        assert_eq!(s.offer(), Some(what), "{id}");
        s.click();
        assert_eq!(s.items.len(), n - 1, "{id}");
    }
    assert!(s.crew.health.works(Part::LeftArm) && s.crew.health.bleed == 0.);
    assert!(s.arms.pistol.spare > 0 && s.crew.mask > 0.);
}
/// A fire on the deck, next to whoever is there.
fn alight(s: &mut Sim) -> Vec3 {
    on_deck(s);
    let hit = s.hull.pick(s.pos, Vec3::NEG_Y).unwrap();
    let at = hit + Vec3::Y * 3.;
    assert!(s.ignite(at, Vec3::NEG_Y));
    at
}
#[test]
fn fire_eats_the_air_and_spreads() {
    let mut s = calm();
    // Nothing makes new air.
    for p in &mut s.ship.pods {
        p.terminal &= p.system != System::LifeSupport;
    }
    alight(&mut s);
    s.crew.suited = true;
    let air = |s: &Sim| s.cabin.as_ref().unwrap().air.pressure(0);
    let (old, warm) = (air(&s), s.ship.pods[0].temp);
    assert!(until(&mut s, Input::default(), 120, |s| s.fires.len() > 1));
    assert!(air(&s) < old && s.ship.pods[0].temp > warm);
    assert!(!s.crew.health.whole(), "it burns");
}
#[test]
fn fire_needs_air() {
    let mut s = calm();
    alight(&mut s);
    let done = (0..60 * 20).any(|_| {
        let air = &mut s.cabin.as_mut().unwrap().air;
        for k in 0..air.volumes.len() {
            let extra = air.pressure(k) - STARVE * 0.5;
            air.add(k, -extra);
        }
        s.step(Input::default());
        s.fires.is_empty()
    });
    assert!(done);
    let at = s.pos;
    assert!(!s.ignite(at, Vec3::Y), "nor does it start");
}
#[test]
fn an_extinguisher_puts_it_out() {
    let mut s = calm();
    let at = alight(&mut s);
    s.belt[0] = Some(Tool::Extinguisher);
    s.tool = Tool::Extinguisher;
    s.arms.bottle = nominal::tune::SPRAY_TIME.get();
    // From a few steps away, looking down at it.
    s.pos += Vec3::Z * 12.;
    let seen = |s: &mut Sim| {
        face(s, at);
        s.step(PULL);
        s.fires.is_empty()
    };
    assert!((0..60 * 8).any(|_| seen(&mut s)), "{}", s.fires.len());
    assert!(s.arms.bottle < nominal::tune::SPRAY_TIME.get());
}
/// A fire under a bunk goes out from the middle of the room, though the bunk is in the
/// way and nobody looks straight at it. One behind a thick wall does not.
#[test]
fn an_extinguisher_reaches_around_things() {
    let out = |thick: i32| {
        let mut s = calm();
        let at = alight(&mut s);
        // Slabs to every side of the fire but down.
        let c = at.floor().as_ivec3();
        for x in -16..=16 {
            for z in -16..=16 {
                for y in -2..=16 {
                    let far = IVec3::new(x, y, z).abs().max_element();
                    let p = c + IVec3::new(x, y, z);
                    if (4..4 + thick).contains(&far) && s.hull.get(p) == 0 {
                        s.hull.set(p, 3);
                    }
                }
            }
        }
        s.pos = at + Vec3::new(0., 24., 24.);
        s.belt[0] = Some(Tool::Extinguisher);
        s.tool = Tool::Extinguisher;
        s.arms.bottle = nominal::tune::SPRAY_TIME.get();
        let place = s.pos;
        (0..60 * 5).any(|_| {
            // Half a cone off to the side.
            face(&mut s, at);
            s.head *= Quat::from_rotation_y(nominal::tune::SPRAY_WIDTH.get() * 0.5);
            s.pos = place;
            s.velocity = Vec3::ZERO;
            s.step(PULL);
            s.fires.iter().all(|f| f.pos.distance(at) > 2.)
        })
    };
    assert!(out(0), "in the open");
    assert!(out(1), "behind something thin");
    let most = nominal::tune::SPRAY_THROUGH.count() as i32;
    assert!(!out(most + 2), "behind something thick");
}
/// Whoever is behind a wall that a slug goes through has the splinters to fear.
#[test]
fn a_slug_throws_splinters_inside() {
    let mut s = calm();
    on_deck(&mut s);
    let up = s.hull.pick(s.pos, Vec3::Y).unwrap();
    let side = Vec3::X * 14.;
    let from = s.global(up + side + Vec3::Y * 90.);
    let way = s.flight.attitude * Vec3::NEG_Y;
    s.ordnance.shots.push(Shot {
        slug: true,
        punch: 60.,
        radius: 2.6,
        ..Shot::shell(from, way * 300., 1)
    });
    let mut most = 0;
    for _ in 0..30 {
        s.step(Input::default());
        most = most.max(s.ordnance.frags.iter().filter(|f| f.splinter).count());
    }
    assert!(most > 0);
}
#[test]
fn a_charge_opens_a_wall() {
    let mut s = calm();
    s.crew.suited = true;
    // Down through the roof of a room with nothing on top.
    let bare = |c: &Vec3| {
        let up = |k: f32| s.hull.pick(*c + Vec3::Y * k, Vec3::NEG_Y);
        s.ship.tile_pod(*c + Vec3::Y * 64.).is_none() && up(90.).is_some_and(|p| p.y < c.y + 34.)
    };
    let rooms = s.ship.pods.iter().filter(|p| p.bounds.is_none());
    let tile = rooms.map(|p| p.center + 0.5).find(bare).unwrap();
    let roof = s.hull.pick(tile + Vec3::Y * 100., Vec3::NEG_Y).unwrap();
    s.pos = tile + Vec3::Y * 200.;
    assert!(s.hull.pick(roof + Vec3::Y * 3., Vec3::NEG_Y).unwrap().y > tile.y + 20.);
    s.charges.push(Charge {
        slot: s.slot,
        at: roof + Vec3::Y,
        dir: Vec3::NEG_Y,
        left: 0.05,
    });
    step(&mut s, 60);
    assert!(s.charges.is_empty());
    let through = s.hull.pick(roof + Vec3::Y * 3., Vec3::NEG_Y);
    assert!(through.is_none_or(|p| p.y < tile.y), "{through:?}");
}
/// Tear at a module until it goes, and count what is left of it.
#[test]
fn enough_damage_destroys_a_module_for_good() {
    let mut s = calm();
    let k = (0..s.ship.pods.len())
        .find(|i| s.ship.pods[*i].spec.name == "REACTOR ROOM")
        .unwrap();
    let unit = s.ship.pods.iter().position(|p| p.host == Some(k)).unwrap();
    let c = s.ship.pods[k].center + 0.5;
    let holes = |n: usize| {
        let r = |k: f32| (n as f32 * k).fract() - 0.5;
        c + Vec3::new(0., r(0.618) * 56., r(0.7548) * 56.)
    };
    // A laser takes it apart without breaking it up.
    for n in 0..40 {
        let p = holes(n);
        s.hull.cut(p - Vec3::X * 40., p + Vec3::X * 40., 4.);
    }
    s.fracture_now();
    assert!(!s.ship.pods[k].wrecked && s.ship.pods[k].scars == 0.);
    s = calm();
    let loose = s.debris.bodies.len();
    for n in 0..400 {
        let p = holes(n);
        s.gouge(p - Vec3::X * 40., p + Vec3::X * 40., 4.);
        s.fracture_now();
        if s.ship.pods[k].wrecked {
            break;
        }
    }
    assert!(s.ship.pods[k].wrecked, "it takes some hits");
    assert!(s.debris.bodies.len() > loose + 1, "it comes apart");
    assert!(!s.ship.pods[unit].running(), "with what stood in it");
    let at = (0..512).map(|n| {
        let d = glam::IVec3::new(n % 8, n / 8 % 8, n / 64) * 8;
        nominal::index((c - 32.).floor().as_ivec3() + d)
    });
    assert!(
        at.into_iter().all(|i| s.blueprint[i] == 0),
        "no plan is left"
    );
}
#[test]
fn a_beaten_crew_leaves_a_wreck() {
    let mut s = calm();
    step(&mut s, 5);
    let bank = s.job.as_ref().unwrap().bank;
    assert!(s.fighting() && s.enemies() == s.foes.len() && s.enemies() > 0);
    // Stunned is not beaten.
    for f in &mut s.foes {
        f.person.crew.health.dark = true;
        f.person.crew.health.daze = 1.1;
    }
    step(&mut s, 5);
    assert!(s.fighting());
    assert!(!until(&mut s, Input::default(), 10, |s| !s.fighting()));
    for f in &mut s.foes {
        f.person.crew.lost = true;
    }
    assert!(until(&mut s, Input::default(), 10, |s| !s.fighting()));
    assert!(s.other.as_ref().unwrap().derelict);
    assert!(s.job.as_ref().unwrap().bank > bank);
}
/// Every room can be reached from every other through the hatches.
#[test]
fn enemies_know_the_way() {
    let mut s = calm();
    s.visit(|s| {
        let rooms: Vec<Vec3> = s.foes.iter().map(|f| f.person.pos).collect();
        // Their doors are locked to anybody else.
        let own = std::mem::replace(&mut s.id, FOE);
        for a in &rooms {
            for b in &rooms {
                assert!(!s.route(*a, *b).is_empty(), "{a} to {b}");
            }
        }
        s.id = own;
    });
}
/// With nothing to do they drift from room to room, rather than hang in one place.
#[test]
fn idle_enemies_wander() {
    let mut s = calm();
    let marine = |s: &Sim| {
        let all = s.foes.iter();
        let mut all = all.filter(|f| f.mind.duty == Duty::Marine && !f.person.crew.lost);
        all.next().expect("a marine").person.pos
    };
    let mut rooms = std::collections::BTreeSet::new();
    for _ in 0..90 {
        step(&mut s, 60);
        let at = marine(&s);
        rooms.extend(s.visit(|s| s.ship.tile_pod(at)).unwrap());
    }
    assert!(rooms.len() > 2, "only in {rooms:?}");
}
/// The beam goes through people as well as through the walls around them.
#[test]
fn the_beam_cutter_kills_them() {
    for inside in [true, false] {
        let mut s = supplied(Sim::hunt(&design("SALVAGE TUG"), 7, 0, false));
        s.truce = 1e9;
        let k = s.guns.iter().position(|g| g.kind == System::Beam).unwrap();
        // The pilot, or one of them out in the open beyond the hull.
        let at = s.foes[0].person.pos;
        let out = Vec3::Y * if inside { 0. } else { 60. };
        alone(&mut s, at + out);
        s.foes[0].person.crew.suited = true;
        let way = s.flight.attitude * s.guns[k].base * Vec3::NEG_Z;
        let there = s.global(s.guns[k].pivot) + way * 23.;
        let here = s.visit(|s| s.global(at + out)).unwrap();
        s.other.as_mut().unwrap().flight.pos += there - here;
        s.take_gun(k);
        let i = Input {
            trigger: true,
            ..Default::default()
        };
        let dead = |s: &Sim| s.foes[0].person.crew.lost;
        assert!(until(&mut s, i, 5, dead), "inside {inside}: {}", s.message);
        assert_eq!(s.foes[0].person.crew.health.cause, "THE BEAM CUTTER");
        assert!(!s.crew.lost);
    }
}
#[test]
fn enemies_find_and_shoot_boarders() {
    let mut s = hunt(false);
    s.truce = 0.;
    s.crew.suited = true;
    s.board();
    let post = s.foes[0].person.pos;
    let far = s.foes[1..]
        .iter()
        .map(|f| f.person.pos)
        .max_by(|a, b| a.distance(post).total_cmp(&b.distance(post)))
        .unwrap();
    s.pos = far;
    // Only the one at the other end of the ship is left.
    alone(&mut s, post);
    s.foes[0].mind = Default::default();
    let hurt = |s: &Sim| !s.crew.health.whole();
    assert!(
        until(&mut s, Input::default(), 90, hurt),
        "{}",
        s.foes[0].person.pos
    );
}
#[test]
fn a_pistol_kills_them() {
    let mut s = calm();
    s.crew.suited = true;
    s.board();
    s.pos = s.ship.pods[0].mount.spawn.unwrap();
    let at = s.pos + Vec3::NEG_Z * 40.;
    alone(&mut s, at);
    s.belt[0] = Some(Tool::Pistol);
    s.tool = Tool::Pistol;
    s.arms.pistol = Rounds {
        clip: 12,
        spare: 48,
    };
    let dead = (0..60 * 20).any(|_| {
        let p = s.foes[0].person.pos;
        face(&mut s, p + Vec3::NEG_Y * 6.);
        s.step(PULL);
        s.foes[0].person.crew.lost
    });
    assert!(dead);
    assert_eq!(s.foes[0].person.crew.health.cause, "GUNFIRE");
    assert!(until(&mut s, Input::default(), 10, |s| !s.fighting()));
}
#[test]
fn their_engineer_puts_out_fires() {
    let mut s = calm();
    step(&mut s, 5);
    let lit = s.visit(|s| {
        let c = s.ship.pods[0].mount.spawn.unwrap();
        let hit = s.hull.pick(c, Vec3::NEG_Y).unwrap();
        s.ignite(hit + Vec3::Y * 3., Vec3::NEG_Y)
    });
    assert_eq!(lit, Some(true));
    let out = |s: &Sim| s.other.as_ref().unwrap().fires.is_empty();
    assert!(until(&mut s, Input::default(), 120, out));
}
#[test]
fn a_hostile_ship_closes_in_and_opens_fire() {
    let mut s = hunt(false);
    let gap = |s: &Sim| s.other.as_ref().unwrap().flight.pos.distance(s.flight.pos);
    let far = gap(&s);
    let fire = |s: &Sim| {
        let shot = s.ordnance.shots.iter().any(|x| x.owner == 1);
        shot || s.ordnance.torpedoes.iter().any(|t| t.owner == 1)
    };
    assert!(until(&mut s, Input::default(), 60, fire));
    until(&mut s, Input::default(), 10, |_| false);
    assert!(gap(&s) < far);
}
#[test]
fn a_lost_ship_is_towed_home() {
    let mut s = calm();
    for p in &mut s.ship.pods {
        p.wrecked |= p.spec.role == Role::Bridge;
    }
    assert!(until(&mut s, Input::default(), 30, |s| s.at_station()));
    assert!(s.enemies() == 0 && !s.fighting());
    assert!(!s.crew.lost);
    step(&mut s, 60);
    let o = s.other.as_ref().unwrap();
    let own = if s.mine { &s.ship } else { &o.ship };
    assert!(own.pods.iter().all(|p| !p.wrecked), "a new one");
}
/// Both computers have to see the same fight.
#[test]
fn a_fight_is_the_same_on_both_computers() {
    let run = || {
        let mut s = hunt(true);
        s.truce = 0.;
        (0..60 * 40)
            .map(|k| {
                let turn = if k % 90 < 45 { 0.01 } else { -0.01 };
                let i = Input {
                    turn: [turn, 0.],
                    trigger: k % 50 < 25,
                    ..Default::default()
                };
                s.step(i);
                if k % 60 == 0 {
                    s.digest()
                } else {
                    0
                }
            })
            .collect::<Vec<_>>()
    };
    let other = std::thread::spawn(run);
    assert_eq!(run(), other.join().unwrap());
}
/// Bodies do not hang into the floor.
#[test]
fn bodies_fit_where_they_are() {
    let mut s = calm();
    on_deck(&mut s);
    let f = Frame::new(s.pos, s.head, s.crew.posture);
    assert!(!s.hull.solid_at(f.hips(), 2.));
    let straight = Frame::new(s.pos, s.head, Posture::default());
    assert!(straight.hips().y < s.pos.y);
    assert!(catalog().items.iter().any(|i| i.charge));
}

/// The hard contract: she comes in and shoots like the others, and her turrets look
/// every way, so that no single one of them leaves a gap.
#[test]
fn the_heavy_raider_guards_every_side() {
    let mut s = supplied(Sim::hunt_heavy(&design("GUNSHIP"), 7, false));
    step(&mut s, 5);
    assert!(s.fighting() && s.enemies() == s.foes.len());
    s.visit(|s| {
        let turrets: Vec<_> = s
            .ship
            .pods
            .iter()
            .filter(|p| p.system == System::PointDefense)
            .collect();
        for p in &turrets {
            assert!(s.ship.live_at(Device::PointDefense, p.spec.id));
        }
        for k in 0..27 {
            let way = glam::IVec3::new(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1);
            if way == glam::IVec3::ZERO {
                continue;
            }
            let d = way.as_vec3().normalize();
            let sees = turrets.iter().filter(|p| {
                let far = nominal::tune::GUARD_RANGE.get() * 20.;
                p.normal.as_vec3().dot(d) > COVER && open(&s.hull, p.muzzle(), d) >= far
            });
            assert!(sees.count() > 1, "{way}");
        }
    });
    let shot = |s: &Sim| s.ordnance.shots.iter().any(|x| x.owner == 1);
    assert!(until(&mut s, Input::default(), 90, shot), "{}", s.message);
}
/// Turrets on one ship split up over what comes in, and are quicker together than one
/// of them alone.
#[test]
fn turrets_work_together() {
    let first = |alone: bool| {
        let mut s = supplied(Sim::hunt_heavy(&design("GUNSHIP"), 7, false));
        s.truce = 1e9;
        s.flight.pos = Vec3::Z * 3000.;
        step(&mut s, 60);
        if alone {
            s.visit(|s| {
                let all = s.ship.pods.iter_mut();
                let up = all.filter(|p| p.system == System::PointDefense);
                let mut up: Vec<_> = up.collect();
                let keep = up.iter().position(|p| p.normal.y > 0).unwrap();
                for (k, p) in up.iter_mut().enumerate() {
                    p.rounds *= (k == keep) as u8 as f32;
                }
            });
        }
        let o = s.other.as_ref().unwrap();
        let up = o.flight.attitude * Vec3::Y;
        let (at, turn) = (o.flight.pos, Quat::from_rotation_arc(Vec3::NEG_Z, -up));
        for k in 0..2 {
            s.ordnance.torpedoes.push(Torpedo {
                id: 9000 + k,
                pos: at + up * 120. + o.flight.attitude * Vec3::X * (k as f32 * 4. - 2.),
                velocity: -up * 14.,
                rotation: turn,
                aim: turn,
                age: 1.,
                guided: false,
                operator: 0,
                owner: 0,
                base: Vec3::ZERO,
                shell: false,
            });
        }
        let mut both = false;
        for k in 0..600 {
            step(&mut s, 1);
            let pods = &s.other.as_ref().unwrap().ship.pods;
            let on = |id| pods.iter().any(|p| p.mark.is_some_and(|m| m.0 == id));
            both |= on(9000) && on(9001);
            if s.ordnance.shots.iter().any(|x| x.owner == 1) {
                return (k, both);
            }
        }
        panic!("nobody fired");
    };
    let (many, both) = first(false);
    assert!(both);
    assert!(many < first(true).0);
}
/// Stations of this kind that they are working.
fn posted(s: &Sim, role: Role) -> Vec<usize> {
    let all = s
        .foes
        .iter()
        .filter(|f| f.person.mode == Mode::Console(role));
    all.map(|f| f.person.station).collect()
}
#[test]
fn every_gunner_has_a_station_and_a_gun_of_their_own() {
    let mut s = supplied(Sim::hunt_heavy(&design("GUNSHIP"), 7, false));
    s.truce = 1e9;
    step(&mut s, 60 * 8);
    let mut at = posted(&s, Role::Weapons);
    let n = at.len();
    assert!(n > 1);
    at.sort();
    at.dedup();
    assert_eq!(at.len(), n);
    // And a gun, once there is something to shoot at.
    s.truce = 0.;
    step(&mut s, 60 * 3);
    let all = s.foes.iter().map(|f| &f.person);
    let all = all.filter(|p| p.mode == Mode::Console(Role::Weapons));
    let mut guns: Vec<usize> = all.map(|p| p.camera).collect();
    let n = guns.len();
    assert!(n > 1);
    guns.sort();
    guns.dedup();
    assert_eq!(guns.len(), n);
}
#[test]
fn somebody_takes_over_from_a_dead_pilot() {
    let mut s = calm();
    step(&mut s, 60 * 5);
    let i = s
        .foes
        .iter()
        .position(|f| f.person.mode == Mode::Console(Role::Bridge));
    s.foes[i.expect("a pilot")].person.crew.lost = true;
    let able = |s: &Sim| {
        let mut all = s.foes.iter().filter(|f| f.able());
        all.any(|f| f.person.mode == Mode::Console(Role::Bridge))
    };
    assert!(!able(&s));
    assert!(until(&mut s, Input::default(), 60, able));
}
#[test]
fn they_keep_their_stations_without_air() {
    let mut s = calm();
    step(&mut s, 60 * 5);
    for _ in 0..60 * 40 {
        let air = &mut s.other.as_mut().unwrap().cabin.as_mut().unwrap().air;
        for k in 0..air.volumes.len() {
            let all = air.pressure(k);
            air.add(k, -all);
        }
        s.step(Input::default());
    }
    assert!(!posted(&s, Role::Bridge).is_empty() && !posted(&s, Role::Weapons).is_empty());
    assert!(s.foes.iter().all(|f| f.able()));
}
#[test]
fn they_set_a_tripped_breaker_again() {
    let mut s = calm();
    s.other.as_mut().unwrap().ship.tripped = true;
    let on = |s: &Sim| !s.other.as_ref().unwrap().ship.tripped;
    assert!(until(&mut s, Input::default(), 60, on));
}
/// A ship that can neither fly nor shoot gives up, however many are left aboard.
#[test]
fn a_crippled_ship_surrenders() {
    let mut s = calm();
    let ship = |s: &mut Sim, hit: &dyn Fn(&nominal::ship::Pod) -> bool| {
        for p in &mut s.other.as_mut().unwrap().ship.pods {
            if hit(p) {
                p.wrecked = true;
                p.terminal = false;
            }
        }
    };
    let won = |s: &Sim| !s.fighting();
    ship(&mut s, &|p| p.spec.role == Role::Engine);
    assert!(
        !until(&mut s, Input::default(), 5, won),
        "it still has guns"
    );
    ship(&mut s, &|p| p.system.weapon());
    let before = s.job.as_ref().unwrap().bank;
    assert!(until(&mut s, Input::default(), 6, won));
    assert!(s.job.as_ref().unwrap().bank > before);
}
