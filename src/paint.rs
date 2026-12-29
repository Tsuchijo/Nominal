//! The interface of the cassette look. hud.rs keeps writing its grid of
//! letters. This reads the grid back as lines and lists, and sets them in type,
//! with plates, key caps, gauges and a belt of their own. Consoles on the walls are
//! done the same way, a row to a row, so a touch still lands where it should.
use crate::styles::{LETTER, PAGES, PAGE_H, PAGE_W, PAGE_WORDS};
use fontdue::{Font, FontSettings, Metrics};
use nominal::sim::{Mode, Sim, Tool};
use std::collections::HashMap;
type Rgba = [f32; 4];
const fn rgb(c: u32, a: f32) -> Rgba {
    [
        (c >> 16 & 255) as f32 / 255.,
        (c >> 8 & 255) as f32 / 255.,
        (c & 255) as f32 / 255.,
        a,
    ]
}
#[derive(Clone, Copy, PartialEq)]
enum Face {
    /// For consoles, which are old tubes.
    Text,
    Head,
    /// For the visor and the shipyard, which have to be easy to read.
    Clean,
    Bold,
}
#[derive(Clone, Copy, PartialEq)]
enum Align {
    Left,
    Middle,
    Right,
}
struct Type {
    fonts: [Font; 4],
    /// What each font is scaled by, and how far its letters are apart.
    size: [f32; 4],
    space: [f32; 4],
    seen: HashMap<(usize, char, u32), (Metrics, Vec<u8>)>,
}
impl Type {
    fn new() -> Self {
        let open = |b: &[u8]| Font::from_bytes(b, FontSettings::default()).expect("a font");
        macro_rules! font {
            ($n:literal) => {
                open(include_bytes!(concat!("../assets/fonts/", $n, ".ttf")))
            };
        }
        let (fonts, size, space) = (
            [
                font!("VT323-Regular"),
                font!("Michroma-Regular"),
                font!("Barlow-Medium"),
                font!("Barlow-SemiBold"),
            ],
            [1.26, 0.74, 1., 1.],
            [0.02, 0.05, 0.035, 0.045],
        );
        Self {
            fonts,
            size,
            space,
            seen: HashMap::new(),
        }
    }
    fn glyph(&mut self, f: Face, c: char, px: f32) -> &(Metrics, Vec<u8>) {
        let k = (px * 4.).round() as u32;
        let font = &self.fonts[f as usize];
        self.seen
            .entry((f as usize, c, k))
            .or_insert_with(|| font.rasterize(c, k as f32 / 4.))
    }
    /// How far it is to the next letter, and from there to where this one is drawn.
    /// Digits on the visor are all as wide as a 0, so that numbers do not wobble.
    fn advance(&mut self, f: Face, c: char, px: f32) -> (f32, f32) {
        let own = self.glyph(f, c, px).0.advance_width;
        if c == ' ' && matches!(f, Face::Clean | Face::Bold) {
            return (own * 1.35, 0.);
        }
        if !c.is_ascii_digit() || !matches!(f, Face::Clean | Face::Bold) {
            return (own, 0.);
        }
        let wide = self.glyph(f, '0', px).0.advance_width;
        (wide, (wide - own) * 0.5)
    }
    fn width(&mut self, f: Face, text: &str, px: f32) -> f32 {
        let (px, gap) = (px * self.size[f as usize], px * self.space[f as usize]);
        let sum: f32 = text.chars().map(|c| self.advance(f, c, px).0 + gap).sum();
        (sum - gap).max(0.)
    }
}
/// Colors with their alpha multiplied in.
struct Canvas {
    w: usize,
    h: usize,
    px: Vec<Rgba>,
    /// Which parts of each row have anything on them, a bit for every 64 pixels.
    used: Vec<u128>,
}
const PART: usize = 64;
impl Canvas {
    fn new(w: usize, h: usize, fill: Rgba) -> Self {
        Self {
            w,
            h,
            px: vec![fill; w * h],
            used: vec![0; h],
        }
    }
    /// The places in a row that the bits of `used` stand for.
    fn spans(&self, y: usize, bits: u128) -> impl Iterator<Item = std::ops::Range<usize>> {
        let (w, at) = (self.w, y * self.w);
        let all = (0..w.div_ceil(PART)).filter(move |k| bits >> k & 1 > 0);
        all.map(move |k| at + k * PART..at + ((k + 1) * PART).min(w))
    }
    /// Empty it again.
    fn wipe(&mut self) {
        for y in 0..self.h {
            for span in self.spans(y, self.used[y]) {
                self.px[span].fill([0.; 4]);
            }
            self.used[y] = 0;
        }
    }
    fn put(&mut self, x: i32, y: i32, c: Rgba, cover: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || cover <= 0. {
            return;
        }
        self.used[y as usize] |= 1 << (x as usize / PART);
        let p = &mut self.px[y as usize * self.w + x as usize];
        let a = c[3] * cover.min(1.);
        for k in 0..3 {
            p[k] = p[k] * (1. - a) + c[k] * a;
        }
        p[3] = p[3] * (1. - a) + a;
    }
    /// Everything whose distance from a shape is below 0.
    fn shape(&mut self, lo: [f32; 2], hi: [f32; 2], c: Rgba, d: impl Fn(f32, f32) -> f32) {
        for y in (lo[1].floor() as i32 - 1).max(0)..=(hi[1].ceil() as i32 + 1).min(self.h as i32) {
            for x in (lo[0].floor() as i32 - 1).max(0)..=(hi[0].ceil() as i32 + 1).min(self.w as i32) {
                self.put(x, y, c, 0.5 - d(x as f32 + 0.5, y as f32 + 0.5));
            }
        }
    }
    fn rect(&mut self, b: Box2, r: f32, c: Rgba) {
        self.shape([b.x, b.y], [b.x + b.w, b.y + b.h], c, |x, y| b.away(x, y, r));
    }
    fn frame(&mut self, b: Box2, r: f32, wide: f32, c: Rgba) {
        self.shape([b.x, b.y], [b.x + b.w, b.y + b.h], c, |x, y| {
            let d = b.away(x, y, r);
            d.max(-d - wide)
        });
    }
    fn line(&mut self, a: [f32; 2], b: [f32; 2], wide: f32, c: Rgba) {
        let lo = [a[0].min(b[0]) - wide, a[1].min(b[1]) - wide];
        let hi = [a[0].max(b[0]) + wide, a[1].max(b[1]) + wide];
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        self.shape(lo, hi, c, |x, y| {
            let t = ((x - a[0]) * dx + (y - a[1]) * dy) / (dx * dx + dy * dy).max(1e-6);
            let t = t.clamp(0., 1.);
            (x - a[0] - t * dx).hypot(y - a[1] - t * dy) - wide * 0.5
        });
    }
    /// Part of a ring. Turns go clockwise from the top, 1 all the way around.
    fn arc(&mut self, m: [f32; 2], r: f32, wide: f32, from: f32, to: f32, c: Rgba) {
        self.shape([m[0] - r - wide, m[1] - r - wide], [m[0] + r + wide, m[1] + r + wide], c, |x, y| {
            let (dx, dy) = (x - m[0], y - m[1]);
            let d = dx.hypot(dy);
            let t = (dx.atan2(-dy) / std::f32::consts::TAU).rem_euclid(1.);
            let t = if t < from - 1e-3 { t + 1. } else { t };
            let past = if (from..=to).contains(&t) { -1. } else { 1. };
            ((d - r).abs() - wide * 0.5).max(past)
        });
    }
    fn text(&mut self, t: &mut Type, f: Face, s: &str, px: f32, x: f32, mid: f32, al: Align, c: Rgba) -> f32 {
        let wide = t.width(f, s, px);
        let mut x = match al {
            Align::Left => x,
            Align::Middle => x - wide * 0.5,
            Align::Right => x - wide,
        };
        let (size, gap) = (px * t.size[f as usize], px * t.space[f as usize]);
        let tall = t.glyph(f, 'H', size).0.height as f32;
        let base = (mid + tall * 0.5).round();
        for ch in s.chars() {
            let (step, inset) = t.advance(f, ch, size);
            let (m, bits) = t.glyph(f, ch, size);
            let (gx, gy) = (x + inset + m.xmin as f32, base - m.ymin as f32 - m.height as f32);
            // Between two columns of pixels, so that spacing stays even.
            let (ix, part) = (gx.floor() as i32, gx.fract().abs());
            for j in 0..m.height {
                for i in 0..=m.width {
                    let g = |i: usize| if i < m.width { bits[j * m.width + i] as f32 / 255. } else { 0. };
                    let a = g(i) * (1. - part) + if i > 0 { g(i - 1) * part } else { 0. };
                    self.put(ix + i as i32, gy as i32 + j as i32, c, a);
                }
            }
            x += step + gap;
        }
        wide
    }
    fn words(&self) -> impl Iterator<Item = u32> + '_ {
        self.px.iter().map(pack)
    }
}
fn pack(p: &Rgba) -> u32 {
    let b = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u32;
    b(p[0]) | b(p[1]) << 8 | b(p[2]) << 16 | b(p[3]) << 24
}
#[derive(Clone, Copy)]
struct Box2 {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}
impl Box2 {
    fn away(&self, x: f32, y: f32, r: f32) -> f32 {
        let r = r.min(self.w * 0.5).min(self.h * 0.5);
        let p = (x - self.x - self.w * 0.5).abs() - self.w * 0.5 + r;
        let q = (y - self.y - self.h * 0.5).abs() - self.h * 0.5 + r;
        p.max(0.).hypot(q.max(0.)) + p.max(q).min(0.) - r
    }
}
/// Colors of a look, for the visor and for consoles.
struct Theme {
    /// Behind plain lines, and their text and its quieter kind.
    plate: Rgba,
    text: Rgba,
    dim: Rgba,
    /// The quieter kind on the visor, where the view shines through.
    soft: Rgba,
    /// What can be done now.
    on: Rgba,
    on_text: Rgba,
    bad: Rgba,
    bad_text: Rgba,
    /// Glass of a console, and its rows.
    glass: Rgba,
    row: Rgba,
}
fn theme() -> Theme {
    Theme {
        plate: rgb(0x0C0702, 0.8),
        text: rgb(0xFFC062, 1.),
        dim: rgb(0xC98324, 1.),
        soft: rgb(0xF0B469, 1.),
        on: rgb(0xFFA826, 1.),
        on_text: rgb(0x1A0D00, 1.),
        bad: rgb(0xE8401C, 1.),
        bad_text: rgb(0x190300, 1.),
        glass: rgb(0x0B0602, 1.),
        row: rgb(0x241304, 1.),
    }
}
/// A line of the grid in one color.
#[derive(Clone, Debug)]
struct Run {
    row: usize,
    col: usize,
    style: u32,
    text: String,
}
fn runs(cells: &[u32], wide: usize) -> Vec<Run> {
    let mut all: Vec<Run> = Vec::new();
    for (row, line) in cells.chunks(wide).enumerate() {
        let mut open = false;
        for (col, &w) in line.iter().enumerate() {
            if w <= 1 {
                open = false;
                continue;
            }
            let (style, c) = (w / 256, (w & 127) as u8 as char);
            let same = open && all.last().is_some_and(|r| r.style == style);
            if !same {
                all.push(Run { row, col, style, text: String::new() });
            }
            all.last_mut().unwrap().text.push(c);
            open = true;
        }
    }
    all
}
/// Its pieces between gaps of two spaces or more, and the column of each.
fn pieces(r: &Run) -> Vec<(usize, String)> {
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut gap = 2;
    for (k, c) in r.text.chars().enumerate() {
        if c == ' ' {
            gap += 1;
            continue;
        }
        if gap >= 2 {
            out.push((r.col + k, String::new()));
        } else if gap == 1 {
            out.last_mut().unwrap().1.push(' ');
        }
        out.last_mut().unwrap().1.push(c);
        gap = 0;
    }
    out
}
fn key(s: &str) -> bool {
    let one = s.len() == 1 && s.as_bytes()[0].is_ascii_uppercase();
    one || matches!(
        s,
        "CLICK" | "RIGHT CLICK" | "WASD" | "SPACE" | "WHEEL" | "ENTER" | "ESC" | "BKSP" | "1-6" | "SPACE C" | "SPACE / C" | "Q / E"
    )
}
pub struct Painter {
    fonts: Type,
    pub pages: Vec<u32>,
    old: Vec<Vec<u32>>,
    /// The visor as it was last drawn, what it was drawn from, and its pixels.
    canvas: Canvas,
    from: (Vec<u32>, String),
    pub seen: Vec<u32>,
}
impl Painter {
    pub fn new(w: u32, h: u32) -> Self {
        let mut p = Self {
            fonts: Type::new(),
            canvas: Canvas::new(w as usize, h as usize, [0.; 4]),
            from: Default::default(),
            seen: vec![0; (w * h) as usize],
            pages: vec![0; PAGE_WORDS],
            old: vec![vec![]; PAGES],
        };
        // Letters for the names on the screens at the helm.
        for c in 33..127u8 {
            let mut one = Canvas::new(LETTER, LETTER, [0.; 4]);
            let face = Face::Text;
            one.text(&mut p.fonts, face, &(c as char).to_string(), 21., 12., 12., Align::Middle, [1.; 4]);
            let at = PAGES * PAGE_W * PAGE_H + (c as usize - 32) * LETTER * LETTER;
            for (k, px) in one.px.iter().enumerate() {
                p.pages[at + k] = (px[3] * 255.) as u32;
            }
        }
        p
    }
    /// Redo the consoles that have changed. Gives the number of each.
    pub fn consoles(&mut self, hud: &[u32]) -> Vec<usize> {
        let mut changed = Vec::new();
        for k in 0..PAGES {
            let (text, picture) = if k < 6 {
                let at = 5856 + k * 768;
                let p = if k == 4 { hud.get(10744..10744 + 55296) } else { None };
                (hud.get(at..at + 768), p)
            } else {
                let at = 66040 + (k - 6) * 56064;
                (hud.get(at..at + 768), hud.get(at + 768..at + 56064))
            };
            let Some(text) = text else { continue };
            let mut now = text.to_vec();
            now.extend(picture.unwrap_or(&[]));
            if now == self.old[k] {
                continue;
            }
            let c = self.console(text, picture);
            let at = k * PAGE_W * PAGE_H;
            for (to, w) in self.pages[at..at + PAGE_W * PAGE_H].iter_mut().zip(c.words()) {
                *to = w;
            }
            self.old[k] = now;
            changed.push(k);
        }
        changed
    }
    fn console(&mut self, text: &[u32], picture: Option<&[u32]>) -> Canvas {
        let t = theme();
        let mut c = Canvas::new(PAGE_W, PAGE_H, t.glass);
        const S: f32 = 20.;
        // Faint lines of the tube.
        for y in (0..PAGE_H).step_by(3) {
            c.rect(Box2 { x: 0., y: y as f32, w: PAGE_W as f32, h: 1. }, 0., [0., 0., 0., 0.35]);
        }
        if let Some(p) = picture {
            for y in 0..PAGE_H {
                for x in 0..PAGE_W {
                    let k = y * 576 / PAGE_H * 768 + x * 768 / PAGE_W;
                    let v = p[k / 8] >> (4 * (k % 8)) & 15;
                    if v & 7 > 0 {
                        let l = (v & 7) as f32 / 7.;
                        let ink = if v > 7 { t.bad } else { t.on };
                        c.put(x as i32, y as i32, ink, l * l);
                    }
                }
            }
        }
        for r in runs(text, 32) {
            if r.text.trim().is_empty() && r.style < 3 {
                continue;
            }
            let b = Box2 {
                x: r.col as f32 * S,
                y: r.row as f32 * S,
                w: r.text.len() as f32 * S,
                h: S,
            };
            let mid = b.y + S * 0.5;
            let head = r.row == 0 && r.style == 3;
            let (plate, ink) = match r.style {
                // Black letters need a duller glow around them.
                3 => {
                    let [r, g, b, a] = t.on;
                    (Some([r * 0.74, g * 0.74, b * 0.74, a]), t.on_text)
                }
                2 => (None, t.bad),
                4 => (Some(t.row), t.text),
                5 => (Some(t.bad), t.bad_text),
                _ => (None, t.text),
            };
            let inner = Box2 { x: b.x + 6., y: b.y + 0.75, w: b.w - 12., h: S - 1.5 };
            if let Some(p) = plate {
                c.rect(inner, 0., p);
            }
            let face = if head { Face::Head } else { Face::Text };
            let px = if head { 15. } else { 17. };
            self.set(&mut c, &r, [S, 0., 12.], mid, face, px, ink, PAGE_W as f32 - 14., 32);
        }
        c
    }
    /// The pieces of a line in their columns, with the last one against the right
    /// edge. A state in brackets becomes a switch.
    #[allow(clippy::too_many_arguments)]
    fn set(&mut self, c: &mut Canvas, r: &Run, [cell, left, pad]: [f32; 3], mid: f32, f: Face, px: f32, ink: Rgba, right: f32, wide: usize) {
        let t = theme();
        let mut parts = pieces(r);
        if matches!(f, Face::Head | Face::Bold) {
            parts.retain(|p| p.1 != "/");
        }
        let n = parts.len();
        let mut free = 0f32;
        // A name stands right beside its switch.
        let mut beside = None;
        for (k, (col, s)) in parts.iter().enumerate() {
            let end = col + s.len();
            let x = (left + *col as f32 * cell).max(left + pad).max(free);
            let x = beside.take().unwrap_or(x);
            let on = match s.as_str() {
                "[ ON]" => Some(1.),
                "[OFF]" => Some(0.),
                "[ISO]" => Some(0.5),
                _ => None,
            };
            if let Some(on) = on {
                let b = Box2 { x: left + pad + 6., y: mid - px * 0.36, w: px * 1.7, h: px * 0.72 };
                c.rect(b, 0., if on > 0. { ink } else { [ink[0], ink[1], ink[2], 0.35] });
                let knob = Box2 { x: b.x + 2. + on * (b.w - b.h), y: b.y + 2., w: b.h - 4., h: b.h - 4. };
                c.rect(knob, 0., t.glass);
                beside = Some(b.x + b.w + px * 0.8);
                continue;
            }
            if k + 1 == n && k > 0 && end + 12 >= wide {
                c.text(&mut self.fonts, f, s, px, right, mid, Align::Right, ink);
            } else {
                free = x + c.text(&mut self.fonts, f, s, px, x, mid, Align::Left, ink) + px * 0.5;
            }
        }
    }
    pub fn size(&self) -> [u32; 2] {
        [self.canvas.w as u32, self.canvas.h as u32]
    }
    pub fn resize(&mut self, [w, h]: [u32; 2]) {
        self.canvas = Canvas::new(w as usize, h as usize, [0.; 4]);
        self.from = Default::default();
        self.seen = vec![0; (w * h) as usize];
    }
    /// Draw the visor into `seen`. Gives the pixels that are new, and nothing at all
    /// if what it shows is the same as before, since there can be millions of them.
    pub fn visor(&mut self, hud: &[u32], s: &Sim, yard: bool, overlay: bool) -> Vec<std::ops::Range<usize>> {
        let rest = (
            (yard, overlay, s.mode, s.design.is_some(), s.tool, s.belt),
            s.back.map(|p| p.spec().name.clone()),
            // As finely as the gauges show it.
            (s.ship.fuel() / s.ship.tankage().max(0.001) * 200.) as i32,
            (s.coolant * 4.) as i32,
        );
        let from = (hud[256..5856].to_vec(), format!("{rest:?}"));
        if from == self.from {
            return Vec::new();
        }
        self.from = from;
        let mut c = std::mem::replace(&mut self.canvas, Canvas::new(0, 0, [0.; 4]));
        let before = c.used.clone();
        c.wipe();
        self.lay_out(&mut c, hud, s, yard, overlay);
        let mut new: Vec<std::ops::Range<usize>> = Vec::new();
        for y in 0..c.h {
            let mut changed = false;
            for span in c.spans(y, c.used[y] | before[y]) {
                for k in span {
                    let now = pack(&c.px[k]);
                    changed |= self.seen[k] != now;
                    self.seen[k] = now;
                }
            }
            let row = y * c.w..(y + 1) * c.w;
            match new.last_mut() {
                Some(last) if changed && last.end == row.start => last.end = row.end,
                _ if changed => new.push(row),
                _ => {}
            }
        }
        self.canvas = c;
        new
    }
    fn lay_out(&mut self, c: &mut Canvas, hud: &[u32], s: &Sim, yard: bool, overlay: bool) {
        let (w, h) = (c.w, c.h);
        // Everything is laid out for 1600 by 900.
        let u = h as f32 / 900.;
        let t = theme();
        let mut all = runs(&hud[257..256 + 5600].iter().copied().fold(vec![0u32], |mut v, c| { v.push(c); v }), 100);
        let aim = hud[256] == 1;
        // The card over a trip.
        all.retain(|r| {
            if r.style == 7 {
                let y = r.row as f32 * h as f32 / 56.;
                c.rect(Box2 { x: 0., y, w: w as f32, h: h as f32 / 56. + 1. }, 0., [t.glass[0] * 0.5, t.glass[1] * 0.5, t.glass[2] * 0.5, 1.]);
            }
            r.style != 7 && !r.text.trim().is_empty()
        });
        let pitch = h as f32 / 56.;
        let cell = w as f32 / 100.;
        if yard {
            self.yard(c, &all, u, cell, pitch);
            return;
        }
        if !overlay {
            return;
        }
        let walking = s.mode == Mode::Suit && aim;
        // Gauges stand in for these lines.
        let gauges = aim && s.design.is_some() && all.iter().any(|r| r.row == 4 && r.text.starts_with(" FUEL"));
        all.retain(|r| !(gauges && r.row == 4 && r.text.starts_with(" FUEL")));
        if walking {
            all.retain(|r| r.row != 54);
        }
        let mut low: Vec<Run> = Vec::new();
        for r in &all {
            let n = r.text.len();
            let (from, to) = (r.col, r.col + n);
            let y = (r.row as f32 + 0.5) * pitch;
            if from <= 3 && r.row >= 45 && walking {
                low.push(r.clone());
            } else if from <= 3 {
                // Beside the gauges, not behind them.
                let x = if gauges && r.row < 6 { 390. } else { 30. };
                self.plate(c, r, x * u, y, Align::Left, u);
            } else if to >= 97 {
                self.plate(c, r, w as f32 - 30. * u, y, Align::Right, u);
            } else if ((from + to) as f32 * 0.5 - 50.).abs() <= 1. || r.row > 41 || r.row < 3 {
                let x = if from < 20 { 30. * u } else if to > 80 { w as f32 - 30. * u } else { w as f32 * 0.5 };
                let al = if from < 20 { Align::Left } else if to > 80 { Align::Right } else { Align::Middle };
                self.plate(c, r, x, y, al, u);
            } else {
                self.tag(c, r, (from + to) as f32 * 0.5 * cell, y, u);
            }
        }
        if walking {
            // Lines at the lower left stand on the belt.
            let mut y = h as f32 - 104. * u;
            low.sort_by_key(|r| std::cmp::Reverse(r.row));
            for r in &low {
                self.plate(c, r, 30. * u, y, Align::Left, u);
                y -= 33. * u;
            }
            self.belt(c, s, u);
        }
        if gauges {
            let fuel = s.ship.fuel() / s.ship.tankage().max(0.001);
            self.gauge(c, 0, "FUEL", fuel, &format!("{:.0}", fuel * 100.), fuel < 0.1, u);
            let hot = s.coolant;
            self.gauge(c, 1, "COOLANT", hot / 120., &format!("{hot:.0}"), hot > 90., u);
        }
        if aim {
            self.crosshair(c, u);
        }
    }
    fn crosshair(&mut self, c: &mut Canvas, u: f32) {
        let (x, y) = (c.w as f32 * 0.5, c.h as f32 * 0.5);
        let t = theme();
        for sx in [-1., 1.] {
            let e = x + sx * 13. * u;
            c.line([e, y - 7. * u], [e, y + 7. * u], 1.8 * u, t.on);
            c.line([e, y - 7. * u], [e - sx * 4. * u, y - 7. * u], 1.8 * u, t.on);
            c.line([e, y + 7. * u], [e - sx * 4. * u, y + 7. * u], 1.8 * u, t.on);
        }
        c.rect(Box2 { x: x - 1.5 * u, y: y - 1.5 * u, w: 3. * u, h: 3. * u }, 0., t.on);
    }
    /// The background of a line. Gives the color of its text.
    fn back(&mut self, c: &mut Canvas, b: Box2, style: u32, u: f32) -> Rgba {
        let t = theme();
        let (fill, ink) = match style {
            2 | 5 => (t.bad, t.bad_text),
            3 => (t.on, t.on_text),
            4 => (t.plate, t.soft),
            _ => (t.plate, t.text),
        };
        c.rect(b, 0., fill);
        if style != 3 && style != 2 {
            c.rect(Box2 { w: 4. * u, ..b }, 0., t.dim);
        }
        ink
    }
    /// Cap of a key, `x` being its left side. Gives how wide it is.
    fn cap(&mut self, c: &mut Canvas, s: &str, x: f32, mid: f32, px: f32, ink: Rgba, u: f32) -> f32 {
        let wide = self.fonts.width(Face::Bold, s, px * 0.78);
        let b = Box2 { x, y: mid - 10. * u, w: (wide + 11. * u).max(20. * u), h: 20. * u };
        c.frame(b, 0., 1.5 * u, ink);
        let inside = [ink[0], ink[1], ink[2], 1.];
        c.text(&mut self.fonts, Face::Bold, s, px * 0.78, b.x + b.w * 0.5, mid, Align::Middle, inside);
        b.w
    }
    fn plate(&mut self, c: &mut Canvas, r: &Run, x: f32, mid: f32, al: Align, u: f32) {
        let parts = pieces(r);
        // Many keys in a row are a legend, which is set small and quiet.
        let long = r.text.len() > 60;
        let px = if long { 16. } else { 19. } * u;
        let (pad, gap) = (13. * u, if long { 12. } else { 10. } * u);
        // A key starts a piece of its own, or a longer one.
        let mut bits: Vec<(bool, String)> = Vec::new();
        for (_, s) in parts {
            let first = s.split(' ').next().unwrap_or("");
            if s == "/" {
                bits.push((false, "/".into()));
            } else if let Some(k) = ["RIGHT CLICK ", "UP / DOWN ", "DRAG "].iter().find(|k| long && s.starts_with(**k)) {
                bits.push((true, k.trim().to_owned()));
                bits.push((false, s[k.len()..].to_owned()));
            } else if key(&s) {
                bits.push((true, s));
            } else if (key(first) || first == "1-6") && s.len() > first.len() && first != "A" && !s.starts_with("CLICK TO") {
                bits.push((true, first.to_owned()));
                bits.push((false, s[first.len() + 1..].to_owned()));
            } else {
                bits.push((false, s));
            }
        }
        let face = if r.style == 3 && !long { Face::Bold } else { Face::Clean };
        let size = if face == Face::Bold { px * 0.92 } else { px };
        let mut wide = pad * 2. - gap;
        for (cap, s) in &bits {
            wide += gap + if *cap {
                (self.fonts.width(Face::Bold, s, px * 0.78) + 11. * u).max(20. * u)
            } else {
                self.fonts.width(face, s, size)
            };
        }
        let x = match al {
            Align::Left => x,
            Align::Middle => x - wide * 0.5,
            Align::Right => x - wide,
        };
        let b = Box2 { x: x.round(), y: (mid - 14. * u).round(), w: wide, h: 28. * u };
        let ink = self.back(c, b, r.style, u);
        let mut at = b.x + pad;
        for (cap, s) in &bits {
            at += gap + if *cap {
                self.cap(c, s, at, b.y + b.h * 0.5, px, ink, u)
            } else {
                c.text(&mut self.fonts, face, s, size, at, b.y + b.h * 0.5, Align::Left, ink)
            };
        }
    }
    /// The name of something out there, over a pointer to it.
    fn tag(&mut self, c: &mut Canvas, r: &Run, x: f32, mid: f32, u: f32) {
        let t = theme();
        let text = r.text.trim();
        // The distance goes in a color of its own.
        let split = text.len() > 2 && text.ends_with(" M");
        let (name, far) = match text[..text.len() - if split { 2 } else { 0 }].rsplit_once(' ') {
            Some((n, d)) if split => (n.trim(), format!("{d} m")),
            _ => (text, String::new()),
        };
        let px = 17. * u;
        let (a, b) = (self.fonts.width(Face::Bold, name, px * 0.9), self.fonts.width(Face::Clean, &far, px));
        let gap = if far.is_empty() { 0. } else { 14. * u };
        let wide = a + b + gap + 24. * u;
        let x = x.clamp(wide * 0.5 + 8. * u, c.w as f32 - wide * 0.5 - 8. * u);
        let y = mid - 16. * u;
        let plate = Box2 { x: (x - wide * 0.5).round(), y: (y - 14. * u).round(), w: wide, h: 28. * u };
        let line = t.on;
        c.line([x, plate.y + plate.h], [x, mid + 14. * u], 2. * u, line);
        c.arc([x, mid + 16. * u], 0.1, 7. * u, 0., 1., line);
        let ink = self.back(c, plate, if r.style == 2 { 2 } else { 1 }, u);
        let m = plate.y + plate.h * 0.5;
        c.text(&mut self.fonts, Face::Bold, name, px * 0.9, plate.x + 12. * u, m, Align::Left, ink);
        let quiet = if r.style == 2 { ink } else { t.soft };
        c.text(&mut self.fonts, Face::Clean, &far, px, plate.x + wide - 12. * u, m, Align::Right, quiet);
    }
    /// Hands, both loops of the belt and the back.
    fn belt(&mut self, c: &mut Canvas, s: &Sim, u: f32) {
        let t = theme();
        let name = |k: Option<Tool>| k.map_or("", crate::hud::tool_name);
        let slots = [
            ("HANDS".to_owned(), s.tool == Tool::Hands),
            (name(s.belt[0]).to_owned(), s.belt[0] == Some(s.tool)),
            (name(s.belt[1]).to_owned(), s.belt[1] == Some(s.tool)),
            (s.back.map_or(String::new(), |p| p.spec().name.to_string()), false),
        ];
        let (w, h) = (128. * u, 46. * u);
        for (k, (name, on)) in slots.iter().enumerate() {
            let b = Box2 { x: (30. * u + k as f32 * (w + 9. * u)).round(), y: (c.h as f32 - 76. * u).round(), w, h };
            let empty = name.is_empty();
            let (fill, ink) = match (on, empty) {
                (true, _) => (t.on, t.on_text),
                (_, true) => ([t.plate[0], t.plate[1], t.plate[2], t.plate[3] * 0.55], t.soft),
                _ => (t.plate, t.text),
            };
            c.rect(b, 0., fill);
            c.frame(b, 0., 1.6 * u, if *on { t.on } else { t.dim });
            let number = (k + 1).to_string();
            let m = b.y + h * 0.5;
            c.text(&mut self.fonts, Face::Bold, &number, 15. * u, b.x + 11. * u, b.y + 14. * u, Align::Left, ink);
            // Long names are squeezed in.
            let room = w - 22. * u;
            let wide = self.fonts.width(Face::Clean, name, 18. * u);
            let px = 18. * u * (room / wide.max(1.)).min(1.);
            c.text(&mut self.fonts, Face::Clean, name, px, b.x + w - 11. * u, m + 9. * u, Align::Right, ink);
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn gauge(&mut self, c: &mut Canvas, k: usize, name: &str, part: f32, value: &str, bad: bool, u: f32) {
        let t = theme();
        let part = part.clamp(0., 1.);
        let hot = if bad { t.bad } else { t.on };
        let unit = if k == 0 { "%" } else { "C" };
        // A bar of blocks.
        let b = Box2 { x: 30. * u, y: (28. + 34. * k as f32) * u, w: 348. * u, h: 29. * u };
        c.rect(b, 0., t.plate);
        c.rect(Box2 { w: 4. * u, ..b }, 0., t.dim);
        let m = b.y + b.h * 0.5;
        c.text(&mut self.fonts, Face::Clean, name, 19. * u, b.x + 14. * u, m, Align::Left, t.text);
        for n in 0..20 {
            let lit = (n as f32) < part * 20.;
            let x = b.x + 108. * u + n as f32 * 8.6 * u;
            let ink = if lit { hot } else { [t.dim[0], t.dim[1], t.dim[2], 0.25] };
            c.rect(Box2 { x, y: b.y + 7. * u, w: 6.2 * u, h: 15. * u }, 0., ink);
        }
        c.text(&mut self.fonts, Face::Clean, &format!("{value} {unit}"), 19. * u, b.x + b.w - 10. * u, m, Align::Right, t.text);
    }
    /// The shipyard: lists that belong together go on one sheet.
    fn yard(&mut self, c: &mut Canvas, all: &[Run], u: f32, cell: f32, pitch: f32) {
        let t = theme();
        let mut left: Vec<&Run> = all.iter().collect();
        while !left.is_empty() {
            let first = left[0];
            let mut block = vec![first];
            for r in &left[1..] {
                let last = block[block.len() - 1];
                if r.col == first.col && r.text.len() == first.text.len() && r.row == last.row + 1 {
                    block.push(r);
                }
            }
            if block.len() < 3 {
                let r = first;
                let y = (r.row as f32 + 0.5) * pitch;
                if r.row == 2 && r.col < 20 {
                    let head = "SHIPYARD";
                    let px = 30. * u;
                    c.text(&mut self.fonts, Face::Head, head, px, 34. * u, y, Align::Left, t.on);
                } else if r.row >= 48 {
                    self.plate(c, r, c.w as f32 * 0.5, y, Align::Middle, u);
                } else {
                    self.plate(c, r, r.col as f32 * cell, y, Align::Left, u);
                }
                left.remove(0);
                continue;
            }
            let rows: Vec<(usize, usize)> = block.iter().map(|r| (r.row, r.col)).collect();
            let b = Box2 {
                x: first.col as f32 * cell - 6. * u,
                y: first.row as f32 * pitch - 7. * u,
                w: first.text.len() as f32 * cell + 12. * u,
                h: block.len() as f32 * pitch + 14. * u,
            };
            let sheet = [t.plate[0], t.plate[1], t.plate[2], t.plate[3].max(0.86)];
            c.rect(b, 0., sheet);
            c.frame(b, 0., 1.6 * u, t.dim);
            for r in &block {
                if r.text.trim().is_empty() {
                    continue;
                }
                let y = (r.row as f32 + 0.5) * pitch;
                let bar = Box2 { x: b.x + 5. * u, y: r.row as f32 * pitch, w: b.w - 10. * u, h: pitch };
                let ink = match r.style {
                    2 => {
                        c.rect(bar, 0., t.bad);
                        t.bad_text
                    }
                    3 => {
                        c.rect(bar, 0., t.on);
                        t.on_text
                    }
                    4 => t.soft,
                    _ => t.text,
                };
                let face = if r.style == 1 { Face::Bold } else { Face::Clean };
                let px = if face == Face::Bold { 14. } else { 15. } * u;
                let mut line = (*r).clone();
                line.col = 0;
                let wide = line.text.len();
                self.set(c, &line, [cell, first.col as f32 * cell, 7. * u], y, face, px, ink, b.x + b.w - 14. * u, wide);
            }
            left.retain(|r| !rows.contains(&(r.row, r.col)));
        }
    }
}
