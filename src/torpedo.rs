//! Torpedoes with a camera in the nose. Everything here lives in world space,
//! in metres, and belongs to neither ship.
use crate::{
    ship::Device,
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Quat, Vec3};
/// Cruising speed relative to the launcher, and how hard the motor corrects.
const SPEED: f32 = 45.;
const PUSH: f32 = 30.;
/// Speed out of the tube.
const EJECT: f32 = 14.;
/// Seconds of motor, and until it blows itself up.
pub const MOTOR: f32 = 10.;
const LIFE: f32 = 14.;
/// Seconds before the warhead is live.
pub const ARM: f32 = 0.7;
/// Radians per second.
const TURN: f32 = 1.5;
/// Range of point defense, in metres.
pub const GUARD: f32 = 90.;
/// It covers a cone 60 degrees to every side of straight up. This is the cosine.
pub const COVER: f32 = 0.5;
/// Seconds between launches.
const RELOAD: f32 = 4.;
/// The nose fuse sets it off this far short of a hull, in cells, so that the
/// fragments spread out before they arrive.
const FUSE: f32 = 60.;
/// The blast itself only dents what it touches. Radius and depth in cells.
const CRATER: f32 = 6.;
const DEPTH: f32 = 6.;
const FRAGS: usize = 260;
/// Hole left by one fragment. Enough for a plain wall, but not for armor.
const FRAG_DEPTH: f32 = 9.;
const FRAG_RADIUS: f32 = 2.;
/// Share of a torso that a fragment takes, and a splinter off a wall.
const SHARD: f32 = 0.4;
const SPLINTER: f32 = 0.16;
/// Most torpedoes one ship can have in flight. The shader has room for two ships.
pub const SALVO: usize = 4;
/// Drawn like a piece of debris. Width, height and length in cells.
pub const SIZE: IVec3 = IVec3::new(5, 5, 26);
pub fn model() -> Vec<u8> {
    let mut out = vec![0; (SIZE.x * SIZE.y * SIZE.z) as usize];
    for z in 0..SIZE.z {
        for y in -2i32..=2 {
            for x in -2i32..=2 {
                let r = x * x + y * y;
                let fin = z > 21 && (x == 0 || y == 0);
                let wide = if z < 2 { 1 } else { 5 };
                if r > wide && !fin {
                    continue;
                }
                let m = match z {
                    0 => 8,
                    3..=5 => 5,
                    25 if r <= 1 => 13,
                    20 => 4,
                    _ => 1,
                };
                out[(x + 2 + 5 * (y + 2 + 5 * z)) as usize] = m;
            }
        }
    }
    out.resize(out.len().next_multiple_of(4), 0);
    out
}
pub struct Torpedo {
    /// Tells the sensors which one this is.
    pub id: u32,
    pub pos: Vec3,
    pub velocity: Vec3,
    pub rotation: Quat,
    /// Where the operator points it. The nose follows at a limited rate.
    pub aim: Quat,
    pub age: f32,
    /// Someone is watching through the camera.
    pub guided: bool,
    /// Crew member who fired it.
    pub operator: usize,
    /// Slot of the ship that fired it.
    pub owner: usize,
    /// Velocity of the launcher, which speed is measured from.
    pub base: Vec3,
}
pub struct Frag {
    pub pos: Vec3,
    pub velocity: Vec3,
    pub life: f32,
    /// Walls it can still go through.
    pub punch: u8,
    /// Off the inside of a wall. It hurts people but no hull.
    pub splinter: bool,
    /// Whose doing it is.
    pub(crate) by: usize,
}
/// Short-lived light: fireballs and gun tracers.
pub struct Flash {
    pub a: Vec3,
    pub b: Vec3,
    pub age: f32,
    pub life: f32,
    /// Radius at the end, in metres.
    pub size: f32,
    pub hot: bool,
}
#[derive(Default)]
pub struct Ordnance {
    pub torpedoes: Vec<Torpedo>,
    pub frags: Vec<Frag>,
    pub flashes: Vec<Flash>,
    pub shots: Vec<crate::gunnery::Shot>,
    fired: u32,
}
impl Ordnance {
    /// Everything in flight is gone. The numbers go on.
    pub(crate) fn clear(&mut self) {
        *self = Self {
            fired: self.fired,
            ..Default::default()
        };
    }
    /// A new number for each thing fired.
    pub(crate) fn roll(&mut self) -> u32 {
        self.fired = self.fired.wrapping_add(1);
        self.fired
    }
}
/// Repeatable noise, 0 to 1.
pub fn noise(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e3779b9);
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb352d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846ca68b);
    (x ^ (x >> 16)) as f32 / u32::MAX as f32
}
/// How far point defense can shoot in a direction before its own hull is in the
/// way, in cells.
pub fn open(hull: &crate::Volume, muzzle: Vec3, way: Vec3) -> f32 {
    let far = GUARD * 20.;
    let hit = hull.pick_within(muzzle, way, far);
    hit.map_or(far, |at| at.distance(muzzle))
}
impl Sim {
    /// Cells of the current ship for a point in space.
    pub fn local(&self, p: Vec3) -> Vec3 {
        let f = &self.flight;
        f.pivot + f.attitude.inverse() * (p - f.pos) * 20.
    }
    pub fn global(&self, p: Vec3) -> Vec3 {
        let f = &self.flight;
        f.pos + f.attitude * ((p - f.pivot) * 0.05)
    }
    /// The torpedo on the operator's screen.
    pub fn guiding(&self) -> Option<&Torpedo> {
        self.ordnance.torpedoes.iter().find(|t| self.riding(t))
    }
    /// Whether the crew is looking through the camera of this one.
    pub fn riding(&self, t: &Torpedo) -> bool {
        t.guided && t.operator == self.id
    }
    /// Stop steering. The torpedo flies on by itself.
    pub fn cut_link(&mut self) {
        let id = self.id;
        let mine = |t: &&mut Torpedo| t.operator == id;
        for t in self.ordnance.torpedoes.iter_mut().filter(mine) {
            t.guided = false;
        }
    }
    /// Eye position and view for drawing, in cells of the current ship.
    pub fn eye(&self) -> (Vec3, Quat) {
        if let Some(view) = self.outside() {
            return view;
        }
        // With screens the television picture is on one of those.
        let nose = self.nose().filter(|_| !self.on_screens());
        nose.unwrap_or((self.pos, self.head))
    }
    /// The view from the torpedo being steered.
    pub fn nose(&self) -> Option<(Vec3, Quat)> {
        let t = self.guiding()?;
        Some((
            self.local(t.pos + t.rotation * Vec3::NEG_Z * 0.7),
            self.flight.attitude.inverse() * t.rotation,
        ))
    }
    pub(crate) fn steer(&mut self, turn: [f32; 2]) {
        let id = self.id;
        let mut all = self.ordnance.torpedoes.iter_mut();
        if let Some(t) = all.find(|t| t.guided && t.operator == id) {
            let aim = t.aim * Quat::from_rotation_y(-turn[0]) * Quat::from_rotation_x(-turn[1]);
            // The aim may lead the nose by this much, so it never runs away.
            let lead = t.rotation.angle_between(aim);
            t.aim = if lead > 0.4 {
                t.rotation.slerp(aim, 0.4 / lead)
            } else {
                aim
            }
            .normalize();
        }
    }
    pub(crate) fn launch(&mut self, k: usize) {
        if let Some(i) = self.ordnance.torpedoes.iter().position(|t| self.riding(t)) {
            if self.ordnance.torpedoes[i].age < ARM {
                self.notify("NOT ARMED YET");
            } else {
                self.detonate(i);
            }
            return;
        }
        let g = &self.guns[k];
        if g.cooldown > 0. {
            return;
        }
        let pod = &self.ship.pods[g.pod];
        if !self.ship.live_at(Device::Tube, pod.spec.id) {
            self.notify("TORPEDO  /  CHECK FEED AND BREAKER");
            return;
        }
        if pod.rounds < 1. {
            self.notify(if pod.loading > 0. {
                "LOADING A TORPEDO"
            } else {
                if g.outside {
                    "TUBES EMPTY  /  LOAD TORPEDOES BY HAND AT THE PORT"
                } else {
                    "TUBES EMPTY  /  NO TORPEDOES IN A MAGAZINE"
                }
            });
            return;
        }
        let own = |t: &&Torpedo| t.owner == self.slot;
        if self.ordnance.torpedoes.iter().filter(own).count() >= SALVO {
            self.notify("TOO MANY TORPEDOES IN FLIGHT");
            return;
        }
        let side = if (pod.rounds as i32) % 2 == 0 {
            1.
        } else {
            -1.
        };
        // Tubes on the hull turn with the sight. Those in a room are fixed.
        let (base, tube) = if g.outside {
            (g.orientation(), Vec3::new(7. * side, -4., -46.))
        } else {
            (g.base, Vec3::new(15.5 * side, -4., -60.))
        };
        let start = g.pivot + base * tube;
        let out = base * Vec3::NEG_Z;
        let clear = !self.hull.solid_at(start, 3.6)
            && self.hull.pick_within(start, out, 60.).is_none()
            && !self.others_block(&self.links(), start);
        if !clear {
            self.notify("TUBE OBSTRUCTED");
            return;
        }
        let aim = g.orientation();
        self.guns[k].cooldown = RELOAD;
        let pod = self.guns[k].pod;
        self.ship.pods[pod].rounds -= 1.;
        let pos = self.global(start);
        let own = self.drift(pos);
        let f = &self.flight;
        self.ordnance.torpedoes.push(Torpedo {
            id: crate::track::serial(),
            pos,
            velocity: own + f.attitude * out * EJECT,
            rotation: (f.attitude * base).normalize(),
            aim: (f.attitude * aim).normalize(),
            age: 0.,
            guided: true,
            operator: self.id,
            owner: self.slot,
            base: own,
        });
        let kick = f.attitude * out * -3.;
        self.shove(pos, kick);
        self.notify("TORPEDO AWAY   /   MOUSE STEERS   /   CLICK DETONATES");
    }
    pub(crate) fn step_ordnance(&mut self) {
        for f in &mut self.ordnance.flashes {
            f.age += DT;
        }
        self.ordnance.flashes.retain(|f| f.age < f.life);
        self.step_shots();
        self.step_charges();
        let mut i = 0;
        while i < self.ordnance.torpedoes.len() {
            let t = &mut self.ordnance.torpedoes[i];
            t.age += DT;
            let lead = t.rotation.angle_between(t.aim);
            t.rotation = if lead > TURN * DT {
                t.rotation.slerp(t.aim, TURN * DT / lead).normalize()
            } else {
                t.aim
            };
            if t.age < MOTOR {
                let goal = t.base + t.rotation * Vec3::NEG_Z * SPEED;
                t.velocity += (goal - t.velocity).clamp_length_max(PUSH * DT);
            }
            let (from, to) = (t.pos, t.pos + t.velocity * DT);
            let (age, nose) = (t.age, t.rotation * Vec3::NEG_Z * 0.65);
            let (a, b) = (self.local(from), self.local(to + nose));
            let way = b - a;
            let hit = self.strike(a, way.normalize_or_zero(), way.length());
            let short = age >= ARM && self.strike(b, way.normalize_or_zero(), FUSE).is_some();
            let bump = self.debris.blocks(&self.flight, self.local(to), 3.);
            if hit.is_none() && !short && !bump && age < LIFE {
                self.ordnance.torpedoes[i].pos = to;
                i += 1;
                continue;
            }
            if let Some(h) = hit {
                let at = a + way.normalize_or_zero() * (h.range - 1.).max(0.);
                self.ordnance.torpedoes[i].pos = self.global(at);
            }
            if age < ARM {
                let t = self.ordnance.torpedoes.swap_remove(i);
                self.tell(t.operator, "DUD   /   HIT SOMETHING BEFORE ARMING");
            } else {
                self.detonate(i);
            }
        }
        self.step_frags();
    }
    /// Blow up a torpedo where it is.
    pub fn detonate(&mut self, i: usize) {
        let t = self.ordnance.torpedoes.swap_remove(i);
        let ahead = t.rotation * Vec3::NEG_Z;
        for (life, size, hot) in [(0.7, 3.2, true), (0.22, 6., false)] {
            self.ordnance.flashes.push(Flash {
                a: t.pos,
                b: t.pos,
                age: 0.,
                life,
                size,
                hot,
            });
        }
        let seed = self.ordnance.roll().wrapping_mul(4096);
        for n in 0..FRAGS {
            let r = |k: u32| noise(seed + n as u32 * 4 + k);
            let z = 1. - 2. * (n as f32 + r(0)) / FRAGS as f32;
            let a = n as f32 * 2.399963 + r(1);
            let ring = (1. - z * z).max(0.).sqrt();
            let mut d = Vec3::new(ring * crate::maths::cos(a), ring * crate::maths::sin(a), z);
            // Most of the case is thrown forward in a wide cone.
            if n % 4 != 0 {
                d = (d + ahead * 0.9).normalize_or(ahead);
            }
            self.ordnance.frags.push(Frag {
                pos: t.pos,
                velocity: t.velocity + d * (130. + 110. * r(2)),
                life: 0.7 + 0.2 * r(3),
                punch: 1 + (2. * r(3)) as u8,
                splinter: false,
                by: t.operator,
            });
        }
        self.doer = t.operator;
        self.concuss(self.local(t.pos), 45., 1.4, "A TORPEDO");
        self.blast(t.pos, ahead);
        self.visit_all(|s| s.blast(t.pos, ahead));
        self.doer = 0;
        let nose = self.flight.attitude.inverse() * ahead;
        let struck = self.strike(self.local(t.pos), nose, FUSE * 1.5).is_some();
        for b in &mut self.debris.bodies {
            let to = b.pos - t.pos;
            b.velocity += to.normalize_or_zero() * 6. / (1. + to.length_squared() * 0.1);
        }
        self.each_crew(|s| {
            if s.mode != Mode::Suit {
                return;
            }
            let to = s.pos - s.local(t.pos);
            let sheltered = s
                .strike(s.pos, -to.normalize_or_zero(), to.length())
                .is_some();
            if !sheltered {
                s.velocity += to.normalize_or_zero() * 400. / (1. + to.length() * 0.01);
            }
        });
        self.tell(
            t.operator,
            if struck {
                "TORPEDO HIT"
            } else {
                "TORPEDO DETONATED"
            },
        );
    }
    /// What a warhead does to this ship directly.
    pub(crate) fn blast(&mut self, at: Vec3, ahead: Vec3) {
        let p = self.local(at);
        if !self.stone && self.hull.solid_at(p, CRATER) {
            let d = self.flight.attitude.inverse() * ahead;
            let probe = self.hull.pick_within(p, d, CRATER).unwrap_or(p);
            let tough = self.ship.toughness(probe);
            self.gouge(p, p + d * (DEPTH / tough), CRATER / tough.sqrt());
            self.crack();
        }
        let to = self.flight.pos - at;
        let kick = 25. / (1. + to.length_squared() * 0.01);
        self.shove(at, to.normalize_or(ahead) * kick);
        for i in self.items.iter_mut().filter(|i| i.slot.is_none()) {
            let to = i.pos - p;
            i.velocity += to.normalize_or_zero() * 200. / (1. + to.length_squared() * 0.0006);
        }
    }
    /// Shot to pieces before it could go off.
    pub(crate) fn shoot_down(&mut self, i: usize) {
        let t = self.ordnance.torpedoes.swap_remove(i);
        self.ordnance.flashes.push(Flash {
            a: t.pos,
            b: t.pos,
            age: 0.,
            life: 0.5,
            size: 1.6,
            hot: true,
        });
        self.each_crew(|s| s.notify("TORPEDO SHOT DOWN"));
    }
    fn step_frags(&mut self) {
        let mut frags = std::mem::take(&mut self.ordnance.frags);
        if frags.is_empty() {
            return;
        }
        let folk = self.folk();
        frags.retain_mut(|f| {
            self.doer = f.by;
            f.life -= DT;
            let a = self.local(f.pos);
            f.pos += f.velocity * DT;
            let b = self.local(f.pos);
            let way = b - a;
            let hit = self.strike(a, way.normalize_or_zero(), way.length());
            let far = hit.map_or(1., |h| h.range / way.length().max(1e-3));
            // Drones are small, but in the open there is no cover.
            let from = f.pos - f.velocity * DT;
            if self.hit_drone(from, f.pos, if f.splinter { (3., 0.8) } else { (8., 1.8) }) {
                return false;
            }
            let near = folk
                .iter()
                .filter_map(|(id, body)| body.meet(a, b, 0.5).map(|(p, t)| (*id, p, t)))
                .min_by(|x, y| x.2.total_cmp(&y.2));
            if let Some((id, part, _)) = near.filter(|n| n.2 <= far) {
                let harm = if f.splinter { SPLINTER } else { SHARD };
                self.wound(id, part, harm, true, "SHRAPNEL");
                return false;
            }
            let Some(h) = hit else { return f.life > 0. };
            if f.splinter {
                return false;
            }
            if self.stony(h.ship) {
                return false;
            }
            let end = self.aboard(h.ship, |s| {
                let tough = s.ship.toughness(h.at);
                let end = h.at + h.dir * (FRAG_DEPTH / tough);
                s.gouge(h.at, end, FRAG_RADIUS / tough.sqrt());
                s.crack();
                let inner = end + h.dir * 2.;
                if s.indoors(inner) && !s.indoors(h.at - h.dir * 2.) {
                    s.spall(inner, h.dir, 1);
                }
                s.global(end)
            });
            f.pos = end;
            f.punch -= 1;
            f.punch > 0
        });
        self.doer = 0;
        // Splinters that came off while the others flew.
        frags.append(&mut self.ordnance.frags);
        self.ordnance.frags = frags;
    }
    /// Which torpedo point defense on this ship would go for: one that the
    /// fewest others have taken, of those the one it is on, or else the closest.
    pub(crate) fn threat(
        &self,
        muzzle: Vec3,
        normal: Vec3,
        now: Option<u32>,
        taken: &[u32],
    ) -> Option<usize> {
        let rank = |i: usize| {
            let id = self.ordnance.torpedoes[i].id;
            let others = taken.iter().filter(|t| **t == id).count();
            2 * others + (now != Some(id)) as usize
        };
        self.ordnance
            .torpedoes
            .iter()
            .enumerate()
            .filter(|(_, t)| !self.sided_with(t.owner))
            .map(|(i, t)| (i, self.local(t.pos) - muzzle))
            .filter(|(_, to)| {
                let (far, d) = (to.length(), to.normalize_or_zero());
                far < GUARD * 20. && d.dot(normal) > COVER && open(&self.hull, muzzle, d) >= far
            })
            .min_by(|a, b| {
                let near = a.1.length().total_cmp(&b.1.length());
                rank(a.0).cmp(&rank(b.0)).then(near)
            })
            .map(|(i, _)| i)
    }
}
