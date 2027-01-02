//! The crew member floats free. Nothing carries a suit along with the ship
//! except its own jets, a wall, or a grip on something. In a ship that keeps
//! spinning the push outward counts as gravity, and the crew can walk in it.
use crate::{
    gear::Gear,
    flight::{Input, Motion},
    sim::{Mode, Sim, DT, RADIUS},
};
use glam::{Mat3, Quat, Vec3};
/// Strongest push of the suit jets, in cells per second squared. 0.76 g.
pub const JETS: f32 = 150.;
/// Holding on to a nearby surface with X. 3 g.
const GRIP: f32 = 600.;
/// Farthest from the eyes that a hand finds something to hold on to, in cells.
const ARM: f32 = 14.;
/// Fastest ship rotation the suit can follow, in radians per second.
const FOLLOW: f32 = 1.5;
/// Share of the push into a wall that resists sliding along it.
const FRICTION: f32 = 0.25;
/// One g, in cells per second squared.
const G: f32 = 196.2;
/// Pull at which the crew find their feet, and at which they float again, in g.
const SETTLE: (f32, f32) = (0.1, 0.05);
/// Seconds over which the pull is averaged, so a brief turn does not count.
const STEADY: f32 = 0.6;
/// Eye height standing and crouched, in cells. Standing puts the eyes level
/// with the middle of a doorway.
const STAND: f32 = 26.;
const CROUCH: f32 = 11.;
/// Size of the feet, and how far down they reach for a step, in cells.
const FEET: f32 = 4.;
const REACH: f32 = 8.;
/// Strongest push of the legs, in cells per second squared. 3 g.
const LEGS: f32 = 600.;
/// Height of a jump, in cells.
const JUMP: f32 = 18.;
/// The jets try to keep a fall below this, in cells per second.
const FALL: f32 = 100.;
/// Climbing speed while holding on with X, in cells per second.
const CLIMB: f32 = 30.;
/// Speed of a push off a wall while floating, as a share of the usual pace.
const KICK: f32 = 1.25;
/// Steepest look up or down while standing, in radians.
const TILT: f32 = 1.48;
/// Drifting after a push off a wall, with the jets off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Coast {
    /// The keys of the push are still down.
    Leaving,
    Free,
}
/// Sense of down in a spinning ship.
#[derive(Default, Clone, Copy)]
pub struct Footing {
    /// Averaged pull, in cells per second squared and ship axes.
    pull: Vec3,
    /// Which way is down, once the pull is strong and steady enough.
    pub down: Option<Vec3>,
    /// Feet on something.
    pub grounded: bool,
    /// Pushed off and still rising.
    jumping: bool,
    told: bool,
    coast: Option<Coast>,
    /// Where the crew member stands or holds on, while staying put.
    plant: Option<Vec3>,
    /// Seconds that the line of the grapple has not got them any farther.
    pub(crate) stuck: f32,
    /// It has got them as far as it can, and whether they have let go of the keys since.
    pub(crate) reeled: Option<bool>,
}
impl Footing {
    /// Neither feet nor a push off a wall decide where they go.
    pub(crate) fn float(&mut self) {
        self.coast = None;
        self.plant = None;
        self.grounded = false;
    }
    /// Forget which way was down, on moving to another ship.
    pub(crate) fn reset(&mut self) {
        *self = Self {
            told: self.told,
            ..Default::default()
        };
    }
}
/// Facing along `ahead` as nearly as possible with the head upright.
fn upright(head: Quat, up: Vec3) -> Quat {
    let ahead = head * Vec3::NEG_Z;
    let rise = ahead.dot(up);
    // Looking straight up or down, the top of the view tells the heading.
    let flat = if rise.abs() > 0.99 {
        head * Vec3::Y * -rise.signum()
    } else {
        ahead
    };
    let flat = flat
        .reject_from_normalized(up)
        .normalize_or(up.any_orthonormal_vector());
    let level = Quat::from_mat3(&Mat3::from_cols(flat.cross(up), up, -flat));
    let pitch = crate::maths::asin(rise.clamp(-1., 1.)).clamp(-TILT, TILT);
    (level * Quat::from_rotation_x(pitch)).normalize()
}
/// Whether somebody at `pos` holds on to a wall, or to the floor they stand on.
pub(crate) fn grips(hull: &crate::Volume, i: &Input, pos: Vec3, f: &Footing) -> bool {
    i.brake && f.coast.is_none() && (f.grounded || hull.solid_at(pos, ARM))
}
impl Sim {
    /// Pull toward the outside that a spinning ship causes here, in g.
    pub fn spin_pull(&self) -> f32 {
        let w = self.flight.spin();
        w.cross(w.cross(self.pos - self.flight.pivot)).length() * 0.05 / 9.81
    }
    /// Down, while the crew can walk. Turning assist off floats free instead.
    pub fn gravity(&self) -> Option<Vec3> {
        self.footing
            .down
            .filter(|_| self.assist && self.bay().is_some())
    }
    /// Keep track of down. Runs at the consoles too, for when the crew get up.
    pub(crate) fn sense(&mut self) {
        let w = self.flight.spin();
        let pull = -w.cross(w.cross(self.pos - self.flight.pivot));
        let f = &mut self.footing;
        f.pull += (pull - f.pull) * (DT / STEADY);
        let least = if f.down.is_some() { SETTLE.1 } else { SETTLE.0 };
        let old = f.down;
        f.down = (f.pull.length() > least * G).then(|| f.pull.normalize());
        if self.mode != Mode::Suit || self.gravity().is_some() {
            self.footing.coast = None;
        }
        if self.mode != Mode::Suit || self.gravity().is_none() {
            self.footing.grounded = false;
            self.footing.jumping = false;
            return;
        }
        if let (Some(old), Some(new)) = (old, self.footing.down) {
            // Down shifts with every step. The view goes along with it.
            if old != new {
                self.head = (Quat::from_rotation_arc(old, new) * self.head).normalize();
            }
        }
        if !self.footing.told {
            self.footing.told = true;
            self.notify("SPIN GRAVITY   /   SPACE JUMPS   /   HOLD X TO CLIMB");
        }
    }
    /// Speed that keeps a crew member who is standing still or holding on from
    /// creeping out of place.
    fn stay(&mut self, still: bool) -> Vec3 {
        if !still || self.velocity.length() > 12. {
            self.footing.plant = None;
            return Vec3::ZERO;
        }
        let at = *self.footing.plant.get_or_insert(self.pos);
        ((at - self.pos) * 6.).clamp_length_max(10.)
    }
    /// Distance from the eyes to the floor, if the feet can reach it.
    fn floor(&self, down: Vec3) -> Option<f32> {
        let hit = |t: f32| self.hull.solid_at(self.pos + down * t, FEET);
        let mut t = (0..=(STAND + REACH - FEET) as i32).find(|t| hit(*t as f32))? as f32;
        for step in [0.5, 0.25, 0.125] {
            if hit(t - step) {
                t -= step;
            }
        }
        Some(t + FEET)
    }
    /// Look around and move with a floor underfoot. `lift` is the acceleration
    /// it takes to stay in step with the hull.
    fn walk(&mut self, i: Input, down: Vec3, speed: f32, lift: Vec3) {
        let up = -down;
        // Turn about the vertical once upright, and like a floating suit before.
        let own = self.head * Vec3::Y;
        let axis = if own.dot(up) > 0. { up } else { own };
        self.head =
            Quat::from_axis_angle(axis, -i.turn[0]) * self.head * Quat::from_rotation_x(-i.turn[1]);
        let goal = upright(self.head, up);
        let angle = self.head.angle_between(goal);
        self.head = if angle < 0.01 {
            goal
        } else {
            self.head
                .slerp(goal, (0.12f32).min(3.5 * DT / angle))
                .normalize()
        };
        if i.brake && self.hull.solid_at(self.pos, ARM) {
            // Hand over hand, toward wherever the crew member looks.
            let goal =
                (self.head * i.axes).clamp_length_max(1.) * CLIMB + self.stay(i.axes == Vec3::ZERO);
            self.velocity += ((goal - self.velocity) * 0.3 + lift * DT).clamp_length_max(GRIP * DT);
            self.footing.grounded = false;
            self.footing.jumping = false;
            return;
        }
        let side = (self.head * Vec3::X)
            .reject_from_normalized(up)
            .normalize_or_zero();
        let stroll = side * i.axes.x - up.cross(side) * i.axes.z;
        let stroll = stroll.clamp_length_max(1.) * speed;
        let rising = self.velocity.dot(up);
        let along = self.velocity - up * rising;
        if rising <= 0. {
            self.footing.jumping = false;
        }
        let floor = self.floor(down).filter(|_| !self.footing.jumping);
        self.footing.grounded = floor.is_some();
        let Some(height) = floor else {
            self.footing.plant = None;
            let climb = if i.axes.y != 0. {
                i.axes.y * speed - rising
            } else {
                (-FALL - rising).max(0.)
            };
            let push = (stroll - along) * 0.18 + up * climb;
            self.velocity += push.clamp_length_max(JETS * DT);
            return;
        };
        let stay = self.stay(i.axes == Vec3::ZERO).reject_from_normalized(up);
        let hold = lift.reject_from_normalized(up) * DT;
        self.velocity +=
            ((stroll + stay - along) * 0.25 + hold).clamp_length_max((JETS + lift.length()) * DT);
        if i.axes.y > 0. {
            let leap = (2. * lift.length() * JUMP * self.crew.health.leap()).sqrt();
            self.velocity += up * (leap - rising).max(0.);
            self.footing.jumping = true;
            self.footing.grounded = false;
            return;
        }
        let stand = match i.axes.y < 0. {
            true => CROUCH,
            false if self.crew.health.legless() => crate::limbs::LEGLESS,
            false => STAND,
        };
        let mut pace = ((stand - height) * 8.).clamp(-60., 60.);
        if pace > 0. && self.hull.solid_at(self.pos + up * 1.5, RADIUS) {
            pace = 0.;
        }
        self.velocity += up * (pace - rising + lift.dot(up) * DT).clamp(-LEGS * DT, LEGS * DT);
    }
    pub(crate) fn step_suit(&mut self, i: Input, ship: &Motion) {
        // How much of their speed is left with all that they carry.
        let ease = match self.carry.map(|i| self.items[i].spec().size) {
                // Freight is slow to get moving and slow to stop.
                Some(crate::modules::Size::Medium) if !self.wears(Gear::Exo) => 0.7,
                Some(crate::modules::Size::Large) if !self.wears(Gear::Exo) => 0.45,
                _ => self.burden(),
            }
            * self.crew.health.pace(self.gravity().is_some());
        // Better jets only help somebody who flies in a suit.
        let (_, faster) = if self.crew.suited && self.gravity().is_none() { self.jets() } else { (1., 1.) };
        let speed = if i.fast { 98. } else { 48. } * ease * faster;
        let r = self.pos - self.flight.pivot;
        let lift = (self.velocity - ship.carry(r, self.velocity, DT).1) / DT;
        match self.gravity() {
            Some(down) => self.walk(i, down, speed, lift),
            None => self.float(i, speed, ease, lift),
        }
        self.haul_in();
        self.travel(ship);
    }
    /// Whether they hold on, so that no rush of air can move them.
    pub(crate) fn gripping(&self) -> bool {
        grips(&self.hull, &self.input, self.pos, &self.footing)
    }
    fn at_wall(&self) -> bool {
        self.hull.solid_at(self.pos, ARM)
    }
    /// Out in the open: how fast they move past the nearest ship, in metres per second,
    /// metres that X needs to stop that, and whether its hull is closer than that.
    pub fn rushing(&self) -> Option<(f32, f32, bool)> {
        if self.mode != Mode::Suit || self.bay().is_some() || self.on_bridge() || self.gravity().is_some() {
            return None;
        }
        let v = self.velocity + self.flight.spin().cross(self.pos - self.flight.pivot);
        let speed = v.length();
        // With a moment to think about it.
        let stop = speed * speed / (2. * JETS * self.jets().0) + speed * 0.3;
        let ahead = || self.strike(self.pos, v / speed, stop).is_some();
        Some((speed * 0.05, stop * 0.05, speed > 100. && ahead()))
    }
    /// Whether the crew member holds on to something they could push off from.
    pub fn braced(&self) -> bool {
        self.mode == Mode::Suit
            && self.input.brake
            && self.gravity().is_none()
            && self.footing.coast.is_none()
            && self.at_wall()
    }
    /// Whether they drift freely after pushing off.
    pub fn coasting(&self) -> bool {
        self.mode == Mode::Suit && self.footing.coast.is_some()
    }
    /// Push off the wall in hand, straight along the view. True if they went.
    fn kick(&mut self, speed: f32) -> bool {
        let way = self.head * Vec3::NEG_Z;
        // A little way along is enough to tell the wall from the open.
        if (1..=8).any(|k| self.hull.solid_at(self.pos + way * k as f32, RADIUS)) {
            if self.remaining <= 0. {
                self.notify("LOOK AWAY FROM THE WALL TO PUSH OFF");
            }
            return false;
        }
        self.velocity = way * speed * KICK;
        self.footing.plant = None;
        self.footing.coast = Some(Coast::Leaving);
        true
    }
    /// Look around and move without any up or down.
    fn float(&mut self, i: Input, speed: f32, ease: f32, lift: Vec3) {
        let w = self.flight.spin();
        let r = self.pos - self.flight.pivot;
        let need = w.cross(w.cross(r)).length();
        // Indoors, assist works to keep up with the hull. Outside a fast
        // spinning ship it stops trying and holds still in space instead.
        let along = if self.bay().is_some() {
            1.
        } else {
            (2. - 2. * need / JETS).clamp(0., 1.)
        };
        if w != Vec3::ZERO {
            let turn = w * DT;
            let follow = if self.assist || i.brake {
                (turn * along).clamp_length_max(FOLLOW * DT)
            } else {
                Vec3::ZERO
            };
            self.head = Quat::from_scaled_axis(follow - turn) * self.head;
        }
        self.head = (self.head
            * Quat::from_rotation_y(-i.turn[0])
            * Quat::from_rotation_x(-i.turn[1])
            * Quat::from_rotation_z(i.roll * DT * 1.75))
        .normalize();
        let idle = i.axes == Vec3::ZERO && !i.brake;
        self.footing.coast = match self.footing.coast {
            Some(Coast::Leaving) if idle => Some(Coast::Free),
            Some(Coast::Free) if !idle => None,
            c => c,
        };
        let push = i.brake && i.axes.y > 0. && self.id < crate::body::FOE;
        if self.footing.coast.is_some() || push && self.at_wall() && self.kick(speed) {
            return;
        }
        let stick = self.head * i.axes.clamp_length_max(1.);
        let force = if self.crew.suited { self.jets().0 } else { 1. };
        let still = w.cross(r) * (along - 1.);
        if i.brake {
            let holding = self.at_wall();
            // A grip does not slip. Jets give way a little.
            let (goal, hold, most) = if holding {
                (self.stay(w != Vec3::ZERO), lift * DT, GRIP)
            } else {
                (still, Vec3::ZERO, JETS * force)
            };
            self.velocity += ((goal - self.velocity) * 0.3 + hold).clamp_length_max(most * DT);
        } else if self.assist && self.towed() && stick == Vec3::ZERO {
            // Jets that held them back would take the pull away from whatever is on the line.
        } else if self.assist {
            let goal = stick * speed + still;
            self.velocity += ((goal - self.velocity) * 0.18).clamp_length_max(JETS * force * DT);
        } else if self.bay().is_none() {
            // Nothing holds them back out there. Stopping is up to them.
            self.velocity += stick * DT * 115. * ease * force;
        } else {
            // Jets cannot add speed past the limit, but do not take any away.
            let next = self.velocity + stick * DT * 115. * force;
            self.velocity = next.clamp_length_max(speed.max(self.velocity.length()));
        }
    }
    /// Move for one tick and stop at whatever is in the way.
    fn travel(&mut self, ship: &Motion) {
        let w = self.flight.spin();
        let r = self.pos - self.flight.pivot;
        let (mut travel, velocity) = ship.carry(r, self.velocity, DT);
        self.velocity = velocity;
        if self.velocity.length_squared() < 0.0001 {
            self.velocity = Vec3::ZERO;
            if w == Vec3::ZERO {
                travel = Vec3::ZERO;
            }
        }
        // Moving things may have caught up with the suit. Let it slip out.
        let links = self.links();
        let tube = self.tube();
        let held = self.grab.map(|g| g.id);
        let loose = |s: &Self, q: Vec3| {
            s.debris.blocks_but(&s.flight, q, RADIUS, held)
                || s.others_block(&links, q)
                || tube.is_some_and(|t| t.blocks(q, RADIUS))
        };
        let caught = loose(self, self.pos);
        // Conservative per-axis substeps plus sliding. The full displacement
        // never tunnels a thin wall.
        let count = (travel.length() / 0.75).ceil().max(1.);
        let mut knock = 0f32;
        for _ in 0..count as usize {
            for axis in 0..3 {
                if travel[axis] == 0. {
                    continue;
                }
                let mut q = self.pos;
                q[axis] += travel[axis] / count;
                if self.hull.solid_at(q, RADIUS) || (!caught && loose(self, q)) {
                    self.footing.coast = None;
                    let hit = self.velocity[axis].abs();
                    knock = knock.max(hit);
                    self.velocity[axis] = 0.;
                    travel[axis] = 0.;
                    let slide = self.velocity;
                    self.velocity -= slide.clamp_length_max(hit * FRICTION);
                } else {
                    self.pos = q;
                }
            }
        }
        if knock > 14. {
            self.din("body", self.pos, knock * 0.05);
        }
    }
}
