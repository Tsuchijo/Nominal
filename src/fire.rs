//! Fire aboard. It lives on oxygen alone: it eats the air of the room, warms
//! everything in it, chars wiring and consoles, and jumps to whatever is near.
//! Shut the valve or open a hatch to space and it dies. Without weight no way is up: it
//! sits on walls and ceilings just like on the floor, and its flames stand straight off
//! them. Only while the ship speeds up do they lean back, and then it spreads that way
//! too.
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
/// Acceleration of the ship that counts in full, in m/s2, how much sooner fires leap
/// then, and how much more to the back than anywhere else.
const SURGE: f32 = 9.;
const HASTE: f32 = 0.3;
const SWEEP: f32 = 0.9;
/// Seconds until flames have followed a change of thrust.
const SWAY: f32 = 0.35;
/// Most marks that fires leave on one ship.
const MARKS: usize = 32;
/// What a fire leaves on whatever it was on. Only to be looked at.
#[derive(Clone, Copy, Debug)]
pub struct Soot {
    pub pos: Vec3,
    pub seat: Vec3,
    /// 0 to 1, as the fire at its largest.
    pub size: f32,
    /// Seconds since it burned there.
    pub age: f32,
}
pub struct Fire {
    /// Just in front of what burns, in cells.
    pub pos: Vec3,
    /// Into what burns.
    pub seat: Vec3,
    /// 0 to 1.
    pub size: f32,
    /// How much air there is for it: 1 in a full room, and 0 where it goes out.
    pub air: f32,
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
            air: 1.,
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
    /// What the thrust of the last tick does to flames.
    pub(crate) fn sway(&mut self, push: Vec3) {
        let back = -push / (20. * DT * SURGE);
        self.tilt += (back.clamp_length_max(1.) - self.tilt) * (DT / SWAY);
    }
    /// Something new was put on the hull here, so there is less soot.
    pub(crate) fn scrub(&mut self, at: Vec3) {
        self.soot.retain_mut(|m| {
            if m.pos.distance(at) < REACH {
                m.size -= 0.02;
            }
            m.size > 0.1
        });
    }
    fn blacken(&mut self) {
        for m in &mut self.soot {
            m.age += DT;
        }
        for f in &self.fires {
            if let Some(m) = self.soot.iter_mut().find(|m| m.pos.distance(f.pos) < APART * 0.5) {
                (m.size, m.age) = (m.size.max(f.size), 0.);
            } else {
                if self.soot.len() >= MARKS {
                    self.soot.remove(0);
                }
                self.soot.push(Soot { pos: f.pos, seat: f.seat, size: f.size, age: 0. });
            }
        }
    }
    pub(crate) fn step_fires(&mut self) {
        self.blacken();
        if self.fires.is_empty() {
            return;
        }
        let Some(cabin) = &mut self.cabin else {
            self.fires.clear();
            return;
        };
        let full = cabin.air.settings.full;
        let mut due = Vec::new();
        let tilt = self.tilt;
        let haste = 1. + HASTE * tilt.length();
        self.fires.retain_mut(|f| {
            let pod = cabin.at(f.pos);
            let air = pod.map_or(0., |i| cabin.air.pressure(i));
            f.next -= DT * haste;
            f.air = ((air - STARVE) / (full - STARVE).max(0.01)).clamp(0., 1.);
            if air < STARVE {
                f.size -= DIE * DT;
                return f.size > 0.;
            }
            let pod = pod.unwrap();
            f.size = (f.size + GROW * DT * (air / full).min(1.)).min(1.);
            let room = cabin.air.volumes[pod].max(1.);
            cabin.burn(pod, APPETITE * f.size * DT / room);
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
                let way = (way + tilt * SWEEP).normalize_or(way);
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
