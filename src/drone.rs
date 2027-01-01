//! Drones: small craft that stand in the cradles of a drone bay and are flown from
//! a drone control room through a camera in the nose. One is a loose piece like any
//! other, so it gets cut, shot and knocked about cell by cell, and each part of it
//! stops working once too much of that is gone. It uses the same tools as people do,
//! two at a time, and has a manipulator between them.
use crate::{
    arms::Arms,
    camera::{Desk, Feed},
    flight::Input,
    fracture::Body,
    haul::{pull, Grab, Load},
    modules::{catalog, System},
    pack::Pack,
    ship::{Device, Role},
    sim::{Burn, Mode, Sim, Tool, DT},
    weld::Weld,
};
use glam::{IVec3, Quat, Vec3};
/// Width, height and length in cells. The nose is at z = 0. It has to fit through a
/// cargo door, which is 39 cells across.
pub const SIZE: IVec3 = IVec3::new(31, 15, 39);
/// The camera, just in front of the nose.
const EYE: Vec3 = Vec3::new(15.5, 9.5, 6.5);
/// Corners of what it is made of, both included.
type Part = ([i32; 3], [i32; 3]);
const HULL: Part = ([9, 3, 9], [21, 11, 34]);
const BRAIN: Part = ([12, 5, 18], [18, 9, 24]);
const BATTERY: Part = ([11, 4, 27], [19, 10, 33]);
const LENS: Part = ([13, 7, 7], [17, 11, 8]);
const PODS: [Part; 4] = [
    ([0, 4, 10], [6, 10, 17]),
    ([24, 4, 10], [30, 10, 17]),
    ([0, 4, 29], [6, 10, 36]),
    ([24, 4, 29], [30, 10, 36]),
];
/// Where tools go, to either side of the camera.
const MOUNTS: [Part; 2] = [([5, 3, 0], [9, 7, 8]), ([21, 3, 0], [25, 7, 8])];
const HAND: Part = ([13, 0, 1], [17, 2, 14]);
/// Part of the cells of something that has to be there for it to work.
const WORKS: f32 = 0.6;
/// Seconds that a full battery lasts at rest, and that it takes to charge.
pub const BATTERY_LIFE: f32 = 900.;
const CHARGING: f32 = 60.;
/// Farthest it can be from the ship, in metres.
pub const RANGE: f32 = 2000.;
/// Metres per second near a ship and far from any, how hard the thrusters push in
/// m/s2, and how fast it turns in radians per second.
const SPEED: (f32, f32) = (4., 30.);
const PUSH: f32 = 6.;
/// The most that its thrusters push with a load, and its manipulator pulls, in kN,
/// and twists, in kNm. Between a person and the robot arm.
pub(crate) const HAUL: f32 = 40.;
/// How much farther its laser cutter reaches than one in the hand, and how much
/// deeper that burns.
pub(crate) const FOCUS: f32 = 2.;
const TURN: f32 = 12.;
const TWIST: f32 = 250.;
/// From this near a ship it moves along with that as it turns, in metres.
const WITH: f32 = 35.;
/// How near the cradle has to be to dock, in metres, for a pilot and for a drone
/// that somebody pushes in by hand. Then how long it may take.
const CATCH: (f32, f32) = (3., 1.);
const DOCKING: f32 = 10.;
/// Reach of somebody working on one.
const REACH: f32 = 52.;
/// Seconds between passes of the welder, and cells of hull and copper in each.
const PASS: f32 = 0.1;
const CELLS: (usize, usize) = (12, 6);
/// How far around the aim it works, in cells.
const WORK: i32 = 7;
/// Seconds to get a bay ready before giving up.
const PATIENCE: f32 = 60.;
/// Mass of a person, which is what tools are made to push against. Tonnes.
const PERSON: f32 = 0.1;
/// What is in a mount.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fit {
    Tool(Tool),
    Charge,
}
/// What the operator has selected.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hold {
    Mount(usize),
    Hand,
}
/// Whatever a person would keep on them for the same tools.
#[derive(Clone)]
pub struct Kit {
    pub arms: Arms,
    pub weld: Weld,
    pub back: Option<Pack>,
    pub foam: u32,
    pub grab: Option<Grab>,
    sawing: f32,
    bite: Option<crate::drill::Bite>,
    beam: f32,
    burn: Option<Burn>,
}
/// Which parts still work.
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub brain: bool,
    pub eye: bool,
    pub battery: bool,
    /// Share of the thrust that is left.
    pub thrust: f32,
    pub mounts: [bool; 2],
    pub hand: bool,
    /// Share of its cells that are left.
    pub whole: f32,
}
#[derive(Clone)]
pub struct Drone {
    /// The loose piece that it is.
    pub id: u32,
    /// Its cradle, counted over the whole ship.
    pub home: usize,
    pub mounts: [Option<Fit>; 2],
    pub hold: Hold,
    /// Seconds of battery left.
    pub charge: f32,
    pub kit: Kit,
    pub state: State,
    /// Cells it had when that was worked out.
    seen: usize,
    /// Where it points among the stars.
    aim: Quat,
    /// Seconds left to reach the cradle.
    docking: Option<f32>,
    /// Goes through the walls of its ship for now.
    pub(crate) slips: bool,
}
/// A bay being opened to space, or closed and filled again.
#[derive(Clone, Copy, Debug)]
pub struct Order {
    pub pod: usize,
    pub open: bool,
    left: f32,
}
/// All the drones of a ship.
#[derive(Clone, Default)]
pub struct Fleet {
    pub all: Vec<Drone>,
    pub orders: Vec<Order>,
    /// Whether each cradle has had its drone since the ship last left port.
    pub fitted: bool,
    /// Until the next pass of somebody's welder.
    wait: f32,
}
fn within(p: IVec3, (a, b): Part) -> bool {
    p.cmpge(a.into()).all() && p.cmple(b.into()).all()
}
fn cells((a, b): Part) -> impl Iterator<Item = IVec3> {
    let (a, b) = (IVec3::from(a), IVec3::from(b));
    (a.z..=b.z).flat_map(move |z| {
        (a.y..=b.y).flat_map(move |y| (a.x..=b.x).map(move |x| IVec3::new(x, y, z)))
    })
}
/// What a cell is made of when nothing is missing.
fn plan(mounts: &[Option<Fit>; 2], p: IVec3) -> u8 {
    for (k, part) in MOUNTS.into_iter().enumerate() {
        if within(p, part) {
            return mounts[k].map_or(0, |f| fitted(f, p - IVec3::from(part.0)));
        }
    }
    if within(p, BRAIN) {
        return 9;
    }
    if within(p, BATTERY) {
        return 5;
    }
    if within(p, LENS) {
        let edge = p.x == 13 || p.x == 17 || p.y == 7 || p.y == 11;
        return if edge { 4 } else { 8 };
    }
    if within(p, HULL) {
        // Rounded off along its length, with a stripe on top.
        let corner = (p.x == 9 || p.x == 21) && (p.y == 3 || p.y == 11);
        return match p.y {
            _ if corner => 0,
            11 if (14..=16).contains(&p.x) && p.z > 14 => 11,
            _ if p.z % 9 == 0 => 3,
            _ => 1,
        };
    }
    for (a, b) in PODS {
        if within(p, (a, b)) {
            let d = p - IVec3::from(a);
            let r = (d.x - 3).pow(2) + (d.y - 3).pow(2);
            let end = d.z == 0 || d.z == 7;
            return match r {
                0..=4 if end => 8,
                0..=11 if end => 5,
                0..=11 => 3,
                _ => 0,
            };
        }
    }
    // Struts out to the thrusters.
    let long = (12..=15).contains(&p.z) || (31..=34).contains(&p.z);
    if long && (6..=8).contains(&p.y) && (7..=23).contains(&p.x) {
        return 4;
    }
    if within(p, HAND) {
        // An arm along the belly and two fingers.
        let finger = p.z <= 5 && (p.x == 13 || p.x == 17);
        let palm = (6..=7).contains(&p.z);
        let arm = p.z > 7 && (14..=16).contains(&p.x);
        return match () {
            _ if finger && p.z <= 2 => 5,
            _ if finger || palm => 4,
            _ if arm => 3,
            _ => 0,
        };
    }
    0
}
/// A tool as it looks in its mount, from the lowest corner of that.
fn fitted(f: Fit, p: IVec3) -> u8 {
    let r = (p.x - 2).abs().max((p.y - 2).abs());
    // The bracket that holds it.
    if p.z >= 6 {
        return 4;
    }
    let (body, tip, long, wide) = match f {
        Fit::Tool(Tool::Laser) => (3, 5, 0, 1),
        Fit::Tool(Tool::Foam) => (11, 4, 1, 2),
        Fit::Tool(Tool::Saw) => (4, 3, 0, 1),
        Fit::Tool(Tool::Drill) => (5, 4, 0, 1),
        Fit::Tool(Tool::Weld) => (1, 13, 0, 1),
        Fit::Tool(Tool::Pistol) => (4, 8, 2, 1),
        Fit::Tool(Tool::Shotgun) => (4, 8, 0, 1),
        Fit::Tool(Tool::Extinguisher) => (5, 8, 1, 2),
        Fit::Tool(Tool::Hands) => return 0,
        Fit::Charge => (5, 4, 3, 2),
    };
    match r {
        _ if p.z < long || r > wide => 0,
        _ if p.z == long => tip,
        _ => body,
    }
}
fn blueprint(mounts: &[Option<Fit>; 2]) -> impl Iterator<Item = (IVec3, u8)> + '_ {
    let all = cells(([0; 3], (SIZE - 1).into()));
    all.map(|p| (p, plan(mounts, p))).filter(|c| c.1 != 0)
}
impl Fit {
    pub fn name(self) -> &'static str {
        let of = |tool| {
            let mut all = catalog().items.iter();
            all.find(|i| i.tool == Some(tool))
                .map_or("TOOL", |i| i.name.as_str())
        };
        match self {
            Fit::Tool(t) => of(t),
            Fit::Charge => "BREACHING CHARGE",
        }
    }
}
impl Default for Kit {
    fn default() -> Self {
        Self {
            arms: Default::default(),
            weld: Default::default(),
            back: None,
            foam: 0,
            grab: None,
            sawing: 0.,
            bite: None,
            beam: 0.,
            burn: None,
        }
    }
}
impl Drone {
    fn new(id: u32, home: usize) -> Self {
        Self {
            id,
            home,
            mounts: [None; 2],
            hold: Hold::Hand,
            charge: BATTERY_LIFE,
            kit: Kit::default(),
            state: State {
                brain: true,
                eye: true,
                battery: true,
                thrust: 1.,
                mounts: [true; 2],
                hand: true,
                whole: 1.,
            },
            seen: 0,
            aim: Quat::IDENTITY,
            docking: None,
            slips: false,
        }
    }
    pub fn percent(&self) -> u32 {
        (self.charge / BATTERY_LIFE * 100.).ceil() as u32
    }
    pub fn has(&self, t: Tool) -> bool {
        self.mounts.contains(&Some(Fit::Tool(t)))
    }
    /// What is selected, if it works.
    pub fn ready(&self) -> Option<Fit> {
        match self.hold {
            Hold::Mount(k) => self.mounts[k].filter(|_| self.state.mounts[k]),
            Hold::Hand => None,
        }
    }
    pub fn hold_name(&self) -> &'static str {
        match self.hold {
            Hold::Mount(k) => self.mounts[k].map_or("EMPTY MOUNT", Fit::name),
            Hold::Hand => "MANIPULATOR",
        }
    }
    /// It has a welder and nothing to feed that with.
    fn wants_plate(&self) -> bool {
        self.has(Tool::Weld) && self.kit.back.is_none()
    }
    pub(crate) fn digest(&self) -> [f32; 6] {
        let fit = |f: Option<Fit>| match f {
            None => 0.,
            Some(Fit::Charge) => 1.,
            Some(Fit::Tool(t)) => 2. + t as u8 as f32,
        };
        let hold = match self.hold {
            Hold::Hand => 2.,
            Hold::Mount(k) => k as f32,
        };
        let left = self.docking.unwrap_or(-1.);
        let [a, b] = self.mounts.map(fit);
        [self.charge, a, b, hold, left, self.home as f32]
    }
    /// How much is left for what is selected, in a few words.
    pub fn supply(&self) -> String {
        let Some(Fit::Tool(t)) = self.ready() else {
            return String::new();
        };
        match t {
            Tool::Foam => format!("{} %", (self.kit.foam * 100).div_ceil(crate::foam::FULL)),
            Tool::Weld => match self.kit.back {
                Some(p) => format!("PLATE {} %", p.percent().unwrap_or(0)),
                None => "NO HULL PLATE".into(),
            },
            Tool::Pistol | Tool::Shotgun => {
                let r = self.kit.arms.rounds(t);
                format!("{} / {}", r.clip, r.spare)
            }
            Tool::Extinguisher => {
                format!("{:.0} %", self.kit.arms.bottle / crate::tune::SPRAY_TIME.get() * 100.)
            }
            _ => String::new(),
        }
    }
    pub fn docking(&self) -> bool {
        self.docking.is_some()
    }
    /// Whether it can do anything at all.
    pub fn alive(&self) -> bool {
        self.state.brain && self.state.battery && self.charge > 0.
    }
}
impl Sim {
    /// Every cradle aboard: its room, and the middle of a drone in it and how that
    /// is turned, in cells.
    pub fn cradles(&self) -> Vec<(usize, Vec3, Quat)> {
        let pods = self.ship.pods.iter().enumerate();
        pods.filter_map(|(i, p)| p.mount.cradle.map(|(at, turn)| (i, at, turn)))
            .collect()
    }
    /// Put a new drone in every cradle without one, and make the others whole.
    pub(crate) fn fit_drones(&mut self) {
        self.count_drones();
        for (home, (_, at, turn)) in self.cradles().into_iter().enumerate() {
            if let Some(k) = self.fleet.all.iter().position(|d| d.home == home) {
                let d = &mut self.fleet.all[k];
                d.charge = BATTERY_LIFE;
                let whole: Vec<_> = blueprint(&d.mounts).collect();
                self.debris.mend(d.id, SIZE, &whole);
                continue;
            }
            let f = &self.flight;
            let pose = (
                f.pos + f.attitude * ((at - f.pivot) * 0.05),
                (f.attitude * turn).normalize(),
            );
            let all: Vec<_> = blueprint(&[None; 2]).collect();
            let rest = (self.slot, at, turn);
            if let Some(id) = self.debris.build(&all, SIZE, pose, rest) {
                self.fleet.all.push(Drone::new(id, home));
            }
        }
        self.fleet.all.sort_by_key(|d| d.home);
    }
    /// Forget those that are gone.
    fn count_drones(&mut self) {
        let n = self.fleet.all.len();
        let debris = &self.debris;
        self.fleet.all.retain(|d| debris.find(d.id).is_some());
        if self.fleet.all.len() < n && self.mine {
            self.announce("DRONE LOST");
        }
    }
    pub fn drone_body(&self, k: usize) -> Option<&Body> {
        let i = self.debris.find(self.fleet.all.get(k)?.id)?;
        Some(&self.debris.bodies[i])
    }
    /// Standing in its cradle.
    pub fn docked(&self, k: usize) -> bool {
        self.drone_body(k).is_some_and(|b| b.rest.is_some())
    }
    /// Metres from the ship.
    pub fn drone_range(&self, k: usize) -> f32 {
        let far = |b: &Body| b.pos.distance(self.flight.pos);
        self.drone_body(k).map_or(0., far)
    }
    /// Whether it hears from the control room.
    pub fn drone_linked(&self, k: usize) -> bool {
        let lit =
            |i: usize| self.ship.pods[i].system == System::DroneStation && self.ship.picture(i);
        let d = &self.fleet.all[k];
        d.alive() && self.drone_range(k) < RANGE && (0..self.ship.pods.len()).any(lit)
    }
    /// Where its camera is and which way that looks.
    pub(crate) fn drone_view(&self, k: usize) -> Option<(Vec3, Quat)> {
        let d = self.fleet.all.get(k)?;
        let b = self.drone_body(k)?;
        let (center, turn) = b.relative(&self.flight);
        let lit = self.drone_linked(k) && d.state.eye;
        lit.then(|| (center + turn * (EYE - b.middle()), turn))
    }
    /// The drone on the large screen of whoever is in front, whether or not it
    /// answers.
    pub fn my_drone(&self) -> Option<usize> {
        if self.mode != Mode::Console(Role::Drone) {
            return None;
        }
        match self.feeds(Desk::Drones).get(self.camera)? {
            Feed::Drone(k) => Some(*k),
            _ => None,
        }
    }
    /// The same, while it does.
    pub fn flying(&self) -> Option<usize> {
        self.my_drone().filter(|k| self.drone_linked(*k))
    }
    /// Whether the other crew member is flying one.
    pub(crate) fn flown(&self, k: usize) -> bool {
        let mate = self.mate.as_ref().filter(|m| m.slot == self.slot);
        mate.is_some_and(|m| m.mode == Mode::Console(Role::Drone) && m.camera == k)
    }
    /// Let whoever is in front see and work from where a drone is.
    fn with_drone<R>(&mut self, k: usize, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        let b = self.drone_body(k)?;
        let id = b.id;
        let (center, turn) = b.relative(&self.flight);
        let eye = center + turn * (EYE - b.middle());
        let drift = self.drift(b.point(EYE));
        let own = self.flight.attitude.inverse() * (b.drift(b.point(EYE)) - drift) * 20.;
        let kept = (self.pos, self.velocity, self.head, self.mode, self.tool);
        let (belt, carry, input) = (self.belt, self.carry.take(), self.input);
        let crew = std::mem::take(&mut self.crew);
        (self.pos, self.velocity, self.head) = (eye, own, turn);
        self.mode = Mode::Suit;
        self.remote = true;
        let d = &self.fleet.all[k];
        self.belt = d.mounts.map(|m| match m {
            Some(Fit::Tool(t)) => Some(t),
            _ => None,
        });
        self.tool = match d.ready() {
            Some(Fit::Tool(t)) => t,
            _ => Tool::Hands,
        };
        self.trade_kit(k);
        let out = f(self);
        self.trade_kit(k);
        self.remote = false;
        let kick = self.flight.attitude * (self.velocity - own) * 0.05;
        (self.pos, self.velocity, self.head, self.mode, self.tool) = kept;
        (self.belt, self.carry, self.input, self.crew) = (belt, carry, input, crew);
        if let Some(i) = self.debris.find(id) {
            let b = &mut self.debris.bodies[i];
            b.velocity += kick * PERSON / b.mass().max(PERSON);
        }
        Some(out)
    }
    fn trade_kit(&mut self, k: usize) {
        use std::mem::swap;
        let kit = &mut self.fleet.all[k].kit;
        swap(&mut self.arms, &mut kit.arms);
        swap(&mut self.weld, &mut kit.weld);
        swap(&mut self.back, &mut kit.back);
        swap(&mut self.foam.left, &mut kit.foam);
        swap(&mut self.grab, &mut kit.grab);
        swap(&mut self.sawing, &mut kit.sawing);
        swap(&mut self.bite, &mut kit.bite);
        swap(&mut self.beam, &mut kit.beam);
        swap(&mut self.burn, &mut kit.burn);
    }
    /// See something from where the drone in use is, such as what its tool is aimed
    /// at.
    pub fn from_drone<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        let k = self.flying()?;
        self.with_drone(k, f)
    }
    /// What the manipulator would take or holds.
    pub fn drone_grasp(&self) -> Option<(bool, String)> {
        let k = self.flying()?;
        let d = &self.fleet.all[k];
        let held = d.kit.grab.and_then(|g| self.debris.find(g.id));
        if let Some(i) = held {
            return Some((true, self.describe(&self.debris.bodies[i])));
        }
        let (eye, turn) = self.drone_view(k)?;
        let hit = self.reach(eye, turn * Vec3::NEG_Z, REACH)?;
        if let Some(n) = self.parted(&hit) {
            return Some((false, self.part_tag(n)));
        }
        let i = self.debris.find(hit.body?)?;
        Some((false, self.describe(&self.debris.bodies[i])))
    }
    /// Use the tools of the drone that whoever is in front flies.
    pub(crate) fn work_drone(&mut self) {
        let Some(k) = self.flying() else { return };
        let d = &mut self.fleet.all[k];
        let tool = matches!(d.ready(), Some(Fit::Tool(_)));
        let body = self.debris.find(d.id).map(|i| &self.debris.bodies[i]);
        let free = body.is_some_and(|b| b.rest.is_none());
        let on = self.input.trigger && tool && free;
        if on {
            d.charge = (d.charge - DT).max(0.);
        }
        self.run_tools(k, on);
    }
    /// What the others were in the middle of finishes by itself.
    pub(crate) fn idle_drones(&mut self) {
        for k in 0..self.fleet.all.len() {
            let own = self.flying() == Some(k) || self.flown(k);
            let kit = &self.fleet.all[k].kit;
            if !own && (!kit.weld.chips.is_empty() || kit.weld.arc.is_some()) {
                self.run_tools(k, false);
            }
        }
    }
    fn run_tools(&mut self, k: usize, trigger: bool) {
        self.with_drone(k, |s| {
            s.beam = (s.beam - DT).max(0.);
            s.input = Input {
                trigger,
                ..Default::default()
            };
            let i = s.weld_drone(s.input);
            s.step_weld(i);
            s.step_torch(s.input);
            s.step_saw(s.input);
            s.step_drill(s.input);
            s.step_arms(s.input);
            s.spray(s.input);
        });
    }
    /// Click: grab with the manipulator, or set a charge.
    pub(crate) fn click_drone(&mut self) {
        let Some(k) = self.flying() else {
            return self.notify("NO SIGNAL FROM A DRONE");
        };
        if self.docked(k) {
            return self.notify("IN ITS CRADLE   /   G LETS IT GO");
        }
        let d = &self.fleet.all[k];
        match (d.hold, d.ready()) {
            (Hold::Hand, _) if !d.state.hand => self.notify("MANIPULATOR DESTROYED"),
            (Hold::Hand, _) => {
                let part = self.with_drone(k, |s| s.aimed_part().filter(|_| s.grab.is_none())).flatten();
                if part.is_some_and(|n| !self.free_part(n)) {
                    return;
                }
                if self.with_drone(k, |s| s.work_piece()) == Some(false) {
                    self.notify("NOTHING WITHIN 2.6 M TO GRAB");
                }
            }
            (Hold::Mount(m), None) => {
                let gone = d.mounts[m].is_some();
                self.notify(if gone {
                    "MOUNT DESTROYED"
                } else {
                    "NOTHING IN THAT MOUNT"
                });
            }
            (Hold::Mount(m), Some(Fit::Charge)) => {
                if self.with_drone(k, |s| s.plant()) == Some(true) {
                    self.refit_drone(k, m, None);
                    self.notify("CHARGE SET   /   BACK AWAY");
                } else {
                    self.notify("GET WITHIN 2.4 M OF A HULL TO SET IT");
                }
            }
            // The rest runs for as long as the trigger is held.
            _ => {}
        }
    }
    /// Next tool of the drone in use.
    pub(crate) fn next_hold(&mut self) {
        let Some(k) = self.my_drone() else { return };
        let d = &mut self.fleet.all[k];
        d.hold = match d.hold {
            Hold::Hand => Hold::Mount(0),
            Hold::Mount(0) => Hold::Mount(1),
            Hold::Mount(_) => Hold::Hand,
        };
        let text = d.hold_name();
        self.notify(text);
    }
    /// Let go of the cradle, or head for it.
    pub(crate) fn dock(&mut self) {
        let Some(k) = self.flying() else {
            return self.notify("NO SIGNAL FROM A DRONE");
        };
        let id = self.fleet.all[k].id;
        let Some(i) = self.debris.find(id) else {
            return;
        };
        if self.debris.bodies[i].rest.take().is_some() {
            self.fleet.all[k].aim = self.debris.bodies[i].rotation;
            return self.notify("DRONE FREE   /   MIND THE WALLS");
        }
        if self.fleet.all[k].docking.take().is_some() {
            self.fleet.all[k].aim = self.debris.bodies[i].rotation;
            return self.notify("DOCKING CALLED OFF");
        }
        match self.free_cradle(k, CATCH.0) {
            Some(home) => {
                self.fleet.all[k].home = home;
                self.fleet.all[k].docking = Some(DOCKING);
                self.drop_load(k);
                self.notify("DOCKING");
            }
            None => self.notify("GET WITHIN 3 M OF A FREE CRADLE TO DOCK"),
        }
    }
    fn drop_load(&mut self, k: usize) {
        self.fleet.all[k].kit.grab = None;
    }
    /// Middle of a whole drone, wherever that is on what is left of this one, in
    /// cells of the ship.
    fn drone_middle(&self, k: usize) -> Option<Vec3> {
        let b = self.drone_body(k)?;
        let (center, turn) = b.relative(&self.flight);
        Some(center + turn * (SIZE.as_vec3() * 0.5 - b.middle()))
    }
    /// The nearest cradle that nobody else has, within some metres.
    fn free_cradle(&self, k: usize, most: f32) -> Option<usize> {
        let at = self.drone_middle(k)?;
        let taken = |home: usize| {
            let mut all = self.fleet.all.iter().enumerate();
            all.any(|(n, d)| n != k && d.home == home && (self.docked(n) || d.docking.is_some()))
        };
        let all = self.cradles().into_iter().enumerate();
        let near = all
            .map(|(home, c)| (home, c.1.distance(at) * 0.05))
            .filter(|(home, far)| *far < most && !taken(*home));
        near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|c| c.0)
    }
    /// Which parts of a drone still work.
    fn check_drone(&mut self, k: usize) {
        let Some(b) = self.drone_body(k) else { return };
        let d = &self.fleet.all[k];
        if d.seen == b.cells {
            return;
        }
        let share = |part: Part| {
            let (mut all, mut left) = (0, 0);
            for p in cells(part).filter(|p| plan(&d.mounts, *p) != 0) {
                all += 1;
                left += (self.debris.cell(b, p) != 0) as i32;
            }
            left as f32 / all.max(1) as f32
        };
        let works = |part| share(part) >= WORKS;
        let pods = PODS.map(|p| if works(p) { 0.25 } else { 0. });
        let state = State {
            brain: works(BRAIN),
            eye: works(LENS),
            battery: works(BATTERY),
            thrust: pods.iter().sum(),
            mounts: [0, 1].map(|m| d.mounts[m].is_none() || works(MOUNTS[m])),
            hand: works(HAND),
            whole: b.cells as f32 / blueprint(&d.mounts).count() as f32,
        };
        let seen = b.cells;
        let was = d.state;
        let name = format!("DRONE {}", k + 1);
        let d = &mut self.fleet.all[k];
        (d.state, d.seen) = (state, seen);
        if !state.hand {
            d.kit.grab = None;
        }
        let lost = [
            (was.brain && !state.brain, "HAS GONE DEAD"),
            (was.battery && !state.battery, "LOST ITS BATTERY"),
            (was.eye && !state.eye, "LOST ITS CAMERA"),
            (state.thrust < was.thrust, "LOST A THRUSTER"),
            (was.hand && !state.hand, "LOST ITS MANIPULATOR"),
            (was.mounts[0] && !state.mounts[0], "LOST ITS LEFT TOOL"),
            (was.mounts[1] && !state.mounts[1], "LOST ITS RIGHT TOOL"),
        ];
        if let Some((_, what)) = lost.iter().find(|l| l.0) {
            if self.mine {
                self.announce(format!("{name} {what}"));
            }
        }
    }
    /// One tick of every drone of this ship: batteries, thrusters and cradles.
    pub(crate) fn step_drones(&mut self) {
        if !self.fleet.fitted && !self.derelict {
            self.fit_drones();
            self.fleet.fitted = true;
        }
        self.step_bays();
        if self.fleet.all.is_empty() {
            return;
        }
        self.fleet.wait = (self.fleet.wait - DT).max(0.);
        self.count_drones();
        let mut sticks = Vec::new();
        self.all_aboard(|s| {
            if let Some(k) = s.flying() {
                sticks.push((k, s.input));
            }
        });
        let cradles = self.cradles();
        for k in 0..self.fleet.all.len() {
            self.check_drone(k);
            let stick = sticks.iter().find(|s| s.0 == k).map(|s| s.1);
            let Some(b) = self.drone_body(k) else {
                continue;
            };
            if let Some((slot, ..)) = b.rest {
                let home = cradles.get(self.fleet.all[k].home).map(|c| c.0);
                let id = home.map(|p| self.ship.pods[p].spec.id);
                let on = id.is_some_and(|p| self.ship.live_at(Device::Drones, p));
                let d = &mut self.fleet.all[k];
                d.docking = None;
                if on && slot == self.slot && d.state.battery {
                    d.charge = (d.charge + DT * BATTERY_LIFE / CHARGING).min(BATTERY_LIFE);
                }
                continue;
            }
            // One that nobody flies settles into a cradle if it is put there.
            if stick.is_none() && self.fleet.all[k].docking.is_none() && !self.held(k) {
                if let Some(home) = self.free_cradle(k, CATCH.1) {
                    let d = &mut self.fleet.all[k];
                    (d.home, d.docking) = (home, Some(DOCKING));
                }
            }
            self.slip_in(k, &cradles);
            if self.fleet.all[k].docking.is_some() {
                self.pull_in(k, cradles.get(self.fleet.all[k].home).copied());
            } else if self.drone_linked(k) {
                self.steer_drone(k, stick.unwrap_or_default());
            } else {
                // Nothing keeps its heading for it.
                let turn = self.drone_body(k).map(|b| b.rotation);
                self.fleet.all[k].aim = turn.unwrap_or_default();
            }
            let d = &mut self.fleet.all[k];
            d.charge = (d.charge - DT).max(0.);
        }
        // Whatever they hold comes along.
        for k in 0..self.fleet.all.len() {
            if self.fleet.all[k].kit.grab.is_some() {
                self.with_drone(k, |s| {
                    s.tool = Tool::Hands;
                    s.step_grab()
                });
            }
        }
    }
    /// Whether somebody or something has hold of it.
    fn held(&self, k: usize) -> bool {
        let id = self.fleet.all[k].id;
        let arm = self.arm.as_ref().and_then(|a| a.hold);
        let mate = self.mate.as_ref().and_then(|m| m.grab);
        [self.grab, mate].iter().flatten().any(|g| g.id == id)
            || arm.is_some_and(|h| h.what == crate::arm::Held::Piece(id))
    }
    /// There is hardly room to turn around in a bay, so the walls let a drone through that
    /// its cradle draws in, and until it is clear of them if that is called off. Not one
    /// that is on the other side of a wall.
    fn slip_in(&mut self, k: usize, cradles: &[(usize, Vec3, Quat)]) {
        let d = &self.fleet.all[k];
        let slips = match d.docking {
            Some(_) => {
                let ends = self.drone_middle(k).zip(cradles.get(d.home).map(|c| c.1));
                let clear = |(a, b): (Vec3, Vec3)| {
                    self.hull.pick_within(a, (b - a).normalize_or(Vec3::Y), a.distance(b)).is_none()
                };
                d.slips || ends.is_some_and(clear)
            }
            None => d.slips && self.drone_body(k).is_some_and(|b| self.in_hull(b)),
        };
        self.fleet.all[k].slips = slips;
    }
    /// The free cradle nearest to the drone on the screen: the middle of a drone in it, how
    /// that is turned, metres to it, and whether it is near enough to dock.
    pub fn cradle_ahead(&self) -> Option<(Vec3, Quat, f32, bool)> {
        let k = self.flying().filter(|k| !self.docked(*k))?;
        let home = self.free_cradle(k, f32::MAX)?;
        let (_, at, turn) = self.cradles()[home];
        let far = self.drone_middle(k)?.distance(at) * 0.05;
        Some((at, turn, far, far < CATCH.0))
    }
    /// The cradle draws a drone in and clamps it.
    fn pull_in(&mut self, k: usize, cradle: Option<(usize, Vec3, Quat)>) {
        let d = &mut self.fleet.all[k];
        let left = d.docking.unwrap_or(0.) - DT;
        d.docking = Some(left).filter(|t| *t > 0. && cradle.is_some());
        let (Some((_, at, turn)), Some(_)) = (cradle, d.docking) else {
            d.docking = None;
            return self.announce("DOCKING FAILED   /   LINE UP AND TRY AGAIN");
        };
        let id = d.id;
        let Some(i) = self.debris.find(id) else {
            return;
        };
        let b = &self.debris.bodies[i];
        let place = at + turn * (b.middle() - SIZE.as_vec3() * 0.5);
        let f = &self.flight;
        let goal = (self.global(place), (f.attitude * turn).normalize());
        let near = b.pos.distance(goal.0) < 0.06 && b.rotation.angle_between(goal.1) < 0.06;
        let lead = (self.drift(goal.0), f.omega);
        let slot = self.slot;
        let b = &mut self.debris.bodies[i];
        if near {
            b.rest = Some((slot, place, turn));
            self.fleet.all[k].docking = None;
            return self.announce(format!("DRONE {} DOCKED", k + 1));
        }
        let (kick, twist) = pull(&Load::from(&*b), goal, lead, (20., 20.));
        b.push(kick, twist);
    }
    /// Velocity and spin of the nearer ship, as if a place were part of it if that is
    /// close by, and metres to its middle.
    fn neighbor(&self, at: Vec3) -> (Vec3, Vec3, f32) {
        let mine = std::iter::once(&self.flight);
        let all = mine.chain(self.others().map(|o| &o.flight));
        let far = |f: &crate::flight::Flight| f.pos.distance(at);
        let f = all.min_by(|a, b| far(a).total_cmp(&far(b))).unwrap();
        let d = far(f);
        let spin = if d < WITH { f.omega } else { Vec3::ZERO };
        (f.velocity + spin.cross(at - f.pos), spin, d)
    }
    /// Thrusters: go where the operator says, or else keep still beside the nearer
    /// ship.
    fn steer_drone(&mut self, k: usize, i: Input) {
        let Some(n) = self.debris.find(self.fleet.all[k].id) else {
            return;
        };
        let b = &self.debris.bodies[n];
        let (drift, spin, far) = self.neighbor(b.pos);
        let load = self.fleet.all[k]
            .kit
            .grab
            .and_then(|g| self.debris.find(g.id));
        let load = load.map_or(0., |i| self.debris.bodies[i].mass());
        let share = (HAUL / (b.mass() + load).max(0.05) / PUSH).min(1.);
        let d = &mut self.fleet.all[k];
        let thrust = d.state.thrust * share;
        // It goes around with the ship, and then turns as it is told.
        // As fast as somebody in a suit.
        let by = Vec3::new(-i.turn[1], -i.turn[0], i.roll * DT * 1.75);
        d.aim = Quat::from_scaled_axis(spin * DT) * d.aim * Quat::from_scaled_axis(by);
        d.aim = d.aim.normalize();
        let mut off = d.aim * b.rotation.inverse();
        if off.w < 0. {
            off = -off;
        }
        // Never so far ahead that it goes on turning for long.
        if off.w < 0.87 {
            d.aim = b.rotation.slerp(d.aim, 0.9).normalize();
        }
        let err = Vec3::new(off.x, off.y, off.z) * 2.;
        let turn = spin + (err * 20.).clamp_length_max(TURN * thrust);
        let top = ((far - 10.) * 0.3).clamp(SPEED.0, SPEED.1) * share.sqrt();
        let axes = if i.brake { Vec3::ZERO } else { i.axes };
        let goal = drift + b.rotation * axes.clamp_length_max(1.) * top;
        if axes != Vec3::ZERO {
            d.charge = (d.charge - DT * 0.5).max(0.);
        }
        let b = &mut self.debris.bodies[n];
        b.velocity += (goal - b.velocity).clamp_length_max(PUSH * thrust * DT);
        b.spin += (turn - b.spin).clamp_length_max(TWIST * thrust * DT);
    }
    /// The door to space of a bay, and those to the rest of the ship.
    pub fn bay_doors(&self, pod: usize) -> (Option<usize>, Vec<usize>) {
        let own = (0..self.hatches.len()).filter(|h| self.beside(*h).contains(&pod));
        let (outer, inner): (Vec<_>, Vec<_>) = own.partition(|h| self.hatches[*h].outer);
        (outer.first().copied(), inner)
    }
    /// Bay of the drone on the screen, or else the first there is.
    pub fn my_bay(&self) -> Option<usize> {
        let all = self.cradles();
        let home = self.my_drone().map(|k| self.fleet.all[k].home);
        all.get(home.unwrap_or(0)).map(|c| c.0)
    }
    pub fn bay_open(&self, pod: usize) -> bool {
        let door = self.bay_doors(pod).0;
        door.map(|h| &self.hatches[h]).is_some_and(|h| !h.sealed() && (!h.closing || h.dead))
    }
    /// Whether anybody without a suit is in a room.
    fn exposed(&self, pod: usize) -> bool {
        let bare = |pos: Vec3, crew: &crate::locker::Crew| {
            !crew.suited && self.ship.tile_pod(pos) == Some(pod)
        };
        let mate = self.mate.as_ref().filter(|m| m.slot == self.slot);
        bare(self.pos, &self.crew) || mate.is_some_and(|m| bare(m.pos, &m.crew))
    }
    /// Pump a bay out and open it, or shut it and let the air back in.
    pub(crate) fn work_bay(&mut self) {
        let Some(pod) = self.my_bay() else {
            return self.notify("THIS SHIP HAS NO DRONE BAY");
        };
        let now = self.fleet.orders.iter().find(|o| o.pod == pod);
        let open = !now.map_or(self.bay_open(pod), |o| o.open);
        if open && self.exposed(pod) {
            return self.notify("SOMEBODY IN THE BAY HAS NO SUIT ON");
        }
        self.fleet.orders.retain(|o| o.pod != pod);
        self.fleet.orders.push(Order {
            pod,
            open,
            left: PATIENCE,
        });
        self.notify(if open {
            "PUMPING OUT THE BAY   /   THE DOOR OPENS WHEN IT IS DONE"
        } else {
            "SHUTTING THE BAY   /   AIR COMES BACK IN AFTER THAT"
        });
    }
    fn step_bays(&mut self) {
        for mut o in std::mem::take(&mut self.fleet.orders) {
            o.left -= DT;
            match self.ready_bay(&o) {
                Ok(true) => {}
                Ok(false) if o.left > 0. => self.fleet.orders.push(o),
                Ok(false) => self.announce("THE DRONE BAY IS STUCK   /   CHECK ITS DOORS"),
                Err(why) => self.announce(why),
            }
        }
    }
    /// The next thing to do for a bay. True once it is ready.
    fn ready_bay(&mut self, o: &Order) -> Result<bool, &'static str> {
        let (outer, inner) = self.bay_doors(o.pod);
        let outer = outer.ok_or("THE DRONE BAY HAS NO DOOR")?;
        let (ajar, air) = match &self.cabin {
            Some(c) => (c.ajar(o.pod), c.air.pressure(o.pod)),
            None => ((false, false), 0.),
        };
        if !o.open {
            let mut all = self.debris.bodies.iter().filter(|b| b.rest.is_none());
            let h = self.hatches[outer].center.as_vec3() + 0.5;
            if all.any(|b| b.relative(&self.flight).0.distance(h) < b.radius() * 20.) {
                return Err("SOMETHING IS IN THE DOOR OF THE DRONE BAY");
            }
            self.hatches[outer].closing = true;
            if ajar.1 {
                return Ok(false);
            }
            self.pump(o.pod, false);
            return Ok(true);
        }
        if self.exposed(o.pod) {
            return Err("SOMEBODY IN THE BAY HAS NO SUIT ON");
        }
        for h in inner {
            self.hatches[h].closing = true;
        }
        if ajar.0 {
            return Ok(false);
        }
        if air > 0.002 && !ajar.1 {
            if !self.pump(o.pod, true) {
                return Err("AIR PUMP HAS NO POWER");
            }
            return Ok(false);
        }
        self.hatches[outer].closing = false;
        Ok(true)
    }
    /// Drone that somebody on foot is looking at, within reach, and which side of it.
    pub fn aimed_drone(&self) -> Option<(usize, usize)> {
        if self.mode != Mode::Suit || self.fleet.all.is_empty() {
            return None;
        }
        // An empty mount is as good to aim at as a full one.
        let (k, c, _) = self.drone_ahead(true)?;
        Some((k, (c.x * 2 >= SIZE.x) as usize))
    }
    /// The first cell of any drone along the view, whether it is still there or not,
    /// and how far that is. In front of any wall.
    fn drone_ahead(&self, mounts: bool) -> Option<(usize, IVec3, f32)> {
        let ahead = self.basis()[0];
        let wall = self.hull.pick_within(self.pos, ahead, REACH);
        let far = wall.map_or(REACH, |h| h.distance(self.pos));
        let mut best: Option<(usize, IVec3, f32)> = None;
        for (k, d) in self.fleet.all.iter().enumerate() {
            let Some(b) = self.drone_body(k) else {
                continue;
            };
            let (center, turn) = b.relative(&self.flight);
            let back = turn.inverse();
            let from = b.middle() + back * (self.pos - center);
            let way = back * ahead;
            if from.distance(SIZE.as_vec3() * 0.5) > REACH + 30. {
                continue;
            }
            let there = |c: IVec3| {
                plan(&d.mounts, c) != 0 || mounts && MOUNTS.iter().any(|m| within(c, *m))
            };
            let hit = (0..(far * 2.) as i32)
                .map(|n| {
                    (
                        n as f32 * 0.5,
                        (from + way * n as f32 * 0.5).floor().as_ivec3(),
                    )
                })
                // Its own eye is among its cells.
                .find(|(t, c)| *t > 1. && there(*c));
            if let Some((t, c)) = hit.filter(|h| best.is_none_or(|b| h.0 < b.2)) {
                best = Some((k, c, t));
            }
        }
        best
    }
    /// Cells missing from a drone near the one ahead, nearest first.
    fn drone_gaps(&self) -> Option<(usize, IVec3, Vec<(IVec3, u8)>)> {
        let (k, at, _) = self.drone_ahead(false)?;
        let (d, b) = (&self.fleet.all[k], self.drone_body(k)?);
        let near = ((at - WORK).to_array(), (at + WORK).to_array());
        let mut all: Vec<_> = cells(near)
            .filter(|c| (*c - at).length_squared() <= WORK * WORK)
            .map(|c| (c, plan(&d.mounts, c)))
            .filter(|(c, m)| *m != 0 && self.debris.cell(b, *c) == 0)
            .collect();
        all.sort_by_key(|(c, _)| ((*c - at).length_squared(), c.to_array()));
        Some((k, at, all))
    }
    /// Damage to the drone under the crosshair that is within reach of the welder.
    pub fn drone_damage(&self) -> Option<usize> {
        self.drone_gaps().map(|g| g.2.len())
    }
    /// Hold the welder on a drone to put back what it has lost. Returns what is left
    /// of the controls for the hull.
    pub(crate) fn weld_drone(&mut self, i: Input) -> Input {
        if !i.trigger || self.mode != Mode::Suit || self.tool != Tool::Weld {
            return i;
        }
        let Some((k, at, gaps)) = self.drone_gaps() else {
            return i;
        };
        let rest = Input {
            trigger: false,
            ..i
        };
        if self.fleet.wait > 0. {
            return rest;
        }
        self.fleet.wait = PASS;
        if gaps.is_empty() {
            if self.remaining <= 0. {
                self.notify("NOTHING TO REPAIR HERE");
            }
            return rest;
        }
        let b = self.drone_body(k).expect("just found");
        let sides = IVec3::AXES.into_iter().flat_map(|a| [a, -a]);
        let holds = |c: IVec3| sides.clone().any(|d| self.debris.cell(b, c + d) != 0);
        let stock = self.back.filter(|p| p.spec().plate).map_or(0, |p| p.left);
        let wire = self
            .weld
            .wire
            .checked_div(self.weld.wire_use)
            .unwrap_or(u32::MAX);
        let (mut hull, mut copper) = (Vec::new(), Vec::new());
        for g in gaps.iter().filter(|g| holds(g.0)) {
            if matches!(g.1, 9 | 13) {
                copper.push(*g);
            } else {
                hull.push(*g);
            }
        }
        let started = !hull.is_empty() || !copper.is_empty();
        hull.truncate(CELLS.0.min(stock as usize));
        copper.truncate(CELLS.1.min(wire as usize));
        if let Some(p) = &mut self.back {
            p.left -= hull.len() as u32;
        }
        self.weld.wire -= copper.len() as u32 * self.weld.wire_use;
        if self.back.is_some_and(|p| p.spec().plate && p.left == 0) {
            self.back = None;
            self.notify("HULL PLATE USED UP   /   FETCH ANOTHER");
        }
        hull.extend(copper);
        if hull.is_empty() {
            if self.remaining <= 0. {
                self.notify(match (started, stock) {
                    (false, _) => "START AT THE EDGE",
                    (_, 0) => "NO HULL PLATE   /   TAKE ONE FROM STORAGE",
                    _ => "OUT OF WIRE   /   FETCH A WIRE SPOOL",
                });
            }
            return rest;
        }
        let b = self.drone_body(k).expect("just found");
        let spot = b.point(at.as_vec3() + 0.5);
        let id = b.id;
        self.debris.mend(id, SIZE, &hull);
        let near = self.local(spot);
        self.sparkle(near, 0.1);
        rest
    }
    /// How the drone ahead is, and what R does to it.
    pub fn service_text(&self) -> Option<(String, Option<String>)> {
        let (k, side) = self.aimed_drone()?;
        let d = &self.fleet.all[k];
        let free = d.mounts.iter().any(Option::is_none);
        let back = self.back.map(|p| p.spec());
        let act = if self.tool != Tool::Hands {
            free.then(|| format!("FIT THE {}", Fit::Tool(self.tool).name()))
        } else if back.is_some_and(|p| p.charge) {
            free.then(|| "FIT THE CHARGE".to_owned())
        } else if back.is_some_and(|p| p.plate) && d.wants_plate() {
            Some("LOAD THE HULL PLATE".to_owned())
        } else {
            d.mounts[side].map(|f| format!("TAKE OFF THE {}", f.name()))
        };
        let name = |m: Option<Fit>| m.map_or("EMPTY", Fit::name);
        let state = format!(
            "DRONE {}   {:.0} % WHOLE   BATTERY {} %   {} + {}",
            k + 1,
            d.state.whole * 100.,
            d.percent(),
            name(d.mounts[0]),
            name(d.mounts[1])
        );
        Some((state, act))
    }
    pub(crate) fn drone_name(&self, id: u32) -> String {
        let k = self.fleet.all.iter().position(|d| d.id == id);
        k.map_or("DRONE".into(), |k| format!("DRONE {}", k + 1))
    }
    /// Change what is in a mount.
    fn refit_drone(&mut self, k: usize, m: usize, fit: Option<Fit>) {
        let d = &mut self.fleet.all[k];
        d.mounts[m] = fit;
        d.seen = 0;
        let part = cells(MOUNTS[m]).map(|c| (c, plan(&d.mounts, c)));
        let part: Vec<_> = part.collect();
        self.debris.mend(d.id, SIZE, &part);
    }
    /// R, looking at a drone: fit what is in hand or on the back, or take off what is
    /// in the mount on that side.
    pub(crate) fn service_drone(&mut self) {
        let Some((k, side)) = self.aimed_drone() else {
            return;
        };
        if self.maimed() {
            return;
        }
        let d = &self.fleet.all[k];
        let free = [side, 1 - side]
            .into_iter()
            .find(|m| d.mounts[*m].is_none());
        let carried = self.back.map(|p| (p.spec().plate, p.spec().charge));
        if self.tool != Tool::Hands {
            let t = self.tool;
            if d.has(t) {
                self.notify("IT ALREADY HAS ONE OF THOSE");
                return;
            }
            let Some(m) = free else {
                self.notify("BOTH MOUNTS ARE TAKEN   /   EMPTY YOUR HANDS AND TAKE ONE OFF");
                return;
            };
            let left = self.arms.left(t);
            let kit = &mut self.fleet.all[k].kit;
            match t {
                Tool::Foam => kit.foam = self.foam.left,
                Tool::Weld => kit.weld.wire = self.weld.wire,
                _ => kit.arms.take(t, left),
            }
            self.refit_drone(k, m, Some(Fit::Tool(t)));
            for b in self.belt.iter_mut().filter(|b| **b == Some(t)) {
                *b = None;
            }
            self.tool = Tool::Hands;
            self.notify(format!("{} FITTED TO DRONE {}", Fit::Tool(t).name(), k + 1));
        } else if let Some((false, true)) = carried {
            let Some(m) = free else {
                self.notify("BOTH MOUNTS ARE TAKEN   /   TAKE ONE OFF FIRST");
                return;
            };
            self.back = None;
            self.refit_drone(k, m, Some(Fit::Charge));
            self.notify(format!("CHARGE FITTED TO DRONE {}", k + 1));
        } else if let Some((true, _)) = carried.filter(|_| d.wants_plate()) {
            self.fleet.all[k].kit.back = self.back.take();
            self.notify(format!("HULL PLATE LOADED ON DRONE {}", k + 1));
        } else {
            self.strip_drone(k, side);
        }
    }
    fn strip_drone(&mut self, k: usize, m: usize) {
        match self.fleet.all[k].mounts[m] {
            None => self.notify("NOTHING IN THE MOUNT ON THIS SIDE"),
            Some(_) if !self.fleet.all[k].state.mounts[m] => {
                self.notify("DAMAGED   /   WELD IT BACK TOGETHER FIRST")
            }
            Some(Fit::Charge) => {
                if self.back.is_some() {
                    return self.notify("THERE IS SOMETHING ON YOUR BACK ALREADY");
                }
                let kind = catalog().items.iter().position(|i| i.charge);
                self.back = kind.map(|kind| Pack { kind, left: 0 });
                self.refit_drone(k, m, None);
                self.notify("CHARGE ON YOUR BACK");
            }
            Some(Fit::Tool(t)) => {
                if self.has(t) {
                    return self.notify("YOU CARRY ONE OF THOSE   /   PUT IT DOWN FIRST");
                }
                let Some(place) = self.belt.iter().position(Option::is_none) else {
                    return self.notify("YOU CAN CARRY TWO TOOLS   /   PUT ONE DOWN FIRST");
                };
                self.belt[place] = Some(t);
                let kit = &self.fleet.all[k].kit;
                match t {
                    Tool::Foam => self.foam.left = kit.foam,
                    Tool::Weld => self.weld.wire = kit.weld.wire,
                    _ => {
                        let left = kit.arms.left(t);
                        self.arms.take(t, left);
                    }
                }
                self.refit_drone(k, m, None);
                self.notify(format!("{} ON YOUR BELT", Fit::Tool(t).name()));
            }
        }
    }
    /// Whether a drone could use what is in a box.
    pub(crate) fn drone_wants(&self, spec: &crate::modules::ItemSpec) -> Option<usize> {
        let (k, _) = self.aimed_drone()?;
        let d = &self.fleet.all[k];
        let short = [Tool::Pistol, Tool::Shotgun].iter().any(|t| {
            let most = t.make().map_or(0, |m| m.most);
            d.has(*t) && d.kit.arms.rounds(*t).all() < most
        });
        let wants = spec.arms && short
            || spec.foam && d.has(Tool::Foam) && d.kit.foam < crate::foam::FULL
            || spec.wire && d.has(Tool::Weld) && d.kit.weld.wire < crate::weld::SPOOL;
        wants.then_some(k)
    }
    pub(crate) fn supply_drone(&mut self, k: usize, item: &crate::items::Item) {
        let spec = item.spec();
        if spec.arms {
            self.with_drone(k, |s| s.restock_arms());
        }
        let kit = &mut self.fleet.all[k].kit;
        if spec.foam {
            let full = crate::foam::FULL;
            kit.foam = (kit.foam + item.fill.unwrap_or(full)).min(full);
        }
        if spec.wire {
            kit.weld.wire = crate::weld::SPOOL;
        }
        self.notify(format!("DRONE {} RESTOCKED", k + 1));
    }
    /// Something flies from one place in space to another. If it meets a drone before
    /// any wall, it takes a hole out of that. `size` is how deep and how wide.
    pub(crate) fn hit_drone(&mut self, from: Vec3, to: Vec3, size: (f32, f32)) -> bool {
        if !self.debris.bodies.iter().any(|b| b.drone) {
            return false;
        }
        let far = from.distance(to) * 20.;
        let mut best: Option<(usize, Vec3, Vec3, f32)> = None;
        for (i, b) in self.debris.bodies.iter().enumerate().filter(|b| b.1.drone) {
            let (a, z) = (b.back(from), b.back(to));
            let way = (z - a).normalize_or_zero();
            let along = (b.middle() - a).dot(way).clamp(0., far);
            if (b.middle() - a - way * along).length() > b.radius() * 20. {
                continue;
            }
            if let Some(at) = self.debris.pick(b, a, way, far) {
                let range = at.distance(a);
                if best.is_none_or(|b| range < b.3) {
                    best = Some((i, at, way, range));
                }
            }
        }
        let Some((i, at, way, range)) = best else {
            return false;
        };
        let (a, z) = (self.local(from), self.local(to));
        if self.strike(a, (z - a).normalize_or_zero(), range).is_some() {
            return false;
        }
        self.debris.cut(i, at, at + way * size.0, size.1);
        let b = &mut self.debris.bodies[i];
        let place = b.point(at);
        if b.rest.is_none() {
            b.push(b.rotation * way * 0.02 * size.1, Vec3::ZERO);
        }
        let (dir, drift) = ((from - to).normalize_or(Vec3::Y), b.velocity);
        self.burst("hit", "DRONE", place, dir, drift, 1.);
        true
    }
}
