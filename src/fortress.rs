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
/// How much longer the tunnel of a place is that is buried, and from where to where in front of
/// its door that is full of rubble.
const LONGER: f32 = 40.;
const RUBBLE: (f32, f32) = (20., 78.);
const ROUGH: f32 = 15.;
/// Shells of rooms end this far from their middle.
const SHELL: i32 = 28;
/// Radius of the tunnel to the airlock.
const TUNNEL: f32 = 27.;
/// The rooms of a design inside a rock of their own. If they are buried, the tunnel has caved
/// in, and only its mouth is left to show where it was.
pub(crate) fn dig(design: &Design, seed: u32, buried: bool) -> Sim {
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
    pack(&mut s.hull, &rooms, &doors, seed, buried);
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
fn pack(v: &mut Volume, rooms: &[IVec3], doors: &[(Vec3, Vec3)], seed: u32, buried: bool) {
    let middle = |t: IVec3| (t * TILE + TILE / 2).as_vec3() + 0.5;
    let mut mids: Vec<Vec3> = rooms.iter().map(|t| middle(*t)).collect();
    if buried {
        mids.extend(doors.iter().map(|(at, out)| *at + *out * LONGER));
    }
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
                    let full = buried && (RUBBLE.0..RUBBLE.1).contains(&(along + bumps(p / 9., seed) * 6.));
                    along > -8. && off < TUNNEL + along.max(0.) * 0.12 && !full
                });
                // What was left of the lining, in the paint of the guild.
                let rim = |(at, out): &(Vec3, Vec3)| {
                    let along = (p - *at).dot(*out);
                    let off = (p - *at - *out * along).length() - TUNNEL - along.max(0.) * 0.12;
                    buried && along > RUBBLE.1 - 4. && (0. ..2.5).contains(&off) && along.rem_euclid(14.) < 4.
                };
                if !open {
                    v.set(c, if doors.iter().any(rim) { 5 } else { ROCK });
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
