use crate::{ship::Device, sim::Sim};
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
pub struct Turret {
    pub pod: usize,
    pub pivot: Vec3,
    /// Orientation of the mount in the hull.
    pub base: Quat,
    pub yaw: f32,
    pub pitch: f32,
    pub cooldown: f32,
    pub pulse: f32,
}
impl Turret {
    pub fn new(pod: usize, pivot: Vec3, base: Quat) -> Self {
        Self {
            pod,
            pivot,
            base,
            yaw: 0.,
            pitch: 0.,
            cooldown: 0.,
            pulse: 0.,
        }
    }
    pub fn orientation(&self) -> Quat {
        self.base * Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch)
    }
}
impl Sim {
    pub fn fire(&mut self) {
        let Some(k) = self.gunner().filter(|&k| self.guns[k].cooldown <= 0.) else {
            return;
        };
        let pod = &self.ship.pods[self.guns[k].pod];
        let id = pod.spec.id;
        if !self.ship.live_at(Device::Rail, id)
            || self.ship.tripped
            || !self.ship.supply
            || !pod.connected
        {
            self.notify("RAIL  /  CHECK FEED AND BREAKER");
            return;
        }
        let dir = self.basis()[0];
        // Check the whole barrel path up to the outer glass.
        let seat = self.guns[k].pivot;
        let out = self.guns[k].base * Vec3::NEG_Z;
        let mut muzzle = self.pos;
        for i in 0..100 {
            let p = self.pos + dir * (i as f32 * 0.45);
            muzzle = p;
            if (p - seat).dot(out) > 32. {
                break;
            }
            if !matches!(self.hull.get(p.floor().as_ivec3()), 0 | 10) {
                self.notify("BARREL OBSTRUCTED");
                return;
            }
        }
        self.guns[k].cooldown = 1.8;
        self.guns[k].pulse = 0.65;
        let shot = pod.stats.get(crate::modules::Stat::Shot);
        // The stock gun has no stats of its own.
        let shot = if shot > 0. { shot } else { 16. };
        self.ship.set_load(Device::Rail, id, shot);
        self.ship.solve(0.);
        let arm = self.flight.attitude * ((self.pos - self.flight.pivot) * 0.05);
        let o = self.flight.pos + arm;
        let d = self.flight.attitude * dir;
        if self.design.is_some() {
            let f = &mut self.flight;
            // About what 0.16 m/s takes on a 60 T ship.
            let kick = d * -10.;
            let old = (f.attitude, f.velocity, f.omega);
            f.velocity += kick / self.mass.max(1.);
            let torque = f.attitude.inverse() * arm.cross(kick);
            f.omega += f.attitude * (f.inertia.inverse() * torque);
            let jolt = f.since(old.0, old.1, old.2);
            for i in self.items.iter_mut().filter(|i| i.slot.is_none()) {
                i.velocity = jolt.carry(i.pos - f.pivot, i.velocity, 0.).1;
            }
        } else {
            self.flight.velocity -= d * 0.16;
            self.flight.omega -= arm.cross(d) * 0.006;
        }
        // Nothing stops a gun from pointing at its own ship.
        if let Some(hit) = self.hull.pick(muzzle, dir) {
            let tough = self.ship.toughness(hit);
            self.hull
                .cut(hit, hit + dir * (70. / tough), 6. / tough.sqrt());
            self.hull.discard_undo();
            self.fracture();
            self.notify("YOU HIT YOUR OWN SHIP");
            return;
        }
        let mut nearest = None;
        let mut t = f32::INFINITY;
        for (j, p) in TARGETS.iter().enumerate() {
            let v = *p - o;
            let u = v.dot(d);
            if self.hits & (1 << j) == 0 && u > 0. && u < t && (v - u * d).length() < RADIUS {
                nearest = Some(j);
                t = u
            }
        }
        if let Some(j) = nearest {
            self.hits |= 1 << j;
            self.notify(format!("IMPACT   /   {} OF 5", self.hits.count_ones()));
        } else {
            self.notify("MISS  /  CYCLING")
        }
    }
}
