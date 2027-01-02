//! Moving pieces of ship around: by hand, by the robot arm, and into the holds
//! that keep them. Pieces also bump into hulls and each other here.
use crate::{
    encounter::Strike,
    flight::Flight,
    fracture::Body,
    modules::Shape,
    ship::Ship,
    sim::{Mode, Sim, Tool, DT},
    tune::ICE_SMASH,
    Volume,
};
use glam::{IVec3, Quat, Vec3};
/// Arm's length, in cells.
const REACH: f32 = 52.;
/// What one person can push, in kN, and twist, in kNm.
const FORCE: f32 = 2.;
const TWIST: f32 = 2.;
/// Cells from the eyes to the front of a piece in hand.
const HOLD: f32 = 7.8;
/// Farthest a piece may trail behind the hands, in cells.
const SLIP: f32 = 60.;
/// Fastest anything is pulled along, in m/s, and turned, in radians per second.
const HASTE: f32 = 3.;
const SPIN: f32 = 1.2;
/// The widest piece the compactor takes, in cells. 2.8 m.
pub const MOUTH: i32 = 56;
/// How fast a piece may still move for magnets to catch it, in m/s, and the
/// seconds that takes.
const CATCH: f32 = 1.2;
const SETTLE: f32 = 0.5;
/// Contacts to look into that are worth several threads.
const CROWD: usize = 96;
/// How a crew member has hold of a piece: which one, and where its middle is and
/// how it is turned as they see it.
#[derive(Clone, Copy, Debug)]
pub struct Grab {
    pub id: u32,
    off: Vec3,
    turn: Quat,
    /// Cells that it still has to come nearer until the hands are on it.
    near: f32,
    /// Whether they push it ahead of them, 1, or pull it along, -1.
    pub lean: f32,
}
/// Something being pulled, in space.
#[derive(Clone, Copy, Debug)]
pub struct Load {
    pub pos: Vec3,
    pub rotation: Quat,
    velocity: Vec3,
    spin: Vec3,
    mass: f32,
    inertia: f32,
}
impl Load {
    pub(crate) fn mass(&self) -> f32 {
        self.mass
    }
}
impl From<&Body> for Load {
    fn from(b: &Body) -> Self {
        Self {
            pos: b.pos,
            rotation: b.rotation,
            velocity: b.velocity,
            spin: b.spin,
            mass: b.mass().max(0.01),
            inertia: b.inertia(),
        }
    }
}
/// Impulse and twist for one tick that bring a load to a place and an angle,
/// moving along with whatever holds it.
pub(crate) fn pull(
    l: &Load,
    goal: (Vec3, Quat),
    lead: (Vec3, Vec3),
    most: (f32, f32),
) -> (Vec3, Vec3) {
    let want = lead.0 + ((goal.0 - l.pos) * 4.).clamp_length_max(HASTE);
    let kick = (want - l.velocity) * l.mass * 0.25;
    let mut off = goal.1 * l.rotation.inverse();
    if off.w < 0. {
        off = -off;
    }
    let err = Vec3::new(off.x, off.y, off.z) * 2.;
    let want = lead.1 + (err * 4.).clamp_length_max(SPIN);
    let twist = (want - l.spin) * l.inertia * 0.25;
    (
        kick.clamp_length_max(most.0 * DT),
        twist.clamp_length_max(most.1 * DT),
    )
}
impl Body {
    /// Close enough, as if it were a ball of the same size.
    pub(crate) fn inertia(&self) -> f32 {
        self.mass().max(0.01) * self.radius() * self.radius() * 0.25 + 1e-3
    }
    /// An impulse on its middle and a twist, in kN s and kNm s.
    pub(crate) fn push(&mut self, kick: Vec3, twist: Vec3) {
        self.velocity += kick / self.mass().max(0.01);
        self.spin = (self.spin + twist / self.inertia()).clamp_length_max(6.);
    }
    /// The middle in cells of a ship, and the turn against it.
    fn seen(&self, f: &Flight) -> (Vec3, Quat) {
        self.relative(f)
    }
}
/// Where two things overlap: a place in space, the way out for the first, and
/// how deep it is in metres.
struct Touch {
    at: Vec3,
    out: Vec3,
    deep: f32,
}
/// Follow points of one thing into the cells of another. `solid` says whether a
/// cell is taken and `middle` is the middle of the first.
fn touch(
    points: impl Iterator<Item = Vec3>,
    solid: impl Fn(IVec3) -> bool,
    middle: Vec3,
) -> Option<(Vec3, Vec3, f32)> {
    let (mut sum, mut n, mut out) = (Vec3::ZERO, 0, Vec3::ZERO);
    for p in points {
        // Exact everywhere, and unlike the one in glam a single instruction.
        let c = IVec3::new(p.x.floor() as i32, p.y.floor() as i32, p.z.floor() as i32);
        if !solid(c) {
            continue;
        }
        sum += p;
        n += 1;
        for a in IVec3::AXES {
            let (up, down) = (!solid(c + a * 5), !solid(c - a * 5));
            out += a.as_vec3()
                * match (up, down) {
                    (true, false) => 1.,
                    (false, true) => -1.,
                    // A thin wall. Out is the side the rest of it is on.
                    (true, true) => 0.5 * (middle - p).dot(a.as_vec3()).signum(),
                    _ => 0.,
                };
        }
        if n >= 60 {
            break;
        }
    }
    if n == 0 {
        return None;
    }
    let at = sum / n as f32;
    let out = out.normalize_or((middle - at).normalize_or(Vec3::Y));
    let deep = (1..=8)
        .find(|k| !solid((at + out * *k as f32).floor().as_ivec3()))
        .unwrap_or(8);
    Some((at, out, deep as f32))
}
/// The same as `share`, but only on several threads if there is enough to do to make up
/// for starting them. The results are the same either way.
fn spread<T: Sync, R: Send>(all: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    match all.len() < CROWD {
        true => all.iter().map(work).collect(),
        false => crate::cladding::share(all, work),
    }
}
/// The holds of a ship with magnets that work, in its cells.
fn magnets(ship: &Ship) -> Vec<(Vec3, Vec3)> {
    // Rooms have no console of their own to lose.
    let works = ship.pods.iter().filter(|p| p.connected && (p.terminal || p.bounds.is_none()));
    works.filter_map(|p| p.hold).map(|(a, b)| (a.as_vec3(), b.as_vec3() + 1.)).collect()
}
/// A piece against a hull.
fn against(b: &Body, hull: &Volume, f: &Flight) -> Option<Touch> {
    let (center, turn) = b.seen(f);
    let points = b.skin.iter().map(|s| center + turn * *s);
    let (at, out, deep) = touch(points, |c| hull.get(c) != 0, center)?;
    Some(Touch {
        at: f.pos + f.attitude * ((at - f.pivot) * 0.05),
        out: f.attitude * out,
        deep: deep * 0.05,
    })
}
/// Impulse that stops two things from moving into each other, with some friction.
/// `ease` is how easily the pair gives way along a direction.
fn bounce(rush: Vec3, out: Vec3, ease: f32) -> Vec3 {
    let hit = -rush.dot(out);
    if hit <= 0. {
        return Vec3::ZERO;
    }
    let push = 1.15 * hit / ease;
    let slide = rush + out * hit;
    out * push - (slide / ease).clamp_length_max(push * 0.3)
}
impl Sim {
    /// This ship as something to be pulled.
    pub(crate) fn as_load(&mut self) -> Load {
        let (mass, inverse) = self.heft();
        let easy = (inverse.x_axis.x + inverse.y_axis.y + inverse.z_axis.z) / 3.;
        let f = &self.flight;
        Load {
            pos: f.pos,
            rotation: f.attitude,
            velocity: f.velocity,
            spin: f.omega,
            mass,
            inertia: 1. / easy.max(1e-9),
        }
    }
    /// Push and twist this ship about its middle.
    pub(crate) fn wrench(&mut self, kick: Vec3, twist: Vec3) {
        if self.fixed() {
            return;
        }
        let inverse = self.heft().1;
        if kick != Vec3::ZERO {
            self.shove(self.flight.pos, kick);
        }
        let f = &mut self.flight;
        f.omega += f.attitude * (inverse * (f.attitude.inverse() * twist));
    }
    /// Loose pieces on a line from one place in space to another, nearest first: how far
    /// along in cells, which one, and where and which way in its own axes. Pieces that are
    /// clamped to a ship and drones do not count.
    pub(crate) fn pieces_on(&self, from: Vec3, to: Vec3) -> Vec<(f32, u32, Vec3, Vec3)> {
        let (far, d) = (from.distance(to), (to - from).normalize_or_zero());
        let mut all = Vec::new();
        for b in self.debris.bodies.iter().filter(|b| b.rest.is_none() && !b.drone) {
            let off = b.pos - from;
            if (off - d * off.dot(d).clamp(0., far)).length() > b.radius() {
                continue;
            }
            let (o, way) = (b.back(from), b.rotation.inverse() * d);
            if let Some(at) = self.debris.pick(b, o, way, far * 20.) {
                all.push((at.distance(o), b.id, at, way));
            }
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all
    }
    /// Something hits a loose piece at a place in space, in kN s. It turns if that is off
    /// its middle. Small ones are torn through rather than taken along.
    pub(crate) fn knock(&mut self, id: u32, at: Vec3, kick: Vec3) {
        self.rap(Some(id), at, kick);
        let Some(i) = self.debris.find(id) else { return };
        let b = &mut self.debris.bodies[i];
        let kick = kick.clamp_length_max(b.mass() * 12.);
        b.push(kick, (at - b.pos).cross(kick));
    }
    /// An explosion pushes the loose pieces around it, by the side that faces it. `most` is
    /// the change of speed close by in m/s, and `heavy` the most push in kN s.
    pub(crate) fn blow(&mut self, at: Vec3, most: f32, heavy: f32) {
        let mut hard = Vec::new();
        for b in self.debris.bodies.iter_mut().filter(|b| b.rest.is_none()) {
            let off = b.pos - at;
            let way = off.normalize_or_zero();
            let speed = most / (1. + off.length_squared() * 0.1);
            let kick = way * (speed * b.mass()).min(heavy);
            let side = b.rotation * (b.size.as_vec3() * 0.025 * (b.rotation.inverse() * -way));
            b.push(kick, side.cross(kick));
            if speed > ICE_SMASH.get() {
                hard.push((b.id, b.pos + side, kick));
            }
        }
        hard.into_iter().for_each(|(id, at, kick)| self.rap(Some(id), at, kick));
    }
    /// First thing a cutter or a gripper meets: either ship, or a loose piece.
    pub fn reach(&self, o: Vec3, d: Vec3, far: f32) -> Option<Strike> {
        let hull = self.strike(o, d, far);
        let mut near = hull.map_or(far, |h| h.range);
        let mut best = hull;
        for b in &self.debris.bodies {
            let (center, turn) = b.relative(&self.flight);
            let to = center - o;
            let along = to.dot(d).clamp(0., near);
            if (to - d * along).length() > b.radius() * 20. {
                continue;
            }
            let back = turn.inverse();
            let (from, way) = (b.middle() + back * (o - center), back * d);
            if let Some(at) = self.debris.pick(b, from, way, near) {
                let range = at.distance(from);
                if range < near {
                    near = range;
                    best = Some(Strike {
                        ship: self.slot,
                        body: Some(b.id),
                        at,
                        dir: way,
                        range,
                    });
                }
            }
        }
        best
    }
    /// Loose piece under the crosshair, within reach.
    pub fn aimed_piece(&self) -> Option<usize> {
        let hit = self.reach(self.pos, self.basis()[0], REACH)?;
        self.debris.find(hit.body?)
    }
    /// What is left of an asteroid that has been cut apart, under the crosshair and within
    /// reach. It becomes a loose piece once somebody takes hold of it.
    pub fn aimed_part(&self) -> Option<usize> {
        self.parted(&self.reach(self.pos, self.basis()[0], REACH)?)
    }
    pub(crate) fn parted(&self, hit: &Strike) -> Option<usize> {
        let job = self.job.as_ref()?;
        (hit.body.is_none() && job.parted.contains(&hit.ship)).then_some(hit.ship)
    }
    /// What it is called, and how much it weighs.
    pub fn part_tag(&self, slot: usize) -> String {
        let (name, hull) = self.vessel(slot).map_or((self.name, &self.hull), |o| (o.name, &o.hull));
        format!("{name}   {:.1} T", hull.counts.iter().sum::<u32>() as f32 / crate::systems::DENSITY)
    }
    /// Take a piece off its magnets, and out of anyone's hands.
    pub(crate) fn free_piece(&mut self, id: u32) {
        let Some(i) = self.debris.find(id) else {
            return;
        };
        let b = &mut self.debris.bodies[i];
        b.rest = None;
        b.settling = Default::default();
        let drop = |g: &mut Option<Grab>| {
            if g.is_some_and(|g| g.id == id) {
                *g = None;
            }
        };
        drop(&mut self.grab);
        if let Some(m) = &mut self.mate {
            drop(&mut m.grab);
        }
        self.fleet.all.iter_mut().for_each(|d| drop(&mut d.kit.grab));
        for o in self.others_mut() {
            o.fleet.all.iter_mut().for_each(|d| drop(&mut d.kit.grab));
        }
        let gone = |a: &mut Option<crate::arm::Arm>| {
            if let Some(a) = a {
                let held = a.hold.map(|h| h.what);
                if held == Some(crate::arm::Held::Piece(id)) {
                    a.hold = None;
                }
            }
        };
        gone(&mut self.arm);
        for o in self.others_mut() {
            gone(&mut o.arm);
        }
    }
    /// Take hold of the piece ahead, put away the one in hand, or let go of it.
    /// False if there is nothing to do.
    pub(crate) fn work_piece(&mut self) -> bool {
        if let Some(g) = self.grab {
            if self.hopper_ahead().is_some() {
                match self.hopper_takes(g.id) {
                    Ok(()) => self.stow(g.id),
                    // Keep hold of it.
                    Err(why) => self.notify(why),
                }
                return true;
            }
            self.grab = None;
            self.notify("LET GO");
            return true;
        }
        let Some(i) = self.aimed_piece() else {
            return false;
        };
        let b = &self.debris.bodies[i];
        if b.drone && b.rest.is_some() {
            self.notify("CLAMPED IN ITS CRADLE");
            return true;
        }
        let id = b.id;
        self.free_piece(id);
        let b = &self.debris.bodies[i];
        let (center, turn) = b.relative(&self.flight);
        let back = self.head.inverse();
        self.grab = Some(Grab {
            id,
            off: back * (center - self.pos),
            turn: (back * turn).normalize(),
            near: 0.,
            lean: 0.,
        });
        let near = self.to_hands(i);
        self.grab.as_mut().expect("a piece in hand").near = near;
        let name = self.describe(&self.debris.bodies[i]);
        self.notify(name);
        true
    }
    /// Pod whose compactor or refinery the crew member is facing, within reach of the piece.
    pub fn hopper_ahead(&self) -> Option<usize> {
        let d = self.basis()[0];
        let inv = d.map(|v| 1. / if v.abs() < 1e-6 { 1e-6 } else { v });
        self.ship.pods.iter().position(|p| {
            let Some((lo, hi)) = p.mount.hopper else {
                return false;
            };
            let (a, b) = (
                (lo.as_vec3() - 4. - self.pos) * inv,
                (hi.as_vec3() + 5. - self.pos) * inv,
            );
            let near = a.min(b).max_element();
            near < a.max(b).min_element() && near < 110.
        })
    }
    pub fn hopper_takes(&self, id: u32) -> Result<(), &'static str> {
        let b = self
            .debris
            .find(id)
            .map(|i| &self.debris.bodies[i])
            .ok_or("NOTHING IN HAND")?;
        if b.drone {
            return Err("THE COMPACTOR DOES NOT TAKE DRONES");
        }
        if b.owner == crate::cart::CART {
            return Err("UNLOAD THE CART WITH R");
        }
        if b.owner == crate::freight::FREIGHT {
            return Err("THAT IS SOMEBODY'S FREIGHT");
        }
        let refinery = self.hopper_ahead().filter(|p| self.ship.pods[*p].system == crate::modules::System::Refinery);
        if refinery.is_some() {
            return self.refinery_takes(b);
        }
        if b.size.max_element() > MOUTH {
            return Err("TOO BIG FOR THE COMPACTOR   /   CUT IT DOWN TO 2.8 M");
        }
        let (now, most) = self.hoppers();
        if now + b.mass() > most {
            return Err("THE COMPACTOR IS FULL   /   TAKE CUBES OFF ITS TRAY");
        }
        Ok(())
    }
    /// Put a piece in the compactor or the refinery ahead.
    fn stow(&mut self, id: u32) {
        let refine = self.hopper_ahead().is_some_and(|p| self.ship.pods[p].system == crate::modules::System::Refinery);
        self.free_piece(id);
        self.appraise();
        let i = self.debris.find(id).expect("a piece");
        let worth = self.debris.remove(i).worth.unwrap_or_default();
        if refine {
            return self.melt(&worth);
        }
        self.notify(format!("COMPACTING   /   {}", self.price_tag(&worth)));
        self.crush(worth);
    }
    /// How much nearer a piece has to come until its front is at arm's length.
    fn to_hands(&self, i: usize) -> f32 {
        let b = &self.debris.bodies[i];
        // Carts have a bar for that, and drones a longer arm.
        if self.remote || b.owner == crate::cart::CART {
            return 0.;
        }
        let (center, turn) = b.relative(&self.flight);
        let back = self.head.inverse();
        let ahead = |s: &Vec3| back * (center + turn * *s - self.pos);
        let all = b.skin.iter().map(ahead).filter(|p| p.x.abs() < 8. && (-20.0..6.).contains(&p.y));
        let front = all.map(|p| -p.z).min_by(f32::total_cmp);
        // Its cells reach out half a cell from their middle.
        front.map_or(0., |f| f - 0.5 - HOLD)
    }
    /// Where the hands of somebody are on their piece, in the cells of the ship in front:
    /// the right one, then the left one. `eye` and `head` are theirs.
    pub fn palms(&self, g: &Grab, eye: Vec3, head: Quat) -> [Option<Vec3>; 2] {
        let Some(b) = self.debris.find(g.id).map(|i| &self.debris.bodies[i]) else {
            return [None; 2];
        };
        let (center, turn) = b.relative(&self.flight);
        let back = head.inverse();
        // Low and flat to push, and farther out at its edges to pull.
        let wide = 4. + 1.2 * (-g.lean).max(0.);
        [1., -1.].map(|side| {
            let want = Vec3::new(wide * side, -5.5, -HOLD);
            let near = |p: &Vec3| {
                let d = back * (*p - eye) - want;
                d.x * d.x + d.y * d.y + 0.4 * d.z * d.z
            };
            let all = b.skin.iter().map(|s| center + turn * *s);
            let best = all.min_by(|a, c| near(a).total_cmp(&near(c)))?;
            (near(&best) < 60.).then_some(best)
        })
    }
    /// Pull the piece in a crew member's hands along.
    pub(crate) fn step_grab(&mut self) {
        let Some(g) = self.grab else { return };
        let Some(i) = self.debris.find(g.id) else {
            self.grab = None;
            return;
        };
        if self.mode != Mode::Suit || self.tool != Tool::Hands || self.crew.lost {
            self.grab = None;
            return;
        }
        let g = {
            // The heavier, the slower it comes.
            let most = 60. * self.burden() * DT;
            let push = -self.input.axes.z.clamp(-1., 1.);
            let g = self.grab.as_mut().expect("a piece in hand");
            let by = g.near.clamp(-most, most);
            g.near -= by;
            g.off.z += by;
            g.lean += (push - g.lean) * (DT * 6.);
            *g
        };
        // Arms bend to push, and stretch to pull.
        let stretch = if self.remote { 0. } else { if g.lean > 0. { 0.9 * g.lean } else { 1.4 * g.lean } };
        let goal = self.pos + self.head * (g.off + Vec3::Z * stretch);
        let (center, _) = self.debris.bodies[i].relative(&self.flight);
        if center.distance(goal) > SLIP {
            self.grab = None;
            self.notify("LOST YOUR GRIP");
            return;
        }
        let f = &self.flight;
        let goal = (
            self.global(goal),
            (f.attitude * self.head * g.turn).normalize(),
        );
        let own = f.attitude * self.velocity * 0.05;
        let lead = (self.drift(goal.0) + own, f.omega);
        let strong = self.strength();
        let b = &mut self.debris.bodies[i];
        let most = match self.remote {
            _ if b.owner == crate::cart::CART => (crate::cart::PUSH, crate::cart::PUSH),
            true => (crate::drone::HAUL, crate::drone::HAUL),
            false => (FORCE * strong, TWIST * strong),
        };
        let (kick, twist) = pull(&Load::from(&*b), goal, lead, most);
        b.push(kick, twist);
        if self.remote || b.owner == crate::cart::CART || g.near.abs() > 1. {
            return;
        }
        // Nobody walks into what they push, or away from what they pull.
        let ahead = self.head * Vec3::NEG_Z;
        let late = (self.pos + self.head * (g.off + Vec3::Z * stretch) - center).dot(ahead);
        let own = self.velocity.dot(ahead);
        let theirs = (f.attitude.inverse() * (b.velocity - lead.0) * 20.).dot(ahead) + own;
        if late > 1. {
            self.velocity -= ahead * (own - theirs + (late - 1.).min(3.) * 4.).max(0.);
        } else if late < -1. {
            self.velocity += ahead * (theirs - own + (-late - 1.).min(3.) * 4.).max(0.);
        }
    }
    /// How much a piece in hand slows somebody down.
    pub(crate) fn burden(&self) -> f32 {
        let held = self.grab.and_then(|g| self.debris.find(g.id));
        held.map_or(1., |i| {
            let b = &self.debris.bodies[i];
            // It drives itself.
            if b.owner == crate::cart::CART {
                return 0.85;
            }
            let m = b.mass() / if self.remote { 1. } else { self.strength() };
            (1.2 / (0.8 + m)).clamp(0.25, 1.)
        })
    }
    /// Keep clamped pieces in their place on this ship.
    pub(crate) fn carry_pieces(&mut self) {
        let f = &self.flight;
        for b in &mut self.debris.bodies {
            let Some((slot, at, turn)) = b.rest else {
                continue;
            };
            if slot != self.slot {
                continue;
            }
            b.pos = f.pos + f.attitude * ((at - f.pivot) * 0.05);
            b.rotation = (f.attitude * turn).normalize();
            b.velocity = f.velocity + f.omega.cross(b.pos - f.pos);
            b.spin = f.omega;
        }
    }
    /// Mass clamped to this ship or compacted, and where, in cells.
    pub(crate) fn cargo(&self) -> impl Iterator<Item = (f32, Vec3)> + '_ {
        let held = self.debris.bodies.iter().filter_map(|b| {
            let (slot, at, _) = b.rest?;
            (slot == self.slot).then(|| (b.mass(), at))
        });
        held.chain(self.ballast())
    }
    /// Pieces that somebody or something has hold of.
    pub(crate) fn pieces_held(&self) -> Vec<u32> {
        let mut busy = vec![self.grab.map(|g| g.id)];
        busy.push(self.mate.as_ref().and_then(|m| m.grab).map(|g| g.id));
        let arms = self.others().filter_map(|o| o.arm.as_ref());
        busy.extend(self.arm.iter().chain(arms).map(|a| match a.hold?.what {
            crate::arm::Held::Piece(id) => Some(id),
            _ => None,
        }));
        let fleets = self.others().map(|o| &o.fleet).chain([&self.fleet]);
        busy.extend(fleets.flat_map(|f| &f.all).map(|d| d.kit.grab.map(|g| g.id)));
        busy.into_iter().flatten().collect()
    }
    /// Magnets slow a piece that drifts into a hold, and then keep it.
    fn step_magnets(&mut self) {
        // Nothing powers those of a wreck.
        let holds = if self.derelict { Vec::new() } else { magnets(&self.ship) };
        if holds.is_empty() {
            return;
        }
        let busy = self.pieces_held();
        let f = &self.flight;
        let loose = |b: &&mut Body| b.rest.is_none() && !b.drone;
        for b in self.debris.bodies.iter_mut().filter(loose) {
            let (center, turn) = b.relative(f);
            let inside = holds
                .iter()
                .any(|h| center.cmpge(h.0).all() && center.cmple(h.1).all());
            if !inside || busy.contains(&b.id) {
                b.settling[self.slot] = 0.;
                continue;
            }
            let own = f.velocity + f.omega.cross(b.pos - f.pos);
            b.velocity += (own - b.velocity) * 2.5 * DT;
            b.spin += (f.omega - b.spin) * 2.5 * DT;
            if b.velocity.distance(own) > CATCH {
                b.settling[self.slot] = 0.;
                continue;
            }
            b.settling[self.slot] += DT;
            if b.settling[self.slot] >= SETTLE {
                b.rest = Some((self.slot, center, turn));
            }
        }
    }
    /// Whether a place in space is in a hold of any ship where magnets work.
    pub(crate) fn in_magnets(&self, at: Vec3) -> bool {
        let has = |ship: &Ship, f: &Flight| {
            let c = f.pivot + f.attitude.inverse() * (at - f.pos) * 20.;
            magnets(ship).iter().any(|h| c.cmpge(h.0).all() && c.cmple(h.1).all())
        };
        !self.derelict && has(&self.ship, &self.flight) || self.others().any(|o| !o.derelict && has(&o.ship, &o.flight))
    }
    pub(crate) fn in_hull(&self, b: &Body) -> bool {
        against(b, &self.hull, &self.flight).is_some()
    }
    /// Pieces against this ship.
    fn bump_hull(&mut self) {
        let (lo, hi) = self.girth;
        let f = &self.flight;
        let back = f.attitude.inverse();
        let close = |b: &Body| {
            let center = f.pivot + back * (b.pos - f.pos) * 20.;
            let far = b.radius() * 20.;
            let slips = b.drone && self.fleet.all.iter().any(|d| d.id == b.id && d.slips);
            b.rest.is_none() && !slips && center.distance_squared(center.clamp(lo, hi.max(lo))) <= far * far
        };
        let all = self.debris.bodies.iter().enumerate();
        let near: Vec<usize> = all.filter(|(_, b)| close(b)).map(|(i, _)| i).collect();
        // Where each of them touches depends on none of the others.
        let bodies = &self.debris.bodies;
        let met = spread(&near, |i| against(&bodies[*i], &self.hull, f));
        for (i, t) in near.into_iter().zip(met) {
            let Some(t) = t else { continue };
            let b = &self.debris.bodies[i];
            let rush = b.drift(t.at) - self.drift(t.at);
            let (mass, inertia) = (b.mass().max(0.01), b.inertia());
            let arm = t.at - b.pos;
            let ease = 1. / mass + arm.cross(t.out).length_squared() / inertia + 1. / self.heft().0;
            let kick = bounce(rush, t.out, ease);
            let b = &mut self.debris.bodies[i];
            let id = b.id;
            b.pos += t.out * t.deep * 0.4;
            b.push(kick, arm.cross(kick));
            if -rush.dot(t.out) > ICE_SMASH.get() {
                self.rap(Some(id), t.at, kick);
                self.rap(None, t.at, -kick);
            }
            if kick != Vec3::ZERO {
                self.shove(t.at, -kick);
                self.din_at("bump", t.at, kick.length());
            }
        }
    }
    /// Pieces against each other.
    fn bump_pieces(&mut self) {
        let debris = &self.debris;
        let near = debris.near();
        // All of them as they are now, so that it makes no difference who is first.
        let met = spread(&near, |&(i, j)| {
            let (a, b) = (&debris.bodies[i], &debris.bodies[j]);
            // The smaller one's points against the larger one's cells.
            let (k, m) = if a.cells < b.cells { (i, j) } else { (j, i) };
            let (a, b) = (&debris.bodies[k], &debris.bodies[m]);
            let turn = (b.rotation.inverse() * a.rotation).normalize();
            let center = b.back(a.pos);
            let points = a.skin.iter().map(|s| center + turn * *s);
            let (at, out, deep) = touch(points, |c| debris.cell(b, c) != 0, center)?;
            Some((k, m, b.point(at), b.rotation * out, deep))
        });
        {
            for (k, m, at, out, deep) in met.into_iter().flatten() {
                let (a, b) = (&self.debris.bodies[k], &self.debris.bodies[m]);
                let give = |b: &Body| {
                    if b.rest.is_some() {
                        return 0.;
                    }
                    let arm = at - b.pos;
                    1. / b.mass().max(0.01) + arm.cross(out).length_squared() / b.inertia()
                };
                let (ga, gb) = (give(a), give(b));
                let rush = a.drift(at) - b.drift(at);
                let kick = bounce(rush, out, ga + gb);
                if -rush.dot(out) > ICE_SMASH.get() {
                    let (a, b) = (a.id, b.id);
                    self.rap(Some(a), at, kick);
                    self.rap(Some(b), at, -kick);
                }
                let step = out * deep * 0.05 * 0.4;
                for (n, sign, share) in [(k, 1., ga), (m, -1., gb)] {
                    let b = &mut self.debris.bodies[n];
                    if b.rest.is_none() {
                        let arm = at - b.pos;
                        b.pos += step * sign * share / (ga + gb);
                        b.push(kick * sign, arm.cross(kick) * sign);
                    }
                }
            }
        }
    }
    /// One tick of everything that is not part of a ship any more.
    pub(crate) fn step_haul(&mut self) {
        let breaks = crate::watch::time(crate::watch::Part::Breaks);
        self.debris.settle(DT);
        drop(breaks);
        self.step_hold();
        self.visit_all(|s| s.step_hold());
        self.each_crew(|s| s.step_grab());
        let pieces = crate::watch::time(crate::watch::Part::Pieces);
        self.bump_hull();
        self.visit_all(|s| s.bump_hull());
        self.bump_pieces();
        drop(pieces);
        self.step_magnets();
        self.visit_all(|s| s.step_magnets());
        self.step_collect();
        self.visit_all(|s| s.step_collect());
        self.pass_items();
        self.visit_all(|s| s.pass_items());
        self.step_catch();
        self.visit_all(|s| s.step_catch());
        self.step_cart();
        self.step_press();
        self.visit_all(|s| s.step_press());
        self.step_craft();
        self.visit_all(|s| s.step_craft());
        self.step_refine();
        self.visit_all(|s| s.step_refine());
        self.appraise();
    }
    /// Whether the crew is in a hangar.
    pub fn in_hangar(&self) -> bool {
        let part = |i: usize| self.design.as_ref()?.parts.get(i);
        self.bay()
            .and_then(part)
            .is_some_and(|p| p.module.shape == Shape::Hangar)
    }
}
