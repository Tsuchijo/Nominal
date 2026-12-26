//! Ship dynamics in metres, seconds and radians. The cabin stays in local cell space.
use glam::{Quat, Vec3};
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
}
pub struct Flight {
    pub pos: Vec3,
    pub velocity: Vec3,
    pub attitude: Quat,
    /// Inertial angular velocity in world radians/second.
    pub omega: Vec3,
    pub passed: usize,
    /// Point in cell space that sits at `pos`.
    pub pivot: Vec3,
    /// Linear and angular authority relative to the stock ship.
    pub thrust: f32,
    pub agility: f32,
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
            thrust: 1.,
            agility: 1.,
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
                * Vec3::new(1.05, 0.95, 1.65)
                * self.agility;
            if i.brake {
                self.omega -= self.omega.clamp_length_max(1.45 * dt * self.agility);
            } else {
                self.omega += self.attitude * torque;
            }
            let accel = if boost { 9. } else { 3.6 } * self.thrust;
            if i.brake {
                self.velocity -= self.velocity.clamp_length_max(accel * dt * 1.6);
            } else {
                self.velocity += self.attitude * i.axes.clamp_length_max(1.) * accel * dt;
            }
        }
        self.attitude = (Quat::from_scaled_axis(self.omega * dt) * self.attitude).normalize();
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
