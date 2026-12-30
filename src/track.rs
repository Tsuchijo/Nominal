//! What the ship's sensors see, and which of it the ship is locked onto. The
//! helm, the guns and the navigator's radar all share one lock.
use crate::{ship::Device, sim::Sim};
use glam::{Quat, Vec2, Vec3};
use std::sync::atomic::{AtomicU32, Ordering};
/// Sensor range, in metres.
pub const RANGE: f32 = 2000.;
/// How far off the line of sight something may be and still be locked, in radians.
const CONE: f32 = 0.2;
/// Radar scales, in metres from the middle to the rim.
const CLOSEST: f32 = 25.;
const SCALES: [f32; 7] = [50., 100., 200., 400., 800., 1500., RANGE];
/// Pixels of the radar screen, the middle of its sphere, and how far that
/// may reach across and up.
pub const SCREEN: (usize, usize) = (256, 192);
pub const DISC: (Vec2, Vec2) = (Vec2::new(120., 98.), Vec2::new(64., 80.));
/// First text row of the contact list at the left, how many fit, and how wide it is.
/// There are fewer up close, where the radar goes below them.
pub const LIST: (usize, usize) = (3, 19);
pub const FEW: usize = 10;
pub const LEFT: f32 = 9.;
/// A number no other tracked thing has.
pub fn serial() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    /// One of the other ships, by slot.
    Ship(usize),
    Torpedo(u32),
    Wreck(u32),
    Item(u32),
    /// Somebody adrift, for as long as a life scan shows them.
    Person(u32),
    /// The ring that leads away from here, and the ship's place at the station.
    Gate,
    Berth,
}
/// How the radar is drawn: metres to the rim, and the sphere with that at 1.
#[derive(Clone, Copy, Debug)]
pub struct Scope {
    pub scale: f32,
    pub model: crate::sensors::Model,
}
/// Something the sensors see.
#[derive(Clone, Copy, Debug)]
pub struct Blip {
    pub target: Target,
    pub name: &'static str,
    /// Metres and metres per second, among the stars.
    pub pos: Vec3,
    pub velocity: Vec3,
    /// Rough radius in metres.
    pub size: f32,
    /// From the middle of this ship.
    pub range: f32,
    /// Speed at which the gap shrinks.
    pub closing: f32,
    /// How many are alive aboard, once a life scan has reached it.
    pub life: Option<usize>,
}
impl Sim {
    /// Everything nearby, ships first and then by distance.
    pub fn contacts(&self) -> Vec<Blip> {
        let f = &self.flight;
        let mut out = Vec::new();
        let reach = self.scanned().unwrap_or(-1.);
        let living = if reach >= 0. {
            self.living()
        } else {
            Vec::new()
        };
        let links = self.links();
        // Which of the other ships a place is inside of.
        let theirs = |p: Vec3| {
            let mut all = links.iter().zip(self.others());
            let inside = all.find(|((_, l), o)| o.ship.tile_pod(l.point(p)).is_some());
            inside.map(|((slot, _), _)| *slot)
        };
        let mut add = |target, name, pos: Vec3, velocity: Vec3, size| {
            let to = pos - f.pos;
            let range = to.length();
            // The ring can be made out from anywhere.
            if range < RANGE || target == Target::Gate {
                out.push(Blip {
                    target,
                    name,
                    pos,
                    velocity,
                    size,
                    range,
                    closing: (f.velocity - velocity).dot(to.normalize_or_zero()),
                    life: match target {
                        _ if range > reach => None,
                        Target::Ship(n) => {
                            Some(living.iter().filter(|p| theirs(p.1) == Some(n)).count())
                        }
                        Target::Person(_) => Some(1),
                        Target::Wreck(_) => Some(0),
                        _ => None,
                    },
                });
            }
        };
        for o in self.others() {
            add(
                Target::Ship(o.slot),
                self.name_for(o),
                o.flight.pos,
                o.flight.velocity,
                11.,
            );
        }
        if let Some(j) = &self.job {
            use crate::station::{Dock, Place, RING};
            let name = self.way_out();
            let away = j.place == Place::Station && j.dock != Dock::Held;
            add(Target::Gate, name, j.gate, Vec3::ZERO, RING);
            if away {
                add(Target::Berth, "BERTH", j.berth.0, Vec3::ZERO, 11.);
            }
        }
        for t in &self.ordnance.torpedoes {
            add(Target::Torpedo(t.id), t.name(), t.pos, t.velocity, 1.);
        }
        for b in &self.debris.bodies {
            if b.drone && b.rest.is_some() {
                continue;
            }
            let size = b.size.as_vec3().length() * 0.025;
            let name = match b.drone {
                true => "DRONE",
                false if b.owner == crate::freight::FREIGHT => "CONTAINER",
                false if b.owner == crate::cart::CART => "CART",
                false if self.is_rock(b) => "ROCK",
                false => "WRECKAGE",
            };
            add(Target::Wreck(b.id), name, b.pos, b.velocity, size);
        }
        for &(id, p) in &living {
            if self.ship.tile_pod(p).is_some() || theirs(p).is_some() {
                continue;
            }
            let pos = self.global(p);
            if pos.distance(f.pos) <= reach {
                add(Target::Person(id as u32), "LIFE SIGN", pos, f.velocity, 1.);
            }
        }
        // Loose freight that has left either ship.
        let mut adrift =
            |items: &[crate::items::Item], ship: &crate::ship::Ship, g: &crate::flight::Flight| {
                for i in items {
                    if i.slot.is_some() || ship.tile_pod(i.pos).is_some() {
                        continue;
                    }
                    let arm = i.pos - g.pivot;
                    let speed = g.attitude * ((i.velocity + g.spin().cross(arm)) * 0.05);
                    add(
                        Target::Item(i.id),
                        i.spec().name.as_str(),
                        g.pos + g.attitude * (arm * 0.05),
                        g.velocity + speed,
                        0.5,
                    );
                }
            };
        adrift(&self.items, &self.ship, f);
        for o in self.others() {
            adrift(&o.items, &o.ship, &o.flight);
        }
        out.sort_by(|a, b| {
            let first = |b: &Blip| !matches!(b.target, Target::Ship(_));
            (first(a), a.range)
                .partial_cmp(&(first(b), b.range))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        out
    }
    /// What the ship is locked onto.
    pub fn locked(&self) -> Option<Blip> {
        let lock = self.lock?;
        self.contacts().into_iter().find(|b| b.target == lock)
    }
    /// Sensors run off the helm's own circuit.
    pub fn sensing(&self) -> bool {
        self.ship.live(Device::Guidance)
    }
    pub fn set_lock(&mut self, target: Option<Target>) {
        if self.lock != target {
            self.follow = false;
            // Back to a range that fits it.
            self.nav.near = 0.;
        }
        self.lock = target;
        let name = self.locked().map(|b| b.name);
        self.notify(match name {
            Some(n) => format!("LOCKED ON   /   {n}"),
            None => "LOCK RELEASED".into(),
        });
    }
    /// Contact nearest the middle of the view, if any is close to it.
    pub fn sighted(&self) -> Option<Blip> {
        let turn = self.sight()?.1;
        self.along(turn * Vec3::NEG_Z)
    }
    /// The same for any other direction from there, in ship axes.
    pub(crate) fn along(&self, ahead: Vec3) -> Option<Blip> {
        let eye = self.sight()?.0;
        let off = |b: &Blip| {
            let to = self.local(b.pos) - eye;
            // Anything large only has to be touched.
            to.angle_between(ahead)
                - crate::maths::asin((b.size * 20. / to.length().max(1.)).min(1.)) * 0.7
        };
        self.contacts()
            .into_iter()
            // Not whoever is looking.
            .filter(|b| b.target != Target::Person(self.id as u32))
            .map(|b| (off(&b), b))
            .filter(|b| b.0 < CONE)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|b| b.1)
    }
    /// Lock onto whatever is in the middle of the view. Again lets go.
    pub fn lock_on(&mut self) {
        if !self.sensing() {
            self.notify("SENSORS OFFLINE");
            return;
        }
        match self.sighted() {
            Some(b) if self.lock == Some(b.target) => self.set_lock(None),
            Some(b) => self.set_lock(Some(b.target)),
            None if self.lock.is_some() => self.set_lock(None),
            None => self.notify("NOTHING IN VIEW   /   LOOK AT A CONTACT TO LOCK ON"),
        }
    }
    /// Move the lock along the list of contacts.
    pub fn cycle(&mut self, by: i32) {
        let all = self.contacts();
        if !self.sensing() || all.is_empty() {
            self.notify(if self.sensing() {
                "NO CONTACTS"
            } else {
                "SENSORS OFFLINE"
            });
            return;
        }
        let at = all.iter().position(|b| Some(b.target) == self.lock);
        let next = at.map_or(0, |i| (i as i32 + by).rem_euclid(all.len() as i32));
        self.set_lock(Some(all[next as usize].target));
    }
    pub(crate) fn toggle_damping(&mut self) {
        self.flight.damp = !self.flight.damp;
        let on = if self.flight.damp { "ON" } else { "OFF" };
        self.notify(format!("DRIFT DAMPING   /   {on}"));
    }
    /// Hoops along the way the ship drifts, on the large screen.
    pub(crate) fn toggle_path(&mut self) {
        self.path = !self.path;
        let on = if self.path { "ON" } else { "OFF" };
        self.notify(format!("FLIGHT PATH   /   {on}"));
    }
    pub(crate) fn toggle_spin(&mut self) {
        let free = !self.flight.free;
        self.flight.set_free(free);
        self.follow = false;
        self.notify(if free {
            "FREE SPIN   /   THE SHIP KEEPS TURNING"
        } else {
            "POINT TO STEER"
        });
    }
    /// Turn the nose toward the lock and keep it there.
    pub fn toggle_follow(&mut self) {
        if self.locked().is_none() {
            self.notify("LOCK ONTO SOMETHING FIRST");
            return;
        }
        self.follow = !self.follow;
        self.flight.free = false;
        // Whichever side the pilot is looking out of, for a broadside.
        self.flight.bow = self.outlook() * Vec3::NEG_Z;
        let side = self.watching().filter(|_| self.on_screens());
        let side = side.map(|i| self.ship.pods[i].facing);
        let side = crate::parts::SIDES.iter().find(|s| Some(s.1) == side);
        self.notify(match side.filter(|s| s.0 != "fore") {
            _ if !self.follow => "NOSE RELEASED".to_owned(),
            Some(s) => format!("{} SIDE FOLLOWS TARGET", s.0.to_uppercase()),
            None => "NOSE FOLLOWS TARGET".to_owned(),
        });
    }
    /// Drop a lock on something that is gone, and tell the helm what to match.
    pub(crate) fn keep_lock(&mut self) {
        let target = self.locked();
        if self.lock.is_some() && target.is_none() {
            self.lock = None;
            self.follow = false;
            self.announce("CONTACT LOST");
        }
        self.flight.reference = target.map_or(Vec3::ZERO, |b| b.velocity);
        if let Some(b) = target.filter(|_| self.follow) {
            let f = &mut self.flight;
            let way = f.attitude.inverse() * (b.pos - f.pos).normalize_or(f.attitude * f.bow);
            f.goal = Some((f.attitude * Quat::from_rotation_arc(f.bow, way)).normalize());
        }
    }
    /// Speed over whatever X would match, in metres per second and ship axes.
    pub fn slip(&self) -> Vec3 {
        let f = &self.flight;
        f.attitude.inverse() * (f.velocity - f.reference)
    }
    /// Metres from the middle of the radar to its rim, without any zoom. Fits the
    /// lock, or else the farthest contact.
    fn fitting(&self, all: &[Blip]) -> f32 {
        let lock = all.iter().find(|b| Some(b.target) == self.lock);
        let far = lock.map_or_else(
            || {
                let near = all.iter().map(|b| b.range).filter(|r| *r < RANGE);
                near.fold(0., f32::max)
            },
            |b| b.range,
        );
        *SCALES.iter().find(|s| **s >= far * 1.05).unwrap_or(&RANGE)
    }
    /// The same as it is shown.
    pub fn scale(&self, all: &[Blip]) -> f32 {
        let zoom = crate::maths::powf(2., -self.nav.near);
        (self.fitting(all) * zoom).clamp(CLOSEST, RANGE)
    }
    /// Halve the range `by` times.
    pub(crate) fn zoom_radar(&mut self, by: f32) {
        let fit = self.fitting(&self.contacts());
        let log = |x: f32| crate::maths::log2(x);
        let (least, most) = (log(fit / RANGE), log(fit / CLOSEST));
        self.nav.near = (self.nav.near + by).clamp(least, most);
    }
    /// Where a contact is from this ship, in its axes, with the rim at 1. None when
    /// it is out of range, except that the ring then sits on the rim.
    fn relative(&self, b: &Blip, scale: f32) -> Option<Vec3> {
        let p = self.flight.attitude.inverse() * (b.pos - self.flight.pos) / scale;
        let far = p.length();
        match b.target {
            _ if far <= 1. => Some(p),
            Target::Gate => Some(p / far),
            _ => None,
        }
    }
    /// Which way the ring faces, among the stars.
    pub fn gate_way(&self) -> Vec3 {
        match &self.job {
            Some(j) if j.place == crate::station::Place::Wreck => j.gate.normalize_or(Vec3::Z),
            _ => Vec3::NEG_Z,
        }
    }
    pub fn scope(&self, all: &[Blip]) -> Scope {
        let scale = self.scale(all);
        let marks = all.iter().filter_map(|b| self.relative(b, scale));
        Scope {
            scale,
            model: self.sphere(marks),
        }
    }
    /// Pixels on the radar: the point on the ship's own plane, and the contact
    /// above or below it, with how near the viewer it is. None when it is out of
    /// range.
    pub fn plot(&self, b: &Blip, scope: &Scope) -> Option<(Vec2, Vec2, f32)> {
        let p = self.relative(b, scope.scale)?;
        let (tip, near) = scope.model.place(p);
        Some((scope.model.place(p.with_y(0.)).0, tip, near))
    }
    /// Contact on the radar under a place on the glass, in columns and rows.
    pub fn radar_pick(&self, u: f32, v: f32) -> Option<Target> {
        let all = self.contacts();
        let row = v as usize;
        if u < LEFT && (LIST.0..LIST.0 + self.rows()).contains(&row) {
            return all.get(self.listed(&all) + row - LIST.0).map(|b| b.target);
        }
        let (at, scope) = (Vec2::new(u, v) * 8., self.scope(&all));
        all.iter()
            .filter_map(|b| Some((self.plot(b, &scope)?.1.distance(at), b.target)))
            .filter(|b| b.0 < 14.)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|b| b.1)
    }
    /// How many of them the list has space for.
    pub fn rows(&self) -> usize {
        if self.nav.close {
            FEW
        } else {
            LIST.1
        }
    }
    /// First contact shown in the list, which scrolls to keep the lock in it.
    pub fn listed(&self, all: &[Blip]) -> usize {
        let at = all.iter().position(|b| Some(b.target) == self.lock);
        at.map_or(0, |i| (i + 1).saturating_sub(self.rows()))
    }
    /// Direction of a point in space on the helm's view, in ship axes.
    pub fn bearing(&self, p: Vec3) -> Vec3 {
        (self.local(p) - self.pos).normalize_or_zero()
    }
}
