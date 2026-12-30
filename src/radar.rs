//! Draws the navigator's radar and the flight marks on the helm window.
use crate::hud::Hud;
use glam::{Quat, Vec2, Vec3};
use nominal::{
    sensors::{Model, Page},
    ship::Role,
    sim::{Mode, Sim},
    track::{Blip, Scope, Target, LEFT, LIST, SCREEN},
};
/// Pixels of the picture to one of the characters over it. Places are given in the
/// latter.
const FINE: usize = 3;
pub const WIDE: usize = SCREEN.0 * FINE;
pub const TALL: usize = SCREEN.1 * FINE;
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
    /// A box of one light, whatever was there. Places are in columns and rows.
    pub fn plate(&mut self, col: f32, row: f32, wide: f32, tall: f32, hot: bool, light: u32) {
        let fine = |v: f32, most: usize| ((v * 24.).round().max(0.) as usize).min(most);
        let word = light | (hot as u32) << 3;
        for y in fine(row, TALL)..fine(row + tall, TALL) {
            for x in fine(col, WIDE)..fine(col + wide, WIDE) {
                let (k, shift) = (y * WIDE + x, (y * WIDE + x) % 8 * 4);
                self.0[k / 8] = self.0[k / 8] & !(15 << shift) | word << shift;
            }
        }
    }
    /// Small print, two letters to a column. Dark letters go on a plate.
    pub fn text(&mut self, col: f32, row: f32, hot: bool, dark: bool, text: &str) {
        thread_local!(static FONT: fontdue::Font = {
            let bytes: &[u8] = include_bytes!("../assets/fonts/VT323-Regular.ttf");
            fontdue::Font::from_bytes(bytes, Default::default()).expect("a font")
        });
        const PX: f32 = 30.;
        FONT.with(|font| {
            let base = (row * 24.) as i32 + 12 + font.metrics('H', PX).height as i32 / 2;
            for (n, c) in text.chars().enumerate().filter(|c| c.1 != ' ') {
                let (m, bits) = font.rasterize(c, PX);
                let left = (col * 24.) as i32 + 12 * n as i32 + m.xmin;
                let top = base - m.ymin - m.height as i32;
                for (k, v) in bits.iter().enumerate().filter(|b| *b.1 > 0) {
                    let (x, y) = (left + (k % m.width) as i32, top + (k / m.width) as i32);
                    if !(0..WIDE as i32).contains(&x) || !(0..TALL as i32).contains(&y) {
                        continue;
                    }
                    let share = *v as f32 / 255.;
                    if !dark {
                        self.put(x, y, hot, 7. * share, false);
                        continue;
                    }
                    let k = y as usize * WIDE + x as usize;
                    let shift = k % 8 * 4;
                    let old = self.0[k / 8] >> shift & 7;
                    let new = (old as f32 * (1. - share)).round() as u32;
                    self.0[k / 8] = self.0[k / 8] & !(7 << shift) | new << shift;
                }
            }
        });
    }
    /// A line of a list, `wide` letters across, with a note at its right end.
    #[allow(clippy::too_many_arguments)]
    pub fn entry(&mut self, col: f32, row: f32, wide: usize, look: Print, name: &str, note: &str) {
        let columns = wide as f32 * 0.5;
        let (hot, dark) = (matches!(look, Print::Hot | Print::HotPicked), matches!(look, Print::Picked | Print::HotPicked));
        let light = match look {
            Print::Plain => 0,
            Print::Picked | Print::HotPicked => 6,
            _ => 2,
        };
        self.plate(col, row, columns, 1., false, 0);
        self.plate(col, row + 0.04, columns, 0.92, hot, light);
        let room = wide - 1 - if note.is_empty() { 0 } else { note.len() + 1 };
        let name: String = name.chars().take(room).collect();
        self.text(col + 0.25, row, hot, dark, name.trim_end());
        self.text(col + columns - 0.25 - note.len() as f32 * 0.5, row, hot, dark, note);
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
/// How a line of a list looks.
#[derive(Clone, Copy, PartialEq)]
pub enum Print {
    /// Only letters.
    Plain,
    /// It can be clicked.
    Row,
    Hot,
    Picked,
    HotPicked,
}
impl Print {
    pub fn of(hot: bool, picked: bool) -> Self {
        match (hot, picked) {
            (false, false) => Print::Row,
            (true, false) => Print::Hot,
            (false, true) => Print::Picked,
            (true, true) => Print::HotPicked,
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
    if s.nav.close {
        crate::glass::ship(h, s);
    }
    let mut p = Picture(h.picture());
    if s.nav.close {
        // The radar stays in the corner, so that nobody sneaks up.
        let share = 32. / scope.model.size.max(32.);
        let model = scope.model.moved(Vec2::new(LEFT * 4. + 1., 146.), scope.model.size * share);
        p.plate(0., (LIST.0 + s.rows()) as f32, LEFT, 10., false, 0);
        sphere(&mut p, s, &all, &Scope { model, ..scope }, true);
    } else {
        sphere(&mut p, s, &all, &scope, false);
    }
    // The contacts, at the left.
    let aimed = s.radar_aim();
    let wide = LEFT as usize * 2;
    let clear = if s.nav.close { LEFT } else { 32. };
    p.plate(0., 1., clear, 1., false, 0);
    p.entry(0., LIST.0 as f32 - 1., wide, Print::Plain, "CONTACTS", "M");
    let top = s.listed(&all);
    for (k, b) in all.iter().skip(top).take(s.rows()).enumerate() {
        let locked = s.lock == Some(b.target);
        let look = Print::of(hostile(s, b), locked || aimed == Some(b.target));
        let look = if locked { Print::HotPicked } else { look };
        p.entry(0., (LIST.0 + k) as f32, wide, look, b.name, &format!("{:.0}", b.range));
    }
    if all.is_empty() {
        p.entry(0., LIST.0 as f32, wide, Print::Plain, "NONE IN 2 KM", "");
    }
    if !s.nav.close {
        crate::glass::contact(&mut p, s, &all, scope.scale);
    }
    p.plate(0., 0., 32., 1., false, 0);
    p.plate(0., 23., 32., 1., false, 0);
    h.cells(ID, 23, 0, 4, &format!("{:^16}", "TURN VIEW"));
    if s.subject().is_some() {
        let text = if s.nav.close { "BACK TO RADAR" } else { "LOOK AT SHIP" };
        h.cells(ID, 23, 16, 3, &format!("{text:^16}"));
    }
}
fn hostile(s: &Sim, b: &Blip) -> bool {
    match b.target {
        Target::Ship(n) => !s.friendly(n) && b.life != Some(0),
        Target::Torpedo(_) | Target::Person(_) => true,
        _ => false,
    }
}
/// The sphere with everything on it, or a small one with only the most important.
fn sphere(p: &mut Picture, s: &Sim, all: &[Blip], scope: &Scope, small: bool) {
    let (scale, m) = (scope.scale, &scope.model);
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
    if let Some(r) = s.scanned().filter(|_| !small) {
        // The sweep is a sphere that grows, over and over.
        let r = if s.scanning() { r / scale } else { (s.timer / 5.).fract() * 1.6 };
        for (a, b) in [(x, z), (x, y), (z, y)] {
            if r < 1. {
                p.ring(m, a * r, b * r, 5. * (1. - r) + 1., false);
            }
        }
    }
    let aimed = s.radar_aim();
    for b in all.iter().rev() {
        let Some((foot, tip, near)) = s.plot(b, &scope) else {
            continue;
        };
        let locked = s.lock == Some(b.target);
        if b.target == Target::Gate && !small {
            gate(p, s, m, scale, b, locked);
            if locked {
                p.frame(tip, 8., true);
            } else if aimed == Some(b.target) {
                p.frame(tip, 8., false);
            }
            continue;
        }
        let hot = locked || hostile(s, b);
        // Down to the ship's plane, with a small circle there.
        p.stroke(foot, tip, hot, 5., 1.6, 0.);
        p.spot(foot, 1., hot, 4.);
        let size = if matches!(b.target, Target::Ship(_)) { 3.2 } else { 1.7 };
        let size = if small { size * 0.7 } else { size };
        p.spot(tip, size * (1. + near * 0.25), hot, 7.);
        if locked {
            p.frame(tip, if small { 5. } else { 8. }, true);
        } else if aimed == Some(b.target) {
            p.frame(tip, 8., false);
        }
    }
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
