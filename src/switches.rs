//! Switches that people throw by hand: the main breaker, one for every circuit on
//! the breaker panel, and those of the airlocks. They are not made of hull cells,
//! so they can be small, stand at any angle and move. switches() in trace.wgsl
//! draws them.
use crate::{
    breach::Cabin,
    flight::Input,
    sensors::{Page, Station},
    ship::{Device, Panel, Role, Ship},
    sim::{Mode, Sim},
    Volume,
};
use glam::{Vec2, Vec3};
/// Arm's length, in cells.
const REACH: f32 = 44.;
/// How far one stands out from the wall.
const DEEP: f32 = 1.4;
/// First text row of the circuits on a panel, and the columns that their switches
/// cover.
pub const TOP: usize = 4;
pub const COLUMNS: usize = 8;
/// What is written on the breakers where there is more than one panel.
const MAINS: [&str; 6] = ["PANEL 1 MAIN", "PANEL 2 MAIN", "PANEL 3 MAIN", "PANEL 4 MAIN", "PANEL 5 MAIN", "PANEL 6 MAIN"];
/// Half the size of the plates.
const BREAKER: Vec2 = Vec2::new(2.5, 3.8);
const AIRLOCK: Vec2 = Vec2::new(1.75, 2.65);
/// Where a switch is fixed: the middle of its back, and two of its sides.
#[derive(Clone, Copy, Debug)]
pub struct Plate {
    pub at: Vec3,
    pub right: Vec3,
    pub up: Vec3,
}
impl Plate {
    pub fn new(at: Vec3, out: Vec3, up: Vec3) -> Self {
        let right = up.cross(out);
        Self { at, right, up }
    }
    pub fn out(&self) -> Vec3 {
        self.right.cross(self.up)
    }
    /// Whether the wall it is on is still there.
    pub fn held(&self, hull: &Volume) -> bool {
        let behind = |d: f32| hull.get((self.at - self.out() * d).floor().as_ivec3());
        [0.5, 1.5, 2.5]
            .iter()
            .any(|d| !matches!(behind(*d), 0 | 14))
    }
}
/// A board of labeled switches, which go along its rows from the top.
#[derive(Clone, Copy, Debug)]
pub struct Board {
    /// The middle of its top edge.
    pub top: Plate,
    pub wide: f32,
    pub tall: f32,
    pub columns: usize,
}
impl Board {
    /// The nth of `count` switches, and half its size. They share out the height.
    fn place(&self, n: usize, count: usize) -> (Plate, Vec2) {
        // A row less wide, if that leaves no hole at the end.
        let k = self.columns;
        let k = if k > 1 && count % k > 0 && count % (k - 1) == 0 { k - 1 } else { k };
        let (wide, each) = (self.wide / k as f32, (self.tall / count.div_ceil(k) as f32).min(3.));
        let aside = (n % k) as f32 + 0.5 - k as f32 * 0.5;
        let down = each * ((n / k) as f32 + 0.5);
        let at = self.top.at + self.top.right * wide * aside - self.top.up * down;
        (Plate { at, ..self.top }, Vec2::new(wide * 0.5 - 0.1, each * 0.5 - 0.06))
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Work {
    Breaker,
    /// Pumps the room out, or lets the air back in.
    Airlock,
    /// A row of circuits.
    Circuit(usize),
    /// A place on a panel for one more.
    Spare,
    /// Above the captain's screens.
    Helm(Knob),
    /// On the keypad of the sensor station.
    Sensor(Button),
}
/// What the pilot's keys do, as switches.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Knob {
    Lock,
    Face,
    Damp,
    Spin,
    Stop,
    Path,
}
/// In the order they stand in, with the key for each.
pub const KNOBS: [(Knob, &str); 6] = [
    (Knob::Lock, "T LOCK ON"),
    (Knob::Face, "H FACE TARGET"),
    (Knob::Damp, "Z DAMPING"),
    (Knob::Spin, "R FREE SPIN"),
    (Knob::Stop, "X FULL STOP"),
    (Knob::Path, "N FLIGHT PATH"),
];
/// A key of the sensor station.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button {
    Page(Page),
    /// Along the contacts.
    Step(i32),
    /// Closer, or farther away.
    Zoom(i32),
    /// The view as it was to begin with.
    Reset,
}
impl Button {
    /// What does the same on the keyboard of whoever sits there.
    pub fn key(self) -> &'static str {
        match self {
            Button::Page(p) => ["1", "2", "3", "4"][p as usize],
            Button::Step(by) => if by < 0 { "<" } else { ">" },
            Button::Zoom(by) => if by < 0 { "-" } else { "+" },
            Button::Reset => "R",
        }
    }
    /// What it does, for whoever looks at it.
    pub fn does(self) -> String {
        match self {
            Button::Page(p) => format!("{} PAGE", crate::sensors::PAGES[p as usize].1),
            Button::Step(by) => if by < 0 { "PREVIOUS" } else { "NEXT" }.into(),
            Button::Zoom(by) => if by < 0 { "ZOOM OUT" } else { "ZOOM IN" }.into(),
            Button::Reset => "RESET THE VIEW".into(),
        }
    }
}
/// In the order they stand in.
pub const KEYPAD: [(Button, &str); 9] = [
    (Button::Page(Page::System), "SYSTEM"),
    (Button::Page(Page::Sector), "SECTOR"),
    (Button::Page(Page::Tactical), "TAC"),
    (Button::Page(Page::Life), "LIFE"),
    (Button::Step(-1), "PREV"),
    (Button::Step(1), "NEXT"),
    (Button::Zoom(-1), "ZOOM"),
    (Button::Zoom(1), "ZOOM"),
    (Button::Reset, "RESET"),
];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lamp {
    Dark,
    Green,
    Amber,
    Red,
    Blue,
}
#[derive(Clone, Copy, Debug)]
pub struct Switch {
    pub pod: usize,
    /// Tells it from others in the same pod.
    pub number: usize,
    pub work: Work,
    pub plate: Plate,
    pub half: Vec2,
    /// Thrown up, or to the right.
    pub on: bool,
    pub lamp: Lamp,
    pub label: &'static str,
    /// On a board, with its name on it.
    pub board: bool,
}
impl Switch {
    /// What is written at either end of its throw.
    pub fn words(&self) -> [&'static str; 2] {
        match self.work {
            Work::Airlock => ["AIR", "VACUUM"],
            Work::Sensor(b) => [b.key(), ""],
            Work::Spare => ["", ""],
            _ => ["ON", "OFF"],
        }
    }
    /// How far along a line it is.
    pub(crate) fn meet(&self, o: Vec3, d: Vec3) -> Option<f32> {
        if self.work == Work::Spare {
            return None;
        }
        let p = &self.plate;
        let turn = |v: Vec3| Vec3::new(v.dot(p.right), v.dot(p.up), v.dot(p.out()));
        let (o, d) = (turn(o - p.at), turn(d));
        let inv = d.map(|v| 1. / if v.abs() < 1e-6 { 1e-6 } else { v });
        // Levers have an arm on either side, and stand out farther.
        let (arms, deep) = match self.work {
            Work::Circuit(_) | Work::Helm(_) if self.board => (0., DEEP + 0.4),
            Work::Circuit(_) | Work::Sensor(_) => (0., DEEP),
            _ => (0.8, DEEP + 0.8),
        };
        let half = (self.half + Vec2::X * arms).extend(0.);
        let (a, b) = ((-half - o) * inv, (half + Vec3::Z * deep - o) * inv);
        let near = a.min(b).max_element();
        (near > 0. && near < a.max(b).min_element()).then_some(near)
    }
}
/// Every switch on a ship that still has a wall behind it.
pub(crate) fn all(ship: &Ship, hull: &Volume, cabin: Option<&Cabin>, helm: [bool; 6], nav: &Station) -> Vec<Switch> {
    let mut out = Vec::new();
    let rows = ship.rows();
    let pitch = ship.pitch();
    let panels = ship.panels();
    for (pod, p) in ship.pods.iter().enumerate() {
        let mut number = 0;
        let mut add = |work, plate: Plate, half, on, lamp, label| {
            if plate.held(hull) {
                out.push(Switch {
                    pod,
                    number,
                    work,
                    plate,
                    half,
                    on,
                    lamp,
                    label,
                    board: matches!(work, Work::Helm(_))
                        || matches!(work, Work::Circuit(_) | Work::Spare) && p.mount.board.is_some(),
                });
            }
            number += 1;
        };
        if let Some(plate) = p.mount.breaker {
            let lamp = match (ship.tripped, ship.supply) {
                (true, _) => Lamp::Red,
                (_, true) => Lamp::Green,
                _ => Lamp::Dark,
            };
            let on = !ship.tripped;
            // Which of the pages is about this one.
            let k = panels.iter().position(|q| q.pod == pod).filter(|_| panels.len() > 1);
            let label = k.and_then(|k| MAINS.get(k)).unwrap_or(&"MAIN BREAKER");
            add(Work::Breaker, plate, BREAKER, on, lamp, label);
        }
        let doors = [p.mount.switch].into_iter().chain(p.mount.buttons);
        for plate in doors.flatten() {
            // The same colors as the lamps on the doors: blue for air, orange for none.
            let lock = cabin.filter(|c| c.phase(pod).is_some());
            let on = !lock.is_some_and(|c| c.fills(pod));
            let lamp = match lock.map(|c| c.airy(pod)) {
                Some(true) => Lamp::Blue,
                Some(false) => Lamp::Amber,
                None => Lamp::Dark,
            };
            add(Work::Airlock, plate, AIRLOCK, on, lamp, p.spec.name);
        }
        for (k, (knob, label)) in KNOBS.into_iter().enumerate() {
            let Some(board) = p.mount.knobs else { break };
            let (plate, half) = board.place(k, KNOBS.len());
            let lamp = match (ship.live(Device::Guidance), helm[k]) {
                (true, true) => Lamp::Green,
                (true, _) => Lamp::Amber,
                _ => Lamp::Dark,
            };
            add(Work::Helm(knob), plate, half, helm[k], lamp, label);
        }
        for (k, (button, label)) in KEYPAD.into_iter().enumerate() {
            let Some(board) = p.mount.keypad else { break };
            let (plate, half) = board.place(k, KEYPAD.len());
            let on = nav.pressed(button);
            let lamp = if on && ship.picture(pod) { Lamp::Amber } else { Lamp::Dark };
            add(Work::Sensor(button), plate, half, on, lamp, label);
        }
        let role = p.spec.role;
        let Some(panel) = p.mount.panel.filter(|q| matches!(q.material, 16 | 17)) else {
            continue;
        };
        let own = panels.iter().find(|q| q.pod == pod);
        let shown = rows.iter().enumerate();
        let shown = shown.filter(|(i, r)| match role {
            Role::Distribution => own.is_some_and(|q| q.rows.contains(i)),
            _ => r.drive,
        });
        let taken = shown.clone().count();
        let count = own.map_or(taken, |q| q.slots);
        for (line, (row, r)) in shown.enumerate() {
            let lamp = match (r.requested, r.live) {
                (_, true) => Lamp::Green,
                (true, _) => Lamp::Amber,
                _ => Lamp::Dark,
            };
            let (plate, half) = match p.mount.board {
                Some(b) => b.place(line, count),
                None => {
                    let half = Vec2::new(3.5, 0.46 * (pitch as f32).min(1.25));
                    (beside(&panel, line * pitch), half)
                }
            };
            add(Work::Circuit(row), plate, half, r.requested, lamp, r.label);
        }
        for (b, line) in p.mount.board.iter().flat_map(|b| (taken..count).map(move |n| (b, n))) {
            let (plate, half) = b.place(line, count);
            add(Work::Spare, plate, half, false, Lamp::Dark, "SPARE");
        }
    }
    out
}
/// On the glass, at the start of the line that it switches.
fn beside(p: &Panel, line: usize) -> Plate {
    let down = (TOP + line) as f32 + 0.5;
    // Where that line is seen, if the glass is curved.
    let (c, _) = crate::crt::shown(Vec2::new(COLUMNS as f32 * 0.5 - 0.2, down), p.size());
    let at = p.corner + p.across * c.x + p.down * c.y;
    Plate::new(at, p.normal(), -p.down)
}
/// A hand controller, and what is done with it, each from -1 to 1.
#[derive(Clone, Copy, Debug)]
pub struct Stick {
    pub pod: usize,
    pub plate: Plate,
    /// Turns or aims. The other kind pushes.
    pub turns: bool,
    /// Leaning right and forward, twisted to the right, and pulled up.
    pub way: [f32; 4],
}
/// Where a hand holds a controller that leans this way. controller() in trace.wgsl
/// draws them.
pub fn grip(plate: &Plate, way: [f32; 4]) -> Vec3 {
    let [a, b] = [way[0], way[1]].map(|v| crate::maths::sin(v * 0.38));
    let p = (Vec3::new(a, b, 1.).normalize() * 2.9 + Vec3::Z * (0.7 + way[3] * 0.45)) * 0.72;
    plate.at + plate.right * p.x + plate.up * p.y + plate.out() * p.z
}
/// A trackball, and how far it has been rolled to the right and away, in radians.
#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub pod: usize,
    pub plate: Plate,
    pub rolled: [f32; 2],
}
fn balls(ship: &Ship, hull: &Volume, nav: &Station) -> Vec<Ball> {
    let all = ship.pods.iter().enumerate();
    let all = all.filter_map(|(pod, p)| Some((pod, p.mount.ball?)));
    let all = all.filter(|b| b.1.held(hull));
    all.map(|(pod, plate)| Ball { pod, plate, rolled: nav.ball }).collect()
}
/// How far the ball stands out, and half its size. trackball() in trace.wgsl draws it.
pub const BALL: (f32, f32) = (0.55, 1.9);
/// Mouse movement in one tick that puts the stick all the way over, in radians.
const FULL: f32 = 0.03;
/// Somebody at a console: what they work there, where, and how.
type Hands = (Mode, usize, Input);
fn sticks(ship: &Ship, hull: &Volume, crew: &[Hands]) -> Vec<Stick> {
    let mut out = Vec::new();
    for (pod, p) in ship.pods.iter().enumerate() {
        let here = |h: &&Hands| h.0 == Mode::Console(p.spec.role) && h.1 == pod;
        let i = crew.iter().find(here).map_or(Input::default(), |h| h.2);
        for (k, plate) in p.mount.sticks.into_iter().enumerate() {
            let way = match k {
                0 => [i.axes.x, -i.axes.z, 0., i.axes.y],
                _ if i.look => [0., 0., -i.roll, 0.],
                _ => [i.turn[0] / FULL, -i.turn[1] / FULL, -i.roll, 0.],
            };
            if let Some(plate) = plate.filter(|q| q.held(hull)) {
                out.push(Stick {
                    pod,
                    plate,
                    turns: k == 1,
                    way: way.map(|v| v.clamp(-1., 1.)),
                });
            }
        }
    }
    out
}
impl Sim {
    /// The controllers at every desk, moved by whoever works there.
    pub fn sticks(&self) -> Vec<Stick> {
        let mate = self.mate.as_ref().filter(|m| m.slot == self.slot);
        let mut crew = vec![(self.mode, self.station, self.input)];
        crew.extend(mate.map(|m| (m.mode, m.station, m.input)));
        // Not everybody took their seat by walking up to it.
        for (mode, at, _) in &mut crew {
            let fits = |p: &crate::ship::Pod| *mode == Mode::Console(p.spec.role);
            if !self.ship.pods.get(*at).is_some_and(fits) {
                *at = self.ship.pods.iter().position(fits).unwrap_or(usize::MAX);
            }
        }
        sticks(&self.ship, &self.hull, &crew)
    }
    pub fn balls(&self) -> Vec<Ball> {
        balls(&self.ship, &self.hull, &self.nav)
    }
    pub fn far_balls(&self, o: &crate::encounter::Vessel) -> Vec<Ball> {
        balls(&o.ship, &o.hull, &o.nav)
    }
    /// Those of another ship, in its own cells.
    pub fn far_sticks(&self, o: &crate::encounter::Vessel) -> Vec<Stick> {
        sticks(&o.ship, &o.hull, &[])
    }
    pub fn switches(&self) -> Vec<Switch> {
        let f = &self.flight;
        let helm = [self.lock.is_some(), self.follow, f.damp, f.free, self.autopilot, self.path];
        all(&self.ship, &self.hull, self.cabin.as_ref(), helm, &self.nav)
    }
    /// Those of another ship, in its own cells.
    pub fn far_switches(&self, o: &crate::encounter::Vessel) -> Vec<Switch> {
        let f = &o.flight;
        let helm = [o.lock.is_some(), o.follow, f.damp, f.free, o.autopilot, o.path];
        all(&o.ship, &o.hull, o.cabin.as_ref(), helm, &o.nav)
    }
    /// The one under the crosshair, within reach.
    pub fn aimed_handle(&self) -> Option<Switch> {
        if self.mode != Mode::Suit && !self.looking() && !self.glancing() {
            return None;
        }
        let (d, eye) = (self.aim(), self.viewpoint());
        let wall = self.hull.pick(eye, d);
        let far = wall.map_or(REACH, |h| eye.distance(h).min(REACH)) + 0.1;
        let near = self.switches().into_iter();
        let near = near.filter_map(|w| Some((w.meet(eye, d).filter(|t| *t < far)?, w)));
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
    }
    /// The desk whose hand controller somebody on foot looks at, which is a way to take a
    /// seat there.
    pub fn aimed_stick(&self) -> Option<usize> {
        if self.mode != Mode::Suit || self.on_station_deck() {
            return None;
        }
        let d = self.basis()[0];
        let wall = self.hull.pick(self.pos, d).map_or(REACH, |h| self.pos.distance(h));
        let near = self.sticks().into_iter().find(|w| {
            let to = w.plate.at + w.plate.out() * 3. - self.pos;
            let along = to.dot(d);
            along > 0. && along < REACH.min(wall + 4.) && to.distance(d * along) < 4.
        });
        near.map(|w| w.pod)
    }
    /// Throw a switch the other way.
    pub(crate) fn throw(&mut self, w: Switch) {
        if w.work == Work::Airlock {
            return self.touch_switch(w.pod);
        }
        if self.on_station_deck() {
            return self.notify("FOR STATION STAFF ONLY");
        }
        if self.clumsy() {
            return;
        }
        if let Work::Helm(knob) = w.work {
            return self.turn_knob(knob);
        }
        if let Work::Sensor(button) = w.work {
            return self.press_button(button);
        }
        match w.work {
            // On a board of their own they do without the screen.
            Work::Circuit(_) if !w.board && !self.ship.pods[w.pod].terminal => {
                return self.notify("PANEL DESTROYED");
            }
            Work::Circuit(row) => self.ship.switch(row),
            Work::Spare => {}
            _ if self.ship.tripped => self.ship.reset(),
            _ => self.ship.tripped = true,
        }
        self.ship.solve(0.);
    }
    /// The same as its key at the helm, whether or not somebody sits there.
    fn turn_knob(&mut self, knob: Knob) {
        match knob {
            Knob::Lock if self.lock.is_some() => self.set_lock(None),
            // Whatever is nearest, without a picture to pick from.
            Knob::Lock => match self.sighted().filter(|_| self.on_screens() && self.sensing()) {
                Some(b) => self.set_lock(Some(b.target)),
                None => self.cycle(1),
            },
            Knob::Face => self.toggle_follow(),
            Knob::Damp => self.toggle_damping(),
            Knob::Spin => self.toggle_spin(),
            Knob::Path => self.toggle_path(),
            Knob::Stop => {
                self.autopilot = !self.autopilot;
                self.notify(match self.autopilot {
                    true => "FULL STOP   /   ANY MOVE KEY LETS GO",
                    false => "FULL STOP   /   OFF",
                });
            }
        }
    }
    /// At the helm with eyes and hands off the stick, for the switches and screens.
    pub fn looking(&self) -> bool {
        self.mode == Mode::Console(Role::Bridge) && self.input.look && self.on_screens()
    }
    /// At the sensor station with eyes off the glass, for the keypad and the room.
    pub fn glancing(&self) -> bool {
        self.mode == Mode::Console(Role::Nav) && self.input.look
    }
    /// The small screen at the helm in the middle of the view.
    pub fn aimed_picture(&self) -> Option<usize> {
        let all = self.monitors().filter(|_| self.looking())?;
        let d = self.basis()[0];
        let cameras = self.feeds(crate::camera::Desk::Helm).len();
        (0..cameras.min(crate::camera::MOST)).find(|k| {
            let m = &all[k + 1];
            let t = (m.corner - self.pos).dot(m.across.cross(m.down)) / d.dot(m.across.cross(m.down));
            let r = self.pos + d * t - m.corner;
            let (u, v) = (r.dot(m.across), r.dot(m.down));
            t > 0. && u >= 0. && u < m.size.x && v >= 0. && v < m.size.y
        })
    }
    /// The contact on the large screen that the pilot looks at.
    pub fn aimed_contact(&self) -> Option<crate::track::Blip> {
        if !self.looking() || !self.sensing() {
            return None;
        }
        // Where that place on the glass is out there, from the camera.
        let m = self.monitors()?[0];
        let (_, turn, lens) = self.sight()?;
        let d = self.basis()[0];
        let n = m.across.cross(m.down);
        let r = self.pos + d * ((m.corner - self.pos).dot(n) / d.dot(n)) - m.corner;
        let half = m.size * 0.5;
        let p = Vec2::new(r.dot(m.across), r.dot(m.down)) - half;
        if p.x.abs() > half.x || p.y.abs() > half.y {
            return None;
        }
        let p = p / half.y * lens;
        self.along(turn * Vec3::new(p.x, -p.y, -1.))
    }
    /// A click at the helm while looking around.
    pub(crate) fn touch_helm(&mut self) {
        if let Some(w) = self.aimed_handle() {
            self.throw(w);
        } else if let Some(k) = self.aimed_picture() {
            self.watch(k);
        } else if let Some(b) = self.aimed_contact() {
            let new = (self.lock != Some(b.target)).then_some(b.target);
            self.set_lock(new);
        }
    }
}
