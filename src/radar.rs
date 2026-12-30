//! Draws the navigator's radar and the flight marks on the helm window.
use crate::hud::Hud;
use glam::{Quat, Vec2, Vec3};
use nominal::{
    sensors::{Model, Page},
    ship::Role,
    sim::{Mode, Sim},
    track::{Blip, Target, LIST, SCREEN},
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
    /// A circle around the middle of the radar, through `a` and `b`. The far side is
    /// fainter.
    fn ring(&mut self, m: &Model, a: Vec3, b: Vec3, light: f32, dash: bool) {
        let at = |k: usize| {
            let (s, c) = (k as f32 / 120. * std::f32::consts::TAU).sin_cos();
            m.place(a * c + b * s)
        };
        for k in (0..120).filter(|k| !dash || k % 2 == 0) {
            let ((p, near), (q, _)) = (at(k), at(k + 1));
            let light = if near < -0.02 { light * 0.6 } else { light };
            self.stroke(p, q, false, light, 1.8, 0.);
        }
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
/// The ring that leads away from here: the way it faces while it is in range, or
/// else an arrow on the rim that points to it.
fn gate(p: &mut Picture, s: &Sim, m: &Model, scale: f32, b: &Blip, hot: bool) {
    let turn = s.flight.attitude.inverse();
    let at = turn * (b.pos - s.flight.pos) / scale;
    let (far, near) = (at.length(), at.length() <= 1.);
    let way = if near { turn * s.gate_way() } else { at / far };
    let (side, up) = way.any_orthonormal_pair();
    // Never too small to tell what it is.
    let r = if near { b.size / scale } else { 0. };
    let r = r.max(5. / m.size);
    let middle = if near { at } else { way * 0.96 };
    let round = |k: usize| {
        let (s, c) = (k as f32 / 20. * std::f32::consts::TAU).sin_cos();
        m.place(middle + (side * c + up * s) * r).0
    };
    if near {
        p.stroke(m.place(at.with_y(0.)).0, m.place(at).0, hot, 4., 1.4, 0.);
        for k in 0..20 {
            p.stroke(round(k), round(k + 1), hot, 7., 3.4, 0.);
        }
    } else {
        p.stroke(m.place(way * 0.8).0, m.place(middle).0, hot, 6., 2.4, 0.);
        let tip = m.place(way * (0.96 + 13. / m.size)).0;
        for k in 0..20 {
            p.tint(&[round(k), round(k + 1), tip], hot, 1.);
            p.stroke(round(k), round(k + 1), hot, 7., 1.8, 0.);
        }
        for k in (0..20).step_by(5) {
            p.stroke(round(k), tip, hot, 7., 1.8, 0.);
        }
    }
}
/// One page of the sensor station, where its glass takes it from.
pub fn draw(h: &mut Hud, s: &Sim, page: Page) {
    if !s.nav_lit() {
        h.screen(4, 9, 2, "           NO POWER");
        return;
    }
    let ringing = s.call().is_some_and(|c| !c.open) && s.timer % 0.8 < 0.45;
    crate::glass::tabs(h, page, ringing);
    if page != Page::Radar {
        return crate::glass::draw(h, s, page);
    }
    if !s.sensing() {
        h.screen(4, 9, 2, "        SENSORS OFFLINE");
        h.screen(4, 11, 1, "     CHECK GUIDANCE AT POWER");
        return;
    }
    let all = s.contacts();
    let scope = s.scope(&all);
    let (scale, m) = (scope.scale, &scope.model);
    let mut p = Picture(h.picture());
    // The ship's own plane, and the sphere around it.
    let (x, y, z) = (Vec3::X, Vec3::Y, Vec3::Z);
    let rim: Vec<Vec2> = (0..60)
        .map(|k| {
            let (s, c) = (k as f32 / 60. * std::f32::consts::TAU).sin_cos();
            m.place(x * c + z * s).0
        })
        .collect();
    p.tint(&rim, false, 1.);
    p.ring(m, x, z, 7., false);
    p.ring(m, x * 0.5, z * 0.5, 4., true);
    p.ring(m, x, y, 2.6, false);
    p.ring(m, z, y, 2.6, false);
    for d in [x, y, z] {
        p.stroke(m.place(-d).0, m.place(d).0, false, 3., 1.4, 0.);
    }
    // An arrow outside the rim shows the bow.
    let bow = [(0., -1.15), (0.08, -1.02), (-0.08, -1.02)];
    p.tint(&bow.map(|(x, z)| m.place(Vec3::new(x, 0., z)).0), false, 7.);
    // This ship, a dart with a fin.
    let dart = |x: f32, y: f32, z: f32| m.place(Vec3::new(x, y, z) * 6. / m.size).0;
    let (nose, tail) = (dart(0., 0., -1.3), dart(0., 0., 0.5));
    p.tint(&[nose, dart(0.9, 0., 1.), tail], false, 7.);
    p.tint(&[nose, dart(-0.9, 0., 1.), tail], false, 5.);
    p.stroke(tail, dart(0., 0.8, 1.), false, 7., 2., 0.);
    p.stroke(dart(0., 0.8, 1.), nose, false, 7., 1.5, 0.);
    let reach = s.scanned();
    if let Some(r) = reach.filter(|r| s.scanning() && *r < scale) {
        // The scan is a sphere that grows.
        let r = r / scale;
        for (a, b) in [(x, z), (x, y), (z, y)] {
            p.ring(m, a * r, b * r, 7., false);
        }
    }
    let aimed = s.radar_aim();
    for b in all.iter().rev() {
        let Some((foot, tip, near)) = s.plot(b, &scope) else {
            continue;
        };
        let locked = s.lock == Some(b.target);
        if b.target == Target::Gate {
            gate(&mut p, s, m, scale, b, locked);
            if locked {
                p.frame(tip, 8., true);
            } else if aimed == Some(b.target) {
                p.frame(tip, 8., false);
            }
            continue;
        }
        let hot = match b.target {
            Target::Ship(n) => locked || !s.friendly(n),
            Target::Torpedo(_) | Target::Person(_) => true,
            _ => locked,
        };
        // Down to the ship's plane, with a small circle there.
        p.stroke(foot, tip, hot, 5., 1.6, 0.);
        p.spot(foot, 1., hot, 4.);
        let size = if matches!(b.target, Target::Ship(_)) { 3.2 } else { 1.7 };
        p.spot(tip, size * (1. + near * 0.25), hot, 7.);
        if locked {
            p.frame(tip, 8., true);
        } else if aimed == Some(b.target) {
            p.frame(tip, 8., false);
        }
    }
    // Nothing of it goes over the text.
    p.keep(8 * (LIST.0 - 1), 0);
    let rim = format!(" RIM {scale:.0} M");
    h.screen(4, 1, 1, &format!("{rim:12}{:>3} NEAR", all.len()));
    h.cells(ID, 1, 21, 4, " TURN VIEW ");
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
        Some(m) if s.scanning() => format!("       SCANNING   {m:4.0} M"),
        Some(_) => "   SCAN DONE   /   SCAN AGAIN".into(),
        None => "         SCAN ALL SHIPS".into(),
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
pub fn project(lens: f32, head: Quat, way: Vec3) -> Option<Vec2> {
    let v = head.inverse() * way;
    (v.z < -0.05).then(|| Vec2::new(v.x, -v.y) / (-v.z * lens))
}
/// Where part of the picture ends up in the view, and how much smaller. At the
/// helm the picture is on the large screen, and marks stay on the glass.
pub fn frame(s: &Sim) -> Option<(impl Fn(Vec2) -> Option<Vec2> + '_, f32)> {
    let screen = s.monitors().filter(|_| s.on_screens()).map(|m| m[0]);
    let half = screen.map_or(1., |m| m.size.y * 0.5);
    let middle = screen.map(|m| m.corner + m.across * (m.size.x * 0.5) + m.down * half);
    let scale = middle.map_or(1., |c| half / (c.distance(s.pos) * s.lens()));
    Some((
        move |p: Vec2| match (screen, middle) {
            (Some(m), Some(_)) => {
                let mid = Vec2::new(m.size.x * 0.5, half);
                project(s.lens(), s.head, m.place(mid + p * half) - s.pos)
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
