//! The interface of the game. hud.rs keeps writing its grid of
//! letters. This reads the grid back as lines and lists, and sets them in type,
//! with plates, key caps, gauges and a belt of their own. Consoles on the walls are
//! done the same way, a row to a row, so a touch still lands where it should.
use crate::{
    hud::{Deal, Graph, Hud, Kind, Menu, Pause, Tag, BAR, DIM, KEYS, KIND, MIDDLE},
    quads::{Box2, Canvas, Page, Rgba, Sheet},
    styles::{LETTER, PAGES, PAGE_H, PAGE_W},
};
use fontdue::{Font, FontSettings, Metrics};
use nominal::{
    hits::Outcome,
    body::{self, Part},
    meter::{KINDS, SPAN},
    sim::{Mode, Sim, Tool},
};
use std::collections::HashMap;
pub(crate) const fn rgb(c: u32, a: f32) -> Rgba {
    [
        (c >> 16 & 255) as f32 / 255.,
        (c >> 8 & 255) as f32 / 255.,
        (c & 255) as f32 / 255.,
        a,
    ]
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Face {
    /// For consoles, which are old tubes.
    Text,
    Head,
    /// For the visor and the shipyard, which have to be easy to read.
    Clean,
    Bold,
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Align {
    Left,
    Middle,
    Right,
}
pub(crate) struct Type {
    fonts: [Font; 4],
    /// What each font is scaled by, and how far its letters are apart.
    size: [f32; 4],
    space: [f32; 4],
    /// Letters on the sheet, and where. None had no more space.
    seen: HashMap<(usize, char, u32), (Metrics, Option<[u32; 2]>)>,
    sheet: Sheet,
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
            sheet: Sheet::default(),
        }
    }
    fn glyph(&mut self, f: Face, c: char, px: f32) -> &(Metrics, Option<[u32; 2]>) {
        let k = (px * 4.).round() as u32;
        let (font, sheet) = (&self.fonts[f as usize], &mut self.sheet);
        self.seen
            .entry((f as usize, c, k))
            .or_insert_with(|| {
                let (m, bits) = font.rasterize(c, k as f32 / 4.);
                (m, sheet.add(&m, bits))
            })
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
    pub(crate) fn width(&mut self, f: Face, text: &str, px: f32) -> f32 {
        let (px, gap) = (px * self.size[f as usize], px * self.space[f as usize]);
        let sum: f32 = text.chars().map(|c| self.advance(f, c, px).0 + gap).sum();
        (sum - gap).max(0.)
    }
}
impl Canvas {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text(&mut self, t: &mut Type, f: Face, s: &str, px: f32, x: f32, mid: f32, al: Align, c: Rgba) -> f32 {
        let wide = t.width(f, s, px);
        let mut x = match al {
            Align::Left => x,
            Align::Middle => x - wide * 0.5,
            Align::Right => x - wide,
        };
        let (size, gap) = (px * t.size[f as usize], px * t.space[f as usize]);
        let tall = t.glyph(f, 'H', size).0.height as f32;
        let base = mid + tall * 0.5;
        let base = if self.loose { base } else { base.round() };
        for ch in s.chars() {
            let (step, inset) = t.advance(f, ch, size);
            let (m, place) = t.glyph(f, ch, size);
            let at = [x + inset + m.xmin as f32, base - m.ymin as f32 - m.height as f32];
            if let Some(place) = place.filter(|_| m.width > 0) {
                self.letter(at, m, place, c);
            }
            x += step + gap;
        }
        wide
    }
    /// Where the edge of a plate goes.
    fn snap(&self, v: f32) -> f32 {
        if self.loose {
            v
        } else {
            v.round()
        }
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
    if !crate::styles::styled() {
        // Next to the letters of the classic look, which display.wgsl draws.
        return Theme {
            plate: rgb(0x050C12, 0.82),
            text: rgb(0xE0F0F7, 1.),
            dim: rgb(0x94BADB, 1.),
            soft: rgb(0x94BADB, 1.),
            on: rgb(0x6BFFD1, 1.),
            on_text: rgb(0x050C12, 1.),
            bad: rgb(0xFF8238, 1.),
            bad_text: rgb(0x050C12, 1.),
            glass: rgb(0x050C12, 1.),
            row: rgb(0x0A1822, 1.),
        };
    }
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
/// For nominal::meter::KINDS. They are darker than they look, since the glass glows.
fn kinds() -> [Rgba; KINDS.len()] {
    [0x2A74C8, 0xC9541A, 0x008A78, 0xC48A00, 0xC03A78, 0x0A8C1E, 0x6A4CE2, 0x64686E].map(|c| rgb(c, 1.))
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
        "ALT" | "CLICK" | "RIGHT CLICK" | "WASD" | "SPACE" | "WHEEL" | "ENTER" | "ESC" | "BKSP" | "5" | "6" | "1-6" | "SPACE C" | "SPACE / C" | "Q / E"
    )
}
/// Something on the visor that comes and goes, such as what a click would do.
struct Live {
    /// Its words without the numbers, which may change, and the side it lines up with.
    key: String,
    run: Run,
    x: f32,
    y: f32,
    al: Align,
    /// Seconds since it came, and since it was last wanted.
    age: f32,
    gone: f32,
}
/// Seconds until all of its blocks are in place, until they are gone again, and until it
/// would come in anew. What blinks is never gone for that long.
const BUILD: f32 = 0.3;
const TASK: &str = "task";
/// Before the names of things out there.
const TAG: &str = "@";
/// How large the names of what is out there are.
const TAG_SIZE: f32 = 19.;
const LEAVE: f32 = 0.15;
/// Whether a line is something that somebody says, below the middle.
fn spoken(r: &Run) -> bool {
    r.style == 1 && r.row > 41
}
const FORGET: f32 = 0.45;
/// How much of a block is there, from 0 to 1. They start at the upper left.
fn block(age: f32, along: f32) -> f32 {
    ((age - (BUILD - 0.1) * along) / 0.1).clamp(0., 1.)
}
/// When it is the turn of each step along the way: two forward, one back.
fn turn(step: usize) -> usize {
    step / 3 * 3 + [0, 2, 1][step % 3]
}
pub struct Painter {
    pub(crate) fonts: Type,
    live: Vec<Live>,
    /// Seconds since what is being drawn came, and whether it is on its way out.
    moment: Option<(f32, bool)>,
    /// Whether it is set in the letters of the consoles.
    dotted: bool,
    /// Bars and the next task, and seconds since they came.
    ages: Vec<(String, f32)>,
    goal: String,
    /// What each console showed last.
    old: Vec<Vec<u32>>,
    vitals: Vitals,
    /// What is being said on the radio.
    pub(crate) line: crate::portrait::Line,
    /// As in Hud.
    said: Option<(usize, usize)>,
}
/// The figure of the crew member at the top left. It only comes up when it matters.
#[derive(Default)]
struct Vitals {
    /// How much of it is there, 0 to 1, and seconds until it may leave.
    show: f32,
    stay: f32,
    /// What was left of each part last time, and how recently it was hit.
    was: [f32; 6],
    hit: [f32; 6],
}
/// Seconds that the figure takes to come up and to fade, and that it lingers.
const COME: f32 = 0.18;
const FADE: f32 = 1.2;
const LINGER: f32 = 4.;
/// Seconds that a part flashes after a hit, and the least loss that counts as one.
const FLASH: f32 = 0.7;
const HIT: f32 = 0.01;
/// How far other things move over for the figure.
const ASIDE: f32 = 122.;
impl Vitals {
    /// Whether there is a reason to look at it: a wound, something that hurts right
    /// now, or being out where that happens.
    fn wanted(s: &Sim) -> bool {
        let h = &s.crew.health;
        let hurts = h.pain > 0.02 || h.bare || h.burning || h.strain > 0.15 || h.daze > 0.05;
        let out = s.mode == Mode::Suit && s.bay().is_none() && !s.on_bridge();
        !h.whole() || hurts || s.crew.lost || out
    }
    /// `dt` is None for a picture, where nothing moves.
    fn step(&mut self, s: &Sim, dt: Option<f32>) {
        let now = s.crew.health.parts;
        let wanted = Self::wanted(s);
        let Some(dt) = dt else {
            *self = Self { show: wanted as u8 as f32, stay: 0., was: now, hit: [0.; 6] };
            return;
        };
        for k in 0..6 {
            self.hit[k] = match self.was[k] - now[k] > HIT {
                true => 1.,
                false => (self.hit[k] - dt / FLASH).max(0.),
            };
        }
        self.was = now;
        self.stay = if wanted { LINGER } else { (self.stay - dt).max(0.) };
        self.show = match self.stay > 0. {
            true => self.show + dt / COME,
            false => self.show - dt / FADE,
        }
        .clamp(0., 1.);
    }
}
impl Painter {
    pub fn new() -> Self {
        crate::portrait::models();
        Self { fonts: Type::new(), live: Vec::new(), moment: None, dotted: false, ages: Vec::new(), goal: String::new(), old: vec![vec![]; PAGES], vitals: Vitals::default(), line: Default::default(), said: None }
    }
    /// Letters for the names on the screens at the helm, LETTER dots a side.
    pub fn shapes(&self) -> Vec<u32> {
        let font = &self.fonts.fonts[Face::Text as usize];
        let px = 21. / 24. * LETTER as f32 * self.fonts.size[Face::Text as usize];
        let base = (LETTER + font.metrics('H', px).height) as i32 / 2;
        let mut all = vec![0; 96 * LETTER * LETTER];
        for c in 33..127u8 {
            let (m, bits) = font.rasterize(c as char, px);
            let left = ((LETTER as f32 - m.advance_width) * 0.5).round() as i32 + m.xmin;
            let top = base - m.ymin - m.height as i32;
            for (k, v) in bits.iter().enumerate() {
                let (x, y) = (left + (k % m.width) as i32, top + (k / m.width) as i32);
                let inside = 0..LETTER as i32;
                if inside.contains(&x) && inside.contains(&y) {
                    all[(c as usize - 32) * LETTER * LETTER + y as usize * LETTER + x as usize] = *v as u32;
                }
            }
        }
        all
    }
    pub fn sheet(&mut self) -> &mut Sheet {
        &mut self.fonts.sheet
    }
    /// Letters of sizes that are no longer in use go when space runs low.
    pub fn tidy(&mut self) {
        if self.fonts.sheet.crowded() {
            self.fonts.seen.clear();
            self.fonts.sheet = Sheet::default();
        }
    }
    /// Consoles that have changed.
    /// `chart` is whether the glass of a sensor station is aboard, which chart.rs draws. The
    /// shop has a list there.
    pub fn consoles(&mut self, hud: &[u32], graph: Option<&Graph>, deals: &[Deal], chart: bool) -> Vec<Page> {
        if chart {
            self.old[4].clear();
        }
        let mut changed = Vec::new();
        // Those between are pages of the sensor station. See chart.rs.
        for k in (0..PAGES).filter(|k| !(chart && *k == 4 || (6..10).contains(k))) {
            let at = if k < 6 { 5856 + k * 768 } else { 13816 + (k - 10) * 768 };
            let Some(text) = hud.get(at..at + 768) else { continue };
            let graph = graph.filter(|_| k == 1);
            let mut now = text.to_vec();
            if let Some(g) = graph {
                now.push(g.most.to_bits());
                now.extend(g.past.iter().flatten().map(|v| v.to_bits()));
            }
            // The same for the contracts, which are on the third.
            let deals = if k == 2 { deals } else { &[] };
            for d in deals {
                now.extend([d.pays.to_bits(), d.mine as u32, d.hunt as u32]);
                now.extend([&d.title, &d.what, &d.faction].into_iter().flat_map(|t| t.bytes().chain([0])).map(u32::from));
            }
            if self.old[k] == now {
                continue;
            }
            let mut c = self.console(text, graph);
            if !deals.is_empty() {
                self.deals(&mut c, deals);
            }
            let quads = c.quads;
            self.old[k] = now;
            changed.push(Page { k, quads, scene: None });
        }
        changed
    }
    fn console(&mut self, text: &[u32], graph: Option<&Graph>) -> Canvas {
        let t = theme();
        let (w, h) = (PAGE_W as f32, PAGE_H as f32);
        let mut c = Canvas::new(w, h);
        // It is laid out for letters of 20 dots.
        let u = w / 640.;
        let s = 20. * u;
        let all = Box2 { x: 0., y: 0., w, h };
        c.rect(all, 0., t.glass);
        // Faint lines of the tube.
        c.stripes(all, 3. * u, 1. / 3., [0., 0., 0., 0.35]);
        let all = runs(text, 32);
        for (k, r) in all.iter().enumerate() {
            if r.text.trim().is_empty() && r.style < 3 {
                continue;
            }
            let b = Box2 {
                x: r.col as f32 * s,
                y: r.row as f32 * s,
                w: r.text.len() as f32 * s,
                h: s,
            };
            let mid = b.y + s * 0.5;
            // Whether something works, in a box of its own at the end of its line.
            if (MIDDLE..BAR).contains(&r.style) {
                let ink = if r.style == MIDDLE { t.text } else { t.bad };
                c.text(&mut self.fonts, Face::Text, r.text.trim(), 17. * u, b.x + b.w * 0.5, mid, Align::Middle, ink);
                continue;
            }
            if (BAR..DIM).contains(&r.style) || r.style >= KIND {
                let kind = r.style >= KIND;
                let ink = match r.style {
                    BAR => t.on,
                    k if k >= KIND => kinds()[(k - KIND) as usize % KINDS.len()],
                    _ => t.bad,
                };
                if r.text == "#" {
                    c.rect(Box2 { x: b.x + 5. * u, y: mid - 6. * u, w: 12. * u, h: 12. * u }, 0., ink);
                    continue;
                }
                let track = if kind { 0. } else { 0.16 };
                if kind {
                    // The rest of its line is on both sides.
                    c.rect(Box2 { x: b.x - 6. * u, y: b.y + 0.75 * u, w: b.w + 12. * u, h: s - 1.5 * u }, 0., t.row);
                }
                let text = r.text.trim();
                let full: f32 = text.chars().map(|c| if c == '=' { 1. } else { c.to_digit(10).map_or(0., |d| d as f32 * 0.1) }).sum();
                let wide = text.len() as f32 * s;
                let b = Box2 { x: b.x + (b.w - wide) * 0.5, y: mid - 5. * u, w: wide, h: 10. * u };
                c.rect(b, 0., [ink[0], ink[1], ink[2], track]);
                c.rect(Box2 { w: full * s, ..b }, 0., ink);
                continue;
            }
            if (6..=8).contains(&r.style) {
                let (fill, ink) = match r.style {
                    6 => (rgb(0xA6FF14, 1.), rgb(0x000000, 1.)),
                    7 => (rgb(0x3E4146, 1.), rgb(0xFFFFFF, 1.)),
                    _ => (rgb(0xE0101A, 1.), rgb(0xFFFFFF, 1.)),
                };
                let b = Box2 { x: b.x, y: b.y + 0.75 * u, w: b.w - 6. * u, h: s - 1.5 * u };
                c.rect(b, 0., fill);
                c.text(&mut self.fonts, Face::Text, r.text.trim(), 18. * u, b.x + b.w * 0.5, mid, Align::Middle, ink);
                continue;
            }
            let boxed = all.get(k + 1).is_some_and(|n| n.row == r.row && (6..=8).contains(&n.style));
            let right = if boxed { b.x + b.w - 14. * u } else { w - 14. * u };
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
                DIM => (Some(t.row), t.dim),
                _ => (None, t.text),
            };
            let inner = Box2 { x: b.x + 6. * u, y: b.y + 0.75 * u, w: b.w - 12. * u, h: s - 1.5 * u };
            if let Some(p) = plate {
                c.rect(inner, 0., p);
            }
            let face = if head { Face::Head } else { Face::Text };
            let px = if head { 15. } else { 17. } * u;
            let barred = k > 0 && all[k - 1].row == r.row && all[k - 1].style >= KIND && matches!(r.style, 4 | DIM);
            if (boxed || barred) && r.col > 0 {
                c.text(&mut self.fonts, face, r.text.trim(), px, right, mid, Align::Right, ink);
                continue;
            }
            self.set(&mut c, r, [s, 0., 12. * u], mid, face, px, ink, right, 32);
        }
        if let Some(g) = graph {
            self.graph(&mut c, g, u);
        }
        c
    }
    /// The contracts of a station as a table, in the rows that Sim::touch_station knows.
    fn deals(&mut self, c: &mut Canvas, all: &[Deal]) {
        let (t, u) = (theme(), c.w / 640.);
        let (first, rows) = nominal::station::BOARD;
        let (title, who, pay) = (20. * u, 372. * u, c.w - 14. * u);
        let top = first as f32 * 20. * u;
        let head = top - 11. * u;
        for (name, x, al) in [("CONTRACT", title, Align::Left), ("FACTION", who, Align::Left), ("PAYS", pay, Align::Right)] {
            c.text(&mut self.fonts, Face::Head, name, 12. * u, x, head, al, t.dim);
        }
        let end = top + (all.len() * rows) as f32 * 20. * u - 8. * u;
        for x in [who - 16. * u, 528. * u] {
            c.rect(Box2 { x, y: head - 7. * u, w: 1.5 * u, h: end - head + 7. * u }, 0., [t.dim[0], t.dim[1], t.dim[2], 0.4]);
        }
        for (k, d) in all.iter().enumerate() {
            let y = top + (k * rows) as f32 * 20. * u;
            let (fill, ink) = match (d.mine, d.hunt) {
                (true, _) => (t.on, t.on_text),
                (_, true) => (t.bad, t.bad_text),
                _ => (t.row, t.text),
            };
            let b = Box2 { x: 6. * u, y: y + u, w: c.w - 12. * u, h: 23. * u };
            c.rect(b, 0., fill);
            let (mid, px) = (b.y + b.h * 0.5, 17. * u);
            let name = if d.mine { format!(">> {}", d.title) } else { d.title.clone() };
            c.text(&mut self.fonts, Face::Text, &name, px, title, mid, Align::Left, ink);
            c.text(&mut self.fonts, Face::Text, &d.faction, px, who, mid, Align::Left, ink);
            c.text(&mut self.fonts, Face::Text, &format!("{:.0} CR", d.pays), px, pay, mid, Align::Right, ink);
            c.text(&mut self.fonts, Face::Text, &d.what, 16. * u, title, y + 36. * u, Align::Left, t.dim);
        }
    }
    /// What was drawn in the last minute, as a column for each second with every kind of
    /// equipment on top of the others, and a line along the top for all of it.
    fn graph(&mut self, c: &mut Canvas, g: &Graph, u: f32) {
        let t = theme();
        let all: Vec<f32> = g.past.iter().map(|p| p.iter().sum()).collect();
        let most = all.iter().copied().fold(g.most, f32::max).max(1.) * 1.12;
        let b = Box2 { x: 52. * u, y: 46. * u, w: 572. * u, h: 298. * u };
        let foot = b.y + b.h;
        let high = |mw: f32| foot - mw / most * b.h;
        let step = [1., 2., 5., 10., 20., 50.].into_iter().find(|v| most / v < 5.).unwrap_or(100.);
        for k in 0..=(most / step) as usize {
            let mw = k as f32 * step;
            c.rect(Box2 { x: b.x, y: high(mw) - 0.5 * u, w: b.w, h: u }, 0., [t.dim[0], t.dim[1], t.dim[2], 0.3]);
            c.text(&mut self.fonts, Face::Text, &format!("{mw:.0}"), 15. * u, b.x - 8. * u, high(mw), Align::Right, t.text);
        }
        let wide = b.w / SPAN as f32;
        let at = |k: usize| b.x + b.w - (g.past.len() - k) as f32 * wide;
        for (k, p) in g.past.iter().enumerate() {
            let mut low = foot;
            for (mw, ink) in p.iter().zip(kinds()) {
                let tall = mw / most * b.h;
                if tall > 0.2 * u {
                    // A dark gap to the next, unless there is no room for one.
                    let gap = if tall > 4. * u { 1.5 * u } else { 0. };
                    c.rect(Box2 { x: at(k) + u, y: low - tall + gap, w: wide - 2. * u, h: tall - gap }, 0., ink);
                    low -= tall;
                }
            }
        }
        // Just above the columns, with a dark edge to stand out from them.
        for (half, up, ink) in [(4.5, 2., t.glass), (3., 5., rgb(0xFFF4DC, 1.))] {
            for (k, w) in all.windows(2).enumerate() {
                let point = |k: usize, mw: f32| [at(k) + wide * 0.5, high(mw) - up * u];
                c.line(point(k, w[0]), point(k + 1, w[1]), half * u, ink);
            }
        }
        if g.most > 0. {
            for k in 0..29 {
                c.rect(Box2 { x: b.x + k as f32 * 20. * u, y: high(g.most) - u, w: 11. * u, h: 2. * u }, 0., t.bad);
            }
            let text = format!("CAPACITY {:.0} MW", g.most);
            c.text(&mut self.fonts, Face::Text, &text, 15. * u, b.x + b.w, high(g.most) - 11. * u, Align::Right, t.text);
        }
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
    /// Everything over the view, `size` being that of the picture in the window. `dt` is
    /// the time since the last one, or None for a single picture.
    pub fn visor(&mut self, size: [f32; 2], hud: &Hud, s: &Sim, yard: bool, overlay: bool, dt: Option<f32>) -> Canvas {
        let (words, [w, h]) = (hud.words(), size);
        let mut c = Canvas::new(w, h);
        self.said = hud.said;
        self.vitals.step(s, dt);
        // Everything is laid out for 1600 by 900.
        let u = h / 900.;
        let t = theme();
        let (pitch, cell) = (h / 56., w / 100.);
        if !crate::styles::styled() {
            // The letters come from display.wgsl. This is what does not fit their grid.
            if yard || overlay {
                self.tags(&mut c, &hud.tags, Vec::new(), cell, pitch, dt, u);
            }
            if overlay && !yard && words[256] != 0 {
                // Below the last line of text there.
                self.figure(&mut c, s, [30. * u, 252. * u], u);
            }
            // Only the one in the middle comes from there.
            if let Some([x, y]) = hud.aim.filter(|_| overlay && !yard) {
                self.crosshair(&mut c, [x * w, y * h], u);
            }
            if overlay && !yard {
                self.hits(&mut c, hud, u);
            }
            if overlay && !yard {
                self.lists(&mut c, hud, u);
                if words[256] != 0 && s.mirror.is_none() {
                    self.bars(&mut c, hud, u);
                }
            }
            return c;
        }
        // The first word says whether there is a crosshair.
        let mut grid = words[256..256 + 5600].to_vec();
        grid[0] = 0;
        let mut all = runs(&grid, 100);
        let aim = words[256] != 0;
        let mut covered = false;
        // The card over a trip.
        all.retain(|r| {
            if r.style == 7 {
                covered = true;
                let y = r.row as f32 * pitch;
                c.rect(Box2 { x: 0., y, w, h: pitch + 1. }, 0., [t.glass[0] * 0.5, t.glass[1] * 0.5, t.glass[2] * 0.5, 1.]);
            }
            r.style != 7 && !r.text.trim().is_empty()
        });
        if let Some(m) = &hud.menu {
            self.menu(&mut c, m, u, cell, pitch);
            return c;
        }
        if let Some(p) = &hud.pause {
            self.pause(&mut c, p, u);
            return c;
        }
        if yard {
            self.tags(&mut c, &hud.tags, Vec::new(), cell, pitch, dt, u);
            self.yard(&mut c, &all, u, cell, pitch);
            return c;
        }
        if !overlay {
            return c;
        }
        if s.mirror.is_some() {
            // Only what is urgent stays beside it.
            for r in all.iter().filter(|r| r.style == 2) {
                self.plate(&mut c, r, w * 0.5, (r.row as f32 + 0.5) * pitch, Align::Middle, u);
            }
            self.wardrobe(&mut c, s, u);
            return c;
        }
        // Lists take the place of everything at the upper left.
        let lists = !hud.lists[0].is_empty();
        all.retain(|r| !lists || r.col > 3 || r.row >= 45);
        // What moves goes below what does not, and names keep clear of the lines in the middle.
        let mut lines = Vec::new();
        for r in all.iter().filter(|r| (3..=41).contains(&r.row)) {
            if (r.col as f32 + r.text.len() as f32 * 0.5 - 50.).abs() <= 1. {
                let wide = self.fonts.width(Face::Text, r.text.trim(), 21. * u) + 26. * u;
                let mid = (r.row as f32 + 0.5) * pitch;
                lines.push(Box2 { x: (w - wide) * 0.5, y: mid - 15. * u, w: wide, h: 30. * u });
            }
        }
        self.tags(&mut c, &hud.tags, lines, cell, pitch, dt, u);
        self.lists(&mut c, hud, u);
        let figure = aim && !covered && !lists;
        let show = self.vitals.show;
        let aside = if figure { show * show * (3. - 2. * show) * ASIDE * u } else { 0. };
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
                // Beside the gauges, not behind them, and beside the figure for as long
                // as it is there.
                let x = if gauges && r.row < 6 { 390. } else { 30. } * u;
                let x = if r.row < 13 { x + aside } else { x };
                self.come(&mut c, r, [x, y], Align::Left, dt, u);
            } else if to >= 97 {
                self.come(&mut c, r, [w - 30. * u, y], Align::Right, dt, u);
            } else if ((from + to) as f32 * 0.5 - 50.).abs() <= 1. || r.row > 41 || r.row < 3 {
                // What somebody says stays in the middle however long it is.
                let (from, to) = if spoken(r) { (50, 50) } else { (from, to) };
                let x = if from < 20 { 30. * u } else if to > 80 { w - 30. * u } else { w * 0.5 };
                let al = if from < 20 { Align::Left } else if to > 80 { Align::Right } else { Align::Middle };
                // What somebody says has a way of its own to come up.
                match r.style {
                    1 => self.plate(&mut c, r, x, y, al, u),
                    _ => self.come(&mut c, r, [x, y], al, dt, u),
                }
            } else {
                self.tag(&mut c, r, (from + to) as f32 * 0.5 * cell, y, 0., u);
            }
        }
        if walking {
            // Lines at the lower left stand on the belt.
            let mut y = h - 104. * u;
            low.sort_by_key(|r| std::cmp::Reverse(r.row));
            for r in &low {
                self.plate(&mut c, r, 30. * u, y, Align::Left, u);
                y -= 33. * u;
            }
            self.belt(&mut c, s, u);
        }
        if gauges {
            let fuel = s.ship.fuel() / s.ship.tankage().max(0.001);
            self.gauge(&mut c, 0, aside, "FUEL", fuel, &format!("{:.0}", fuel * 100.), fuel < 0.1, s.jump_mark(), u);
            let hot = s.coolant;
            self.gauge(&mut c, 1, aside, "COOLANT", hot / 120., &format!("{hot:.0}"), hot > 90., None, u);
        }
        if figure {
            self.figure(&mut c, s, [30. * u, 28. * u], u);
        }
        if !lists && !covered && !(hud.task.is_empty() && hud.notes.is_empty()) {
            let seated = crate::hud::on_glass(s);
            let y = if gauges || seated { 102. } else { 28. } * u;
            self.task(&mut c, (&hud.task, &hud.notes), [30. * u + aside, y], seated, dt, u);
        }
        self.leave(&mut c, dt, u);
        if !covered && hud.lists[1].is_empty() {
            self.purse(&mut c, &hud.purse, u);
        }
        if let Some((row, aside)) = hud.caller.filter(|_| s.crew.suited || s.synth()) {
            self.caller(&mut c, s, [w * 0.5 - aside * u, row as f32 * pitch], u);
        }
        if aim {
            self.works(&mut c, hud, dt, u);
            let at = hud.aim.unwrap_or([0.5; 2]);
            self.crosshair(&mut c, [at[0] * w, at[1] * h], u);
            self.hits(&mut c, hud, u);
        }
        c
    }
    /// The same, built up like all that comes and goes.
    fn works(&mut self, c: &mut Canvas, hud: &Hud, dt: Option<f32>, u: f32) {
        let now: Vec<String> = hud.bars.iter().map(|b| Self::name(&b.name)).collect();
        self.ages.retain(|a| a.0 == TASK || a.0.starts_with(TAG) || now.contains(&a.0));
        for (k, name) in now.into_iter().enumerate() {
            self.since(name, dt);
            self.bar(c, &hud.bars[k], k, u);
            (self.moment, self.dotted) = (None, false);
        }
    }
    /// Begin to draw something by that name, and remember when it came.
    fn since(&mut self, name: String, dt: Option<f32>) {
        let k = self.ages.iter().position(|a| a.0 == name).unwrap_or_else(|| {
            self.ages.push((name, 0.));
            self.ages.len() - 1
        });
        self.ages[k].1 += dt.unwrap_or(BUILD);
        let age = self.ages[k].1;
        (self.moment, self.dotted) = ((age < BUILD).then_some((age, false)), true);
    }
    /// Work that takes time, below the middle and above the line of messages: what it is,
    /// and a bar under that.
    fn bars(&mut self, c: &mut Canvas, hud: &Hud, u: f32) {
        for (k, bar) in hud.bars.iter().enumerate() {
            self.bar(c, bar, k, u);
        }
    }
    fn bar(&mut self, c: &mut Canvas, bar: &crate::hud::Bar, k: usize, u: f32) {
        const TALL: f32 = 50.;
        let t = theme();
        let (face, px) = if self.dotted { (Face::Text, 21. * u) } else { (Face::Bold, 19. * u) };
        {
            let text = match bar.left {
                Some(left) => format!("{}   {:.0} S", bar.name, left.max(0.).ceil()),
                None => bar.name.clone(),
            };
            let wide = self.fonts.width(face, &text, px);
            let w = (wide + 32. * u).max(264. * u);
            let y = 610. - k as f32 * (TALL + 5.);
            let b = Box2 { x: c.snap((c.w - w) * 0.5), y: c.snap(y * u), w: w.round(), h: (TALL * u).round() };
            self.build(c, b, t.plate, None, u);
            // As much room above the letters as below the bar.
            let part = self.typed(&text, 0, text.len());
            c.text(&mut self.fonts, face, part, px, b.x + (b.w - wide) * 0.5, b.y + 18. * u, Align::Left, t.text);
            let slot = Box2 { x: b.x + 16. * u, y: b.y + 31. * u, w: b.w - 32. * u, h: 8. * u };
            c.rect(slot, 0., [t.dim[0], t.dim[1], t.dim[2], t.dim[3] * 0.35]);
            c.rect(Box2 { w: slot.w * bar.done, ..slot }, 0., t.on);
        }
    }
    /// Small print at both sides, a name and a value on every line.
    fn lists(&mut self, c: &mut Canvas, hud: &Hud, u: f32) {
        const TALL: f32 = 18.4;
        let t = theme();
        for (k, list) in hud.lists.iter().enumerate() {
            let w = [330., 250.][k] * u;
            let x = if k == 0 { 30. * u } else { c.w - 30. * u - w };
            for (n, (style, name, value)) in list.iter().enumerate() {
                let b = Box2 { x: c.snap(x), y: c.snap(([30., 102.][k] + n as f32 * TALL) * u), w, h: (TALL * u).ceil() };
                let (fill, ink) = match style {
                    2 => (t.plate, t.bad),
                    3 => (t.on, t.on_text),
                    1 => (t.plate, t.dim),
                    _ => (t.plate, t.text),
                };
                c.rect(b, 0., fill);
                let (px, mid) = (14. * u, b.y + b.h * 0.5);
                let left = c.text(&mut self.fonts, Face::Clean, name, px, x + 10. * u, mid, Align::Left, ink);
                // As much of a long value as there is space for.
                let room = w - left - 30. * u;
                let mut value = value.as_str();
                while !value.is_empty() && self.fonts.width(Face::Clean, value, px) > room {
                    let mut all = value.chars();
                    all.next_back();
                    value = all.as_str();
                }
                c.text(&mut self.fonts, Face::Clean, value, px, x + w - 10. * u, mid, Align::Right, ink);
            }
        }
    }
    /// Names and readouts that hang on something in view, clear of what is `taken` already.
    fn tags(&mut self, c: &mut Canvas, tags: &[Tag], mut taken: Vec<Box2>, cell: f32, pitch: f32, dt: Option<f32>, u: f32) {
        c.loose = true;
        let name = |t: &Tag| format!("{TAG}{}", Self::name(&t.text));
        let now: Vec<String> = tags.iter().map(name).collect();
        self.ages.retain(|a| !a.0.starts_with(TAG) || now.contains(&a.0));
        // Names of what is close together stand on top of each other. The highest are drawn
        // first, or their lines would go over the ones below.
        let mut order: Vec<(usize, f32)> = Vec::new();
        for (k, t) in tags.iter().enumerate() {
            let mut up = 0.;
            if matches!(t.kind, Kind::Pointer) {
                let (b, ..) = self.tag_box(c, &t.text, t.at.x * cell, t.at.y * pitch, u);
                let gap = 4. * u;
                let over = |up: f32, o: &&Box2| {
                    let y = b.y - up;
                    b.x < o.x + o.w + gap && o.x < b.x + b.w + gap && y < o.y + o.h + gap && o.y < y + b.h + gap
                };
                while let Some(o) = taken.iter().find(|o| over(up, o)) {
                    up = b.y + b.h + gap * 1.1 - o.y;
                }
                taken.push(Box2 { y: b.y - up, ..b });
            }
            order.push((k, up));
        }
        order.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (k, up) in order {
            let t = &tags[k];
            let r = Run { row: 0, col: 0, style: t.style, text: t.text.clone() };
            let (x, y) = (t.at.x * cell, t.at.y * pitch);
            match t.kind {
                Kind::Room => self.plate(c, &r, x, y, Align::Middle, u),
                Kind::Pointer => {
                    // Several may have the same name.
                    let first = !now[..k].contains(&now[k]);
                    self.since(now[k].clone(), if first { dt } else { Some(0.) });
                    self.tag(c, &r, x, y, up, u);
                    (self.moment, self.dotted) = (None, false);
                }
                Kind::Glass(side, k) => self.glass(c, &r, [x, y], side, None, None, k * u),
                Kind::Gauge(part, k, mark) => self.glass(c, &r, [x, y], -1, Some(part), mark, k * u),
                Kind::Hoop => {
                    // Red for a part that is to be hit.
                    let ink = if t.style == 2 { rgb(0xFF6A45, 1.) } else { rgb(0x8FD8FF, 1.) };
                    c.text(&mut self.fonts, Face::Text, &r.text, 17. * u, x + 8. * u, y + 6. * u, Align::Left, ink);
                }
            }
        }
        c.loose = false;
    }
    /// A person seen from behind, so that left is left. Each part fills up with what is
    /// left of it.
    fn figure(&mut self, c: &mut Canvas, s: &Sim, at: [f32; 2], u: f32) {
        let show = self.vitals.show;
        if show <= 0. {
            return;
        }
        let t = theme();
        let fade = |c: Rgba, a: f32| [c[0], c[1], c[2], c[3] * a * show];
        let plate = Box2 { x: at[0], y: at[1], w: 108. * u, h: 176. * u };
        c.rect(plate, 0., fade(t.plate, 1.));
        c.rect(Box2 { w: 4. * u, ..plate }, 0., fade(t.dim, 1.));
        let health = &s.crew.health;
        let blink = s.timer % 0.8 < 0.5;
        for p in body::PARTS {
            // Place, size and how round, on a plate of 108 by 176.
            let (x, y, w, h, r) = match p {
                Part::Head => (43., 11., 26., 26., 9.),
                Part::Torso => (36., 41., 40., 56., 6.),
                Part::LeftArm => (19., 42., 13., 58., 6.),
                Part::RightArm => (80., 42., 13., 58., 6.),
                Part::LeftLeg => (36., 101., 18., 64., 6.),
                Part::RightLeg => (58., 101., 18., 64., 6.),
            };
            let b = Box2 { x: at[0] + x * u, y: at[1] + y * u, w: w * u, h: h * u };
            let left = health.part(p).clamp(0., 1.);
            if health.severed(p) {
                // Only the outline of what was there, and what it came off of.
                let stub = Box2 { h: b.h * 0.2, ..b };
                let bleeds = health.gushing(p);
                c.frame(b, r * u, 1.2 * u, fade(t.bad, 0.4));
                c.rect(stub, 3. * u, fade(t.bad, if bleeds && !blink { 0.35 } else { 1. }));
                continue;
            }
            let useless = !health.works(p);
            let whole = left >= 0.995;
            let ink = match (useless, whole) {
                (true, _) => t.bad,
                (_, true) => t.dim,
                _ => t.on,
            };
            c.rect(b, r * u, fade(t.glass, 0.7));
            let mending = health.mending == Some(p);
            let ink = if mending { rgb(0x4FE08A, 1.) } else { ink };
            let gap = 3.5 * u;
            let (tall, wide) = (b.h - 2. * gap, b.w - 2. * gap);
            let level = Box2 { x: b.x + gap, y: b.y + gap + tall * (1. - left), w: wide, h: tall * left };
            if left > 0. {
                let strong = if whole { 0.5 } else { 0.9 };
                c.rect(level, (r - 3.) * u, fade(ink, strong));
            }
            if mending {
                // Lines that go up over it.
                for k in 0..3 {
                    let up = (s.timer * 0.7 + k as f32 / 3.).fract();
                    let line = Box2 { y: b.y + b.h - gap - tall * up - 1.5 * u, h: 3. * u, x: b.x + gap, w: wide };
                    c.rect(line, 0., fade([0.8, 1., 0.88, 1.], 0.9 * (1. - up)));
                }
            }
            if useless && !mending {
                // Out of action, whatever is left.
                let (m, n) = ([b.x + b.w * 0.5, b.y + b.h * 0.5], b.w.min(b.h) * 0.28);
                for k in [-1., 1.] {
                    c.line([m[0] - n, m[1] - n * k], [m[0] + n, m[1] + n * k], 2.6 * u, fade(t.text, 1.));
                }
            }
            let rim = if useless && !blink { 0.35 } else { 1. };
            c.frame(b, r * u, if whole { 1.4 } else { 2. } * u, fade(ink, rim));
            let hit = self.vitals.hit[p as usize];
            if hit > 0. {
                c.rect(b, r * u, fade([1., 0.95, 0.88, 1.], 0.85 * hit));
            }
        }
    }
    fn crosshair(&mut self, c: &mut Canvas, [x, y]: [f32; 2], u: f32) {
        let t = theme();
        for sx in [-1., 1.] {
            let e = x + sx * 13. * u;
            c.line([e, y - 7. * u], [e, y + 7. * u], 1.8 * u, t.on);
            c.line([e, y - 7. * u], [e - sx * 4. * u, y - 7. * u], 1.8 * u, t.on);
            c.line([e, y + 7. * u], [e - sx * 4. * u, y + 7. * u], 1.8 * u, t.on);
        }
        c.rect(Box2 { x: x - 1.5 * u, y: y - 1.5 * u, w: 3. * u, h: 3. * u }, 0., t.on);
    }
    /// Marks where shots landed: a cross for harm, a diamond for armor, and a large red cross
    /// for what was shot down.
    fn hits(&mut self, c: &mut Canvas, hud: &Hud, u: f32) {
        for ([x, y], what, t) in &hud.hits {
            let (x, y) = (x * c.w, y * c.h);
            let clear = 1. - t * t;
            // It opens a little as it goes.
            let out = 1. + 0.35 * t;
            match what {
                Outcome::Hit => {
                    for (a, b) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
                        let p = |r: f32| [x + a * r * out * u, y + b * r * out * u];
                        c.line(p(7.), p(19.), 6.5 * u, rgb(0x000000, 0.5 * clear));
                        c.line(p(7.), p(19.), 3.4 * u, rgb(0xFFF3D6, clear));
                    }
                }
                Outcome::Armor => {
                    let r = 15. * out * u;
                    let all = [[x, y - r], [x + r, y], [x, y + r], [x - r, y]];
                    for (wide, ink) in [(6.5, rgb(0x000000, 0.5 * clear)), (3.2, rgb(0x8FD8FF, clear))] {
                        for k in 0..4 {
                            c.line(all[k], all[(k + 1) % 4], wide * u, ink);
                        }
                    }
                }
                Outcome::Lost => {
                    let ink = rgb(0xFF5A3C, clear);
                    let r = 15. * u;
                    c.line([x - r, y - r], [x + r, y + r], 3.4 * u, ink);
                    c.line([x + r, y - r], [x - r, y + r], 3.4 * u, ink);
                    c.text(&mut self.fonts, Face::Bold, "INTERCEPTED", 17. * u, x, y + 32. * u, Align::Middle, ink);
                }
            }
        }
    }
    /// The background of a line. Gives the color of its text.
    /// A box that builds itself out of blocks that slide into place.
    fn build(&mut self, c: &mut Canvas, b: Box2, fill: Rgba, edge: Option<Rgba>, u: f32) {
        let now = self.moment.map(|(t, out)| if out { BUILD * (1. - t / LEAVE) } else { t }).filter(|t| *t < BUILD);
        let bar = Box2 { w: 4. * u, ..b };
        let Some(age) = now else {
            c.rect(b, 0., fill);
            if let Some(e) = edge {
                c.rect(bar, 0., e);
            }
            return;
        };
        let rows = (b.h / (14. * u)).round().max(1.) as usize;
        let size = b.h / rows as f32;
        let wide = (b.w / size).ceil() as usize;
        // Two blocks to a step, or nobody would see them take turns.
        let steps = ((wide + rows - 2) / 2 + 2) as f32;
        for (i, j) in (0..wide).flat_map(|i| (0..rows).map(move |j| (i, j))) {
            let p = block(age, turn((i + j) / 2) as f32 / steps);
            if p <= 0. {
                continue;
            }
            let far = (1. - p) * (1. - p);
            // Their edges meet on whole pixels, or a line would show between them.
            let (l, r) = (c.snap(b.x + i as f32 * size), c.snap(b.x + (i + 1) as f32 * size).min(b.x + b.w));
            let (top, low) = (c.snap(b.y + j as f32 * size), c.snap(b.y + (j + 1) as f32 * size));
            let q = Box2 { x: l - 18. * u * far, y: top - 18. * u * far, w: r - l, h: low - top };
            c.rect(q, 0., [fill[0], fill[1], fill[2], fill[3] * p]);
        }
        if let Some(e) = edge {
            let p = block(age, 0.);
            c.rect(Box2 { h: bar.h * p, ..bar }, 0., e);
        }
    }
    /// How much of a text is there by now, if it follows on so many letters of `whole`.
    fn typed<'a>(&self, text: &'a str, before: usize, whole: usize) -> &'a str {
        let Some((t, out)) = self.moment else { return text };
        let p = if out { 0. } else { ((t - 0.09) / (BUILD - 0.1)).clamp(0., 1.) };
        let n = ((whole as f32 * p).ceil() as usize).saturating_sub(before);
        text.char_indices().nth(n).map_or(text, |(k, _)| &text[..k])
    }
    /// Draw something that comes and goes.
    fn come(&mut self, c: &mut Canvas, r: &Run, [x, y]: [f32; 2], al: Align, dt: Option<f32>, u: f32) {
        let key = Self::name(&r.text);
        let k = match self.live.iter().position(|l| l.al == al && l.key == key) {
            Some(k) => k,
            None => {
                self.live.push(Live { key, run: r.clone(), x, y, al, age: 0., gone: 0. });
                self.live.len() - 1
            }
        };
        let l = &mut self.live[k];
        (l.run, l.x, l.y, l.gone) = (r.clone(), x, y, 0.);
        l.age += dt.unwrap_or(BUILD);
        let age = l.age;
        self.moment = (age < BUILD).then_some((age, false));
        self.dotted = true;
        self.plate(c, r, x, y, al, u);
        (self.moment, self.dotted) = (None, false);
    }
    fn name(text: &str) -> String {
        text.chars().filter(|c| !c.is_ascii_digit() && !matches!(c, '.' | ':' | ' ')).collect()
    }
    /// What nobody wants any more falls apart, unless something else has its place.
    fn leave(&mut self, c: &mut Canvas, dt: Option<f32>, u: f32) {
        let Some(dt) = dt else { return self.live.clear() };
        let mut all = std::mem::take(&mut self.live);
        let taken: Vec<_> = all.iter().filter(|l| l.gone == 0.).map(|l| (l.al, l.y)).collect();
        for l in &mut all {
            // Those that were drawn just now begin to count with the next picture.
            if l.gone > 0. && l.gone < LEAVE && l.run.style != 2 && !taken.iter().any(|t| t.0 == l.al && (t.1 - l.y).abs() < 24. * u) {
                (self.moment, self.dotted) = (Some((l.gone, true)), true);
                self.plate(c, &l.run, l.x, l.y, l.al, u);
                (self.moment, self.dotted) = (None, false);
            }
            l.gone += dt.max(1e-4);
        }
        all.retain(|l| l.gone < FORGET);
        self.live = all;
    }
    fn back(&mut self, c: &mut Canvas, b: Box2, style: u32, u: f32) -> Rgba {
        let t = theme();
        let (fill, ink) = match style {
            2 | 5 => (t.bad, t.bad_text),
            3 => (t.on, t.on_text),
            4 => (t.plate, t.soft),
            _ => (t.plate, t.text),
        };
        self.build(c, b, fill, (style != 3 && style != 2).then_some(t.dim), u);
        ink
    }
    /// Cap of a key, `x` being its left side. Gives how wide it is.
    pub(crate) fn cap(&mut self, c: &mut Canvas, s: &str, x: f32, mid: f32, px: f32, ink: Rgba, u: f32) -> f32 {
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
        let long = r.text.len() > 60 && !spoken(r);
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
        let (face, size) = if self.dotted && !long { (Face::Text, px * 1.1) } else { (face, size) };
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
        let b = Box2 { x: c.snap(x), y: c.snap(mid - 14. * u), w: wide, h: 28. * u };
        let ink = self.back(c, b, r.style, u);
        let mut at = b.x + pad;
        let whole = bits.iter().map(|b| b.1.len()).sum();
        let mut before = 0;
        let mut left = self.said.filter(|s| s.0 == r.row && r.style == 1).map_or(usize::MAX, |s| s.1);
        for (cap, s) in &bits {
            if left == 0 {
                break;
            }
            let part = s.get(..left).unwrap_or(s);
            left = left.saturating_sub(s.len() + 1);
            // Each piece as soon as the blocks are there.
            let part = self.typed(part, before, whole);
            before += s.len();
            if part.is_empty() {
                break;
            }
            at += gap + if *cap {
                self.cap(c, s, at, b.y + b.h * 0.5, px, ink, u)
            } else {
                let s = part;
                c.text(&mut self.fonts, face, s, size, at, b.y + b.h * 0.5, Align::Left, ink)
            };
        }
    }
    /// A line on the large screen of a desk, as large as that looks from here.
    fn glass(&mut self, c: &mut Canvas, r: &Run, [x, mid]: [f32; 2], side: i8, bar: Option<f32>, mark: Option<(f32, bool)>, u: f32) {
        let t = theme();
        let u = u * 1.4;
        let px = 19. * u;
        let ink = if r.style == 2 { t.bad } else { t.on };
        // Everything lines up behind the longer name.
        let (name, value) = r.text.split_once(' ').filter(|_| bar.is_some()).unwrap_or(("", &r.text));
        let ahead = if bar.is_some() { 190. * u } else { 0. };
        let room = if bar.is_some() { 62. * u } else { self.fonts.width(Face::Text, value, px) };
        let wide = ahead + room + 20. * u;
        let left = x - wide * (side + 1) as f32 * 0.5;
        let b = Box2 { x: left, y: mid - 13. * u, w: wide, h: 26. * u };
        c.rect(b, 0., [0.005, 0.008, 0.012, 0.72]);
        if let Some(part) = bar {
            c.text(&mut self.fonts, Face::Text, name, px, left + 10. * u, mid, Align::Left, ink);
            for n in 0..12 {
                let lit = (n as f32) < part.clamp(0., 1.) * 12.;
                let ink = [ink[0], ink[1], ink[2], if lit { ink[3] } else { 0.18 }];
                let x = left + (88. + n as f32 * 8.6) * u;
                c.rect(Box2 { x, y: mid - 7. * u, w: 6.2 * u, h: 14. * u }, 0., ink);
            }
            self.mark(c, mark, [left + 88. * u, mid], [12. * 8.6 * u, 11. * u], u);
        }
        c.text(&mut self.fonts, Face::Text, value, px, left + ahead + 10. * u, mid, Align::Left, ink);
    }
    /// How much fuel the next jump takes, across the blocks of a gauge. Red if that is more
    /// than there is.
    fn mark(&self, c: &mut Canvas, mark: Option<(f32, bool)>, [x, mid]: [f32; 2], [wide, high]: [f32; 2], u: f32) {
        let Some((part, short)) = mark else { return };
        let ink = if short { theme().bad } else { [1., 1., 1., 1.] };
        let x = x + part.min(1.) * wide - 1.2 * u;
        let w = (2.4 * u).max(2.);
        c.rect(Box2 { x: x - 1.5 * u, y: mid - high, w: w + 3. * u, h: high * 2. }, 0., [0., 0., 0., 0.8]);
        c.rect(Box2 { x, y: mid - high, w, h: high * 2. }, 0., ink);
        // A head on it, to tell it from the blocks.
        c.rect(Box2 { x: x - 2.6 * u, y: mid - high, w: w + 5.2 * u, h: 3. * u }, 0., ink);
    }
    /// Where such a name goes: its plate, the middle of it, how wide the distance is, and
    /// both parts of the text.
    fn tag_box(&mut self, c: &Canvas, text: &str, x: f32, mid: f32, u: f32) -> (Box2, f32, f32, String, String) {
        let text = text.trim();
        // The distance goes in a color of its own.
        let split = text.len() > 2 && text.ends_with(" M");
        let (name, far) = match text[..text.len() - if split { 2 } else { 0 }].rsplit_once(' ') {
            Some((n, d)) if split => (n.trim().to_owned(), format!("{d} m")),
            _ => (text.to_owned(), String::new()),
        };
        let px = TAG_SIZE * u;
        let (a, b) = (self.fonts.width(Face::Text, &name, px), self.fonts.width(Face::Text, &far, px));
        let gap = if far.is_empty() { 0. } else { 14. * u };
        let wide = a + b + gap + 24. * u;
        let x = x.clamp(wide * 0.5 + 8. * u, c.w - wide * 0.5 - 8. * u);
        (Box2 { x: x - wide * 0.5, y: mid - 30. * u, w: wide, h: 28. * u }, x, b, name, far)
    }
    /// The name of something out there, over a pointer to it, and as far above as it takes
    /// to stay clear of other names.
    fn tag(&mut self, c: &mut Canvas, r: &Run, x: f32, mid: f32, up: f32, u: f32) {
        let t = theme();
        let (plate, x, b, name, far) = self.tag_box(c, &r.text, x, mid, u);
        let (px, wide) = (TAG_SIZE * u, plate.w);
        let plate = Box2 { x: c.snap(plate.x), y: c.snap(plate.y - up), ..plate };
        let line = t.on;
        c.line([x, plate.y + plate.h], [x, mid + 14. * u], 2. * u, line);
        c.arc([x, mid + 16. * u], 0.1, 7. * u, 0., 1., line);
        let ink = self.back(c, plate, if r.style == 2 { 2 } else { 1 }, u);
        let m = plate.y + plate.h * 0.5;
        let whole = name.len() + far.len();
        let part = self.typed(&name, 0, whole);
        c.text(&mut self.fonts, Face::Text, part, px, plate.x + 12. * u, m, Align::Left, ink);
        let quiet = if r.style == 2 { ink } else { t.soft };
        let part = self.typed(&far, name.len(), whole);
        c.text(&mut self.fonts, Face::Text, part, px, plate.x + wide - 12. * u - b, m, Align::Left, quiet);
    }
    /// What somebody who looks at themselves can change: a list under three headings, with the
    /// row that the keys change opened up to show everything there is to choose from.
    fn wardrobe(&mut self, c: &mut Canvas, s: &Sim, u: f32) {
        use nominal::wardrobe::Choice;
        let t = theme();
        let Some(mirror) = s.mirror else { return };
        let look = s.look.unwrap_or_default();
        let rows = look.rows();
        let (x, w, h, more) = (56. * u, 372. * u, 37. * u, 26. * u);
        let parts = rows.chunk_by(|a, b| a.part == b.part).count() as f32;
        let tall = 48. * u + parts * 29. * u + rows.len() as f32 * (h + 3. * u) + more + 44. * u;
        let mut y = ((c.h - tall) * 0.5).round();
        c.rect(Box2 { x, y, w, h: 38. * u }, 0., t.on);
        c.text(&mut self.fonts, Face::Bold, "YOUR LOOK", 19. * u, x + 14. * u, y + 19. * u, Align::Left, t.on_text);
        y += 42. * u;
        let mut part = "";
        for (k, r) in rows.iter().enumerate() {
            if r.part != part {
                part = r.part;
                c.text(&mut self.fonts, Face::Bold, part, 14. * u, x + 3. * u, y + 17. * u, Align::Left, t.on);
                let from = x + 3. * u + self.fonts.width(Face::Bold, part, 14. * u) + 10. * u;
                c.rect(Box2 { x: from, y: y + 16. * u, w: x + w - from, h: 1.5 * u }, 0., t.dim);
                y += 29. * u;
            }
            let on = mirror.row == k;
            let b = Box2 { x, y, w, h: if on { h + more } else { h } };
            c.rect(b, 0., t.plate);
            if on {
                c.frame(b, 0., 2. * u, t.on);
            }
            let m = y + h * 0.5;
            c.text(&mut self.fonts, Face::Clean, r.name, 19. * u, x + 16. * u, m, Align::Left, t.soft);
            let ends = x + w - if on { 38. * u } else { 16. * u };
            c.text(&mut self.fonts, Face::Bold, r.all[r.now], 19. * u, ends, m, Align::Right, if on { t.on } else { t.text });
            let paint = |n: usize| -> Option<Rgba> {
                let [r, g, b] = match r.what {
                    Choice::Color if look.synth() => [[88, 150, 70], [40, 142, 138], [126, 92, 66], [122, 124, 128], [44, 42, 44], [226, 224, 218]][n],
                    Choice::Color => [[168, 72, 40], [216, 132, 58], [126, 92, 66], [122, 124, 128], [44, 42, 44], [226, 224, 218]][n],
                    Choice::Eyes => [[252, 200, 48], [238, 140, 36], [132, 204, 88], [84, 174, 240], [152, 104, 60], [248, 138, 172], [174, 118, 232], [186, 196, 202]][n],
                    Choice::Skull => [[104, 107, 113], [172, 176, 180], [232, 232, 228], [46, 48, 52], [196, 156, 84], [186, 52, 42], [54, 112, 180], [68, 138, 94]][n],
                    Choice::Suit => [[246, 140, 32], [36, 168, 214], [100, 188, 62], [243, 199, 48], [206, 46, 42], [140, 74, 200], [244, 128, 176], [230, 230, 228]][n],
                    _ => return None,
                };
                Some([r as f32 / 255., g as f32 / 255., b as f32 / 255., 1.])
            };
            if let Some(ink) = paint(r.now).filter(|_| !on) {
                // Beside the name of the color.
                let wide = self.fonts.width(Face::Bold, r.all[r.now], 19. * u);
                c.rect(Box2 { x: ends - wide - 24. * u, y: m - 7. * u, w: 14. * u, h: 14. * u }, 0., ink);
            }
            if on {
                // Arrows on both sides of what it is now, and all that there is below.
                let left = ends - self.fonts.width(Face::Bold, r.all[r.now], 19. * u) - 16. * u;
                for (at, way) in [(left, -1.), (x + w - 22. * u, 1.)] {
                    c.line([at - 4. * way * u, m - 7. * u], [at + 4. * way * u, m], 2.6 * u, t.on);
                    c.line([at - 4. * way * u, m + 7. * u], [at + 4. * way * u, m], 2.6 * u, t.on);
                }
                let n = r.all.len() as f32;
                let each = (w - 32. * u + 5. * u) / n;
                for i in 0..r.all.len() {
                    let now = i == r.now;
                    let b = Box2 { x: x + 16. * u + i as f32 * each, y: y + h + 1. * u, w: each - 5. * u, h: 14. * u };
                    match paint(i) {
                        Some(ink) => {
                            c.rect(b, 0., ink);
                            if now {
                                let b = Box2 { x: b.x - 2.5 * u, y: b.y - 2.5 * u, w: b.w + 5. * u, h: b.h + 5. * u };
                                c.frame(b, 0., 2. * u, t.text);
                            }
                        }
                        None => c.rect(Box2 { y: b.y + 5. * u, h: 5. * u, ..b }, 0., if now { t.on } else { t.dim }),
                    }
                }
            }
            y += b.h + 3. * u;
        }
        y += 4. * u;
        let m = y + 18. * u;
        c.rect(Box2 { x, y, w, h: 36. * u }, 0., t.plate);
        let mut to = x + 12. * u;
        for (key, what) in [("WASD", "CHANGE"), ("R", "RANDOM"), ("F", "DONE")] {
            to += self.cap(c, key, to, m, 17. * u, t.soft, u) + 7. * u;
            c.text(&mut self.fonts, Face::Clean, what, 16. * u, to, m, Align::Left, t.soft);
            to += self.fonts.width(Face::Clean, what, 16. * u) + 16. * u;
        }
    }
    /// Hands, both loops of the belt, the back and the pockets.
    /// Whoever is on the radio, as a hologram in the helmet beside what they say. Its lower
    /// right corner is at `to`. It goes a few seconds after they have said it.
    fn caller(&mut self, c: &mut Canvas, s: &Sim, to: [f32; 2], u: f32) {
        use crate::portrait::{aloud, Face as Portrait, SIZE};
        const STAYS: f32 = 3.;
        const FADES: f32 = 0.6;
        let (Some(who), Some(call)) = (s.caller(), s.call()) else { return };
        let taken = self.line.hear(call.open.then_some(call.uid), s.timer);
        let long = s.heard().map_or(0., |h| aloud(h.0));
        let left = if call.open { long + STAYS - call.said } else { FADES };
        if left <= 0. {
            return;
        }
        let face = Portrait {
            look: nominal::wardrobe::Look::npc(Some(who), 0, 0),
            time: s.timer,
            open: if call.open && call.said < long { nominal::figure::speak(call.said) } else { 0. },
            mood: if s.pleading() { -0.6 } else { 0. },
            shown: taken.map(|t| t / 0.7),
            power: 0.85 * (left / FADES).min(1.),
        };
        let u = u * 0.95;
        let b = Box2 { x: to[0] - SIZE[0] * u, y: to[1] - SIZE[1] * u, w: SIZE[0] * u, h: SIZE[1] * u };
        let ink = |a: f32| [0.49, 0.95, 0.86, a * face.power];
        c.rect(b, 0., [0.01, 0.02, 0.025, 0.45 * face.power]);
        c.rect(Box2 { y: b.y + b.h - 2. * u, h: 2. * u, ..b }, 0., ink(0.8));
        face.draw(c, [b.x, b.y], u, ink(1.));
    }
    fn belt(&mut self, c: &mut Canvas, s: &Sim, u: f32) {
        let t = theme();
        let name = |k: Option<Tool>| k.map_or("", crate::hud::tool_name);
        let slots = [
            ("HANDS".to_owned(), s.tool == Tool::Hands),
            (name(s.belt[0]).to_owned(), s.belt[0] == Some(s.tool)),
            (name(s.belt[1]).to_owned(), s.belt[1] == Some(s.tool)),
            (s.back.map_or(String::new(), |p| p.spec().name.to_string()), false),
        ];
        let pockets = s.pockets.iter().map(|p| (p.as_ref().map_or(String::new(), |p| p.spec().name.clone()), false));
        let (w, h) = (128. * u, 46. * u);
        for (k, (name, on)) in slots.into_iter().chain(pockets).enumerate() {
            let (name, on) = (&name, &on);
            let mut b = Box2 { x: (30. * u + k.min(3) as f32 * (w + 9. * u)).round(), y: (c.h - 76. * u).round(), w, h };
            if k >= 4 {
                // The pockets are small and above the back, clear of what is in the middle.
                b.h = 21. * u;
                b.y -= (55 - 27 * (k - 4)) as f32 * u;
            }
            let h = b.h;
            let empty = name.is_empty();
            let (fill, ink) = match (on, empty) {
                (true, _) => (t.on, t.on_text),
                (_, true) => ([t.plate[0], t.plate[1], t.plate[2], t.plate[3] * 0.4], [t.dim[0], t.dim[1], t.dim[2], 0.75]),
                _ => (t.plate, t.text),
            };
            c.rect(b, 0., fill);
            // Empty ones stay in the background.
            let edge = if empty { [t.dim[0], t.dim[1], t.dim[2], 0.45] } else { t.dim };
            c.frame(b, 0., 1.6 * u, if *on { t.on } else { edge });
            if let Some(n) = s.back.and_then(|p| p.percent()).filter(|_| k == 3) {
                // How much of it is left.
                let low = Box2 { x: b.x + 2. * u, y: b.y + b.h - 5. * u, w: (b.w - 4. * u) * n.min(100) as f32 / 100., h: 3. * u };
                c.rect(low, 0., if n < 20 { t.bad } else { t.on });
            }
            let number = (k + 1).to_string();
            let m = b.y + h * 0.5;
            c.text(&mut self.fonts, Face::Bold, &number, 15. * u, b.x + 11. * u, b.y + (h * 0.5).min(14. * u), Align::Left, ink);
            // Long names are squeezed in.
            let room = w - 22. * u;
            let size = if k < 4 { 18. * u } else { 15. * u };
            let room = if k < 4 { room } else { room - 14. * u };
            let wide = self.fonts.width(Face::Clean, name, size);
            let px = size * (room / wide.max(1.)).min(1.);
            c.text(&mut self.fonts, Face::Clean, name, px, b.x + w - 11. * u, if k < 4 { m + 9. * u } else { m }, Align::Right, ink);
        }
        // What they wear, beside the pockets and clear of where they are.
        let name = s.gear.map_or("", |k| nominal::modules::catalog().items[k].name.as_str());
        let b = Box2 { x: (30. * u + 2. * (w + 9. * u)).round(), y: (c.h - 104. * u).round(), w, h: 21. * u };
        let bare = name.is_empty();
        c.rect(b, 0., if bare { [t.plate[0], t.plate[1], t.plate[2], t.plate[3] * 0.4] } else { t.plate });
        c.frame(b, 0., 1.6 * u, if bare { [t.dim[0], t.dim[1], t.dim[2], 0.45] } else { t.dim });
        let ink = if bare { [t.dim[0], t.dim[1], t.dim[2], 0.75] } else { t.text };
        let m = b.y + b.h * 0.5;
        c.text(&mut self.fonts, Face::Bold, &nominal::gear::KEY.to_string(), 15. * u, b.x + 11. * u, b.y + 10.5 * u, Align::Left, ink);
        let wide = self.fonts.width(Face::Clean, name, 15. * u);
        let px = 15. * u * ((w - 36. * u) / wide.max(1.)).min(1.);
        c.text(&mut self.fonts, Face::Clean, name, px, b.x + w - 11. * u, m, Align::Right, ink);
    }
    /// What to do next, in lines of about the same length under a small heading.
    fn task(&mut self, c: &mut Canvas, (text, notes): (&str, &[(u32, String)]), [x, y]: [f32; 2], flat: bool, dt: Option<f32>, u: f32) {
        let t = theme();
        let px = 21. * u;
        // It comes in again when it changes.
        if self.goal != text {
            self.goal = text.to_owned();
            self.ages.retain(|a| a.0 != TASK);
        }
        self.since(TASK.to_owned(), dt);
        let words: Vec<&str> = text.split(' ').collect();
        let wide = |f: &mut Type, w: &[&str]| f.width(Face::Text, &w.join(" "), px);
        let mut lines: Vec<String> = Some(text.to_owned()).filter(|t| !t.is_empty()).into_iter().collect();
        if !flat && wide(&mut self.fonts, &words) > 400. * u {
            // Where the longer one of the two is shortest.
            let cost = |f: &mut Type, k: usize| wide(f, &words[..k]).max(wide(f, &words[k..]));
            let all: Vec<f32> = (1..words.len()).map(|k| cost(&mut self.fonts, k)).collect();
            if let Some(k) = (0..all.len()).min_by(|a, b| all[*a].total_cmp(&all[*b])) {
                lines = vec![words[..=k].join(" "), words[k + 1..].join(" ")];
            }
        }
        // At the helm there is only space for one line of them above the cameras.
        let notes = match flat && notes.len() > 1 {
            true => {
                let all: Vec<&str> = notes.iter().map(|n| n.1.as_str()).collect();
                let urgent = notes.iter().any(|n| n.0 == 2);
                vec![(if urgent { 2 } else { 1 }, all.join("   /   "))]
            }
            false => notes.to_vec(),
        };
        let lines: Vec<(u32, String)> = lines.into_iter().map(|l| (3, l)).chain(notes).collect();
        let long = lines.iter().map(|l| self.fonts.width(Face::Text, &l.1, px)).fold(0., f32::max);
        let b = Box2 { x: c.snap(x), y: c.snap(y), w: long + 30. * u, h: (29. + 23. * lines.len() as f32) * u };
        self.build(c, b, t.plate, Some(t.on), u);
        let head = self.typed("NEXT", 0, 4);
        c.text(&mut self.fonts, Face::Bold, head, 13. * u, b.x + 16. * u, b.y + 13. * u, Align::Left, t.on);
        for (k, (style, l)) in lines.iter().enumerate() {
            let l = self.typed(l, 0, l.len());
            let ink = match style {
                2 => t.bad,
                4 => t.soft,
                1 => t.on,
                _ => t.text,
            };
            c.text(&mut self.fonts, Face::Text, l, px, b.x + 16. * u, b.y + (33. + 23. * k as f32) * u, Align::Left, ink);
        }
        (self.moment, self.dotted) = (None, false);
    }
    /// The crew's money and what is aboard, at the upper right, with a bar for the toll.
    fn purse(&mut self, c: &mut Canvas, (rows, part): &(Vec<(&'static str, String, bool)>, f32), u: f32) {
        if rows.is_empty() {
            return;
        }
        let t = theme();
        let px = 18. * u;
        let values = rows.iter().map(|r| self.fonts.width(Face::Clean, &r.1, px) + self.fonts.width(Face::Clean, r.0, px));
        let w = values.fold(190. * u, |a, v| f32::max(a, v + 52. * u));
        // The bar goes under the first two lines.
        let h = (20. + 23. * rows.len() as f32) * u;
        let b = Box2 { x: c.snap(c.w - 30. * u - w), y: c.snap(28. * u), w, h };
        c.rect(b, 0., t.plate);
        c.rect(Box2 { x: b.x + b.w - 4. * u, w: 4. * u, ..b }, 0., t.dim);
        let (from, to) = (b.x + 12. * u, b.x + b.w - 16. * u);
        for (k, (name, value, bright)) in rows.iter().enumerate() {
            let y = b.y + (16. + 23. * k as f32 + if k > 1 { 9. } else { 0. }) * u;
            c.text(&mut self.fonts, Face::Clean, name, px, from, y, Align::Left, t.dim);
            c.text(&mut self.fonts, Face::Clean, value, px, to, y, Align::Right, if *bright { t.on } else { t.text });
        }
        let bar = Box2 { x: from, y: b.y + 52. * u, w: to - from, h: 4. * u };
        c.rect(bar, 0., [t.dim[0], t.dim[1], t.dim[2], 0.3]);
        c.rect(Box2 { w: bar.w * part.clamp(0., 1.), ..bar }, 0., t.on);
    }
    #[allow(clippy::too_many_arguments)]
    fn gauge(&mut self, c: &mut Canvas, k: usize, aside: f32, name: &str, part: f32, value: &str, bad: bool, mark: Option<(f32, bool)>, u: f32) {
        let t = theme();
        let part = part.clamp(0., 1.);
        let hot = if bad { t.bad } else { t.on };
        let unit = if k == 0 { "%" } else { "C" };
        // A bar of blocks.
        let b = Box2 { x: 30. * u + aside, y: (28. + 34. * k as f32) * u, w: 348. * u, h: 29. * u };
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
        self.mark(c, mark, [b.x + 108. * u, m], [20. * 8.6 * u, 12. * u], u);
        c.text(&mut self.fonts, Face::Clean, &format!("{value} {unit}"), 19. * u, b.x + b.w - 10. * u, m, Align::Right, if bad { [1., 0.25, 0.1, 1.] } else { t.text });
    }
    /// The game holds still behind this, or goes on if there is a friend.
    fn pause(&mut self, c: &mut Canvas, p: &Pause, u: f32) {
        let t = theme();
        let fade = |c: Rgba, a: f32| [c[0], c[1], c[2], c[3] * a];
        c.rect(Box2 { x: 0., y: 0., w: c.w, h: c.h }, 0., [0.012, 0.008, 0.004, 0.8]);
        // As wide as the window allows, up to what it is laid out for.
        let u = u.min(c.w / 1600.);
        let left = (c.w - 1472. * u) * 0.5;
        let first = Box2 { x: left.round(), y: 0., w: 390. * u, h: 0. };
        c.text(&mut self.fonts, Face::Head, p.title, if p.title.len() > 8 { 30. } else { 52. } * u, first.x, 106. * u, Align::Left, t.on);
        let rule = |c: &mut Canvas, x: f32, y: f32, w: f32| {
            c.rect(Box2 { x, y, w, h: (2. * u).max(1.) }, 0., t.dim);
            c.rect(Box2 { x, y: y - 2. * u, w: 72. * u, h: 6. * u }, 0., t.on);
        };
        rule(c, first.x, (158. * u).round(), first.w);
        let mut y = 190. * u;
        for (n, (key, what, more)) in p.acts.iter().enumerate() {
            let (b, on) = (Box2 { y: y.round(), h: 54. * u, ..first }, n == 0);
            let (ink, small) = if on { (t.on_text, t.on_text) } else { (t.text, t.soft) };
            c.rect(b, 0., if on { t.on } else { fade(t.plate, 1.1) });
            if !on {
                c.rect(Box2 { w: 4. * u, ..b }, 0., t.dim);
            }
            let x = b.x + 20. * u;
            c.text(&mut self.fonts, Face::Bold, what, 21. * u, x, b.y + 18. * u, Align::Left, ink);
            c.text(&mut self.fonts, Face::Clean, more, 14.5 * u, x, b.y + 38. * u, Align::Left, small);
            let px = 19. * u;
            let wide = (self.fonts.width(Face::Bold, key, px * 0.78) + 11. * u).max(20. * u);
            self.cap(c, key, b.x + b.w - wide - 14. * u, b.y + b.h * 0.5, px, ink, u);
            y += 64. * u;
        }
        y += 10. * u;
        for (style, text) in &p.notes {
            for l in nominal::sensors::wrap(text, 38) {
                let b = Box2 { y: y.round(), h: 30. * u, ..first };
                let ink = self.back(c, b, *style, u);
                c.text(&mut self.fonts, Face::Clean, &l, 17. * u, b.x + 14. * u, b.y + b.h * 0.5, Align::Left, ink);
                y += 30. * u;
            }
            y += 6. * u;
        }
        // What the keys do, in three columns.
        let (w, gap) = (320. * u, 36. * u);
        for (n, (head, keys)) in KEYS.iter().enumerate() {
            let x = (left + 1472. * u - w - (2 - n) as f32 * (w + gap)).round();
            c.text(&mut self.fonts, Face::Bold, head, 19. * u, x, 134. * u, Align::Left, t.on);
            rule(c, x, (158. * u).round(), w);
            let mut y = 197. * u;
            for (key, what) in *keys {
                self.cap(c, key, x, y, 18. * u, t.dim, u);
                c.text(&mut self.fonts, Face::Clean, what, 18. * u, x + w, y, Align::Right, t.text);
                c.rect(Box2 { x, y: (y + 16. * u).round(), w, h: u.max(1.) }, 0., fade(t.dim, 0.35));
                y += 34. * u;
            }
        }
        let mut y = 656. * u;
        if let Some(task) = p.task {
            let b = Box2 { x: first.x, y: y.round(), w: 1472. * u, h: 40. * u };
            c.rect(b, 0., fade(t.plate, 1.2));
            c.frame(b, 0., 1.6 * u, t.on);
            let mid = b.y + b.h * 0.5;
            c.text(&mut self.fonts, Face::Bold, "NEXT", 18. * u, b.x + 18. * u, mid, Align::Left, t.on);
            c.text(&mut self.fonts, Face::Clean, task, 18. * u, b.x + 84. * u, mid, Align::Left, t.text);
        }
        y += 72. * u;
        for (n, step) in p.steps.iter().enumerate() {
            let number = if n < 3 { ["1", "2", "3"][n] } else { "OR" };
            c.text(&mut self.fonts, Face::Bold, number, 16. * u, first.x + 18. * u, y, Align::Left, t.on);
            c.text(&mut self.fonts, Face::Clean, step, 16. * u, first.x + 84. * u, y, Align::Left, t.soft);
            y += 30. * u;
        }
    }
    /// The main menu, on a view of the ship that a run would begin with.
    fn menu(&mut self, c: &mut Canvas, m: &Menu, u: f32, cell: f32, pitch: f32) {
        use nominal::{
            editor::{line_place, ship_place, Place, START},
            parts::STARTERS,
            sensors::wrap,
        };
        let t = theme();
        let fade = |c: Rgba, a: f32| [c[0], c[1], c[2], c[3] * a];
        let area = |p: Place| Box2 {
            x: (p.x as f32 * cell).round(),
            y: (p.y as f32 * pitch).round(),
            w: (p.w as f32 * cell).round(),
            h: (p.h as f32 * pitch).round(),
        };
        // It gets dark toward the edges, behind the text.
        const BANDS: usize = 48;
        for k in 0..BANDS {
            let a = (k as f32 + 0.5) / BANDS as f32;
            let shade = |most: f32| [0.012, 0.008, 0.004, most * a * a * (3. - 2. * a)];
            let step = |from: f32, to: f32| {
                let at = |k: usize| (from + (to - from) * k as f32 / BANDS as f32).round();
                (at(k).min(at(k + 1)), (at(k + 1) - at(k)).abs())
            };
            let (x, w) = step(c.w * 0.44, 0.);
            c.rect(Box2 { x, y: 0., w, h: c.h }, 0., shade(0.9));
            let (x, w) = step(c.w * 0.64, c.w);
            c.rect(Box2 { x, y: 0., w, h: c.h }, 0., shade(0.8));
            let (y, h) = step(c.h * 0.62, c.h);
            c.rect(Box2 { x: 0., y, w: c.w, h }, 0., shade(0.85));
        }
        // The name of the game is as wide as the lines below it.
        let first = area(line_place(0));
        let px = 60. * u;
        let px = px * first.w / self.fonts.width(Face::Head, "NOMINAL", px);
        c.text(&mut self.fonts, Face::Head, "NOMINAL", px, first.x, 106. * u, Align::Left, t.on);
        let y = (158. * u).round();
        c.rect(Box2 { x: first.x, y, w: first.w, h: (2. * u).max(1.) }, 0., t.dim);
        c.rect(Box2 { x: first.x, y: y - 2. * u, w: 72. * u, h: 6. * u }, 0., t.on);
        let version = concat!("SALVAGE  /  ", env!("CARGO_PKG_VERSION"));
        c.text(&mut self.fonts, Face::Clean, version, 16. * u, first.x, 182. * u, Align::Left, t.soft);
        for (n, l) in START.iter().enumerate() {
            let (b, on) = (area(line_place(n)), n == m.marked);
            let (ink, small) = if on { (t.on_text, t.on_text) } else { (t.text, t.soft) };
            c.rect(b, 0., if on { t.on } else { fade(t.plate, 1.1) });
            if !on {
                c.rect(Box2 { w: 4. * u, ..b }, 0., t.dim);
            }
            let x = b.x + 20. * u;
            c.text(&mut self.fonts, Face::Bold, l.label, 21. * u, x, b.y + 16. * u, Align::Left, ink);
            c.text(&mut self.fonts, Face::Clean, l.note, 14.5 * u, x, b.y + 35. * u, Align::Left, small);
            let px = 19. * u;
            let wide = (self.fonts.width(Face::Bold, l.key, px * 0.78) + 11. * u).max(20. * u);
            self.cap(c, l.key, b.x + b.w - wide - 14. * u, b.y + b.h * 0.5, px, ink, u);
        }
        // What the crew is up to, below the line that began it.
        if !m.notes.is_empty() {
            let mut lines = m.notes.clone();
            lines.push((0, "ESC".into()));
            let wide = lines.iter().map(|l| self.fonts.width(Face::Clean, &l.1, 16. * u)).fold(0., f32::max);
            let y = area(line_place(START.len())).y;
            let tall = 22. * u;
            let b = Box2 { x: first.x, y, w: (wide + 36. * u).max(first.w), h: lines.len() as f32 * tall + 12. * u };
            c.rect(b, 0., fade(t.plate, 1.2));
            c.frame(b, 0., 1.6 * u, t.on);
            for (k, (style, text)) in lines.iter().enumerate() {
                let (x, mid) = (b.x + 18. * u, b.y + 6. * u + (k as f32 + 0.5) * tall);
                if *style == 0 {
                    let w = self.cap(c, text, x, mid, 16. * u, t.dim, u);
                    c.text(&mut self.fonts, Face::Clean, "LEAVE THE CREW", 14.5 * u, x + w + 9. * u, mid, Align::Left, t.soft);
                    continue;
                }
                let ink = match style {
                    2 => t.bad,
                    3 => t.on,
                    _ => t.soft,
                };
                c.text(&mut self.fonts, Face::Clean, text, 16. * u, x, mid, Align::Left, ink);
            }
        }
        // Everything about the ship, down the right.
        let (name, _, _) = STARTERS[m.ship % STARTERS.len()];
        let (x, w) = ((71. * cell).round(), (25. * cell).round());
        c.text(&mut self.fonts, Face::Head, name, 25. * u, x + w, 98. * u, Align::Right, t.text);
        c.rect(Box2 { x, y, w, h: (2. * u).max(1.) }, 0., t.dim);
        c.rect(Box2 { x: x + w - 72. * u, y: y - 2. * u, w: 72. * u, h: 6. * u }, 0., t.on);
        let mut y = first.y + 8. * u;
        for (head, rows) in [("SHE CARRIES", &m.gear), ("THE SHIP", &m.facts)] {
            c.text(&mut self.fonts, Face::Bold, head, 15. * u, x, y, Align::Left, t.on);
            y += 27. * u;
            for (name, value) in rows {
                c.text(&mut self.fonts, Face::Clean, name, 17. * u, x, y, Align::Left, t.soft);
                c.text(&mut self.fonts, Face::Bold, value, 17. * u, x + w, y, Align::Right, t.text);
                let line = Box2 { x, y: (y + 13. * u).round(), w, h: u.max(1.) };
                c.rect(line, 0., fade(t.dim, 0.35));
                y += 27. * u;
            }
            y += 20. * u;
        }
        for (n, (name, note, _)) in STARTERS.iter().enumerate() {
            let (b, on) = (area(ship_place(n)), n == m.ship);
            c.rect(b, 0., if on { fade(t.row, 0.95) } else { fade(t.plate, 0.9) });
            let rim = if on || m.over == Some(n) { t.on } else { fade(t.dim, 0.7) };
            c.frame(b, 0., if on { 2.4 } else { 1.4 } * u, rim);
            if on {
                c.rect(Box2 { h: 5. * u, ..b }, 0., t.on);
            }
            let (x, mid) = (b.x + 18. * u, b.y + 26. * u);
            let w = self.cap(c, &(n + 1).to_string(), x, mid, 19. * u, rim, u);
            let ink = if on { t.on } else { t.text };
            c.text(&mut self.fonts, Face::Bold, name, 20. * u, x + w + 12. * u, mid, Align::Left, ink);
            for (k, l) in wrap(note, 44).iter().take(2).enumerate() {
                let mid = b.y + (54. + 20. * k as f32) * u;
                c.text(&mut self.fonts, Face::Clean, l, 15.5 * u, x, mid, Align::Left, t.soft);
            }
        }
        if !m.message.is_empty() {
            let r = Run { row: 50, col: 0, style: 4, text: m.message.clone() };
            self.plate(c, &r, c.w * 0.5, 812. * u, Align::Middle, u);
        }
        // The keys, in the middle of the last line.
        let keys = [("UP / DOWN", "MENU"), ("LEFT / RIGHT", "SHIP"), ("DRAG", "LOOK AROUND"), ("WHEEL", "ZOOM")];
        let (px, gap) = (15. * u, 9. * u);
        let widths = keys.map(|(k, what)| {
            let cap = (self.fonts.width(Face::Bold, k, px * 0.78) + 11. * u).max(20. * u);
            cap + gap + self.fonts.width(Face::Clean, what, px)
        });
        let mut x = (c.w - widths.iter().sum::<f32>() - 90. * u) * 0.5;
        for ((k, what), w) in keys.iter().zip(widths) {
            let cap = self.cap(c, k, x.round(), 860. * u, px, t.dim, u);
            c.text(&mut self.fonts, Face::Clean, what, px, x + cap + gap, 860. * u, Align::Left, t.soft);
            x += w + 30. * u;
        }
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
                    let head = r.text.trim().rsplit("   ").next().unwrap_or("SHIPYARD");
                    let px = 30. * u;
                    c.text(&mut self.fonts, Face::Head, head, px, 34. * u, y, Align::Left, t.on);
                } else if r.row >= 48 {
                    self.plate(c, r, c.w * 0.5, y, Align::Middle, u);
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
