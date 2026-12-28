//! Getting a load to the scrap buyer: things that are thrown in, and the cart.
use glam::Vec3;
use nominal::{
    cart::{Cart, CART},
    coop::{Action, Frame},
    flight::Input,
    parts::{Design, HULLS},
    press::cube,
    salvage::Worth,
    sim::{Mode, Sim, Tool},
};
fn port(two: bool) -> Sim {
    let p = HULLS.iter().find(|p| p.0 == "SALVAGE TUG").unwrap();
    let mut s = Sim::station(&Design::from_text(p.1).unwrap(), 5, two);
    s.each_player(|s| s.crew.suited = true);
    s
}
fn step(s: &mut Sim, seconds: f32) {
    for _ in 0..(seconds * 60.) as u32 {
        s.step(Input::default());
    }
}
fn scrap() -> Worth {
    Worth {
        tonnes: 1.,
        ..Default::default()
    }
}
/// Middle of the open bay of whatever ship is in front, and the way out of it.
fn bay(s: &Sim) -> (Vec3, Vec3) {
    let p = s.ship.pods.iter().find(|p| p.hold.is_some()).unwrap();
    let (lo, hi) = p.hold.unwrap();
    ((lo + hi + 1).as_vec3() * 0.5, p.mount.facing * Vec3::NEG_Z)
}
fn stacked(s: &Sim) -> usize {
    s.piles.iter().map(|p| p.count().0).sum()
}
fn fill(s: &mut Sim, n: usize) {
    for _ in 0..n {
        let (k, i) = (0..s.piles.len())
            .filter(|k| !s.piles[*k].outlet())
            .find_map(|k| {
                let p = &s.piles[k];
                let mut all = 0..p.cubes.len();
                Some((k, all.find(|i| p.next(*i) == Some(*i))?))
            })
            .expect("room");
        s.place_item(k, i, cube(scrap(), Vec3::ZERO).unwrap());
    }
}
fn piece(s: &Sim) -> usize {
    s.debris
        .bodies
        .iter()
        .position(|b| b.owner == CART)
        .expect("a cart")
}
/// Go aboard the crew's ship, or back onto the station.
fn aboard(s: &mut Sim, slot: usize) {
    if s.slot != slot {
        s.board();
    }
    assert_eq!(s.slot, slot);
}
/// Put the cart, still, in the middle of the bay in front, and somebody by it.
fn bring(s: &mut Sim) {
    let (at, out) = bay(s);
    let bay = s.ship.pods.iter().find(|p| p.hold.is_some()).unwrap();
    let turn = s.flight.attitude * bay.mount.facing;
    let (pos, v) = (s.global(at), s.flight.velocity);
    let i = piece(s);
    let b = &mut s.debris.bodies[i];
    (b.rest, b.pos, b.rotation) = (None, pos, turn);
    (b.velocity, b.spin) = (v, Vec3::ZERO);
    s.mode = Mode::Suit;
    s.tool = Tool::Hands;
    s.velocity = Vec3::ZERO;
    s.pos = at + out * 58.;
    s.head = nominal::camera::level(-out);
}
/// A cube let go of outside of the crew's ship, on its way into the buyer's bay.
#[test]
fn a_cube_thrown_into_the_buyers_bay_is_caught_and_sells() {
    for speed in [30., 90., 160.] {
        let mut s = port(false);
        let (at, out) = bay(&s);
        s.pos = at + out * 200. + Vec3::Y * 60.;
        let (from, to) = (s.global(at + out * 130.), s.global(at));
        let n = s.on_offer().0;
        s.visit(|s| {
            // It counts as the ship's own when it is thrown from there.
            let mut c = cube(scrap(), s.local(from)).unwrap();
            c.velocity = (s.local(to) - s.local(from)).normalize() * speed;
            s.items.push(c);
        });
        step(&mut s, 12.);
        aboard(&mut s, 1);
        assert_eq!(stacked(&s), 1, "{speed}");
        assert!(s.items.iter().all(|i| i.worth.is_none()));
        assert_eq!(s.on_offer().0, n + 1.);
    }
}
/// From outside, a wall of the station is a wall.
#[test]
fn a_cube_bounces_off_the_other_ship() {
    let mut s = port(false);
    let (at, out) = bay(&s);
    s.pos = at + out * 400.;
    let from = s.global(at - Vec3::Y * 200.);
    let to = s.global(at);
    s.visit(|s| {
        let mut c = cube(scrap(), s.local(from)).unwrap();
        c.velocity = (s.local(to) - s.local(from)).normalize() * 60.;
        s.items.push(c);
    });
    step(&mut s, 6.);
    aboard(&mut s, 1);
    let all = s.items.iter().filter(|i| i.worth.is_some());
    let all: Vec<_> = all.collect();
    assert_eq!(all.len(), 1);
    let (lo, _) = s.ship.pods.iter().find_map(|p| p.hold).unwrap();
    assert!(all[0].pos.y < lo.y as f32, "{} got in", all[0].pos);
}
#[test]
fn the_cart_takes_a_load_from_the_hangar_to_the_buyer() {
    let mut s = port(false);
    let bank = |s: &Sim| s.job.as_ref().unwrap().bank;
    s.board();
    fill(&mut s, 30);
    bring(&mut s);
    assert!(s.at_cart() && s.cart_job() == Some(true));
    s.act(Action::Spin);
    step(&mut s, 5.);
    let on = |s: &Sim| s.cart().unwrap().load.len();
    assert_eq!((on(&s), stacked(&s)), (Cart::room(), 30 - Cart::room()));
    // It still counts as aboard, and the yard waits for it.
    assert!((s.takings().0 - 30.).abs() < 0.01, "{:?}", s.takings());
    s.sell();
    assert_eq!(bank(&s), 0.);
    s.board();
    bring(&mut s);
    let (t, value) = s.on_offer();
    assert!((t - Cart::room() as f32).abs() < 0.01);
    s.sell();
    assert_eq!(on(&s), 0);
    assert!((bank(&s) - value).abs() < 0.1 && value > 0.);
    assert_eq!(s.on_offer().0, 0.);
}
#[test]
fn it_unloads_into_pens_again() {
    let mut s = port(false);
    fill(&mut s, 5);
    bring(&mut s);
    s.act(Action::Spin);
    step(&mut s, 2.);
    assert_eq!((s.cart().unwrap().load.len(), stacked(&s)), (5, 0));
    s.act(Action::Spin);
    step(&mut s, 2.);
    assert_eq!((s.cart().unwrap().load.len(), stacked(&s)), (0, 5));
}
/// Push it along by hand.
#[test]
fn one_person_can_push_it() {
    let mut s = port(false);
    bring(&mut s);
    s.act(Action::Primary);
    assert!(s.grab.is_some(), "{}", s.message);
    let from = s.debris.bodies[piece(&s)].pos;
    for _ in 0..60 * 3 {
        s.step(Input {
            axes: Vec3::Z,
            ..Default::default()
        });
    }
    assert!(s.grab.is_some());
    assert!(s.debris.bodies[piece(&s)].pos.distance(from) > 3.);
}
#[test]
fn there_is_a_new_one_after_a_refit() {
    let mut s = port(false);
    s.board();
    bring(&mut s);
    s.board();
    let hall = s.ship.pods[0].mount.spawn.unwrap();
    s.pos = hall;
    let p = HULLS.iter().find(|p| p.0 == "GUNSHIP").unwrap();
    s.refit(&Design::from_text(p.1).unwrap()).unwrap();
    assert_eq!(
        s.debris.bodies.iter().filter(|b| b.owner == CART).count(),
        1
    );
    assert_eq!(s.cart_bay(), Some(1));
}
#[test]
fn two_computers_agree_on_it() {
    let run = || {
        let mut s = port(true);
        fill(&mut s, 8);
        bring(&mut s);
        s.act(Action::Spin);
        for _ in 0..200 {
            s.step_both([&Frame::default(), &Frame::default()]);
        }
        s.digest()
    };
    assert_eq!(run(), run());
}
