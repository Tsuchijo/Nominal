//! Crewed guns, and everything they throw. Shots live in world space, in
//! metres, and take time to arrive.
use crate::{
    hits::Outcome,
    encounter::{part_of, Strike},
    modules::{Stat, System},
    ship::Device,
    sim::{Sim, DT},
    torpedo::noise,
    tune::*,
};
use glam::{Quat, Vec3};
pub const SEAT: Vec3 = Vec3::new(213., 66., 150.);
/// Cells between one slice and the next. Any wider, and the last slice before the
/// beam leaves a hull can miss the outermost cells. At one a tick, a cut crosses a
/// room in under half a second, however fast the gunner turns.
const SLICE_STEP: f32 = 2.5;
/// Seconds before a shell is spent.
pub const SHELL_LIFE: f32 = 2.5;
/// How far from a torpedo a round still kills it, in metres.
const NEAR_MISS: f32 = 0.5;
/// Tonnes. What a shell and a small bullet push loose pieces with.
const SHELL_MASS: f32 = 0.0005;
const BULLET_MASS: f32 = 0.00002;
/// Height of the gimbal of a weapon on the hull over the skin, and where shots
/// leave the barrel, in cells.
pub const DOME: i32 = 9;
const TIP: f32 = 58.;
/// How far a gunner can turn a weapon from straight ahead, in radians.
#[derive(Clone, Copy, Debug)]
pub struct Arc {
    /// Either way. None turns all the way around.
    pub yaw: Option<f32>,
    pub pitch: (f32, f32),
}
impl Arc {
    /// From behind the armor of a gun room.
    const ROOM: Self = Self {
        yaw: Some(0.7),
        pitch: (-0.51, 0.6),
    };
    /// For a weapon on the side of the hull that faces `out`. It covers
    /// everything on that side.
    fn outside(out: glam::IVec3) -> Self {
        let yaw = (out.y == 0).then_some(1.55);
        let pitch = match out.y {
            1 => (-0.35, 1.45),
            -1 => (-1.45, 0.35),
            _ => (-1.4, 1.4),
        };
        Self { yaw, pitch }
    }
}
pub struct Turret {
    pub pod: usize,
    pub pivot: Vec3,
    /// Orientation of the mount in the hull.
    pub base: Quat,
    pub yaw: f32,
    pub pitch: f32,
    pub cooldown: f32,
    pub pulse: f32,
    /// Any `System::weapon`.
    pub kind: System,
    /// Where the beam last cut: a line in the axes of the ship it is cutting.
    line: Option<(usize, Vec3, Vec3)>,
    /// The beam was on a ship a moment ago.
    met: bool,
    pub arc: Arc,
    /// On the hull, and worked from a weapons station.
    pub outside: bool,
    /// Slugs of a volley still to come, seconds until the next, and who fired it.
    pub(crate) left: u8,
    pub(crate) gap: f32,
    pub(crate) gunner: usize,
}
impl Turret {
    /// A weapon in a dome on the hull, on the side that faces `out`.
    pub fn mounted(pod: usize, pivot: Vec3, base: Quat, kind: System, out: glam::IVec3) -> Self {
        Self {
            arc: Arc::outside(out),
            outside: true,
            ..Self::new(pod, pivot, base, kind)
        }
    }
    pub fn swing(&mut self, [x, y]: [f32; 2]) {
        self.yaw -= x;
        self.yaw = match self.arc.yaw {
            Some(most) => self.yaw.clamp(-most, most),
            None => crate::maths::wrap(self.yaw),
        };
        self.pitch = (self.pitch - y).clamp(self.arc.pitch.0, self.arc.pitch.1);
    }
    /// Which way the barrel points, in ship axes.
    pub fn ahead(&self) -> Vec3 {
        self.orientation() * Vec3::NEG_Z
    }
    /// Where its camera is and which way that looks. It rides on the line of
    /// fire, so the middle of the picture is always what gets hit.
    pub fn view(&self) -> (Vec3, Quat) {
        // Past anything wide enough to fill the picture.
        let along = match self.kind {
            System::Torpedo => 26.,
            System::Beam => 31.,
            System::Pulse => 40.,
            System::Burstrail => 50.,
            // Beyond the muzzle, or every shot would blind it.
            System::Autocannon | System::Artillery | System::Fragcannon => TIP + 4.,
            _ => 14.,
        };
        (self.pivot + self.ahead() * along, self.orientation())
    }
    /// How to draw it: pulse, start and end of the barrels, and their shape.
    /// See carriage() in trace.wgsl.
    pub fn barrel(&self) -> [f32; 4] {
        if !self.outside {
            return [self.pulse, 33., 89., 0.];
        }
        let (end, shape) = match self.kind {
            System::Chaingun => (44., 1.),
            System::Beam => (34., 2.),
            System::Torpedo => (24., 3.),
            System::Autocannon => (50., 4.),
            System::Artillery => (52., 5.),
            System::Pulse => (38., 6.),
            System::Burstrail => (48., 7.),
            System::Fragcannon => (30., 8.),
            _ => (56., 0.),
        };
        [self.pulse, 2., end, shape]
    }
    /// Short enough for a small screen.
    pub fn nick(&self) -> &'static str {
        match self.kind {
            System::Torpedo => "TORP",
            System::Chaingun => "CHAIN",
            System::Beam => "BEAM",
            System::Autocannon => "AUTO",
            System::Artillery => "HEAVY",
            System::Pulse => "PULSE",
            System::Burstrail => "BURST",
            System::Fragcannon => "FRAG",
            _ => "RAIL",
        }
    }
    pub fn new(pod: usize, pivot: Vec3, base: Quat, kind: System) -> Self {
        Self {
            pod,
            pivot,
            base,
            yaw: 0.,
            pitch: 0.,
            cooldown: 0.,
            pulse: 0.,
            kind,
            line: None,
            met: false,
            arc: Arc::ROOM,
            outside: false,
            left: 0,
            gap: 0.,
            gunner: 0,
        }
    }
    pub fn orientation(&self) -> Quat {
        self.base * Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch)
    }
    pub fn tube(&self) -> bool {
        self.kind == System::Torpedo
    }
    pub fn device(&self) -> Device {
        match self.kind {
            System::Torpedo => Device::Tube,
            System::Chaingun => Device::Chain,
            System::Beam => Device::Beam,
            System::Pulse => Device::Pulse,
            System::Autocannon | System::Artillery | System::Fragcannon => Device::Cannon,
            _ => Device::Rail,
        }
    }
    /// Fires for as long as the trigger is held.
    pub fn automatic(&self) -> bool {
        matches!(
            self.kind,
            System::Chaingun | System::Beam | System::Autocannon | System::Pulse
        )
    }
    /// Draws its power in pulses, straight from the trunk, rather than all the time.
    pub fn pulsed(&self) -> bool {
        matches!(
            self.kind,
            System::Railgun | System::Burstrail | System::Beam | System::Pulse
        )
    }
}
/// A round in flight.
pub struct Shot {
    pub pos: Vec3,
    pub velocity: Vec3,
    pub life: f32,
    /// Cells of plain hull it can still go through.
    pub punch: f32,
    pub radius: f32,
    /// Slot of the ship that fired it.
    pub owner: usize,
    /// Crew member who hears where it went.
    pub gunner: usize,
    pub slug: bool,
    /// Goes off when it hits something.
    pub bomb: bool,
    /// From point defense. Bursts against a hull without harming it.
    pub quiet: bool,
    /// Glanced off a hull. All that is left of it is the tracer.
    pub spent: bool,
    /// From a hand weapon, and what it does to people. No harm to a hull.
    pub harm: Option<f32>,
    /// The module or tool it is from, which decides what it looks like.
    pub by: &'static str,
    /// Rooms it has gone through.
    pub seen: Vec<&'static str>,
}
impl Shot {
    pub(crate) fn slug(pos: Vec3, velocity: Vec3, owner: usize) -> Self {
        Self {
            pos,
            velocity,
            life: 3.,
            punch: RAIL_PUNCH.get(),
            radius: RAIL_HOLE.get(),
            owner,
            gunner: owner,
            slug: true,
            bomb: false,
            quiet: false,
            spent: false,
            harm: None,
            by: "",
            seen: Vec::new(),
        }
    }
    /// The hole it makes in something as light as a drone: how deep and how wide.
    fn bite(&self) -> (f32, f32) {
        match self.harm {
            Some(h) if h > 0.2 => (6., 1.),
            Some(_) => (4., 0.8),
            None if self.slug => (60., 4.),
            None if self.bomb => (10., 7.),
            None => (10., 3.),
        }
    }
    pub fn shell(pos: Vec3, velocity: Vec3, owner: usize) -> Self {
        Self {
            life: SHELL_LIFE,
            punch: CHAIN_PUNCH.get(),
            radius: CHAIN_HOLE.get(),
            slug: false,
            ..Self::slug(pos, velocity, owner)
        }
    }
}
impl Sim {
    /// One click of the trigger.
    pub fn fire(&mut self) {
        let Some(k) = self.gunner() else {
            return;
        };
        if self.at_station() {
            self.notify("WEAPONS ARE LOCKED AROUND THE STATION");
            return;
        }
        match self.guns[k].kind {
            System::Torpedo => self.launch(k),
            System::Chaingun => self.rattle(k),
            System::Beam => self.burn(k),
            System::Autocannon => self.pound(k),
            System::Artillery => self.lob(k),
            System::Pulse => self.zap(k),
            System::Burstrail => self.volley(k),
            System::Fragcannon => self.shred(k),
            _ => self.rail(k),
        }
    }
    /// The trigger is held down.
    pub(crate) fn hold(&mut self) {
        if self.gunner().is_some_and(|k| self.guns[k].automatic()) {
            self.fire();
        }
    }
    pub(crate) fn ready(&mut self, k: usize) -> bool {
        let g = &self.guns[k];
        let pod = &self.ship.pods[g.pod];
        let pulsed = g.pulsed();
        let fed = self.ship.live_at(g.device(), pod.spec.id)
            && (!pulsed || !self.ship.tripped && self.ship.supply && pod.connected);
        if !fed {
            self.notify(format!("{}  /  CHECK FEED AND BREAKER", pod.spec.name));
        }
        fed
    }
    pub(crate) fn loaded(&mut self, k: usize) -> bool {
        let pod = &self.ship.pods[self.guns[k].pod];
        if pod.rounds >= 1. {
            return true;
        }
        let g = &self.guns[k];
        self.notify(if pod.loading > 0. {
            format!("{}  /  LOADING", pod.spec.name)
        } else if g.outside {
            format!("{} EMPTY  /  LOAD IT BY HAND AT ITS PORT", pod.spec.name)
        } else {
            format!("{} EMPTY  /  NOTHING FOR IT ON THE SHELVES", pod.spec.name)
        });
        false
    }
    /// End of the barrel, if the room ahead of it is clear. It passes through the
    /// armor, and the gunner aims by the screen.
    pub(crate) fn muzzle(&mut self, k: usize) -> Option<Vec3> {
        let g = &self.guns[k];
        let (dir, seat, out) = (g.ahead(), g.pivot, g.base * Vec3::NEG_Z);
        let (pod, outside) = (g.pod, g.outside);
        let mut p = seat;
        for i in 0..140 {
            p = seat + dir * (i as f32 * 0.45);
            let end = if outside {
                (p - seat).length() > TIP
            } else {
                (p - seat).dot(out) > 32.
            };
            if end {
                break;
            }
            let cell = p.floor().as_ivec3();
            let q = &self.ship.pods[pod];
            let own = q.plated(cell)
                || q.bounds
                    .is_some_and(|(a, b)| cell.cmpge(a).all() && cell.cmple(b).all());
            if self.hull.get(cell) != 0 && !own {
                self.notify("BARREL OBSTRUCTED");
                return None;
            }
        }
        // It can point at most of its own ship, but will not shoot at that.
        if outside && self.hull.pick_within(p, dir, 900.).is_some() {
            self.notify("YOUR OWN SHIP IS IN THE WAY");
            return None;
        }
        Some(p)
    }
    /// Whether a gun could shoot in a direction, in ship axes, past its own ship.
    pub(crate) fn clear_shot(&self, k: usize, dir: Vec3) -> bool {
        let g = &self.guns[k];
        let d = g.base.inverse() * dir;
        let pitch = crate::maths::asin(d.y.clamp(-1., 1.));
        let yaw = crate::maths::atan2(-d.x, -d.z);
        g.arc.yaw.is_none_or(|most| yaw.abs() < most)
            && (g.arc.pitch.0..g.arc.pitch.1).contains(&pitch)
            && self
                .hull
                .pick_within(g.pivot + dir * TIP, dir, 900.)
                .is_none()
    }
    /// Velocity of a point fixed to this ship.
    pub(crate) fn drift(&self, at: Vec3) -> Vec3 {
        self.flight.drift(at)
    }
    /// Where a place on this ship will be once the ship has moved in this tick, for what
    /// starts out from there and has had its own move already.
    pub(crate) fn soon(&self, at: Vec3) -> Vec3 {
        at + self.drift(at) * DT
    }
    fn rail(&mut self, k: usize) {
        if self.guns[k].cooldown > 0. || !self.ready(k) || !self.loaded(k) {
            return;
        }
        let Some(muzzle) = self.muzzle(k) else {
            return;
        };
        self.count_shot();
        let g = &mut self.guns[k];
        g.cooldown = RAIL_CYCLE.get();
        g.pulse = 0.65;
        let pod = &mut self.ship.pods[g.pod];
        pod.rounds -= 1.;
        let (id, shot) = (pod.spec.id, pod.stats.get(Stat::Shot));
        // The stock gun has no stats of its own.
        let shot = if shot > 0. { shot } else { 16. };
        self.ship.set_load(Device::Rail, id, shot);
        self.ship.solve(0.);
        let (dir, seat) = (self.guns[k].ahead(), self.guns[k].pivot);
        let arm = self.flight.attitude * ((seat - self.flight.pivot) * 0.05);
        let o = self.flight.pos + arm;
        let d = self.flight.attitude * dir;
        let from = self.global(muzzle);
        let velocity = self.drift(from) + d * RAIL_SPEED.get();
        if self.design.is_some() {
            // About what 0.16 m/s takes on a 60 T ship.
            self.shove(o, d * -10.);
        } else {
            self.flight.velocity -= d * 0.16;
            self.flight.omega -= arm.cross(d) * 0.006;
        }
        let far = self.strike(muzzle, dir, 130.).map_or(130., |h| h.range);
        self.muzzle_burst(k, from, d);
        let by = self.gun_id(k);
        self.flash(by, self.global(muzzle + dir * (far * 0.1)), self.global(muzzle + dir * far), 0.35, 0.1);
        self.ordnance.shots.push(Shot {
            by,
            gunner: self.id,
            ..Shot::slug(from, velocity, self.slot)
        });
        self.notify("SLUG AWAY");
    }
    fn rattle(&mut self, k: usize) {
        if self.guns[k].cooldown > 0. || !self.ready(k) || !self.loaded(k) {
            return;
        }
        let Some(muzzle) = self.muzzle(k) else {
            return;
        };
        self.count_shot();
        let g = &mut self.guns[k];
        g.cooldown = CHAIN_CYCLE.get();
        g.pulse = 0.15;
        self.ship.pods[g.pod].rounds -= 1.;
        let d = self.flight.attitude * self.guns[k].ahead();
        let from = self.global(muzzle);
        let aim = self.scatter(d, CHAIN_SPREAD.get());
        let velocity = self.drift(from) + aim * CHAIN_SPEED.get();
        self.shove(from, d * -0.3);
        self.muzzle_burst(k, from, aim);
        let by = self.gun_id(k);
        self.ordnance.shots.push(Shot {
            by,
            gunner: self.id,
            ..Shot::shell(from, velocity, self.slot)
        });
    }
    fn burn(&mut self, k: usize) {
        if !self.ready(k) {
            return;
        }
        let Some(muzzle) = self.muzzle(k) else {
            return;
        };
        if self.ship.pods[self.guns[k].pod].stats.get(Stat::Crack) > 0. {
            return self.bore(k, muzzle);
        }
        let g = &mut self.guns[k];
        let dir = g.ahead();
        let clear = if g.outside { 2. } else { 55. };
        // A cut only carries on from the last one while the trigger is held.
        let fresh = g.pulse <= 0.;
        let line = g.line.take().filter(|_| g.pulse > 0.);
        g.pulse = 0.1;
        if fresh {
            self.count_shot();
        }
        let pod = &self.ship.pods[self.guns[k].pod];
        let (id, draw) = (pod.spec.id, pod.stats.get(Stat::Shot));
        self.ship.set_load(Device::Beam, id, draw);
        // In the axes of what it cuts, which may move and turn.
        let last = line.and_then(|(n, o, d)| {
            let l = self.link_to(n)?;
            Some((l.back(o), l.turn.inverse() * d))
        });
        let old = line.map(|l| l.0);
        let (line, hit) = self.sweep(k, last, (muzzle, dir));
        let far = hit.map_or(BEAM_REACH.get(), |h| h.range);
        self.scorch(line, far, BEAM_SCORCH.get() * DT);
        let there = hit.map(|h| h.ship).filter(|n| *n != self.slot);
        let there = there.or(old).or(self.subject().map(|o| o.slot));
        self.guns[k].line = there.and_then(|n| {
            let l = self.link_to(n)?;
            Some((n, l.point(line.0), l.turn * line.1))
        });
        let way = hit.map_or(dir, |h| (line.0 + line.1 * h.range - muzzle).normalize());
        let far = hit.map_or(BEAM_REACH.get(), |h| (line.0 + line.1 * h.range).distance(muzzle));
        let end = self.global(muzzle + way * far);
        // Clear of the gunner's eyes, but never past what it hits.
        let start = self.global(muzzle + way * (far * 0.5).min(clear));
        // It goes on for as long as the trigger is held, so only the first touch counts.
        let met = std::mem::replace(&mut self.guns[k].met, hit.is_some());
        if let Some(h) = hit.as_ref().filter(|_| fresh || !met) {
            self.score_ship(self.id, h, false);
        }
        // Drawn afresh every tick.
        let by = self.gun_id(k);
        self.flash(by, start, end, 0.016, 0.07);
        let Some(hit) = hit else {
            self.notify(format!("BEAM  /  NOTHING WITHIN {:.0} M", BEAM_REACH.get() * 0.05));
            return;
        };
        self.burst("cut", by, end, -(self.flight.attitude * way), Vec3::ZERO, 1.);
        let piece = hit.body.and_then(|id| self.debris.find(id));
        let name = match piece {
            Some(i) if self.is_rock(&self.debris.bodies[i]) => self.rock_name(&self.debris.bodies[i]),
            _ if hit.body.is_some() => "SCRAP",
            _ => self.aboard(hit.ship, |s| s.name_at(hit.at)),
        };
        let own = hit.body.is_none() && hit.ship == 0;
        self.notify(if !own {
            format!("CUTTING   /   {name}")
        } else {
            "CUTTING YOUR OWN SHIP".to_owned()
        });
    }
    /// Move the cut toward where the beam points, leaving no gap however either
    /// ship moves. Returns the line it got to and what is there, in this ship's axes.
    fn sweep(
        &mut self,
        k: usize,
        last: Option<(Vec3, Vec3)>,
        aim: (Vec3, Vec3),
    ) -> ((Vec3, Vec3), Option<Strike>) {
        let now = self.beam_hit(aim);
        let old = last.and_then(|l| self.beam_hit(l));
        let Some(last) = last else {
            if let Some(hit) = now {
                self.slice(hit);
                self.guns[k].cooldown = BEAM_DWELL.get();
            }
            return (aim, now);
        };
        // Half way through the cut, so slices still overlap at the far end.
        // The gunner may have swung past the ship by now, so with nothing in line
        // go by the full reach.
        let deep = now.or(old).map_or(BEAM_REACH.get(), |h| h.range) + BEAM_DEPTH.get() * 0.5;
        // The cut stays where it was, but the beam comes out of the muzzle, wherever
        // that is by now. From where it was, it could pass through this ship.
        let cut = last.0 + last.1 * deep;
        let last = (aim.0, (cut - aim.0).normalize_or(aim.1));
        let old = self.beam_hit(last);
        let gap = cut.distance(aim.0 + aim.1 * deep);
        if gap < SLICE_STEP {
            if let Some(hit) = now.filter(|_| self.guns[k].cooldown <= 0.) {
                let deep = self.slice(hit);
                self.scorch(aim, hit.range + deep, BEAM_SLASH.get());
                self.guns[k].cooldown = BEAM_DWELL.get();
                return (aim, now);
            }
            return (last, old);
        }
        let n = (gap / SLICE_STEP).ceil().min(200.) as usize;
        for j in 1..=n {
            let t = j as f32 / n as f32;
            let line = (last.0.lerp(aim.0, t), last.1.lerp(aim.1, t).normalize());
            if let Some(hit) = self.beam_hit(line) {
                let deep = self.slice(hit);
                self.scorch(line, hit.range + deep, BEAM_SLASH.get());
                self.guns[k].cooldown = BEAM_DWELL.get();
                return (line, Some(hit));
            }
        }
        (aim, None)
    }
    /// What the beam meets along a line. Never the ship that it is mounted on.
    fn beam_hit(&self, line: (Vec3, Vec3)) -> Option<Strike> {
        let hit = self.reach(line.0, line.1, BEAM_REACH.get())?;
        (hit.ship != self.slot || hit.body.is_some()).then_some(hit)
    }
    /// What a shot at some place in this ship hits, as the gunner is told.
    pub(crate) fn name_at(&self, p: Vec3) -> &'static str {
        match self.ship.tile_pod(p) {
            Some(i) => self.ship.pods[i].spec.name,
            None if self.ship.pods.is_empty() => crate::drill::named(self.hull.get(p.floor().as_ivec3())),
            None => "HULL",
        }
    }
    /// Burn everyone in the way of the beam except whoever aims it.
    pub(crate) fn scorch(&mut self, line: (Vec3, Vec3), far: f32, harm: f32) {
        let end = line.0 + line.1 * far;
        self.hit_bot(self.global(line.0), self.global(end), BEAM_WIDTH.get(), harm);
        for (who, part, _) in self.people_on(line.0, end, BEAM_WIDTH.get()) {
            if who == self.id {
                continue;
            }
            self.wound(who, part, harm, true, "THE BEAM CUTTER");
            if who >= crate::body::FOE {
                self.tell(self.id, "HIT");
            }
        }
    }
    /// Cut straight through whatever was hit. Returns how deep it went.
    fn slice(&mut self, hit: Strike) -> f32 {
        // Begin a little early, or slivers are left standing on rounded edges.
        let edge = hit.at - hit.dir * 8.;
        if let Some(i) = hit.body.and_then(|id| self.debris.find(id)) {
            let mut left = BEAM_BURN.get();
            let mut end = hit.at;
            for n in 0..=BEAM_DEPTH.count() {
                end = hit.at + hit.dir * n as f32;
                let b = &self.debris.bodies[i];
                left -= (self.debris.cell(b, end.floor().as_ivec3()) != 0) as u8 as f32;
                if left <= 0. {
                    break;
                }
            }
            self.debris.cut(i, edge, end, BEAM_WIDTH.get());
            return end.distance(hit.at);
        }
        self.aboard(hit.ship, |s| {
            s.provoke();
            if s.stone {
                return 1.;
            }
            let mut left = BEAM_BURN.get();
            let mut run = Some(edge);
            let mut last = hit.at;
            for n in 0..=BEAM_DEPTH.count() {
                let p = hit.at + hit.dir * n as f32;
                let solid = s.hull.get(p.floor().as_ivec3()) != 0;
                if solid {
                    left -= s.ship.toughness(p);
                }
                // A piece at a time, which is quicker than one long cut.
                let from = *run.get_or_insert(p);
                if from.distance(p) > 14. {
                    s.hull.cut(from, p, BEAM_WIDTH.get());
                    run = Some(p);
                }
                last = p;
                if left <= 0. {
                    break;
                }
            }
            if let Some(from) = run {
                s.hull.cut(from, last, BEAM_WIDTH.get());
            }
            s.crack();
            last.distance(hit.at)
        })
    }
    /// Turn a direction by up to `most` radians.
    pub(crate) fn scatter(&mut self, d: Vec3, most: f32) -> Vec3 {
        let n = self.ordnance.roll();
        let (x, y) = d.any_orthonormal_pair();
        let a = noise(n) * std::f32::consts::TAU;
        let r = noise(n ^ 0x5bd1e995).sqrt() * most;
        (d + (x * crate::maths::cos(a) + y * crate::maths::sin(a)) * r).normalize()
    }
    pub(crate) fn step_shots(&mut self) {
        let mut shots = std::mem::take(&mut self.ordnance.shots);
        shots.retain_mut(|s| {
            self.doer = s.gunner;
            s.life -= DT;
            let from = s.pos;
            s.pos += s.velocity * DT;
            if s.spent {
                let a = self.local(from);
                let way = self.local(s.pos) - a;
                return s.life > 0. && self.strike(a, way.normalize_or_zero(), way.length()).is_none();
            }
            let kill = self.ordnance.torpedoes.iter().position(|t| {
                if t.owner == s.owner {
                    return false;
                }
                // Closest approach during this tick.
                let (p, v) = (from - t.pos, s.velocity - t.velocity);
                let when = (-p.dot(v) / v.length_squared().max(1e-6)).clamp(0., DT);
                (p + v * when).length() < if s.quiet { GUARD_NEAR.get() } else { NEAR_MISS }
            });
            if let Some(i) = kill {
                self.shoot_down(i);
                if !s.slug {
                    return false;
                }
            }
            // Point defense shells burst before they do any harm.
            if !s.quiet && self.hit_drone(from, s.pos, s.bite()) {
                self.score(s.gunner, Outcome::Hit, s.pos, Vec3::ZERO);
                if !s.slug {
                    return false;
                }
            }
            let harm = crate::arms::wounds(s).0;
            if let Some(t) = self.hit_bot(from, s.pos, s.radius, harm).filter(|_| !s.slug) {
                self.score(s.gunner, Outcome::Hit, s.pos, Vec3::ZERO);
                if s.bomb {
                    self.go_off(from + (s.pos - from) * t, None);
                }
                return false;
            }
            self.speed_on(s, from);
            s.punch > 0. && s.life > 0.
        });
        self.doer = 0;
        self.ordnance.shots.extend(shots);
    }
    /// Move one round along, through people and hulls in the order it meets them.
    fn speed_on(&mut self, s: &mut Shot, from: Vec3) {
        let mut met = self.sweep_people(&self.folk_aboard(), from, s.pos, s.radius);
        met.retain(|m| m.0 != s.gunner);
        let (harm, kill) = crate::arms::wounds(s);
        let wall = match met.is_empty() {
            true => None,
            false => self.meets(from, s.pos),
        };
        let far = wall.as_ref().map_or(from.distance(s.pos) * 20., |w| w.1);
        let mut wall = wall.as_ref().map_or(1., part_of);
        if !met.is_empty() && !s.slug {
            let piece = self.pieces_on(from, s.pos).first().map(|p| p.0 / (from.distance(s.pos) * 20.).max(1e-3));
            wall = piece.map_or(wall, |p| p.min(wall));
        }
        // Anything but a slug stops in the first person.
        if let Some(&(id, part, t, _)) = met.first().filter(|_| !s.slug) {
            if t <= wall {
                self.shot(id, part, harm, s.harm.is_some(), kill);
                self.score(s.gunner, Outcome::Hit, from + (s.pos - from) * t, Vec3::ZERO);
                if s.gunner < crate::body::FOE && s.harm.is_some() {
                    self.tell(s.gunner, "HIT");
                }
                if s.bomb {
                    self.go_off(from + (s.pos - from) * t, None);
                }
                s.punch = 0.;
                return;
            }
        }
        self.pierce(s, from);
        if s.slug {
            // No farther than it got.
            let end = match s.punch > 0. {
                true => 1.,
                false => wall + RAIL_PUNCH.get() / far.max(1e-3),
            };
            for (id, part, t, _) in met {
                if t <= end {
                    self.shot(id, part, harm, s.harm.is_some(), kill);
                }
            }
        }
    }
    /// One shell against the hull. True when a chip breaks out.
    fn wear_down(&mut self, p: Vec3, dir: Vec3) -> bool {
        let spot = crate::index(p.floor().as_ivec3()) / crate::CELLS;
        let need = CHAIN_CHIP.get() * self.ship.toughness(p);
        let wear = self.wear.entry(spot).or_default();
        *wear += 1.;
        if *wear < need {
            return false;
        }
        *wear = 0.;
        self.gouge(p, p + dir * 1.5, 1.6);
        true
    }
    /// Send a shell that did not get through off to some side, `at` being in front of
    /// where it hit this ship.
    fn glance(&mut self, shot: &mut Shot, at: Vec3, dir: Vec3) {
        // Out of the hull is where most of the empty cells around are.
        let c = at.floor().as_ivec3();
        let mut out = Vec3::ZERO;
        for n in 0..343 {
            let d = glam::IVec3::new(n % 7, n / 7 % 7, n / 49) - 3;
            if self.hull.get(c + d) == 0 {
                out += d.as_vec3();
            }
        }
        let out = out.normalize_or(-dir);
        let n = self.ordnance.roll();
        let r = |k: u32| noise(n ^ (k * 0x5bd1e995));
        let (x, y) = out.any_orthonormal_pair();
        let round = r(0) * std::f32::consts::TAU;
        let side = x * crate::maths::cos(round) + y * crate::maths::sin(round);
        let way = (side + out * (0.05 + 0.6 * r(1))).normalize();
        shot.pos = self.soon(self.global(at));
        let speed = shot.velocity.length() * (0.1 + 0.2 * r(2));
        shot.velocity = self.drift(shot.pos) + self.flight.attitude * way * speed;
        shot.life = 0.3 + 0.5 * r(3);
        shot.punch = 1.;
        shot.spent = true;
    }
    /// Drill through whatever is between `from` and where the shot is now.
    /// Loose pieces in the way of a shot, up to a share of the way that it goes in this
    /// tick. They get a hole and a push. Only a slug goes on from there.
    fn tear(&mut self, shot: &mut Shot, from: Vec3, share: f32) {
        let to = from + (shot.pos - from) * share;
        let small = shot.quiet || shot.harm.is_some();
        for (_, id, at, way) in self.pieces_on(from, to) {
            let Some(i) = self.debris.find(id) else { continue };
            let b = &self.debris.bodies[i];
            let (place, drift) = (b.point(at), b.velocity);
            let dir = shot.velocity.normalize_or_zero();
            let by = if shot.by.is_empty() { "SMALL_ARMS" } else { shot.by };
            if shot.bomb {
                shot.punch = 0.;
                self.go_off(place - dir * 0.05, None);
                self.knock(id, place, dir * 4.);
            } else if small {
                shot.punch = 0.;
                self.knock(id, place, shot.velocity * BULLET_MASS);
                self.burst("hit", by, place, -dir, drift, 1.);
            } else if shot.slug {
                let start = shot.punch;
                let mut end = at;
                for n in 0..=(b.size.as_vec3().length() as usize) {
                    let p = at + way * n as f32;
                    if self.debris.cell(b, p.floor().as_ivec3()) != 0 {
                        (end, shot.punch) = (p, shot.punch - 1.);
                    }
                    if shot.punch <= 0. {
                        break;
                    }
                }
                let kick = 10. * (start - shot.punch.max(0.)) / RAIL_PUNCH.get();
                self.debris.cut(i, at, end, shot.radius);
                self.knock(id, place, dir * kick);
                self.burst("hit", by, place, -dir, drift, 1.);
            } else {
                shot.punch = 0.;
                self.debris.cut(i, at, at + way * 2., shot.radius);
                self.knock(id, place, shot.velocity * SHELL_MASS);
                self.burst("hit", by, place, -dir, drift, 1.);
            }
            if !small {
                self.tell(shot.gunner, "HIT   /   SCRAP");
            }
            if shot.punch <= 0. {
                return;
            }
        }
    }
    fn pierce(&mut self, shot: &mut Shot, from: Vec3) {
        let hit = self.meets(from, shot.pos);
        self.tear(shot, from, hit.as_ref().map_or(1., part_of));
        let Some((hit, far)) = hit.filter(|_| shot.punch > 0.) else {
            return;
        };
        if shot.quiet || shot.harm.is_some() {
            shot.punch = 0.;
            if shot.harm.is_some() {
                let by = if shot.by.is_empty() { "SMALL_ARMS" } else { shot.by };
                self.aboard(hit.ship, |s| s.burst_here("hit", by, hit.at - hit.dir, -hit.dir, 1.));
            }
            return;
        }
        if self.stony(hit.ship) {
            // It bursts on the rock.
            shot.punch = 0.;
            let p = self.aboard(hit.ship, |s| s.global(hit.at));
            self.burst("hit", "ROCK", p, -shot.velocity.normalize_or_zero(), Vec3::ZERO, 1.);
            return;
        }
        if shot.bomb {
            shot.punch = 0.;
            let at = self.aboard(hit.ship, |s| s.global(hit.at - hit.dir));
            let own = hit.ship == shot.owner;
            let name = self.aboard(hit.ship, |s| s.name_at(hit.at + hit.dir * 0.5));
            self.score_ship(shot.gunner, &hit, false);
            self.go_off(at, Some(hit));
            self.tell(
                shot.gunner,
                if own {
                    "YOU HIT YOUR OWN SHIP".to_owned()
                } else {
                    format!("HIT   /   {name}")
                },
            );
            if self.mate.is_some() && !own {
                self.each_crew(|s| {
                    if s.id != shot.gunner && s.slot == hit.ship {
                        s.notify(format!("HULL HIT   /   {name}"));
                    }
                });
            }
            return;
        }
        let start = shot.punch;
        let mut stopped = false;
        let by = shot.by;
        let armor = self.aboard(hit.ship, |s| s.ship.armored(hit.at + hit.dir * 0.5));
        let struck = self.aboard(hit.ship, |s| {
            let mut run: Option<Vec3> = None;
            let mut last = hit.at;
            s.burst_here("hit", by, hit.at - hit.dir, -hit.dir, 1.);
            let bore = |s: &mut Sim, a: Vec3, b: Vec3| {
                let r = shot.radius / s.ship.toughness(a).sqrt();
                s.gouge(a, b, r);
            };
            // Splinters and a shock on the inside of every wall.
            let burst = |s: &mut Sim, p: Vec3, big: bool| {
                if !s.indoors(p) {
                    return;
                }
                s.burst_here("spall", by, p, hit.dir, 1.);
                s.spall(p, hit.dir, if big { RAIL_SPLINTERS } else { CHAIN_SPLINTERS }.count());
                if big {
                    s.concuss(p, RAIL_SHOCK_REACH.get(), RAIL_SHOCK.get(), "A RAILGUN SLUG");
                }
            };
            for n in 0..=(far - hit.range).ceil() as usize {
                let p = hit.at + hit.dir * n as f32;
                let solid = s.hull.get(p.floor().as_ivec3()) != 0;
                if solid {
                    shot.punch -= s.ship.toughness(p);
                    let name = s.name_at(p);
                    if !shot.seen.contains(&name) {
                        shot.seen.push(name);
                    }
                    // Shells tear up equipment, but the hull itself stops them.
                    if !shot.slug && s.ship.gear_at(p.floor().as_ivec3()).is_none() {
                        shot.punch = 0.;
                        stopped = !s.wear_down(p, hit.dir);
                        // Chips add up until one goes through.
                        if let Some(p) = s.broke_through(p, hit.dir, 6.).filter(|_| !stopped) {
                            burst(s, p, false);
                        }
                        last = p - hit.dir;
                        break;
                    }
                }
                match run {
                    None if solid => {
                        shot.punch -= HULL_LAYER.get();
                        run = Some(p);
                    }
                    Some(begun) if !solid => {
                        bore(s, begun, last);
                        burst(s, p + hit.dir, shot.slug);
                        run = None;
                    }
                    // Long bores are cut a piece at a time, which is quicker.
                    Some(begun) if begun.distance(p) > 14. => {
                        bore(s, begun, p);
                        run = Some(p);
                    }
                    _ => {}
                }
                last = p;
                if shot.punch <= 0. {
                    break;
                }
            }
            if let Some(begun) = run {
                bore(s, begun, last);
            }
            // Whatever stood in the rooms on its way.
            if !stopped {
                s.set_off(hit.at, last, 1.);
            }
            if !stopped {
                s.crack();
            }
            if shot.slug {
                let kick = 10. * (start - shot.punch.max(0.)) / RAIL_PUNCH.get();
                let at = s.global(hit.at);
                s.shove(at, shot.velocity.normalize_or_zero() * kick);
            }
            if stopped {
                s.glance(shot, last, hit.dir);
            }
            s.slot
        });
        // Shells keep coming, and most leave only a scratch until one goes through.
        self.score_ship(shot.gunner, &hit, stopped || armor);
        let rooms = shot.seen.join(", ");
        let own = struck == shot.owner;
        self.tell(
            shot.gunner,
            if own {
                "YOU HIT YOUR OWN SHIP".to_owned()
            } else if stopped && shot.seen.len() == 1 {
                format!("HULL HOLDS   /   {rooms}")
            } else {
                format!("HIT   /   {rooms}")
            },
        );
        if self.mate.is_some() && !own {
            self.each_crew(|s| {
                if s.id != shot.gunner && s.slot == struck {
                    s.notify(format!("HULL HIT   /   {rooms}"));
                }
            });
        }
    }
}
