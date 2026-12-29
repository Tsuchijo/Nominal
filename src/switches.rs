//! Switches that people throw by hand: the main breaker, one for every circuit on
//! the breaker panel, and those of the airlocks. They are not made of hull cells,
//! so they can be small, stand at any angle and move. switches() in trace.wgsl
//! draws them.
use crate::{
    breach::Cabin,
    ship::{Panel, Role, Ship},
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
    fn held(&self, hull: &Volume) -> bool {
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
        let k = self.columns;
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
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lamp {
    Dark,
    Green,
    Amber,
    Red,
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
            _ => ["ON", "OFF"],
        }
    }
    /// How far along a line it is.
    fn meet(&self, o: Vec3, d: Vec3) -> Option<f32> {
        let p = &self.plate;
        let turn = |v: Vec3| Vec3::new(v.dot(p.right), v.dot(p.up), v.dot(p.out()));
        let (o, d) = (turn(o - p.at), turn(d));
        let inv = d.map(|v| 1. / if v.abs() < 1e-6 { 1e-6 } else { v });
        // Levers have an arm on either side, and stand out farther.
        let (arms, deep) = match self.work {
            Work::Circuit(_) if self.board => (0., DEEP + 0.4),
            Work::Circuit(_) => (0., DEEP),
            _ => (0.8, DEEP + 0.8),
        };
        let half = (self.half + Vec2::X * arms).extend(0.);
        let (a, b) = ((-half - o) * inv, (half + Vec3::Z * deep - o) * inv);
        let near = a.min(b).max_element();
        (near > 0. && near < a.max(b).min_element()).then_some(near)
    }
}
/// Every switch on a ship that still has a wall behind it.
pub(crate) fn all(ship: &Ship, hull: &Volume, cabin: Option<&Cabin>) -> Vec<Switch> {
    let mut out = Vec::new();
    let rows = ship.rows();
    let pitch = ship.pitch();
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
                    board: matches!(work, Work::Circuit(_)) && p.mount.board.is_some(),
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
            add(Work::Breaker, plate, BREAKER, on, lamp, "MAIN BREAKER");
        }
        let doors = [p.mount.switch].into_iter().chain(p.mount.buttons);
        for plate in doors.flatten() {
            // The same colors as the lamps on the doors: orange for air, green for none.
            let lock = cabin.filter(|c| c.phase(pod).is_some());
            let on = !lock.is_some_and(|c| c.fills(pod));
            let lamp = match lock.map(|c| c.airy(pod)) {
                Some(true) => Lamp::Amber,
                Some(false) => Lamp::Green,
                None => Lamp::Dark,
            };
            add(Work::Airlock, plate, AIRLOCK, on, lamp, p.spec.name);
        }
        let role = p.spec.role;
        let Some(panel) = p.mount.panel.filter(|q| matches!(q.material, 16 | 17)) else {
            continue;
        };
        let shown = rows.iter().enumerate();
        let shown = shown.filter(|(_, r)| role == Role::Distribution || r.drive);
        let count = shown.clone().count();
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
impl Sim {
    pub fn switches(&self) -> Vec<Switch> {
        all(&self.ship, &self.hull, self.cabin.as_ref())
    }
    /// Those of the other ship, in its own cells.
    pub fn far_switches(&self) -> Vec<Switch> {
        let far = self.other.as_ref();
        far.map_or(Vec::new(), |o| all(&o.ship, &o.hull, o.cabin.as_ref()))
    }
    /// The one under the crosshair, within reach.
    pub fn aimed_handle(&self) -> Option<Switch> {
        if self.mode != Mode::Suit {
            return None;
        }
        let d = self.basis()[0];
        let wall = self.hull.pick(self.pos, d);
        let far = wall.map_or(REACH, |h| self.pos.distance(h).min(REACH)) + 0.1;
        let near = self.switches().into_iter();
        let near = near.filter_map(|w| Some((w.meet(self.pos, d).filter(|t| *t < far)?, w)));
        near.min_by(|a, b| a.0.total_cmp(&b.0)).map(|n| n.1)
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
        match w.work {
            Work::Circuit(_) if !self.ship.pods[w.pod].terminal => {
                return self.notify("PANEL DESTROYED");
            }
            Work::Circuit(row) => self.ship.switch(row),
            _ if self.ship.tripped => self.ship.reset(),
            _ => self.ship.tripped = true,
        }
        self.ship.solve(0.);
    }
}
