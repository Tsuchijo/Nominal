use crate::{
    ship::{Device, Role},
    sim::{Mode, Sim, MID},
};
use glam::{Quat, Vec3};
pub const SEAT: Vec3 = Vec3::new(213., 66., 150.);
pub const TARGETS: [Vec3; 5] = [
    Vec3::new(50., 0.1, -0.5),
    Vec3::new(65., 11., 22.),
    Vec3::new(80., -10., -28.),
    Vec3::new(95., 21., -20.),
    Vec3::new(120., -19., 53.),
];
pub const RADIUS: f32 = 3.;
#[derive(Default)]
pub struct Turret {
    pub yaw: f32,
    pub pitch: f32,
    pub cooldown: f32,
    pub pulse: f32,
    pub hits: u32,
}
impl Turret {
    pub fn orientation(&self) -> Quat {
        Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2 + self.yaw)
            * Quat::from_rotation_x(self.pitch)
    }
}
impl Sim {
    pub fn fire(&mut self) {
        if self.mode != Mode::Console(Role::Weapons) || self.gun.cooldown > 0. {
            return;
        }
        if !self.ship.live(Device::Rail)
            || self.ship.tripped
            || !self.ship.supply
            || !self.ship.pod(Role::Weapons).connected
        {
            self.notify("RAIL  /  CHECK FEED AND BREAKER");
            return;
        }
        let dir = self.basis()[0];
        // Check the whole barrel path up to the outer glass.
        for i in 0..100 {
            let p = self.pos + dir * (i as f32 * 0.45);
            if p.x > 245. {
                break;
            }
            if !matches!(self.hull.get(p.floor().as_ivec3()), 0 | 10) {
                self.notify("BARREL OBSTRUCTED");
                return;
            }
        }
        self.gun.cooldown = 1.8;
        self.gun.pulse = 0.65;
        self.ship
            .circuits
            .iter_mut()
            .find(|c| c.device == Device::Rail)
            .unwrap()
            .mw = 16.;
        self.ship.solve(0.);
        let arm = self.flight.attitude * ((self.pos - MID) * 0.05);
        let o = self.flight.pos + arm;
        let d = self.flight.attitude * dir;
        self.flight.velocity -= d * 0.16;
        self.flight.omega -= arm.cross(d) * 0.006;
        let mut nearest = None;
        let mut t = f32::INFINITY;
        for (j, p) in TARGETS.iter().enumerate() {
            let v = *p - o;
            let u = v.dot(d);
            if self.gun.hits & (1 << j) == 0 && u > 0. && u < t && (v - u * d).length() < RADIUS {
                nearest = Some(j);
                t = u
            }
        }
        if let Some(j) = nearest {
            self.gun.hits |= 1 << j;
            self.notify(format!("IMPACT   /   {} OF 5", self.gun.hits.count_ones()));
        } else {
            self.notify("MISS  /  CYCLING")
        }
    }
}
