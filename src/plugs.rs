//! What reactors run on. Every reactor has sockets for energy plugs, which wear out
//! with the power it makes. They can be pulled out and swapped, and each has a
//! gauge beside it. A refinery in a hangar makes new ones out of radioactives.
use crate::{
    asteroid::RADIOACTIVE,
    items::Item,
    modules::{catalog, Stat, System},
    press::Tray,
    ship::Pod,
    sim::{Mode, Sim, DT},
    Volume,
};
use glam::{IVec3, Vec3};
/// Seconds that a new plug lasts with its reactor flat out.
pub const FULL: f32 = 3600.;
/// The most sockets on one reactor.
pub const MOST: usize = 8;
/// Below this share of its life a plug gives less and less, down to what a spent
/// one still gives. That way nobody is ever stranded.
const WORN: f32 = 0.3;
const SPENT: f32 = 0.25;
/// Tonnes of radioactives in a plug, seconds to make one, and the tonnes that a
/// refinery holds.
pub const CHARGE: f32 = 0.25;
pub const COOK: f32 = 10.;
pub const VAT: f32 = 2.;
const REACH: f32 = 60.;
/// Share of its cells that a plug needs to work.
const SOUND: f32 = 0.7;
/// Lights on a gauge, and how far it is from the middle of the socket.
const LIGHTS: i32 = 6;
const GAUGE: i32 = 5;
/// From one socket to the next.
pub const PITCH: i32 = 10;
const DEPTH: i32 = 4;
/// Share of its part of the power that a plug gives with so many seconds left.
pub fn output(left: f32) -> f32 {
    let k = left / (FULL * WORN);
    SPENT + (1. - SPENT) * k.clamp(0., 1.)
}
/// Out of a hundred, and only nothing when nothing is left.
pub fn percent(left: f32) -> u32 {
    (left * 100. / FULL).ceil() as u32
}
/// A socket, seen from the front: its middle, which way is right, and out.
#[derive(Clone, Copy, Debug)]
pub struct Socket {
    pub base: IVec3,
    pub across: IVec3,
    pub up: IVec3,
    pub out: IVec3,
}
impl Socket {
    fn cell(&self, x: i32, y: i32, z: i32) -> IVec3 {
        self.base + self.across * x + self.up * y + self.out * z
    }
    /// The plug and what it is made of. Nothing for an empty socket.
    fn plug(&self, left: Option<f32>) -> impl Iterator<Item = (IVec3, u8)> + '_ {
        let boxes = (-DEPTH..=1).flat_map(|z| (-2..=3).map(move |y| (y, z)));
        let all = boxes.flat_map(|(y, z)| (-3..=3).map(move |x| (x, y, z)));
        let grip = |x: i32, y: i32| x.abs() <= 1 && (0..=1).contains(&y);
        all.filter(move |(x, y, z)| *z < 1 || grip(*x, *y))
            .map(move |(x, y, z)| {
                let rim = x.abs() == 3 || y == -2 || y == 3;
                let m = match left {
                    None => 0,
                    Some(_) if z == 1 => 5,
                    Some(_) if z < 0 || rim || grip(x, y) => 3,
                    // Glows for as long as it is good.
                    Some(n) if n > FULL * WORN => 11,
                    Some(n) if n > 0. => 13,
                    Some(_) => 4,
                };
                (self.cell(x, y, z), m)
            })
    }
    fn gauge(&self, left: Option<f32>) -> impl Iterator<Item = (IVec3, u8)> + '_ {
        let share = left.unwrap_or(0.) / FULL;
        let lit = (share * LIGHTS as f32).ceil() as i32;
        let on = if share > WORN { 11 } else { 13 };
        // A single red light for one that is spent.
        let lit = if left.is_some() { lit.max(1) } else { 0 };
        (0..LIGHTS).map(move |k| {
            let m = if k < lit { on } else { 2 };
            (self.cell(GAUGE, k - 2, 0), m)
        })
    }
    /// Everything of it that is still there, as it looks with this plug.
    pub fn draw(&self, left: Option<f32>, v: &mut Volume) {
        for (c, m) in self.plug(left).chain(self.gauge(left)) {
            v.set(c, m);
        }
    }
    /// Space in front that it takes to get a plug in and out.
    pub(crate) fn front(&self) -> (IVec3, IVec3) {
        let (a, b) = (self.cell(-3, -4, 0), self.cell(GAUGE, 5, 18));
        (a.min(b), a.max(b))
    }
    /// Whether there is enough around it to hold a plug.
    fn whole(&self, v: &Volume) -> bool {
        let back = (-2..=3).flat_map(|y| (-3..=3).map(move |x| (x, y)));
        let left = back.filter(|(x, y)| v.get(self.cell(*x, *y, -DEPTH - 1)) != 0);
        left.count() as f32 >= 42. * SOUND
    }
    fn holds(&self, c: IVec3) -> bool {
        let to = c - self.base;
        let (x, y) = (self.across.dot(to), self.up.dot(to));
        // With the sides, which are all there is to see of an empty one.
        (-4..=GAUGE).contains(&x)
            && (-3..=4).contains(&y)
            && (-DEPTH - 1..=1).contains(&self.out.dot(to))
    }
}
impl Pod {
    pub fn sockets(&self) -> usize {
        self.mount.plugs.iter().flatten().count()
    }
    /// Share of its rated power that a reactor can make with the plugs in it.
    pub fn plugged(&self) -> f32 {
        let n = self.sockets();
        if n == 0 {
            return 1.;
        }
        let all = self.plugs.iter().flatten();
        all.fold(0., |a, left| a + output(*left)) / n as f32
    }
}
impl Sim {
    /// Socket or gauge under the crosshair, within reach.
    pub fn aimed_plug(&self) -> Option<(usize, usize)> {
        if self.mode != Mode::Suit {
            return None;
        }
        let d = self.basis()[0];
        let hit = self.hull.pick(self.pos, d)?;
        if self.pos.distance(hit) > REACH {
            return None;
        }
        let c = (hit + d * 0.05).floor().as_ivec3();
        self.ship.pods.iter().enumerate().find_map(|(i, p)| {
            let on = |s: &Option<Socket>| s.is_some_and(|s| s.holds(c));
            Some((i, p.mount.plugs.iter().position(on)?))
        })
    }
    /// Put a plug with so many seconds left in a socket, or empty it.
    pub fn set_plug(&mut self, pod: usize, k: usize, left: Option<f32>) {
        let Some(s) = self.ship.pods[pod].mount.plugs[k] else {
            return;
        };
        self.ship.pods[pod].plugs[k] = left;
        for (c, m) in s.plug(left).chain(s.gauge(left)) {
            self.hull.set(c, m);
            // Repairs do not bring back a plug that somebody took out.
            self.blueprint[crate::index(c)] = m;
        }
    }
    /// Pull a plug out, into the hands. False if there is none.
    pub(crate) fn pull_plug(&mut self, pod: usize, k: usize) -> bool {
        let kind = catalog().items.iter().position(|i| i.plug);
        let (Some(kind), Some(left)) = (kind, self.ship.pods[pod].plugs[k]) else {
            return false;
        };
        self.set_plug(pod, k, None);
        self.survey();
        let mut item = Item::new(kind, self.pos + self.basis()[0] * 18.);
        item.fill = Some(left as u32);
        self.notify(self.item_tag(&item));
        self.items.push(item);
        self.carry = Some(self.items.len() - 1);
        true
    }
    /// Put the plug in hand, item `i`, in a socket. What was in there comes out.
    pub(crate) fn swap_plug(&mut self, i: usize, pod: usize, k: usize) {
        let s = self.ship.pods[pod].mount.plugs[k].expect("a socket");
        let old = self.ship.pods[pod].plugs[k];
        let new = self.items[i].fill.map_or(FULL, |n| n as f32);
        let why = if !s.whole(&self.hull) {
            Some("THE SOCKET IS BROKEN")
        } else if old.is_none()
            && s.plug(None).any(|(c, _)| {
                let p = c.as_vec3() + 0.5;
                self.crowd().any(|c| p.distance(c) < crate::sim::RADIUS)
            })
        {
            Some("SOMEBODY IS IN THE WAY")
        } else {
            None
        };
        if let Some(why) = why {
            self.carry = Some(i);
            return self.notify(why);
        }
        match old {
            Some(n) => {
                self.items[i].fill = Some(n as u32);
                self.carry = Some(i);
            }
            None => {
                self.remove_item(i);
            }
        }
        self.set_plug(pod, k, Some(new));
        self.survey();
        let share = self.ship.pods[pod].plugged() * 100.;
        let name = self.ship.pods[pod].spec.name;
        self.notify(format!("PLUG IN   /   {name} AT {share:.0} %"));
    }
    /// One tick of wear for every plug in the ship.
    fn wear_plugs(&mut self) {
        let ship = &self.ship;
        let busy = match ship.supply && !ship.tripped {
            true => (ship.load / ship.capacity).min(1.),
            false => 0.,
        };
        for i in 0..self.ship.pods.len() {
            let p = &self.ship.pods[i];
            if p.sockets() == 0 {
                continue;
            }
            let work = if p.connected && p.running() { busy } else { 0. };
            for k in 0..MOST {
                let p = &self.ship.pods[i];
                let (Some(s), Some(left)) = (p.mount.plugs[k], p.plugs[k]) else {
                    continue;
                };
                let left = (left - work * DT).max(0.);
                self.ship.pods[i].plugs[k] = Some(left);
                let (mut all, mut sound) = (0, 0);
                for (c, m) in s.plug(Some(left)) {
                    all += 1;
                    // Foam in a hole is no plug.
                    if matches!(self.hull.get(c), 0 | 14) {
                        continue;
                    }
                    sound += 1;
                    self.repaint(c, m);
                }
                if (sound as f32) < all as f32 * SOUND {
                    self.set_plug(i, k, None);
                    if !self.derelict {
                        self.announce("ENERGY PLUG DESTROYED");
                    }
                    continue;
                }
                for (c, m) in s.gauge(Some(left)) {
                    if !matches!(self.hull.get(c), 0 | 14) {
                        self.repaint(c, m);
                    }
                }
            }
        }
    }
    fn repaint(&mut self, c: IVec3, m: u8) {
        if self.hull.get(c) != m {
            self.hull.set(c, m);
            self.blueprint[crate::index(c)] = m;
        }
    }
    /// The refinery under the crosshair, within reach.
    pub fn aimed_refinery(&self) -> Option<usize> {
        if self.mode != Mode::Suit {
            return None;
        }
        let hit = self.hull.pick(self.pos, self.basis()[0])?;
        if self.pos.distance(hit) > REACH {
            return None;
        }
        self.ship.pods.iter().position(|p| {
            let on = |(a, b): (IVec3, IVec3)| {
                hit.cmpge(a.as_vec3() - 0.5).all() && hit.cmple(b.as_vec3() + 1.5).all()
            };
            p.system == System::Refinery && p.terminal && p.bounds.is_some_and(on)
        })
    }
    /// Whether a refinery is whole and has power.
    pub fn refining(&self) -> bool {
        let mut pods = self.ship.pods.iter();
        let on = |p: &Pod| p.system == System::Refinery && p.connected && p.running();
        self.ship.supply && !self.ship.tripped && pods.any(on)
    }
    /// Whether the thing in hand can go in the refinery ahead.
    pub(crate) fn refinery_wants(&self, item: &Item) -> bool {
        let hot = item.worth.as_ref().map_or(0., |w| w.metals[RADIOACTIVE]);
        hot > 0. && self.press.hot + hot <= VAT + 1e-3 && self.aimed_refinery().is_some()
    }
    pub(crate) fn refine(&mut self, i: usize) {
        let item = self.remove_item(i);
        self.press.hot += item.worth.map_or(0., |w| w.metals[RADIOACTIVE]);
        let n = (self.press.hot / CHARGE + 1e-3) as u32;
        self.notify(match n {
            0 => "NOT ENOUGH FOR A PLUG YET".to_owned(),
            1 => "REFINING   /   ONE PLUG ON ITS WAY".to_owned(),
            _ => format!("REFINING   /   {n} PLUGS ON THEIR WAY"),
        });
    }
    /// One tick of the plugs and of the refinery.
    pub(crate) fn step_plugs(&mut self) {
        self.wear_plugs();
        // The last crumbs of several small cubes count as well.
        if self.press.hot < CHARGE - 1e-4 || !self.refining() {
            return;
        }
        self.press.cook = (self.press.cook + DT).min(COOK);
        if self.press.cook < COOK {
            return;
        }
        let Some(kind) = catalog().items.iter().position(|i| i.plug) else {
            return;
        };
        // It waits for room on its tray.
        let Some((pile, i)) = self.free_tray(Tray::Plugs) else {
            return;
        };
        self.press.hot = (self.press.hot - CHARGE).max(0.);
        self.press.cook = 0.;
        self.place_item(pile, i, Item::new(kind, Vec3::ZERO));
        self.announce("ENERGY PLUG READY");
    }
}
/// Sockets in a row, starting from the left.
pub(crate) fn row(n: usize) -> impl Iterator<Item = i32> {
    let first = -(PITCH * (n as i32 - 1)) / 2;
    (0..n as i32).map(move |k| first + PITCH * k)
}
/// Sockets on a reactor of these stats.
pub(crate) fn count(stats: &crate::modules::Stats) -> usize {
    (stats.get(Stat::Plugs) as usize).min(MOST)
}
