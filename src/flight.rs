//! Ship dynamics in metres, seconds and radians. The cabin stays in local cell space.
use crate::thrust::Rig;
use glam::{Mat3, Quat, Vec3};
#[derive(Default, Clone, Copy)]
pub struct Input {
    pub axes: Vec3,
    pub roll: f32,
    pub turn: [f32; 2],
    pub brake: bool,
    pub fast: bool,
    /// The mouse looks around without steering.
    pub look: bool,
    /// Held down to use a tool or a gun that keeps running.
    pub trigger: bool,
}
pub struct Flight {
    pub pos: Vec3,
    pub velocity: Vec3,
    pub attitude: Quat,
    /// Inertial angular velocity in world radians/second.
    pub omega: Vec3,
    /// What braking slows down to. The speed of whatever is nearby.
    pub reference: Vec3,
    /// Point in cell space that sits at `pos`. The center of mass.
    pub pivot: Vec3,
    /// About the center of mass, in ship axes. Identity spins steadily.
    pub inertia: Mat3,
    /// Turn asked for with the mouse but not yet delivered, in body axes.
    pending: Vec3,
    /// Seconds since anyone steered.
    quiet: f32,
    /// Axis the current spin is being held on, or zero.
    hold: Vec3,
    /// Someone is at the helm.
    manned: bool,
    /// The mouse adds spin directly instead of pointing the nose.
    pub free: bool,
    /// Sideways drift dies out by itself.
    pub damp: bool,
    /// Heading the computer turns to and holds, among the stars.
    pub goal: Option<Quat>,
    /// Zoom of the pilot's view. The mark stays inside it.
    pub finesse: f32,
    /// Turn from ship axes to the pilot's picture. Steering is relative to it.
    pub view: Quat,
    /// Side of the ship that is kept toward a target.
    pub bow: Vec3,
    /// Loose pieces have moved on in this tick, and this ship has not yet.
    pub(crate) due: bool,
}
/// Farthest the pilot can point ahead of the nose, in radians.
const LEAD: f32 = 0.5;
/// Fastest turn the computer makes, in radians per second.
const TURN: f32 = 1.1;
/// Share of the turning power that plans count on when stopping.
const MARGIN: f32 = 0.7;
/// How the ship moved in one tick, for carrying over anything not attached.
#[derive(Clone, Copy)]
pub struct Motion {
    /// Old ship axes to new ones.
    turn: Quat,
    /// Change of ship velocity, in cells per second and new axes.
    push: Vec3,
    /// Spin before and after, each in ship axes of the time.
    spin: (Vec3, Vec3),
}
impl Motion {
    /// Move a free body for one tick. `r` is its place relative to the pivot
    /// and `v` its velocity relative to the hull, both in cells and ship axes.
    /// It keeps its own momentum, so straight lines in space curve in here.
    pub fn carry(&self, r: Vec3, v: Vec3, dt: f32) -> (Vec3, Vec3) {
        let drift = self.turn * (v + self.spin.0.cross(r)) - self.push;
        let next = self.turn * r + drift * dt;
        (next - r, drift - self.spin.1.cross(next))
    }
    pub fn turn(&self) -> Quat {
        self.turn
    }
    /// Change of ship velocity, in cells per second and ship axes.
    pub fn push(&self) -> Vec3 {
        self.push
    }
}
impl Flight {
    /// Speed of a place on it, turning included.
    pub fn drift(&self, at: Vec3) -> Vec3 {
        self.velocity + self.omega.cross(at - self.pos)
    }
    /// How it goes on without a push from anything.
    pub(crate) fn steady(&self, dt: f32) -> Motion {
        let w = self.spin();
        Motion {
            turn: Quat::from_scaled_axis(-w * dt),
            push: Vec3::ZERO,
            spin: (w, w),
        }
    }
}
impl Default for Flight {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            velocity: Vec3::ZERO,
            attitude: Quat::IDENTITY,
            omega: Vec3::ZERO,
            reference: Vec3::ZERO,
            pivot: crate::sim::MID,
            inertia: Mat3::IDENTITY,
            pending: Vec3::ZERO,
            quiet: 0.,
            hold: Vec3::ZERO,
            manned: false,
            free: false,
            damp: false,
            goal: None,
            finesse: 1.,
            view: Quat::IDENTITY,
            bow: Vec3::NEG_Z,
            due: false,
        }
    }
}
impl Flight {
    /// The stock ship, which turns and pushes equally well every way.
    pub fn advance(&mut self, i: Input, engine: bool, boost: bool, dt: f32) {
        if engine {
            // The long hull rolls faster than it pitches or yaws.
            let most = 2. * Vec3::new(1.05, 0.95, 1.65);
            let accel = if boost { 9. } else { 3.6 };
            let turn = if self.assisted() {
                self.steer(&i, most, most, dt).clamp(-most, most) * dt
            } else if i.brake {
                -self.spin().clamp_length_max(1.45 * dt)
            } else {
                self.view
                    * Vec3::new(-i.turn[1], -i.turn[0], i.roll * dt).clamp_length_max(2. * dt)
                    * Vec3::new(1.05, 0.95, 1.65)
            };
            self.omega += self.attitude * turn;
            let push = self.translate(&i, |d| if d == Vec3::ZERO { 0. } else { accel }, dt);
            self.velocity += self.attitude * push.clamp_length_max(accel * 1.6) * dt;
        }
        self.coast(dt)
    }
    /// The flight computer turns the ship, rather than the pilot's bare hands.
    fn assisted(&self) -> bool {
        !self.free && (self.manned || self.goal.is_some())
    }
    /// Someone sits down at the helm or gets up. The computer keeps the last
    /// heading while nobody is there, but a free spin is left alone.
    pub(crate) fn man(&mut self, manned: bool) {
        if manned != self.manned {
            self.manned = manned;
            self.pending = Vec3::ZERO;
        }
    }
    /// Bare controls, where the mouse adds spin and nothing takes it away.
    pub fn set_free(&mut self, free: bool) {
        self.free = free;
        self.goal = None;
        self.pending = Vec3::ZERO;
    }
    /// Acceleration that turns the nose to where the pilot points and stops it
    /// there. `up` and `down` are what the ship can do each way.
    fn steer(&mut self, i: &Input, up: Vec3, down: Vec3, dt: f32) -> Vec3 {
        let spin = self.spin();
        // Angle it takes to stop from the present spin.
        let slowing =
            Vec3::select(spin.cmpgt(Vec3::ZERO), down, up).max(Vec3::splat(1e-3)) * MARGIN;
        let stop = spin * spin.abs() / (2. * slowing);
        let away = |goal: Quat| {
            let e = (self.attitude.inverse() * goal).normalize();
            (if e.w < 0. { -e } else { e }).to_scaled_axis()
        };
        let moved = i.turn != [0.; 2];
        let (view, back) = (self.view, self.view.inverse());
        if moved || i.roll != 0. {
            let goal = self.goal.unwrap_or(self.attitude);
            let by = Quat::from_rotation_y(-i.turn[0]) * Quat::from_rotation_x(-i.turn[1]);
            let mut e = back * away(goal * (view * by * back));
            if moved {
                // Never so far ahead that the mark leaves the window.
                let far = e.truncate().length();
                let lead = LEAD / self.finesse;
                if far > lead {
                    e *= Vec3::new(lead / far, lead / far, 1.);
                }
            }
            if i.roll != 0. {
                // Rolling lasts as long as the key is down.
                e.z = (back * stop).z.clamp(-1.5, 1.5);
            }
            let e = view * e;
            self.goal = Some((self.attitude * Quat::from_scaled_axis(e)).normalize());
        } else if self.goal.is_none() && spin.length() < 0.02 {
            self.goal = Some(self.attitude);
        }
        let Some(goal) = self.goal else {
            // Take off whatever spin there was before choosing a heading.
            return -spin / dt;
        };
        let e = away(goal);
        if i.roll == 0. && e.length() < 0.0015 && spin.length() < 0.001 {
            return Vec3::ZERO;
        }
        // As fast as still leaves room to stop.
        let brake = Vec3::select(e.cmpgt(Vec3::ZERO), down, up) * MARGIN;
        let fast = (2. * brake * e.abs()).map(f32::sqrt);
        let mut want = e.signum() * fast.min(e.abs() * 3.).min(Vec3::splat(TURN));
        if i.roll != 0. {
            let axis = view * Vec3::Z;
            want += axis * (i.roll * TURN - axis.dot(want));
        }
        (want - spin) / dt
    }
    /// Push the pilot asks for. Any direction without a key down is brought to
    /// rest against `reference` while matching, or with drift damping on.
    fn translate(&self, i: &Input, reach: impl Fn(Vec3) -> f32, dt: f32) -> Vec3 {
        let stick = i.axes.clamp_length_max(1.);
        let mut push = stick * reach(stick.normalize_or_zero());
        if i.brake || self.damp && (self.manned || self.goal.is_some()) {
            let idle = Vec3::select(stick.cmpeq(Vec3::ZERO), Vec3::ONE, Vec3::ZERO);
            let v = self.attitude.inverse() * (self.velocity - self.reference) * idle;
            let d = -v.normalize_or_zero();
            push += d * (v.length() / dt).min(reach(d) * if i.brake { 1.6 } else { 1. });
        }
        push
    }
    /// Spin in ship axes.
    pub fn spin(&self) -> Vec3 {
        self.attitude.inverse() * self.omega
    }
    /// Compare with an earlier state of the same ship.
    pub fn since(&self, attitude: Quat, velocity: Vec3, omega: Vec3) -> Motion {
        let inverse = self.attitude.inverse();
        Motion {
            // Exact when nothing turns, so a still crew member stays still.
            turn: if attitude == self.attitude {
                Quat::IDENTITY
            } else {
                (inverse * attitude).normalize()
            },
            push: inverse * (self.velocity - velocity) * 20.,
            spin: (attitude.inverse() * omega, inverse * self.omega),
        }
    }
    /// Follow another point of the same rigid body, without disturbing it.
    pub fn track(&mut self, pivot: Vec3) {
        let arm = self.attitude * ((pivot - self.pivot) * 0.05);
        self.pos += arm;
        self.velocity += self.omega.cross(arm);
        self.pivot = pivot;
    }
    /// Turn stick movements into thrust from whatever the ship has.
    pub fn drive(&mut self, i: Input, rig: &mut Rig, dt: f32) {
        let turns = rig.authority.turn;
        let up = Vec3::new(turns[0], turns[2], turns[4]);
        let down = Vec3::new(turns[1], turns[3], turns[5]);
        let inverse = self.attitude.inverse();
        let push = self.translate(&i, |d| rig.reach(d), dt);
        // Pointing takes a working computer. Without one it is all by hand.
        let assisted = self.assisted() && rig.computer();
        let turn = if assisted {
            self.pending = Vec3::ZERO;
            self.steer(&i, up, down, dt)
        } else if i.brake {
            self.pending = Vec3::ZERO;
            -(inverse * self.omega) / dt
        } else {
            // Slow ships take a moment to follow the mouse, but do not forget it.
            self.pending += self.view * Vec3::new(-i.turn[1], -i.turn[0], i.roll * dt * 1.6);
            self.pending / dt
        };
        let turn = turn.clamp(-down, up);
        if push.length() < 1e-4 && turn.length() < 1e-4 {
            self.quiet += dt;
            let turn = if !assisted && self.quiet > 1. && rig.computer() {
                // Every axis slows to the weakest one, so the spin swings over
                // without losing speed on the way.
                let want = self.wobble() / dt;
                let limit = Vec3::select(want.cmplt(Vec3::ZERO), down, up);
                let most = (want.abs() / limit.max(Vec3::splat(1e-3))).max_element();
                want / most.max(1.)
            } else {
                Vec3::ZERO
            };
            if turn == Vec3::ZERO {
                rig.idle();
            } else {
                let (push, turn) = rig.fire(Vec3::ZERO, turn);
                self.velocity += self.attitude * push * dt;
                self.omega += self.attitude * turn * dt;
            }
            return;
        }
        self.quiet = 0.;
        self.hold = Vec3::ZERO;
        let (push, turn) = rig.fire(push, turn);
        self.velocity += self.attitude * push * dt;
        self.omega += self.attitude * turn * dt;
        if !i.brake && !assisted {
            // Spin from an engine that is off center stays on the books until
            // something can cancel it.
            self.pending = (self.pending - turn * dt).clamp(down * -0.4, up * 0.4);
        }
    }
    /// Change of spin that keeps a coasting ship from tumbling, in ship axes.
    /// Most ships flip over if left to spin nose over tail, so this is the way
    /// to the nearest axis that holds. Thrusters get it there and flywheels
    /// are enough to keep it there.
    fn wobble(&mut self) -> Vec3 {
        let spin = self.spin();
        if spin.length() < 0.5 {
            return Vec3::ZERO;
        }
        // Principal axis near the spin, by Rayleigh quotient iteration.
        // Starting from the last answer sticks to it when two are equally near.
        let mut axis = if self.hold.dot(spin).abs() > spin.length() * 0.4 {
            self.hold
        } else {
            spin.normalize()
        };
        for _ in 0..4 {
            let moment = axis.dot(self.inertia * axis) * 1.0001;
            let shifted = self.inertia - Mat3::from_diagonal(Vec3::splat(moment));
            axis = (shifted.inverse() * axis).normalize_or_zero();
        }
        let rate = spin.dot(axis);
        if !axis.is_finite() || rate.abs() < spin.length() * 0.4 {
            self.hold = Vec3::ZERO;
            return Vec3::ZERO;
        }
        self.hold = axis;
        // Aim for the same speed, or a long correction would wear the spin down.
        axis * spin.length() * rate.signum() - spin
    }
    /// Where it is once everything has moved on in this tick. What comes off it has to begin
    /// there, or a fast ship leaves it behind by as far as it goes in a tick.
    pub(crate) fn soon(&self, dt: f32) -> (Vec3, Quat) {
        match self.due {
            true => (self.pos + self.velocity * dt, (Quat::from_scaled_axis(self.omega * dt) * self.attitude).normalize()),
            false => (self.pos, self.attitude),
        }
    }
    /// Drift for one tick.
    pub fn coast(&mut self, dt: f32) {
        self.due = false;
        let turned = |w: Vec3, t: f32| (Quat::from_scaled_axis(w * t) * self.attitude).normalize();
        if self.inertia == Mat3::IDENTITY || self.omega == Vec3::ZERO {
            self.attitude = turned(self.omega, dt);
        } else {
            // Angular momentum is what stays constant. A long ship that spins
            // about an odd axis therefore tumbles.
            let inverse = self.inertia.inverse();
            let momentum = self.attitude * (self.inertia * (self.attitude.inverse() * self.omega));
            let spin = |q: Quat| q * (inverse * (q.inverse() * momentum));
            let half = turned(self.omega, dt * 0.5);
            self.attitude = turned(spin(half), dt);
            self.omega = spin(self.attitude);
        }
        self.pos += self.velocity * dt;
    }
}
