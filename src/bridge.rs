//! The airbridge: a tube that reaches from the station's airlock to that of the
//! ship in the berth and holds air, so that nobody needs a suit to go aboard. It
//! comes out by itself whenever the clamps have the ship, and goes back in before
//! they let go. It fits any airlock or loading bay that is still in one piece.
use crate::{
    breach::Cabin,
    encounter::Link,
    hatch::{opening, Hatch},
    modules::Class,
    ship::Ship,
    sim::{Mode, Sim, DT, RADIUS},
    station::{Dock, Place},
    Volume,
};
use glam::{IVec3, Quat, Vec3};
/// Cells per second on the way out, and at most this many seconds for all of it.
const SPEED: f32 = 34.;
const LONGEST: f32 = 4.;
/// It goes back in this much faster.
const HURRY: f32 = 2.;
/// Seconds to fill it with air, and between looks at whether it still fits.
const FILL: f32 = 1.;
const LOOK: f32 = 1.;
/// Seconds to wait for a hatch that does not shut, and for the air before the hatches
/// open anyway.
const PATIENCE: f32 = 3.;
const ENOUGH: f32 = 8.;
/// Half the width inside, how far the corners are cut, and the thickness.
const HALF: f32 = 21.;
const CORNER: f32 = 30.;
const WALL: f32 = 2.;
/// Share of an airlock's frame that has to be left to hold on to.
const FRAME: f32 = 0.75;
/// Farthest from the middle of the doorway that still lines up, in cells.
const OFF: f32 = 1.5;
/// What the station knows about it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Bridge {
    /// The hatches it joins, on the station and on the ship.
    ends: Option<(usize, usize)>,
    /// Middle of the station's hatch, in its cells, and the way out.
    start: Vec3,
    dir: Vec3,
    /// From one hatch to the other, and how much of it is out.
    length: f32,
    pub(crate) out: f32,
    /// Atmospheres.
    pub(crate) air: f32,
    /// Both ends hold on.
    joined: bool,
    /// The hatches were opened.
    open: bool,
    /// The pilot wants to go.
    pub(crate) leaving: bool,
    look: f32,
    wait: f32,
    /// Everybody has heard that it does not fit.
    told: bool,
}
/// Where the bridge is, for whoever is in front.
#[derive(Clone, Copy)]
pub(crate) struct Tube {
    /// From their cells to the station's, if they are not on it.
    link: Option<Link>,
    start: Vec3,
    dir: Vec3,
    out: f32,
    air: Option<f32>,
}
impl Tube {
    /// How far along a place is, and how far outside the inner wall. Inside that
    /// is negative.
    fn spot(&self, p: Vec3) -> (f32, f32) {
        let p = self.link.map_or(p, |l| l.point(p)) - self.start;
        let along = p.dot(self.dir);
        let off = (p - self.dir * along).abs();
        // One of the three is nothing.
        let (sum, most) = (off.element_sum(), off.max_element());
        (along, (most - HALF).max((sum - CORNER) * 0.707))
    }
    pub(crate) fn within(&self, p: Vec3, more: f32) -> bool {
        let (along, off) = self.spot(p);
        (-more..self.out + more).contains(&along) && off < 0.
    }
    /// Whether its walls are in the way of something of radius `r`.
    pub(crate) fn blocks(&self, p: Vec3, r: f32) -> bool {
        let (along, off) = self.spot(p);
        (5. - r..self.out - 5. + r).contains(&along) && (-r..WALL + r).contains(&off)
    }
}
/// A hatch that leads outside, and which way.
#[derive(Clone, Copy)]
pub(crate) struct Door {
    pub hatch: usize,
    pub at: Vec3,
    pub out: IVec3,
}
/// What there is to know about a ship to dock with it.
pub(crate) struct Side<'a> {
    pub shell: &'a [IVec3],
    pub hatches: &'a [Hatch],
    pub ship: &'a Ship,
    pub hull: &'a Volume,
    pub plan: &'a [u8],
    pub cabin: Option<&'a Cabin>,
    pub pivot: Vec3,
}
impl Side<'_> {
    /// Ways out for people, the best first: level ones, and airlocks before
    /// loading bays.
    pub fn doors(&self) -> Vec<Door> {
        let mut doors = Vec::new();
        for (hatch, h) in self.hatches.iter().enumerate().filter(|h| h.1.outer) {
            let at = h.center.as_vec3() + 0.5;
            for out in [IVec3::AXES[h.axis], -IVec3::AXES[h.axis]] {
                let pod = |k: f32| self.ship.tile_pod(at + out.as_vec3() * k);
                let drones = |i: usize| self.ship.pods[i].mount.cradle.is_some();
                if pod(-12.).is_some_and(|i| !drones(i)) && pod(12.).is_none() {
                    doors.push(Door { hatch, at, out });
                }
            }
        }
        doors.sort_by_key(|d| (d.out.y != 0, self.hatches[d.hatch].class() != Class::Crew));
        doors
    }
    /// Whether an airlock is whole enough to hold on to, and nothing is in front
    /// of it.
    pub fn fit(&self, d: &Door) -> bool {
        let h = &self.hatches[d.hatch];
        let pod = self.ship.tile_pod(d.at - d.out.as_vec3() * 12.);
        // Holes in the door itself do not count, since it slides out of the way.
        let gone = |i: usize| {
            self.ship.pods[i].wrecked || self.cabin.is_some_and(|c| !c.air.holds(i) || c.torn(i, h))
        };
        if h.dead || h.sealed() || pod.is_none_or(gone) {
            return false;
        }
        let across = |a: i32, b: i32| match h.axis {
            0 => IVec3::new(0, b, a),
            1 => IVec3::new(a, 0, b),
            _ => IVec3::new(a, b, 0),
        };
        let (mut all, mut left) = (0, 0);
        for a in -23..=23 {
            for b in -23..=23 {
                let p = h.center + across(a, b);
                if !opening(h.class(), a, b) {
                    for k in -5..=5 {
                        let q = p + d.out * k;
                        if crate::inside(q) && self.plan[crate::index(q)] != 0 {
                            all += 1;
                            left += (self.hull.get(q) != 0) as u32;
                        }
                    }
                } else if opening(Class::Crew, a, b) {
                    let ahead = (6..).map(|k| p + d.out * k);
                    if ahead
                        .take_while(|q| crate::inside(*q))
                        .any(|q| self.hull.get(q) != 0)
                    {
                        return false;
                    }
                }
            }
        }
        all > 0 && left as f32 >= all as f32 * FRAME
    }
    /// The way out to dock with: one that works, or else any.
    pub fn door(&self) -> Option<Door> {
        let doors = self.doors();
        let good = doors.iter().find(|d| self.fit(d));
        good.or(doors.first()).copied()
    }
}
impl Bridge {
    /// Metres that are out, if any.
    pub fn reach(&self) -> f32 {
        self.out * 0.05
    }
    /// Whether it has found an airlock to reach for.
    pub fn fits(&self) -> bool {
        self.ends.is_some()
    }
    /// Whether people can walk through without a suit.
    pub fn ready(&self) -> bool {
        self.open && self.air > 0.1
    }
}
impl Sim {
    /// The ship in front as seen from outside.
    pub(crate) fn own_side(&self) -> Side<'_> {
        Side {
            shell: &self.shell,
            hatches: &self.hatches,
            ship: &self.ship,
            hull: &self.hull,
            plan: &self.blueprint,
            cabin: self.cabin.as_ref(),
            pivot: self.flight.pivot,
        }
    }
    /// Both ships as seen from outside: the station, and the crew's own.
    pub(crate) fn sides(&self) -> Option<(Side<'_>, Side<'_>)> {
        let o = self.other.as_ref()?;
        let here = self.own_side();
        let there = Side {
            shell: &o.shell,
            hatches: &o.hatches,
            ship: &o.ship,
            hull: &o.hull,
            plan: &o.blueprint,
            cabin: o.cabin.as_ref(),
            pivot: o.flight.pivot,
        };
        Some(if self.slot == 0 {
            (there, here)
        } else {
            (here, there)
        })
    }
    /// The airbridge, while there is any of it out.
    pub(crate) fn tube(&self) -> Option<Tube> {
        let job = self.job.as_ref()?;
        let b = &job.bridge;
        if job.place != Place::Station || b.out <= 0. {
            return None;
        }
        Some(Tube {
            link: if self.slot == 1 {
                None
            } else {
                Some(self.link()?)
            },
            start: b.start,
            dir: b.dir,
            out: b.out,
            air: b.joined.then_some(b.air),
        })
    }
    /// The way across to the station for the bots of the ship in front, while the airbridge
    /// is open: its own hatch, a place inside of that, and one at the station's end.
    pub(crate) fn crossing(&self) -> Option<(usize, Vec3, Vec3)> {
        let b = self.job.as_ref().map(|j| &j.bridge)?;
        if self.slot != 0 || !b.joined || !b.open || b.leaving || b.told {
            return None;
        }
        let (link, along) = (self.link()?, |d: f32| b.start + b.dir * d);
        Some((b.ends?.1, link.back(along(b.length + 18.)), link.back(along(12.))))
    }
    fn bots_across(&mut self) -> bool {
        self.on_slot(0, |s| s.bots.all.iter().any(|b| b.across.is_some() && s.bots_live(b.home)))
    }
    /// Whether whoever is in front is between the station and the ship, in the
    /// airbridge.
    pub fn on_bridge(&self) -> bool {
        self.bay().is_none() && self.tube().is_some_and(|t| t.within(self.pos, 0.))
    }
    /// Pressure at a place, in the rooms of this ship or in the airbridge.
    pub(crate) fn pressure_at(&self, cabin: &Cabin, p: Vec3) -> f32 {
        if let Some(i) = cabin.at(p) {
            return cabin.air.pressure(i);
        }
        let tube = self.tube().filter(|t| t.within(p, 1.));
        tube.and_then(|t| t.air).unwrap_or(0.)
    }
    /// Whether anybody is in the airbridge or in a doorway at one of its ends.
    pub(crate) fn bridge_taken(&mut self) -> bool {
        let mut taken = false;
        self.each_crew(|s| {
            let near = s.tube().is_some_and(|t| t.within(s.pos, 12.));
            // It does not wait for the dead.
            taken |= near && s.mode == Mode::Suit && !s.crew.lost;
        });
        taken
    }
    fn on_slot<R>(&mut self, slot: usize, f: impl FnOnce(&mut Self) -> R) -> R {
        self.aboard(slot, f)
    }
    /// Find the airlock on the ship that lines up with the station's.
    fn line_up(&self) -> Option<Bridge> {
        // Nobody has any business in a fuel depot.
        let link = self.link().filter(|_| !self.at_pump())?;
        let (port, own) = self.sides()?;
        let from = port.door().filter(|d| port.fit(d))?;
        let dir = from.out.as_vec3();
        let place = |p: Vec3| {
            // From the ship to the station.
            if self.slot == 0 {
                link.point(p)
            } else {
                link.back(p)
            }
        };
        own.doors().into_iter().find_map(|d| {
            let to = place(d.at) - from.at;
            let out = place(d.at + d.out.as_vec3()) - place(d.at);
            let length = to.dot(dir);
            let straight = (to - dir * length).length() < OFF && out.dot(dir) < -0.99;
            (straight && length > 12. && own.fit(&d)).then(|| Bridge {
                ends: Some((from.hatch, d.hatch)),
                start: from.at,
                dir,
                length,
                ..Default::default()
            })
        })
    }
    /// Shut both hatches. True once they are.
    fn shut_ends(&mut self, (port, own): (usize, usize)) -> bool {
        let mut shut = true;
        for (slot, i) in [(1, port), (0, own)] {
            shut &= self.on_slot(slot, |s| {
                let near: Vec<IVec3> = s.crowd().chain(s.bots.places()).map(|p| p.floor().as_ivec3()).collect();
                s.hatches.get_mut(i).is_none_or(|h| {
                    // Not on anybody.
                    h.closing |= !near.iter().any(|p| h.covers(*p, 6));
                    h.dead || h.shut_now()
                })
            });
        }
        shut
    }
    /// Shut whatever door of the ship in front leads outside, but for those that drones come
    /// back through, so that no air gets lost once it is docked.
    pub(crate) fn shut_out(&mut self) {
        for i in 0..self.hatches.len() {
            let bay = self.beside(i).iter().any(|p| self.ship.pods[*p].mount.cradle.is_some());
            let h = &mut self.hatches[i];
            h.closing |= h.outer && !h.dead && !bay;
        }
    }
    /// Tell both ships which hatch does not lead into space for now.
    fn mark_ends(&mut self, joined: Option<(usize, usize)>, air: f32) {
        for slot in 0..2 {
            let end = joined.map(|e| (if slot == 1 { e.0 } else { e.1 }, air));
            self.on_slot(slot, |s| {
                if let Some(c) = &mut s.cabin {
                    c.bridge = end;
                }
            });
        }
    }
    /// The station's end shuts at once, for when the ship is about to change.
    pub(crate) fn drop_bridge(&mut self) {
        let Some(b) = self.job.as_mut().map(|j| std::mem::take(&mut j.bridge)) else {
            return;
        };
        if self.other.is_none() {
            return;
        }
        if let Some(ends) = b.ends {
            self.shut_ends(ends);
            self.on_slot(1, |s| {
                let (hull, plan) = (&mut s.hull, &mut s.blueprint);
                if let Some(h) = s.hatches.get_mut(ends.0) {
                    while !h.dead && !h.shut_now() {
                        h.advance(hull, plan, &[]);
                    }
                }
            });
        }
        self.mark_ends(None, 0.);
    }
    /// One tick of the airbridge at the station. True once it is out of the way
    /// of a ship that wants to leave.
    pub(crate) fn step_bridge(&mut self) -> bool {
        let job = self.job.as_mut().unwrap();
        let held = job.dock == Dock::Held;
        let mut b = std::mem::take(&mut job.bridge);
        if !held {
            // The ship is gone, however that came about.
            if let Some(ends) = b.ends {
                self.shut_ends(ends);
                self.mark_ends(None, 0.);
            }
            return true;
        }
        b.look -= DT;
        if b.look <= 0. {
            b.look = LOOK;
            let fits = self.line_up();
            match (b.ends, fits) {
                (None, Some(new)) if !b.leaving => b = Bridge { look: LOOK, ..new },
                (None, None) if !b.told && !b.leaving && !self.at_pump() => {
                    b.told = true;
                    self.each_crew(|s| {
                        s.notify("NO WORKING AIRLOCK FOR THE AIRBRIDGE   /   SUIT UP TO CROSS");
                    });
                }
                _ => {}
            }
            // Something broke off, or got in the way.
            if b.ends.is_some() && fits.is_none() && !b.told {
                b.told = true;
                self.each_crew(|s| s.notify("AIRBRIDGE LOST ITS HOLD   /   KEEP CLEAR"));
            }
            if b.told && fits.is_some_and(|f| f.ends == b.ends) {
                b.told = false;
            }
        }
        let Some(ends) = b.ends else {
            let done = b.leaving;
            self.job.as_mut().unwrap().bridge = b;
            return done;
        };
        // Keep the place, so that everyone in there still has walls and air.
        self.job.as_mut().unwrap().bridge = b;
        let broken = b.told;
        if (b.leaving || broken) && b.joined && self.bridge_taken() {
            if b.leaving {
                self.each_crew(|s| s.notify("SOMEBODY IS IN THE AIRBRIDGE"));
            }
            b.leaving = false;
        } else if (b.leaving || broken) && b.joined && self.bots_across() {
            // They turn back by themselves.
        } else if b.leaving || broken {
            if b.joined {
                b.wait += DT;
                if self.shut_ends(ends) || b.wait > PATIENCE {
                    (b.joined, b.open, b.air, b.wait) = (false, false, 0., 0.);
                }
            } else {
                b.out -= b.speed() * HURRY * DT;
                if b.out <= 0. {
                    let (leaving, told) = (b.leaving, b.told);
                    b = Bridge {
                        leaving,
                        told,
                        look: LOOK,
                        ..Default::default()
                    };
                    self.mark_ends(None, 0.);
                    self.job.as_mut().unwrap().bridge = b;
                    return leaving;
                }
            }
        } else if b.out < b.length {
            b.out = (b.out + b.speed() * DT).min(b.length);
            b.joined = b.out >= b.length;
        }
        if b.joined {
            self.air_bridge(&mut b, ends);
        }
        self.mark_ends(b.joined.then_some(ends), b.air);
        self.job.as_mut().unwrap().bridge = b;
        false
    }
    /// The station fills it, and it shares air with whatever is open to it.
    fn air_bridge(&mut self, b: &mut Bridge, ends: (usize, usize)) {
        let coming = b.leaving || b.told;
        if !b.open && !coming {
            b.wait += DT;
        }
        let room = std::f32::consts::PI * (HALF * 0.05).powi(2) * b.length * 0.05;
        let mut full = 0.2;
        for (slot, i) in [(1, ends.0), (0, ends.1)] {
            b.air = self.on_slot(slot, |s| {
                let Some(c) = &mut s.cabin else { return b.air };
                full = c.air.settings.full;
                c.share(i, b.air, room)
            });
        }
        b.air = (b.air + full * DT / FILL).min(full);
        if !b.open && !coming && (b.air >= full * 0.95 || b.wait > ENOUGH) {
            (b.open, b.wait) = (true, 0.);
            for (slot, i) in [(1, ends.0), (0, ends.1)] {
                self.on_slot(slot, |s| {
                    if let Some(c) = &mut s.cabin {
                        c.free_lock(i);
                    }
                    if let Some(h) = s.hatches.get_mut(i) {
                        h.closing = false;
                    }
                });
            }
            self.each_crew(|s| s.notify("AIRBRIDGE READY   /   NO SUIT NEEDED TO CROSS"));
        }
    }
    /// Models to draw the airbridge with, in cells of whichever ship is in front:
    /// middle, turn, size and place in `models`.
    pub fn bridge_parts(&self) -> Vec<(Vec3, Quat, IVec3, usize)> {
        let Some(t) = self.tube() else {
            return Vec::new();
        };
        let turn = Quat::from_rotation_arc(Vec3::X, t.dir);
        // From the face of one wall to that of the other.
        let (mut at, end) = (5f32, t.out - 5.);
        let mut out = Vec::new();
        let mut add = |k: usize, from: f32| {
            let mid = t.start + t.dir * (from + PIECES[k] as f32 * 0.5);
            let (mid, turn) = match t.link {
                Some(l) => (l.back(mid), (l.turn.inverse() * turn).normalize()),
                None => (mid, turn),
            };
            let first: i32 = PIECES[..k].iter().map(|l| l * WIDE * WIDE).sum();
            out.push((mid, turn, size(k), first as usize));
        };
        let lip = PIECES[LIP] as f32;
        for (k, length) in PIECES.iter().map(|l| *l as f32).enumerate() {
            while at + length <= end - lip {
                add(k, at);
                at += length;
            }
        }
        // The pieces slide over each other by what is left.
        if at < end - lip && end - lip - 4. >= 5. {
            add(LIP - 1, end - lip - 4.);
        }
        if end - lip >= 5. {
            add(LIP, end - lip);
        }
        out
    }
}
impl Bridge {
    fn speed(&self) -> f32 {
        SPEED.max(self.length / LONGEST)
    }
}
/// Lengths of the pieces it is drawn with. The last one is the lip that presses
/// against the ship, and fills what is left between.
const PIECES: [i32; 4] = [48, 16, 4, 4];
const LIP: usize = 3;
/// Size of all the models.
pub const BYTES: usize = 72 * (WIDE * WIDE) as usize;
/// Most pieces it can take, between ships as far apart as their hulls allow.
pub const MOST: usize = 16;
const WIDE: i32 = 48;
fn size(k: usize) -> IVec3 {
    IVec3::new(PIECES[k], WIDE, WIDE)
}
/// The pieces, one after the other, reaching along X.
pub fn models() -> Vec<u8> {
    let mut all = Vec::new();
    for k in 0..PIECES.len() {
        for z in 0..WIDE {
            for y in 0..WIDE {
                for x in 0..PIECES[k] {
                    let [a, b] = [y, z].map(|v| (v as f32 + 0.5 - WIDE as f32 * 0.5).abs());
                    let off = (a.max(b) - HALF).max((a + b - CORNER) * 0.707);
                    let rib = PIECES[k] > 4 && x % 16 < 2;
                    let floor = y < WIDE / 2 && b < 7.;
                    all.push(match off {
                        o if o < 0. => 0,
                        // The lip covers wider doors as well.
                        _ if k == LIP => 4 + ((y + z).rem_euclid(8) < 4) as u8,
                        o if o >= WALL => 0,
                        // Strips of light along the corners.
                        _ if (a - b).abs() < 2.5 => 11,
                        _ if rib => 3,
                        _ if floor => 3,
                        _ if b < 9. && a > b => 5,
                        _ => 1,
                    });
                }
            }
        }
    }
    debug_assert_eq!(all.len(), BYTES);
    all
}
impl Cabin {
    /// Even out the air between the airbridge and the room behind a hatch, if that
    /// is open. Returns what is left in the bridge.
    fn share(&mut self, hatch: usize, air: f32, room: f32) -> f32 {
        let Some(pod) = self.gap(hatch) else {
            return air;
        };
        let here = self.air.pressure(pod);
        let volume = self.air.volumes[pod].max(0.1);
        let mean = (here * volume + air * room) / (volume + room);
        let mix = 1. - crate::maths::exp(-DT / self.air.settings.mixing.max(DT));
        let moved = self.air.add(pod, (mean - here) * mix);
        air - moved * volume / room
    }
}
/// Whether the bridge leaves room for a suit.
const _: () = assert!(HALF > RADIUS * 2.);
