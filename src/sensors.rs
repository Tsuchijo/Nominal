//! The sensor station beside the helm: what its pages show, and what each
//! place on the glass does. The radar itself is in track.rs. Everything here
//! belongs to the ship, so everyone who looks at the glass sees the same page.
use crate::{
    breach::Cabin,
    life::{Supply, Valve},
    switches::Button,
    parts::TILE,
    ship::Device,
    sim::{Sim, DT},
    track::{Target, RANGE},
    Volume,
};
use glam::{IVec3, Quat, Vec2, Vec3};
/// Seconds that the first sweep takes to reach the end of the sensors' range. They go
/// on by themselves after that.
const SWEEP: f32 = 4.;
/// Seconds that the view takes to get from the radar to a ship on it.
const FLY: f32 = 0.45;
/// How often the model of another ship can be doubled in size, and how far out of it
/// the way back to the radar is.
const CLOSEST: f32 = 2.5;
const LEAVE: f32 = -0.3;
/// Seconds to click again on something dangerous.
const SURE: f32 = 4.;
/// Difference in pressure that makes a door dangerous to open, in atmospheres.
const RISKY: f32 = 0.05;
/// Material of a room camera, and of its lens.
const CASE: u8 = 4;
const LENS: u8 = 11;
/// Part of the glass that shows the camera, in cells from the top left: first row
/// and size.
pub const VIDEO: (f32, Vec2) = (1., Vec2::new(32., 19.));
/// Part of it that shows the model of the ship, in pixels: middle, and half its size.
const MODEL: (Vec2, Vec2) = (Vec2::new(128., 69.), Vec2::new(122., 57.));
/// The same for the model of another ship.
const PORTRAIT: (Vec2, Vec2) = (Vec2::new(120., 98.), Vec2::new(72., 84.));
/// Where the model is seen from to begin with, around and above, in radians.
const FROM: [f32; 2] = [0.6, 0.65];
/// Seconds that a key stays down.
const TAP: f32 = 0.18;
/// The same for the radar, from behind and a little to one side.
const BEHIND: [f32; 2] = [0.35, 0.46];
/// Radians a second that it turns.
const SPIN: f32 = 1.4;
/// How near a click has to be to a door, in pixels.
const CLOSE: f32 = 5.;
/// Text rows below the model. Each has a button in both halves, but for the
/// name of the chosen door.
pub const NAME: usize = 16;
pub const ORDERS: usize = 18;
pub const MORE: usize = 19;
pub const DOOR: usize = 20;
pub const LEAF: usize = 21;
pub const LAST: usize = 22;
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Page {
    /// The radar, and up close what a scan tells about one of the ships on it.
    #[default]
    Radar,
    Rooms,
    Camera,
    /// What there is to do, and which of it the ring leads to.
    Tasks,
    /// The radio.
    Comms,
}
pub const PAGES: [(Page, &str); 5] = [
    (Page::Radar, "TACTICAL"),
    (Page::Rooms, "ROOMS"),
    (Page::Camera, "CAM"),
    (Page::Tasks, "MAP"),
    (Page::Comms, "COMM"),
];
/// Rows of the map page: the switch between its two maps, the first row of the map
/// itself, and the button under it.
pub const VIEWS: usize = 1;
pub const CHART: usize = 2;
pub const DEPART: usize = 22;
/// The same for the answers on the radio.
pub const ANSWERS: (usize, usize) = (14, 2);
/// Break a text into lines.
pub fn wrap(text: &str, wide: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match out.last_mut() {
            Some(l) if l.len() + 1 + word.len() <= wide => {
                l.push(' ');
                l.push_str(word);
            }
            _ => out.push(word.to_owned()),
        }
    }
    out
}
/// First column of each tab, and how wide it is.
pub const TABS: [(usize, usize); 5] = [(0, 10), (10, 7), (17, 5), (22, 5), (27, 5)];
/// Something on the glass that can be clicked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Page(Page),
    Contact(Target),
    /// Close to the ship that is looked at, or back to the radar.
    Close(bool),
    Layer(crate::scan::Layer),
    /// Something on the model of another ship.
    Part(crate::scan::Pick),
    /// A room on the model, by pod.
    Room(usize),
    Valve,
    Vent,
    /// To the camera of the chosen room, or back to its controls.
    View,
    /// Turn the model a little.
    Turn,
    /// Between the room and the whole ship.
    Zoom,
    /// A door on the model, by hatch.
    Pick(usize),
    NextDoor(i32),
    /// Open or shut it.
    Door(usize),
    ShutAll,
    /// Lock or unlock a door, by hatch.
    Lock(usize),
    /// The same for every door of the ship.
    LockAll,
    /// Make the doors of somebody else's ship take orders from here.
    TakeOver,
    Next(i32),
    /// A line in the list beside it.
    Entry(usize),
    /// A place on the map of the system.
    Course(usize),
    /// A system on the map of the galaxy.
    System(usize),
    /// To the map of the galaxy, or back.
    Galaxy(bool),
    /// Through the gate that they are at.
    Warp,
    /// Give up the chosen one.
    Drop,
    /// One of the answers on the radio.
    Answer(usize),
}
#[derive(Clone, Default)]
pub struct Station {
    pub page: Page,
    /// The map shows the galaxy, and not the system.
    pub galaxy: bool,
    /// Pod of the chosen room.
    room: usize,
    /// Hatch of the chosen door.
    door: Option<usize>,
    /// How far the model has been turned, around and up.
    turn: [f32; 2],
    /// The same for the radar, and how often its range was halved by hand.
    swing: [f32; 2],
    pub(crate) near: f32,
    /// From 0 for a close look at the room to 1 for the whole ship.
    wide: f32,
    /// The page shows the ship that is looked at instead of the radar, how far the view
    /// has got there from 0 to 1, and how often the model was doubled in size.
    pub close: bool,
    fly: f32,
    zoom: f32,
    /// What the model shows, and what is picked on it.
    pub layer: crate::scan::Layer,
    pub pick: Option<crate::scan::Pick>,
    /// How much of each ship has been scanned, 0 to 1, by slot.
    pub(crate) depth: [f32; crate::encounter::SHIPS],
    /// Seconds since the sensors began to sweep.
    pub(crate) scan: Option<f32>,
    /// How far the model of the ship nearby has been turned.
    pose: [f32; 2],
    /// Ships whose names a scan has told, by slot.
    named: [bool; crate::encounter::SHIPS],
    /// The one that was looked at last.
    pub(crate) subject: Option<usize>,
    /// What it is fitted with, and seconds until that is looked at again.
    pub(crate) survey: Option<crate::scan::Survey>,
    pub(crate) look: f32,
    /// How far the trackball has been rolled, to the right and away, in radians.
    pub(crate) ball: [f32; 2],
    /// The key that is down, and for how long.
    tap: Option<(Button, f32)>,
    /// Waiting for a second click, and for how long.
    sure: Option<(Key, f32)>,
}
impl Station {
    /// Whether a key is down. That of the open page stays so.
    pub(crate) fn pressed(&self, b: Button) -> bool {
        let held = match b {
            Button::Page(p) => self.page == p,
            Button::Ship => self.page == Page::Radar && self.close,
            _ => false,
        };
        held || self.tap.is_some_and(|t| t.0 == b)
    }
    pub(crate) fn name(&mut self, slot: usize) {
        self.named[slot] = true;
    }
    pub(crate) fn knows(&self, slot: usize) -> bool {
        self.named[slot]
    }
    /// There is another ship by that number now.
    pub(crate) fn forget(&mut self, slot: usize) {
        (self.named[slot], self.depth[slot]) = (false, 0.);
        self.subject = None;
    }
}
/// The camera in a room.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    pub pod: usize,
    pub cell: IVec3,
    pub view: (Vec3, Quat),
}
impl Eye {
    fn cells(&self) -> impl Iterator<Item = IVec3> {
        crate::ship::cells((self.cell - 1, self.cell + 1))
    }
    pub(crate) fn whole(&self, v: &Volume) -> bool {
        self.cells().all(|c| matches!(v.get(c), CASE | LENS))
            && v.get(self.view.0.floor().as_ivec3()) == 0
    }
    /// Take what is left of it down.
    pub(crate) fn clear(&self, v: &mut Volume) {
        for c in self.cells() {
            if matches!(v.get(c), CASE | LENS) {
                v.set(c, 0);
            }
        }
    }
}
/// One way out of a room.
#[derive(Clone, Debug)]
pub struct Way {
    pub hatch: usize,
    pub side: &'static str,
    pub to: String,
    pub open: bool,
    pub dead: bool,
    /// Boarded up.
    pub sealed: bool,
    pub locked: bool,
    /// Straight into space.
    pub space: bool,
}
/// The model of the ship on the glass, and how it is turned.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    /// Where the middle is on the glass.
    at: Vec2,
    /// Middle of all the rooms, in tiles.
    middle: Vec3,
    /// Pixels to a tile.
    pub size: f32,
    around: (f32, f32),
    above: (f32, f32),
}
impl Model {
    /// The same somewhere else on the glass and in another size.
    pub fn moved(self, at: Vec2, size: f32) -> Self {
        Self { at, size, ..self }
    }
    /// A place in tiles, on the glass, and how near it is.
    pub fn place(&self, t: Vec3) -> (Vec2, f32) {
        let q = t - self.middle;
        let ((s, c), (up, flat)) = (self.around, self.above);
        let (x, z) = (c * q.x + s * q.z, c * q.z - s * q.x);
        let at = Vec2::new(x, z * up - q.y * flat);
        (self.at + at * self.size, z * flat + q.y * up)
    }
}
/// Pods of any ship that people can be in, in the order they were built.
fn rooms_of(ship: &crate::ship::Ship) -> Vec<usize> {
    let lights = ship.circuits.iter().filter_map(|c| match c.device {
        Device::Light(pod) => Some(pod as usize),
        _ => None,
    });
    let mut all: Vec<usize> = lights.collect();
    all.sort_unstable();
    all.dedup();
    all
}
/// Every tile with a room in it, and which.
pub(crate) fn tiles_of(ship: &crate::ship::Ship) -> Vec<(IVec3, usize)> {
    let rooms = rooms_of(ship);
    let g = crate::parts::GRID;
    let all = ship.tiles.iter().enumerate();
    all.filter_map(|(i, pod)| {
        let (i, pod) = (i as i32, *pod as usize);
        let at = IVec3::new(i % g.x, i / g.x % g.y, i / g.x / g.y);
        rooms.contains(&pod).then_some((at, pod))
    })
    .collect()
}
/// Lowest and highest corner of a room, in tiles. All of them are boxes.
pub(crate) fn boxed(tiles: &[(IVec3, usize)], pod: usize) -> Option<(Vec3, Vec3)> {
    let own = || tiles.iter().filter(|t| t.1 == pod).map(|t| t.0);
    let (lo, hi) = (own().reduce(IVec3::min)?, own().reduce(IVec3::max)?);
    Some((lo.as_vec3(), hi.as_vec3() + 1.))
}
/// Hang a camera in an upper corner of a room, wherever it sees the most of it.
pub(crate) fn hang(
    v: &mut Volume,
    pod: usize,
    tiles: &[IVec3],
    full: &[(IVec3, IVec3)],
) -> Option<Eye> {
    let mid = |t: IVec3| t * TILE + TILE / 2;
    let middle = tiles.iter().map(|t| mid(*t).as_vec3()).sum::<Vec3>() / tiles.len() as f32;
    let lowest = tiles.iter().copied().reduce(IVec3::min)? * TILE;
    let highest = (tiles.iter().copied().reduce(IVec3::max)? + 1) * TILE;
    let full: Vec<(IVec3, IVec3)> = full
        .iter()
        .copied()
        .filter(|(a, b)| a.cmplt(highest).all() && b.cmpge(lowest).all())
        .collect();
    let cube = |c: IVec3, r: i32| {
        (-r..=r).flat_map(move |x| {
            (-r..=r).flat_map(move |y| (-r..=r).map(move |z| c + IVec3::new(x, y, z)))
        })
    };
    let fits = |c: IVec3| {
        let stored = |q: IVec3| {
            full.iter()
                .any(|(a, b)| q.cmpge(*a).all() && q.cmple(*b).all())
        };
        if v.get(c) != 0 || v.get(c + IVec3::Y) != 0 || stored(c) {
            return false;
        }
        let mut held = false;
        cube(c, 2).all(|q| {
            let d = (q - c).abs();
            let m = v.get(q);
            if d.max_element() < 2 {
                return m == 0 && !stored(q);
            }
            // Flat against something solid, on any side.
            let side = d.to_array().iter().filter(|k| **k == 2).count() == 1;
            held |= side && (1..=4).contains(&m);
            // Never against a light, a pipe or anything else that matters.
            !side || m == 0 || (1..=8).contains(&m)
        }) && held
    };
    // Places in the room that ought to be in view.
    let marks: Vec<Vec3> = tiles
        .iter()
        .flat_map(|t| {
            let c = mid(*t).as_vec3() + 0.5;
            let row: &[f32] = if tiles.len() > 6 {
                &[0.]
            } else {
                &[-14., 0., 14.]
            };
            row.iter()
                .flat_map(move |x| row.iter().map(move |z| c + Vec3::new(*x, -8., *z)))
        })
        .collect();
    // As far into a corner as it goes, then lower.
    let mut offsets: Vec<IVec3> = (8..=18)
        .flat_map(|y| (6..=22).flat_map(move |x| (6..=22).map(move |z| IVec3::new(x, y, z))))
        .collect();
    offsets.sort_by_key(|p| (-p.element_sum(), -p.y, p.x));
    let mut best: Option<(usize, IVec3, Vec3, Vec3)> = None;
    for t in tiles {
        for (sx, sz) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            // Only where two walls and a ceiling meet.
            let open = [IVec3::X * sx, IVec3::Y, IVec3::Z * sz];
            if open.iter().any(|d| tiles.contains(&(*t + *d))) {
                continue;
            }
            let corner = |p: &IVec3| mid(*t) + IVec3::new(sx * p.x, p.y, sz * p.z);
            // A few places in each corner, in case furniture is in the way of one.
            let spots = offsets.iter().map(corner).filter(|c| fits(*c));
            for c in spots.take(61).step_by(12) {
                let at = c.as_vec3() + 0.5;
                // Down into the room, or across this tile if it is right in the middle.
                let level = middle.with_y(mid(*t).y as f32 - 8.);
                let over = level.distance(at) < 24.;
                let to = if over {
                    mid(*t).as_vec3() - Vec3::Y * 8.
                } else {
                    level
                };
                let way = (to - at).normalize();
                let eye = at + way * 3.2;
                if v.get(eye.floor().as_ivec3()) != 0 {
                    continue;
                }
                let turn = crate::camera::level(way);
                let seen = marks.iter().filter(|m| {
                    let q = turn.inverse() * (**m - eye);
                    let wide = -q.z * crate::editor::LENS;
                    let framed = q.x.abs() < wide * 1.6 && q.y.abs() < wide;
                    let far = eye.distance(**m);
                    framed && v.pick_within(eye, **m - eye, far - 1.).is_none()
                });
                // Nothing may stand right in front of it.
                let near = v.pick_within(eye, way, 16.).is_some();
                let n = if near { 0 } else { 1 + seen.count() };
                if best.is_none_or(|b| n > b.0) {
                    best = Some((n, c, eye, way));
                }
            }
        }
    }
    let (_, cell, eye, way) = best?;
    for q in cube(cell, 1) {
        v.set(q, CASE);
    }
    // The lens is on the side toward the room.
    let flat = way.with_y(0.);
    let front = if flat.x.abs() > flat.z.abs() {
        IVec3::X * flat.x.signum() as i32
    } else {
        IVec3::Z * flat.z.signum() as i32
    };
    v.set(cell + front, LENS);
    Some(Eye {
        pod,
        cell,
        view: (eye, crate::camera::level(way)),
    })
}
impl Cabin {
    /// One tick of every room that is being emptied into space. It goes out by the
    /// air pipes, so they have to be whole.
    pub(crate) fn step_dumps(&mut self) -> Option<usize> {
        let rate = self.air.settings.full * DT / self.air.settings.dump.max(DT);
        let mut failed = None;
        for pod in 0..self.dump.len() {
            if !self.dump[pod] {
                continue;
            }
            if self.piped.iter().any(|p| p.get(pod) == Some(&true)) {
                self.air.add(pod, -rate);
            } else {
                self.dump[pod] = false;
                failed = Some(pod);
            }
        }
        failed
    }
}
impl Sim {
    /// Whether the glass shows anything at all.
    pub fn nav_lit(&self) -> bool {
        let pod = self.ship.pods.iter().position(|p| p.mount.nav.is_some());
        pod.is_some_and(|i| self.ship.picture(i))
    }
    /// Pods that people can be in, in the order they were built.
    pub fn rooms(&self) -> Vec<usize> {
        rooms_of(&self.ship)
    }
    /// The room chosen at the station.
    pub fn chosen(&self) -> Option<usize> {
        let all = self.rooms();
        let pick = all.contains(&self.nav.room).then_some(self.nav.room);
        pick.or(all.first().copied())
    }
    /// Its name, with a number if there are several like it.
    pub fn room_name(&self, pod: usize) -> String {
        let name = self.ship.pods[pod].spec.name;
        let all = self.rooms();
        let mut like = all.iter().filter(|i| self.ship.pods[**i].spec.name == name);
        let n = like.clone().count();
        match like.position(|i| *i == pod) {
            Some(k) if n > 1 => format!("{name} {}", k + 1),
            _ => name.to_owned(),
        }
    }
    /// Whether orders from the station get to a room. They go along the trunk.
    pub fn linked(&self, pod: usize) -> bool {
        self.ship.pods[pod].connected
    }
    pub fn valve_of(&self, pod: usize) -> Option<Valve> {
        self.valves().into_iter().find(|v| v.pod == pod)
    }
    pub fn dumping(&self, pod: usize) -> bool {
        self.cabin.as_ref().is_some_and(|c| c.dump[pod])
    }
    pub fn burning(&self, pod: usize) -> bool {
        let Some(c) = &self.cabin else { return false };
        self.fires.iter().any(|f| c.at(f.pos) == Some(pod))
    }
    /// Whether a room needs somebody to look at it.
    pub fn troubled(&self, pod: usize, valves: &[Valve]) -> bool {
        let air = valves.iter().find(|v| v.pod == pod).is_some_and(|v| {
            !matches!(
                v.supply,
                Supply::Good | Supply::Filling | Supply::Backup | Supply::Pumped
            )
        });
        air || !self.linked(pod) || self.burning(pod)
    }
    /// Every door of a room.
    pub fn ways(&self, pod: usize) -> Vec<Way> {
        let Some(c) = &self.cabin else {
            return Vec::new();
        };
        let ways = c.ways(pod).into_iter().map(|(hatch, to, out)| {
            let h = &self.hatches[hatch];
            // A hangar has no air, but it is not space.
            let past = self.ship.tile_pod(h.center.as_vec3() + 0.5 + out * 16.);
            let next = to.or(past.filter(|p| *p != pod));
            let side = crate::parts::SIDES.iter().find(|s| s.1.as_vec3() == out);
            Way {
                hatch,
                side: crate::camera::short(side.map_or("", |s| s.0)),
                to: next.map_or("SPACE".into(), |p| self.room_name(p)),
                open: !h.closing && !h.sealed(),
                sealed: h.sealed(),
                dead: h.dead,
                locked: h.locked,
                space: to.is_none(),
            }
        });
        ways.collect()
    }
    /// The camera of a room, if it works.
    pub fn room_view(&self, pod: usize) -> Option<(Vec3, Quat)> {
        let eye = self.ship.eyes.iter().find(|e| e.pod == pod)?;
        let whole = self.hull.get(eye.cell) == CASE;
        (whole && self.linked(pod) && self.nav_lit()).then_some(eye.view)
    }
    /// What the glass shows a picture of.
    pub fn nav_view(&self) -> Option<(Vec3, Quat)> {
        self.room_view(self.chosen().filter(|_| self.nav.page == Page::Camera)?)
    }
    /// How far the life scan has reached, in metres. None without a recent one.
    pub fn scanned(&self) -> Option<f32> {
        let t = self.nav.scan.filter(|_| self.sensing())?;
        Some(RANGE * (t / SWEEP).min(1.).powi(2))
    }
    /// Whether it is still on its way out.
    pub fn scanning(&self) -> bool {
        self.nav.scan.is_some_and(|t| t < SWEEP)
    }
    /// Everybody alive, by number and place in cells of this ship.
    pub fn living(&self) -> Vec<(usize, Vec3)> {
        let others = self.mate.iter().map(|m| &**m);
        let others = others.chain(self.foes.iter().map(|f| &f.person));
        let others = others.filter(|m| !m.crew.lost);
        let others = others.filter_map(|m| Some((m.id, self.from_ship(m.slot, m.pos)?)));
        let own = (!self.crew.lost).then_some((self.id, self.pos));
        own.into_iter().chain(others).collect()
    }
    /// How many of them are in a room of this ship.
    pub fn living_in(&self, pod: usize) -> usize {
        let all = self.living().into_iter();
        all.filter(|p| self.ship.tile_pod(p.1) == Some(pod)).count()
    }
    pub(crate) fn step_station(&mut self) {
        let on = self.sensing();
        let any = self.subject().is_some() && matches!(self.lock, Some(Target::Ship(_)));
        let n = &mut self.nav;
        // Nobody has to ask for a sweep.
        n.scan = on.then(|| n.scan.map_or(0., |t| t + DT));
        n.close &= any;
        let way = if n.close { DT / FLY } else { -DT / FLY };
        n.fly = (n.fly + way).clamp(0., 1.);
        n.tap = n.tap.map(|(b, t)| (b, t - DT)).filter(|t| t.1 > 0.);
        n.sure = n.sure.map(|(k, t)| (k, t - DT)).filter(|s| s.1 > 0.);
        self.step_scan();
    }
    /// Whether a key was clicked once and waits for the second time.
    pub fn unsure(&self, key: Key) -> bool {
        self.nav.sure.is_some_and(|s| s.0 == key)
    }
    /// The whole of another ship, from its tiles.
    pub(crate) fn portrait(&self, tiles: &[(IVec3, usize)]) -> Model {
        let mid = |t: &(IVec3, usize)| t.0.as_vec3() + 0.5;
        let lo = tiles
            .iter()
            .map(mid)
            .reduce(Vec3::min)
            .unwrap_or(Vec3::ZERO);
        let hi = tiles.iter().map(mid).reduce(Vec3::max).unwrap_or(Vec3::ONE);
        let middle = (lo + hi) * 0.5;
        let [a, b] = [0, 1].map(|k| FROM[k] + self.nav.pose[k]);
        let above = (crate::maths::sin(b), crate::maths::cos(b));
        let far = tiles.iter().map(|t| (mid(t) - middle).with_y(0.).length());
        // Equipment sticks out past the rooms.
        let r = far.fold(0., f32::max) + 1.;
        let tall = r * above.0 + ((hi.y - lo.y) * 0.5 + 0.8) * above.1;
        let size = (PORTRAIT.1.x / r).min(PORTRAIT.1.y / tall);
        // It comes closer from where it was on the radar, and up close the picked part
        // is in the middle.
        let (n, fly) = (&self.nav, self.nav.fly);
        let share = n.zoom.clamp(0., 1.);
        let to = self.picked_at().unwrap_or(middle);
        Model {
            at: PORTRAIT.0,
            middle: middle.lerp(to, share),
            size: size * crate::maths::powf(2., n.zoom) * (0.1 + 0.9 * fly * fly * (3. - 2. * fly)),
            around: (crate::maths::sin(a), crate::maths::cos(a)),
            above,
        }
    }
    /// The radar's sphere, with its rim at 1. It is as big as it can be with every
    /// one of `marks` still on the glass.
    pub(crate) fn sphere(&self, marks: impl Iterator<Item = Vec3>) -> Model {
        use crate::track::DISC;
        let [a, b] = [0, 1].map(|k| BEHIND[k] + self.nav.swing[k]);
        let mut m = Model {
            at: Vec2::ZERO,
            middle: Vec3::ZERO,
            size: 1.,
            around: (crate::maths::sin(a), crate::maths::cos(a)),
            above: (crate::maths::sin(b), crate::maths::cos(b)),
        };
        let mut size = DISC.1.x.min(DISC.1.y / m.above.0);
        for p in marks {
            let off = m.place(p).0.abs();
            size = size.min(DISC.1.x / off.x.max(0.01));
            size = size.min(DISC.1.y / off.y.max(0.01));
        }
        (m.at, m.size) = (DISC.0, size);
        m
    }
    pub fn model(&self) -> Option<Model> {
        let tiles: Vec<Vec3> = self.room_tiles().map(|t| t.0.as_vec3() + 0.5).collect();
        let lo = tiles.iter().copied().reduce(Vec3::min)?;
        let hi = tiles.iter().copied().reduce(Vec3::max)?;
        let own = self.room_box(self.chosen()?)?;
        let [a, b] = [0, 1].map(|k| FROM[k] + self.nav.turn[k]);
        let around = (crate::maths::sin(a), crate::maths::cos(a));
        let above = (crate::maths::sin(b), crate::maths::cos(b));
        // It fits however far around it is turned.
        let fit = |r: f32, half: f32| {
            let tall = r * above.0 + half * above.1;
            (MODEL.1.x / r).min(MODEL.1.y / tall)
        };
        let middle = (lo + hi) * 0.5;
        let far = tiles.iter().map(|t| (*t - middle).with_y(0.).length());
        let ship = fit(far.fold(0., f32::max) + 0.7, (hi.y - lo.y) * 0.5 + 0.5);
        // Close up, the room fills most of it, with some of its neighbors around.
        let half = (own.1 - own.0) * 0.5;
        let room = fit(half.with_y(0.).length() + 0.45, half.y + 0.3).max(ship);
        let k = 1. - self.nav.wide;
        Some(Model {
            at: MODEL.0,
            middle: middle.lerp((own.0 + own.1) * 0.5, k),
            size: ship + (room - ship) * k,
            around,
            above,
        })
    }
    /// Lowest and highest corner of a room, in tiles. All of them are boxes.
    pub fn room_box(&self, pod: usize) -> Option<(Vec3, Vec3)> {
        boxed(&tiles_of(&self.ship), pod)
    }
    /// Whether two rooms share a deck.
    pub fn level(&self, a: usize, b: usize) -> bool {
        let (Some(a), Some(b)) = (self.room_box(a), self.room_box(b)) else {
            return false;
        };
        a.0.y < b.1.y && b.0.y < a.1.y
    }
    /// Whether the model shows a door: those of the chosen room, and all on its deck.
    pub fn door_shown(&self, hatch: usize) -> bool {
        let Some(room) = self.chosen() else {
            return false;
        };
        let flat = self.hatches[hatch].axis != 1;
        let mut near = self.beside(hatch).into_iter();
        near.any(|p| p == room || flat && self.level(p, room))
    }
    /// The door that the buttons are for.
    pub fn door(&self) -> Option<Way> {
        let mut ways = self.ways(self.chosen()?);
        let at = ways.iter().position(|w| Some(w.hatch) == self.nav.door);
        (!ways.is_empty()).then(|| ways.swap_remove(at.unwrap_or(0)))
    }
    /// What part of the model is at a place on the glass, in pixels.
    fn model_pick(&self, p: Vec2) -> Option<Key> {
        let m = self.model()?;
        let room = self.chosen()?;
        let doors = (0..self.hatches.len()).filter(|i| self.door_shown(*i));
        let doors = doors.filter_map(|i| {
            let at = (self.hatches[i].center.as_vec3() + 0.5) / TILE as f32;
            let off = m.place(at).0.distance(p);
            // Those of the chosen room win where two are close together.
            let own = self.beside(i).contains(&room);
            (off < CLOSE.max(m.size * 0.16)).then_some((!own, off, i))
        });
        let door = doors.min_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        if let Some((.., i)) = door {
            return Some(Key::Pick(i));
        }
        // Rooms on the deck being looked at come first, since they stand out.
        let rooms = self.room_tiles().map(|(t, pod)| {
            let off = m.place(t.as_vec3() + 0.5).0.distance(p) / m.size;
            (
                pod,
                off,
                if self.level(pod, room) {
                    off
                } else {
                    off + 0.3
                },
            )
        });
        let best = rooms.min_by(|a, b| a.2.total_cmp(&b.2));
        best.filter(|b| b.1 < 0.8).map(|b| Key::Room(b.0))
    }
    /// Every tile with a room in it, and which.
    pub fn room_tiles(&self) -> impl Iterator<Item = (IVec3, usize)> {
        tiles_of(&self.ship).into_iter()
    }
    /// What is under a place on the glass, in columns and rows.
    pub fn nav_key(&self, u: f32, v: f32) -> Option<Key> {
        if !self.nav_lit() || u < 0. || v < 0. {
            return None;
        }
        let row = v as usize;
        if row == 0 {
            let at = TABS.iter().rposition(|t| u >= t.0 as f32)?;
            return Some(Key::Page(PAGES[at].0));
        }
        match self.nav.page {
            Page::Radar if !self.sensing() => None,
            Page::Radar if row == 23 && u < 16. => Some(Key::Turn),
            Page::Radar if row == 23 => self.subject().map(|_| Key::Close(!self.nav.close)),
            Page::Radar if self.nav.close => self.scan_key(u, v),
            Page::Radar => self.radar_pick(u, v).map(Key::Contact),
            Page::Rooms => {
                let left = u < 16.;
                let door = || self.door().map(|w| w.hatch);
                match row {
                    1 if !left && u >= 21. => Some(Key::Zoom),
                    ..NAME => self.model_pick(Vec2::new(u, v) * 8.),
                    ORDERS => Some(if left { Key::Valve } else { Key::Vent }),
                    MORE if left => Some(Key::View),
                    MORE if !self.known() => Some(Key::TakeOver),
                    MORE => Some(Key::LockAll),
                    DOOR => Some(Key::NextDoor(if left { -1 } else { 1 })),
                    LEAF if left => door().map(Key::Door),
                    LEAF => door().map(Key::Lock),
                    LAST => Some(if left { Key::ShutAll } else { Key::Turn }),
                    _ => None,
                }
            }
            Page::Camera if row == 22 => Some(Key::Next(if u < 16. { -1 } else { 1 })),
            Page::Camera if row >= 23 => Some(Key::View),
            Page::Camera => None,
            Page::Tasks if row == VIEWS => Some(Key::Galaxy(u >= 16.)),
            Page::Tasks if row == DEPART => match self.gate_ahead() {
                Some(_) => Some(Key::Warp),
                None => self.chosen_task().map(|_| Key::Drop),
            },
            Page::Tasks => {
                let (run, at) = (self.run()?, Vec2::new(u, v - CHART as f32));
                let near = |all: &mut dyn Iterator<Item = (usize, Vec2)>| {
                    let all = all.map(|(k, p)| (k, p.distance(at))).filter(|p| p.1 < 1.6);
                    all.min_by(|a, b| a.1.total_cmp(&b.1)).map(|p| p.0)
                };
                if self.nav.galaxy {
                    near(&mut run.systems.iter().map(|s| s.pos).enumerate()).map(Key::System)
                } else {
                    near(&mut run.stops.iter().map(|s| s.pos).enumerate()).map(Key::Course)
                }
            }
            Page::Comms => {
                let at = row.checked_sub(ANSWERS.0)? / ANSWERS.1;
                let most = match self.heard() {
                    Some((_, all)) => all.len(),
                    None => self.call().is_some() as usize,
                };
                (at < most).then_some(Key::Answer(at))
            }
        }
    }
    /// The same for whatever is under the crosshair.
    pub fn nav_aim(&self) -> Option<Key> {
        let (m, p) = self.point().filter(|p| p.0 == 26)?;
        let (u, v) = self.panel_at(m, p)?.locate(p)?;
        self.nav_key(u, v)
    }
    pub fn flip(&mut self, n: usize) {
        if let Some(p) = PAGES.get(n) {
            self.nav.page = p.0;
        }
    }
    /// T or the wheel: along the contacts, or from room to room.
    pub fn leaf(&mut self, by: i32) {
        if self.nav.page == Page::Radar {
            return match self.nav.close {
                true => self.next_line(by),
                false => self.cycle(by),
            };
        }
        if matches!(self.nav.page, Page::Tasks | Page::Comms) {
            if self.nav.page == Page::Tasks {
                let Some(run) = self.run() else { return };
                let n = run.stops.len() as i32;
                let at = run.dest.unwrap_or(run.at) as i32;
                let mut all = (1..n).map(|k| (at + by.signum() * k).rem_euclid(n) as usize);
                if let Some(k) = all.find(|k| run.open(*k)) {
                    self.chart(k);
                }
            }
            return;
        }
        let all = self.rooms();
        let Some(room) = self.chosen() else { return };
        let at = all.iter().position(|r| *r == room).unwrap_or(0) as i32;
        self.nav.room = all[(at + by).rem_euclid(all.len() as i32) as usize];
        self.nav.door = None;
    }
    /// A key of the keypad.
    pub(crate) fn press_button(&mut self, b: Button) {
        if !self.nav_lit() {
            return self.notify("NO POWER");
        }
        self.nav.tap = Some((b, TAP));
        match b {
            Button::Page(p) => self.nav.page = p,
            Button::Layer => {
                use crate::scan::LAYERS;
                let at = LAYERS.iter().position(|l| l.0 == self.nav.layer).unwrap_or(0);
                // Back on the radar it only shows which one is set.
                let next = LAYERS[(at + 1) % LAYERS.len()];
                self.nav.page = Page::Radar;
                self.press(Key::Layer(next.0));
                self.notify(format!("SHOWING   /   {}", next.1));
            }
            Button::Step(by) => self.leaf(by),
            Button::Ship => {
                let on = !(self.nav.page == Page::Radar && self.nav.close);
                self.nav.page = Page::Radar;
                if on && self.subject().is_none() {
                    self.notify("NO SHIP NEARBY");
                }
                self.press(Key::Close(on));
            }
            Button::Zoom(by) => self.zoom_by(by as f32 * 0.5),
            Button::Reset => {
                let n = &mut self.nav;
                match n.page {
                    Page::Radar if n.close => (n.pose, n.zoom, n.pick) = ([0.; 2], 0., None),
                    Page::Radar => (n.swing, n.near) = ([0.; 2], 0.),
                    Page::Rooms => (n.turn, n.wide) = ([0.; 2], 0.),
                    _ => {}
                }
            }
        }
    }
    fn zoom_by(&mut self, by: f32) {
        match self.nav.page {
            Page::Rooms => self.nav.wide = (self.nav.wide - by).clamp(0., 1.),
            Page::Radar if self.nav.close => {
                self.nav.zoom = (self.nav.zoom + by).min(CLOSEST);
                if self.nav.zoom < LEAVE {
                    self.press(Key::Close(false));
                }
            }
            Page::Radar => self.zoom_radar(by),
            _ => {}
        }
    }
    /// Roll the trackball to the right and away, which turns whatever is on the glass.
    /// Whether they point at a model on the glass, with nothing there to choose.
    pub fn aimed_model(&self) -> bool {
        !matches!(self.nav.page, Page::Camera | Page::Tasks | Page::Comms)
            && self.point().is_some_and(|p| p.0 == 26)
            && self.nav_aim().is_none()
    }
    pub(crate) fn roll_ball(&mut self, by: [f32; 2]) {
        for (b, by) in self.nav.ball.iter_mut().zip(by) {
            *b = crate::maths::wrap(*b + by);
        }
        if !matches!(self.nav.page, Page::Camera | Page::Tasks | Page::Comms) {
            self.spin(by);
        }
    }
    /// Turn the model, around and up.
    fn spin(&mut self, by: [f32; 2]) {
        let (t, from) = match self.nav.page {
            Page::Radar if self.nav.close => (&mut self.nav.pose, FROM),
            Page::Radar => (&mut self.nav.swing, BEHIND),
            _ => (&mut self.nav.turn, FROM),
        };
        t[0] = crate::maths::wrap(t[0] + by[0]);
        t[1] = (t[1] + by[1]).clamp(0.1 - from[1], 1.5 - from[1]);
    }
    /// The same with the keys, from the seat.
    pub(crate) fn turn_model(&mut self, axes: Vec3) {
        if axes.x != 0. || axes.z != 0. {
            self.roll_ball([axes.x * SPIN * DT, -axes.z * SPIN * DT]);
        }
        if axes.y != 0. {
            let way = if axes.y > 0. { 1 } else { -1 };
            self.nav.tap = Some((Button::Zoom(way), TAP));
            self.zoom_by(axes.y * SPIN * DT);
        }
    }
    pub(crate) fn turned(&self) -> [f32; 14] {
        let ([a, b], [c, d]) = (self.nav.turn, self.nav.swing);
        let [e, f] = self.nav.pose;
        let n = &self.nav;
        let pick = n.pick.map_or(-1., |p| p.number());
        let (close, layer) = (n.close as u8 as f32, n.layer as u8 as f32);
        let depth: f32 = n.depth.iter().sum();
        [a, b, n.wide, c, d, n.near, e, f, pick, close, layer, depth, n.fly, n.zoom]
    }
    /// Whether the model shows the whole ship rather than one room.
    pub fn wide(&self) -> bool {
        self.nav.wide > 0.5
    }
    /// The first click on a door of the model chooses it, the next one works it.
    fn pick_door(&mut self, hatch: usize) {
        let own = |s: &Self| s.door().is_some_and(|w| w.hatch == hatch);
        if self.nav.door == Some(hatch) && own(self) {
            return self.press(Key::Door(hatch));
        }
        self.nav.door = Some(hatch);
        if !own(self) {
            if let Some(p) = self.beside(hatch).first() {
                self.nav.room = *p;
            }
        }
    }
    /// Ask once before doing something dangerous. True the second time.
    fn certain(&mut self, key: Key, why: String) -> bool {
        if self.unsure(key) {
            self.nav.sure = None;
            return true;
        }
        self.nav.sure = Some((key, SURE));
        self.notify(format!("{why}   /   CLICK AGAIN TO CONFIRM"));
        false
    }
    fn reached(&mut self, pod: usize) -> bool {
        let ok = self.linked(pod);
        if !ok {
            self.notify("NO LINK   /   CUT OFF FROM THE TRUNK");
        }
        ok
    }
    pub fn press(&mut self, key: Key) {
        let doors = matches!(
            key,
            Key::Door(_) | Key::Lock(_) | Key::ShutAll | Key::LockAll | Key::TakeOver
        );
        if doors && !self.known() {
            let why = "THE DOORS DO NOT KNOW YOU   /   TAKE THEM OVER";
            if self.certain(Key::TakeOver, why.into()) {
                self.keys = self.side();
                self.announce("THE DOORS NOW OBEY THE BOARDERS");
            }
            return;
        }
        match key {
            Key::TakeOver => {}
            Key::Lock(h) => self.press_lock(h),
            Key::LockAll => {
                let lock = !self.locked_up();
                for i in 0..self.hatches.len() {
                    if self.wired(i) && !self.hatches[i].dead {
                        let h = &mut self.hatches[i];
                        h.locked = lock;
                        h.closing |= lock;
                    }
                }
                let now = if lock { "LOCKED" } else { "UNLOCKED" };
                self.notify(format!("ALL DOORS OF THE SHIP {now}"));
            }
            Key::Page(p) => self.nav.page = p,
            Key::Contact(t) => {
                if self.lock != Some(t) {
                    self.nav.pick = None;
                    self.set_lock(Some(t));
                }
                // Straight to a ship, since that is what there is to see more of.
                self.press(Key::Close(matches!(t, Target::Ship(_))));
            }
            Key::Close(on) => {
                if on && !self.nav.close {
                    self.nav.zoom = 0.;
                }
                self.nav.close = on;
                // Looking at a ship is what scans it, so it has to stay the same one.
                if let Some(o) = self.subject().filter(|_| on) {
                    let to = Target::Ship(o.slot);
                    if self.lock != Some(to) {
                        self.set_lock(Some(to));
                    }
                }
            }
            Key::Layer(l) => (self.nav.layer, self.nav.pick) = (l, None),
            Key::Part(p) => self.nav.pick = Some(p),
            Key::Room(pod) => (self.nav.room, self.nav.door) = (pod, None),
            Key::Turn => self.spin([std::f32::consts::FRAC_PI_4, 0.]),
            Key::Zoom => self.nav.wide = if self.nav.wide > 0.5 { 0. } else { 1. },
            Key::Pick(h) => self.pick_door(h),
            Key::NextDoor(by) => {
                let ways = self.chosen().map_or(Vec::new(), |p| self.ways(p));
                let now = self.door().map(|w| w.hatch);
                if let Some(at) = ways.iter().position(|w| Some(w.hatch) == now) {
                    let n = (at as i32 + by).rem_euclid(ways.len() as i32);
                    self.nav.door = Some(ways[n as usize].hatch);
                }
            }
            Key::Next(by) => self.leaf(by),
            Key::Entry(n) => self.pick_line(n),
            Key::Course(k) => self.chart(k),
            Key::System(n) => self.chart_system(n),
            Key::Galaxy(on) => self.nav.galaxy = on,
            Key::Warp => self.set_warp(),
            Key::Answer(n) => self.answer_call(n),
            Key::Drop => {
                let Some(uid) = self.chosen_task() else {
                    return;
                };
                if self.certain(Key::Drop, "GIVE UP THIS TASK".into()) {
                    self.drop_task(uid);
                }
            }
            Key::View => {
                self.nav.page = match self.nav.page {
                    Page::Camera => Page::Rooms,
                    _ => Page::Camera,
                }
            }
            Key::Valve => self.press_valve(),
            Key::Vent => self.press_vent(),
            Key::Door(h) => self.press_door(h),
            Key::ShutAll => {
                let Some(pod) = self.chosen() else { return };
                if self.reached(pod) {
                    for w in self.ways(pod).iter().filter(|w| !w.dead) {
                        self.hatches[w.hatch].closing = true;
                    }
                    let name = self.room_name(pod);
                    self.notify(format!("SHUTTING ALL DOORS   /   {name}"));
                }
            }
        }
    }
    /// Whether every door that takes orders is locked.
    pub fn locked_up(&self) -> bool {
        let mut all = (0..self.hatches.len()).filter(|i| self.wired(*i));
        all.all(|i| self.hatches[i].locked || self.hatches[i].dead)
    }
    fn press_lock(&mut self, hatch: usize) {
        let Some(pod) = self.chosen() else { return };
        let ways = self.ways(pod);
        let Some(way) = ways.iter().find(|w| w.hatch == hatch) else {
            return;
        };
        if !self.reached(pod) {
            return;
        }
        if way.sealed {
            self.notify("THAT DOOR IS BOARDED UP");
            return;
        }
        if way.dead {
            self.notify("THAT DOOR IS WRECKED");
            return;
        }
        let h = &mut self.hatches[hatch];
        h.locked = !way.locked;
        h.closing |= h.locked;
        let now = if way.locked { "UNLOCKED" } else { "LOCKED" };
        self.notify(format!("{} DOOR TO {} {now}", way.side, way.to));
    }
    fn press_valve(&mut self) {
        let Some(pod) = self.chosen() else { return };
        if self.valve_of(pod).is_none() || !self.reached(pod) {
            return;
        }
        let name = self.room_name(pod);
        let Some(c) = &mut self.cabin else { return };
        c.valves[pod] = !c.valves[pod];
        let now = if c.valves[pod] { "OPEN" } else { "SHUT" };
        self.notify(format!("{name} VALVE {now}"));
    }
    fn press_vent(&mut self) {
        let Some(pod) = self.chosen() else { return };
        if self.valve_of(pod).is_none() || !self.reached(pod) {
            return;
        }
        // Airlocks have a pump of their own, which keeps the air.
        if self.airlock(pod).is_some() {
            let risky = !self.switch_fills(pod) && self.bay() != Some(pod);
            if !risky || self.certain(Key::Vent, "PUMP THE AIR OUT OF THE AIRLOCK".into()) {
                self.touch_switch(pod);
            }
            return;
        }
        let name = self.room_name(pod);
        if self.dumping(pod) {
            if let Some(c) = &mut self.cabin {
                c.dump[pod] = false;
            }
            self.announce(format!("{name}   /   VENTING STOPPED"));
            return;
        }
        let piped = |c: &Cabin| c.piped.iter().any(|p| p.get(pod) == Some(&true));
        if !self.cabin.as_ref().is_some_and(piped) {
            self.notify("NO WHOLE AIR PIPE TO THIS ROOM");
            return;
        }
        let wide = self.ways(pod).iter().any(|w| w.open);
        let doors = if wide { "   /   DOORS ARE OPEN" } else { "" };
        if self.certain(Key::Vent, format!("VENT {name} INTO SPACE{doors}")) {
            if let Some(c) = &mut self.cabin {
                c.dump[pod] = true;
            }
            self.announce(format!("WARNING   /   VENTING {name}"));
        }
    }
    fn press_door(&mut self, hatch: usize) {
        let Some(pod) = self.chosen() else { return };
        let ways = self.ways(pod);
        let Some(way) = ways.iter().find(|w| w.hatch == hatch) else {
            return;
        };
        if !self.reached(pod) {
            return;
        }
        if way.sealed {
            self.notify("THAT DOOR IS BOARDED UP");
            return;
        }
        if way.dead {
            self.notify("THAT DOOR IS WRECKED");
            return;
        }
        if !way.open {
            let c = self.cabin.as_ref().expect("a cabin has the doors");
            let to = c.ways(pod).into_iter().find(|w| w.0 == hatch);
            let past = to.and_then(|w| w.1).map_or(0., |p| c.air.pressure(p));
            let risky = (c.air.pressure(pod) - past).abs() > RISKY;
            let why = format!("{} DOOR   /   NO AIR ON ONE SIDE", way.side);
            if risky && !self.certain(Key::Door(hatch), why) {
                return;
            }
        }
        self.hatches[hatch].closing = way.open;
        let now = if way.open { "SHUTTING" } else { "OPENING" };
        self.notify(format!("{now} {} DOOR TO {}", way.side, way.to));
    }
}
