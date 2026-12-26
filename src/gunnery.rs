//! Crewed guns, and everything they throw. Shots live in world space, in
//! metres, and take time to arrive.
use crate::{
    modules::{Stat, System},
    ship::Device,
    sim::{Sim, DT},
    torpedo::{noise, Flash},
};
use glam::{Quat, Vec3};
pub const SEAT: Vec3 = Vec3::new(213., 66., 150.);
/// Muzzle speeds in metres per second.
pub const SLUG: f32 = 600.;
pub const SHELL: f32 = 400.;
/// Cells of plain hull each can go through. A room's wall is seven thick.
const SLUG_PUNCH: f32 = 60.;
const SHELL_PUNCH: f32 = 12.;
/// Extra lost on breaking into each layer, so thin doors count for something.
const LAYER: f32 = 8.;
/// Seconds between shots.
const RAIL_CYCLE: f32 = 1.8;
const CHAIN_CYCLE: f32 = 0.05;
/// Reach of the beam cutter, in cells. 30 m.
pub const BEAM_REACH: f32 = 600.;
/// The beam bites this often, this deep and this wide.
const BITE: f32 = 0.1;
const BITE_DEPTH: f32 = 5.;
const BITE_RADIUS: f32 = 2.4;
/// How far from a torpedo a round still kills it, in metres.
const NEAR_MISS: f32 = 0.5;
pub struct Turret {
    pub pod: usize,
    pub pivot: Vec3,
    /// Orientation of the mount in the hull.
    pub base: Quat,
    pub yaw: f32,
    pub pitch: f32,
    pub cooldown: f32,
    pub pulse: f32,
    /// Railgun, Chaingun, Beam or Torpedo.
    pub kind: System,
}
impl Turret {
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
            _ => Device::Rail,
        }
    }
    /// Fires for as long as the trigger is held.
    pub fn automatic(&self) -> bool {
        matches!(self.kind, System::Chaingun | System::Beam)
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
    /// From point defense. Bursts against a hull without harming it.
    pub quiet: bool,
    /// Rooms it has gone through.
    pub seen: Vec<&'static str>,
}
impl Shot {
    fn slug(pos: Vec3, velocity: Vec3, owner: usize) -> Self {
        Self {
            pos,
            velocity,
            life: 3.,
            punch: SLUG_PUNCH,
            radius: 2.6,
            owner,
            gunner: owner,
            slug: true,
            quiet: false,
            seen: Vec::new(),
        }
    }
    pub(crate) fn shell(pos: Vec3, velocity: Vec3, owner: usize) -> Self {
        Self {
            life: 2.5,
            punch: SHELL_PUNCH,
            radius: 1.6,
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
        match self.guns[k].kind {
            System::Torpedo => self.launch(k),
            System::Chaingun => self.rattle(k),
            System::Beam => self.burn(k),
            _ => self.rail(k),
        }
    }
    /// The trigger is held down.
    pub(crate) fn hold(&mut self) {
        if self.gunner().is_some_and(|k| self.guns[k].automatic()) {
            self.fire();
        }
    }
    fn ready(&mut self, k: usize) -> bool {
        let g = &self.guns[k];
        let pod = &self.ship.pods[g.pod];
        let pulsed = g.kind != System::Chaingun;
        let fed = self.ship.live_at(g.device(), pod.spec.id)
            && (!pulsed || !self.ship.tripped && self.ship.supply && pod.connected);
        if !fed {
            self.notify(format!("{}  /  CHECK FEED AND BREAKER", pod.spec.name));
        }
        fed
    }
    fn loaded(&mut self, k: usize) -> bool {
        let pod = &self.ship.pods[self.guns[k].pod];
        if pod.rounds >= 1. {
            return true;
        }
        self.notify(if pod.loading > 0. {
            format!("{}  /  LOADING", pod.spec.name)
        } else {
            format!("{} EMPTY  /  NOTHING FOR IT IN A MAGAZINE", pod.spec.name)
        });
        false
    }
    /// End of the barrel, if the whole way out to the glass is clear.
    fn muzzle(&mut self, k: usize) -> Option<Vec3> {
        let dir = self.basis()[0];
        let seat = self.guns[k].pivot;
        let out = self.guns[k].base * Vec3::NEG_Z;
        let mut p = self.pos;
        for i in 0..100 {
            p = self.pos + dir * (i as f32 * 0.45);
            if (p - seat).dot(out) > 32. {
                break;
            }
            if !matches!(self.hull.get(p.floor().as_ivec3()), 0 | 10) {
                self.notify("BARREL OBSTRUCTED");
                return None;
            }
        }
        Some(p)
    }
    /// Velocity of a point fixed to this ship.
    pub(crate) fn drift(&self, at: Vec3) -> Vec3 {
        self.flight.velocity + self.flight.omega.cross(at - self.flight.pos)
    }
    fn rail(&mut self, k: usize) {
        if self.guns[k].cooldown > 0. || !self.ready(k) || !self.loaded(k) {
            return;
        }
        let Some(muzzle) = self.muzzle(k) else {
            return;
        };
        let g = &mut self.guns[k];
        g.cooldown = RAIL_CYCLE;
        g.pulse = 0.65;
        let pod = &mut self.ship.pods[g.pod];
        pod.rounds -= 1.;
        let (id, shot) = (pod.spec.id, pod.stats.get(Stat::Shot));
        // The stock gun has no stats of its own.
        let shot = if shot > 0. { shot } else { 16. };
        self.ship.set_load(Device::Rail, id, shot);
        self.ship.solve(0.);
        let dir = self.basis()[0];
        let arm = self.flight.attitude * ((self.pos - self.flight.pivot) * 0.05);
        let o = self.flight.pos + arm;
        let d = self.flight.attitude * dir;
        let from = self.global(muzzle);
        let velocity = self.drift(from) + d * SLUG;
        if self.design.is_some() {
            // About what 0.16 m/s takes on a 60 T ship.
            self.shove(o, d * -10.);
        } else {
            self.flight.velocity -= d * 0.16;
            self.flight.omega -= arm.cross(d) * 0.006;
        }
        self.ordnance.flashes.push(Flash {
            a: self.global(muzzle + dir * 60.),
            b: self.global(muzzle + dir * 130.),
            age: 0.,
            life: 0.12,
            size: 0.2,
            hot: false,
        });
        self.ordnance.shots.push(Shot {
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
        let g = &mut self.guns[k];
        g.cooldown = CHAIN_CYCLE;
        g.pulse = 0.15;
        self.ship.pods[g.pod].rounds -= 1.;
        let d = self.flight.attitude * self.basis()[0];
        let from = self.global(muzzle);
        let aim = self.scatter(d, 0.005);
        let velocity = self.drift(from) + aim * SHELL;
        self.shove(from, d * -0.3);
        self.ordnance.shots.push(Shot {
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
        let dir = self.basis()[0];
        let g = &mut self.guns[k];
        g.pulse = 0.1;
        let bite = g.cooldown <= 0.;
        if bite {
            g.cooldown = BITE;
        }
        let pod = &self.ship.pods[g.pod];
        let (id, draw) = (pod.spec.id, pod.stats.get(Stat::Shot));
        self.ship.set_load(Device::Beam, id, draw);
        let hit = self.strike(muzzle, dir, BEAM_REACH);
        let end = self.global(muzzle + dir * hit.map_or(BEAM_REACH, |h| h.range));
        // Drawn afresh every tick.
        let mut glow = |a, b, size, hot| {
            self.ordnance.flashes.push(Flash {
                a,
                b,
                age: 0.,
                life: 0.016,
                size,
                hot,
            })
        };
        let start = self.flight.pos
            + self.flight.attitude * ((muzzle + dir * 55. - self.flight.pivot) * 0.05);
        glow(start, end, 0.07, false);
        let Some(hit) = hit else {
            self.notify("BEAM  /  NOTHING WITHIN 30 M");
            return;
        };
        glow(end, end, 0.35, true);
        if !bite {
            return;
        }
        let name = self.aboard(hit.other, |s| {
            let tough = s.ship.toughness(hit.at);
            let to = hit.at + hit.dir * (BITE_DEPTH / tough);
            s.hull.cut(hit.at, to, BITE_RADIUS / tough.sqrt());
            s.crack();
            s.ship
                .tile_pod(hit.at)
                .map_or("HULL", |i| s.ship.pods[i].spec.name)
        });
        self.notify(if hit.other {
            format!("CUTTING   /   {name}")
        } else {
            "CUTTING YOUR OWN SHIP".to_owned()
        });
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
            s.life -= DT;
            let from = s.pos;
            s.pos += s.velocity * DT;
            let kill = self.ordnance.torpedoes.iter().position(|t| {
                if t.owner == s.owner {
                    return false;
                }
                // Closest approach during this tick.
                let (p, v) = (from - t.pos, s.velocity - t.velocity);
                let when = (-p.dot(v) / v.length_squared().max(1e-6)).clamp(0., DT);
                (p + v * when).length() < NEAR_MISS
            });
            if let Some(i) = kill {
                self.shoot_down(i);
                if !s.slug {
                    return false;
                }
            }
            self.pierce(s, from);
            s.punch > 0. && s.life > 0.
        });
        self.ordnance.shots.extend(shots);
    }
    /// Drill through whatever is between `from` and where the shot is now.
    fn pierce(&mut self, shot: &mut Shot, from: Vec3) {
        let a = self.local(from);
        let way = self.local(shot.pos) - a;
        let far = way.length();
        let Some(hit) = self.strike(a, way.normalize_or_zero(), far) else {
            return;
        };
        if shot.quiet {
            shot.punch = 0.;
            return;
        }
        let start = shot.punch;
        let struck = self.aboard(hit.other, |s| {
            let mut run: Option<Vec3> = None;
            let mut last = hit.at;
            let bore = |s: &mut Sim, a: Vec3, b: Vec3| {
                let r = shot.radius / s.ship.toughness(a).sqrt();
                s.hull.cut(a, b, r);
            };
            for n in 0..=(far - hit.range).ceil() as usize {
                let p = hit.at + hit.dir * n as f32;
                let solid = s.hull.get(p.floor().as_ivec3()) != 0;
                if solid {
                    shot.punch -= s.ship.toughness(p);
                    let room = s.ship.tile_pod(p);
                    let name = room.map_or("HULL", |i| s.ship.pods[i].spec.name);
                    if !shot.seen.contains(&name) {
                        shot.seen.push(name);
                    }
                }
                match run {
                    None if solid => {
                        shot.punch -= LAYER;
                        run = Some(p);
                    }
                    Some(begun) if !solid => {
                        bore(s, begun, last);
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
            s.crack();
            if shot.slug {
                let kick = 10. * (start - shot.punch.max(0.)) / SLUG_PUNCH;
                let at = s.global(hit.at);
                s.shove(at, shot.velocity.normalize_or_zero() * kick);
            }
            s.slot
        });
        let rooms = shot.seen.join(", ");
        let own = struck == shot.owner;
        self.tell(
            shot.gunner,
            if own {
                "YOU HIT YOUR OWN SHIP".to_owned()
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
