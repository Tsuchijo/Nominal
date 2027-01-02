//! The pages of the sensor station. Whoever sits there sees them all over the window, with
//! the mouse free, and everybody else on its glass and on the walls of a viewing room. All of
//! them are places in space that are looked at in the same way as a ship in the shipyard.
//! What is picked and where it is looked at from is only known here. What matters to the ship
//! goes to sensors.rs.
use crate::{
    heavens::{self, Ghost, Scene, SMALL},
    paint::{rgb, Align, Face, Painter},
    portrait,
    quads::{Box2, Canvas, Rgba},
};
use glam::{Quat, Vec3};
use nominal::{
    coop::Action,
    encounter::Vessel,
    figure,
    journey::{Chart, Kind, Stop, BEACONS, SENSORS},
    life::Supply,
    objectives,
    scan::Pick,
    sensors::{wrap, Key, Page, PAGES},
    ship::{Power, Role},
    sim::{Mode, Sim, SCOPE as LENS},
    space::{Dice, Planet},
    track::{Blip, Target},
    switches::{Button, Work},
    wardrobe::Look,
};
use std::{f32::consts::TAU, time::Instant};
const TEXT: Rgba = rgb(0xFFC062, 1.);
const DIM: Rgba = rgb(0xC98324, 1.);
const ON: Rgba = rgb(0xFFA826, 1.);
const BAD: Rgba = rgb(0xFF6A45, 1.);
const PICK: Rgba = rgb(0x7DF3DC, 1.);
const GATE: Rgba = rgb(0xA9EEFF, 1.);
const INK: Rgba = rgb(0x1A0D00, 1.);
const PLATE: Rgba = rgb(0x090503, 0.95);
const LINE: Rgba = rgb(0xB9742A, 1.);
/// How near the mouse has to be to something, and how far a card is from what it is about.
const NEAR: f32 = 22.;
const GAP: f32 = 34.;
/// How much of the height of the window the glass takes.
const SHARE: f32 = 0.76;
/// How far the dots go on the map of a system that show what the crew has seen, and how far
/// apart they are, in AU.
const SPAN: f32 = 21.;
const GRID_STEP: f32 = 0.7;
/// How many parts of another ship are marked, besides its weapons.
const MOST: usize = 7;
fn faint(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * a]
}
fn money(x: f32) -> String {
    let n = format!("{:.0}", x.abs());
    let mut out = String::new();
    for (k, c) in n.chars().enumerate() {
        if k > 0 && (n.len() - k) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{}{out} cr", if x < 0. { "-" } else { "" })
}
fn metres(m: f32) -> String {
    if m < 1000. { format!("{m:.0} m") } else { format!("{:.1} km", m / 1000.) }
}
/// Where something is looked at from.
#[derive(Clone, Copy, Debug, Default)]
struct Cam {
    yaw: f32,
    pitch: f32,
    dist: f32,
    focus: Vec3,
}
impl Cam {
    fn turn(&self) -> Quat {
        Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch)
    }
    fn eye(&self) -> Vec3 {
        self.focus + self.turn() * Vec3::Z * self.dist
    }
}
/// Something on one of the pages.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    Stop(usize),
    Star(usize),
    Blip(Target),
    /// The ship that the station is on.
    Own,
    Part(Pick),
    /// A hatch that leads into the ship that is looked at.
    Way(usize),
    Room(usize),
}
/// What a key or a button does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Do {
    Press(Key),
    /// Another system.
    View(usize),
    Cut,
    Back,
    /// Unfold one of the objectives, or fold it up.
    Goal(u32),
}
/// What is seen of the station by the one who sits there.
#[derive(Default)]
pub struct Nav {
    open: bool,
    page: Page,
    cams: [Cam; 4],
    goals: [Option<Cam>; 4],
    pick: Option<Item>,
    hover: Option<Item>,
    /// Another system than the one that they are in.
    system: Option<usize>,
    /// Where the crew was, and which ship was looked at closely.
    stop: (usize, usize),
    close: Option<usize>,
    /// The ship is one of somebody else, whose doors can be taken over.
    foreign: bool,
    /// The near half of the ship is not there.
    cut: bool,
    /// Where the cursor is in the picture, 0 to 1, and how large that is. The mouse itself
    /// stays captured. `drag` is how far it went with the button down.
    pub mouse: [f32; 2],
    drag: Option<f32>,
    /// Shift is down, and a click adds to the way.
    pub more: bool,
    size: [f32; 2],
    marks: Vec<(Item, [f32; 2], Option<Box2>)>,
    buttons: Vec<(Box2, &'static str, Do)>,
    clicked: Option<(Instant, Item)>,
    /// The objective that is unfolded.
    goal: Option<u32>,
    /// What the ship has to be told.
    pub wants: Vec<Action>,
    rocks: Option<(usize, Vec<(Vec3, f32)>)>,
}
/// Whether the pages are all over the window.
pub fn open(s: &Sim) -> bool {
    s.mode == Mode::Console(Role::Nav) && !s.help && !s.paused && !s.flying_free() && s.trip().is_none() && !s.crew.lost
}
/// Metres from the middle of this ship, among the stars.
fn off(s: &Sim, o: &Vessel, cell: Vec3) -> Vec3 {
    o.flight.pos + o.flight.attitude * ((cell - o.flight.pivot) * 0.05) - s.flight.pos
}
/// How long a hull is, in metres.
fn long((lo, hi): (Vec3, Vec3)) -> f32 {
    ((hi - lo).max_element() * 0.05).max(8.)
}
fn middle(s: &Sim) -> Vec3 {
    ((s.girth.0 + s.girth.1) * 0.5 - s.flight.pivot) * 0.05
}
fn base(s: &Sim, page: Page) -> Cam {
    match page {
        Page::System => Cam { yaw: -0.62, pitch: -0.5, dist: 41., focus: Vec3::new(0., -0.8, 0.) },
        Page::Sector => {
            let all: Vec<Vec3> = s.run().map_or(Vec::new(), |r| r.systems.iter().filter(|y| y.seen).map(|y| y.pos).collect());
            let mid = all.iter().sum::<Vec3>() / all.len().max(1) as f32;
            Cam { yaw: -0.3, pitch: -0.36, dist: 92., focus: mid + Vec3::NEG_Y }
        }
        Page::Tactical => {
            // Everything of interest, with the planet of this place behind it.
            let near = s.contacts().into_iter().filter(|b| matches!(b.target, Target::Ship(_) | Target::Gate));
            let far = near.map(|b| b.range).filter(|r| *r < 600.).fold(0., f32::max);
            Cam { yaw: 0.05, pitch: -0.36, dist: (far * 2.6).clamp(260., 1150.), focus: Vec3::ZERO }
        }
        Page::Life => Cam { yaw: 0.75, pitch: -0.46, dist: long(s.girth) * 1.35 + 4., focus: middle(s) },
    }
}
fn range(page: Page) -> [f32; 2] {
    match page {
        Page::System => [1.6, 80.],
        Page::Sector => [20., 240.],
        Page::Tactical => [34., 4200.],
        Page::Life => [9., 120.],
    }
}
fn chart_of(s: &Sim, system: Option<usize>) -> Option<Chart> {
    let run = s.run()?;
    Some(match system {
        Some(n) => run.survey(n),
        None => Chart { stops: run.stops.clone(), planets: run.planets.clone() },
    })
}
impl Nav {
    /// Follow what the ship knows, and ease over to where something is looked at from.
    pub fn step(&mut self, s: &Sim, dt: Option<f32>) {
        if !open(s) {
            self.open = false;
            return;
        }
        let page = s.nav.page;
        let stop = s.run().map_or((0, 0), |r| (r.here, r.at));
        if !self.open {
            *self = Nav { open: true, page, stop, mouse: [0.5, 0.55], foreign: !s.known(), ..Default::default() };
            for (p, _) in PAGES {
                self.cams[p as usize] = base(s, p);
            }
            self.close = None;
            if self.foreign && page != Page::Tactical {
                self.press(Key::Page(Page::Tactical));
            } else if self.foreign {
                self.look_at_own(s);
            }
        }
        if self.page != page {
            let was = self.system;
            (self.page, self.pick, self.cut) = (page, None, false);
            let k = page as usize;
            (self.cams[k], self.goals[k]) = (base(s, page), None);
            if page == Page::Sector {
                self.pick = was.map(Item::Star);
            }
            if page == Page::Tactical && self.foreign {
                self.look_at_own(s);
            }
        }
        if self.stop != stop {
            (self.stop, self.system, self.pick) = (stop, None, None);
        }
        let subject = s.subject().filter(|_| s.nav.close && page == Page::Tactical);
        let slot = subject.map(|o| o.slot);
        if self.close != slot {
            (self.close, self.pick, self.cut) = (slot, None, false);
            let now = self.cams[2];
            let next = match subject {
                Some(o) => Cam { dist: long(o.girth) * 1.6 + 4., ..now },
                None => Cam { yaw: now.yaw, ..base(s, Page::Tactical) },
            };
            self.goals[2] = Some(next);
        }
        let k = page as usize;
        let (c, g) = (&mut self.cams[k], &mut self.goals[k]);
        if let Some(o) = subject {
            // It may be on the move.
            let at = off(s, o, (o.girth.0 + o.girth.1) * 0.5);
            match g {
                Some(g) => g.focus = at,
                None => c.focus = at,
            }
        }
        if let Some(to) = *g {
            let e = |rate: f32| dt.map_or(1., |dt| 1. - (-dt * rate).exp());
            let closer = to.dist < c.dist;
            c.yaw += (to.yaw - c.yaw) * e(9.);
            c.pitch += (to.pitch - c.pitch) * e(9.);
            c.dist *= (to.dist / c.dist).powf(e(if closer { 7. } else { 10. }));
            c.focus = c.focus.lerp(to.focus, e(if closer { 14. } else { 8. }));
            if (to.dist / c.dist).ln().abs() < 0.002 && c.focus.distance(to.focus) < c.dist * 0.001 {
                *g = None;
            }
        }
    }
    fn look_at_own(&mut self, s: &Sim) {
        self.pick = Some(Item::Own);
        self.cams[2] = Cam { dist: long(s.girth) * 1.8 + 4., focus: middle(s), ..self.cams[2] };
        self.foreign = false;
    }
    /// The eye and what is left out in front of it, for the world's own renderer.
    pub fn scope(&self, s: &Sim) -> Option<((Vec3, Quat), f32)> {
        if !self.open || self.page != Page::Tactical || !s.nav_lit() {
            return None;
        }
        let c = &self.cams[2];
        let eye = s.local(s.flight.pos + c.eye());
        let cut = if self.cut { c.dist * 20. } else { 0. };
        Some(((eye, (s.flight.attitude.inverse() * c.turn()).normalize()), cut))
    }
    fn press(&mut self, k: Key) {
        self.wants.push(Action::Sense(k));
    }
    fn go(&mut self, s: &Sim, d: Do) {
        match d {
            Do::Press(k) => {
                if k == Key::Page(Page::System) {
                    if self.page == Page::System && self.system.is_some() {
                        self.pick = None;
                    }
                    self.system = None;
                }
                self.press(k);
            }
            Do::View(n) => {
                if !s.run().is_some_and(|r| r.systems[n].seen) {
                    return;
                }
                self.system = Some(n).filter(|n| s.run().is_some_and(|r| r.here != *n));
                self.press(Key::Page(Page::System));
            }
            Do::Cut => self.cut = !self.cut && self.close.is_some(),
            Do::Goal(id) => self.goal = Some(id).filter(|_| self.goal != Some(id)),
            Do::Back if self.close.is_some() => self.press(Key::Scan(None)),
            Do::Back if self.page == Page::System && self.system.is_some() => self.press(Key::Page(Page::Sector)),
            Do::Back => self.wants.push(Action::Interact),
        }
    }
    /// A key by the name that it has on its cap. False if it does nothing here.
    pub fn key(&mut self, s: &Sim, name: &str) -> bool {
        if let Some((.., d)) = self.buttons.iter().find(|b| b.1 == name).copied() {
            self.go(s, d);
            return true;
        }
        let page = name.parse::<usize>().ok().and_then(|n| PAGES.get(n.wrapping_sub(1)));
        if let Some((p, _)) = page {
            self.go(s, Do::Press(Key::Page(*p)));
            return true;
        }
        match name {
            "ESC" => self.go(s, Do::Back),
            "F" => self.wants.push(Action::Interact),
            "V" => self.go(s, Do::Cut),
            "+" | "-" => self.zoom(s, if name == "+" { 1.3 } else { -1.3 }),
            "R" => self.reset(s),
            "NEXT" | "PREV" => self.walk(if name == "NEXT" { 1 } else { -1 }),
            _ => return false,
        }
        true
    }
    /// The mouse was clicked while they look around the room. The keypad works this view.
    /// The ship does the rest.
    pub fn touch(&mut self, s: &Sim) {
        match s.aimed_handle().filter(|_| s.nav_lit() && !s.crew.suited).map(|w| w.work) {
            Some(Work::Sensor(Button::Page(Page::System))) => self.system = None,
            Some(Work::Sensor(Button::Step(by))) => self.walk(by),
            Some(Work::Sensor(b @ (Button::Zoom(_) | Button::Reset))) => {
                self.key(s, b.key());
            }
            _ => {}
        }
        self.wants.push(Action::Primary);
    }
    /// Let go of the ball.
    pub fn rest(&mut self) {
        self.drag = None;
    }
    /// The view of this page as it was to begin with.
    fn reset(&mut self, s: &Sim) {
        let start = base(s, self.page);
        let to = match s.subject().filter(|_| self.close.is_some()) {
            Some(o) => Cam { dist: long(o.girth) * 1.6 + 4., focus: off(s, o, (o.girth.0 + o.girth.1) * 0.5), ..start },
            None => start,
        };
        let k = self.page as usize;
        self.goals[k] = Some(to);
        // The short way around.
        let c = &mut self.cams[k];
        c.yaw -= ((c.yaw - to.yaw) / TAU).round() * TAU;
    }
    /// Pick the next of all that there is.
    fn walk(&mut self, by: i32) {
        let all: Vec<Item> = self.marks.iter().map(|m| m.0).collect();
        if all.is_empty() {
            return;
        }
        let at = all.iter().position(|i| Some(*i) == self.pick);
        let next = at.map_or(0, |k| (k as i32 + by).rem_euclid(all.len() as i32));
        self.pick = Some(all[next as usize]);
    }
    /// The mouse was dragged, in heights of the picture. Gives how far that turned.
    fn orbit(&mut self, by: [f32; 2]) -> [f32; 2] {
        let turn = by.map(|n| n * 5.);
        let k = self.page as usize;
        for c in std::iter::once(&mut self.cams[k]).chain(&mut self.goals[k]) {
            c.yaw -= turn[0];
            c.pitch = (c.pitch - turn[1]).clamp(-1.5, 1.5);
        }
        turn
    }
    /// Closer for more than 0. It never leaves the page.
    pub fn zoom(&mut self, s: &Sim, n: f32) {
        let by = (-n * 0.2).clamp(-0.26, 0.26);
        let k = self.page as usize;
        let [least, most] = range(self.page);
        let mut to = self.goals[k].unwrap_or(self.cams[k]);
        let far = to.dist * by.exp();
        let own = self.close.is_some();
        // Closing in leads to what is picked, or else to what is under the mouse.
        let at = self.pick.or(self.hover).and_then(|i| self.place(s, i));
        if let Some(at) = at.filter(|_| by < 0. && !own) {
            to.focus = to.focus.lerp(at, (-by * 2.6).clamp(0., 0.7));
        }
        if by > 0. && !own {
            to.focus = to.focus.lerp(base(s, self.page).focus, (by * 1.6).clamp(0., 0.7));
        }
        to.dist = if own { far.clamp(9., 300.) } else { far.clamp(least, most * 1.6) };
        self.goals[k] = Some(to);
    }
    fn place(&self, s: &Sim, i: Item) -> Option<Vec3> {
        match i {
            Item::Stop(k) => chart_of(s, self.system)?.stops.get(k).map(|p| p.pos),
            Item::Star(n) => s.run()?.systems.get(n).map(|y| y.pos),
            Item::Blip(t) => s.contacts().into_iter().find(|b| b.target == t).map(|b| b.pos - s.flight.pos),
            Item::Own => Some(middle(s)),
            Item::Room(pod) => s.room_box(pod).map(|(a, b)| ((a + b) * 32. - s.flight.pivot) * 0.05),
            Item::Part(_) | Item::Way(_) => None,
        }
    }
    fn at(&self) -> [f32; 2] {
        [self.mouse[0] * self.size[0], self.mouse[1] * self.size[1]]
    }
    fn under(&self, s: &Sim, u: f32) -> Option<Item> {
        let [x, y] = self.at();
        if self.buttons.iter().any(|b| within(&b.0, [x, y])) {
            return None;
        }
        let far = |p: [f32; 2]| (p[0] - x).hypot(p[1] - y);
        let near = self.marks.iter().filter(|m| far(m.1) < NEAR * u);
        let near = near.min_by(|a, b| far(a.1).total_cmp(&far(b.1)));
        let named = || self.marks.iter().find(|m| m.2.is_some_and(|b| within(&b, [x, y])));
        near.or_else(named).map(|m| m.0).or_else(|| self.room_under(s, [x, y]))
    }
    /// The first room behind the mouse.
    fn room_under(&self, s: &Sim, at: [f32; 2]) -> Option<Item> {
        if self.page != Page::Life {
            return None;
        }
        let v = View::new(&self.cams[3], self.size, 0.1);
        let way = v.ray(at);
        let hit = |pod: usize| {
            let (lo, hi) = s.room_box(pod)?;
            let [a, b] = [lo, hi].map(|p| ((p * 64. - s.flight.pivot) * 0.05 - v.eye) / way);
            let (from, to) = (a.min(b).max_element(), a.max(b).min_element());
            (to > from.max(0.)).then_some((from, Item::Room(pod)))
        };
        let all = s.rooms().into_iter().filter_map(hit);
        all.min_by(|a, b| a.0.total_cmp(&b.0)).map(|h| h.1)
    }
    /// The mouse moved by so much of the height of the picture. Gives how far that turned
    /// what is looked at, for the trackball.
    pub fn slide(&mut self, [x, y]: [f32; 2]) -> [f32; 2] {
        if let Some(far) = &mut self.drag {
            *far += x.abs() + y.abs();
            return if *far > 0.01 { self.orbit([x, y]) } else { [0.; 2] };
        }
        let [w, h] = self.size.map(|n| n.max(1.));
        self.mouse = [self.mouse[0] + x / SHARE * h / w, self.mouse[1] + y / SHARE].map(|v| v.clamp(0., 1.));
        [0.; 2]
    }
    pub fn button(&mut self, s: &Sim, down: bool) {
        if down {
            self.drag = Some(0.);
        } else if self.drag.take().is_some_and(|far| far <= 0.01) {
            self.click(s);
        }
    }
    fn click(&mut self, s: &Sim) {
        let at = self.at();
        if let Some((.., d)) = self.buttons.iter().find(|b| within(&b.0, at)).copied() {
            return self.go(s, d);
        }
        let hit = self.under(s, self.size[1] / 900.);
        let twice = self.clicked.take().is_some_and(|(t, i)| t.elapsed().as_secs_f32() < 0.4 && Some(i) == hit);
        self.clicked = hit.map(|i| (Instant::now(), i));
        self.pick = hit;
        if self.more {
            self.clicked = None;
            match hit {
                Some(Item::Stop(k)) if self.system.is_none() => self.press(Key::Add(k)),
                Some(Item::Star(n)) => self.press(Key::Past(n)),
                _ => {}
            }
            return;
        }
        if let (true, Some(Item::Star(n))) = (twice, hit) {
            self.go(s, Do::View(n));
        }
    }
    /// For test pictures.
    pub fn pose(&mut self, s: &Sim, what: &str) {
        self.step(s, None);
        match what {
            "gate" => self.pick = s.run().and_then(|r| r.stops.iter().position(|t| t.on.is_some())).map(Item::Stop),
            "next" => self.pick = s.run().and_then(|r| r.dest).map(Item::Stop),
            "course" => self.pick = s.run().and_then(|r| r.marks.get(1).copied()).map(Item::Stop),
            "course-sector" => self.pick = s.run().and_then(|r| r.gate).map(Item::Star),
            "around" => self.pick = s.run().and_then(|r| r.end()).map(Item::Stop),
            "star" => self.pick = s.run().map(|r| Item::Star(r.here)),
            "ship" => self.pick = s.others().next().map(|o| Item::Blip(Target::Ship(o.slot))),
            "room" => self.pick = s.rooms().get(1).map(|r| Item::Room(*r)),
            "cut" => self.cut = true,
            "goals" => self.goal = s.objectives().first().map(|o| o.id),
            "part" => self.pick = s.survey_of_other().and_then(|v| v.entries.first()?.parts.first()).map(|p| Item::Part(p.pick)),
            _ => {}
        }
        if let Some(n) = what.strip_prefix("view").and_then(|n| n.parse().ok()) {
            self.system = Some(n);
        }
        if let Some(n) = what.strip_prefix("near").and_then(|n| n.parse::<f32>().ok()) {
            let at = s.run().map(|r| r.stops[r.at].pos);
            self.cams[0] = Cam { dist: n, focus: at.unwrap_or_default(), ..self.cams[0] };
        }
    }
}
fn within(b: &Box2, [x, y]: [f32; 2]) -> bool {
    (b.x..b.x + b.w).contains(&x) && (b.y..b.y + b.h).contains(&y)
}
/// From places in space to those in the picture.
struct View {
    eye: Vec3,
    turn: Quat,
    w: f32,
    h: f32,
    near: f32,
}
impl View {
    fn new(c: &Cam, [w, h]: [f32; 2], near: f32) -> Self {
        Self { eye: c.eye(), turn: c.turn(), w, h, near }
    }
    /// And how far in front of the eye it is.
    fn spot(&self, p: Vec3) -> Option<([f32; 2], f32)> {
        self.flat(self.turn.inverse() * (p - self.eye))
    }
    fn flat(&self, v: Vec3) -> Option<([f32; 2], f32)> {
        let far = -v.z;
        let k = self.h * 0.5 / (LENS * far);
        (far >= self.near * 0.99).then(|| ([self.w * 0.5 + v.x * k, self.h * 0.5 - v.y * k], far))
    }
    fn ray(&self, [x, y]: [f32; 2]) -> Vec3 {
        let k = LENS / (self.h * 0.5);
        self.turn * Vec3::new((x - self.w * 0.5) * k, (self.h * 0.5 - y) * k, -1.)
    }
    fn line(&self, c: &mut Canvas, a: Vec3, b: Vec3, wide: f32, ink: Rgba) {
        let q = self.turn.inverse();
        let (mut a, mut b) = (q * (a - self.eye), q * (b - self.eye));
        if a.z > b.z {
            std::mem::swap(&mut a, &mut b);
        }
        if a.z > -self.near {
            return;
        }
        if b.z > -self.near {
            b = a.lerp(b, (-self.near - a.z) / (b.z - a.z));
        }
        let (Some((a, _)), Some((b, _))) = (self.flat(a), self.flat(b)) else { return };
        let outside = |k: usize, most: f32| a[k].max(b[k]) < 0. || a[k].min(b[k]) > most;
        if !outside(0, self.w) && !outside(1, self.h) {
            c.line(a, b, wide, ink);
        }
    }
    /// A circle, or as much of it as `show` lets through.
    fn ring(&self, c: &mut Canvas, mid: Vec3, [x, y]: [Vec3; 2], n: usize, wide: f32, ink: impl Fn(f32, Vec3) -> Rgba) {
        let at = |k: usize| {
            let a = k as f32 / n as f32 * TAU;
            mid + x * a.cos() + y * a.sin()
        };
        for k in 0..n {
            let (a, b) = (at(k), at(k + 1));
            let ink = ink(k as f32 / n as f32, (a + b) * 0.5);
            if ink[3] > 0.01 {
                self.line(c, a, b, wide, ink);
            }
        }
    }
    /// Whether any of these balls is in front of a place.
    fn hidden(&self, p: Vec3, balls: &[(Vec3, f32)]) -> bool {
        let to = p - self.eye;
        let far = to.length();
        let way = to / far.max(1e-6);
        balls.iter().any(|(at, r)| {
            let q = *at - self.eye;
            let along = q.dot(way);
            along > 0. && along < far && (q - way * along).length() < *r
        })
    }
    /// Down to the plane that everything is measured from.
    fn stem(&self, c: &mut Canvas, p: Vec3, r: f32, ink: Rgba, u: f32) {
        let foot = p.with_y(0.);
        if p.y.abs() > r * 0.4 {
            self.line(c, foot, p, 1.2 * u, ink);
            self.ring(c, foot, [Vec3::X * r, Vec3::Z * r], 12, 1.2 * u, |_, _| ink);
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Glyph {
    None,
    Station,
    /// One that is out of range.
    Outline,
    Gate,
    Fuel,
    Wreck,
    Rock,
    /// Of ice, with a tail.
    Comet,
    Signal,
    /// Something to do.
    Goal,
    Ship,
    Dot,
}
fn glyph(c: &mut Canvas, g: Glyph, p: [f32; 2], r: f32, u: f32, ink: Rgba) {
    let wide = 1.8 * u;
    match g {
        Glyph::None | Glyph::Signal => {}
        Glyph::Station => c.shape(p, r, 4, 0., 0., ink),
        Glyph::Outline => c.shape(p, r, 4, 0., wide, ink),
        Glyph::Fuel => {
            // A drop.
            let at = [p[0], p[1] + r * 0.3];
            c.arc(at, r * 0.33, r * 0.66, 0., 1., ink);
            c.shape([p[0], p[1] - r * 0.28], r * 0.72, 3, 0., 0., ink);
        }
        Glyph::Gate => {
            c.arc(p, r, wide, 0., 1., ink);
            c.arc(p, r * 0.45, wide, 0., 1., ink);
        }
        Glyph::Wreck => {
            for k in [-1., 1.] {
                let q = r * 0.8;
                c.line([p[0] - q, p[1] - q * k], [p[0] + q, p[1] + q * k], wide, ink);
            }
        }
        Glyph::Rock => c.shape(p, r, 6, 0., wide, ink),
        Glyph::Comet => {
            let [x, y] = [p[0] - r * 0.45, p[1] + r * 0.45];
            c.shape([x, y], r * 0.75, 6, 0., wide, ink);
            for (a, b) in [(0.2, 0.95), (0.62, 0.62), (0.95, 0.2)] {
                let long = if a == b { 1.75 } else { 1.05 };
                c.line([x + a * r, y - b * r], [x + a * r + long * r * 0.7, y - b * r - long * r * 0.7], wide, ink);
            }
        }
        Glyph::Goal => {
            c.arc(p, r * 1.3, wide, 0., 1., ink);
            c.arc(p, r * 0.25, r * 0.5, 0., 1., ink);
        }
        Glyph::Ship => c.shape(p, r * 1.1, 3, 0., 0., ink),
        Glyph::Dot => c.arc(p, r * 0.3, r * 0.6, 0., 1., ink),
    }
}
fn bracket(c: &mut Canvas, [x, y]: [f32; 2], r: f32, u: f32, ink: Rgba) {
    let q = r * 0.45;
    for (a, b) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
        let at = [x + a * r, y + b * r];
        c.line(at, [at[0], at[1] - b * q], 2. * u, ink);
        c.line(at, [at[0] - a * q, at[1]], 2. * u, ink);
    }
}
/// Something to draw over the picture.
struct Pin {
    item: Item,
    at: Vec3,
    glyph: Glyph,
    ink: Rgba,
    name: String,
    /// Its name always shows, and it can be gone to.
    strong: bool,
    ok: bool,
    /// Too small to be seen by itself from farther off than this.
    near: f32,
    locked: bool,
}
/// A name, a few facts, and what can be done.
#[derive(Default)]
struct Card {
    title: String,
    facts: Vec<(String, Rgba)>,
    acts: Vec<(&'static str, String, Do)>,
}
/// What the crew does not finish if it goes to another system now.
fn stays(s: &Sim) -> Option<(String, Rgba)> {
    let n = s.bound_here().count();
    let what = match s.bound_here().next()?.mark() {
        name if n == 1 => name.to_owned(),
        _ => format!("{n} tasks"),
    };
    Some((format!("Leaves behind: {what}"), BAD))
}
fn stop_look(s: &Sim, k: usize, p: &Stop) -> (Glyph, Rgba) {
    match p.kind {
        _ if p.task.is_some() => (Glyph::Goal, BAD),
        Kind::Gate if p.name == "WARP GATE" => (Glyph::Gate, GATE),
        Kind::Station | Kind::Gate if !p.known => (Glyph::Outline, if s.wanted(k) { BAD } else { ON }),
        Kind::Fuel => (Glyph::Fuel, ON),
        // Nothing is left there.
        Kind::Outpost if !s.wanted(k) => (Glyph::Goal, DIM),
        kind if p.seen && !kind.port() && kind != Kind::Outpost => (Glyph::Dot, DIM),
        Kind::Station | Kind::Gate => (Glyph::Station, if s.wanted(k) { BAD } else { ON }),
        Kind::Wreck => (Glyph::Wreck, ON),
        Kind::Rock if p.offer.is_some_and(|c| c.metals[nominal::asteroid::ICE] > 0.) => (Glyph::Comet, ON),
        Kind::Rock => (Glyph::Rock, ON),
        Kind::Signal => (Glyph::Signal, ON),
        _ => (Glyph::Goal, BAD),
    }
}
/// What is wrong in a room, if anything is.
fn trouble(s: &Sim, pod: usize) -> Option<&'static str> {
    if s.burning(pod) {
        return Some("FIRE");
    }
    if s.dumping(pod) {
        return Some("VENTING");
    }
    if let Some(v) = s.valve_of(pod) {
        match v.supply {
            Supply::Open => return Some("OPEN TO SPACE"),
            Supply::Pumped | Supply::Good | Supply::Filling | Supply::Backup | Supply::Vented => {}
            _ if v.air < 0.02 => return Some("NO AIR"),
            Supply::Leaking => return Some("LEAK"),
            _ => return Some("NO OXYGEN"),
        }
    }
    (!s.linked(pod)).then_some("CUT OFF")
}
/// What is on a page for one picture.
struct Sheet<'a> {
    s: &'a Sim,
    v: View,
    u: f32,
    time: f32,
    pins: Vec<Pin>,
    home: Option<Vec3>,
    card: Option<Card>,
    title: String,
    under: Vec<(String, Rgba)>,
}
impl Painter {
    /// A page of the station, `u` being how large letters are. `nav` is what the one at the
    /// station looks at. Without, it is for the glass. Gives what goes behind it, if that is
    /// not the world itself.
    pub fn station(&mut self, s: &Sim, nav: Option<&mut Nav>, page: Page, size: [f32; 2], u: f32, time: f32) -> (Canvas, Scene) {
        let mut c = Canvas::new(size[0], size[1]);
        c.loose = true;
        let own = nav.is_some();
        let mut spare = Nav::default();
        let nav = nav.unwrap_or(&mut spare);
        nav.size = size;
        if !s.nav_lit() {
            (nav.marks, nav.buttons) = Default::default();
            if own {
                c.text(&mut self.fonts, Face::Head, "NO POWER", 22. * u, size[0] * 0.5, size[1] * 0.5, Align::Middle, BAD);
                self.hints(&mut c, &[("ESC", "Stand up")], u);
            }
            let dark = Scene { rows: heavens::empty(), eye: Vec3::ZERO, turn: Quat::IDENTITY, lens: LENS, ghost: None };
            return (c, dark);
        }
        if own {
            nav.hover = nav.under(s, u).filter(|_| !s.glancing());
        } else {
            // The trackball turns it.
            let mut b = base(s, page);
            let [x, y] = s.nav.ball;
            (b.yaw, b.pitch) = (b.yaw - x, (b.pitch + y).clamp(-1.5, 1.5));
            b.dist *= (-s.nav.zoom).exp2();
            nav.cams[page as usize] = b;
        }
        let cam = nav.cams[page as usize];
        let near = match page {
            Page::System => 0.02,
            Page::Sector => 0.2,
            _ => 0.5,
        };
        let mut a = Sheet {
            s,
            v: View::new(&cam, size, near),
            u,
            time,
            pins: Vec::new(),
            home: None,
            card: None,
            title: String::new(),
            under: Vec::new(),
        };
        let mut scene = Scene { rows: heavens::empty(), eye: cam.eye(), turn: cam.turn(), lens: LENS, ghost: None };
        match page {
            Page::System => a.system(&mut c, nav, &mut scene),
            Page::Sector => a.sector(&mut c, nav, &mut scene),
            Page::Tactical if nav.close.is_some() => a.hull(&mut c, nav),
            Page::Tactical => a.tactical(&mut c, nav, &mut scene),
            Page::Life => a.life(&mut c, nav, &mut scene),
        }
        let at = self.pins(&mut c, nav, &a, &cam, page, own);
        nav.buttons.clear();
        self.head(&mut c, nav, &a, page, own);
        if own && page == Page::System && s.run().is_some() {
            self.legend(&mut c, u);
        }
        let goals = match page {
            Page::System | Page::Sector if own => self.goals(&mut c, nav, s, u),
            _ => Vec::new(),
        };
        if let (Some(at), Some(card), true) = (at, &a.card, own) {
            self.card(&mut c, nav, card, at, u);
        }
        // The card is in front of them.
        nav.buttons.extend(goals);
        if own && !s.glancing() {
            // The cursor, on top of everything.
            let ([x, y], q) = (nav.at(), std::f32::consts::FRAC_1_SQRT_2);
            for (r, ink) in [(12.5, INK), (9., PICK)] {
                let k = q * 9.6 * u;
                c.shape([x + k, y + k], r * u, 3, -0.125, 0., ink);
            }
        }
        (c, scene)
    }
    /// Text over a picture. Gives the box that it is in.
    fn label(&mut self, c: &mut Canvas, text: &str, [x, y]: [f32; 2], px: f32, ink: Rgba, solid: bool) -> Box2 {
        let wide = self.fonts.width(Face::Bold, text, px);
        let b = Box2 { x: x - px * 0.35, y: y - px * 0.68, w: wide + px * 0.7, h: px * 1.36 };
        c.rect(b, 0., if solid { ink } else { [0.02, 0.012, 0.01, 0.62 * ink[3]] });
        c.text(&mut self.fonts, Face::Bold, text, px, x, y, Align::Left, if solid { INK } else { ink });
        b
    }
    fn pins(&mut self, c: &mut Canvas, nav: &mut Nav, a: &Sheet, cam: &Cam, page: Page, own: bool) -> Option<[f32; 2]> {
        let (u, px) = (a.u, 14. * a.u);
        nav.marks.clear();
        let mut all: Vec<_> = a.pins.iter().filter_map(|p| a.v.spot(p.at).map(|(at, far)| (p, at, far))).collect();
        let seen = |at: &[f32; 2]| (-20. ..c.w + 20.).contains(&at[0]) && (-20. ..c.h + 20.).contains(&at[1]);
        all.retain(|p| seen(&p.1));
        let (pick, hover) = (nav.pick, nav.hover);
        let sort = |p: &(&Pin, [f32; 2], f32)| {
            let on = |i: Option<Item>| i != Some(p.0.item);
            (on(pick), on(hover), !p.0.strong)
        };
        all.sort_by(|a, b| sort(a).cmp(&sort(b)).then(a.2.total_cmp(&b.2)));
        let mut used: Vec<Box2> = Vec::new();
        let home = a.home.and_then(|h| a.v.spot(h)).map(|h| h.0);
        let least = if page == Page::Tactical { 200. } else { 6. };
        let home = home.filter(|h| seen(h) && cam.dist > least && page != Page::Life);
        if let Some([x, y]) = home {
            used.push(Box2 { x: x - 20. * u, y: y - 45. * u, w: 40. * u, h: 34. * u });
        }
        let clash = |b: &Box2, all: &[Box2]| all.iter().any(|a| b.x < a.x + a.w && b.x + b.w > a.x && b.y < a.y + a.h && b.y + b.h > a.y);
        let mut card = None;
        for (p, at, far) in all {
            let (sel, hot) = (pick == Some(p.item), hover == Some(p.item));
            let ink = faint(p.ink, if p.ok || hot { 1. } else { 0.4 });
            let mut mark = (p.item, at, None);
            if sel {
                card = Some(at);
            }
            if far > p.near || p.item == Item::Own {
                let r = if matches!(p.glyph, Glyph::Station | Glyph::Gate) { 7. } else { 6. };
                self.symbol(c, p.glyph, at, r, u, ink);
            }
            if p.locked {
                bracket(c, at, 22. * u, u, BAD);
            }
            if (sel || hot) && page != Page::Life {
                bracket(c, at, 15. * u, u, if sel { PICK } else { ON });
            }
            if !(sel && own) && !p.name.is_empty() && (hot || p.strong) {
                let wide = self.fonts.width(Face::Bold, &p.name, px);
                let gap = if page == Page::Sector { 24. } else { 16. } * u;
                let x = match page {
                    Page::Life => at[0] - wide * 0.5,
                    _ if at[0] + gap + wide > c.w - 10. * u => at[0] - gap - wide,
                    _ => at[0] + gap,
                };
                let b = Box2 { x: x - 5. * u, y: at[1] - px * 0.68, w: wide + 10. * u, h: px * 1.36 };
                if hot || !clash(&b, &used) {
                    let ink = faint(p.ink, if p.ok || hot { 1. } else { 0.55 });
                    let b = self.label(c, &p.name, [x, at[1]], px, ink, false);
                    used.push(b);
                    mark.2 = Some(b);
                }
            }
            nav.marks.push(mark);
        }
        if let Some([x, y]) = home {
            c.shape([x, y - 15.5 * u], 6.5 * u, 3, 0.5, 0., PICK);
            let wide = self.fonts.width(Face::Bold, "YOU", px);
            self.label(c, "YOU", [x - wide * 0.5, y - 32. * u], px, PICK, true);
        }
        card
    }
    fn symbol(&mut self, c: &mut Canvas, g: Glyph, at: [f32; 2], r: f32, u: f32, ink: Rgba) {
        glyph(c, g, at, r * u, u, ink);
        if g == Glyph::Signal {
            c.text(&mut self.fonts, Face::Bold, "?", 17. * u, at[0], at[1], Align::Middle, ink);
        }
    }
    /// What the symbols on the map of a system stand for, in the lower right corner. Every
    /// system begins on the left.
    fn legend(&mut self, c: &mut Canvas, u: f32) {
        let all = [
            (Glyph::Station, ON, "Station"),
            (Glyph::Outline, ON, "Out of sensor range"),
            (Glyph::Gate, GATE, "Warp gate"),
            (Glyph::Fuel, ON, "Fuel depot"),
            (Glyph::Wreck, ON, "Wreck"),
            (Glyph::Rock, ON, "Asteroid"),
            (Glyph::Comet, ON, "Comet"),
            (Glyph::Signal, ON, "Unknown signal"),
            (Glyph::Goal, BAD, "Call or contract"),
            (Glyph::Dot, DIM, "Visited"),
        ];
        let (px, step) = (15. * u, 23. * u);
        let wide = all.iter().map(|a| self.fonts.width(Face::Clean, a.2, px)).fold(0., f32::max);
        let x = c.w - 26. * u - wide;
        let top = c.h - 64. * u - step * (all.len() - 1) as f32;
        for (k, (g, ink, name)) in all.into_iter().enumerate() {
            let y = top + step * k as f32;
            self.symbol(c, g, [x - 17. * u, y], 6., u, ink);
            c.text(&mut self.fonts, Face::Clean, name, px, x, y, Align::Left, DIM);
        }
    }
    /// What the crew has agreed to do, one line each. A click unfolds one of them.
    fn goals(&mut self, c: &mut Canvas, nav: &Nav, s: &Sim, u: f32) -> Vec<(Box2, &'static str, Do)> {
        let all = s.objectives();
        if all.is_empty() {
            return Vec::new();
        }
        let (px, small, w) = (15. * u, 16. * u, 350. * u);
        let (x, mut y) = (c.w - 26. * u - w, 82. * u);
        c.text(&mut self.fonts, Face::Head, "OBJECTIVES", 13. * u, x, y - 15. * u, Align::Left, DIM);
        let mouse = nav.at();
        let mut out = Vec::new();
        for o in &all {
            let open = nav.goal == Some(o.id);
            let mut lines: Vec<(String, Rgba)> = Vec::new();
            if open {
                let mut add = |t: &str, ink| lines.extend(wrap(t, 34).into_iter().map(|l| (l, ink)));
                add(&o.about, DIM);
                add(&o.step, TEXT);
                if let Some((t, enough)) = &o.goal {
                    add(t, if *enough { PICK } else { TEXT });
                }
                if let Some(f) = &o.fails {
                    add(&format!("FAILS IF {f}"), BAD);
                }
                let who = Some(&o.who).filter(|w| !w.is_empty()).map(|w| format!(" FROM THE {w}"));
                if o.pays > 0. {
                    add(&format!("PAYS {}{}", money(o.pays).to_uppercase(), who.unwrap_or_default()), TEXT);
                }
            }
            let h = 32. * u + if open { lines.len() as f32 * 22. * u + 8. * u } else { 0. };
            let b = Box2 { x, y, w, h };
            c.rect(b, 0., PLATE);
            let hot = within(&b, mouse);
            c.rect(Box2 { h: 32. * u, ..b }, 0., faint(ON, if hot { 0.3 } else { 0.12 }));
            let mid = y + 16. * u;
            // Points down once it is unfolded.
            c.shape([x + 16. * u, mid], 5.5 * u, 3, if open { 0.5 } else { 0.25 }, 0., ON);
            c.text(&mut self.fonts, Face::Bold, &o.title, px, x + 32. * u, mid, Align::Left, TEXT);
            if let Some(t) = o.left {
                let ink = if t < objectives::SHORT { BAD } else { ON };
                c.text(&mut self.fonts, Face::Bold, &objectives::clock(t), px, x + w - 12. * u, mid, Align::Right, ink);
            }
            for (k, (l, ink)) in lines.iter().enumerate() {
                c.text(&mut self.fonts, Face::Clean, l, small, x + 32. * u, y + (48. + 22. * k as f32) * u, Align::Left, *ink);
            }
            out.push((b, "", Do::Goal(o.id)));
            y += h + 3. * u;
        }
        out
    }
    /// Keys and what they do, along the lower edge.
    fn hints(&mut self, c: &mut Canvas, all: &[(&str, &str)], u: f32) {
        let px = 15. * u;
        let wide = |t: &mut Self, (k, s): &(&str, &str)| t.fonts.width(Face::Bold, k, px * 0.78).max(9. * u) + 11. * u + 7. * u + t.fonts.width(Face::Clean, s, px) + 22. * u;
        let sum: f32 = all.iter().map(|k| wide(self, k)).sum::<f32>() - 22. * u;
        let (mut x, y) = ((c.w - sum) * 0.5, c.h - 28. * u);
        for k in all {
            let w = self.cap(c, k.0, x, y, px, DIM, u);
            c.text(&mut self.fonts, Face::Clean, k.1, px, x + w + 7. * u, y, Align::Left, DIM);
            x += wide(self, k);
        }
    }
    /// What is picked, right beside it.
    fn card(&mut self, c: &mut Canvas, nav: &mut Nav, card: &Card, at: [f32; 2], u: f32) {
        let (big, px, pad) = (14. * u, 17. * u, 16. * u);
        let mut wide = self.fonts.width(Face::Head, &card.title, big).max(170. * u);
        for (f, _) in &card.facts {
            wide = wide.max(self.fonts.width(Face::Clean, f, px));
        }
        for (k, name, _) in &card.acts {
            wide = wide.max(self.fonts.width(Face::Bold, k, px * 0.78) + self.fonts.width(Face::Clean, name, px) + 44. * u);
        }
        let w = wide + 2. * pad;
        let h = 44. * u + card.facts.len() as f32 * 24. * u + card.acts.len() as f32 * 36. * u + if card.acts.is_empty() { 4. } else { 12. } * u;
        let right = at[0] + GAP * u + w < c.w - 12. * u;
        let x = if right { at[0] + GAP * u } else { at[0] - GAP * u - w }.clamp(12. * u, c.w - w - 12. * u);
        let y = (at[1] - 22. * u).clamp(60. * u, (c.h - h - 56. * u).max(60. * u));
        let side = if right { 1. } else { -1. };
        let edge = if right { x } else { x + w };
        c.line([at[0] + side * 15. * u, at[1]], [edge, at[1].clamp(y, y + h)], 1.5 * u, PICK);
        let b = Box2 { x, y, w, h };
        c.rect(b, 0., PLATE);
        c.frame(b, 0., 1.5 * u, PICK);
        let mut row = y + 24. * u;
        c.text(&mut self.fonts, Face::Head, &card.title, big, x + pad, row, Align::Left, PICK);
        row += 27. * u;
        for (f, ink) in &card.facts {
            c.text(&mut self.fonts, Face::Clean, f, px, x + pad, row, Align::Left, *ink);
            row += 24. * u;
        }
        row += 6. * u;
        let mouse = nav.at();
        for (n, (k, name, d)) in card.acts.iter().enumerate() {
            let b = Box2 { x: x + pad - 6. * u, y: row - 14. * u, w: w - 2. * pad + 12. * u, h: 32. * u };
            let hot = within(&b, mouse);
            let main = n == 0 && name != "Cancel";
            c.rect(b, 0., if main { if hot { TEXT } else { ON } } else { faint(ON, if hot { 0.3 } else { 0.12 }) });
            let ink = if main { INK } else { TEXT };
            let mid = b.y + b.h * 0.5;
            let cap = self.cap(c, k, b.x + 8. * u, mid, px, ink, u);
            c.text(&mut self.fonts, if main { Face::Bold } else { Face::Clean }, name, px, b.x + cap + 17. * u, mid, Align::Left, ink);
            nav.buttons.push((b, k, *d));
            row += 36. * u;
        }
    }
    /// What stays in its place: the pages, what this is, and somebody on the radio.
    fn head(&mut self, c: &mut Canvas, nav: &mut Nav, a: &Sheet, page: Page, own: bool) {
        let (s, u) = (a.s, a.u);
        let left = 26. * u;
        let mut y = if own { 76. } else { 32. } * u;
        if !a.title.is_empty() {
            c.text(&mut self.fonts, Face::Head, &a.title, 19. * u, left, y, Align::Left, TEXT);
            y += 28. * u;
        }
        for (t, ink) in &a.under {
            c.text(&mut self.fonts, Face::Clean, t, 17. * u, left, y, Align::Left, *ink);
            y += 23. * u;
        }
        let map = matches!(page, Page::System | Page::Sector);
        if let Some(j) = s.job.as_ref().filter(|_| map) {
            // In the corner that the names of the pages leave free.
            let ((have, most), y) = (s.tanks(), if own { 32. * u } else { c.h - 28. * u });
            let px = 16. * u;
            let (fuel, cash) = (format!("FUEL {have:.0} T"), money(j.bank).to_uppercase());
            let bar = 60. * u;
            let wide = self.fonts.width(Face::Bold, &fuel, px) + bar + 10. * u;
            let mut x = left;
            if own {
                x = c.w - left - wide - 16. * u - self.fonts.width(Face::Bold, &cash, px);
                c.text(&mut self.fonts, Face::Bold, &cash, px, c.w - left, y, Align::Right, TEXT);
            }
            x += c.text(&mut self.fonts, Face::Bold, &fuel, px, x, y, Align::Left, TEXT) + 10. * u;
            let b = Box2 { x, y: y - 3. * u, w: bar, h: 6. * u };
            c.rect(b, 0., faint(DIM, 0.4));
            c.rect(Box2 { w: b.w * (have / most.max(1e-3)).min(1.), ..b }, 0., ON);
            // What the next jump takes of it.
            if let Some((part, short)) = s.jump_mark() {
                let x = b.x + part.min(1.) * b.w - 1.5 * u;
                c.rect(Box2 { x, y: y - 8. * u, w: 3. * u, h: 16. * u }, 0., if short { BAD } else { TEXT });
            }
        }
        if !own {
            let name = PAGES[page as usize].1;
            c.text(&mut self.fonts, Face::Head, name, 13. * u, c.w - left, 30. * u, Align::Right, DIM);
            // Smaller, as letters are large there.
            self.radio(c, nav, s, [left, y], u * 0.66, None);
            return;
        }
        // Pages.
        let px = 14. * u;
        let mouse = nav.at();
        let wide: Vec<f32> = PAGES.iter().map(|p| self.fonts.width(Face::Bold, p.1, px) + 50. * u).collect();
        let mut x = left - 6. * u;
        // On the radio those keys are answers.
        let answers = s.heard().map_or(0, |h| h.1.len());
        for (k, ((p, name), w)) in PAGES.iter().zip(wide).enumerate() {
            let b = Box2 { x, y: 16. * u, w, h: 32. * u };
            let hot = within(&b, mouse);
            let (fill, ink) = match (*p == page, hot) {
                (true, _) => (ON, INK),
                (_, true) => (faint(ON, 0.3), TEXT),
                _ => (faint(PLATE, 0.75), TEXT),
            };
            c.rect(b, 0., fill);
            c.text(&mut self.fonts, Face::Bold, name, px, x + w - 11. * u, b.y + b.h * 0.5, Align::Right, ink);
            let cap = faint(ink, if k < answers { 0.25 } else { 1. });
            self.cap(c, Button::Page(*p).key(), x + 10. * u, b.y + b.h * 0.5, px, cap, u);
            nav.buttons.push((b, "", Do::Press(Key::Page(*p))));
            x += w + 2. * u;
        }
        y = self.radio(c, nav, s, [left, y], u, own.then_some(a.time));
        self.word(c, s, [left, y], u);
        let back = nav.close.is_some() || page == Page::System && nav.system.is_some();
        let mut all = vec![("CLICK", "Select"), ("DRAG", "Orbit"), ("WHEEL", "Zoom"), ("R", "Reset view")];
        if s.glancing() {
            // The mouse has other things to do.
            all.drain(..2);
        }
        if !s.glancing() && (page == Page::Sector || page == Page::System && nav.system.is_none()) {
            all.insert(1, ("SHIFT CLICK", "Add a stop"));
        }
        all.extend(nav.close.is_some().then_some(("V", "Cutaway")));
        all.push(("ALT", if s.glancing() { "Back to the screen" } else { "Look around" }));
        all.push(("ESC", if back { "Back" } else { "Stand up" }));
        self.hints(c, &all, u);
        // What has just come of something.
        if s.remaining > 0. && !s.message.is_empty() {
            let px = 17. * u;
            let wide = self.fonts.width(Face::Bold, &s.message, px);
            let b = Box2 { x: (c.w - wide) * 0.5 - 14. * u, y: c.h - 88. * u, w: wide + 28. * u, h: 32. * u };
            c.rect(b, 0., PLATE);
            c.text(&mut self.fonts, Face::Bold, &s.message, px, c.w * 0.5, b.y + b.h * 0.5, Align::Middle, TEXT);
        }
    }
    /// How something ended.
    fn word(&mut self, c: &mut Canvas, s: &Sim, [x, y]: [f32; 2], u: f32) {
        let Some(w) = s.word() else { return };
        let ink = if w.won { ON } else { BAD };
        let mut lines: Vec<(String, Rgba)> = wrap(&w.text, 58).into_iter().map(|l| (l, TEXT)).collect();
        lines.extend(w.had.iter().flat_map(|t| wrap(t, 58)).map(|l| (l, DIM)));
        let h = (48. + lines.len() as f32 * 22.) * u;
        c.rect(Box2 { x, y, w: 490. * u, h }, 0., PLATE);
        c.rect(Box2 { x, y, w: 4. * u, h }, 0., ink);
        let x = x + 18. * u;
        c.text(&mut self.fonts, Face::Head, &w.head(), 13. * u, x, y + 24. * u, Align::Left, ink);
        for (k, (l, ink)) in lines.iter().enumerate() {
            c.text(&mut self.fonts, Face::Clean, l, 16. * u, x, y + (52. + 22. * k as f32) * u, Align::Left, *ink);
        }
    }
    /// Only there while there is a call. The answers are for whoever sits here. Gives where
    /// it ends.
    fn radio(&mut self, c: &mut Canvas, nav: &mut Nav, s: &Sim, [x, y]: [f32; 2], u: f32, time: Option<f32>) -> f32 {
        let call = s.call().filter(|c| c.open);
        let taken = self.line.hear(call.map(|c| c.uid), s.timer);
        let Some(who) = s.caller() else { return y };
        let own = time.is_some();
        let (text, acts): (String, Vec<(&'static str, String)>) = match s.heard() {
            Some((text, all)) => {
                let keys = ["1", "2", "3", "4", "5", "6"];
                (text.into(), keys.into_iter().zip(all).map(|(k, a)| (k, a.0.to_owned())).collect())
            }
            None => (String::new(), vec![("C", "Answer".into())]),
        };
        let (px, w) = (16. * u, 490. * u);
        let [wide, high] = portrait::SIZE.map(|n| n * u);
        let (side, lines) = (x + 14. * u + wide + 16. * u, wrap(&text, 30));
        let acts: Vec<_> = acts.into_iter().filter(|_| own).map(|(k, a)| (k, wrap(&a, 42))).collect();
        let tall: f32 = acts.iter().map(|a| 12. + 21. * a.1.len() as f32 + 4.).sum();
        let top = ((46. + lines.len() as f32 * 22.) * u).max(high + 24. * u);
        let h = top + (tall + 8.) * u;
        c.rect(Box2 { x, y, w, h }, 0., PLATE);
        c.rect(Box2 { x, y, w: 4. * u, h }, 0., ON);
        // Whoever it is, with their mouth moving for as long as they speak. On the glass, which
        // costs more to draw again, they only move meanwhile.
        let long = portrait::aloud(&text);
        let said = call.map_or(0., |c| c.said);
        let face = portrait::Face {
            look: Look::npc(Some(who), 0, 0),
            time: time.unwrap_or(said.min(long)),
            open: if said > 0. && said < long { figure::speak(said) } else { 0. },
            mood: if s.pleading() { -0.6 } else { 0. },
            shown: taken.map(|t| t / 0.7),
            power: 1.,
        };
        let at = [x + 14. * u, y + 12. * u];
        let b = Box2 { x: at[0], y: at[1], w: wide, h: high };
        c.rect(b, 0., faint(PICK, 0.045));
        c.rect(Box2 { y: b.y + b.h - 2. * u, h: 2. * u, ..b }, 0., faint(PICK, 0.8));
        face.draw(c, at, u, PICK);
        let mut row = y + 24. * u;
        c.text(&mut self.fonts, Face::Head, who, 13. * u, side, row, Align::Left, ON);
        row += 28. * u;
        // It comes up letter by letter, with a block of light at its end.
        let mut left = s.crawled();
        for l in &lines {
            let part = l.get(..left).unwrap_or(l);
            let wide = c.text(&mut self.fonts, Face::Clean, part, px, side, row, Align::Left, TEXT);
            if left <= l.len() {
                c.rect(Box2 { x: side + wide + 2. * u, y: row - 6.5 * u, w: 8. * u, h: 13. * u }, 0., PICK);
                break;
            }
            left -= l.len() + 1;
            row += 22. * u;
        }
        row = y + top + 6. * u;
        let mouse = nav.at();
        for (n, (k, lines)) in acts.iter().enumerate() {
            let b = Box2 { x: x + 14. * u, y: row - 6. * u, w: w - 26. * u, h: (12. + 21. * lines.len() as f32) * u };
            let hot = within(&b, mouse);
            c.rect(b, 0., faint(ON, if hot { 0.32 } else { 0.13 }));
            let first = b.y + 16.5 * u;
            let cap = self.cap(c, k, b.x + 8. * u, first, px, TEXT, u);
            for (i, l) in lines.iter().enumerate() {
                c.text(&mut self.fonts, Face::Clean, l, px, b.x + cap + 17. * u, first + i as f32 * 21. * u, Align::Left, TEXT);
            }
            nav.buttons.push((b, k, Do::Press(Key::Answer(n))));
            row += b.h + 4. * u;
        }
        y + h + 8. * u
    }
}
impl Sheet<'_> {
    /// Where the ship is, and everywhere that it can go from there.
    fn system(&mut self, c: &mut Canvas, nav: &mut Nav, scene: &mut Scene) {
        let s = self.s;
        let (Some(run), Some(chart)) = (s.run(), chart_of(s, nav.system)) else {
            self.under.push(("No chart here".into(), DIM));
            return;
        };
        let n = nav.system.unwrap_or(run.here);
        let (y, home, u) = (&run.systems[n], nav.system.is_none(), self.u);
        self.title = y.name.into();
        scene.rows = heavens::system(y.star(), &chart.planets, heavens::drift(n), self.time);
        let v = &self.v;
        let star = y.star();
        let balls: Vec<(Vec3, f32)> = std::iter::once((Vec3::ZERO, star.r)).chain(chart.planets.iter().map(|p| (p.pos, p.r))).collect();
        // Rocks on their way around the star, and what is left of a planet.
        if nav.rocks.as_ref().is_none_or(|r| r.0 != n) {
            nav.rocks = Some((n, rocks(star, &chart.planets, n)));
        }
        let lamp = heavens::color(star.color).lerp(Vec3::ONE, 0.6) * Vec3::new(0.62, 0.52, 0.42);
        for (k, (at, size)) in nav.rocks.iter().flat_map(|r| r.1.iter().enumerate()) {
            let Some((p, far)) = v.spot(*at) else { continue };
            let r = (size * v.h * 0.5 / (LENS * far)).min(40. * u);
            if p[0] < -r || p[1] < -r || p[0] > v.w + r || p[1] > v.h + r || v.hidden(*at, &balls) {
                continue;
            }
            let b = lamp * (0.45 + 0.5 * (k as f32 * 0.618).fract());
            let ink = [b.x, b.y, b.z, 0.8 * (r / (0.55 * u)).min(1.)];
            if r > 2.5 * u {
                c.shape(p, r, 5 + k % 3, (k as f32 * 0.37).fract(), 0., ink);
            } else {
                let r = r.max(0.55 * u);
                c.rect(Box2 { x: p[0] - r, y: p[1] - r, w: 2. * r, h: 2. * r }, r, ink);
            }
        }
        for p in chart.planets.iter().filter(|p| !p.moon) {
            let far = p.pos.length();
            let x = p.pos / far;
            let up = Vec3::new(p.seed.sin() * 0.2, 1., p.seed.cos() * 0.2);
            let z = up.cross(x).normalize();
            v.ring(c, Vec3::ZERO, [x * far, z * far], 128, 1.2 * u, |t, at| match v.hidden(at, &balls) {
                true => [0.; 4],
                false => faint(LINE, 0.42 * (0.2 + 0.8 * t * t)),
            });
        }
        let next = run.dest.filter(|_| home);
        if let Some(k) = next {
            let (a, b) = (run.stops[run.at].pos, run.stops[k].pos);
            v.line(c, a, b, 7. * u, faint(ON, 0.2));
            let (long, step) = (a.distance(b), 0.55);
            let mut t = (self.time * 1.1).rem_euclid(1.) * step - step;
            while t < long {
                let (from, to) = (t.max(0.), (t + step * 0.6).min(long));
                if to > from {
                    v.line(c, a.lerp(b, from / long), a.lerp(b, to / long), 2.6 * u, ON);
                }
                t += step;
            }
        }
        // The edge of what they have seen, and how far they would see from the one picked.
        let round = |p: &Stop, r: f32| (p.pos.with_y(0.), r);
        let all: Vec<(Vec3, f32)> = chart.stops.iter().filter(|p| home && p.view > 0.).map(|p| round(p, p.view)).collect();
        for (k, (mid, r)) in all.iter().enumerate() {
            let within = |at: Vec3| all.iter().enumerate().any(|(n, o)| n != k && o.0.distance(at) < o.1);
            v.ring(c, *mid, [Vec3::X * *r, Vec3::Z * *r], 96, 2. * u, |_, at| if within(at) { [0.; 4] } else { faint(PICK, 0.3) });
        }
        // A grid of dots on what is within.
        let n = (SPAN / GRID_STEP) as i32;
        for (x, z) in (-n..=n).filter(|_| !all.is_empty()).flat_map(|x| (-n..=n).map(move |z| (x, z))) {
            let at = Vec3::new(x as f32, 0., z as f32) * GRID_STEP;
            if all.iter().any(|o| o.0.distance(at) < o.1) && !v.hidden(at, &balls) {
                if let Some((p, _)) = v.spot(at) {
                    let r = 0.9 * u;
                    c.rect(Box2 { x: p[0] - r, y: p[1] - r, w: 2. * r, h: 2. * r }, r, faint(PICK, 0.3));
                }
            }
        }
        if let Some(Item::Stop(k)) = nav.pick.filter(|_| home) {
            if let Some(p) = chart.stops.get(k).filter(|p| p.known && p.view <= 0.) {
                let (mid, r) = round(p, if p.kind.port() { BEACONS } else { SENSORS });
                v.ring(c, mid, [Vec3::X * r, Vec3::Z * r], 96, 1.2 * u, |t, _| faint(PICK, if (t * 48.).fract() < 0.5 { 0.6 } else { 0. }));
            }
        }
        // The jumps after that.
        if let Some(k) = next {
            let all = std::iter::once(&k).chain(&run.route);
            for (a, b) in all.zip(&run.route) {
                let (a, b, step) = (run.stops[*a].pos, run.stops[*b].pos, 0.55);
                let n = (a.distance(b) / step).ceil();
                for t in 0..n as usize {
                    let part = |t: f32| a.lerp(b, (t / n).min(1.));
                    v.line(c, part(t as f32), part(t as f32 + 0.5), 2. * u, faint(ON, 0.55));
                }
            }
        }
        for (k, p) in chart.stops.iter().enumerate() {
            let here = home && k == run.at;
            // Nothing but stations can be made out from afar.
            if !p.kind.port() && !(home && p.known) {
                continue;
            }
            let ok = !home || here || p.known && s.reaches(k);
            let (glyph, ink) = stop_look(s, k, p);
            v.stem(c, p.pos, 0.14, faint(ink, 0.3), u);
            let gate = matches!(glyph, Glyph::Gate | Glyph::Goal) || home && s.wanted(k);
            let strong = gate || next == Some(k) || home && (run.marks.contains(&k) || p.kind.port());
            let name = match (home, p.kind, p.on) {
                (true, ..) => run.title(k),
                (_, Kind::Gate, Some(to)) => format!("GATE TO {}", run.systems[to].name),
                _ => p.name.into(),
            };
            let name = if here || k == 0 && !home { String::new() } else { name };
            self.pins.push(Pin { item: Item::Stop(k), at: p.pos, glyph, ink, name, strong, ok, near: 0., locked: false });
        }
        self.home = home.then(|| run.stops[run.at].pos);
        let Some(Item::Stop(k)) = nav.pick else { return };
        let Some(p) = chart.stops.get(k) else { return };
        let mut card = Card::default();
        card.title = match (home, p.on.filter(|_| p.kind == Kind::Gate)) {
            (true, _) => run.title(k),
            (_, Some(to)) => format!("GATE TO {}", run.systems[to].name),
            _ => p.name.into(),
        };
        let gate = p.kind == Kind::Gate && p.on.is_some();
        if gate {
            let toll = run.toll();
            let short = s.job.as_ref().is_some_and(|j| j.bank < toll);
            card.facts.push((format!("{} toll", money(toll)), if short { BAD } else { TEXT }));
            card.facts.extend(stays(s).filter(|_| home && p.known));
        } else if let Some(o) = p.offer.filter(|o| o.bounty > 0.) {
            card.facts.push((money(o.bounty), TEXT));
        }
        if home && p.known && p.kind.port() && p.view < BEACONS {
            card.facts.push(("Dock to see farther".into(), PICK));
        }
        if home && k == run.at {
            if s.gate_ahead().is_some() {
                card.acts.push(("ENTER", if run.warp { "Cancel" } else { "Warp" }.into(), Do::Press(Key::Warp)));
            } else {
                card.facts.push(("You are here".into(), PICK));
            }
        } else if home && !p.known {
            card.facts.push(("Out of sensor range".into(), DIM));
        } else if home {
            if p.seen && !p.kind.fuels() && p.kind != Kind::Outpost && p.task.is_none() {
                card.facts.push(("Nothing left there".into(), DIM));
            }
            let hot = run.too_hot(run.at, k);
            if let Some(way) = s.course(&[k]) {
                if hot {
                    card.facts.push(("The star is in the way".into(), DIM));
                }
                let back = s.round_trip(&way);
                let fuel = s.way_fuel(&way).max(1.);
                card.facts.push((match way.len() {
                    1 => format!("{fuel:.0} t of fuel"),
                    n => format!("{n} jumps, {fuel:.0} t of fuel"),
                }, TEXT));
                if way.len() > 1 {
                    card.facts.push((format!("By way of {}", run.title(way[0])), DIM));
                }
                // Where there is fuel they fill up first.
                let short = s.way_fuel(&way[..1]) - s.tanks().0;
                if short > 0. && !run.stops[run.at].kind.fuels() {
                    card.facts.push((format!("{short:.1} t of it from a tanker for {}", money(Sim::tanker_bill(short))), BAD));
                } else if !back {
                    card.facts.push(("Not enough left to reach more fuel".into(), BAD));
                }
                card.acts.push(("ENTER", if run.end() == Some(k) { "Cancel" } else if run.marks.contains(&k) { "Go only here" } else if way.len() > 1 { "Plot a course" } else { "Go here next" }.into(), Do::Press(Key::Next(k))));
                if let Some(n) = run.marks.iter().position(|m| *m == k) {
                    let all: Vec<usize> = run.dest.into_iter().chain(run.route.iter().copied()).collect();
                    if run.marks.len() > 1 {
                        card.facts.push((format!("Stop {} of {} on a course of {:.0} t", n + 1, run.marks.len(), s.way_fuel(&all)), ON));
                    }
                    card.acts.push(("G", "Take off the course".into(), Do::Press(Key::Add(k))));
                } else {
                    let first = run.dest.is_none();
                    let text = if gate { "Go through this gate" } else { "Add to the course" };
                    card.acts.extend((gate || !first).then_some(("G", text.into(), Do::Press(Key::Add(k)))));
                }
            } else {
                card.facts.push((if hot { "The star is in the way" } else { "Too far for your fuel" }.into(), BAD));
            }
        }
        if let Some((uid, _)) = p.task.filter(|_| home && k != run.at) {
            let sure = s.unsure(Key::Drop(uid));
            card.acts.push(("X", match s.story().and_then(|t| t.task(uid)) {
                _ if sure => "Press again",
                Some(t) if t.under_way() => "Give up",
                _ => "Take off the map",
            }.into(), Do::Press(Key::Drop(uid))));
        }
        self.card = Some(card);
    }
    /// The systems that the crew has been to, and the ways between them. What is ahead of them
    /// is not known.
    fn sector(&mut self, c: &mut Canvas, nav: &mut Nav, scene: &mut Scene) {
        let s = self.s;
        let Some(run) = s.run() else {
            self.under.push(("No chart here".into(), DIM));
            return;
        };
        let u = self.u;
        scene.rows = heavens::sector(run, self.time);
        let v = &self.v;
        for r in [20., 40.] {
            v.ring(c, Vec3::ZERO, [Vec3::X * r, Vec3::Z * r], 96, 1.1 * u, |_, _| faint(LINE, 0.25));
        }
        let known = || run.systems.iter().enumerate().filter(|y| run.heard_of(y.0));
        for (n, y) in known() {
            v.stem(c, y.pos, 0.5, faint(LINE, 0.4), u);
            for to in y.next.iter().filter(|n| run.heard_of(**n)) {
                let on = n == run.here && run.gate == Some(*to);
                let (a, b) = (y.pos, run.systems[*to].pos);
                let way = (b - a).normalize();
                let edge = |n: usize| run.systems[n].star().r * SMALL * 1.8 + 0.4;
                let (a, b) = (a + way * edge(n), b - way * edge(*to));
                let (long, step) = (a.distance(b), 1.1);
                let mut t = 0.;
                while t < long {
                    let to = (t + step * 0.6).min(long);
                    v.line(c, a.lerp(b, t / long), a.lerp(b, to / long), if on { 2.6 } else { 1.8 } * u, if on { ON } else { faint(DIM, 0.7) });
                    t += step;
                }
            }
        }
        for (n, y) in known() {
            let ink = if n == run.goal_system() { BAD } else if y.seen { TEXT } else { DIM };
            self.pins.push(Pin { item: Item::Star(n), at: y.pos, glyph: Glyph::None, ink, name: y.name.into(), strong: true, ok: true, near: 0., locked: false });
        }
        self.home = Some(run.systems[run.here].pos);
        let Some(Item::Star(n)) = nav.pick else { return };
        let mut card = Card { title: run.systems[n].name.into(), ..Default::default() };
        if n == run.here {
            card.facts.push(("You are here".into(), PICK));
        }
        let gate = run.gate_to(n).map(|k| run.stops[k].known);
        if gate.is_some() {
            card.facts.push((format!("{} toll", money(run.toll())), TEXT));
            card.facts.extend(stays(s).filter(|_| gate == Some(true)));
        }
        if gate == Some(false) {
            card.facts.push(("Gate out of sensor range".into(), DIM));
        }
        card.facts.push(if !run.systems[n].seen { ("Not visited yet".into(), DIM) } else if run.systems[n].explored { ("Explored".into(), TEXT) } else { ("Not explored: dock at a station".into(), DIM) });
        if gate == Some(true) {
            card.acts.push(("ENTER", if run.gate == Some(n) { "Cancel" } else { "Plot a course" }.into(), Do::Press(Key::Cross(n))));
            if run.gate.is_some() || !run.marks.is_empty() {
                let on = run.gate == Some(n);
                card.acts.push(("G", if on { "Take off the course" } else { "Add to the course" }.into(), Do::Press(Key::Past(n))));
            }
        }
        if run.systems[n].seen {
            card.acts.push(("O", "View system".into(), Do::View(n)));
        }
        self.card = Some(card);
    }
    /// The ship as light, for where the world itself is not drawn. `at` is where the middle
    /// of its flight is.
    fn ghost(&self, turn: Quat, at: Vec3, tint: Vec3) -> Ghost {
        let axes = [Vec3::X, Vec3::Y, Vec3::Z].map(|a| turn * a * 0.05);
        Ghost { axes, at: at - turn * (self.s.flight.pivot * 0.05), tint, boxes: Vec::new() }
    }
    /// What is around the ship.
    fn tactical(&mut self, c: &mut Canvas, nav: &mut Nav, scene: &mut Scene) {
        let (s, u) = (self.s, self.u);
        let v = &self.v;
        // On the glass it stands before the same sky, as light.
        let sky = heavens::around(s);
        let mut g = self.ghost(s.flight.attitude, Vec3::ZERO, heavens::color(0xE09A3E) * 1.6);
        (g.axes, g.at) = (g.axes.map(|a| sky.turn * a), sky.at + sky.turn * (g.at - v.eye));
        scene.rows = sky.rows;
        scene.rows[0][2] = self.time;
        (scene.eye, scene.turn, scene.ghost) = (sky.at, sky.turn * v.turn, Some(g));
        if !s.sensing() {
            self.under.push(("Sensors offline".into(), BAD));
        }
        for r in [250., 500., 1000., 2000.] {
            v.ring(c, Vec3::ZERO, [Vec3::X * r, Vec3::Z * r], 96, 1.1 * u, |_, _| faint(LINE, 0.3));
        }
        // How far off this ship can be seen.
        let r = s.glow();
        v.ring(c, Vec3::ZERO, [Vec3::X * r, Vec3::Z * r], 96, 1.8 * u, |_, _| faint(BAD, 0.55));
        let all: Vec<Blip> = if s.sensing() { s.contacts() } else { Vec::new() };
        for b in &all {
            let at = b.pos - s.flight.pos;
            let (glyph, ink, strong, near) = match b.target {
                Target::Ship(n) => {
                    let o = s.vessel(n);
                    let calm = o.is_none_or(|o| o.mine || o.derelict || s.friendly(n)) || s.at_station();
                    let large = o.map_or(20., |o| long(o.girth));
                    let glyph = match o {
                        Some(o) if s.at_station() && !o.mine => Glyph::Station,
                        Some(o) if o.derelict => Glyph::Wreck,
                        _ => Glyph::Ship,
                    };
                    (glyph, if calm { ON } else { BAD }, true, large * 9.)
                }
                Target::Gate => (Glyph::Gate, GATE, true, 700.),
                Target::Berth => (Glyph::Station, GATE, true, 0.),
                Target::Torpedo(_) => (Glyph::Ship, BAD, true, 0.),
                Target::Person(_) => (Glyph::Dot, PICK, false, 40.),
                Target::Wreck(_) if matches!(b.name, "ROCK" | "METAL" | "ICE") => (Glyph::Rock, DIM, false, b.size * 30.),
                _ => (Glyph::Dot, if b.name == "DRONE" { PICK } else { DIM }, false, b.size * 30.),
            };
            let locked = s.lock == Some(b.target);
            let main = strong || locked || nav.pick == Some(Item::Blip(b.target));
            if main {
                v.stem(c, at, 9., faint(ink, 0.35), u);
            }
            self.pins.push(Pin { item: Item::Blip(b.target), at, glyph, ink, name: b.name.into(), strong, ok: true, near, locked });
        }
        self.pins.push(Pin { item: Item::Own, at: middle(s), glyph: Glyph::None, ink: PICK, name: String::new(), strong: false, ok: true, near: 0., locked: false });
        self.home = Some(Vec3::ZERO);
        let mut card = Card::default();
        match nav.pick {
            Some(Item::Own) => {
                card.title = s.name.into();
                card.facts.push((format!("Seen from {}", metres(s.glow())), TEXT));
                if !s.known() {
                    let sure = s.unsure(Key::TakeOver);
                    card.acts.push(("ENTER", if sure { "Press again" } else { "Take over the doors" }.into(), Do::Press(Key::TakeOver)));
                }
            }
            Some(Item::Blip(t)) => {
                let Some(b) = all.iter().find(|b| b.target == t) else { return };
                card.title = b.name.into();
                card.facts.push((metres(b.range), TEXT));
                let locked = s.lock == Some(t);
                card.acts.push(("ENTER", if locked { "Unlock" } else { "Lock on" }.into(), Do::Press(Key::Lock(t))));
                if let Target::Ship(n) = t {
                    if let Some(o) = s.vessel(n).filter(|o| !o.derelict) {
                        let heat = match o.glow() {
                            g if g < 300. => "Running cold",
                            g if g < 700. => "Running warm",
                            _ => "Running hot",
                        };
                        card.facts.push((heat.into(), TEXT));
                    }
                    card.acts.push(("I", "Scan the hull".into(), Do::Press(Key::Scan(Some(n)))));
                }
            }
            _ => return,
        }
        self.card = Some(card);
    }
    /// One of the other ships up close, and what the sensors found on it.
    fn hull(&mut self, _: &mut Canvas, nav: &mut Nav) {
        let s = self.s;
        let Some(o) = s.subject() else { return };
        self.title = s.other_name().into();
        if !s.read() {
            self.under.push(("Too far to scan".into(), BAD));
            return;
        }
        let depth = s.depth();
        if depth < 1. {
            self.under.push((format!("Scanning {:.0} %", depth * 100.), TEXT));
        }
        if let Some(n) = s.head_count().filter(|_| !s.surveying_rock()) {
            self.under.push((format!("{n} aboard"), if n > 0 && !s.friendly(o.slot) { BAD } else { TEXT }));
        }
        let survey = s.survey_of_other();
        if let Some(v) = survey.filter(|_| depth >= 1.) {
            self.under.push((format!("Worth {}", money(v.total())), TEXT));
        }
        if s.guarded_from(s.flight.pivot) > 0 {
            self.under.push(("In reach of point defense".into(), BAD));
        }
        if !s.system_sensor() {
            self.under.push(("No system sensor".into(), DIM));
        }
        let end = s.swept();
        let mut card = None;
        // Nothing floats where the near half was.
        let from = if nav.cut { nav.cams[2].dist } else { 0. };
        let (eye, ahead) = (self.v.eye, self.v.turn * Vec3::NEG_Z);
        let mut put = |item, cell: Vec3, glyph, ink, name: String| {
            let at = off(s, o, cell);
            if cell.z < end && (at - eye).dot(ahead) >= from {
                self.pins.push(Pin { item, at, glyph, ink, name, strong: false, ok: true, near: 0., locked: false });
            }
        };
        let entries = survey.map_or(&[][..], |v| &v.entries[..]);
        // All weapons, and the most valuable of the rest.
        let rest = entries.iter().filter(|e| !e.weapon).flat_map(|e| &e.parts);
        let mut prices: Vec<f32> = rest.map(|p| p.price).filter(|p| *p > 0.).collect();
        prices.sort_by(|a, b| b.total_cmp(a));
        let least = prices.get(MOST - 1).copied().unwrap_or(1.);
        for e in entries {
            let mut left = MOST;
            for p in &e.parts {
                if !e.weapon && (p.price < least || left == 0) {
                    continue;
                }
                left -= !e.weapon as usize;
                let (glyph, ink) = if e.weapon { (Glyph::Ship, BAD) } else { (Glyph::Station, ON) };
                let broken = p.left < 0.9;
                put(Item::Part(p.pick), p.at, glyph, if broken { faint(ink, 0.45) } else { ink }, e.name.into());
                if nav.pick == Some(Item::Part(p.pick)) {
                    let mut now = Card { title: e.name.into(), ..Default::default() };
                    now.facts.push(match broken {
                        true => ("Broken".into(), BAD),
                        false => (money(p.price), TEXT),
                    });
                    if let Pick::Part(pod) = p.pick {
                        if let Some(power) = o.ship.power_of(pod).filter(|_| s.knows_power()) {
                            let name = power.name();
                            let text = format!("{}{}", &name[..1], name[1..].to_lowercase());
                            now.facts.push((text, if power == Power::On { BAD } else { DIM }));
                        }
                        if let Some(m) = s.painted().iter().find(|m| m.pod == pod) {
                            let text = if m.picked { "Take the mark off" } else { "Mark for the guns" };
                            now.acts.push(("ENTER", text.into(), Do::Press(Key::Mark(pod))));
                        }
                    }
                    card = Some(now);
                }
            }
        }
        if s.system_sensor() && !s.surveying_rock() {
            for (k, h) in o.hatches.iter().enumerate().filter(|h| h.1.outer && !h.1.dead) {
                put(Item::Way(k), h.center.as_vec3(), Glyph::Gate, GATE, "WAY IN".into());
                if nav.pick == Some(Item::Way(k)) {
                    let fact = if h.locked { ("Locked".into(), BAD) } else { ("Unlocked".into(), TEXT) };
                    card = Some(Card { title: "WAY IN".into(), facts: vec![fact], acts: Vec::new() });
                }
            }
        }
        for (at, hostile) in s.located() {
            put(Item::Own, at, Glyph::Dot, if hostile { BAD } else { PICK }, String::new());
        }
        self.card = card;
    }
    /// The rooms of the ship that the station is on.
    fn life(&mut self, c: &mut Canvas, nav: &mut Nav, scene: &mut Scene) {
        let (s, u) = (self.s, self.u);
        let mut g = self.ghost(Quat::IDENTITY, Vec3::ZERO, heavens::color(0xE09A3E));
        let v = &self.v;
        let beat = 0.5 + 0.5 * (self.time * 5.).sin();
        for pod in s.rooms() {
            let Some((lo, hi)) = s.room_box(pod) else { continue };
            // A little apart from each other.
            let (lo, hi) = (lo * 64. + 3., hi * 64. - 3.);
            let bad = trouble(s, pod);
            let (sel, hot) = (nav.pick == Some(Item::Room(pod)), nav.hover == Some(Item::Room(pod)));
            let empty = s.valve_of(pod).is_some_and(|v| v.supply == Supply::Pumped);
            let tone = if bad.is_some() { rgb(0xFF5A2C, 1.) } else if empty { rgb(0x5AA8D8, 1.) } else { rgb(0xFFB347, 1.) };
            let burning = matches!(bad, Some("FIRE" | "VENTING"));
            let fill = if bad.is_some() { 0.09 } else { 0.014 } + if sel { 0.05 } else { 0. } + if hot { 0.04 } else { 0. } + if burning { beat * 0.06 } else { 0. };
            g.boxes.push((lo, hi, faint(tone, fill)));
            let corner = |k: usize| {
                let pick = |n: usize| if k >> n & 1 == 1 { hi[n] } else { lo[n] };
                (Vec3::new(pick(0), pick(1), pick(2)) - s.flight.pivot) * 0.05
            };
            let (ink, wide) = match (sel, bad.is_some() || hot) {
                (true, _) => (PICK, 2.),
                (_, true) => (faint(tone, 0.9), 1.6),
                _ => (faint(tone, 0.4), 1.2),
            };
            for k in 0..8usize {
                for n in (0..3).filter(|n| k >> n & 1 == 0) {
                    v.line(c, corner(k), corner(k | 1 << n), wide * u, ink);
                }
            }
            let name = if hot { s.room_name(pod) } else { bad.unwrap_or("").into() };
            let mid = (lo + hi) * 0.5;
            let at = (mid - s.flight.pivot) * 0.05;
            self.pins.push(Pin { item: Item::Room(pod), at, glyph: Glyph::None, ink: if bad.is_some() { BAD } else { TEXT }, name, strong: bad.is_some(), ok: true, near: 0., locked: false });
        }
        scene.ghost = Some(g);
        let Some(Item::Room(pod)) = nav.pick else { return };
        if pod >= s.ship.pods.len() {
            return;
        }
        let mut card = Card { title: s.room_name(pod), ..Default::default() };
        let temp = s.ship.pods[pod].temp;
        let valve = s.valve_of(pod);
        if let Some(v) = &valve {
            card.facts.push((format!("Air {:.2}", v.air), if v.air < 0.16 { BAD } else { TEXT }));
        }
        card.facts.push((format!("{temp:.0} C"), if temp > 45. { BAD } else { TEXT }));
        if let Some(v) = &valve {
            card.acts.push(("O", if v.open { "Shut oxygen" } else { "Open oxygen" }.into(), Do::Press(Key::Valve(pod))));
            let vent = match (s.unsure(Key::Vent(pod)), s.airlock(pod).is_some()) {
                (true, _) => "Press again",
                (_, true) if s.switch_fills(pod) => "Let air in",
                (_, true) => "Pump the air out",
                _ if s.dumping(pod) => "Stop venting",
                _ => "Vent to space",
            };
            card.acts.push(("X", vent.into(), Do::Press(Key::Vent(pod))));
        }
        self.card = Some(card);
    }
}
/// Rocks of the belts, and of a planet that did not hold together: where, and how large.
fn rocks(star: &nominal::space::Kind, planets: &[Planet], n: usize) -> Vec<(Vec3, f32)> {
    let mut d = Dice::new(n as u32 + 77);
    let mut out = Vec::new();
    for far in star.belts {
        for _ in 0..1000 {
            let r = far + (d.roll() + d.roll() + d.roll() - 1.5) * 0.9;
            let y = (d.roll() + d.roll() - 1.) * 0.5;
            let size = (0.6 + 2.4 * d.roll().powi(5)) * 0.011;
            out.push((d.turn() * r + Vec3::Y * y, size));
        }
    }
    let whole = |p: &&Planet| !p.moon && !p.ring && p.r > 0.15;
    if let Some(p) = planets.iter().find(whole).filter(|_| star.shards) {
        let way = Vec3::new(-p.pos.z, 0., p.pos.x).normalize_or(Vec3::X);
        for _ in 0..260 {
            let t = d.roll().powf(1.7) * 3.2;
            let off = Vec3::new(d.wobble(1.), d.wobble(1.), d.wobble(1.)) * p.r * (0.5 + t * 0.22);
            out.push((p.pos + way * (p.r * 0.8 + t) + off, p.r * 0.2 * d.roll().powi(3) + 0.012));
        }
    }
    out
}
/// The pages that somebody can see without sitting there: on the glass, layer 4 of the
/// consoles, and on walls, from layer 6 on.
#[derive(Default)]
pub struct Glass {
    last: Option<Instant>,
    old: std::collections::HashMap<usize, u64>,
}
impl Glass {
    /// Those that look different now. They are looked at a few times a second.
    /// `glass` is whether that of the station is among them.
    pub fn fresh(&mut self, p: &mut Painter, s: &Sim, glass: bool) -> Vec<(usize, Canvas, Scene)> {
        // More often while words come up.
        let every = if s.crawling() { 0.08 } else { 0.25 };
        if !glass {
            // Something else is drawn there meanwhile.
            self.old.remove(&4);
        }
        if self.last.is_some_and(|t| t.elapsed().as_secs_f32() < every) {
            return Vec::new();
        }
        self.last = Some(Instant::now());
        let eye = s.eye().0;
        let desk = s.ship.pods.iter().find_map(|p| p.mount.nav);
        let near = glass && desk.is_some_and(|n| n.seat.distance(eye) < 260.);
        let own = near.then_some((4, s.nav.page));
        let mut walls: Vec<_> = s.wall_pages().into_iter().map(|p| (6 + p as usize, p)).collect();
        walls.dedup();
        let mut out = Vec::new();
        for (k, page) in own.into_iter().chain(walls) {
            let size = [crate::styles::PAGE_W as f32, crate::styles::PAGE_H as f32];
            let (c, scene) = p.station(s, None, page, size, 2., 0.);
            use std::hash::{Hash, Hasher};
            let mut h = std::hash::DefaultHasher::new();
            bytemuck::cast_slice::<_, u8>(&c.quads).hash(&mut h);
            bytemuck::cast_slice::<_, u8>(&scene.rows).hash(&mut h);
            let turn: [f32; 7] = [scene.eye.x, scene.eye.y, scene.eye.z, scene.turn.x, scene.turn.y, scene.turn.z, scene.turn.w];
            turn.map(f32::to_bits).hash(&mut h);
            if self.old.insert(k, h.finish()) != Some(h.finish()) {
                out.push((k, c, scene));
            }
        }
        out
    }
}
