//! Fire aboard. It lives on oxygen alone: it eats the air of the room, warms
//! everything in it, chars wiring and consoles, and jumps to whatever is near.
//! Shut the valve or open a hatch to space and it dies.
use crate::{
    sim::{Sim, DT},
    torpedo::noise,
};
use glam::Vec3;
/// Most fires on one ship.
pub const MOST: usize = 32;
// Everything to adjust for gameplay balance.
/// Pressure below which nothing burns, in atmospheres.
pub const STARVE: f32 = 0.05;
/// Share of its full size a fire gains each second, and loses without air.
const GROW: f32 = 0.12;
const DIE: f32 = 0.7;
/// Cubic metres of oxygen that one full fire uses each second.
const APPETITE: f32 = 0.12;
/// Degrees a second it adds to the room, up to a limit.
const HEAT: f32 = 1.6;
const HOTTEST: f32 = 260.;
/// Seconds between leaps, at least and at most, and how far one goes in cells.
const LEAP: (f32, f32) = (6., 12.);
const JUMP: f32 = 55.;
/// Closest two fires can be, and how far the flames of one reach.
const APART: f32 = 11.;
const REACH: f32 = 17.;
pub struct Fire {
    /// Just in front of what burns, in cells.
    pub pos: Vec3,
    /// Into what burns.
    seat: Vec3,
    /// 0 to 1.
    pub size: f32,
    next: f32,
}
impl Sim {
    /// Set fire to something, if there is any air for it. `seat` points to what
    /// burns.
    pub fn ignite(&mut self, pos: Vec3, seat: Vec3) -> bool {
        let Some(c) = &self.cabin else { return false };
        let air = c.at(pos).map_or(0., |i| c.air.pressure(i));
        let crowded = self.fires.iter().any(|f| f.pos.distance(pos) < APART);
        if air < STARVE || crowded || self.fires.len() >= MOST {
            return false;
        }
        let roll = noise(self.ordnance.roll());
        self.fires.push(Fire {
            pos,
            seat,
            size: 0.25,
            next: LEAP.0 + (LEAP.1 - LEAP.0) * roll,
        });
        if self.fires.len() == 1 {
            self.announce("FIRE ABOARD");
        }
        true
    }
    /// How much fire there is at a place.
    pub fn flames_at(&self, at: Vec3) -> f32 {
        let one = |f: &Fire| f.size * (1. - f.pos.distance(at) / REACH).max(0.);
        self.fires.iter().map(one).fold(0., |a, b| a + b)
    }
    pub(crate) fn step_fires(&mut self) {
        if self.fires.is_empty() {
            return;
        }
        let Some(cabin) = &mut self.cabin else {
            self.fires.clear();
            return;
        };
        let full = cabin.air.settings.full;
        let mut due = Vec::new();
        self.fires.retain_mut(|f| {
            let pod = cabin.at(f.pos);
            let air = pod.map_or(0., |i| cabin.air.pressure(i));
            f.next -= DT;
            if air < STARVE {
                f.size -= DIE * DT;
                return f.size > 0.;
            }
            let pod = pod.unwrap();
            f.size = (f.size + GROW * DT * (air / full).min(1.)).min(1.);
            let room = cabin.air.volumes[pod].max(1.);
            cabin.air.add(pod, -APPETITE * f.size * DT / room);
            let p = &mut self.ship.pods[pod];
            if p.temp < HOTTEST {
                p.temp += HEAT * f.size * DT;
            }
            if f.next <= 0. {
                f.next = LEAP.0;
                due.push((f.pos, f.seat, f.size));
            }
            true
        });
        for (pos, seat, size) in due {
            let n = self.ordnance.roll();
            if size > 0.5 {
                let r = |k: u32| noise(n ^ k.wrapping_mul(0x51ed_270b)) - 0.5;
                let way = Vec3::new(r(1), r(2), r(3)).normalize_or(Vec3::Y);
                if let Some(hit) = self.hull.pick_within(pos, way, JUMP) {
                    self.ignite(hit - way * 3., way);
                }
            }
            self.char(pos + seat * 3.);
        }
        if self.fires.is_empty() {
            self.announce("THE FIRE IS OUT");
        }
    }
    /// Wiring, screens and grips burn through. Walls do not.
    fn char(&mut self, at: Vec3) {
        let c = at.floor().as_ivec3();
        let mut hurt = false;
        for z in -3..=3 {
            for y in -3..=3 {
                for x in -3..=3 {
                    let p = c + glam::IVec3::new(x, y, z);
                    if matches!(self.hull.get(p), 9 | 13 | 15..=21 | 26 | 27) {
                        self.hull.set(p, 0);
                        hurt = true;
                    }
                }
            }
        }
        if hurt {
            self.crack();
        }
    }
}
