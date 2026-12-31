//! Fuel tanks inside a ship and cases of ammunition go up when something goes through
//! them, and take whatever else is near with them. The hull mostly holds. People do not.
use crate::{modules::System, sim::{Sim, DT}, torpedo::noise, tune::*};
use glam::{IVec3, Vec3};
/// Tonnes of fuel below which a tank only leaks.
const DREGS: f32 = 0.05;
/// Most cases on one shelf that count for the size of the bang, and how far apart those are.
const HEAP: usize = 6;
const SHELF: f32 = 28.;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Store {
    /// Number of the pod.
    Tank(usize),
    /// Id of the item.
    Case(u32),
}
/// Something that is about to go up.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Fuse {
    slot: usize,
    what: Store,
    wait: f32,
    /// Whoever did it.
    by: usize,
}
/// How far a point is from a line.
fn off(a: Vec3, b: Vec3, p: Vec3) -> f32 {
    let u = b - a;
    let t = ((p - a).dot(u) / u.length_squared().max(1e-6)).clamp(0., 1.);
    p.distance(a + u * t)
}
impl Sim {
    /// All that can go up on this ship: what, and the box it is in.
    fn volatile(&self) -> Vec<(Store, Vec3, Vec3)> {
        let tanks = self.ship.pods.iter().enumerate();
        let tanks = tanks.filter(|(_, p)| p.system == System::Tank && p.inside && !p.wrecked && p.fuel > DREGS);
        let tanks = tanks.filter_map(|(i, p)| {
            let (lo, hi) = p.bounds?;
            Some((Store::Tank(i), lo.as_vec3(), hi.as_vec3() + 1.))
        });
        let cases = self.items.iter().filter(|i| i.volatile());
        let cases = cases.map(|i| (Store::Case(i.id), i.pos - i.half(), i.pos + i.half()));
        tanks.chain(cases).collect()
    }
    /// Something violent went from `a` to `b` in this ship, `r` cells wide.
    pub(crate) fn set_off(&mut self, a: Vec3, b: Vec3, r: f32) {
        if self.stone || self.peace {
            return;
        }
        let steps = (a.distance(b) / 2.).ceil().max(1.) as usize;
        let hit = |lo: Vec3, hi: Vec3| {
            let reach = (hi - lo).length() * 0.5 + r;
            off(a, b, (lo + hi) * 0.5) < reach
                && (0..=steps).map(|k| a.lerp(b, k as f32 / steps as f32)).any(|p| p.distance(p.clamp(lo, hi)) <= r)
        };
        for (what, lo, hi) in self.volatile() {
            if hit(lo, hi) {
                self.light(what, DT);
            }
        }
    }
    fn light(&mut self, what: Store, wait: f32) {
        let (slot, by) = (self.slot, self.doer);
        if self.ordnance.fuses.iter().all(|f| (f.slot, f.what) != (slot, what)) {
            self.ordnance.fuses.push(Fuse { slot, what, wait, by });
        }
    }
    /// Whatever is due goes up. Once a tick, for all ships together.
    pub(crate) fn step_fuses(&mut self) {
        if self.ordnance.fuses.is_empty() {
            return;
        }
        let mut due = Vec::new();
        self.ordnance.fuses.retain_mut(|f| {
            f.wait -= DT;
            if f.wait <= 0. {
                due.push(*f);
            }
            f.wait > 0.
        });
        for f in due {
            self.doer = f.by;
            // The ship may be gone by now.
            self.try_aboard(f.slot, |s| s.go_up(f.what));
            self.doer = 0;
        }
    }
    fn go_up(&mut self, what: Store) {
        let (at, size, name, cause) = match what {
            Store::Tank(i) => {
                let Some(p) = self.ship.pods.get_mut(i).filter(|p| !p.wrecked && p.fuel > DREGS) else { return };
                p.fuel = 0.;
                let (center, name, bounds) = (p.center, p.spec.name, p.bounds);
                if let Some((lo, hi)) = bounds {
                    self.hull.clear(lo, hi);
                }
                (center, 1.25, name, "AN EXPLODING FUEL TANK")
            }
            Store::Case(id) => {
                let Some(i) = self.items.iter().position(|i| i.id == id) else { return };
                let (at, name) = (self.items[i].pos, self.items[i].spec().name.as_str());
                self.remove_item(i);
                // All that is next to it goes at once.
                let mut n = 1;
                while let Some(k) = self.items.iter().position(|i| i.volatile() && i.pos.distance(at) < SHELF) {
                    self.remove_item(k);
                    n += 1;
                }
                (at, 0.75 + 0.1 * n.min(HEAP) as f32, name, "EXPLODING AMMUNITION")
            }
        };
        // What it reaches goes next, before there are holes to see through.
        for (next, lo, hi) in self.volatile() {
            let mid = (lo + hi) * 0.5;
            let to = mid - at;
            let far = (to.length() - (hi - lo).max_element() * 0.6).max(0.);
            if to.length() > COOK_REACH.get() * size {
                continue;
            }
            let clear = to.length() < SHELF * 1.3 || self.hull.pick_within(at, to.normalize_or(Vec3::Y), far).is_none();
            if clear {
                let wait = 0.12 + 0.35 * noise(self.ordnance.roll());
                self.light(next, wait);
            }
        }
        // Fire first, while there is air for it.
        let many = (COOK_FIRES.get() * size).round() as usize;
        for k in 0..many {
            let y = 1. - 2. * (k as f32 + 0.5) / many as f32;
            let (a, flat) = (k as f32 * 2.399963, (1. - y * y).max(0.).sqrt());
            let way = Vec3::new(flat * crate::maths::cos(a), y, flat * crate::maths::sin(a));
            if let Some(hit) = self.hull.pick_within(at + way * 4., way, 70.) {
                if self.ignite(hit - way * 3., way) {
                    if let Some(f) = self.fires.last_mut() {
                        f.size = COOK_BLAZE.get();
                    }
                }
            }
        }
        // Dents in every wall around it, and one hole.
        let sides: Vec<Vec3> = IVec3::AXES.into_iter().flat_map(|a| [a, -a]).map(|d| d.as_vec3()).collect();
        let through = (noise(self.ordnance.roll()) * sides.len() as f32) as usize;
        for (k, d) in sides.into_iter().enumerate() {
            let Some(hit) = self.hull.pick_within(at + d * 2., d, 34.) else { continue };
            let deep = if k == through { 9. } else { 2.5 };
            self.gouge(hit, hit + d * deep, COOK_HOLE.get() * size);
        }
        let by = if size > 1.2 { "ROOM" } else { "GEAR" };
        self.burst_here("blast", by, at, Vec3::Y, size);
        self.concuss(at, COOK_SHOCK_REACH.get(), COOK_SHOCK.get() * size, cause);
        for k in 0..COOK_SPLINTERS.count() {
            let d = self.scatter(if k % 2 == 0 { Vec3::Y } else { Vec3::NEG_Y }, 4.);
            self.spall(at, d, 1);
        }
        self.crack();
        self.announce(format!("{name} EXPLODED"));
    }
}
