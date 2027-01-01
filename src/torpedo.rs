//! Torpedoes with a camera in the nose. Everything here lives in world space,
//! in metres, and belongs to neither ship.
use crate::{
    body::Part,
    encounter::part_of,
    ship::Device,
    sim::{Mode, Sim, DT},
    tune::*,
};
use glam::{IVec3, Quat, Vec3};
/// Point defense covers a cone 60 degrees to every side of straight up. This is the cosine.
pub const COVER: f32 = 0.26;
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
    /// From artillery: no motor, no camera, and it flies straight on.
    pub shell: bool,
}
impl Torpedo {
    pub fn name(&self) -> &'static str {
        if self.shell {
            "SHELL"
        } else {
            "TORPEDO"
        }
    }
    /// How far off point defense goes for it, in metres.
    pub fn seen_from(&self) -> f32 {
        if self.shell {
            HEAVY_GUARD_RANGE.get()
        } else {
            GUARD_RANGE.get()
        }
    }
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
    /// How deep and how wide a hole it makes, in cells of plain hull.
    pub(crate) bite: (f32, f32),
    /// What it does to people, and how close it has to pass them.
    pub(crate) harm: f32,
    pub(crate) swath: f32,
}
/// A line of light for a short time, such as a laser. What goes off is in burst.rs.
pub struct Flash {
    pub a: Vec3,
    pub b: Vec3,
    pub age: f32,
    pub life: f32,
    /// How thick it is, in metres.
    pub size: f32,
    /// The module it is from.
    pub by: &'static str,
}
#[derive(Default)]
pub struct Ordnance {
    pub torpedoes: Vec<Torpedo>,
    pub frags: Vec<Frag>,
    pub flashes: Vec<Flash>,
    pub shots: Vec<crate::gunnery::Shot>,
    pub bursts: crate::burst::Bursts,
    pub(crate) fuses: Vec<crate::cookoff::Fuse>,
    pub dins: crate::din::Dins,
    pub scores: crate::hits::Scores,
    /// Fragments have had their move in this tick, and the ships have not.
    pub(crate) moved: bool,
    fired: u32,
}
impl Ordnance {
    /// Everything in flight is gone. The numbers go on.
    pub(crate) fn clear(&mut self) {
        *self = Self {
            fired: self.fired,
            bursts: std::mem::take(&mut self.bursts),
            dins: std::mem::take(&mut self.dins),
            scores: std::mem::take(&mut self.scores),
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
    let far = GUARD_RANGE.get() * 20.;
    let hit = hull.pick_within(muzzle, way, far);
    hit.map_or(far, |at| at.distance(muzzle))
}
/// Tonnes. What a fragment pushes loose pieces with.
const FRAG_MASS: f32 = 0.0004;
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
        if let Some(view) = self.onlook_view().filter(|_| self.flying_free()) {
            return view;
        }
        // With screens the television picture is on one of those.
        let nose = self.nose().filter(|_| !self.on_screens());
        nose.or_else(|| self.onlook_view()).unwrap_or((self.viewpoint(), self.head))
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
            if self.ordnance.torpedoes[i].age < TORPEDO_ARM.get() {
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
                    "TUBES EMPTY  /  NO TORPEDOES ON THE SHELVES"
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
        self.count_shot();
        self.guns[k].cooldown = TORPEDO_RELOAD.get();
        let pod = self.guns[k].pod;
        self.ship.pods[pod].rounds -= 1.;
        let pos = self.global(start);
        let own = self.drift(pos);
        let f = &self.flight;
        self.ordnance.torpedoes.push(Torpedo {
            id: crate::track::serial(),
            pos,
            velocity: own + f.attitude * out * TORPEDO_EJECT.get(),
            rotation: (f.attitude * base).normalize(),
            aim: (f.attitude * aim).normalize(),
            age: 0.,
            guided: true,
            operator: self.id,
            owner: self.slot,
            base: own,
            shell: false,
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
            t.rotation = if lead > TORPEDO_TURN.get() * DT {
                t.rotation.slerp(t.aim, TORPEDO_TURN.get() * DT / lead).normalize()
            } else {
                t.aim
            };
            if t.age < TORPEDO_MOTOR.get() && !t.shell {
                let goal = t.base + t.rotation * Vec3::NEG_Z * TORPEDO_SPEED.get();
                t.velocity += (goal - t.velocity).clamp_length_max(TORPEDO_PUSH.get() * DT);
            }
            if t.shell {
                i += !self.fly_shell(i) as usize;
                continue;
            }
            let (from, to) = (t.pos, t.pos + t.velocity * DT);
            let (age, nose) = (t.age, t.rotation * Vec3::NEG_Z * 0.65);
            let (a, b) = (self.local(from), self.local(to + nose));
            let way = b - a;
            let hit = self.strike(a, way.normalize_or_zero(), way.length());
            let short = age >= TORPEDO_ARM.get() && self.strike(b, way.normalize_or_zero(), TORPEDO_FUSE.get()).is_some();
            let bump = self.debris.blocks(&self.flight, self.local(to), 3.);
            if hit.is_none() && !short && !bump && age < TORPEDO_LIFE.get() {
                self.ordnance.torpedoes[i].pos = to;
                i += 1;
                continue;
            }
            if let Some(h) = hit {
                let at = a + way.normalize_or_zero() * (h.range - 1.).max(0.);
                self.ordnance.torpedoes[i].pos = self.global(at);
            }
            if age < TORPEDO_ARM.get() {
                let t = self.ordnance.torpedoes.swap_remove(i);
                self.tell(t.operator, "DUD   /   HIT SOMETHING BEFORE ARMING");
            } else {
                self.detonate(i);
            }
        }
        self.step_frags();
        self.step_fuses();
    }
    /// Move a shell along. True when that was the end of it.
    fn fly_shell(&mut self, i: usize) -> bool {
        let t = &self.ordnance.torpedoes[i];
        let (from, age, step) = (t.pos, t.age, t.velocity * DT);
        let a = self.local(from);
        let way = self.local(from + step) - a;
        let (d, far) = (way.normalize_or_zero(), way.length());
        let live = age >= HEAVY_ARM.get();
        let ahead = if live { HEAVY_FUSE.get() } else { 0. };
        let hull = self.strike(a, d, far + ahead);
        let mut stop = hull.map(|h| (h.range - ahead).clamp(0., far));
        // Fast enough to skip over small pieces of wreckage.
        let steps = (far / 10.).ceil() as usize;
        let met = (1..=steps).map(|n| far * n as f32 / steps as f32);
        let mut met = met.filter(|r| stop.is_none_or(|s| *r < s));
        let bump = met.find(|r| self.debris.blocks(&self.flight, a + d * *r, 3.));
        stop = bump.or(stop);
        let end = stop.map_or(from + step, |r| self.global(a + d * r));
        self.ordnance.torpedoes[i].pos = end;
        if stop.is_none() && age < HEAVY_LIFE.get() {
            return false;
        }
        if live {
            self.detonate(i);
        } else {
            let t = self.ordnance.torpedoes.swap_remove(i);
            self.tell(t.operator, "DUD   /   HIT SOMETHING BEFORE ARMING");
        }
        true
    }
    /// Blow up a torpedo where it is.
    pub fn detonate(&mut self, i: usize) {
        let t = self.ordnance.torpedoes.swap_remove(i);
        let ahead = t.rotation * Vec3::NEG_Z;
        self.burst("blast", if t.shell { "HEAVY_SHELL" } else { "TORPEDO" }, t.pos, ahead, t.base, 1.);
        let seed = self.ordnance.roll().wrapping_mul(4096);
        let of = |shell: Num, torpedo: Num| if t.shell { shell } else { torpedo };
        let frags = of(HEAVY_FRAGMENTS, TORPEDO_FRAGMENTS).count();
        for n in 0..frags {
            let r = |k: u32| noise(seed + n as u32 * 4 + k);
            let z = 1. - 2. * (n as f32 + r(0)) / frags as f32;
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
                bite: (
                    of(HEAVY_FRAGMENT_DEPTH, TORPEDO_FRAGMENT_DEPTH).get(),
                    of(HEAVY_FRAGMENT_HOLE, TORPEDO_FRAGMENT_HOLE).get(),
                ),
                harm: of(HEAVY_FRAGMENT_HARM, TORPEDO_FRAGMENT_HARM).get(),
                swath: 0.5,
            });
        }
        self.doer = t.operator;
        let cause = if t.shell { "AN ARTILLERY SHELL" } else { "A TORPEDO" };
        let reach = of(HEAVY_SHOCK_REACH, TORPEDO_SHOCK_REACH).get();
        self.concuss(self.local(t.pos), reach, of(HEAVY_SHOCK, TORPEDO_SHOCK).get(), cause);
        self.blast(t.pos, ahead);
        self.visit_all(|s| s.blast(t.pos, ahead));
        self.doer = 0;
        let nose = self.flight.attitude.inverse() * ahead;
        let struck = self.strike(self.local(t.pos), nose, TORPEDO_FUSE.get() * 1.5);
        if let Some(hit) = &struck {
            self.score_ship(t.operator, hit, false);
        }
        let struck = struck.is_some();
        self.blow(t.pos, 6., f32::MAX);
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
            format!("{} {}", t.name(), if struck { "HIT" } else { "DETONATED" }),
        );
    }
    /// What a warhead does to this ship directly.
    pub(crate) fn blast(&mut self, at: Vec3, ahead: Vec3) {
        let p = self.local(at);
        if !self.stone && self.hull.solid_at(p, TORPEDO_CRATER.get()) {
            let d = self.flight.attitude.inverse() * ahead;
            let probe = self.hull.pick_within(p, d, TORPEDO_CRATER.get()).unwrap_or(p);
            let tough = self.ship.toughness(probe);
            self.gouge(p, p + d * (TORPEDO_CRATER_DEPTH.get() / tough), TORPEDO_CRATER.get() / tough.sqrt());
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
        self.burst("blast", "WARHEAD", t.pos, t.rotation * Vec3::NEG_Z, t.velocity * 0.5, 1.);
        self.score(t.operator, crate::hits::Outcome::Lost, t.pos, t.velocity * 0.5);
        self.each_crew(|s| s.notify(format!("{} SHOT DOWN", t.name())));
    }
    fn step_frags(&mut self) {
        let mut frags = std::mem::take(&mut self.ordnance.frags);
        if frags.is_empty() {
            return;
        }
        let folk = self.folk_aboard();
        self.ordnance.moved = true;
        frags.retain_mut(|f| {
            self.doer = f.by;
            f.life -= DT;
            f.pos += f.velocity * DT;
            // Drones are small, but in the open there is no cover.
            let from = f.pos - f.velocity * DT;
            let hit = self.meets(from, f.pos);
            let far = hit.as_ref().map_or(1., part_of);
            let hit = hit.map(|h| h.0);
            if self.hit_drone(from, f.pos, if f.splinter { (3., 0.8) } else { (f.bite.0.min(8.), f.bite.1.min(1.8)) }) {
                self.score(f.by, crate::hits::Outcome::Hit, f.pos, Vec3::ZERO);
                return false;
            }
            if self.hit_bot(from, f.pos, f.swath.min(1.), f.harm).is_some() {
                return false;
            }
            // What passes some way off does nothing to those behind a wall.
            let bare = |(id, part, _, at): &(usize, Part, f32, Vec3)| {
                let body = folk.iter().find(|b| b.0 == *id).expect("one of them");
                let to = body.1.middle(*part) - *at;
                f.swath <= 1. || self.strike(*at, to.normalize_or_zero(), (to.length() - 2.).max(0.)).is_none()
            };
            let near = self.sweep_people(&folk, from, f.pos, f.swath).into_iter().find(|n| n.2 <= far && bare(n));
            if let Some((id, part, ..)) = near {
                self.wound(id, part, f.harm, true, "SHRAPNEL");
                return false;
            }
            if !f.splinter {
                let stop = from + (f.pos - from) * far;
                if let Some(&(_, id, at, way)) = self.pieces_on(from, stop).first() {
                    let i = self.debris.find(id).unwrap();
                    let (place, drift) = (self.debris.bodies[i].point(at), self.debris.bodies[i].velocity);
                    self.debris.cut(i, at, at + way * f.bite.0, f.bite.1);
                    self.knock(id, place, f.velocity * FRAG_MASS);
                    self.burst("hit", "FRAGMENT", place, -f.velocity.normalize_or_zero(), drift, 1.);
                    return false;
                }
            }
            let Some(h) = hit else { return f.life > 0. };
            if f.splinter {
                return false;
            }
            if self.stony(h.ship) {
                return false;
            }
            self.score_ship(f.by, &h, false);
            let end = self.aboard(h.ship, |s| {
                s.burst_here("hit", "FRAGMENT", h.at - h.dir, -h.dir, 1.);
                let tough = s.ship.toughness(h.at);
                let end = h.at + h.dir * (f.bite.0 / tough);
                s.gouge(h.at, end, f.bite.1 / tough.sqrt());
                s.crack();
                if !s.indoors(h.at - h.dir * 2.) {
                    if let Some(inner) = s.broke_through(h.at, h.dir, h.at.distance(end) + 2.) {
                        s.spall(inner, h.dir, 1);
                    }
                }
                s.soon(s.global(end))
            });
            f.pos = end;
            f.punch -= 1;
            f.punch > 0
        });
        (self.doer, self.ordnance.moved) = (0, false);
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
            .map(|(i, t)| (i, self.local(t.pos) - muzzle, t.seen_from() * 20.))
            .filter(|(_, to, most)| {
                let (far, d) = (to.length(), to.normalize_or_zero());
                far < *most
                    && d.dot(normal) > COVER
                    && self.hull.pick_within(muzzle, d, far).is_none()
            })
            .min_by(|a, b| {
                let near = a.1.length().total_cmp(&b.1.length());
                rank(a.0).cmp(&rank(b.0)).then(near)
            })
            .map(|(i, ..)| i)
    }
}
