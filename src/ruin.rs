//! What shots and explosions do to a ship beyond the holes they make: splinters
//! off the far side of a wall, fires, and modules that have taken so much that
//! they blow apart. Lasers do none of this.
use crate::{
    modules::System,
    parts::TILE,
    sim::Sim,
    torpedo::{noise, Flash, Frag},
};
use glam::{IVec3, Vec3, Vec3Swizzles};
/// Share of a module's cells that may be shot out of it before it comes apart.
pub const RUIN: f32 = 0.3;
/// Every cell torn out counts as this many, for the cracks around it.
const CRACKS: f32 = 2.;
/// Chance that a hole through wiring or through a machine starts a fire.
const SPARK: f32 = 0.35;
/// Splinters: metres per second, and seconds in flight.
const SPLINTER: f32 = 55.;
const SPLINTER_LIFE: f32 = 0.35;
impl Sim {
    /// Count what every module is made of, once it is built.
    pub(crate) fn tally_cells(&mut self) {
        for i in 0..self.ship.pods.len() {
            if self.ship.pods[i].bounds.is_some() {
                self.ship.pods[i].built = self.ship.pods[i].cells_left(&self.hull);
            }
        }
        for b in (0..crate::BRICKS).filter(|b| self.hull.counts[*b] > 0) {
            let at = crate::brick_origin(b).as_vec3() + 4.;
            if let Some(i) = self.ship.tile_pod(at) {
                self.ship.pods[i].built += self.hull.counts[b];
            }
        }
    }
    /// Tear a hole with something violent. Remembers what the module has been
    /// through, and may set it on fire.
    pub fn gouge(&mut self, a: Vec3, b: Vec3, r: f32) -> usize {
        self.provoke();
        let mid = ((a + b) * 0.5).floor().as_ivec3();
        let gear = self.ship.gear_at(mid);
        let pod = gear.or_else(|| self.ship.tile_pod(mid.as_vec3() + 0.5));
        let lit = self.cabin.is_some() && !self.derelict;
        let wired = lit && {
            let steps = (a.distance(b) / 2.).ceil().max(1.);
            (0..=steps as usize).any(|k| {
                let p = a.lerp(b, k as f32 / steps).floor().as_ivec3();
                let near = IVec3::AXES.into_iter().flat_map(|d| [d * 2, d * -2]);
                near.chain([IVec3::ZERO])
                    .any(|d| matches!(self.hull.get(p + d), 9 | 13))
            })
        };
        let n = self.hull.cut(a, b, r);
        let Some(i) = pod.filter(|_| n > 0) else {
            return n;
        };
        let p = &mut self.ship.pods[i];
        p.scars += n as f32 * CRACKS;
        let machine = !matches!(p.system, System::None) && gear.is_none();
        p.doomed |= !p.wrecked && p.built > 0 && p.scars > p.built as f32 * RUIN;
        if lit && (wired || machine) {
            let chance = if wired { SPARK } else { SPARK * 0.5 };
            if noise(self.ordnance.roll()) < chance {
                let way = (b - a).normalize_or(Vec3::X);
                // On whichever side there is air.
                let reach = |s: f32| (0..8).map(move |k| s * (2. + 3. * k as f32));
                let spots = reach(-1.).map(|k| (a + way * k, way));
                let spots = spots.chain(reach(1.).map(|k| (b + way * k, -way)));
                for (p, seat) in spots {
                    if self.hull.get(p.floor().as_ivec3()) == 0 && self.ignite(p, seat) {
                        break;
                    }
                }
            }
        }
        n
    }
    /// Whether a place is inside a room, rather than in a wall or in space.
    pub(crate) fn indoors(&self, p: Vec3) -> bool {
        self.hull.get(p.floor().as_ivec3()) == 0
            && match &self.cabin {
                Some(c) => c.at(p).is_some(),
                None => crate::sim::bay(&self.ship, self.design.is_some(), p).is_some(),
            }
    }
    /// Splinters fly off the inside of a wall where something came through.
    pub(crate) fn spall(&mut self, at: Vec3, dir: Vec3, n: usize) {
        let (pos, way) = (self.global(at), self.flight.attitude * dir);
        let own = self.drift(pos);
        for _ in 0..n {
            let d = self.scatter(way, 0.7);
            let fast = 0.6 + 0.8 * noise(self.ordnance.roll());
            self.ordnance.frags.push(Frag {
                by: self.doer,
                pos,
                velocity: own + d * SPLINTER * fast,
                life: SPLINTER_LIFE,
                punch: 1,
                splinter: true,
            });
        }
    }
    /// Blow apart whatever is due without waiting.
    pub fn fracture_now(&mut self) {
        self.fall_apart();
        self.fracture();
    }
    /// Blow apart every module that has had enough. Runs with the search for
    /// loose pieces.
    pub(crate) fn fall_apart(&mut self) -> Vec<&'static str> {
        let mut names = Vec::new();
        // Equipment goes along with the room it is bolted to.
        for i in 0..self.ship.pods.len() {
            let host = self.ship.pods[i].host;
            let gone = host.is_some_and(|h| self.ship.pods[h].doomed);
            let p = &mut self.ship.pods[i];
            p.doomed = (p.doomed || gone) && !p.wrecked;
        }
        for i in 0..self.ship.pods.len() {
            if self.ship.pods[i].doomed {
                if self.ship.pods[i].bounds.is_none() {
                    names.push(self.ship.pods[i].spec.name);
                }
                self.demolish(i);
            }
        }
        names
    }
    fn demolish(&mut self, i: usize) {
        let p = &mut self.ship.pods[i];
        p.doomed = false;
        p.wrecked = true;
        p.fuel = 0.;
        p.rounds = 0.;
        p.charge = 0.;
        let (center, gear, normal) = (p.center, p.bounds, p.normal);
        let bang = match p.system {
            System::Reactor | System::Tank | System::Torpedo | System::Magazine => 1.6,
            _ if gear.is_some() => 0.4,
            _ => 1.,
        };
        // Boxes to come away as pieces of their own, and which way.
        let mut boxes: Vec<(IVec3, IVec3, IVec3)> = Vec::new();
        let mut whole: Vec<(IVec3, IVec3)> = Vec::new();
        if let Some((lo, hi)) = gear {
            boxes.push((lo, hi, normal));
            whole.push((lo, hi));
        } else {
            let g = crate::parts::GRID;
            let tiles: Vec<IVec3> = (0..self.ship.tiles.len())
                .filter(|t| self.ship.tiles[*t] as usize == i)
                .map(|t| {
                    let t = t as i32;
                    IVec3::new(t % g.x, t / g.x % g.y, t / (g.x * g.y))
                })
                .collect();
            let few = tiles.len() <= 2;
            for t in &tiles {
                let (lo, hi) = (*t * TILE, *t * TILE + TILE - 1);
                whole.push((lo, hi));
                if few {
                    // Walls first, and then whatever stood in the room.
                    for d in IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
                        if tiles.contains(&(*t + d)) {
                            continue;
                        }
                        let thick = d.abs() * (TILE - 9);
                        let wall = if d.element_sum() > 0 {
                            (lo + thick, hi)
                        } else {
                            (lo, hi - thick)
                        };
                        boxes.push((wall.0, wall.1, d));
                    }
                }
                boxes.push((lo, hi, IVec3::ZERO));
            }
        }
        self.unhinge(&whole);
        for (k, (lo, hi, out)) in boxes.into_iter().enumerate() {
            let slot = self.slot;
            let free =
                self.debris
                    .free_from_hull(&mut self.hull, &self.flight, slot, (lo, hi), out);
            let n = self.ordnance.roll();
            if let Some(b) = self.debris.bodies.last_mut().filter(|_| free) {
                let r = |j: u32| noise(n ^ (k as u32 * 8 + j)) - 0.5;
                let loose = Vec3::new(r(1), r(2), r(3));
                let way = out.as_vec3() * 1.6 + loose * 1.4;
                b.velocity += self.flight.attitude * way * bang;
                b.spin += loose.yzx() * 0.9;
                // Furniture comes apart by itself.
                b.cracked = crate::sim::DT;
            }
            if !free {
                self.hull.rect(lo.into(), hi.into(), 0);
            }
        }
        // There is nothing left to rebuild it from.
        for (lo, hi) in whole {
            for z in lo.z..=hi.z {
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        self.blueprint[crate::index(IVec3::new(x, y, z))] = 0;
                    }
                }
            }
        }
        let at = self.global(center);
        for (life, size, hot) in [(0.9, 2.6, true), (0.2, 5., false)] {
            self.ordnance.flashes.push(Flash {
                a: at,
                b: at,
                age: 0.,
                life,
                size: size * bang.min(1.3),
                hot,
            });
        }
        self.concuss(center, 45. * bang, 1.5 * bang, "AN EXPLODING SHIP");
        if gear.is_none() {
            for d in IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
                self.spall(center + d.as_vec3() * 20., d.as_vec3(), 5);
                self.ignite(center + d.as_vec3() * 44., -d.as_vec3());
            }
        }
    }
    /// Hatches in what is about to go do not work any more, and stand open.
    fn unhinge(&mut self, boxes: &[(IVec3, IVec3)]) {
        for h in &mut self.hatches {
            let near = |(lo, hi): &(IVec3, IVec3)| {
                h.center.cmpge(*lo - 1).all() && h.center.cmple(*hi + 1).all()
            };
            if boxes.iter().any(near) {
                h.wreck(&mut self.hull, &mut self.blueprint);
            }
        }
    }
}
