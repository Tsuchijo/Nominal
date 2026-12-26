//! Ship dynamics in metres, seconds and radians. The cabin stays in local cell space.
use crate::thrust::Rig;
use glam::{Mat3, Quat, Vec3};
pub const GATES: [Vec3; 4] = [
    Vec3::new(0., 0., -85.),
    Vec3::new(44., 15., -194.),
    Vec3::new(-24., -12., -348.),
    Vec3::new(0., 0., -530.),
];
pub const APERTURE: f32 = 13.;
#[derive(Default, Clone, Copy)]
pub struct Input {
    pub axes: Vec3,
    pub roll: f32,
    pub turn: [f32; 2],
    pub brake: bool,
    pub fast: bool,
    /// Held down to use a tool that keeps running.
    pub trigger: bool,
}
pub struct Flight {
    pub pos: Vec3,
    pub velocity: Vec3,
    pub attitude: Quat,
    /// Inertial angular velocity in world radians/second.
    pub omega: Vec3,
    pub passed: usize,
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
}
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
}
impl Default for Flight {
    fn default() -> Self {
        Self {
            pos: Vec3::ZERO,
            velocity: Vec3::ZERO,
            attitude: Quat::IDENTITY,
            omega: Vec3::ZERO,
            passed: 0,
            pivot: crate::sim::MID,
            inertia: Mat3::IDENTITY,
            pending: Vec3::ZERO,
            quiet: 0.,
            hold: Vec3::ZERO,
        }
    }
}
impl Flight {
    pub fn goal(&self) -> Option<Vec3> {
        GATES.get(self.passed).copied()
    }
    pub fn advance(&mut self, i: Input, engine: bool, boost: bool, dt: f32) -> bool {
        if engine {
            // Body-axis torque. The long hull rolls faster than it pitches or yaws.
            let torque = Vec3::new(-i.turn[1], -i.turn[0], i.roll * dt).clamp_length_max(2. * dt)
                * Vec3::new(1.05, 0.95, 1.65);
            if i.brake {
                self.omega -= self.omega.clamp_length_max(1.45 * dt);
            } else {
                self.omega += self.attitude * torque;
            }
            let accel = if boost { 9. } else { 3.6 };
            if i.brake {
                self.velocity -= self.velocity.clamp_length_max(accel * dt * 1.6);
            } else {
                self.velocity += self.attitude * i.axes.clamp_length_max(1.) * accel * dt;
            }
        }
        self.coast(dt)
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
        let (push, turn) = if i.brake {
            self.pending = Vec3::ZERO;
            let v = inverse * self.velocity;
            let d = -v.normalize_or_zero();
            (
                d * (v.length() / dt).min(rig.reach(d)),
                -(inverse * self.omega) / dt,
            )
        } else {
            // Slow ships take a moment to follow the mouse, but do not forget it.
            self.pending += Vec3::new(-i.turn[1], -i.turn[0], i.roll * dt * 1.6);
            let stick = i.axes.clamp_length_max(1.);
            (
                stick * rig.reach(stick.normalize_or_zero()),
                self.pending / dt,
            )
        };
        let turn = turn.clamp(-down, up);
        if push.length() < 1e-4 && turn.length() < 1e-4 {
            self.quiet += dt;
            let turn = if self.quiet > 1. && rig.computer() {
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
        if !i.brake {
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
    /// Drift for one tick. True when a beacon gate is cleared.
    pub fn coast(&mut self, dt: f32) -> bool {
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
        let old = self.pos;
        self.pos += self.velocity * dt;
        if let Some(g) = self.goal() {
            if old.z > g.z && self.pos.z <= g.z {
                let collision = old.lerp(self.pos, (old.z - g.z) / (old.z - self.pos.z));
                if collision.distance(g) < APERTURE {
                    self.passed += 1;
                    return true;
                }
            }
        }
        false
    }
}
