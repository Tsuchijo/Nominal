//! Repair bots. A station on the wall of a room keeps three of them, which come out by
//! themselves when the ship is damaged. They seal leaks with foam and weld what is
//! missing back in, with the same globs and cells as the sprayer and the repair tool.
//! What they use comes off the shelves: a bot takes one canister or one hull plate at
//! a time, and puts back what is left. They get everywhere that there is a way to
//! through the ship, and never go outside. While there is nothing to mend they fill
//! the shelves from the crafter. They never open a door between air and space, and keep
//! out of hangars and of airlocks that are in use.
use crate::{
    index,
    items::Item,
    life::LOW,
    modules::{System, Size},
    pack::{self, Pack},
    ship::Device,
    sim::{Sim, DT},
    weld::Chip,
    CELLS,
};
use glam::{IVec3, Quat, Vec3};
/// Bots in one station.
pub const CREW: usize = 3;
/// Width, height and length in cells. The nose is at z = 0.
pub const SIZE: IVec3 = IVec3::new(9, 7, 9);
/// Cells per second, with empty hands and with a load.
const SPEED: (f32, f32) = (80., 60.);
/// Half of the room that they need, in cells.
const GIRTH: f32 = 2.6;
/// From how far they work, and how far around the spot, in cells.
const REACH: f32 = 27.;
const WORK: i32 = 13;
/// Seconds between passes, and cells of hull and of copper in each. Together they are
/// a little faster than a person with the repair tool.
const PASS: f32 = 0.1;
const CELLS_EACH: (usize, usize) = (3, 2);
/// Seconds between globs of foam.
const SQUIRT: f32 = 0.16;
/// Seconds to look over the whole ship once.
const SWEEP: f32 = 1.;
/// Seconds until they try a place again that they did not get to.
const RETRY: f32 = 25.;
/// How close two spots are that count as one, in cells.
const SAME: f32 = 15.;
/// Rows of the panel with something to touch, from the top one down.
pub const ROWS: [usize; 8] = [4, 6, 8, 10, 12, 14, 16, 18];
/// What they have the crafter make for the shelves, in this order.
const GOODS: [&str; 3] = ["FOAM", "PLATES", "DOOR_SEAL"];
/// What the panel sets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Orders {
    /// They come out by themselves.
    pub auto: bool,
    pub foam: bool,
    pub weld: bool,
    /// Copper goes before hull.
    pub wires: bool,
    /// They open doors to rooms without air.
    pub vacuum: bool,
    /// Canisters and plates that they leave on the shelves.
    pub keep: usize,
    /// How many of each they see to it that there are, if there is a crafter.
    pub stock: usize,
}
impl Default for Orders {
    fn default() -> Self {
        Self { auto: true, foam: true, weld: true, wires: true, vacuum: true, keep: 0, stock: 4 }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Task {
    Docked,
    /// On the way back to the station.
    Home,
    /// For the item with this number.
    Fetch(u32),
    /// Off the pile of a crafter: which pile, and the place in it.
    Take(usize, usize),
    /// Back onto a shelf.
    Stow(usize),
    Seal(Vec3),
    Weld(IVec3),
    /// Somebody else has to be done first.
    Wait,
}
#[derive(Clone)]
pub struct Bot {
    /// The pod of its station, and which bay there.
    pub home: usize,
    pub bay: usize,
    pub pos: Vec3,
    velocity: Vec3,
    pub turn: Quat,
    pub task: Task,
    /// A canister of foam or a hull plate.
    pub load: Option<Pack>,
    pub chips: Vec<Chip>,
    /// Where its arc is burning.
    pub arc: Option<Vec3>,
    /// The damage that it is on its way to, or fetching something for.
    aim: Option<Vec3>,
    path: Vec<Vec3>,
    goal: Option<Vec3>,
    stuck: f32,
    wait: f32,
    /// Seconds at a leak that did not get any smaller.
    vain: f32,
    /// Work done since the last full check of the ship, and whether foam came off.
    worked: bool,
    cleared: bool,
    /// The doors that it opened, to shut again.
    doors: Vec<usize>,
}
/// Something that is missing.
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: IVec3,
    copper: bool,
    plate: bool,
}
/// All the bots of a ship.
#[derive(Clone, Default)]
pub struct Bots {
    pub all: Vec<Bot>,
    pub orders: Orders,
    /// Sent out by hand until all is done.
    pub sent: bool,
    /// Bricks that the ship was built with, how many of them were looked at, and what
    /// was found there.
    bricks: Vec<u32>,
    seen: usize,
    fresh: Vec<Spot>,
    spots: Vec<Spot>,
    /// Places without a way to them, and seconds until they are worth a try.
    cut_off: Vec<(Vec3, f32)>,
    /// They are out of plates, or of foam, that they need.
    pub short: [bool; 2],
    /// Why the shelves do not get filled.
    pub lack: Option<&'static str>,
    /// Until the next one may look for a job, and which one that is.
    think: f32,
    turn: usize,
    out: bool,
}
impl Bots {
    /// Where those are that are out.
    pub(crate) fn places(&self) -> Vec<Vec3> {
        let out = self.all.iter().filter(|b| b.task != Task::Docked);
        out.map(|b| b.pos).collect()
    }
    pub(crate) fn digest(&self) -> Vec<[f32; 6]> {
        let o = self.orders;
        let set = [o.auto, o.foam, o.weld, o.wires, o.vacuum, self.sent];
        let bits = set.iter().fold(0, |n, b| n * 2 + *b as u32);
        let head = [bits as f32, (o.keep + 8 * o.stock) as f32, self.spots.len() as f32, self.cut_off.len() as f32, 0., 0.];
        let one = |b: &Bot| {
            let left = b.load.map_or(-1., |l| l.left as f32);
            let [x, y, z] = b.pos.to_array();
            [x, y, z, left, b.chips.len() as f32, b.path.len() as f32]
        };
        match self.all.is_empty() {
            true => Vec::new(),
            false => std::iter::once(head).chain(self.all.iter().map(one)).collect(),
        }
    }
    /// Damage that they know of, and how much of it they cannot get to.
    pub fn damage(&self) -> (usize, usize) {
        let far = |s: &&Spot| self.closed(s.at.as_vec3());
        (self.spots.len(), self.spots.iter().filter(far).count())
    }
    fn closed(&self, at: Vec3) -> bool {
        self.cut_off.iter().any(|c| c.0.distance(at) < SAME)
    }
}
impl Bot {
    pub fn has(&self, foam: bool) -> bool {
        self.load.is_some_and(|l| l.left > 0 && if foam { l.spec().foam } else { l.spec().plate })
    }
    /// How much of its load is left, in percent.
    pub fn percent(&self) -> Option<u32> {
        let l = self.load?;
        Some((l.left * 100).div_ceil(full(l.spec())))
    }
    pub fn doing(&self) -> &'static str {
        match self.task {
            Task::Docked => "IN ITS BAY",
            Task::Home => "COMING BACK",
            Task::Fetch(_) | Task::Take(..) => "FETCHING",
            Task::Stow(_) => "STOWING",
            Task::Seal(_) => "SEALING",
            Task::Weld(_) => "WELDING",
            Task::Wait => "WAITING",
        }
    }
    /// Middle of a plate that it carries below.
    pub fn slung(&self) -> (Vec3, Quat) {
        (self.pos + self.turn * Vec3::new(0., -7.5, 1.), self.turn)
    }
    fn stop(&mut self) {
        self.path.clear();
        self.goal = None;
        self.stuck = 0.;
    }
}
fn full(spec: &crate::modules::ItemSpec) -> u32 {
    match spec.foam {
        true => crate::foam::FULL,
        false => pack::FULL,
    }
}
/// How a trip is going.
#[derive(PartialEq)]
enum Trip {
    Going,
    There,
    NoWay,
}
impl Sim {
    /// The station whose screen has `p` on it.
    pub fn bot_panel(&self, p: Vec3) -> Option<usize> {
        let on = |q: &crate::ship::Pod| {
            q.system == System::RepairStation && q.mount.panel.is_some_and(|n| n.locate(p).is_some())
        };
        self.ship.pods.iter().position(on)
    }
    /// Middle of a bay, and the way out of it.
    pub(crate) fn bot_bay(&self, home: usize, bay: usize) -> Option<(Vec3, Vec3)> {
        let q = self.ship.pods.get(home)?.mount.panel?;
        let along = 16.5 + 12. * (bay as f32 - 1.);
        let at = q.corner + q.across * along + q.down * 33.5 - q.normal() * 0.5;
        Some((at, q.normal()))
    }
    /// Whether a station works.
    fn bots_live(&self, home: usize) -> bool {
        let p = &self.ship.pods[home];
        p.terminal && !p.wrecked && self.ship.live_at(Device::Bots, p.spec.id)
    }
    /// What is on the shelves for them: canisters or plates.
    pub fn bot_stock(&self, foam: bool) -> usize {
        self.items.iter().filter(|i| i.slot.is_some() && fits(i, foam)).count()
    }
    pub fn on_shelves(&self, id: &str) -> usize {
        let kind = crate::modules::item(id);
        self.items.iter().filter(|i| i.slot.is_some() && Some(i.kind) == kind).count()
    }
    /// Touch a row of the panel.
    pub fn touch_bots(&mut self, row: usize) {
        let Some(k) = ROWS.iter().position(|r| (*r..r + 2).contains(&row)) else { return };
        let o = &mut self.bots.orders;
        let flip = |b: &mut bool| {
            *b = !*b;
            if *b { "ON" } else { "OFF" }
        };
        let text = match k {
            0 => format!("AUTO DEPLOY {}", flip(&mut o.auto)),
            1 => format!("SEAL LEAKS {}", flip(&mut o.foam)),
            2 => format!("WELD DAMAGE {}", flip(&mut o.weld)),
            3 => format!("WIRES FIRST {}", flip(&mut o.wires)),
            4 => format!("ROOMS WITHOUT AIR {}", flip(&mut o.vacuum)),
            5 => {
                o.keep = (o.keep + 1) % 4;
                format!("{} OF EACH STAY ON THE SHELVES", o.keep)
            }
            6 => {
                o.stock = (o.stock + 2) % 10;
                match o.stock {
                    0 => "RESTOCKING OFF".into(),
                    n => format!("SHELVES FILLED TO {n} OF EACH FROM THE CRAFTER"),
                }
            }
            _ if o.auto || self.bots.sent => {
                (o.auto, self.bots.sent) = (false, false);
                "CALLED BACK   /   AUTO DEPLOY OFF".into()
            }
            _ => {
                self.bots.sent = true;
                "SENT OUT".into()
            }
        };
        // Whatever stood in the way may have been one of these.
        self.bots.cut_off.clear();
        self.bots.short = [false; 2];
        self.notify(format!("REPAIR BOTS   /   {text}"));
    }
    /// One bot in every bay of a new ship.
    fn fit_bots(&mut self) {
        let homes: Vec<usize> = (0..self.ship.pods.len())
            .filter(|i| self.ship.pods[*i].system == System::RepairStation)
            .collect();
        if self.bots.all.len() == homes.len() * CREW {
            return;
        }
        let mut all = Vec::new();
        for home in homes {
            for bay in 0..CREW {
                let Some((pos, out)) = self.bot_bay(home, bay) else { return };
                all.push(Bot {
                    home,
                    bay,
                    pos,
                    velocity: Vec3::ZERO,
                    turn: crate::camera::level(out),
                    task: Task::Docked,
                    load: None,
                    chips: Vec::new(),
                    arc: None,
                    aim: None,
                    path: Vec::new(),
                    goal: None,
                    stuck: 0.,
                    wait: 0.,
                    vain: 0.,
                    worked: false,
                    cleared: false,
                    doors: Vec::new(),
                });
            }
        }
        self.bots.all = all;
        let built = |b: &u32| {
            let i = *b as usize * CELLS;
            self.blueprint[i..i + CELLS].iter().any(|c| *c != 0)
        };
        self.bots.bricks = (0..crate::BRICKS as u32).filter(built).collect();
    }
    /// Compare part of the ship with how it was built.
    fn check_ship(&mut self) {
        let mut b = std::mem::take(&mut self.bots);
        let n = b.bricks.len().div_ceil((SWEEP / DT) as usize);
        for k in b.seen..(b.seen + n).min(b.bricks.len()) {
            let i = b.bricks[k] as usize * CELLS;
            if self.hull.cells[i..i + CELLS] == self.blueprint[i..i + CELLS] {
                continue;
            }
            let lo = crate::brick_origin(b.bricks[k] as usize);
            // A room that is gone altogether is more than they can do.
            if self.cabin.as_ref().is_some_and(|c| c.lost(lo)) {
                continue;
            }
            let all = (0..CELLS as i32).map(|c| lo + IVec3::new(c % 8, c / 8 % 8, c / 64));
            let bad: Vec<IVec3> = all.filter(|c| self.broken(*c)).collect();
            let copper = |c: &&IVec3| matches!(self.blueprint[index(**c)], 9 | 13);
            let wire = bad.iter().find(copper);
            if let Some(at) = wire.or(bad.get(bad.len() / 2)) {
                let wires = bad.iter().filter(copper).count();
                b.fresh.push(Spot { at: *at, copper: wires > 0, plate: wires < bad.len() });
            }
        }
        b.seen += n;
        if b.seen >= b.bricks.len() {
            b.seen = 0;
            b.spots = std::mem::take(&mut b.fresh);
        }
        self.bots = b;
    }
    pub(crate) fn step_bots(&mut self) {
        if self.design.is_none() || self.derelict {
            return;
        }
        self.fit_bots();
        if self.bots.all.is_empty() {
            return;
        }
        self.check_ship();
        for c in &mut self.bots.cut_off {
            c.1 -= DT;
        }
        self.bots.cut_off.retain(|c| c.1 > 0.);
        // Looking for the next job is slow, so it is one bot at a time.
        if self.bots.think <= 0. {
            self.bots.think = 0.08;
            self.bots.turn = (self.bots.turn + 1) % self.bots.all.len();
        } else {
            self.bots.think -= DT;
        }
        let whose = (self.bots.think == 0.08).then_some(self.bots.turn);
        for k in 0..self.bots.all.len() {
            let mut b = self.bots.all[k].clone();
            self.step_bot(k, &mut b, whose == Some(k));
            self.bots.all[k] = b;
        }
        // Nobody has to hear of every trip to the crafter.
        let mends = |b: &Bot| matches!(b.task, Task::Seal(_) | Task::Weld(_) | Task::Fetch(_));
        let out = match self.bots.out {
            true => self.bots.all.iter().any(|b| b.task != Task::Docked),
            false => self.bots.all.iter().any(mends),
        };
        if out != self.bots.out {
            self.bots.out = out;
            let left = self.bots.damage().0;
            self.announce(match (out, left) {
                (true, _) => "REPAIR BOTS OUT".into(),
                (_, 0) => "REPAIR BOTS DONE".into(),
                _ => format!("REPAIR BOTS BACK   /   DAMAGE LEFT IN {left} PLACES"),
            });
        }
    }
    fn step_bot(&mut self, k: usize, b: &mut Bot, free: bool) {
        b.arc = None;
        if !b.chips.is_empty() {
            let (back, worked) = self.land_chips(&mut b.chips);
            b.worked |= worked;
            let plain = back.iter().filter(|c| !c.copper()).count() as u32;
            if let Some(l) = b.load.as_mut().filter(|l| l.spec().plate) {
                l.left += plain;
            }
        }
        self.shut_behind(b);
        if !self.bots_live(b.home) {
            // Without word from the station they stay where they are.
            b.velocity = Vec3::ZERO;
            return;
        }
        // Empty ones go into the bin of the station, as it were.
        if b.load.is_some_and(|l| l.left == 0) && b.chips.is_empty() {
            b.load = None;
        }
        match b.task {
            Task::Docked | Task::Wait => {
                if b.task == Task::Wait {
                    self.hover(k, b);
                }
                if free {
                    b.task = self.next_task(k, b);
                }
            }
            Task::Home => {
                let Some((bay, out)) = self.bot_bay(b.home, b.bay) else { return };
                let front = bay + out * 16.;
                let off = (b.pos - bay).reject_from(out).length();
                if off < 3. && b.pos.distance(bay) < 24. {
                    // Straight in, tail first.
                    let left = bay - b.pos;
                    b.pos += left.clamp_length_max(18. * DT);
                    b.turn = b.turn.slerp(crate::camera::level(out), 0.12).normalize();
                    if left.length() < 0.05 {
                        (b.pos, b.velocity) = (bay, Vec3::ZERO);
                        b.turn = crate::camera::level(out);
                        b.task = Task::Docked;
                        b.stop();
                    }
                } else {
                    match self.fly_bot(k, b, front, 0.) {
                        Trip::Going => {}
                        // Close enough for the rest, in a straight line.
                        Trip::There => b.pos += (front - b.pos).clamp_length_max(18. * DT),
                        // Shut in somewhere. It looks for a way again now and then.
                        Trip::NoWay => {
                            self.hover(k, b);
                            (b.goal, b.stuck) = (Some(front), 0.);
                            b.wait += DT;
                            if b.wait > 2. {
                                b.stop();
                                b.wait = 0.;
                            }
                        }
                    }
                }
                if free {
                    match self.next_task(k, b) {
                        Task::Home | Task::Docked | Task::Wait => {}
                        t => {
                            b.stop();
                            b.task = t;
                        }
                    }
                }
            }
            Task::Fetch(id) => {
                let Some(i) = self.items.iter().position(|i| i.id == id && i.slot.is_some()) else {
                    return self.done(b);
                };
                match self.fly_bot(k, b, self.items[i].pos, 24.) {
                    Trip::Going => {}
                    Trip::NoWay => self.give_up(b, self.items[i].pos),
                    Trip::There => {
                        let item = self.remove_item(i);
                        let left = item.fill.unwrap_or(full(item.spec()));
                        b.load = Some(Pack { kind: item.kind, left });
                        self.done(b);
                    }
                }
            }
            Task::Take(pile, i) => {
                if self.piles[pile].cubes[i].is_none() {
                    return self.done(b);
                }
                let (lo, hi) = self.piles[pile].place(i);
                let at = (lo + hi + 1).as_vec3() * 0.5;
                match self.fly_bot(k, b, at, 24.) {
                    Trip::Going => {}
                    Trip::NoWay => self.give_up(b, at),
                    Trip::There => {
                        if let Some(item) = self.take_stored(pile, i) {
                            let left = item.fill.unwrap_or(full(item.spec()));
                            b.load = Some(Pack { kind: item.kind, left });
                            self.survey();
                        }
                        self.done(b);
                    }
                }
            }
            Task::Stow(s) => {
                let at = self.slots[s].pos;
                if b.load.is_none() || !self.empty_slot(s) {
                    return self.done(b);
                }
                match self.fly_bot(k, b, at, 24.) {
                    Trip::Going => {}
                    Trip::NoWay => self.give_up(b, at),
                    Trip::There => {
                        if let Some(l) = b.load.take() {
                            let mut item = Item::new(l.kind, at);
                            item.fill = Some(l.left).filter(|n| *n < full(l.spec()));
                            item.secure(s, &self.slots[s]);
                            self.items.push(item);
                        }
                        self.done(b);
                    }
                }
            }
            Task::Seal(at) => self.seal_leak(k, b, at),
            Task::Weld(at) => self.weld_spot(k, b, at),
        }
    }
    /// On to the next thing.
    fn done(&mut self, b: &mut Bot) {
        b.stop();
        b.vain = 0.;
        b.wait = 0.;
        b.task = Task::Wait;
    }
    fn give_up(&mut self, b: &mut Bot, at: Vec3) {
        self.bots.cut_off.push((at, RETRY));
        self.done(b);
    }
    fn seal_leak(&mut self, k: usize, b: &mut Bot, at: Vec3) {
        // They are measured again now and then, and move a little as they shrink.
        let hole = self.cabin.as_ref().and_then(|c| {
            let near = c.holes.iter().filter(|h| h.radius > 0. && h.at.distance(at) < SAME + h.radius);
            near.min_by(|a, b| a.at.distance(at).total_cmp(&b.at.distance(at))).copied()
        });
        let Some(h) = hole.filter(|_| self.bots.orders.foam && b.has(true)) else {
            return self.done(b);
        };
        match self.fly_bot(k, b, h.at, REACH) {
            Trip::Going => return,
            Trip::NoWay => return self.give_up(b, at),
            Trip::There => {}
        }
        self.face(b, h.at);
        b.wait -= DT;
        if b.wait > 0. {
            return;
        }
        b.wait = SQUIRT;
        let nozzle = b.pos + (h.at - b.pos).normalize_or_zero() * 5.;
        if self.puff(nozzle, h.at, (h.radius as i32 + 10).min(28)) {
            if let Some(l) = &mut b.load {
                l.left -= 1;
            }
            b.vain = 0.;
        } else {
            // It may be shut already, which shows once it has been measured again.
            b.vain += SQUIRT;
            if b.vain > 6. {
                self.give_up(b, at);
            }
        }
    }
    fn weld_spot(&mut self, k: usize, b: &mut Bot, at: IVec3) {
        let to = at.as_vec3() + 0.5;
        if !self.bots.orders.weld && b.chips.is_empty() {
            self.check_work(b);
            return self.done(b);
        }
        match self.fly_bot(k, b, to, REACH) {
            Trip::Going => return,
            Trip::NoWay => {
                self.check_work(b);
                return self.give_up(b, to);
            }
            Trip::There => {}
        }
        self.face(b, to);
        b.arc = b.chips.last().map(|c| c.to.as_vec3() + 0.5);
        b.wait -= DT;
        if b.wait > 0. {
            return;
        }
        b.wait = PASS;
        let mut found = {
            let others = self.bots.all.iter().enumerate().filter(|o| o.0 != k);
            let busy = others.flat_map(|(_, o)| &o.chips).chain(&b.chips);
            let busy: Vec<IVec3> = busy.map(|c| c.to).collect();
            self.damage_near(at, WORK, |c| busy.contains(&c))
        };
        let stock = b.load.filter(|l| l.spec().plate).map_or(0, |l| l.left as usize);
        let slung = b.slung();
        let plate = (CELLS_EACH.0.min(stock), found.plate.is_empty());
        for (ready, n) in [(&mut found.plate, plate.0), (&mut found.copper, CELLS_EACH.1)] {
            ready.sort_unstable_by_key(|r| (r.0, r.1.to_array()));
            for &(_, c) in ready.iter().take(n) {
                let material = self.blueprint[index(c)];
                // Copper comes out of the tool in front.
                let mut from = b.pos + b.turn * Vec3::new(0., -2., -6.);
                if !matches!(material, 9 | 13) {
                    if let Some(l) = &mut b.load {
                        let (mid, turn) = slung;
                        from = mid + turn * pack::edge(l.left);
                        l.left -= 1;
                    }
                }
                b.chips.push(Chip::new(c, from, material));
            }
        }
        if !b.chips.is_empty() {
            return;
        }
        if !plate.1 {
            // There is more to do, but nothing left to do it with.
            self.check_work(b);
            return self.done(b);
        }
        self.keep_seals(&mut found.foam);
        if !found.foam.is_empty() {
            found.foam.sort_unstable_by_key(|f| (f.0, f.1.to_array()));
            for &(_, c) in found.foam.iter().take(20) {
                self.hull.set(c, 0);
                b.arc = Some(c.as_vec3() + 0.5);
            }
            (b.worked, b.cleared) = (true, true);
            self.patched();
            return;
        }
        self.check_work(b);
        if found.todo > 0 {
            // Somebody is in the way, or there is no edge to start from.
            return self.give_up(b, to);
        }
        let far = |s: &Spot| s.at.as_vec3().distance(to) > WORK as f32 - 2.;
        self.bots.spots.retain(far);
        self.bots.fresh.retain(far);
        self.done(b);
    }
    /// Wiring, mass and loose parts, once a bot is done somewhere.
    fn check_work(&mut self, b: &mut Bot) {
        let (worked, cleared) = (std::mem::take(&mut b.worked), std::mem::take(&mut b.cleared));
        match cleared {
            true => self.fracture(),
            false if worked => self.survey(),
            false => {}
        }
    }
    fn empty_slot(&self, s: usize) -> bool {
        let whole = !matches!(self.hull.get(self.slots[s].root), 0 | 14);
        whole && self.items.iter().all(|i| i.slot != Some(s))
    }
    /// What bot `k` should do now.
    fn next_task(&mut self, k: usize, b: &mut Bot) -> Task {
        let o = self.bots.orders;
        let idle = if b.task == Task::Docked { Task::Docked } else { Task::Home };
        let others: Vec<Task> = (self.bots.all.iter().enumerate())
            .filter(|(n, _)| *n != k)
            .map(|(_, b)| b.task)
            .collect();
        let taken: Vec<Vec3> = (self.bots.all.iter().enumerate())
            .filter(|(n, b)| *n != k && !matches!(b.task, Task::Stow(_) | Task::Home | Task::Docked))
            .filter_map(|(_, b)| b.aim)
            .collect();
        b.aim = None;
        let mut wait = false;
        if o.auto || self.bots.sent {
            // Air first.
            let mut holes: Vec<(Vec3, f32)> = Vec::new();
            if let Some(c) = self.cabin.as_ref().filter(|_| o.foam) {
                let all = c.holes.iter().filter(|h| h.radius > 0.);
                holes = all.map(|h| (h.at, h.radius)).collect();
            }
            holes.retain(|h| !self.bots.closed(h.0));
            holes.sort_by(|a, c| b.pos.distance(a.0).total_cmp(&b.pos.distance(c.0)));
            let sealing = |at: Vec3, r: f32| taken.iter().filter(|p| p.distance(at) < SAME + r).count();
            for &(at, r) in &holes {
                if sealing(at, r) > (r > 9.) as usize {
                    continue;
                }
                b.aim = Some(at);
                match self.supplied(k, b, true, at) {
                    Some(Task::Wait) => return Task::Seal(at),
                    Some(t) => return t,
                    None => {}
                }
            }
            if o.weld {
                let mut spots = self.bots.spots.clone();
                spots.retain(|s| !self.bots.closed(s.at.as_vec3()));
                let rank = |s: &Spot| {
                    let far = s.at.as_vec3().distance(b.pos);
                    far - if s.copper && o.wires { 1e4 } else { 0. }
                };
                spots.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
                for s in spots {
                    let at = s.at.as_vec3();
                    // Not where foam is still on its way, or somebody else is at it.
                    let foam = |t: &Task| matches!(t, Task::Seal(p) if p.distance(at) < 2. * SAME);
                    if others.iter().any(foam) || taken.iter().any(|p| p.distance(at) < SAME) {
                        wait = true;
                        continue;
                    }
                    b.aim = Some(at);
                    if b.has(false) || !s.plate {
                        match self.reachable(b, at) {
                            true => return Task::Weld(s.at),
                            false => return idle,
                        }
                    }
                    match self.supplied(k, b, false, at) {
                        Some(Task::Wait) => return Task::Weld(s.at),
                        Some(t) => return t,
                        None if s.copper => return Task::Weld(s.at),
                        None => {}
                    }
                }
            }
        }
        b.aim = None;
        if o.auto || self.bots.sent {
            if let Some(t) = self.restock(b, &others) {
                return t;
            }
        }
        if wait && b.task != Task::Docked {
            return Task::Wait;
        }
        if idle == Task::Docked {
            if others.iter().all(|t| *t == Task::Docked) {
                self.bots.sent = false;
            }
            return idle;
        }
        // Nothing left to do. What is left of a load goes back.
        if b.load.is_some() {
            if let Some(s) = self.shelf(b, &others) {
                return Task::Stow(s);
            }
        }
        Task::Home
    }
    /// Fill the shelves from a crafter that they can get to: order what is short, and
    /// carry off what is ready.
    fn restock(&mut self, b: &Bot, others: &[Task]) -> Option<Task> {
        self.bots.lack = None;
        let goal = self.bots.orders.stock;
        if goal == 0 {
            self.press.want = None;
            return None;
        }
        // What is on its way to a shelf counts.
        let moving: Vec<usize> = self.bots.all.iter().filter_map(|o| Some(o.load?.kind)).collect();
        let kinds = GOODS.map(|id| crate::modules::item(id).expect("in the catalog"));
        let have = kinds.map(|k| {
            let shelf = self.items.iter().filter(|i| i.slot.is_some() && i.kind == k).count();
            shelf + moving.iter().filter(|m| **m == k).count()
        });
        if have.iter().all(|n| *n >= goal) {
            self.press.want = None;
            return None;
        }
        let shut = |p: usize| {
            let room = self.ship.tile_pod(self.ship.pods[p].center);
            let bad = |c: &crate::breach::Cabin| room.is_none_or(|r| c.shunned(r));
            self.cabin.as_ref().is_some_and(bad) || self.bots.closed(self.ship.pods[p].center)
        };
        let Some((pod, pile)) = self.crafters().into_iter().find(|c| !shut(c.0)) else {
            let any = self.ship.pods.iter().any(|p| p.system == System::Crafter);
            self.bots.lack = any.then_some("NO CRAFTER IN REACH");
            return None;
        };
        let at = self.ship.pods[pod].center;
        let ready: Vec<(usize, usize)> = (self.piles[pile].cubes.iter().enumerate())
            .filter_map(|(i, c)| Some((i, c.as_ref()?.item.kind)))
            .collect();
        let free = |(i, _): &&(usize, usize)| !others.contains(&Task::Take(pile, *i));
        let short = |kind: usize| (0..GOODS.len()).any(|g| kinds[g] == kind && have[g] < goal);
        let mut pick = ready.iter().filter(free).find(|r| short(r.1)).copied();
        let stuck = self.free_tray(crate::press::Tray::Made, Some(pile)).is_none();
        if pick.is_none() && stuck && !others.iter().any(|t| matches!(t, Task::Take(..))) {
            // Something else is in the way of what they need.
            pick = ready.iter().find(free).copied();
        }
        if let Some((i, kind)) = pick {
            if b.load.is_some() {
                return self.shelf(b, others).map(Task::Stow);
            }
            let load = Bot { load: Some(Pack { kind, left: 1 }), ..b.clone() };
            if self.shelf(&load, others).is_none() {
                self.bots.lack = Some("NO ROOM ON THE SHELVES");
                return None;
            }
            return self.reachable(b, at).then_some(Task::Take(pile, i));
        }
        if self.press.order.is_some() || self.press.want.is_some() {
            return None;
        }
        let made = |k: usize| ready.iter().filter(|r| r.1 == k).count();
        let next = (0..GOODS.len()).filter(|g| have[*g] + made(kinds[*g]) < goal);
        for g in next {
            let r = crate::craft::RECIPES.iter().position(|r| r.item == Some(GOODS[g]))?;
            let recipe = &crate::craft::RECIPES[r];
            if !self.stocked(recipe) {
                self.bots.lack = Some(match recipe.ore == crate::asteroid::ICE {
                    true => "THE CRAFTER NEEDS ICE",
                    false => "THE CRAFTER NEEDS METAL",
                });
                continue;
            }
            let load = Bot { load: Some(Pack { kind: kinds[g], left: 1 }), ..b.clone() };
            if self.shelf(&load, others).is_none() {
                self.bots.lack = Some("NO ROOM ON THE SHELVES");
                continue;
            }
            if self.reachable(b, at) {
                self.press.want = Some((r, pile));
            }
            break;
        }
        None
    }
    /// Get what a job at `at` takes. `Wait` is that it is at hand already, and None that
    /// there is none, or no way there.
    fn supplied(&mut self, k: usize, b: &Bot, foam: bool, at: Vec3) -> Option<Task> {
        if self.bots.closed(at) || !self.reachable(b, at) {
            return None;
        }
        if b.has(foam) {
            return Some(Task::Wait);
        }
        let others: Vec<Task> = (self.bots.all.iter().enumerate())
            .filter(|o| o.0 != k)
            .map(|o| o.1.task)
            .collect();
        let mut left: Vec<(f32, u32)> = (self.items.iter())
            .filter(|i| i.slot.is_some() && fits(i, foam))
            .filter(|i| others.iter().all(|t| *t != Task::Fetch(i.id)))
            .map(|i| (i.pos.distance(b.pos) + if self.bots.closed(i.pos) { 1e6 } else { 0. }, i.id))
            .collect();
        left.sort_by(|a, b| a.0.total_cmp(&b.0));
        let enough = left.len() > self.bots.orders.keep;
        let pick = left.first().filter(|l| enough && l.0 < 1e6).map(|l| l.1);
        let was = std::mem::replace(&mut self.bots.short[foam as usize], pick.is_none());
        if pick.is_none() && !was {
            let what = if foam { "FOAM" } else { "HULL PLATE" };
            self.announce(format!("REPAIR BOTS   /   NO {what} ON THE SHELVES"));
        }
        let id = pick?;
        if b.load.is_some() {
            // One thing at a time.
            return self.shelf(b, &others).map(Task::Stow);
        }
        Some(Task::Fetch(id))
    }
    /// The nearest empty place for what a bot has.
    fn shelf(&self, b: &Bot, others: &[Task]) -> Option<usize> {
        let size: Size = b.load?.spec().size;
        (0..self.slots.len())
            .filter(|s| self.slots[*s].size >= size && self.empty_slot(*s))
            .filter(|s| !others.contains(&Task::Stow(*s)) && !self.bots.closed(self.slots[*s].pos))
            .min_by(|a, c| {
                let far = |s: usize| self.slots[s].pos.distance(b.pos);
                far(*a).total_cmp(&far(*c))
            })
    }
    /// Whether there is a way to a place. If not, it is left alone for a while.
    fn reachable(&mut self, b: &Bot, at: Vec3) -> bool {
        let from = self.start(b);
        let there = !self.bot_way(from, at).is_empty();
        if !there {
            self.bots.cut_off.push((at, RETRY));
        }
        there
    }
    /// Where a trip begins, which is in front of the bay for one that is in there.
    fn start(&self, b: &Bot) -> Vec3 {
        let bay = self.bot_bay(b.home, b.bay);
        let bay = bay.filter(|(at, _)| at.distance(b.pos) < 12.);
        bay.map_or(b.pos, |(at, out)| at + out * 16.)
    }
    fn bot_way(&self, from: Vec3, to: Vec3) -> Vec<Vec3> {
        let here = self.ship.tile_pod(from);
        let enters = |p: usize| here == Some(p) || self.cabin.as_ref().is_none_or(|c| !c.shunned(p));
        self.way(from, to, (GIRTH + 1., 3), |i| self.bot_door(i), enters)
    }
    /// Whether they may go through a door. Never from air into a room that is open to
    /// space, and into others without air only if they are told to.
    fn bot_door(&self, i: usize) -> bool {
        let Some(c) = &self.cabin else { return true };
        let sides = self.beside(i);
        let airy = |p: &usize| c.air.pressure(*p) >= LOW;
        let lets = !sides.iter().any(|p| c.shunned(*p));
        let safe = !sides.iter().any(|p| c.open(*p)) || !sides.iter().any(airy);
        lets && safe && (self.bots.orders.vacuum || sides.iter().all(airy))
    }
    /// Fly on toward a place, until there is a clear view of it from `near` cells away.
    /// With 0 for that it goes as close as it can.
    fn fly_bot(&mut self, k: usize, b: &mut Bot, to: Vec3, near: f32) -> Trip {
        let far = b.pos.distance(to);
        let clear = |s: &Sim| {
            let way = (to - b.pos).normalize_or_zero();
            s.hull.pick_within(b.pos, way, (far - 7.).max(0.)).is_none()
        };
        let docked = self.bot_bay(b.home, b.bay).is_some_and(|q| q.0.distance(b.pos) < 12.);
        if near > 0. && far < near && !docked && clear(self) {
            self.hover(k, b);
            return Trip::There;
        }
        if b.goal.is_none_or(|g| g.distance(to) > 12.) || b.stuck > 1.2 {
            let from = self.start(b);
            b.path = self.bot_way(from, to);
            if from != b.pos && !b.path.is_empty() {
                b.path.insert(0, from);
            }
            b.goal = Some(to);
            b.stuck = 0.;
            if b.path.is_empty() {
                return Trip::NoWay;
            }
        }
        while b.path.first().is_some_and(|p| p.distance(b.pos) < 3.5) {
            b.path.remove(0);
        }
        let Some(&next) = b.path.first() else {
            self.hover(k, b);
            return Trip::There;
        };
        self.open_for(b, next);
        let way = next - b.pos;
        let most = if b.load.is_some() { SPEED.1 } else { SPEED.0 };
        // Slower into a turn, so that it stays in the middle of the way.
        let pace = most * (way.length() / 16.).clamp(0.3, 1.);
        self.push_bot(k, b, way.normalize_or_zero() * pace);
        if b.velocity.length() < 6. {
            b.stuck += DT;
        } else {
            b.stuck = (b.stuck - DT).max(0.);
        }
        self.face(b, b.pos + way.with_y(way.y * 0.4));
        Trip::Going
    }
    /// Stay about here.
    fn hover(&mut self, k: usize, b: &mut Bot) {
        self.push_bot(k, b, Vec3::ZERO);
    }
    fn push_bot(&mut self, k: usize, b: &mut Bot, want: Vec3) {
        let mut want = want;
        // Out of the way of people and of each other.
        let bots = self.bots.all.iter().enumerate().filter(|o| o.0 != k && o.1.task != Task::Docked);
        let bots = bots.map(|(_, o)| (o.pos, 12.));
        // It squeezes past whoever stands in a doorway.
        let shy = b.stuck < 0.3 || b.path.is_empty();
        for (p, room) in bots.chain(self.crowd().map(|p| (p, 17.))).filter(|_| shy) {
            let off = b.pos - p;
            let far = off.length();
            if far < room {
                want += off.normalize_or(Vec3::Y) * (room - far) * 4.;
            }
        }
        b.velocity += (want - b.velocity) * (DT * 7.);
        // One that hangs on a corner may brush past it, if the way is open otherwise.
        let next = b.path.first().map_or(Vec3::ZERO, |p| *p - b.pos);
        let caught = b.stuck > 0.8
            && (self.hull.pick_within(b.pos, next.normalize_or_zero(), next.length())).is_none();
        let tight = caught || self.hull.solid_at(b.pos, GIRTH);
        for axis in Vec3::AXES {
            let by = axis * b.velocity.dot(axis) * DT;
            if tight || !self.hull.solid_at(b.pos + by, GIRTH) {
                b.pos += by;
            } else {
                b.velocity -= axis * b.velocity.dot(axis);
            }
        }
    }
    /// Turn toward something. This is only for the looks of it.
    fn face(&self, b: &mut Bot, at: Vec3) {
        let way = at - b.pos;
        if way.length() > 1. {
            let flat = way.with_y(way.y.clamp(-0.7 * way.length(), 0.7 * way.length()));
            let goal = crate::camera::level(flat.normalize());
            b.turn = b.turn.slerp(goal, 0.09).normalize();
        }
    }
    fn open_for(&mut self, b: &mut Bot, next: Vec3) {
        for i in 0..self.hatches.len() {
            let h = &self.hatches[i];
            if !h.closing || h.outer || h.dead || h.sealed() {
                continue;
            }
            let c = h.center.as_vec3() + 0.5;
            let ahead = (c - b.pos).dot(next - b.pos) > 0.;
            // A leaf that is being mended has to stay shut, or it is out of reach.
            if matches!(b.task, Task::Weld(at) if self.in_leaf(i, at)) {
                continue;
            }
            let held = |o: &Bot| matches!(o.task, Task::Weld(at) if self.in_leaf(i, at) && !o.chips.is_empty());
            if self.bots.all.iter().any(held) {
                continue;
            }
            if c.distance(b.pos) < 45. && ahead && c.distance(next) < 45. && self.bot_door(i) {
                self.hatches[i].closing = false;
                b.doors.push(i);
            }
        }
    }
    /// Whether a cell belongs to the leaf of a door.
    fn in_leaf(&self, i: usize, at: IVec3) -> bool {
        let h = &self.hatches[i];
        let d = (at - h.center).abs();
        d[h.axis] <= 2 && d.max_element() <= 22
    }
    /// Shut the doors that it came through, which keeps in what air there is.
    fn shut_behind(&mut self, b: &mut Bot) {
        if b.doors.is_empty() {
            return;
        }
        let mut doors = std::mem::take(&mut b.doors);
        doors.retain(|&i| {
            let c = self.hatches[i].center.as_vec3() + 0.5;
            let bots = self.bots.places().into_iter();
            let near = bots.chain(self.crowd()).any(|p| p.distance(c) < 32.);
            let on = b.path.iter().take(3).any(|p| p.distance(c) < 32.);
            if near || on {
                return true;
            }
            self.hatches[i].closing |= !self.hatches[i].dead;
            false
        });
        b.doors = doors;
    }
}
fn fits(i: &Item, foam: bool) -> bool {
    let s = i.spec();
    if foam { s.foam } else { s.plate }
}
/// One of them, for the atlas of small models.
pub fn model() -> Vec<u8> {
    let mut out = Vec::new();
    for z in 0..SIZE.z {
        for y in 0..SIZE.y {
            for x in 0..SIZE.x {
                let side = (x - 4).abs();
                out.push(match (side, y, z) {
                    // A round eye in a dark face.
                    (0..=1, 3..=4, 1) => 11,
                    (0..=2, 2..=5, 1) => 4,
                    // Two short arms below it, with copper tips.
                    (2, 1, 0) => 9,
                    (2, 1, 1..=3) => 4,
                    // The body, rounded off, with a stripe across its back.
                    (2, 2 | 5, 2 | 7) => 0,
                    (0..=2, 5, 4..=5) => 5,
                    (0..=2, 2..=5, 2..=7) => 1,
                    // A lamp on top.
                    (0, 6, 6) => 5,
                    // Four fans, and the struts that hold them.
                    (3..=4, 3..=4, 2 | 4 | 6 | 8) => 3,
                    (4, 3..=4, 3 | 7) => 3,
                    (3, 3..=4, 3 | 7) => 11,
                    // The clamp for its load.
                    (0..=1, 1, 5) => 3,
                    (1, 0, 5) => 5,
                    _ => 0,
                });
            }
        }
    }
    out.resize(out.len().next_multiple_of(4), 0);
    out
}
