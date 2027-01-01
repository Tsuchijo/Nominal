//! The heavier guns: the autocannon, artillery, the pulse laser, the burst railgun
//! and the frag cannon. gunnery.rs has what all guns share.
use crate::{
    hits::Outcome,
    encounter::Strike,
    gunnery::Shot,
    modules::Stat,
    ship::Device,
    sim::{Sim, DT},
    torpedo::{Flash, Frag, Torpedo, SALVO},
    tune::*,
};
use glam::{IVec3, Vec3};
// How hard each of them hits is in balance.toml. Whatever is cut gets less with
// toughness.
/// How far from a torpedo a pulse still kills it, in metres.
const NEAR: f32 = 0.35;
impl Sim {
    pub(crate) fn flash(&mut self, by: &'static str, a: Vec3, b: Vec3, life: f32, size: f32) {
        self.ordnance.flashes.push(Flash {
            a,
            b,
            age: 0.,
            life,
            size,
            by,
        });
    }
    /// What all of these check before a shot. Returns where it starts.
    fn cock(&mut self, k: usize) -> Option<Vec3> {
        if self.guns[k].cooldown > 0. || !self.ready(k) {
            return None;
        }
        if self.guns[k].kind.ammo().is_some() && !self.loaded(k) {
            return None;
        }
        self.muzzle(k)
    }
    /// Start the wait for the next shot, and take a round.
    fn spend(&mut self, k: usize, cooldown: f32, pulse: f32) {
        let g = &mut self.guns[k];
        (g.cooldown, g.pulse) = (cooldown, pulse);
        self.ship.pods[g.pod].rounds -= 1.;
        self.count_shot();
    }
    /// One round of high explosive.
    pub(crate) fn pound(&mut self, k: usize) {
        let Some(muzzle) = self.cock(k) else { return };
        self.spend(k, AUTO_CYCLE.get(), 0.55);
        let d = self.flight.attitude * self.guns[k].ahead();
        let from = self.global(muzzle);
        let aim = self.scatter(d, AUTO_SPREAD.get());
        let velocity = self.drift(from) + aim * AUTO_SPEED.get();
        self.shove(from, d * -3.);
        self.muzzle_burst(k, from, aim);
        let by = self.gun_id(k);
        self.ordnance.shots.push(Shot {
            gunner: self.id,
            bomb: true,
            by,
            ..Shot::shell(from, velocity, self.slot)
        });
    }
    /// A round of high explosive goes off against a hull. `p` is where, in space.
    pub(crate) fn go_off(&mut self, p: Vec3, hit: Option<Strike>) {
        let (out, drift) = match &hit {
            Some(h) => self.aboard(h.ship, |s| (s.flight.attitude * s.outward(h.at, h.dir), s.drift(p))),
            None => (Vec3::Y, Vec3::ZERO),
        };
        self.burst("blast", "SHELL", p, out, drift, 1.);
        let at = self.local(p);
        self.concuss(at, AUTO_SHOCK_REACH.get(), AUTO_SHOCK.get(), "AN EXPLOSIVE SHELL");
        self.blow(p, 3., 4.);
        let Some(hit) = hit else { return };
        self.aboard(hit.ship, |s| {
            let tough = s.ship.toughness(hit.at + hit.dir * 0.5);
            let cell = (hit.at + hit.dir * 0.5).floor().as_ivec3();
            if s.ship.gear_at(cell).is_some() {
                let end = hit.at + hit.dir * (AUTO_GEAR_DEPTH.get() / tough);
                s.gouge(hit.at, end, AUTO_GEAR_HOLE.get() / tough.sqrt());
            } else {
                let out = s.outward(hit.at, hit.dir);
                s.dish(hit.at, out, AUTO_DISH.get(), AUTO_DISH_DEPTH.get() / tough);
                let end = hit.at - out * (AUTO_HOLE_DEPTH.get() / tough);
                s.gouge(hit.at, end, AUTO_HOLE.get());
                // The surface around it is gone, so begin from where the round was.
                if let Some(inner) = s.broke_through(hit.at, -out, hit.at.distance(end) + 2.) {
                    s.spall(inner, -out, AUTO_SPLINTERS.count());
                }
            }
            s.crack();
            s.shove(p, s.flight.attitude * hit.dir * 4.);
        });
    }
    /// Take the surface off around a place, without going any deeper than `deep`.
    fn dish(&mut self, at: Vec3, out: Vec3, round: f32, deep: f32) {
        let mid = at + out * (round - deep);
        self.gouge(mid, mid, round);
    }
    /// Cells of hull that used to be in front of a place, for something that came
    /// in along `dir`.
    fn pit(&self, at: Vec3, dir: Vec3) -> f32 {
        let gone = (1..=16).filter(|n| {
            let c = (at - dir * *n as f32).floor().as_ivec3();
            crate::inside(c) && self.blueprint[crate::index(c)] != 0
        });
        gone.count() as f32
    }
    /// Which way is out of the hull at a place on it, for something that came in
    /// along `dir`. Goes by the hull as it was built, or else the slope of a pit
    /// would turn the next one sideways.
    fn outward(&self, at: Vec3, dir: Vec3) -> Vec3 {
        let c = (at - dir * self.pit(at, dir)).floor().as_ivec3();
        let mut sum = Vec3::ZERO;
        for x in -4..=4 {
            for y in -4..=4 {
                for z in -4..=4 {
                    let o = IVec3::new(x, y, z);
                    let p = c + o;
                    if !crate::inside(p) || self.blueprint[crate::index(p)] == 0 {
                        sum += o.as_vec3();
                    }
                }
            }
        }
        let out = sum.normalize_or(-dir);
        // An edge or a thin plate can be open on the far side as well.
        if out.dot(dir) < -0.1 {
            out
        } else {
            -dir
        }
    }
    /// A heavy shell. It flies like a torpedo without a motor.
    pub(crate) fn lob(&mut self, k: usize) {
        let own = self.ordnance.torpedoes.iter();
        let own = own.filter(|t| t.owner == self.slot).count();
        if own >= SALVO && self.guns[k].cooldown <= 0. {
            self.notify("TOO MANY WARHEADS IN FLIGHT");
            return;
        }
        let Some(muzzle) = self.cock(k) else { return };
        self.spend(k, HEAVY_CYCLE.get(), 0.8);
        let pos = self.global(muzzle);
        let base = self.drift(pos);
        let rotation = (self.flight.attitude * self.guns[k].orientation()).normalize();
        let d = rotation * Vec3::NEG_Z;
        self.ordnance.torpedoes.push(Torpedo {
            id: crate::track::serial(),
            pos,
            velocity: base + d * HEAVY_SPEED.get(),
            rotation,
            aim: rotation,
            age: 0.,
            guided: false,
            operator: self.id,
            owner: self.slot,
            base,
            shell: true,
        });
        self.shove(pos, d * -20.);
        self.muzzle_burst(k, pos, d);
        self.notify("SHELL AWAY");
    }
    /// One pulse. It is there at once, and burns off a little of the surface.
    pub(crate) fn zap(&mut self, k: usize) {
        let Some(muzzle) = self.cock(k) else { return };
        let g = &mut self.guns[k];
        (g.cooldown, g.pulse) = (PULSE_CYCLE.get(), PULSE_TIME.get());
        let (dir, outside) = (g.ahead(), g.outside);
        self.count_shot();
        let g = &self.guns[k];
        let pod = &self.ship.pods[g.pod];
        let (id, draw) = (pod.spec.id, pod.stats.get(Stat::Shot));
        self.ship.set_load(Device::Pulse, id, draw);
        self.ship.solve(0.);
        let hit = self.reach(muzzle, dir, PULSE_REACH.get());
        let mut far = hit.map_or(PULSE_REACH.get(), |h| h.range);
        let mut hit = hit;
        // Whatever is in front of that takes it instead.
        let (from, way) = (self.global(muzzle), self.flight.attitude * dir);
        let met = self.ordnance.torpedoes.iter().enumerate();
        let met = met.filter(|(_, t)| t.owner != self.slot);
        let met = met.filter_map(|(i, t)| {
            let to = t.pos - from;
            let along = to.dot(way);
            let near = (to - way * along).length() < NEAR;
            (near && along > 0. && along * 20. < far).then_some((i, along * 20.))
        });
        let mut what = None;
        if let Some((i, at)) = met.min_by(|a, b| a.1.total_cmp(&b.1)) {
            (far, hit, what) = (at, None, Some("WARHEAD"));
            self.score(self.id, Outcome::Hit, from + way * (at * 0.05), Vec3::ZERO);
            self.shoot_down(i);
        }
        let end = from + way * (far * 0.05);
        // Drones are small, so it goes into them and leaves them in one piece.
        if self.hit_drone(from, end, (PULSE_WIDTH.get(), PULSE_DEPTH.get())) {
            (hit, what) = (None, Some("DRONE"));
            self.score(self.id, Outcome::Hit, end, Vec3::ZERO);
        }
        if self.hit_bot(from, end, 1.5, PULSE_HARM.get()).is_some() {
            (hit, what) = (None, Some("REPAIR BOT"));
            self.score(self.id, Outcome::Hit, end, Vec3::ZERO);
        }
        for (who, part, t) in self.people_on(muzzle, muzzle + dir * far, 1.5) {
            if who != self.id {
                self.wound(who, part, PULSE_HARM.get(), true, "A PULSE LASER");
                (far, hit, what) = (far * t, None, Some("SOMEBODY"));
                self.score(self.id, Outcome::Hit, from + way * (far * 0.05), Vec3::ZERO);
                break;
            }
        }
        let end = from + way * (far * 0.05);
        let clear = if outside { 2. } else { 55. };
        let start = from + way * (far * 0.5).min(clear) * 0.05;
        let by = self.gun_id(k);
        self.flash(by, start, end, 0.12, 0.09);
        if let Some(name) = what {
            self.notify(format!("PULSE   /   {name}"));
            return;
        }
        let Some(hit) = hit else { return };
        self.burst("hit", by, end, -way, Vec3::ZERO, 1.);
        if let Some(i) = hit.body.and_then(|id| self.debris.find(id)) {
            let c = hit.at - hit.dir * (PULSE_WIDTH.get() - PULSE_DEPTH.get());
            self.debris.cut(i, c, c, PULSE_WIDTH.get());
            // What boils off pushes the rest away.
            self.knock(self.debris.bodies[i].id, end, way * 0.15);
            self.notify("PULSE   /   SCRAP");
            return;
        }
        self.score_ship(self.id, &hit, false);
        let name = self.aboard(hit.ship, |s| {
            let name = s.name_at(hit.at + hit.dir * 0.5);
            if s.stone {
                s.provoke();
                return "ROCK";
            }
            let tough = s.ship.toughness(hit.at + hit.dir * 0.5);
            let out = s.outward(hit.at, hit.dir);
            let pit = s.pit(hit.at, hit.dir);
            let cell = (hit.at + hit.dir * 0.5).floor().as_ivec3();
            let clouded = match s.ship.gear_at(cell) {
                None => (pit / PULSE_CLOUD.get()).powi(2),
                Some(_) => pit / PULSE_CLOUD_GEAR.get(),
            };
            let deep = PULSE_DEPTH.get() / tough.sqrt() / (1. + clouded);
            // Hits are given by the middle of a cell, and depth is from its face.
            s.dish(hit.at + out * 0.5, out, PULSE_WIDTH.get(), deep);
            s.crack();
            name
        });
        self.notify(format!("PULSE   /   {name}"));
    }
    /// The first slug of a volley. `step_volleys` sends the others after it.
    pub(crate) fn volley(&mut self, k: usize) {
        let Some(muzzle) = self.cock(k) else { return };
        let g = &mut self.guns[k];
        (g.left, g.gunner) = ((BURST_VOLLEY.count() - 1) as u8, self.id);
        self.spit(k, muzzle);
        self.notify("VOLLEY AWAY");
    }
    fn spit(&mut self, k: usize, muzzle: Vec3) {
        self.spend(k, BURST_CYCLE.get(), 0.65);
        let g = &mut self.guns[k];
        g.gap = BURST_GAP.get();
        let (gunner, dir) = (g.gunner, g.ahead());
        let pod = &self.ship.pods[g.pod];
        let (id, draw) = (pod.spec.id, pod.stats.get(Stat::Shot));
        self.ship.set_load(Device::Rail, id, draw);
        self.ship.solve(0.);
        let from = self.global(muzzle);
        let d = self.flight.attitude * dir;
        let aim = self.scatter(d, BURST_SPREAD.get());
        let velocity = self.drift(from) + aim * BURST_SPEED.get();
        self.shove(from, d * -5.);
        self.muzzle_burst(k, from, aim);
        let by = self.gun_id(k);
        self.ordnance.shots.push(Shot {
            gunner,
            punch: BURST_PUNCH.get(),
            radius: BURST_HOLE.get(),
            by,
            ..Shot::slug(from, velocity, self.slot)
        });
    }
    pub(crate) fn step_volleys(&mut self) {
        for k in 0..self.guns.len() {
            let g = &mut self.guns[k];
            if g.left == 0 {
                continue;
            }
            g.gap -= DT;
            if g.gap > 0. {
                continue;
            }
            g.left -= 1;
            let pod = &self.ship.pods[g.pod];
            let able = pod.terminal && pod.connected && pod.rounds >= 1. && !self.ship.tripped;
            match self.muzzle(k).filter(|_| able) {
                Some(muzzle) => self.spit(k, muzzle),
                None => self.guns[k].left = 0,
            }
        }
    }
    /// A cloud of fragments.
    pub(crate) fn shred(&mut self, k: usize) {
        let Some(muzzle) = self.cock(k) else { return };
        self.spend(k, FRAG_CYCLE.get(), 0.7);
        let dir = self.guns[k].ahead();
        let from = self.global(muzzle);
        let own = self.drift(from);
        for (n, spread) in [(FRAG_CORE, FRAG_CORE_SPREAD), (FRAG_HALO, FRAG_HALO_SPREAD)] {
            for _ in 0..n.count() {
                let d = self.scatter(dir, spread.get());
                // Its own ship is not in the way of any of them.
                if self.hull.pick_within(muzzle, d, 900.).is_some() {
                    continue;
                }
                let fast = 0.85 + 0.3 * crate::torpedo::noise(self.ordnance.roll());
                self.ordnance.frags.push(Frag {
                    pos: from,
                    velocity: own + self.flight.attitude * d * FRAG_SPEED.get() * fast,
                    life: FRAG_LIFE.get(),
                    punch: 1,
                    splinter: false,
                    by: self.id,
                    // The cell that it hits is the first.
                    bite: ((FRAG_DEPTH.get() - 1.).max(0.), FRAG_HOLE.get()),
                    harm: FRAG_HARM.get(),
                    swath: FRAG_SWATH.get(),
                });
            }
        }
        let d = self.flight.attitude * dir;
        self.shove(from, d * -15.);
        self.muzzle_burst(k, from, d);
        self.notify("FRAGMENTS AWAY");
    }
}
