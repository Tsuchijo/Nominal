//! The sensor station beside the helm: what its three pages show, and what each
//! place on the glass does. The radar itself is in track.rs. Everything here
//! belongs to the ship, so everyone who looks at the glass sees the same page.
use crate::{
    breach::Cabin,
    life::{Supply, Valve},
    parts::TILE,
    ship::Device,
    sim::{Sim, DT},
    track::{Target, LIST, RANGE},
    Volume,
};
use glam::{IVec3, Quat, Vec2, Vec3};
/// Seconds that a life scan takes to reach the end of the sensors' range, and that
/// its results stay up afterward.
const SWEEP: f32 = 4.;
const KEEP: f32 = 30.;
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
/// Part of it that shows the deck plan, in pixels.
const PLAN: (Vec2, Vec2) = (Vec2::new(4., 18.), Vec2::new(120., 104.));
/// Text rows of the buttons on the room page, and where the list of doors starts
/// and how long each of its two columns is.
pub const VALVE: usize = 8;
pub const VENT: usize = 10;
pub const VIEW: usize = 12;
pub const DECK: usize = 14;
pub const DOORS: (usize, usize) = (17, 6);
/// Column where the locks start, with one column of doors.
pub const LOCK: usize = 26;
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Page {
    #[default]
    Radar,
    Rooms,
    Camera,
}
pub const PAGES: [(Page, &str); 3] = [
    (Page::Radar, "1 RADAR"),
    (Page::Rooms, "2 ROOMS"),
    (Page::Camera, "3 CAMERA"),
];
/// Something on the glass that can be clicked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Page(Page),
    Contact(Target),
    Scan,
    /// A room on the plan, by pod.
    Room(usize),
    Valve,
    Vent,
    /// To the camera of the chosen room, or back to its controls.
    View,
    Deck,
    /// By hatch.
    Door(usize),
    ShutAll,
    /// Lock or unlock a door, by hatch.
    Lock(usize),
    /// The same for every door of the ship.
    LockAll,
    /// Make the doors of somebody else's ship take orders from here.
    TakeOver,
    Next(i32),
}
#[derive(Clone, Default)]
pub struct Station {
    pub page: Page,
    /// Pod of the chosen room.
    room: usize,
    /// Deck on the plan, in tiles. None for the one with the room on it.
    deck: Option<i32>,
    /// Seconds since a life scan began.
    scan: Option<f32>,
    /// Waiting for a second click, and for how long.
    sure: Option<(Key, f32)>,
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
    pub locked: bool,
    /// Straight into space.
    pub space: bool,
}
/// How the plan of one deck fits on the glass.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub deck: i32,
    /// Lowest and highest tile of all the rooms.
    pub span: (IVec3, IVec3),
    /// Pixels to a tile, and where the lowest one starts.
    pub size: f32,
    pub at: Vec2,
}
impl Plan {
    /// A place in the ship's cells, on the glass. The bow is at the top.
    pub fn place(&self, p: Vec3) -> Vec2 {
        let q = p / TILE as f32 - self.span.0.as_vec3();
        self.at + Vec2::new(q.x, q.z) * self.size
    }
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
        let lights = self.ship.circuits.iter().filter_map(|c| match c.device {
            Device::Light(pod) => Some(pod as usize),
            _ => None,
        });
        let mut all: Vec<usize> = lights.collect();
        all.sort_unstable();
        all.dedup();
        all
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
                open: !h.closing,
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
        let link = self.link();
        let others = self.mate.iter().map(|m| &**m);
        let others = others.chain(self.foes.iter().map(|f| &f.person));
        let others = others.filter(|m| !m.crew.lost).filter_map(|m| {
            let at = match m.slot == self.slot {
                true => m.pos,
                false => link?.back(m.pos),
            };
            Some((m.id, at))
        });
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
        let n = &mut self.nav;
        n.scan = n.scan.map(|t| t + DT).filter(|t| on && *t < SWEEP + KEEP);
        n.sure = n.sure.map(|(k, t)| (k, t - DT)).filter(|s| s.1 > 0.);
    }
    /// Whether a key was clicked once and waits for the second time.
    pub fn unsure(&self, key: Key) -> bool {
        self.nav.sure.is_some_and(|s| s.0 == key)
    }
    /// How the plan is drawn, for the deck being looked at.
    pub fn plan(&self) -> Option<Plan> {
        let rooms = self.rooms();
        let tiles: Vec<IVec3> = self.room_tiles().map(|t| t.0).collect();
        let lo = tiles.iter().copied().reduce(IVec3::min)?;
        let hi = tiles.iter().copied().reduce(IVec3::max)?;
        let room = self.chosen()?;
        let own = self.room_tiles().find(|t| t.1 == room);
        let deck = self.nav.deck.or(own.map(|t| t.0.y))?;
        debug_assert!(!rooms.is_empty());
        let n = (hi - lo + 1).as_vec3();
        let size = (PLAN.1.x / n.x).min(PLAN.1.y / n.z).min(26.).floor();
        let at = PLAN.0 + ((PLAN.1 - Vec2::new(n.x, n.z) * size) * 0.5).floor();
        Some(Plan {
            deck: deck.clamp(lo.y, hi.y),
            span: (lo, hi),
            size,
            at,
        })
    }
    /// Every tile with a room in it, and which.
    pub fn room_tiles(&self) -> impl Iterator<Item = (IVec3, usize)> + '_ {
        let rooms = self.rooms();
        let g = crate::parts::GRID;
        let all = self.ship.tiles.iter().enumerate();
        all.filter_map(move |(i, pod)| {
            let (i, pod) = (i as i32, *pod as usize);
            let at = IVec3::new(i % g.x, i / g.x % g.y, i / g.x / g.y);
            rooms.contains(&pod).then_some((at, pod))
        })
    }
    /// What is under a place on the glass, in columns and rows.
    pub fn nav_key(&self, u: f32, v: f32) -> Option<Key> {
        if !self.nav_lit() || u < 0. || v < 0. {
            return None;
        }
        let row = v as usize;
        if row == 0 {
            return Some(Key::Page(PAGES[((u / 32. * 3.) as usize).min(2)].0));
        }
        match self.nav.page {
            Page::Radar if !self.sensing() => None,
            Page::Radar if row >= LIST.0 + LIST.1 => Some(Key::Scan),
            Page::Radar => self.radar_pick(u, v).map(Key::Contact),
            Page::Rooms if row >= DOORS.0 => {
                let ways = self.ways(self.chosen()?);
                // One column if they fit in it.
                let second = u >= 16. && ways.len() > DOORS.1;
                let n = (row - DOORS.0) + if second { DOORS.1 } else { 0 };
                let way = ways.get(n).filter(|_| row < DOORS.0 + DOORS.1);
                // The end of each line is its lock.
                let lock = if ways.len() > DOORS.1 {
                    u % 16. >= 13.
                } else {
                    u >= LOCK as f32
                };
                way.map(|w| {
                    if lock {
                        Key::Lock(w.hatch)
                    } else {
                        Key::Door(w.hatch)
                    }
                })
            }
            Page::Rooms if row == DOORS.0 - 1 => Some(match u < 16. {
                _ if !self.known() => Key::TakeOver,
                true => Key::ShutAll,
                false => Key::LockAll,
            }),
            Page::Rooms if u >= 16. => match row {
                VALVE => Some(Key::Valve),
                VENT => Some(Key::Vent),
                VIEW => Some(Key::View),
                DECK => Some(Key::Deck),
                _ => None,
            },
            Page::Rooms => {
                let plan = self.plan()?;
                let p = (Vec2::new(u, v) * 8. - plan.at) / plan.size;
                let t = plan.span.0 + IVec3::new(p.x.floor() as i32, 0, p.y.floor() as i32);
                let t = t.with_y(plan.deck);
                let mut all = self.room_tiles();
                all.find(|r| r.0 == t).map(|r| Key::Room(r.1))
            }
            Page::Camera if row == 22 => Some(Key::Next(if u < 16. { -1 } else { 1 })),
            Page::Camera if row >= 23 => Some(Key::View),
            Page::Camera => None,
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
            return self.cycle(by);
        }
        let all = self.rooms();
        let Some(room) = self.chosen() else { return };
        let at = all.iter().position(|r| *r == room).unwrap_or(0) as i32;
        self.nav.room = all[(at + by).rem_euclid(all.len() as i32) as usize];
        self.nav.deck = None;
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
            Key::Contact(t) => self.set_lock(Some(t)),
            Key::Scan => {
                self.nav.scan = Some(0.);
                self.notify("SCANNING FOR LIFE");
            }
            Key::Room(pod) => (self.nav.room, self.nav.deck) = (pod, None),
            Key::Next(by) => self.leaf(by),
            Key::View => {
                self.nav.page = match self.nav.page {
                    Page::Camera => Page::Rooms,
                    _ => Page::Camera,
                }
            }
            Key::Deck => {
                if let Some(p) = self.plan() {
                    let (lo, hi) = (p.span.0.y, p.span.1.y);
                    self.nav.deck = Some(if p.deck >= hi { lo } else { p.deck + 1 });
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
