//! The flight marks on the helm window.
use glam::{Quat, Vec2, Vec3};
use nominal::{
    ship::Role,
    sim::{Mode, Sim},
    station::RING,
    track::Target,
};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Where the nose is headed.
    Aim = 1,
    /// Where the ship is drifting, and the opposite.
    Along,
    Against,
    /// Around the lock, and pointing to it from the edge of the view.
    Lock,
    Edge,
    /// Around the way to the next place, and pointing to that.
    Exit,
    Turn,
}
/// A mark on the window: place with y down and 1 at the bottom, kind, and size
/// or angle.
pub type Mark = (Vec2, Kind, f32);
pub fn project(lens: f32, head: Quat, way: Vec3) -> Option<Vec2> {
    let v = head.inverse() * way;
    (v.z < -0.05).then(|| Vec2::new(v.x, -v.y) / (-v.z * lens))
}
/// Where part of the picture ends up in the view, and how much smaller. At the
/// helm the picture is on the large screen, and marks stay on the glass.
pub fn frame(s: &Sim) -> Option<(impl Fn(Vec2) -> Option<Vec2> + '_, f32)> {
    let screen = s.monitors().filter(|_| s.on_screens()).map(|m| m[0]);
    let (eye, turn) = s.eye();
    let half = screen.map_or(1., |m| m.size.y * 0.5);
    let middle = screen.map(|m| m.corner + m.across * (m.size.x * 0.5) + m.down * half);
    let scale = middle.map_or(1., |c| half / (c.distance(eye) * s.lens()));
    Some((
        move |p: Vec2| match (screen, middle) {
            (Some(m), Some(_)) => {
                let mid = Vec2::new(m.size.x * 0.5, half);
                project(s.lens(), turn, m.place(mid + p * half) - eye)
            }
            _ => Some(s.on_visor(p)),
        },
        scale,
    ))
}
/// Half the width of the picture that marks go on, short of its edges.
fn wide(s: &Sim) -> f32 {
    let screen = s.monitors().filter(|_| s.on_screens());
    screen.map_or(1.6, |m| (m[0].size.x / m[0].size.y - 0.15).min(1.6))
}
/// Where a point in ship axes shows up in the view, on the screens for somebody
/// at a desk with those, and how much smaller things are there.
pub fn spot(s: &Sim, p: Vec3) -> Option<(Vec2, f32)> {
    let (eye, turn, lens) = if s.on_screens() {
        s.sight()?
    } else {
        let (eye, turn) = s.eye();
        (eye, turn, s.lens())
    };
    let (place, scale) = frame(s)?;
    let at = project(lens, turn, p - eye)?;
    let inside = at.x.abs() < wide(s) && at.y.abs() < 0.95 || !s.on_screens();
    Some((place(at).filter(|_| inside)?, scale))
}
pub fn marks(s: &Sim) -> Vec<Mark> {
    let mut out = Vec::new();
    let outside = s.mode == Mode::Suit && s.bay().is_none();
    let helm = s.mode == Mode::Console(Role::Bridge);
    let gun = s.mode == Mode::Console(Role::Weapons);
    if !(helm || gun || outside) || s.guiding().is_some() || s.flying_free() {
        return out;
    }
    // From behind there is another view, but the screens show what they always do.
    let sight = match s.on_screens() {
        true => s.sight(),
        false => Some((s.eye().0, s.eye().1, s.lens())),
    };
    let (Some((eye, turn, lens)), Some((place, scale))) = (sight, frame(s)) else {
        return out;
    };
    // Inside the edges of the picture.
    let spot =
        |way: Vec3| project(lens, turn, way).filter(|p| p.x.abs() < wide(s) && p.y.abs() < 0.9);
    if helm {
        let f = &s.flight;
        if let Some(goal) = f.goal.filter(|_| !f.free && !s.follow) {
            let way = f.attitude.inverse() * goal * s.outlook() * Vec3::NEG_Z;
            if let Some(p) = spot(way).and_then(&place) {
                out.push((p, Kind::Aim, 0.));
            }
        }
        let v = s.slip();
        if v.length() > 0.15 {
            for (way, kind) in [(v, Kind::Along), (-v, Kind::Against)] {
                if let Some(p) = spot(way.normalize()).and_then(&place) {
                    out.push((p, kind, 0.));
                }
            }
        }
    }
    // An arrow at the edge shows which way to turn.
    let edge = |way: Vec3| {
        let v = turn.inverse() * way;
        let d = Vec2::new(v.x, -v.y).normalize_or(Vec2::Y);
        let reach = ((wide(s) - 0.1) / d.x.abs().max(1e-3)).min(0.74 / d.y.abs().max(1e-3));
        place(d * reach).map(|p| (p, d.y.atan2(d.x)))
    };
    let lock = s.locked().filter(|_| s.sensing());
    // Only a direction, so there is nothing of it out there. A wormhole can be seen anyway.
    if let Some(at) = s.exit().filter(|_| helm) {
        let (to, held) = (s.local(at) - eye, lock.as_ref().is_some_and(|b| b.target == Target::Gate));
        match spot(to.normalize_or_zero()).filter(|p| p.y.abs() < 0.82) {
            Some(p) if !s.leaves_through() => {
                let size = (RING / (to.length() * 0.05).max(0.1) / lens).clamp(0.07, 0.6);
                out.extend(place(p).map(|p| (p, Kind::Exit, size * scale)));
            }
            None if !held => out.extend(edge(to.normalize_or_zero()).map(|(p, a)| (p, Kind::Turn, a))),
            _ => {}
        }
    }
    if let Some(b) = lock {
        let way = (s.local(b.pos) - eye).normalize_or_zero();
        match spot(way).filter(|p| p.y.abs() < 0.82) {
            Some(p) => {
                let far = s.local(b.pos).distance(eye) * 0.05;
                let size = (b.size / far.max(0.1) / lens).clamp(0.035, 0.5);
                out.extend(place(p).map(|p| (p, Kind::Lock, size * scale)));
            }
            None => out.extend(edge(way).map(|(p, a)| (p, Kind::Edge, a))),
        }
    }
    out
}
