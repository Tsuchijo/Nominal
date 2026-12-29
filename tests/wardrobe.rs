//! Changing colors at the bunks, alone and with a friend.
use glam::{Quat, Vec3};
use nominal::{
    coop::{Action, Frame},
    flight::Input,
    parts::{Design, HULLS},
    sim::Sim,
    wardrobe::Look,
};
fn tug() -> Design {
    let p = HULLS.iter().find(|p| p.0 == "SALVAGE TUG").unwrap();
    Design::from_text(p.1).unwrap()
}
/// In front of a bunk, on either side of the deck.
fn at_bunk(s: &mut Sim, side: f32) {
    let pod = s.ship.pods.iter().find(|p| p.mount.beds[0].is_some());
    let o = pod.expect("bunks").center - Vec3::new(32., 0., 64.);
    s.pos = o + Vec3::new(if side < 0. { 5. } else { 59. }, 2., 126.);
    s.velocity = Vec3::ZERO;
    s.head = Quat::from_rotation_y(-side * std::f32::consts::FRAC_PI_2);
}
fn doing(a: Action) -> Frame {
    let mut f = Frame::default();
    f.actions.push(a);
    // As it is after the way to a friend.
    Frame::decode(&f.encode()).expect("a good frame")
}
#[test]
fn colors_change_at_either_bunk() {
    for side in [-1., 1.] {
        let mut s = Sim::from_design(&tug());
        at_bunk(&mut s, side);
        assert!(s.aimed_bunk(), "{side}");
        s.act(Action::Interact);
        let (eye, _) = s.outside().expect("a picture");
        assert!(eye.distance(s.pos) > 12.);
        let before = Look::default();
        s.act(Action::Draw(1));
        s.act(Action::Draw(3));
        s.act(Action::Draw(4));
        s.act(Action::Draw(5));
        let now = s.look.unwrap();
        assert!(now.fur != before.fur && now.hair != before.hair);
        assert!(now.eyes != before.eyes && now.suit != before.suit);
        // The same key gets tools anywhere else.
        assert_eq!(s.tool, nominal::sim::Tool::Hands);
        s.act(Action::Interact);
        assert!(s.outside().is_none());
        assert_eq!(s.look, Some(now));
    }
}
#[test]
fn walking_off_ends_it() {
    let mut s = Sim::from_design(&tug());
    at_bunk(&mut s, -1.);
    s.act(Action::Interact);
    s.step(Input::default());
    assert!(s.mirror.is_some());
    s.pos.z -= 12.;
    s.step(Input::default());
    assert!(s.mirror.is_none());
}
#[test]
fn nothing_happens_away_from_a_bunk() {
    let mut s = Sim::from_design(&tug());
    s.step(Input::default());
    assert!(!s.aimed_bunk());
    s.act(Action::Interact);
    assert!(s.mirror.is_none());
}
#[test]
fn a_friend_sees_it_too() {
    let mut host = Sim::station(&tug(), 7, true);
    let mut guest = Sim::station(&tug(), 7, true);
    let (a, b) = (Look::random(1), Look::random(2));
    let idle = Frame::default();
    let first = [doing(Action::Wear(a.bytes())), doing(Action::Wear(b.bytes()))];
    let mut frames = vec![first];
    frames.push([idle.clone(), idle.clone()]);
    frames.push([doing(Action::Interact), idle.clone()]);
    frames.push([doing(Action::Draw(5)), idle]);
    for (n, [x, y]) in frames.iter().enumerate() {
        for s in [&mut host, &mut guest] {
            if n == 2 {
                // From the station to their own ship.
                s.each_player(|s| s.board());
                at_bunk(s, -1.);
            }
            s.step_both([x, y]);
        }
        assert_eq!(host.digest(), guest.digest(), "{n}");
    }
    assert_eq!(guest.look.unwrap().fur, a.fur);
    assert_ne!(guest.look.unwrap().suit, a.suit);
    assert_eq!(guest.mate.as_ref().unwrap().look, Some(b));
    // Colors that do not exist are not let in.
    let mut f = Frame::default();
    f.actions.push(Action::Wear([0, 0, 0, 200]));
    assert!(Frame::decode(&f.encode()).is_none());
}
