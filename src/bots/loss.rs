//! How repair bots get destroyed, by whatever hurts people as well, and how their
//! station makes new ones out of scrap. A bot that is lost counts as one in its bay.
use super::*;
use crate::encounter::part_of;
/// Tonnes of scrap in a new one, and seconds that it takes.
pub const COST: f32 = 0.25;
pub const REBUILD: f32 = 30.;
/// Tonnes that a new station comes with.
pub(super) const FIRST: f32 = 2. * COST;
/// Seconds in the middle of a full fire that one lasts, and to be mended in its bay.
const BURNS: f32 = 5.;
const MENDS: f32 = 20.;
/// How far they stay away from flames, in cells.
const WARY: f32 = 23.;
/// Half the width of one, for what hits it.
const HALF: f32 = 3.8;
/// How much of a blast gets to one in its bay.
const HOUSED: f32 = 0.35;

impl Bots {
    /// The first bot on a line in cells of the ship, and how far along, from 0 to 1.
    pub(crate) fn on(&self, a: Vec3, b: Vec3, r: f32) -> Option<(usize, f32)> {
        let way = b - a;
        let all = self.all.iter().enumerate().filter(|(_, o)| !o.lost);
        let met = all.filter_map(|(k, o)| {
            let t = ((o.pos - a).dot(way) / way.length_squared().max(1e-6)).clamp(0., 1.);
            ((a + way * t).distance(o.pos) < HALF + r).then_some((k, t))
        });
        met.min_by(|a, b| a.1.total_cmp(&b.1))
    }
}
impl Sim {
    /// Something flies from one place in space to another. If it meets a bot of any of the
    /// ships before a wall, that takes the harm. Returns how far along that was.
    pub(crate) fn hit_bot(&mut self, from: Vec3, to: Vec3, r: f32, harm: f32) -> Option<f32> {
        let own = (self.slot, &self.bots, &self.flight);
        let ships = std::iter::once(own).chain(self.others().map(|o| (o.slot, &o.bots, &o.flight)));
        let met = ships.filter(|s| !s.1.all.is_empty()).filter_map(|(slot, bots, flight)| {
            let (a, b) = crate::encounter::passing(flight, from, to);
            let (k, t) = bots.on(a, b, r)?;
            Some((slot, k, t, a - b))
        });
        for (slot, k, t, back) in met.collect::<Vec<_>>() {
            if self.meets(from, to).is_some_and(|w| part_of(&w) < t) {
                continue;
            }
            self.aboard(slot, |s| s.hurt_bot(k, harm, back));
            return Some(t);
        }
        None
    }
    /// `out` is the way that sparks fly.
    pub(crate) fn hurt_bot(&mut self, k: usize, harm: f32, out: Vec3) {
        // Security at the station sees to it that nothing comes to harm.
        if self.at_station() {
            return;
        }
        let b = &mut self.bots.all[k];
        b.health -= harm;
        let at = b.pos;
        self.burst_here("hit", "DRONE", at, out.normalize_or(Vec3::Y), 1.);
    }
    /// A blast at a place in space, on the bots of every ship. The same as for people.
    pub(crate) fn jolt_bots(&mut self, at: Vec3, reach: f32, force: f32) {
        let ships: Vec<usize> = std::iter::once(self.slot).chain(self.slots_beside()).collect();
        for slot in ships {
            self.aboard(slot, |s| {
                let from = s.local(at);
                for k in 0..s.bots.all.len() {
                    let b = &s.bots.all[k];
                    let to = b.pos - from;
                    let hard = force / (1. + to.length_squared() / (reach * reach));
                    if b.lost || hard < 0.04 || to.length() > reach * 6. {
                        continue;
                    }
                    let housed = b.task == Task::Docked;
                    let walled = s.strike(from, to.normalize_or_zero(), (to.length() - 6.).max(0.)).is_some();
                    let share = if housed { HOUSED } else { 1. } * if walled { crate::tune::PEOPLE_MUFFLED.get() } else { 1. };
                    let harm = hard * share - 0.25;
                    if harm > 0. {
                        s.hurt_bot(k, harm, -to);
                    }
                }
            });
        }
    }
    /// One tick of what hurts a bot, and mends it.
    pub(super) fn wear_bot(&self, b: &mut Bot) {
        if b.task != Task::Docked {
            b.health -= self.flames_at(b.pos) * DT / BURNS;
        } else if self.bots_live(b.home) {
            b.health = (b.health + DT / MENDS).min(1.);
        }
    }
    /// Those that are done for fall to pieces, and stations make new ones, one at a time.
    pub(super) fn step_wrecked(&mut self) {
        for k in 0..self.bots.all.len() {
            let b = &self.bots.all[k];
            let gone = b.task == Task::Docked && self.ship.pods[b.home].wrecked;
            if !b.lost && (b.health <= 0. || gone) {
                self.lose_bot(k);
            }
        }
        let mut homes: Vec<usize> = Vec::new();
        for k in 0..self.bots.all.len() {
            let (home, bay) = (self.bots.all[k].home, self.bots.all[k].bay);
            if !self.bots.all[k].lost || homes.contains(&home) || !self.bots_live(home) {
                continue;
            }
            homes.push(home);
            if self.bots.all[k].built == 0. {
                if self.bots.scrap < COST {
                    continue;
                }
                self.bots.scrap -= COST;
            }
            self.bots.all[k].built += DT / REBUILD;
            if self.bots.all[k].built >= 1. {
                if let Some((at, out)) = self.bot_bay(home, bay) {
                    self.bots.all[k] = Bot::new(home, bay, at, out);
                    self.announce(format!("REPAIR BOT {} REBUILT", k + 1));
                }
            }
        }
    }
    fn lose_bot(&mut self, k: usize) {
        let b = &self.bots.all[k];
        let (home, bay) = (b.home, b.bay);
        let Some((at, out)) = self.bot_bay(home, bay) else { return };
        let doors = b.doors.clone();
        let next = Bot { lost: true, health: 0., doors, ..Bot::new(home, bay, at, out) };
        let b = std::mem::replace(&mut self.bots.all[k], next);
        // What it had in its arms stays there.
        if let Some(l) = b.load {
            let mut item = Item::new(l.kind, b.pos);
            item.fill = Some(l.left).filter(|n| *n < full(l.spec()));
            item.worth = b.cube;
            item.velocity = b.velocity * 0.5;
            item.spin = Vec3::new(0.5, 0.3, -0.4);
            if l.left > 0 {
                self.items.push(item);
            }
        }
        if b.task != Task::Docked {
            let cells: Vec<(IVec3, u8)> = (model().into_iter().enumerate())
                .filter(|(n, m)| *m != 0 && n % 5 != 0)
                .map(|(n, m)| {
                    let n = n as i32;
                    (IVec3::new(n % SIZE.x, n / SIZE.x % SIZE.y, n / SIZE.x / SIZE.y), m)
                })
                .collect();
            let place = self.global(b.pos);
            let (turn, drift) = (self.flight.attitude * b.turn, self.drift(place) + self.flight.attitude * b.velocity * 0.05);
            let slot = self.slot;
            self.debris.throw(&cells, SIZE.as_vec3() * 0.5, (place, turn), drift, turn * Vec3::new(1.5, 0.7, -1.1), slot);
        }
        self.burst_here("blast", "GEAR", b.pos, Vec3::Y, 0.2);
        self.announce(format!("REPAIR BOT {} DESTROYED", k + 1));
    }
    /// Whether a station that works has use for a cube of scrap, and which one that is.
    /// They share what is in them.
    fn hopper(&self) -> Option<usize> {
        let mut all = self.bots.all.iter().map(|b| b.home);
        let home = all.find(|h| self.bots_live(*h))?;
        (self.bots.scrap < 3. * COST).then_some(home)
    }
    /// The station ahead, for a cube of scrap in hand.
    pub(crate) fn station_wants(&self, item: &Item) -> bool {
        if item.spec().id != "SCRAP_CUBE" || self.hopper().is_none() {
            return false;
        }
        let hit = self.hull.pick(self.pos, self.basis()[0]);
        hit.is_some_and(|p| self.pos.distance(p) < 70. && self.bot_panel(p).is_some())
    }
    pub(crate) fn feed_station(&mut self, i: usize) {
        let item = self.remove_item(i);
        self.bots.scrap += item.worth.map_or(1., |w| w.tonnes);
        self.notify(format!("SCRAP FOR {} REPAIR BOTS", (self.bots.scrap / COST) as u32));
    }
    fn hopper_at(&self, home: usize) -> Option<Vec3> {
        self.bot_bay(home, 1).map(|(at, out)| at + out * 14.)
    }
    /// Bring a cube of scrap to the station if there is not enough for a new bot.
    pub(super) fn fetch_scrap(&mut self, k: usize, b: &Bot, others: &[Task]) -> Option<Task> {
        let home = self.hopper()?;
        let kind = crate::modules::item("SCRAP_CUBE")?;
        if b.load.is_some_and(|l| l.kind == kind) {
            let at = self.hopper_at(home)?;
            return self.reachable(b, at, true).then_some(Task::Scrap(home));
        }
        let coming = |o: &Bot| o.load.is_some_and(|l| l.kind == kind) || o.scrap;
        if self.bots.scrap >= COST || b.load.is_some() || self.bots.all.iter().enumerate().any(|(n, o)| n != k && coming(o)) {
            return None;
        }
        let leave = self.may_leave(k, b);
        let loose = self.items.iter().filter(|i| i.kind == kind && at_rest(i)).map(|i| (i.pos, Task::Fetch(i.id)));
        let mut all: Vec<(Vec3, Task)> = loose.collect();
        // The tray of the compactor as well as the pens.
        for (n, p) in self.piles.iter().enumerate().filter(|(_, p)| p.tray != Tray::Made) {
            for i in (0..p.cubes.len()).filter(|i| p.top(*i) == Some(*i)) {
                if p.cubes[i].as_ref().is_some_and(|c| c.item.kind == kind) {
                    let (lo, hi) = p.place(i);
                    all.push(((lo + hi + 1).as_vec3() * 0.5, Task::Take(n, i)));
                }
            }
        }
        self.nearest(b, others, leave, all)
    }
    pub(super) fn drop_scrap(&mut self, k: usize, b: &mut Bot, home: usize) {
        let Some(at) = self.hopper_at(home).filter(|_| b.load.is_some_and(|l| l.spec().id == "SCRAP_CUBE")) else {
            return self.done(b);
        };
        match self.fly_bot(k, b, at, 20.) {
            Trip::Going => {}
            Trip::NoWay => self.give_up(b, at),
            Trip::There => {
                b.load = None;
                self.bots.scrap += b.cube.take().map_or(1., |w| w.tonnes);
                self.done(b);
            }
        }
    }
    /// Whether they keep out of a place because of a fire.
    pub(super) fn too_hot(&self, at: Vec3) -> bool {
        self.fires.iter().any(|f| f.pos.distance(at) < WARY)
    }
    /// The same on a way that begins at `from`. If that is in the flames already, they have
    /// to get out of there.
    pub(super) fn shuns(&self, from: Vec3) -> impl Fn(Vec3) -> bool + '_ {
        let inside = self.too_hot(from);
        move |p| !self.fires.is_empty() && self.too_hot(p) && !(inside && p.distance(from) < 2. * WARY)
    }
    /// Which way to back off from flames, and how much.
    pub(super) fn off_flames(&self, at: Vec3) -> Vec3 {
        let push = |f: &crate::fire::Fire| {
            let off = at - f.pos;
            off.normalize_or(Vec3::Y) * (WARY - 3. - off.length()).max(0.) * 5.
        };
        self.fires.iter().map(push).sum()
    }
}
