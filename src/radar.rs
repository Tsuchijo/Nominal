//! Draws the navigator's radar and the flight marks on the helm window.
use crate::hud::Hud;
use glam::{Quat, Vec2, Vec3};
use nominal::{
    ship::Role,
    sim::{Mode, Sim},
    track::{Target, DISC, LIST, SCREEN},
};
/// Words in one plane of the radar picture, at a bit to the pixel. The second
/// plane is drawn in orange.
pub const PLANE: usize = SCREEN.0 * SCREEN.1 / 32;
struct Picture<'a>(&'a mut [u32]);
impl Picture<'_> {
    fn dot(&mut self, p: Vec2, hot: bool) {
        let (x, y) = (p.x.round() as i32, p.y.round() as i32);
        if (0..SCREEN.0 as i32).contains(&x) && (0..SCREEN.1 as i32).contains(&y) {
            let bit = y as usize * SCREEN.0 + x as usize;
            self.0[hot as usize * PLANE + bit / 32] |= 1 << (bit % 32);
        }
    }
    fn line(&mut self, a: Vec2, b: Vec2, hot: bool, gap: usize) {
        let n = (b - a).abs().max_element().ceil().max(1.) as usize;
        for k in (0..=n).step_by(gap) {
            self.dot(a.lerp(b, k as f32 / n as f32), hot);
        }
    }
    fn ring(&mut self, share: f32, gap: usize) {
        for k in (0..900).step_by(gap) {
            let (s, c) = (k as f32 / 900. * std::f32::consts::TAU).sin_cos();
            self.dot(DISC.0 + Vec2::new(c, s) * DISC.1 * share, false);
        }
    }
    fn block(&mut self, p: Vec2, r: i32, hot: bool) {
        for y in -r..=r {
            for x in -r..=r {
                self.dot(p + Vec2::new(x as f32, y as f32), hot);
            }
        }
    }
    fn frame(&mut self, p: Vec2, r: f32, hot: bool) {
        for s in [
            Vec2::ONE,
            Vec2::NEG_ONE,
            Vec2::new(1., -1.),
            Vec2::new(-1., 1.),
        ] {
            let corner = p + s * r;
            self.line(corner, corner - Vec2::X * s.x * r * 0.6, hot, 1);
            self.line(corner, corner - Vec2::Y * s.y * r * 0.6, hot, 1);
        }
    }
}
pub fn draw(h: &mut Hud, s: &Sim) {
    h.screen(4, 0, 3, " 05   NAVIGATION    /    RADAR");
    if !s.sensing() {
        h.screen(4, 9, 2, "        SENSORS OFFLINE");
        h.screen(4, 11, 1, "     CHECK GUIDANCE AT POWER");
        return;
    }
    let all = s.contacts();
    let scale = s.scale(&all);
    let mut p = Picture(h.picture());
    p.ring(1., 1);
    p.ring(0.5, 5);
    let (x, y) = (Vec2::X * DISC.1.x, Vec2::Y * DISC.1.y);
    p.line(DISC.0 - x, DISC.0 + x, false, 6);
    p.line(DISC.0 - y, DISC.0 + y, false, 4);
    // This ship, nose up.
    for k in 0..7 {
        let w = k as f32 * 0.6;
        let at = DISC.0 + Vec2::Y * (k as f32 - 4.);
        p.line(at - Vec2::X * w, at + Vec2::X * w, false, 1);
    }
    let aimed = s.radar_aim();
    for b in all.iter().rev() {
        let Some((foot, tip)) = s.plot(b, scale) else {
            continue;
        };
        let locked = s.lock == Some(b.target);
        let hot = locked || matches!(b.target, Target::Ship | Target::Torpedo(_));
        p.line(foot, tip, hot, 2);
        p.line(foot - Vec2::X * 3., foot + Vec2::X * 3., hot, 1);
        p.block(tip, if b.target == Target::Ship { 3 } else { 1 }, hot);
        if locked {
            p.frame(tip, 8., true);
        } else if aimed == Some(b.target) {
            p.frame(tip, 8., false);
        }
    }
    let rim = format!(" RIM {scale:.0} M");
    h.screen(4, 1, 1, &format!("{rim:20}{:>3} NEARBY", all.len()));
    h.screen(4, LIST.0 - 1, 5, " CONTACT          RANGE  CLOSING");
    let top = s.listed(&all);
    for (k, b) in all.iter().skip(top).take(LIST.1).enumerate() {
        let locked = s.lock == Some(b.target);
        let style = match (locked, aimed == Some(b.target)) {
            (true, _) => 2,
            (_, true) => 3,
            _ => 4,
        };
        let mark = if locked { '>' } else { ' ' };
        h.screen(
            4,
            LIST.0 + k,
            style,
            &format!("{mark}{:16.16}{:5.0} M{:+8.1}", b.name, b.range, b.closing),
        );
    }
    if all.is_empty() {
        h.screen(4, LIST.0 + 1, 1, "     NOTHING WITHIN 2 KM");
    }
    h.screen(4, 23, 3, "  CLICK A CONTACT TO LOCK ON");
}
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
}
/// A mark on the window: place with y down and 1 at the bottom, kind, and size
/// or angle.
pub type Mark = (Vec2, Kind, f32);
/// Half the height of the view at unit distance.
const LENS: f32 = 0.72;
fn project(head: Quat, way: Vec3) -> Option<Vec2> {
    let v = head.inverse() * way;
    (v.z < -0.05).then(|| Vec2::new(v.x, -v.y) / (-v.z * LENS))
}
pub fn marks(s: &Sim) -> Vec<Mark> {
    let mut out = Vec::new();
    let outside = s.mode == Mode::Suit && s.bay().is_none();
    let helm = s.mode == Mode::Console(Role::Bridge);
    let gun = s.mode == Mode::Console(Role::Weapons);
    if !(helm || gun || outside) || s.guiding().is_some() {
        return out;
    }
    if helm {
        let f = &s.flight;
        if let Some(goal) = f.goal.filter(|_| !f.free && !s.follow) {
            let way = f.attitude.inverse() * goal * Vec3::NEG_Z;
            if let Some(p) = project(s.head, way) {
                out.push((p, Kind::Aim, 0.));
            }
        }
        let v = s.slip();
        if v.length() > 0.15 {
            for (way, kind) in [(v, Kind::Along), (-v, Kind::Against)] {
                if let Some(p) = project(s.head, way.normalize()) {
                    out.push((p, kind, 0.));
                }
            }
        }
    }
    if let Some(b) = s.locked().filter(|_| s.sensing()) {
        let way = s.bearing(b.pos);
        let spot = project(s.head, way);
        match spot.filter(|p| p.x.abs() < 1.6 && p.y.abs() < 0.82) {
            Some(p) => {
                let far = s.local(b.pos).distance(s.pos) * 0.05;
                let size = (b.size / far.max(0.1) / LENS).clamp(0.035, 0.5);
                out.push((p, Kind::Lock, size));
            }
            None => {
                // An arrow at the edge shows which way to turn.
                let v = s.head.inverse() * way;
                let d = Vec2::new(v.x, -v.y).normalize_or(Vec2::Y);
                let reach = (1.5 / d.x.abs().max(1e-3)).min(0.74 / d.y.abs().max(1e-3));
                out.push((d * reach, Kind::Edge, d.y.atan2(d.x)));
            }
        }
    }
    out
}
