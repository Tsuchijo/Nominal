//! The robot arm: two booms and a gripper outside the hull, worked from a desk
//! through a camera at the wrist. The operator moves the gripper, and the booms
//! follow. Places are in cells of the ship the arm is on.
use crate::{
    camera::Feed,
    encounter::Link,
    flight::Input,
    haul::{pull, Load},
    modules::System,
    ship::{Device, Role},
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Mat3, Quat, Vec3};
/// Length of each boom. 8 m.
pub const BOOM: f32 = 160.;
/// Nearest and farthest the wrist can be from the shoulder.
const SPAN: (f32, f32) = (34., 2. * BOOM - 8.);
/// Height of the shoulder over the skin.
const SHOULDER: f32 = 14.;
/// Fastest the gripper moves, in cells per second, and turns, in radians.
const SPEED: f32 = 64.;
/// With an empty hand as fast as anybody can look around, and slower with a load.
const TURN: (f32, f32) = (12., 3.);
/// How far ahead of itself the gripper takes hold of things.
pub const GRASP: f32 = 45.;
/// Strongest pull, in kN, and twist, in kNm.
const FORCE: f32 = 150.;
const TWIST: f32 = 450.;
/// What it holds may lag this far behind before the gripper waits for it.
const LAG: (f32, f32) = (24., 1.);
/// Room it leaves to stop a load, in metres.
const HALT: f32 = 1.2;
/// Drawn like pieces of debris. Width, height and length in cells.
pub const TUBE: IVec3 = IVec3::new(9, 9, 160);
pub const HAND: IVec3 = IVec3::new(17, 17, 22);
fn pack(size: IVec3, fill: impl Fn(IVec3) -> u8) -> Vec<u8> {
    let mut out = Vec::new();
    for z in 0..size.z {
        for y in 0..size.y {
            for x in 0..size.x {
                out.push(fill(IVec3::new(x, y, z)));
            }
        }
    }
    out.resize(out.len().next_multiple_of(4), 0);
    out
}
pub fn boom() -> Vec<u8> {
    pack(TUBE, |p| {
        let (x, y) = (p.x - 4, p.y - 4);
        let r = x * x + y * y;
        let end = p.z.min(TUBE.z - 1 - p.z);
        if r > if end < 9 { 20 } else { 10 } {
            0
        } else if end < 9 {
            [4, 3][(end / 3 % 2) as usize]
        } else if end < 14 || (p.z - 80).abs() < 4 {
            5
        } else {
            1
        }
    })
}
/// The gripper. Its fingers point along -Z.
pub fn hand() -> Vec<u8> {
    pack(HAND, |p| {
        let (x, y) = (p.x - 8, p.y - 8);
        let r = x * x + y * y;
        let finger = x.abs().min(y.abs()) <= 1;
        let out = x.abs().max(y.abs());
        match p.z {
            // Three stages of a claw that opens forward.
            0..=3 if finger && (6..=8).contains(&out) => 5,
            4..=8 if finger && (5..=7).contains(&out) => 4,
            9..=12 if r <= 45 => 3,
            13..=14 if r <= 50 => 5,
            15.. if r <= 16 => 1,
            _ => 0,
        }
    })
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Held {
    Piece(u32),
    /// Another ship, by its number.
    Ship(usize),
    Item(u32),
}
/// What the gripper has, where its middle is from the gripper in cells, and how
/// it is turned against it.
#[derive(Clone, Copy, Debug)]
pub struct Hold {
    pub what: Held,
    off: Vec3,
    turn: Quat,
}
pub struct Arm {
    pub pod: usize,
    pub shoulder: Vec3,
    /// Away from the skin, and along it.
    up: Vec3,
    fore: Vec3,
    pub at: Vec3,
    pub turn: Quat,
    velocity: Vec3,
    pub hold: Option<Hold>,
    /// How it really moved in the last tick, in cells per second.
    moved: Vec3,
    /// Where the load is from where it should be, in cells, and how far it is
    /// turned from it.
    lag: (Vec3, f32),
    /// Whether it is at the end of its reach.
    pub stretched: bool,
}
impl Arm {
    pub fn ahead(&self) -> Vec3 {
        self.turn * Vec3::NEG_Z
    }
    fn wrist(&self, at: Vec3) -> Vec3 {
        at - self.ahead() * (HAND.z as f32 * 0.5)
    }
    /// The elbow stays out in front and above, clear of the hull.
    pub fn elbow(&self) -> Vec3 {
        let way = self.wrist(self.at) - self.shoulder;
        let half = way * 0.5;
        let rise = (BOOM * BOOM - half.length_squared()).max(0.).sqrt();
        let lean = self.fore + self.up * 0.6;
        let side = lean
            .reject_from(way.normalize_or(self.up))
            .normalize_or(self.up);
        self.shoulder + half + side * rise
    }
    /// Middle and turn of the booms and the gripper, in cells of the ship.
    pub fn limbs(&self) -> [(Vec3, Quat); 3] {
        let (elbow, wrist) = (self.elbow(), self.wrist(self.at));
        let tube = |a: Vec3, b: Vec3| {
            let way = (b - a).normalize_or(self.up);
            ((a + b) * 0.5, Quat::from_rotation_arc(Vec3::NEG_Z, way))
        };
        [
            tube(self.shoulder, elbow),
            tube(elbow, wrist),
            (self.at, self.turn),
        ]
    }
}
impl Sim {
    /// The arm as it is stowed on a new ship.
    pub(crate) fn fit_arm(&mut self) {
        let pods = &self.ship.pods;
        let Some(pod) = pods.iter().position(|p| p.system == System::Arm) else {
            return;
        };
        let p = &pods[pod];
        let (up, fore) = (p.normal.as_vec3(), p.facing.as_vec3());
        let root = p.mount.console.unwrap_or_default().as_vec3() + 0.5;
        let shoulder = root + up * SHOULDER;
        let turn = Quat::from_mat3(&Mat3::from_cols(fore.cross(up), up, -fore)).normalize();
        self.arm = Some(Arm {
            pod,
            shoulder,
            up,
            fore,
            at: shoulder + fore * 150. + up * 24.,
            turn,
            velocity: Vec3::ZERO,
            moved: Vec3::ZERO,
            hold: None,
            lag: (Vec3::ZERO, 0.),
            stretched: false,
        });
    }
    /// Whether the arm answers its controls.
    pub fn arm_live(&self) -> bool {
        self.arm.is_some() && self.ship.live(Device::Arm)
    }
    /// Where the camera on the wrist is and which way it looks.
    pub(crate) fn wrist_view(&self) -> Option<(Vec3, Quat)> {
        let a = self.arm.as_ref()?;
        let back = a.turn * Vec3::new(0., 24., 50.);
        let far = back.length();
        let way = back / far;
        // Nearer when something is behind it.
        let free = self
            .hull
            .pick_within(a.at, way, far + 4.)
            .map_or(far, |h| (h.distance(a.at) - 6.).max(0.));
        Some((a.at + way * free, a.turn))
    }
    /// What the gripper would take, and where its middle is.
    pub fn in_grasp(&self) -> Option<Held> {
        let a = self.arm.as_ref()?;
        let near = |i: &crate::items::Item| {
            let to = i.pos - a.at;
            i.slot.is_none() && to.length() < GRASP && to.dot(a.ahead()) > 0.
        };
        if let Some(i) = self.items.iter().find(|i| near(i)) {
            return Some(Held::Item(i.id));
        }
        // A little to every side as well, since fingers have some width.
        let ways = [
            Vec3::NEG_Z,
            Vec3::new(0.3, 0., -1.),
            Vec3::new(-0.3, 0., -1.),
            Vec3::new(0., 0.3, -1.),
            Vec3::new(0., -0.3, -1.),
            // Engine bells are hollow.
            Vec3::new(0.8, 0., -1.),
            Vec3::new(-0.8, 0., -1.),
            Vec3::new(0., 0.8, -1.),
            Vec3::new(0., -0.8, -1.),
        ];
        ways.into_iter().find_map(|w| {
            let hit = self.reach(a.at, a.turn * w.normalize(), GRASP)?;
            match hit.body {
                Some(id) => Some(Held::Piece(id)),
                None => (hit.ship != self.slot).then_some(Held::Ship(hit.ship)),
            }
        })
    }
    /// Name of what the gripper holds or could take.
    pub fn held_name(&self, h: Held) -> String {
        match h {
            Held::Ship(n) => self.vessel(n).map_or("SHIP", |o| o.name).into(),
            Held::Piece(id) => self
                .debris
                .find(id)
                .map_or("SCRAP".into(), |i| self.describe(&self.debris.bodies[i])),
            Held::Item(id) => {
                let i = self.items.iter().find(|i| i.id == id);
                i.map_or("ITEM", |i| i.spec().name.as_str()).into()
            }
        }
    }
    /// Take hold of whatever is in front of the gripper, or let go.
    pub(crate) fn work_grip(&mut self) {
        if !self.arm_live() {
            self.notify("ROBOT ARM   /   CHECK FEED AND BREAKER");
            return;
        }
        if self.arm.as_mut().and_then(|a| a.hold.take()).is_some() {
            self.notify("ARM RELEASED");
            return;
        }
        let Some(what) = self.in_grasp() else {
            self.notify("NOTHING WITHIN 2 M OF THE GRIPPER");
            return;
        };
        if matches!(what, Held::Ship(_)) && (self.at_station() || self.at_depot()) {
            self.notify("THAT STAYS WHERE IT IS");
            return;
        }
        let place = match what {
            Held::Piece(id) => {
                self.free_piece(id);
                let i = self.debris.find(id).expect("just found");
                self.debris.bodies[i].relative(&self.flight)
            }
            Held::Ship(n) => {
                let o = self.vessel(n).expect("just found");
                let link = Link::new(&o.flight, &self.flight);
                (link.point(o.flight.pivot), link.turn)
            }
            Held::Item(id) => {
                let i = self.items.iter().find(|i| i.id == id).expect("just found");
                (i.pos, i.rotation)
            }
        };
        let name = self.held_name(what);
        let a = self.arm.as_mut().unwrap();
        let back = a.turn.inverse();
        a.hold = Some(Hold {
            what,
            off: back * (place.0 - a.at),
            turn: (back * place.1).normalize(),
        });
        a.lag = (Vec3::ZERO, 0.);
        self.notify(format!("ARM HOLDS   /   {name}"));
    }
    /// Move the gripper the way the operator asks.
    pub(crate) fn step_arm(&mut self) {
        let Some(a) = &self.arm else { return };
        if !self.ship.pods[a.pod].terminal {
            self.arm = None;
            self.announce("ROBOT ARM LOST");
            return;
        }
        let mut stick = None;
        self.all_aboard(|s| {
            if s.mode == Mode::Console(Role::Arm) {
                let view = s.feeds(crate::camera::Desk::Arm).get(s.camera).copied();
                let view = view.and_then(|f| s.sees(f)).map(|v| v.1);
                stick = Some((s.input, view));
            }
        });
        let live = self.arm_live();
        let (i, view) = stick.filter(|_| live).unwrap_or((Input::default(), None));
        let links = self.links();
        let held = self.arm.as_ref().and_then(|a| match a.hold?.what {
            Held::Piece(id) => Some(id),
            _ => None,
        });
        let mass = match self.arm.as_ref().and_then(|a| a.hold).map(|h| h.what) {
            Some(Held::Piece(id)) => {
                let i = self.debris.find(id);
                i.map(|i| self.debris.bodies[i].mass().max(0.01))
            }
            Some(Held::Ship(n)) => self.try_aboard(n, |s| s.as_load().mass()),
            _ => None,
        };
        let tows = |h: Option<Hold>| h.is_some_and(|h| matches!(h.what, Held::Ship(_)));
        let mut a = self.arm.take().unwrap();
        // Nothing in hand, nothing to wait for.
        if a.hold.is_none() {
            a.lag = (Vec3::ZERO, 0.);
        }
        // With a heavy load the arm is slow to start, and only goes as fast as it
        // can stop again within a metre or so.
        let pick_up = mass.map_or(f32::INFINITY, |m| FORCE / m * 0.7);
        let top = SPEED.min((2. * pick_up * HALT).sqrt() * 20.);
        let goal = view.unwrap_or(a.turn) * i.axes.clamp_length_max(1.) * top;
        a.velocity += ((goal - a.velocity) * 0.12).clamp_length_max(pick_up * 20. * DT);
        if goal == Vec3::ZERO && a.velocity.length_squared() < 0.01 {
            a.velocity = Vec3::ZERO;
        }
        // Wait for a load that trails behind, but never for one that is ahead.
        let trail = -a.lag.0.dot(a.velocity.normalize_or_zero());
        let slow = (1. - trail / LAG.0).clamp(0., 1.);
        let turn = [-i.turn[0], -i.turn[1], i.roll * DT * 1.75];
        let ease = (1. - a.lag.1 / LAG.1).min(1. - a.lag.0.length() / LAG.0);
        let fast = if mass.is_some() { TURN.1 } else { TURN.0 };
        let bent = Vec3::new(turn[1], turn[0], turn[2]).clamp_length_max(fast * DT);
        a.turn = (a.turn * Quat::from_scaled_axis(bent * ease.clamp(0., 1.))).normalize();
        // At the end of its reach the wrist slides around instead of stopping.
        let mut to = a.at + a.velocity * slow * DT;
        let arm = a.wrist(to) - a.shoulder;
        let far = arm.length();
        let most = far.clamp(SPAN.0, SPAN.1);
        a.stretched = far > SPAN.1;
        if most != far {
            let out = arm.normalize_or(a.up);
            to += out * (most - far);
            let push = a.velocity.dot(out);
            if (push > 0.) == (far > SPAN.1) {
                a.velocity -= out * push;
            }
        }
        let from = a.at;
        for axis in 0..3 {
            let mut q = a.at;
            q[axis] = to[axis];
            let bump = |p: Vec3| {
                self.hull.solid_at(p, 6.)
                    || !tows(a.hold) && self.others_block(&links, p)
                    || self.debris.blocks_but(&self.flight, p, 5., held)
            };
            // Something may have drifted into it. Then it can back out.
            if q != a.at && bump(q) && !bump(a.at) {
                a.velocity[axis] = 0.;
                continue;
            }
            a.at = q;
        }
        a.moved = (a.at - from) / DT;
        self.arm = Some(a);
    }
    /// The ships whose arms hold this one, and how.
    pub(crate) fn arms_on(&self, slot: usize) -> Vec<(usize, Hold)> {
        let arms = self.others().map(|o| (o.slot, &o.arm)).chain([(self.slot, &self.arm)]);
        let holds = arms.filter_map(|(n, a)| Some((n, a.as_ref()?.hold?)));
        holds.filter(|h| h.1.what == Held::Ship(slot)).collect()
    }
    /// Let them hold on to it now that it is a loose piece, whose middle is this far from the
    /// one it had, in cells.
    pub(crate) fn regrip(&mut self, arms: Vec<(usize, Hold)>, id: u32, by: Vec3) {
        for (n, h) in arms {
            self.try_aboard(n, |s| {
                if let Some(a) = &mut s.arm {
                    a.hold = Some(Hold { what: Held::Piece(id), off: h.off + h.turn * by, ..h });
                }
            });
        }
    }
    /// Pull whatever the gripper holds along with it.
    pub(crate) fn step_hold(&mut self) {
        let Some((hold, at, turn, velocity)) = self
            .arm
            .as_ref()
            .and_then(|a| Some((a.hold?, a.at, a.turn, a.moved)))
        else {
            return;
        };
        let f = &self.flight;
        let goal = (
            self.global(at + turn * hold.off),
            (f.attitude * turn * hold.turn).normalize(),
        );
        let lead = (
            self.drift(goal.0) + f.attitude * velocity * 0.05,
            self.flight.omega,
        );
        let load = match hold.what {
            Held::Piece(id) => self
                .debris
                .find(id)
                .map(|i| Load::from(&self.debris.bodies[i])),
            Held::Ship(n) => self.try_aboard(n, |s| s.as_load()),
            Held::Item(id) => {
                let goal = at + turn * hold.off;
                let item = self.items.iter_mut().find(|i| i.id == id);
                if let Some(i) = item {
                    i.velocity = ((goal - i.pos) * 9.).clamp_length_max(150.);
                    i.spin = Vec3::ZERO;
                    return;
                }
                None
            }
        };
        let Some(load) = load else {
            if let Some(a) = &mut self.arm {
                a.hold = None;
            }
            return;
        };
        let lag = (
            self.flight.attitude.inverse() * (load.pos - goal.0) * 20.,
            load.rotation.angle_between(goal.1),
        );
        if let Some(a) = &mut self.arm {
            a.lag = lag;
        }
        if lag.0.length() > 90. {
            self.arm.as_mut().unwrap().hold = None;
            self.announce("THE ARM LOST ITS GRIP");
            return;
        }
        let (kick, twist) = pull(&load, goal, lead, (FORCE, TWIST));
        match hold.what {
            Held::Piece(id) => {
                let i = self.debris.find(id).unwrap();
                self.debris.bodies[i].push(kick, twist);
            }
            Held::Ship(n) => self.aboard(n, |s| s.wrench(kick, twist)),
            Held::Item(_) => {}
        }
        // The ship is pushed the other way.
        self.shove(load.pos, -kick);
        self.wrench(Vec3::ZERO, -twist);
    }
    /// What the operator looks at first.
    pub(crate) fn first_feed(&self) -> Option<Feed> {
        self.arm.as_ref().map(|_| Feed::Wrist)
    }
}
