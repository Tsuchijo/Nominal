//! Decides which engines, thrusters and flywheels to fire. Each is a push at a
//! place, so each gives the ship some mix of force and torque. Nothing here
//! knows what a main engine is for.
use glam::{Mat3, Vec3};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Engine,
    Thruster,
    Wheel,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Nozzle {
    pub pod: usize,
    pub kind: Kind,
    /// Full thrust in kN, in ship axes.
    pub force: Vec3,
    /// Torque about the center of mass at full thrust, in kN m.
    pub torque: Vec3,
}
/// What the ship can do in each of its twelve ways to move, in the order
/// +X, -X, +Y, -Y, +Z, -Z. Turning about +X, +Y and +Z is pitching up, yawing
/// left and rolling left.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Authority {
    /// Metres per second squared.
    pub push: [f32; 6],
    /// Radians per second squared.
    pub turn: [f32; 6],
    /// Spin that pushing causes and nothing cancels, in radians per second squared.
    pub drift: [f32; 6],
}
impl Authority {
    pub fn forward(&self) -> f32 {
        self.push[5]
    }
    /// The weakest direction decides whether a ship can stop and strafe.
    pub fn weakest_push(&self) -> f32 {
        self.push.iter().copied().fold(f32::INFINITY, f32::min)
    }
    pub fn weakest_turn(&self) -> f32 {
        self.turn.iter().copied().fold(f32::INFINITY, f32::min)
    }
}
pub fn way(k: usize) -> Vec3 {
    Vec3::AXES[k / 2] * if k % 2 == 0 { 1. } else { -1. }
}
/// Turning error of 1 rad/s2 matters as much as this many m/s2.
const LEVER: f32 = 8.;
/// Fastest turn a flight computer asks for, however light the ship.
const NIMBLE: f32 = 2.1;
struct Column {
    effect: [f32; 6],
    square: f32,
    /// Keeps thrusters from fighting each other, and prefers engines and wheels.
    price: f32,
}
#[derive(Default)]
pub struct Rig {
    pub nozzles: Vec<Nozzle>,
    pub throttle: Vec<f32>,
    pub authority: Authority,
    columns: Vec<Column>,
    /// Mass when the authority was last worked out.
    rated: f32,
}
fn join(push: Vec3, turn: Vec3) -> [f32; 6] {
    let t = turn * LEVER;
    [push.x, push.y, push.z, t.x, t.y, t.z]
}
fn dot(a: &[f32; 6], b: &[f32; 6]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
impl Rig {
    pub fn update(&mut self, nozzles: Vec<Nozzle>, mass: f32, inertia: Mat3) {
        let inverse = inertia.inverse();
        let same = self.nozzles.len() == nozzles.len()
            && self
                .nozzles
                .iter()
                .zip(&nozzles)
                .all(|(a, b)| a.pod == b.pod && a.force == b.force)
            && (mass - self.rated).abs() < self.rated * 0.01;
        self.columns = nozzles
            .iter()
            .map(|n| {
                let effect = join(n.force / mass, inverse * n.torque);
                let square = dot(&effect, &effect).max(1e-12);
                let price = match n.kind {
                    Kind::Wheel => 0.0005,
                    Kind::Engine => 0.004,
                    Kind::Thruster => 0.01,
                };
                Column {
                    effect,
                    square,
                    price: price * square.sqrt(),
                }
            })
            .collect();
        self.nozzles = nozzles;
        if !same {
            self.throttle = vec![0.; self.nozzles.len()];
            self.rated = mass;
            self.rate();
        }
    }
    fn rate(&mut self) {
        let mut a = Authority::default();
        for k in 0..6 {
            let d = way(k);
            let want = join(d * self.reach(d), Vec3::ZERO);
            let (push, turn) = self.effect(&self.solve(want, None, 80));
            a.push[k] = push.dot(d).max(0.);
            a.drift[k] = turn.length();
            let most: f32 = self
                .columns
                .iter()
                .map(|c| (Vec3::from_slice(&c.effect[3..]).dot(d) / LEVER).max(0.))
                .sum();
            let want = join(Vec3::ZERO, d * most.min(NIMBLE));
            let (_, turn) = self.effect(&self.solve(want, None, 80));
            a.turn[k] = turn.dot(d).max(0.);
        }
        self.authority = a;
    }
    /// Acceleration to ask for along `d`. The stronger of engines and thrusters
    /// sets it, so small thrusters do not burn fuel alongside a main engine.
    pub fn reach(&self, d: Vec3) -> f32 {
        let sum = |kind| -> f32 {
            self.nozzles
                .iter()
                .zip(&self.columns)
                .filter(|(n, _)| n.kind == kind)
                .map(|(_, c)| Vec3::from_slice(&c.effect).dot(d).max(0.))
                .sum()
        };
        sum(Kind::Engine).max(sum(Kind::Thruster))
    }
    /// Throttles, 0 to 1, that come closest to the wanted acceleration.
    /// Bounded least squares, one nozzle at a time.
    fn solve(&self, want: [f32; 6], start: Option<&[f32]>, sweeps: usize) -> Vec<f32> {
        let mut u = start.map_or_else(|| vec![0.; self.columns.len()], <[f32]>::to_vec);
        let mut left = want;
        for (c, u) in self.columns.iter().zip(&u) {
            for k in 0..6 {
                left[k] -= c.effect[k] * u;
            }
        }
        for _ in 0..sweeps {
            let mut moved = 0f32;
            for (c, u) in self.columns.iter().zip(&mut u) {
                let next = (*u + (dot(&c.effect, &left) - c.price) / c.square).clamp(0., 1.);
                let step = next - *u;
                if step != 0. {
                    *u = next;
                    moved = moved.max(step.abs());
                    for k in 0..6 {
                        left[k] -= c.effect[k] * step;
                    }
                }
            }
            if moved < 1e-5 {
                break;
            }
        }
        u
    }
    fn effect(&self, throttle: &[f32]) -> (Vec3, Vec3) {
        let mut sum = [0.; 6];
        for (c, u) in self.columns.iter().zip(throttle) {
            for k in 0..6 {
                sum[k] += c.effect[k] * u;
            }
        }
        (Vec3::from_slice(&sum), Vec3::from_slice(&sum[3..]) / LEVER)
    }
    /// Fire for one tick. Returns the acceleration and turn that result.
    pub fn fire(&mut self, push: Vec3, turn: Vec3) -> (Vec3, Vec3) {
        self.throttle = self.solve(join(push, turn), Some(&self.throttle), 24);
        self.effect(&self.throttle)
    }
    /// Whether a bridge is working. Its flywheels come and go with it.
    pub fn computer(&self) -> bool {
        self.nozzles.iter().any(|n| n.kind == Kind::Wheel)
    }
    pub fn idle(&mut self) {
        self.throttle.fill(0.);
    }
    /// How hard a pod is working. A cluster pushing two ways at once counts twice.
    pub fn work(&self, pod: usize) -> f32 {
        self.nozzles
            .iter()
            .zip(&self.throttle)
            .filter(|(n, _)| n.pod == pod)
            .map(|(_, u)| u)
            .sum()
    }
    /// Ways a pod can push and turn the ship, as in `Authority`. Torque counts
    /// when its lever arm is half a metre or more.
    pub fn gives(&self, pod: usize) -> ([bool; 6], [bool; 6]) {
        let mut out = ([false; 6], [false; 6]);
        for n in self.nozzles.iter().filter(|n| n.pod == pod) {
            let f = n.force.length();
            for k in 0..6 {
                out.0[k] |= f > 0. && n.force.dot(way(k)) > f * 0.5;
                out.1[k] |= n.torque.dot(way(k)) > f.max(1.) * 0.5;
            }
        }
        out
    }
}
