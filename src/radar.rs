//! Draws the navigator's radar and the flight marks on the helm window.
use crate::hud::Hud;
use glam::{Quat, Vec2, Vec3};
use nominal::{
    sensors::Page,
    ship::Role,
    sim::{Mode, Sim},
    track::{Target, DISC, LIST, SCREEN},
};
/// Pixels of the picture to one of the characters over it. Places are given in the
/// latter.
const FINE: usize = 3;
const WIDE: usize = SCREEN.0 * FINE;
const TALL: usize = SCREEN.1 * FINE;
/// Words in the picture. Each pixel has four bits: 7 levels of light, and whether
/// it is orange.
pub const PICTURE: usize = WIDE * TALL / 8;
/// The glass of the sensor station among the character surfaces.
pub const ID: usize = 4;
pub struct Picture<'a>(pub &'a mut [u32]);
impl Picture<'_> {
    /// Light up a pixel. `add` puts it on top of what is there, for things that can
    /// be seen through.
    fn put(&mut self, x: i32, y: i32, hot: bool, light: f32, add: bool) {
        if !(0..WIDE as i32).contains(&x) || !(0..TALL as i32).contains(&y) {
            return;
        }
        let k = y as usize * WIDE + x as usize;
        let shift = k % 8 * 4;
        let old = self.0[k / 8] >> shift & 15;
        let mut new = light.round() as u32;
        if add && new > 0 {
            new += old & 7;
        }
        let new = new.min(7);
        if new > 0 && new >= old & 7 {
            self.0[k / 8] &= !(15 << shift);
            self.0[k / 8] |= (new | (hot as u32) << 3) << shift;
        }
    }
    /// A round spot.
    pub fn spot(&mut self, p: Vec2, r: f32, hot: bool, light: f32) {
        let (p, r) = (p * FINE as f32, r * FINE as f32);
        let (lo, hi) = ((p - r - 1.).as_ivec2(), (p + r + 1.).as_ivec2());
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let off = p.distance(Vec2::new(x as f32, y as f32));
                self.put(x, y, hot, light * (r + 0.5 - off).clamp(0., 1.), false);
            }
        }
    }
    /// A smooth line, `wide` pixels of the picture across. With `dash` it is broken
    /// into pieces that long.
    pub fn stroke(&mut self, a: Vec2, b: Vec2, hot: bool, light: f32, wide: f32, dash: f32) {
        let (a, b) = (a * FINE as f32, b * FINE as f32);
        let d = b - a;
        let long = d.abs().max_element().ceil().max(1.);
        let (steep, slope) = (d.y.abs() > d.x.abs(), d.length().max(1e-3) / long);
        let reach = (wide * 0.5 * slope + 1.).ceil() as i32;
        for k in 0..=long as i32 {
            let share = k as f32 / long;
            if dash > 0. && (share * d.length() / (dash * FINE as f32)) as i32 % 2 == 1 {
                continue;
            }
            let p = a + d * share;
            for n in -reach..=reach {
                let (x, y) = if steep {
                    (p.x.round() as i32 + n, p.y.round() as i32)
                } else {
                    (p.x.round() as i32, p.y.round() as i32 + n)
                };
                let off = Vec2::new(x as f32, y as f32) - a;
                let off = off.perp_dot(d).abs() / d.length().max(1e-3);
                let cover = (wide * 0.5 + 0.5 - off).clamp(0., 1.);
                self.put(x, y, hot, light * cover, false);
            }
        }
    }
    /// A tint over a flat shape with its corners in order around it.
    pub fn tint(&mut self, shape: &[Vec2], hot: bool, light: f32) {
        let fine = |p: &Vec2| *p * FINE as f32;
        let ys = || shape.iter().map(|p| fine(p).y);
        let (lo, hi) = (ys().fold(1e9, f32::min), ys().fold(-1e9, f32::max));
        for y in (lo.ceil().max(0.) as i32)..=(hi.floor().min(TALL as f32) as i32) {
            let (mut from, mut to) = (f32::INFINITY, f32::NEG_INFINITY);
            for k in 0..shape.len() {
                let (a, b) = (fine(&shape[k]), fine(&shape[(k + 1) % shape.len()]));
                let t = (y as f32 - a.y) / (b.y - a.y);
                if (0. ..=1.).contains(&t) {
                    let x = a.x + (b.x - a.x) * t;
                    (from, to) = (from.min(x), to.max(x));
                }
            }
            if from <= to {
                for x in from.ceil().max(0.) as i32..=to.floor().min(WIDE as f32) as i32 {
                    self.put(x, y, hot, light, true);
                }
            }
        }
    }
    /// Wipe everything over the tabs, over the button below them from a column on,
    /// and from a row on down.
    pub fn keep(&mut self, bottom: usize, button: usize) {
        for y in 0..TALL {
            let from = match y / FINE {
                ..8 => 0,
                8..16 => button * FINE,
                r if r < bottom => continue,
                _ => 0,
            };
            self.0[(y * WIDE + from) / 8..(y + 1) * WIDE / 8].fill(0);
        }
    }
    pub fn line(&mut self, a: Vec2, b: Vec2, hot: bool, gap: usize) {
        let dash = if gap > 1 { gap as f32 } else { 0. };
        self.stroke(a, b, hot, if gap > 1 { 4. } else { 7. }, 2., dash);
    }
    fn ring(&mut self, share: f32, gap: usize) {
        let at = |k: usize| {
            let (s, c) = (k as f32 / 180. * std::f32::consts::TAU).sin_cos();
            DISC.0 + Vec2::new(c, s) * DISC.1 * share
        };
        for k in (0..180).filter(|k| gap == 1 || k % 2 == 0) {
            self.line(at(k), at(k + 1), false, 1);
        }
    }
    pub fn block(&mut self, p: Vec2, r: i32, hot: bool) {
        self.spot(p, r as f32 + 0.6, hot, 7.);
    }
    pub fn frame(&mut self, p: Vec2, r: f32, hot: bool) {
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
    if !s.nav_lit() {
        h.screen(4, 9, 2, "           NO POWER");
        return;
    }
    crate::glass::tabs(h, s);
    if s.nav.page != Page::Radar {
        return crate::glass::draw(h, s);
    }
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
    let nose = [(0., -4.), (3.8, 2.5), (-3.8, 2.5)].map(|(x, y)| DISC.0 + Vec2::new(x, y));
    p.tint(&nose, false, 7.);
    let reach = s.scanned();
    if let Some(m) = reach.filter(|m| s.scanning() && *m < scale) {
        for w in [0., 0.01] {
            p.ring((m / scale - w).max(0.), 1);
        }
    }
    let aimed = s.radar_aim();
    for b in all.iter().rev() {
        let Some((foot, tip)) = s.plot(b, scale) else {
            continue;
        };
        let locked = s.lock == Some(b.target);
        let hot = locked
            || matches!(
                b.target,
                Target::Ship | Target::Torpedo(_) | Target::Person(_)
            );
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
    h.screen(4, LIST.0 - 1, 5, " CONTACT     LIFE  RANGE CLOSING");
    let top = s.listed(&all);
    for (k, b) in all.iter().skip(top).take(LIST.1).enumerate() {
        let locked = s.lock == Some(b.target);
        let style = match (locked, aimed == Some(b.target)) {
            (true, _) => 2,
            (_, true) => 3,
            _ => 4,
        };
        let life = match b.life {
            Some(0) => "NONE".into(),
            Some(n) => format!("{n:>3}"),
            None => String::new(),
        };
        let mark = if locked { '>' } else { ' ' };
        h.screen(
            4,
            LIST.0 + k,
            style,
            &format!(
                "{mark}{:12.12}{life:4}{:5.0} M{:+8.1}",
                b.name, b.range, b.closing
            ),
        );
    }
    if all.is_empty() {
        h.screen(4, LIST.0 + 1, 1, "     NOTHING WITHIN 2 KM");
    }
    let text = match reach {
        Some(m) if s.scanning() => format!("   SCANNING FOR LIFE  {m:4.0} M"),
        Some(_) => "   SCAN DONE   /   SCAN AGAIN".into(),
        None => "        SCAN FOR LIFE".into(),
    };
    h.screen(4, 23, 3, &text);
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
fn project(lens: f32, head: Quat, way: Vec3) -> Option<Vec2> {
    let v = head.inverse() * way;
    (v.z < -0.05).then(|| Vec2::new(v.x, -v.y) / (-v.z * lens))
}
/// Where part of the picture ends up in the view, and how much smaller. At the
/// helm the picture is on the large screen, and marks stay on the glass.
fn frame(s: &Sim) -> Option<(impl Fn(Vec2) -> Option<Vec2> + '_, f32)> {
    let screen = s.monitors().filter(|_| s.on_screens()).map(|m| m[0]);
    let half = screen.map_or(1., |m| m.size.y * 0.5);
    let middle = screen.map(|m| m.corner + m.across * (m.size.x * 0.5) + m.down * half);
    let scale = middle.map_or(1., |c| half / (c.distance(s.pos) * s.lens()));
    Some((
        move |p: Vec2| match (screen, middle) {
            (Some(m), Some(c)) => {
                let at = c + (m.across * p.x + m.down * p.y) * half;
                project(s.lens(), s.head, at - s.pos)
            }
            _ => Some(p),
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
    if !(helm || gun || outside) || s.guiding().is_some() {
        return out;
    }
    let (Some((eye, turn, lens)), Some((place, scale))) = (s.sight(), frame(s)) else {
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
    if let Some(b) = s.locked().filter(|_| s.sensing()) {
        let way = (s.local(b.pos) - eye).normalize_or_zero();
        match spot(way).filter(|p| p.y.abs() < 0.82) {
            Some(p) => {
                let far = s.local(b.pos).distance(eye) * 0.05;
                let size = (b.size / far.max(0.1) / lens).clamp(0.035, 0.5);
                out.extend(place(p).map(|p| (p, Kind::Lock, size * scale)));
            }
            None => {
                // An arrow at the edge shows which way to turn.
                let v = turn.inverse() * way;
                let d = Vec2::new(v.x, -v.y).normalize_or(Vec2::Y);
                let reach = ((wide(s) - 0.1) / d.x.abs().max(1e-3)).min(0.74 / d.y.abs().max(1e-3));
                out.extend(place(d * reach).map(|p| (p, Kind::Edge, d.y.atan2(d.x))));
            }
        }
    }
    out
}
