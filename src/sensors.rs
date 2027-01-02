//! The sensor station beside the helm: what its pages are, and what can be done on them.
//! Whoever sits down there sees them all over the window, see chart.rs, and everybody
//! else on its glass. Only what matters to the ship is kept here, so everybody has the
//! same.
use crate::{
    breach::Cabin,
    life::{Supply, Valve},
    parts::TILE,
    ship::{Device, Role},
    sim::{Mode, Sim, DT},
    switches::Button,
    track::{Target, RANGE},
    Volume,
};
use glam::{IVec3, Quat, Vec3};
/// Seconds that the first sweep takes to reach the end of the sensors' range. They go
/// on by themselves after that.
const SWEEP: f32 = 4.;
/// Seconds to ask again for something dangerous.
const SURE: f32 = 4.;
/// Material of a room camera, and of its lens.
const CASE: u8 = 4;
const LENS: u8 = 11;
/// Seconds that a key stays down.
const TAP: f32 = 0.18;
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Page {
    /// The places around the star, and which of them is next.
    #[default]
    System,
    /// The systems, and which of them is next.
    Sector,
    /// What is around the ship, and up close what a scan tells about one of them.
    Tactical,
    /// Air in every room.
    Life,
}
pub const PAGES: [(Page, &str); 4] = [
    (Page::System, "SYSTEM"),
    (Page::Sector, "SECTOR"),
    (Page::Tactical, "TACTICAL"),
    (Page::Life, "LIFE SUPPORT"),
];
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
/// Something that can be done at the station.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Page(Page),
    /// A place in the system to go to next, or no longer.
    Next(usize),
    /// One more stop on the way, or one less.
    Add(usize),
    /// Through the gate to another system, instead of the stops in this one or after them, or
    /// no longer.
    Cross(usize),
    Past(usize),
    /// Through the gate that they are at, or no longer.
    Warp,
    /// Give up a task.
    Drop(u32),
    /// Lock on, or let go.
    Lock(Target),
    /// Look closely at another ship, or no longer.
    Scan(Option<usize>),
    /// The oxygen of a room, by pod, and its air out into space.
    Valve(usize),
    Vent(usize),
    /// Make the doors of somebody else's ship take orders from here.
    TakeOver,
    /// One of the answers on the radio.
    Answer(usize),
    /// Show the gunners a part of the ship that is looked at, or no longer.
    Mark(usize),
}
impl Key {
    /// Four bytes, for the other computer: what it is, and a number of up to 24 bits.
    pub(crate) fn write(self) -> [u8; 4] {
        let (kind, n) = match self {
            Key::Page(p) => (0, p as u32),
            Key::Next(k) => (1, k as u32),
            Key::Warp => (3, 0),
            Key::Add(k) => (19, k as u32),
            Key::Cross(n) => (20, n as u32),
            Key::Past(n) => (21, n as u32),
            Key::Drop(uid) => (4, uid),
            Key::Scan(None) => (5, 0),
            Key::Scan(Some(n)) => (6, n as u32),
            Key::Valve(n) => (7, n as u32),
            Key::Vent(n) => (8, n as u32),
            Key::TakeOver => (9, 0),
            Key::Answer(n) => (10, n as u32),
            Key::Mark(n) => (18, n as u32),
            Key::Lock(Target::Ship(n)) => (11, n as u32),
            Key::Lock(Target::Torpedo(n)) => (12, n),
            Key::Lock(Target::Wreck(n)) => (13, n),
            Key::Lock(Target::Item(n)) => (14, n),
            Key::Lock(Target::Person(n)) => (15, n),
            Key::Lock(Target::Gate) => (16, 0),
            Key::Lock(Target::Berth) => (17, 0),
        };
        let [a, b, c, _] = n.to_le_bytes();
        [kind, a, b, c]
    }
    pub(crate) fn read([kind, a, b, c]: [u8; 4]) -> Option<Self> {
        let n = u32::from_le_bytes([a, b, c, 0]);
        let k = n as usize;
        Some(match kind {
            0 => Key::Page(PAGES.get(k)?.0),
            1 => Key::Next(k),
            3 => Key::Warp,
            4 => Key::Drop(n),
            5 => Key::Scan(None),
            6 => Key::Scan(Some(k)),
            7 => Key::Valve(k),
            8 => Key::Vent(k),
            9 => Key::TakeOver,
            10 => Key::Answer(k),
            11 => Key::Lock(Target::Ship(k)),
            12 => Key::Lock(Target::Torpedo(n)),
            13 => Key::Lock(Target::Wreck(n)),
            14 => Key::Lock(Target::Item(n)),
            15 => Key::Lock(Target::Person(n)),
            16 => Key::Lock(Target::Gate),
            17 => Key::Lock(Target::Berth),
            18 => Key::Mark(k),
            19 => Key::Add(k),
            20 => Key::Cross(k),
            21 => Key::Past(k),
            _ => return None,
        })
    }
}
#[derive(Clone, Default)]
pub struct Station {
    pub page: Page,
    /// One of the other ships is looked at closely.
    pub close: bool,
    /// How much of each ship has been scanned, 0 to 1, by slot.
    pub(crate) depth: [f32; crate::encounter::SHIPS],
    /// Seconds since the sensors began to sweep.
    pub(crate) scan: Option<f32>,
    /// Ships whose names a scan has told, by slot.
    named: [bool; crate::encounter::SHIPS],
    /// The part that the gunners are to hit: the ship and its pod.
    pub(crate) mark: Option<(usize, usize)>,
    /// How far off this ship can be made out, and which of the others it makes out itself.
    pub(crate) glow: Option<f32>,
    pub(crate) sees: [Option<bool>; crate::encounter::SHIPS],
    /// Where a hostile crew last saw the ship that they are after, and whether they lie in
    /// wait.
    pub(crate) notice: Option<crate::heat::Trace>,
    pub(crate) dark: bool,
    /// The one that was looked at last.
    pub(crate) subject: Option<usize>,
    /// What it is fitted with, and seconds until that is looked at again.
    pub(crate) survey: Option<crate::scan::Survey>,
    pub(crate) look: f32,
    /// How far the trackball has been rolled, to the right and away, in radians. The view
    /// on the glass turns with it.
    pub ball: [f32; 2],
    /// How much closer that is, in powers of 2.
    pub zoom: f32,
    /// The key that is down, and for how long.
    tap: Option<(Button, f32)>,
    /// Waiting for a second time, and for how long.
    sure: Option<(Key, f32)>,
}
impl Station {
    /// Whether a key is down. That of the open page stays so.
    pub(crate) fn pressed(&self, b: Button) -> bool {
        b == Button::Page(self.page) || self.tap.is_some_and(|t| t.0 == b)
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
        self.sees[slot] = None;
        self.mark = self.mark.filter(|m| m.0 != slot);
        self.subject = None;
    }
    pub(crate) fn digest(&self) -> [f32; 8] {
        let depth: f32 = self.depth.iter().sum();
        let [a, b] = self.ball;
        [self.page as u8 as f32, self.close as u8 as f32, a, b, self.zoom, depth, self.mark.map_or(-1., |m| (m.0 * 1000 + m.1) as f32), self.glow.unwrap_or(0.)]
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
    /// Whether a room has a door that stands open.
    fn draughty(&self, pod: usize) -> bool {
        let Some(c) = &self.cabin else { return false };
        c.ways(pod).iter().any(|w| !self.hatches[w.0].closing && !self.hatches[w.0].sealed())
    }
    /// The camera of a room, if it works.
    pub fn room_view(&self, pod: usize) -> Option<(Vec3, Quat)> {
        let eye = self.ship.eyes.iter().find(|e| e.pod == pod)?;
        let whole = self.hull.get(eye.cell) == CASE;
        (whole && self.linked(pod)).then_some(eye.view)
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
        self.step_heat();
        let on = self.sensing();
        let any = self.subject().is_some() && matches!(self.lock, Some(Target::Ship(_)));
        let n = &mut self.nav;
        // Nobody has to ask for a sweep.
        n.scan = on.then(|| n.scan.map_or(0., |t| t + DT));
        n.close &= any;
        n.tap = n.tap.map(|(b, t)| (b, t - DT)).filter(|t| t.1 > 0.);
        n.sure = n.sure.map(|(k, t)| (k, t - DT)).filter(|s| s.1 > 0.);
        self.step_scan();
    }
    /// Whether a key was clicked once and waits for the second time.
    pub fn unsure(&self, key: Key) -> bool {
        self.nav.sure.is_some_and(|s| s.0 == key)
    }
    /// Lowest and highest corner of a room, in tiles. All of them are boxes.
    pub fn room_box(&self, pod: usize) -> Option<(Vec3, Vec3)> {
        boxed(&tiles_of(&self.ship), pod)
    }
    /// Every tile with a room in it, and which.
    pub fn room_tiles(&self) -> impl Iterator<Item = (IVec3, usize)> {
        tiles_of(&self.ship).into_iter()
    }
    /// A key of the keypad.
    pub(crate) fn press_button(&mut self, b: Button) {
        if !self.nav_lit() {
            return self.notify("NO POWER");
        }
        self.nav.tap = Some((b, TAP));
        match b {
            Button::Page(p) => self.nav.page = p,
            // Whoever sits there has a view of their own, which chart.rs moves.
            _ if self.mode == Mode::Console(Role::Nav) => {}
            Button::Step(by) => self.cycle(by),
            Button::Zoom(by) => self.nav.zoom = (self.nav.zoom + by as f32 * 0.5).clamp(-1., 3.),
            Button::Reset => (self.nav.ball, self.nav.zoom) = ([0.; 2], 0.),
        }
    }
    /// Ask once before doing something dangerous. True the second time.
    fn certain(&mut self, key: Key, why: String) -> bool {
        if self.unsure(key) {
            self.nav.sure = None;
            return true;
        }
        self.nav.sure = Some((key, SURE));
        self.notify(format!("{why}   /   AGAIN TO CONFIRM"));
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
        if !self.nav_lit() {
            return self.notify("NO POWER");
        }
        match key {
            Key::Page(p) => self.nav.page = p,
            Key::Next(k) => self.chart(k),
            Key::Add(k) => self.add_stop(k),
            Key::Cross(n) => self.pass_through(n, false),
            Key::Past(n) => self.pass_through(n, true),
            Key::Warp => match self.run().is_some_and(|r| r.warp) {
                true => {
                    let run = &mut self.job.as_mut().unwrap().run;
                    run.warp = false;
                    run.gate = None;
                }
                false => self.set_warp(),
            },
            Key::Drop(uid) => {
                if self.certain(key, "FORGET ABOUT THIS".into()) {
                    self.drop_task(uid);
                }
            }
            Key::Lock(t) => {
                let there = self.sensing() && self.contacts().iter().any(|b| b.target == t);
                if there {
                    self.set_lock(Some(t).filter(|_| self.lock != Some(t)));
                }
            }
            Key::Scan(None) => self.nav.close = false,
            // Looking at a ship is what scans it, so it has to stay the same one.
            Key::Scan(Some(n)) => {
                if self.sensing() && self.vessel(n).is_some() {
                    self.nav.close = true;
                    if self.lock != Some(Target::Ship(n)) {
                        self.set_lock(Some(Target::Ship(n)));
                    }
                }
            }
            Key::Valve(pod) => self.press_valve(pod),
            Key::Vent(pod) => self.press_vent(pod),
            Key::TakeOver => {
                if !self.known() && self.certain(key, "TAKE THE DOORS OVER".into()) {
                    self.keys = self.side();
                    self.announce("THE DOORS NOW OBEY THE BOARDERS");
                }
            }
            Key::Answer(n) => self.answer_call(n),
            Key::Mark(pod) => {
                let Some(slot) = self.painted().iter().find(|m| m.pod == pod).and_then(|_| self.subject()).map(|o| o.slot) else {
                    return;
                };
                let now = Some((slot, pod)).filter(|m| self.nav.mark != Some(*m));
                self.nav.mark = now;
                let name = self.vessel(slot).map_or("", |o| o.ship.pods[pod].spec.name);
                self.announce(match now {
                    Some(_) => format!("TARGET   /   {name}"),
                    None => "TARGET MARK OFF".into(),
                });
            }
        }
    }
    fn press_valve(&mut self, pod: usize) {
        if self.valve_of(pod).is_none() || !self.reached(pod) {
            return;
        }
        let name = self.room_name(pod);
        let Some(c) = &mut self.cabin else { return };
        c.valves[pod] = !c.valves[pod];
        let now = if c.valves[pod] { "OPEN" } else { "SHUT" };
        self.notify(format!("{name} VALVE {now}"));
    }
    fn press_vent(&mut self, pod: usize) {
        if self.valve_of(pod).is_none() || !self.reached(pod) {
            return;
        }
        // Airlocks have a pump of their own, which keeps the air.
        if self.airlock(pod).is_some() {
            let risky = !self.switch_fills(pod) && self.bay() != Some(pod);
            if !risky || self.certain(Key::Vent(pod), "PUMP THE AIR OUT OF THE AIRLOCK".into()) {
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
        let doors = if self.draughty(pod) { "   /   DOORS ARE OPEN" } else { "" };
        if self.certain(Key::Vent(pod), format!("VENT {name} INTO SPACE{doors}")) {
            if let Some(c) = &mut self.cabin {
                c.dump[pod] = true;
            }
            self.announce(format!("WARNING   /   VENTING {name}"));
        }
    }
}
