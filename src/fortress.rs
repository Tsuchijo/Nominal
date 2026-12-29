//! A place dug into an asteroid. The rock around its rooms stops everything that a
//! ship can shoot, so the only way in is the tunnel to its airlock.
use crate::{
    asteroid::{bumps, ROCK},
    parts::{Design, TILE},
    sim::Sim,
    Volume, DIM,
};
use glam::{IVec3, Vec3};
/// How far the rock reaches from the middle of each room, in cells, how far it
/// takes to flow together between them, and how rough it is.
const REACH: f32 = 84.;
const BLEND: f32 = 26.;
const ROUGH: f32 = 15.;
/// Shells of rooms end this far from their middle.
const SHELL: i32 = 28;
/// Radius of the tunnel to the airlock.
const TUNNEL: f32 = 27.;
/// The rooms of a design inside a rock of their own.
pub(crate) fn dig(design: &Design, seed: u32) -> Sim {
    let mut s = Sim::furnish(design, false);
    let g = crate::parts::GRID;
    let all = (0..g.element_product()).map(|i| IVec3::new(i % g.x, i / g.x % g.y, i / g.x / g.y));
    let rooms: Vec<IVec3> = all
        .filter(|t| s.ship.tile_pod(((*t * TILE) + TILE / 2).as_vec3()).is_some())
        .collect();
    let doors: Vec<(Vec3, Vec3)> = s
        .own_side()
        .doors()
        .iter()
        .map(|d| (d.at, d.out.as_vec3()))
        .collect();
    pack(&mut s.hull, &rooms, &doors, seed);
    s.blueprint = s.hull.cells.clone();
    s.stone = true;
    s.hull.discard_undo();
    s.survey();
    for p in &mut s.ship.pods {
        let power = p.stats.get(crate::modules::Stat::Power);
        p.stats.set(crate::modules::Stat::Power, power * 20.);
        p.stats.set(crate::modules::Stat::Heat, 0.);
        p.stats.set(crate::modules::Stat::Burn, 0.);
    }
    s
}
fn pack(v: &mut Volume, rooms: &[IVec3], doors: &[(Vec3, Vec3)], seed: u32) {
    let middle = |t: IVec3| (t * TILE + TILE / 2).as_vec3() + 0.5;
    let mids: Vec<Vec3> = rooms.iter().map(|t| middle(*t)).collect();
    let far = (REACH + ROUGH) as i32 + 2;
    let lo = mids.iter().fold(Vec3::INFINITY, |a, b| a.min(*b)).as_ivec3() - far;
    let hi = mids.iter().fold(Vec3::ZERO, |a, b| a.max(*b)).as_ivec3() + far;
    let (lo, hi) = (lo.max(IVec3::splat(2)), hi.min(DIM - 3));
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let c = IVec3::new(x, y, z);
                let p = c.as_vec3() + 0.5;
                // Balls around the rooms, with the dents between them filled.
                let mut near = f32::INFINITY;
                for m in &mids {
                    let d = p.distance(*m) - REACH;
                    let h = (0.5 + 0.5 * (near - d) / BLEND).clamp(0., 1.);
                    near = match near.is_finite() {
                        true => near + (d - near) * h - BLEND * h * (1. - h),
                        false => d,
                    };
                }
                if near > ROUGH {
                    continue;
                }
                if near > -ROUGH {
                    near += bumps(p / 31., seed) * ROUGH * 0.7;
                    near += bumps(p / 8., seed ^ 77) * ROUGH * 0.25;
                }
                if near > 0. || v.get(c) != 0 || within(rooms, c) {
                    continue;
                }
                let open = doors.iter().any(|(at, out)| {
                    let along = (p - *at).dot(*out);
                    let off = (p - *at - *out * along).length();
                    // A little wider toward the mouth.
                    along > -8. && off < TUNNEL + along.max(0.) * 0.12
                });
                if !open {
                    v.set(c, ROCK);
                }
            }
        }
    }
}
/// Whether a cell belongs to a room rather than to what is around it. The shells of
/// rooms stop short of the edge of their tile, and the rock has to touch them.
fn within(rooms: &[IVec3], c: IVec3) -> bool {
    let t = c.div_euclid(IVec3::splat(TILE));
    if !rooms.contains(&t) {
        return false;
    }
    let d = c - (t * TILE + TILE / 2);
    let mut past = (0..3).filter(|k| d[*k].abs() > SHELL);
    !past.any(|k| {
        let mut next = t;
        next[k] += d[k].signum();
        !rooms.contains(&next)
    })
}
impl Sim {
    /// Whether one of the ships is dug into rock.
    pub(crate) fn stony(&self, slot: usize) -> bool {
        self.vessel(slot).map_or(self.stone, |o| o.stone)
    }
    /// Whether a place, in cells of the ship in front, is in a room of one of them.
    pub(crate) fn own_room(&self, p: Vec3, slot: usize) -> bool {
        match (self.link_to(slot), self.vessel(slot)) {
            (Some(l), Some(o)) => o.ship.tile_pod(l.point(p)).is_some(),
            _ => self.ship.tile_pod(p).is_some(),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rock_stops_torpedoes_and_leaves_a_way_in() {
        let d = crate::quest::ship("pirate_outpost").flatten().unwrap();
        let mut s = dig(&d, 3);
        let solid = |s: &Sim| s.hull.cells.iter().filter(|c| **c != 0).count();
        let before = solid(&s);
        assert!(s.hull.cells.iter().any(|c| *c == ROCK));
        // From every side, right on the surface.
        for way in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z] {
            let mid = s.ship.pods[0].center + 0.5;
            let from = mid + way * 170.;
            let at = s.strike(from, -way, 200.).map_or(from, |h| h.at);
            let at = s.global(at);
            s.blast(at, -way);
        }
        assert_eq!(solid(&s), before);
        let side = s.own_side();
        let door = &side.doors()[0];
        let out = door.out.as_vec3();
        for k in 14..150 {
            let p = door.at + out * k as f32;
            assert!(!s.hull.solid_at(p, 7.), "blocked {k} cells out");
        }
    }
    /// Every door is locked, and charges are what gets a crew in.
    #[test]
    fn breaching_charges_open_the_doors() {
        let d = crate::quest::ship("pirate_outpost").flatten().unwrap();
        let mut s = dig(&d, 3);
        s.lock_up(crate::auth::Side::Hostile);
        s.step(Default::default());
        let side = s.own_side();
        let door = &side.doors()[0];
        let (at, out) = (door.at, door.out.as_vec3());
        let from = at + out * 40.;
        let wall = s.strike(from, -out, 60.).expect("a shut door").at;
        s.charges.push(crate::arms::Charge {
            slot: s.slot,
            at: wall,
            dir: -out,
            left: 0.01,
        });
        for _ in 0..30 {
            s.step(Default::default());
        }
        assert!(s.strike(from, -out, 60.).is_none_or(|h| h.range > 45.));
    }
}
