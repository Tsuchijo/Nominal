//! Repair bots. A station on the wall of a room keeps three of them, which come out by
//! themselves when the ship is damaged. They seal leaks with foam and weld what is
//! missing back in, with the same globs and cells as the sprayer and the repair tool.
//! What they use comes off the shelves: a bot takes one canister or one hull plate at
//! a time, and puts back what is left. They get everywhere that there is a way to
//! through the ship. To a room without air, and to damage on the hull, they go around the
//! outside, through the flaps behind their bays (flap.rs) or one at a time through an
//! airlock. So no door has to open between vacuum and people. While there is nothing to
//! mend they fill the shelves from the crafter. One of them reloads the guns meanwhile, and
//! more do when there is nothing else. They never open a door between air and space, and keep
//! out of airlocks that are in use. With nothing else to do they bring supplies from the
//! storage rooms, hangars and crates to the slots that are labelled for them. They hear
//! from their station by radio, and stay where they are without its router. They get into hangars from
//! outside, or without a flap one at a time through the lock in front of it. They can be
//! destroyed, and the station builds new ones: see bots/loss.rs.
use crate::{
    airlock::Phase,
    asteroid::{ICE, METAL},
    index,
    items::Item,
    life::Air,
    modules::{System, Size},
    pack::{self, Pack},
    press::Tray,
    salvage::Worth,
    ship::Device,
    sim::{Sim, DT},
    weld::Chip,
    CELLS,
};
use glam::{IVec3, Quat, Vec3};
mod loss;
pub use loss::{COST, REBUILD};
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
/// How far into a wall they work from outside. What is left of a hole there is on the
/// cabin side, behind the foam that they have put in.
const WALL: f32 = 20.;
/// Seconds between passes, and cells of hull and of copper in each. Together they are
/// a little faster than a person with the repair tool.
const PASS: f32 = 0.1;
const CELLS_EACH: (usize, usize) = (3, 2);
/// Missing cells in one place that are worth another bot with a plate.
const CELLS_A_BOT: u32 = 400;
/// Seconds between globs of foam.
const SQUIRT: f32 = 0.16;
/// Seconds to look over the whole ship once.
const SWEEP: f32 = 1.;
/// Seconds until they try a place again that they did not get to.
const RETRY: f32 = 25.;
/// Seconds that one waits for a lock before it gives up.
const PATIENCE: f32 = 40.;
/// How close two spots are that count as one, in cells.
const SAME: f32 = 15.;
/// Rows of the panel with something to touch, from the top one down.
pub const ROWS: [usize; 10] = [2, 4, 6, 8, 10, 12, 14, 16, 18, 20];
/// Seconds that it takes to put a case into a gun.
const LOADING: f32 = 2.;
/// Seconds that something floats about before they put it away.
const LEFT: f32 = 60.;
/// What they have the crafter make for the shelves, in this order. The depot says how
/// many of each.
const GOODS: [&str; 8] = ["FOAM", "PLATES", "DOOR_SEAL", "OXYGEN_PACK", "SHELLS", "SLUGS", "TORPEDO", "HEAVY_SHELL"];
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
    /// They see to it that there is as much of everything as the depot says, if there
    /// is a crafter.
    pub stock: bool,
    /// They fill labelled slots, and put away what floats about.
    pub tidy: bool,
    /// They bring ammunition to the guns.
    pub arm: bool,
}
impl Default for Orders {
    fn default() -> Self {
        Self { auto: true, foam: true, weld: true, wires: true, vacuum: true, keep: 0, stock: false, tidy: true, arm: true }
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
    /// One of a kind out of a crate.
    Unpack(crate::parcel::Spot, usize),
    /// One of a kind that was bought, through the airbridge.
    Cross(usize),
    /// Metal or ice into the crafter with this pod.
    Feed(usize),
    /// Back onto a shelf.
    Stow(usize),
    /// Into the gun with this pod.
    Load(usize),
    /// Scrap for new bots into the station with this pod.
    Scrap(usize),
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
    /// What is in it, if that is a cube.
    pub cube: Option<Worth>,
    /// Seconds spent waiting for a lock.
    lag: f32,
    pub chips: Vec<Chip>,
    /// Where its arc is burning.
    pub arc: Option<Vec3>,
    /// The damage that it is on its way to, or fetching something for.
    aim: Option<Vec3>,
    /// 1 is whole. Whether it was destroyed, and how much of the next one is made.
    pub health: f32,
    pub lost: bool,
    pub built: f32,
    /// It is after scrap for the station.
    scrap: bool,
    /// The gun that it loads, or fetches a case for.
    gun: Option<usize>,
    /// That is a leak it sees to, or fetches foam for.
    leak: bool,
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
    /// A way around the outside of the ship, if that is how it gets there.
    walk: Option<Walk>,
    /// Seconds until it looks for a way again.
    pause: f32,
    /// Which way is away from the hull, while it holds on to the outside of it, and how
    /// far it has turned that way.
    up: Vec3,
    cling: f32,
    /// How far the load is turned on its edge, to fit through the flap.
    edge: f32,
    /// In the airbridge: the place on this side of it that it comes back to, and whether it
    /// is on its way there.
    pub(crate) across: Option<(Vec3, bool)>,
}
/// A trip through an airlock to a room that is open to space, or back in from there.
#[derive(Clone, Copy)]
struct Walk {
    to: Vec3,
    /// None if it goes through the flap behind its own bay.
    lock: Option<BayLock>,
    out: bool,
}
/// Something that is missing.
#[derive(Clone, Copy, Debug)]
struct Spot {
    at: IVec3,
    copper: bool,
    plate: bool,
    /// Missing cells there.
    cells: u32,
}
/// All the bots of a ship.
#[derive(Default)]
pub struct Bots {
    /// The ways out behind their bays.
    pub(crate) chutes: Vec<crate::flap::Chute>,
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
    /// Whether somebody looked for a way outside in vain, in this tick.
    lost: bool,
    /// Tonnes of scrap to make new ones of.
    pub scrap: f32,
    /// A router is down.
    pub deaf: bool,
}
impl Bots {
    /// Where those are that are out.
    pub(crate) fn places(&self) -> Vec<Vec3> {
        let out = self.all.iter().filter(|b| b.task != Task::Docked);
        out.map(|b| b.pos).collect()
    }
    pub(crate) fn digest(&self) -> Vec<[f32; 6]> {
        let o = self.orders;
        let set = [o.auto, o.foam, o.weld, o.wires, o.vacuum, self.sent, o.arm];
        let bits = set.iter().fold(0, |n, b| n * 2 + *b as u32);
        let head = [bits as f32, (o.keep + 8 * o.stock as usize + 16 * o.tidy as usize) as f32, self.spots.len() as f32, self.cut_off.len() as f32, 0., 0.];
        let one = |b: &Bot| {
            let left = b.load.map_or(-1., |l| l.left as f32);
            let [x, y, z] = b.pos.to_array();
            [x, y, z, left, b.chips.len() as f32, b.path.len() as f32]
        };
        match self.all.is_empty() {
            true => Vec::new(),
            false => {
                let state = |b: &Bot| [b.health, b.built, self.scrap, b.lost as u32 as f32, 0., 0.];
                std::iter::once(head).chain(self.all.iter().flat_map(|b| [one(b), state(b)])).collect()
            }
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
    /// One in its bay, at `pos`.
    fn new(home: usize, bay: usize, pos: Vec3, out: Vec3) -> Self {
        Self {
            home,
            bay,
            pos,
            velocity: Vec3::ZERO,
            turn: crate::camera::level(out),
            task: Task::Docked,
            load: None,
            cube: None,
            lag: 0.,
            chips: Vec::new(),
            arc: None,
            aim: None,
            gun: None,
            leak: false,
            path: Vec::new(),
            goal: None,
            stuck: 0.,
            wait: 0.,
            vain: 0.,
            worked: false,
            cleared: false,
            doors: Vec::new(),
            walk: None,
            pause: 0.,
            up: Vec3::Y,
            cling: 0.,
            edge: 0.,
            across: None,
            health: 1.,
            lost: false,
            built: 0.,
            scrap: false,
        }
    }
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
            Task::Fetch(_) | Task::Take(..) | Task::Unpack(..) | Task::Cross(_) => "FETCHING",
            Task::Feed(_) | Task::Scrap(_) => "HAULING",
            Task::Stow(_) => "STOWING",
            Task::Load(_) => "LOADING GUNS",
            Task::Seal(_) => "SEALING",
            Task::Weld(_) => "WELDING",
            Task::Wait => "WAITING",
        }
    }
    /// Middle of a plate that it carries below.
    pub fn slung(&self) -> (Vec3, Quat) {
        // Cubes are larger than what it hauls otherwise.
        let low = if self.cube.is_some() { -11. } else { -7.5 };
        // On the hull there is no room below, so it drags its load behind it.
        let long = if self.has(false) { pack::PLATE.z as f32 * 0.5 } else { 5. };
        let at = Vec3::new(0., low, 1.).lerp(Vec3::new(0., -0.5, 5. + long), self.cling);
        // A plate gets shorter in front, at the tool.
        let back = match self.has(false) {
            true => Quat::from_rotation_y(std::f32::consts::PI),
            false => Quat::IDENTITY,
        };
        let back = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2 * self.edge) * back;
        (self.pos + self.turn * at, self.turn * back)
    }
    /// Whether it is about to go out through its flap.
    pub(crate) fn leaving(&self) -> bool {
        self.walk.is_some_and(|w| w.out && w.lock.is_none())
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
/// A lock with a door to a hangar or straight outside, and which hatch that is.
#[derive(Clone, Copy)]
struct BayLock {
    pod: usize,
    outer: usize,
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
    pub fn bots_live(&self, home: usize) -> bool {
        let p = &self.ship.pods[home];
        !p.deaf && p.terminal && !p.wrecked && self.ship.live_at(Device::Bots, p.spec.id)
    }
    /// What is on the shelves for them: canisters or plates.
    pub fn bot_stock(&self, foam: bool) -> usize {
        self.stores().filter(|i| fits(i, foam)).count()
    }
    pub fn on_shelves(&self, id: &str) -> usize {
        let kind = crate::modules::item(id);
        self.stores().filter(|i| Some(i.kind) == kind).count()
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
            6 => format!("CRAFTING ORDERS OF THE DEPOT {}", flip(&mut o.stock)),
            7 => format!("STOCK SHELVES {}", flip(&mut o.tidy)),
            8 => format!("RELOAD GUNS {}", flip(&mut o.arm)),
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
                all.push(Bot::new(home, bay, pos, out));
            }
        }
        let bays: Vec<(usize, usize)> = all.iter().map(|b| (b.home, b.bay)).collect();
        self.bots.all = all;
        self.bots.scrap = loss::FIRST;
        self.bots.chutes.clear();
        for (home, bay) in bays {
            self.fit_chute(home, bay);
        }
        let built = |b: &u32| {
            let i = *b as usize * CELLS;
            self.blueprint[i..i + CELLS].iter().any(|c| *c != 0)
        };
        // Reading all of the blueprint takes long, and most of it is empty space. Nothing
        // is built in a tile that has no hull at all.
        let tile = |b: usize| {
            let t = crate::brick_origin(b) / crate::parts::TILE;
            (t.x + 8 * (t.y + 8 * t.z)) as usize
        };
        let mut used = [false; 512];
        for b in (0..crate::BRICKS).filter(|b| self.hull.counts[*b] > 0) {
            used[tile(b)] = true;
        }
        let near = (0..crate::BRICKS as u32).filter(|b| used[tile(*b as usize)]);
        self.bots.bricks = near.filter(built).collect();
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
                b.fresh.push(Spot { at: *at, copper: wires > 0, plate: wires < bad.len(), cells: bad.len() as u32 });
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
        self.step_wrecked();
        let held = [self.carry, self.mate.as_ref().and_then(|m| m.carry)];
        for (n, i) in self.items.iter_mut().enumerate() {
            i.lying = if i.slot.is_some() || held.contains(&Some(n)) { 0. } else { i.lying + DT };
        }
        let deaf = self.bots.all.iter().any(|b| self.ship.pods[b.home].deaf);
        if deaf != std::mem::replace(&mut self.bots.deaf, deaf) {
            self.announce(match deaf {
                true => "REPAIR BOTS OFFLINE   /   THEIR ROUTER IS DAMAGED",
                false => "REPAIR BOTS BACK ONLINE",
            });
        }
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
        self.bots.lost = false;
        for k in 0..self.bots.all.len() {
            let mut b = self.bots.all[k].clone();
            self.step_bot(k, &mut b, whose == Some(k));
            self.bots.all[k] = b;
        }
        self.step_flaps();
        // Nobody has to hear of every trip to the crafter.
        let mends = |b: &Bot| matches!(b.task, Task::Seal(_) | Task::Weld(_) | Task::Fetch(_)) && b.aim.is_some();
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
        if b.lost {
            return self.shut_behind(b);
        }
        self.wear_bot(b);
        if !b.chips.is_empty() {
            let (back, worked) = self.land_chips(&mut b.chips);
            b.worked |= worked;
            let plain = back.iter().filter(|c| !c.copper()).count() as u32;
            if let Some(l) = b.load.as_mut().filter(|l| l.spec().plate) {
                l.left += plain;
            }
        }
        self.shut_behind(b);
        // Back in, so the next one may go.
        if let Some(w) = b.walk {
            let idle = !w.out || matches!(b.task, Task::Docked | Task::Wait);
            let through = match w.lock {
                Some(l) => self.room_of(b.pos) == Some(l.pod),
                None => b.task != Task::Docked && self.in_chute(b),
            };
            if idle && !through && (b.task == Task::Docked || !self.outdoors(b.pos)) {
                b.walk = None;
            }
        }
        self.hold_on(b);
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
                    // Not outside, where only one of them can be at a time.
                    if b.task == Task::Wait && self.outdoors(b.pos) && !self.in_bay(b.pos) {
                        b.task = Task::Home;
                    }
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
                        Trip::There if b.pos.distance(front) < 20. => b.pos += (front - b.pos).clamp_length_max(18. * DT),
                        // Shut in somewhere. It looks for a way again now and then.
                        _ => {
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
                let Some(i) = self.items.iter().position(|i| i.id == id && at_rest(i)) else {
                    return self.done(b);
                };
                match self.fly_bot(k, b, self.items[i].pos, 24.) {
                    Trip::Going => {}
                    Trip::NoWay => self.give_up(b, self.items[i].pos),
                    Trip::There => {
                        let item = self.remove_item(i);
                        let left = item.fill.unwrap_or(full(item.spec()));
                        b.load = Some(Pack { kind: item.kind, left });
                        b.cube = item.worth;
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
                            b.cube = item.worth;
                            self.survey();
                        }
                        self.done(b);
                    }
                }
            }
            Task::Unpack(spot, kind) => {
                let Some(at) = self.crate_place(spot).filter(|_| self.crate_at(spot).is_some_and(|c| c.pack.iter().any(|i| i.kind == kind))) else {
                    return self.done(b);
                };
                match self.fly_bot(k, b, at, 24.) {
                    Trip::Going => {}
                    Trip::NoWay => self.give_up(b, at),
                    Trip::There => {
                        if let Some(item) = self.unpack_one(spot, kind) {
                            let left = item.fill.unwrap_or(full(item.spec()));
                            b.load = Some(Pack { kind: item.kind, left });
                            b.cube = item.worth;
                        }
                        self.done(b);
                    }
                }
            }
            Task::Cross(kind) => self.fetch_across(k, b, kind),
            Task::Feed(pod) => {
                let at = self.ship.pods[pod].center;
                let Some(ore) = b.cube.as_ref().and_then(|w| self.press_takes(w)) else {
                    return self.done(b);
                };
                match self.fly_bot(k, b, at, 24.) {
                    Trip::Going => {}
                    Trip::NoWay => self.give_up(b, at),
                    Trip::There => {
                        b.load = None;
                        self.press.stock[ore] += b.cube.take().map_or(0., |w| w.metals[ore]);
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
                            item.worth = b.cube.take();
                            item.secure(s, &self.slots[s]);
                            self.items.push(item);
                        }
                        self.done(b);
                    }
                }
            }
            Task::Load(g) => self.feed_gun(k, b, g),
            Task::Scrap(home) => self.drop_scrap(k, b, home),
            Task::Seal(at) => self.seal_leak(k, b, at),
            Task::Weld(at) => self.weld_spot(k, b, at),
        }
    }
    /// Whether they bring over what is bought.
    pub(crate) fn bots_deliver(&self) -> bool {
        let o = self.bots.orders;
        o.auto && o.tidy && self.bots.all.iter().any(|b| !b.lost && self.bots_live(b.home))
    }
    /// Through the airbridge for something that was bought, and back again.
    fn fetch_across(&mut self, k: usize, b: &mut Bot, kind: usize) {
        let way = self.crossing();
        let Some((gate, back)) = b.across else {
            let Some((hatch, gate, _)) = way.filter(|_| b.load.is_none()) else { return self.done(b) };
            return match self.fly_bot(k, b, gate, 0.) {
                Trip::Going => {}
                Trip::There if b.pos.distance(gate) < 24. => {
                    self.hatches[hatch].closing = false;
                    if self.hatches[hatch].travel == 0 {
                        b.stop();
                        b.across = Some((gate, false));
                    }
                }
                _ => self.give_up(b, gate),
            };
        };
        // In a straight line. It turns back once it has something, or the bridge comes in.
        let out = way.filter(|_| !back);
        b.across = Some((gate, out.is_none()));
        if let Some((hatch, ..)) = way {
            self.hatches[hatch].closing = false;
        }
        let to = out.map_or(gate, |w| w.2);
        let left = to - b.pos;
        let pace = if b.load.is_some() { SPEED.1 } else { SPEED.0 };
        b.velocity = left.normalize_or_zero() * pace;
        b.pos += left.clamp_length_max(pace * DT);
        self.face(b, to);
        if left.length() > 1. {
            return;
        }
        if out.is_none() {
            b.across = None;
            return self.done(b);
        }
        // Somebody else may have been quicker.
        if let Some(item) = self.pass_on(kind) {
            b.load = Some(Pack { kind: item.kind, left: item.fill.unwrap_or(full(item.spec())) });
            b.cube = item.worth;
        }
        b.across = Some((gate, true));
    }
    /// Something that was bought and is short aboard, if there is a place for it.
    fn delivery(&mut self, b: &Bot, others: &[Task]) -> Option<Task> {
        if !self.bots.orders.tidy || b.load.is_some() {
            return None;
        }
        let (_, gate, _) = self.crossing()?;
        // What a bot has already counts as aboard.
        let coming = |kind: usize| self.bots.all.iter().filter(|o| o.task == Task::Cross(kind) && o.load.is_none()).count();
        let kind = self.waiting().into_iter().find(|&kind| {
            let load = Bot { load: Some(Pack { kind, left: 1 }), ..b.clone() };
            self.in_stock(kind) + coming(kind) < self.depot.keep[kind] && self.shelf(&load, others).is_some()
        })?;
        self.reachable(b, gate, false).then_some(Task::Cross(kind))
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
    /// How many of the others see to a leak.
    fn sealing(&self, k: usize, at: Vec3, r: f32) -> usize {
        let others = self.bots.all.iter().enumerate().filter(|o| o.0 != k).map(|o| o.1);
        let others = others.filter(|o| o.leak && !matches!(o.task, Task::Home | Task::Docked) && self.bots_live(o.home));
        others.filter(|o| o.aim.is_some_and(|p| p.distance(at) < SAME + r)).count()
    }
    /// How many of the others weld near a place, or are about to.
    fn plates_near(&self, k: usize, at: Vec3) -> usize {
        let others = self.bots.all.iter().enumerate().filter(|o| o.0 != k).map(|o| o.1);
        let others = others.filter(|o| !o.leak && !matches!(o.task, Task::Home | Task::Docked) && self.bots_live(o.home));
        others.filter(|o| o.aim.is_some_and(|p| p.distance(at) < 2. * SAME)).count()
    }
    /// Whether there is a leak that somebody is about to seal, or that bot `k` could.
    fn leaking(&self, k: usize, b: &Bot) -> bool {
        let o = self.bots.orders;
        let Some(c) = self.cabin.as_ref().filter(|_| o.foam && (o.auto || self.bots.sent)) else {
            return false;
        };
        let mut holes = c.holes.iter().filter(|h| h.radius > 0. && !self.bots.closed(h.at)).peekable();
        if holes.peek().is_none() {
            return false;
        }
        let stocked = !self.bots.short[1] && self.bot_stock(true) > o.keep;
        let could = b.has(true) || stocked && (b.load.is_none() || self.shelf(b, &[]).is_some());
        holes.any(|h| could || self.sealing(k, h.at, h.radius) > 0)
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
        // A new leak comes first, once what is on its way has landed.
        if !self.bots.orders.weld || self.leaking(k, b) {
            if b.chips.is_empty() {
                self.check_work(b);
                return self.done(b);
            }
            b.arc = b.chips.last().map(|c| c.to.as_vec3() + 0.5);
            return self.hover(k, b);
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
    pub(crate) fn empty_slot(&self, s: usize) -> bool {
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
        (b.aim, b.leak, b.gun, b.scrap) = (None, false, None, false);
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
            for &(at, r) in &holes {
                if self.sealing(k, at, r) > (r > 9.) as usize {
                    continue;
                }
                b.aim = Some(at);
                if let Some(t) = self.supplied(k, b, true, at) {
                    b.leak = true;
                    return if t == Task::Wait { Task::Seal(at) } else { t };
                }
            }
            // One that is lost comes before the rest.
            if self.bots.all.iter().any(|b| b.lost) {
                if let Some(t) = self.fetch_scrap(k, b, &others) {
                    b.scrap = true;
                    return t;
                }
            }
            // One of them keeps the guns loaded while the others mend.
            let busy = |t: &Bot| t.gun.is_some() && !matches!(t.task, Task::Home | Task::Docked);
            if !self.bots.all.iter().enumerate().any(|(n, o)| n != k && busy(o)) {
                if let Some(t) = self.rearm(k, b, &others) {
                    return t;
                }
            }
            // The others may get a plate meanwhile, but nobody welds until the air stays in.
            let leaking = self.leaking(k, b);
            if o.weld {
                let mut spots = self.bots.spots.clone();
                spots.retain(|s| !self.bots.closed(s.at.as_vec3()));
                let rank = |s: &Spot| {
                    let far = s.at.as_vec3().distance(b.pos);
                    far - if s.copper && o.wires { 1e4 } else { 0. }
                };
                spots.sort_by(|a, b| rank(a).total_cmp(&rank(b)));
                // Without plates there is no need to look for a way to each of them.
                let mut dry = false;
                for s in spots {
                    let at = s.at.as_vec3();
                    if dry && !s.copper || self.bots.lost {
                        wait |= leaking;
                        continue;
                    }
                    // Not where foam is still on its way, or somebody else is at it.
                    let foam = |t: &Task| matches!(t, Task::Seal(p) if p.distance(at) < 2. * SAME);
                    if others.iter().any(foam) || taken.iter().any(|p| p.distance(at) < SAME) {
                        wait = true;
                        continue;
                    }
                    b.aim = Some(at);
                    if leaking && b.has(false) {
                        // It keeps the place for itself meanwhile.
                        return Task::Wait;
                    }
                    if leaking && !s.plate {
                        wait = true;
                        break;
                    }
                    if b.has(false) || !s.plate {
                        match self.reachable(b, at, false) {
                            true => return Task::Weld(s.at),
                            false => return idle,
                        }
                    }
                    // No more plates than there is work for.
                    let need: u32 = self.bots.spots.iter().filter(|o| o.at.as_vec3().distance(at) < 2. * SAME).map(|o| o.cells).sum();
                    if self.plates_near(k, at) as u32 * CELLS_A_BOT >= need {
                        wait = true;
                        continue;
                    }
                    let got = self.supplied(k, b, false, at);
                    dry = got.is_none() && !self.bots.closed(at) && !self.bots.lost;
                    match got {
                        Some(Task::Wait) => return Task::Weld(s.at),
                        Some(t) => return t,
                        None if leaking => wait = true,
                        None if s.copper => return Task::Weld(s.at),
                        None => {}
                    }
                }
            }
        }
        b.aim = None;
        if o.auto || self.bots.sent {
            if !wait {
                if let Some(t) = self.rearm(k, b, &others) {
                    return t;
                }
            }
            if let Some(t) = self.fetch_scrap(k, b, &others) {
                b.scrap = true;
                return t;
            }
            // A cube is on its way to where it is of use.
            if let Some(ore) = b.cube.as_ref().and_then(|w| self.press_takes(w)) {
                debug_assert!(ore == METAL || ore == ICE);
                if let Some(t) = self.feeder(k, b).map(Task::Feed) {
                    return t;
                }
            }
            if let Some(t) = self.delivery(b, &others) {
                return t;
            }
            if let Some(t) = self.restock(k, b, &others) {
                return t;
            }
            if let Some(t) = self.stock_shelves(k, b, &others) {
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
    /// Where a gun is loaded: in front of its hatch, or else in the middle of its room.
    pub(crate) fn breech(&self, gun: usize) -> Vec3 {
        let p = &self.ship.pods[gun];
        match (p.mount.port, p.host) {
            (Some((a, b)), _) => (a + b + 1).as_vec3() * 0.5 - p.normal.as_vec3() * 6.,
            (_, Some(room)) => self.ship.pods[room].center,
            _ => p.center,
        }
    }
    /// Whether a gun waits for somebody to bring it a case. Old ones have hoists.
    fn hungry(&self, gun: usize) -> bool {
        let p = &self.ship.pods[gun];
        p.host.is_some() && !p.mount.hoist && p.terminal && !p.wrecked && crate::modules::catalog().items.iter().any(|i| self.takes(gun, i))
    }
    /// A case for the gun that has the least left, or the way there with one.
    fn rearm(&mut self, k: usize, b: &mut Bot, others: &[Task]) -> Option<Task> {
        if !self.bots.orders.arm || b.cube.is_some() {
            return None;
        }
        let taken: Vec<usize> = (self.bots.all.iter().enumerate())
            .filter(|(n, o)| *n != k && !matches!(o.task, Task::Home | Task::Docked))
            .filter_map(|(_, o)| o.gun)
            .collect();
        let left = |g: usize| self.ship.pods[g].rounds / self.ship.pods[g].stats.get(crate::modules::Stat::Rounds).max(1.);
        let mut guns: Vec<usize> = (0..self.ship.pods.len()).filter(|g| !taken.contains(g) && self.hungry(*g)).collect();
        // Point defense before the others that are as empty.
        guns.sort_by(|a, c| left(*a).total_cmp(&left(*c)).then_with(|| {
            let last = |g: usize| self.ship.pods[g].system != System::PointDefense;
            last(*a).cmp(&last(*c))
        }));
        let leave = self.may_leave(k, b);
        guns.retain(|g| self.open_to(self.breech(*g)) && (leave || !self.in_bay(self.breech(*g))));
        if let Some(l) = b.load {
            let g = guns.into_iter().find(|g| self.takes(*g, l.spec()))?;
            if !self.reachable(b, self.breech(g), true) {
                return None;
            }
            b.gun = Some(g);
            return Some(Task::Load(g));
        }
        let crates = self.in_reach_of_crates();
        for g in guns {
            let fits = |kind: usize| self.takes(g, &crate::modules::catalog().items[kind]);
            let shelved = self.items.iter().filter(|i| at_rest(i) && fits(i.kind)).map(|i| (i.pos, Task::Fetch(i.id), i.kind));
            let piled = self.piled().filter(|p| fits(p.3.kind)).map(|p| (p.2, Task::Take(p.0, p.1), p.3.kind));
            let packed = crates.iter().filter(|c| fits(c.0)).map(|c| (c.1, c.2, c.0));
            let all: Vec<(Vec3, Task, usize)> = shelved.chain(piled).chain(packed).collect();
            // What only a few guns take goes first, and the rest is left to the others.
            let uses = |kind: usize| crate::modules::catalog().items[kind].feeds.len();
            let open = |a: &(Vec3, Task, usize)| (leave || !self.in_bay(a.0)) && !others.contains(&a.1) && self.open_to(a.0);
            let few = all.iter().filter(|a| open(a)).map(|a| uses(a.2)).min();
            let all: Vec<(Vec3, Task)> = all.into_iter().filter(|a| Some(uses(a.2)) == few).map(|a| (a.0, a.1)).collect();
            if all.is_empty() || !self.reachable(b, self.breech(g), true) {
                continue;
            }
            if let Some(t) = self.nearest(b, others, leave, all) {
                b.gun = Some(g);
                return Some(t);
            }
        }
        None
    }
    /// Take a case to a gun and put it in.
    fn feed_gun(&mut self, k: usize, b: &mut Bot, gun: usize) {
        let at = self.breech(gun);
        // Somebody else may have been quicker.
        let Some(l) = b.load.filter(|l| self.hungry(gun) && self.takes(gun, l.spec())) else {
            return self.done(b);
        };
        match self.fly_bot(k, b, at, REACH) {
            Trip::Going => return,
            Trip::NoWay => return self.give_up(b, at),
            Trip::There => {}
        }
        self.face(b, at);
        b.wait += DT;
        if b.wait >= LOADING {
            b.load = None;
            self.load(gun, l.spec());
            self.done(b);
        }
    }
    /// Fill the shelves from a crafter that they can get to: order what is short, and
    /// carry off what is ready.
    fn restock(&mut self, k: usize, b: &Bot, others: &[Task]) -> Option<Task> {
        self.bots.lack = None;
        let allowed = self.bots.orders.stock;
        if !allowed {
            self.press.want = None;
            // What somebody made themselves still goes on the shelves.
            if !self.bots.orders.tidy {
                return None;
            }
        }
        let kinds = GOODS.map(|id| crate::modules::item(id).expect("in the catalog"));
        let goal = kinds.map(|k| self.depot.keep[k]);
        let made = |k: usize| {
            let trays = self.piles.iter().filter(|p| p.tray == Tray::Made);
            trays.flat_map(|p| p.cubes.iter().flatten()).filter(|c| c.item.kind == k).count()
        };
        // On the tray of a crafter it is not put away yet.
        let have = kinds.map(|k| self.in_stock(k) - made(k));
        if (0..GOODS.len()).all(|g| have[g] >= goal[g]) {
            self.press.want = None;
            return None;
        }
        // Rather one in a room than in a hangar.
        let mut open = self.crafters();
        open.retain(|c| self.open_to(self.ship.pods[c.0].center));
        open.sort_by_key(|c| self.in_bay(self.ship.pods[c.0].center));
        let Some(&(pod, pile)) = open.first() else {
            let any = self.ship.pods.iter().any(|p| p.system == System::Crafter);
            self.bots.lack = (any && allowed).then_some("NO CRAFTER IN REACH");
            return None;
        };
        let at = self.ship.pods[pod].center;
        // Only one of them is out in a hangar at a time.
        let far = self.in_bay(at) && !self.may_leave(k, b);
        let ready: Vec<(usize, usize)> = (self.piles[pile].cubes.iter().enumerate())
            .filter_map(|(i, c)| Some((i, c.as_ref()?.item.kind)))
            .collect();
        let free = |(i, _): &&(usize, usize)| !others.contains(&Task::Take(pile, *i));
        // Shells need larger places than foam, and one must not wait for the other.
        let place = |kind: usize| {
            let load = Bot { load: Some(Pack { kind, left: 1 }), ..b.clone() };
            self.shelf(&load, others).is_some()
        };
        let room: Vec<bool> = (0..GOODS.len()).map(|g| have[g] >= goal[g] || place(kinds[g])).collect();
        if room.contains(&false) {
            self.bots.lack = Some("NO ROOM ON THE SHELVES");
        }
        let short = |kind: usize| (0..GOODS.len()).any(|g| kinds[g] == kind && have[g] < goal[g] && room[g]);
        let mut pick = ready.iter().filter(free).find(|r| short(r.1)).copied();
        let stuck = self.free_tray(crate::press::Tray::Made, Some(pile)).is_none();
        if allowed && pick.is_none() && stuck && !others.iter().any(|t| matches!(t, Task::Take(..))) {
            // Something else is in the way of what they need.
            pick = ready.iter().find(free).copied();
        }
        if let Some((i, kind)) = pick.filter(|_| !far) {
            if b.load.is_some() {
                return self.shelf(b, others).map(Task::Stow);
            }
            if self.shelf(&Bot { load: Some(Pack { kind, left: 1 }), ..b.clone() }, others).is_none() {
                self.bots.lack = Some("NO ROOM ON THE SHELVES");
                return None;
            }
            return self.reachable(b, at, true).then_some(Task::Take(pile, i));
        }
        if !allowed || self.press.order.is_some() || self.press.want.is_some() {
            return None;
        }
        let made = |k: usize| ready.iter().filter(|r| r.1 == k).count();
        let next = (0..GOODS.len()).filter(|g| room[*g] && have[*g] + made(kinds[*g]) < goal[*g]);
        for g in next {
            let r = crate::craft::RECIPES.iter().position(|r| r.item == Some(GOODS[g]))?;
            let recipe = &crate::craft::RECIPES[r];
            if !self.stocked(recipe) {
                let ore = recipe.ore;
                // Whoever has some already is on the way with it.
                let coming = |b: &Bot| b.cube.as_ref().is_some_and(|w| w.metals[ore] > 0.);
                if self.bots.all.iter().any(coming) {
                    continue;
                }
                match self.ore_near(k, b, ore, others) {
                    Some(Some(t)) => return Some(t),
                    // Somebody is after it, or has to come back first.
                    Some(None) => {}
                    None => {
                        self.bots.lack = Some(match ore == ICE {
                            true => "THE CRAFTER NEEDS ICE",
                            false => "THE CRAFTER NEEDS METAL",
                        })
                    }
                }
                continue;
            }
            if self.reachable(b, at, true) {
                self.press.want = Some((r, pile));
            }
            break;
        }
        None
    }
    /// Where a crate is that nobody holds.
    fn crate_place(&self, spot: crate::parcel::Spot) -> Option<Vec3> {
        match spot {
            crate::parcel::Spot::Loose(id) => self.items.iter().find(|i| i.id == id && at_rest(i)).map(|i| i.pos),
            crate::parcel::Spot::Piled(pile, i) => {
                let p = self.piles.get(pile)?;
                p.cubes[i].as_ref()?;
                let (lo, hi) = p.place(i);
                Some((lo + hi + 1).as_vec3() * 0.5)
            }
        }
    }
    /// All that is in crates which stand about: what kind, and how to get at it.
    fn in_reach_of_crates(&self) -> Vec<(usize, Vec3, Task)> {
        use crate::parcel::Spot;
        let loose = self.items.iter().filter(|i| i.crated() && at_rest(i)).map(|i| (Spot::Loose(i.id), i));
        let piled = self.piled().filter(|p| p.3.crated()).map(|p| (Spot::Piled(p.0, p.1), p.3));
        let mut out = Vec::new();
        for (spot, c) in loose.chain(piled) {
            let Some(at) = self.crate_place(spot) else { continue };
            for i in &c.pack {
                let one = (i.kind, at, Task::Unpack(spot, i.kind));
                if !out.contains(&one) {
                    out.push(one);
                }
            }
        }
        out
    }
    /// Whether things in a slot are only kept there until they are needed elsewhere: in
    /// storage rooms and hangars.
    fn in_store(&self, s: usize) -> bool {
        let at = self.slots[s].pos;
        let room = self.ship.tile_pod(at);
        let part = room.and_then(|p| self.design.as_ref()?.parts.get(p));
        // A plain room with shelves in it goes by that name. See Design::title().
        let shelved = room.is_some_and(|p| self.ship.pods[p].spec.name == "STORAGE");
        shelved || part.is_some_and(|p| p.module.group == "STORAGE" && p.module.system == System::None) || self.in_bay(at)
    }
    /// Bring something to a slot that is labelled for it, or put away what floats about.
    fn stock_shelves(&mut self, k: usize, b: &Bot, others: &[Task]) -> Option<Task> {
        if !self.bots.orders.tidy || b.cube.is_some() {
            return None;
        }
        if b.load.is_some() {
            let s = self.shelf(b, others)?;
            return self.reachable(b, self.slots[s].pos, false).then_some(Task::Stow(s));
        }
        let kind_of = |t: &Task| match t {
            Task::Fetch(id) => self.items.iter().find(|i| i.id == *id).map(|i| i.kind),
            Task::Take(p, i) => self.piles[*p].cubes[*i].as_ref().map(|c| c.item.kind),
            Task::Unpack(_, kind) => Some(*kind),
            _ => None,
        };
        // What others have or are after is on its way already.
        let mut coming: Vec<usize> = others.iter().filter_map(kind_of).collect();
        let loads = self.bots.all.iter().enumerate().filter(|(n, _)| *n != k);
        coming.extend(loads.filter_map(|(_, o)| Some(o.load?.kind)));
        // So is what the crew uses or has just let go of: a slot stays free for that until
        // it is used up.
        let hands = self.hands();
        let new = self.items.iter().enumerate().filter(|(n, i)| {
            !at_rest(i) && (hands.contains(&Some(*n)) || self.ship.tile_pod(i.pos).is_some())
        });
        coming.extend(new.map(|(_, i)| i.kind));
        if self.slot == 0 {
            let all = (0..crate::modules::catalog().items.len()).filter(|k| crate::labels::supply(*k));
            coming.extend(all.flat_map(|k| std::iter::repeat_n(k, self.worn(k))));
        }
        // Rooms that people use come before the storage rooms.
        let mut gaps: Vec<(bool, f32, usize)> = (0..self.slots.len())
            .filter_map(|s| Some((s, self.label(s).filter(|k| crate::labels::supply(*k))?)))
            .filter(|(s, _)| self.empty_slot(*s) && !self.in_bay(self.slots[*s].pos) && self.open_to(self.slots[*s].pos))
            .map(|(s, kind)| (self.in_store(s), self.slots[s].pos.distance(b.pos), kind))
            .collect();
        gaps.sort_by(|a, c| a.0.cmp(&c.0).then(a.1.total_cmp(&c.1)));
        let mut kinds: Vec<(bool, usize)> = Vec::new();
        for (store, kind) in gaps.into_iter().map(|g| (g.0, g.2)) {
            match coming.iter().position(|c| *c == kind) {
                Some(n) => _ = coming.swap_remove(n),
                None if !kinds.contains(&(store, kind)) => kinds.push((store, kind)),
                None => {}
            }
        }
        let leave = self.may_leave(k, b);
        let crates = self.in_reach_of_crates();
        for (store, kind) in kinds {
            let stored = |i: &&Item| match i.slot {
                // Not from one storage room to another.
                Some(s) => self.in_store(s) && !(store && self.label(s) == Some(kind)),
                None => at_rest(i),
            };
            let shelved = self.items.iter().filter(|i| i.kind == kind).filter(stored).map(|i| (i.pos, Task::Fetch(i.id)));
            let piled = self.piled().filter(|p| p.3.kind == kind).map(|p| (p.2, Task::Take(p.0, p.1)));
            let packed = crates.iter().filter(|c| c.0 == kind).map(|c| (c.1, c.2));
            let all: Vec<(Vec3, Task)> = shelved.chain(piled).chain(packed).collect();
            if let Some(t) = self.nearest(b, others, leave, all) {
                return Some(t);
            }
        }
        // What nobody has touched for a while, if there is a place for it.
        let place = |kind: usize| self.shelf(&Bot { load: Some(Pack { kind, left: 1 }), ..b.clone() }, others).is_some();
        let adrift = self.items.iter().filter(|i| i.slot.is_none() && at_rest(i) && crate::labels::supply(i.kind));
        let all = adrift.filter(|i| !self.in_bay(i.pos) && place(i.kind)).map(|i| (i.pos, Task::Fetch(i.id))).collect();
        self.nearest(b, others, false, all)
    }
    /// The nearest of some errands that there is a way to and nobody else is on.
    fn nearest(&mut self, b: &Bot, others: &[Task], leave: bool, mut all: Vec<(Vec3, Task)>) -> Option<Task> {
        all.retain(|a| (leave || !self.in_bay(a.0)) && !others.contains(&a.1) && self.open_to(a.0));
        let far = |at: Vec3| at.distance(b.pos) + if self.in_bay(at) { 1e4 } else { 0. };
        let (at, task) = all.into_iter().min_by(|a, c| far(a.0).total_cmp(&far(c.0)))?;
        self.reachable(b, at, true).then_some(task)
    }
    /// Which of the two hoppers of the crafter has room for a cube.
    fn press_takes(&self, w: &Worth) -> Option<usize> {
        let most = crate::craft::MOST + 1e-3;
        [METAL, ICE].into_iter().find(|&o| w.metals[o] > 0. && self.press.stock[o] + w.metals[o] <= most)
    }
    /// The nearest crafter to put a cube into. They share what is in them.
    fn feeder(&mut self, k: usize, b: &Bot) -> Option<usize> {
        let leave = self.may_leave(k, b);
        let mut all: Vec<(f32, usize)> = (self.crafters().into_iter())
            .map(|c| (self.ship.pods[c.0].center, c.0))
            .filter(|c| self.open_to(c.0) && (leave || !self.in_bay(c.0)))
            // Not through a lock if there is one on this side.
            .map(|c| (c.0.distance(b.pos) + if self.in_bay(c.0) != self.in_bay(b.pos) { 1e4 } else { 0. }, c.1))
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let pod = all.first()?.1;
        self.reachable(b, self.ship.pods[pod].center, true).then_some(pod)
    }
    /// A trip for a cube of metal or ice, on a shelf, in a pen or on the tray of a
    /// compactor. None if there is no such thing aboard, and Some(None) if somebody else
    /// is at it.
    fn ore_near(&mut self, k: usize, b: &Bot, ore: usize, others: &[Task]) -> Option<Option<Task>> {
        // Nothing with gold in it, nor crates.
        let fits = |i: &Item| {
            let w = i.worth.as_ref().filter(|w| !w.finds());
            w.is_some_and(|w| w.metals[ore] > 0. && self.press_takes(w) == Some(ore)) && i.spec().id == crate::asteroid::ORES[ore].cube
        };
        let mut all: Vec<(Vec3, Task)> = (self.items.iter())
            .filter(|i| i.slot.is_some() && fits(i))
            .map(|i| (i.pos, Task::Fetch(i.id)))
            .collect();
        for (n, p) in self.piles.iter().enumerate().filter(|(_, p)| p.tray != Tray::Made) {
            for i in (0..p.cubes.len()).filter(|i| p.top(*i) == Some(*i)) {
                if p.cubes[i].as_ref().is_some_and(|c| fits(&c.item)) {
                    let (lo, hi) = p.place(i);
                    all.push(((lo + hi + 1).as_vec3() * 0.5, Task::Take(n, i)));
                }
            }
        }
        all.retain(|a| self.open_to(a.0));
        if all.is_empty() {
            return None;
        }
        let leave = self.may_leave(k, b);
        all.retain(|a| (leave || !self.in_bay(a.0)) && !others.contains(&a.1));
        let far = |a: &Vec3| a.distance(b.pos) + if self.in_bay(*a) { 1e4 } else { 0. };
        all.sort_by(|a, b| far(&a.0).total_cmp(&far(&b.0)));
        let Some(&(at, task)) = all.first() else { return Some(None) };
        if b.load.is_some() {
            return Some(self.shelf(b, others).map(Task::Stow));
        }
        self.reachable(b, at, true).then_some(Some(task))
    }
    /// Get what a job at `at` takes. `Wait` is that it is at hand already, and None that
    /// there is none, or no way there.
    fn supplied(&mut self, k: usize, b: &Bot, foam: bool, at: Vec3) -> Option<Task> {
        if self.bots.closed(at) || !self.reachable(b, at, false) {
            return None;
        }
        if b.has(foam) {
            return Some(Task::Wait);
        }
        let others: Vec<Task> = (self.bots.all.iter().enumerate())
            .filter(|o| o.0 != k)
            .map(|o| o.1.task)
            .collect();
        let shelved = self.items.iter().filter(|i| i.slot.is_some() && fits(i, foam));
        let shelved = shelved.map(|i| (i.pos, Task::Fetch(i.id)));
        let piled = self.piled().filter(|p| fits(p.3, foam)).map(|p| (p.2, Task::Take(p.0, p.1)));
        let packed = self.in_reach_of_crates().into_iter();
        let useful = |kind: usize| {
            let spec = &crate::modules::catalog().items[kind];
            if foam { spec.foam } else { spec.plate }
        };
        let packed = packed.filter(|c| useful(c.0)).map(|c| (c.1, c.2));
        let mut left: Vec<(f32, Task)> = (shelved.chain(piled).chain(packed))
            .filter(|a| !self.in_bay(a.0) && !others.contains(&a.1))
            .map(|(at, t)| (at.distance(b.pos) + if self.bots.closed(at) { 1e6 } else { 0. }, t))
            .collect();
        left.sort_by(|a, b| a.0.total_cmp(&b.0));
        let enough = left.len() > self.bots.orders.keep;
        let pick = left.first().filter(|l| enough && l.0 < 1e6).map(|l| l.1);
        let was = std::mem::replace(&mut self.bots.short[foam as usize], pick.is_none());
        if pick.is_none() && !was {
            let what = if foam { "FOAM" } else { "HULL PLATE" };
            self.announce(format!("REPAIR BOTS   /   NO {what} ON THE SHELVES"));
        }
        let trip = pick?;
        if b.load.is_some() {
            // One thing at a time.
            return self.shelf(b, &others).map(Task::Stow);
        }
        Some(trip)
    }
    /// The nearest empty place for what a bot has. Slots that are labelled for it come
    /// first, those in storage rooms after the others, and those for something else stay
    /// free.
    fn shelf(&self, b: &Bot, others: &[Task]) -> Option<usize> {
        let load = b.load?;
        let size: Size = load.spec().size;
        (0..self.slots.len())
            .filter(|s| self.slots[*s].only.is_none() && self.slots[*s].size >= size && self.empty_slot(*s))
            .filter(|s| !self.in_bay(self.slots[*s].pos) && !others.contains(&Task::Stow(*s)) && !self.bots.closed(self.slots[*s].pos))
            .filter(|s| self.label(*s).is_none_or(|k| k == load.kind))
            .min_by(|a, c| {
                let last = |s: usize| match self.label(s) {
                    Some(_) if !self.in_store(s) => 0.,
                    Some(_) => 1e5,
                    None => 2e5,
                };
                let far = |s: usize| self.slots[s].pos.distance(b.pos) + last(s);
                far(*a).total_cmp(&far(*c))
            })
    }
    /// Whether there is a way to a place. If not, it is left alone for a while.
    /// `bay` is whether it may be in a hangar.
    fn reachable(&mut self, b: &Bot, at: Vec3, bay: bool) -> bool {
        let from = self.start(b);
        let there = match (self.in_bay(from), self.in_bay(at)) {
            (_, true) if !bay => false,
            (a, z) if a == z => !self.bot_way(from, at).is_empty(),
            // Up to the lock on this side, and on from there on the other.
            (out, _) => self.outing(b, at).is_some_and(|w| w.lock.is_none()) || self.bay_lock(from).is_some_and(|l| {
                let (inside, outside) = if out { (at, from) } else { (from, at) };
                let mid = self.ship.pods[l.pod].center;
                let near = self.ship.tile_pod(inside) == Some(l.pod);
                (near || !self.lock_way(inside, mid, l).is_empty()) && !self.bay_way(mid, outside, l, true).is_empty()
            }),
        };
        // Damage in a room without air can be got at from outside.
        if !there && !bay {
            // Looking for a way around the ship takes long, so the rest has to wait for
            // its next turn once that was in vain.
            if self.bots.lost {
                return false;
            }
            if self.outing(b, at).is_some() {
                return true;
            }
            self.bots.lost = true;
        }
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
    /// Whether a place is in a hangar, which is open to space.
    fn in_bay(&self, at: Vec3) -> bool {
        let pod = self.ship.tile_pod(at);
        pod.zip(self.cabin.as_ref()).is_some_and(|(p, c)| !c.air.holds(p))
    }
    /// The same, unless it goes there to mend that, maybe from outside.
    fn into_bay(&self, b: &Bot, at: Vec3) -> bool {
        self.in_bay(at) && b.aim.is_none_or(|a| a.distance(at) >= SAME)
    }
    /// Whether they go to a place in a room or a hangar at all.
    fn open_to(&self, at: Vec3) -> bool {
        let Some(pod) = self.ship.tile_pod(at).filter(|_| !self.bots.closed(at)) else {
            return false;
        };
        match self.in_bay(at) {
            true => self.bots.orders.vacuum && (self.bay_lock(at).is_some() || !self.bots.chutes.is_empty()),
            false => self.cabin.as_ref().is_none_or(|c| !c.shunned(pod)),
        }
    }
    /// Whether bot `k` may go to a hangar. One at a time does, so that nobody has to
    /// wait for anybody at the lock.
    fn may_leave(&self, k: usize, b: &Bot) -> bool {
        let out = |o: &Bot| {
            // Those that take their flap are in nobody's way.
            if o.walk.is_some_and(|w| w.lock.is_none()) {
                return false;
            }
            let lock = self.bay_lock(o.pos).map(|l| l.pod);
            let there = match o.task {
                Task::Feed(p) => self.in_bay(self.ship.pods[p].center),
                Task::Load(g) => self.in_bay(self.breech(g)),
                Task::Take(p, i) => self.in_bay(self.piles[p].place(i).0.as_vec3() + 0.5),
                Task::Fetch(id) => self.items.iter().any(|i| i.id == id && self.in_bay(i.pos)),
                _ => false,
            };
            let there = there || o.gun.is_some_and(|g| self.in_bay(self.breech(g)));
            there || o.walk.is_some_and(|w| w.lock.is_some()) || self.in_bay(o.pos) || lock.is_some() && self.ship.tile_pod(o.pos) == lock
        };
        self.in_bay(b.pos) || b.walk.is_some() || !self.bots.all.iter().enumerate().any(|(n, o)| n != k && out(o))
    }
    /// The nearest lock between the rooms and a hangar that is whole.
    fn bay_lock(&self, from: Vec3) -> Option<BayLock> {
        let c = self.cabin.as_ref()?;
        let works = |i: usize| !self.hatches[i].dead && !self.hatches[i].sealed();
        let all = (0..c.locks.len()).filter(|p| c.locks[*p].is_some() && c.air.holds(*p));
        let all = all.filter(|p| c.holes.iter().all(|h| h.pod != *p || h.radius <= 0.));
        let all = all.filter_map(|pod| {
            let ways = c.ways(pod);
            let bay = |i: usize| self.beside(i).iter().any(|p| !c.air.holds(*p));
            let outer = ways.iter().find(|w| w.1.is_none() && works(w.0) && bay(w.0))?.0;
            // With a second way out it would not hold what is let in.
            ways.iter().any(|w| w.1.is_some() && works(w.0) && !self.hatches[w.0].outer).then_some(BayLock { pod, outer })
        });
        let far = |l: &BayLock| self.ship.pods[l.pod].center.distance(from);
        all.min_by(|a, b| far(a).total_cmp(&far(b)))
    }
    /// A way through the rooms to a lock, and one from there through the hangar. That one
    /// leads through its outer door only once there is no air behind it, or if `plan`.
    fn lock_way(&self, from: Vec3, to: Vec3, l: BayLock) -> Vec<Vec3> {
        let shut = |p: usize| self.cabin.as_ref().is_some_and(|c| c.shunned(p));
        let here = self.ship.tile_pod(from);
        let enters = |p: usize| here == Some(p) || p == l.pod || !shut(p);
        self.way_past(from, to, (GIRTH + 1., 3), self.shuns(from), |i| self.bot_door(i) || self.beside(i).contains(&l.pod) && !self.hatches[i].outer, enters)
    }
    fn bay_way(&self, from: Vec3, to: Vec3, l: BayLock, plan: bool) -> Vec<Vec3> {
        let enters = |p: usize| p == l.pod || self.cabin.as_ref().is_some_and(|c| !c.air.holds(p));
        self.way_past(from, to, (GIRTH + 1., 3), self.shuns(from), |i| i == l.outer && (plan || self.lock_dry(l)), enters)
    }
    /// Whether the outer door of a lock may be opened, and its inner ones.
    fn lock_dry(&self, l: BayLock) -> bool {
        self.cabin.as_ref().is_some_and(|c| c.phase(l.pod) == Some(Phase::Empty) && !c.ajar(l.pod).0)
    }
    fn lock_wet(&self, l: BayLock) -> bool {
        self.cabin.as_ref().is_some_and(|c| !c.shunned(l.pod))
    }
    /// Shut the doors of a lock and change the air in it, unless somebody is in the way.
    fn turn_lock(&mut self, l: BayLock, empty: bool) {
        let Some(c) = &self.cabin else { return };
        let (ways, ajar) = (c.ways(l.pod), c.ajar(l.pod));
        if self.crowd().any(|p| self.ship.tile_pod(p) == Some(l.pod)) {
            return;
        }
        for (i, ..) in ways {
            // Before it empties the inner ones have to be shut, and before it fills
            // the outer one. In the end it is all of them.
            let at = self.hatches[i].center.as_vec3() + 0.5;
            let near = self.crowd().chain(self.bots.places()).any(|p| p.distance(at) < 20.);
            if !self.hatches[i].dead && !near {
                self.hatches[i].closing = true;
            }
        }
        if ajar == (false, false) {
            self.pump_quietly(l.pod, empty);
        }
    }
    /// The part of a trip between the rooms and a hangar that has to do with the lock:
    /// None if there is nothing of the kind to do now.
    fn pass_lock(&mut self, k: usize, b: &mut Bot, to: Vec3) -> Option<Trip> {
        let (l, within, out, bay) = match b.walk {
            Some(Walk { lock: None, out, .. }) => return self.pass_flap(k, b, out),
            Some(Walk { lock: Some(l), out, .. }) => (l, self.room_of(b.pos) == Some(l.pod), self.outdoors(b.pos), out),
            None => {
                let l = self.bay_lock(b.pos)?;
                (l, self.ship.tile_pod(b.pos) == Some(l.pod), self.in_bay(b.pos), self.in_bay(to))
            }
        };
        if within {
            let ready = if bay { self.lock_dry(l) } else { self.lock_wet(l) };
            // In a lock that has lost its air for good there is nothing to wait for.
            let used = bay || out || self.cabin.as_ref().is_some_and(|c| c.held(l.pod) || c.ajar(l.pod).1);
            if ready || !used {
                b.lag = 0.;
                return None;
            }
        } else if out == bay {
            b.lag = 0.;
            return None;
        } else if if out { self.lock_dry(l) } else { self.lock_wet(l) } {
            b.lag = 0.;
            // Right into the middle of it, clear of the doors.
            return Some(match self.fly_to(k, b, self.ship.pods[l.pod].center, 0.) {
                Trip::NoWay => Trip::NoWay,
                _ => Trip::Going,
            });
        }
        // Wait for the pump, in the middle of the lock or outside of it.
        b.lag += DT;
        if b.lag > PATIENCE {
            b.lag = 0.;
            return Some(Trip::NoWay);
        }
        self.turn_lock(l, if within { bay } else { out });
        match within {
            true => {
                let off = self.ship.pods[l.pod].center - b.pos;
                b.path.clear();
                self.push_bot(k, b, off.clamp_length_max(20.));
            }
            false => self.hover(k, b),
        }
        b.goal = None;
        Some(Trip::Going)
    }
    /// The room that a place is in, if it is not outside of the hull.
    fn room_of(&self, at: Vec3) -> Option<usize> {
        self.cabin.as_ref()?.at(at)
    }
    /// Whether the air of a room gets out into space, or it never has any.
    fn airless(&self, pod: usize) -> bool {
        let c = self.cabin.as_ref();
        c.is_some_and(|c| !c.air.holds(pod) || c.grade(pod) == Air::Critical && c.holes.iter().any(|h| h.pod == pod))
    }
    /// Whether a place is outside, or in a room that is open to space.
    fn outdoors(&self, at: Vec3) -> bool {
        self.cabin.is_some() && self.room_of(at).is_none_or(|p| self.airless(p))
    }
    /// Airlocks that lead out, the nearest first.
    fn hull_locks(&self, from: Vec3) -> Vec<BayLock> {
        let Some(c) = &self.cabin else { return Vec::new() };
        let works = |i: usize| !self.hatches[i].dead && !self.hatches[i].sealed() && c.bridge.is_none_or(|b| b.0 != i);
        let all = (0..c.locks.len()).filter(|p| c.locks[*p].is_some() && c.air.holds(*p) && !c.dump[*p]);
        let all = all.filter(|p| self.ship.pods[*p].mount.cradle.is_none() && c.holes.iter().all(|h| h.pod != *p || h.radius <= 0.));
        let mut all: Vec<BayLock> = all
            .filter_map(|pod| {
                let ways = c.ways(pod);
                let outer = ways.iter().find(|w| w.1.is_none() && works(w.0))?.0;
                ways.iter().any(|w| w.1.is_some() && works(w.0)).then_some(BayLock { pod, outer })
            })
            .collect();
        let far = |l: &BayLock| self.ship.pods[l.pod].center.distance(from);
        all.sort_by(|a, b| far(a).total_cmp(&far(b)));
        all
    }
    /// How to get around the outside to a place that there is no way to through the rooms,
    /// or back in from there.
    fn outing(&self, b: &Bot, to: Vec3) -> Option<Walk> {
        if !self.bots.orders.vacuum {
            return None;
        }
        let c = self.cabin.as_ref()?;
        let from = self.start(b);
        let away = self.outdoors(from) && !self.at_home(b, from);
        let bare = !self.in_bay(to) && self.ship.tile_pod(to).is_some_and(|p| self.airless(p) || c.grade(p) == Air::Critical);
        // Its own flap comes first. From there it also mends what cannot be reached inside.
        if let Some(c) = self.clear_chute(b.home, b.bay) {
            let out = bare || self.in_bay(to) || b.aim.is_some_and(|a| a.distance(to) < SAME);
            let near = if out { REACH } else { 0. };
            let bay = self.into_bay(b, to);
            let inside = |a: Vec3, z: Vec3| a.distance(z) < 20. || !self.bot_way(a, z).is_empty();
            let there = match (away, out) {
                _ if bay => (away || inside(from, c.front())) && !self.bay_trip(if away { from } else { c.mouth() }, to).is_empty(),
                (true, true) => !self.outer_way(from, to, near, None).is_empty(),
                (true, false) => !self.outer_way(from, c.mouth(), 0., None).is_empty() && inside(c.front(), to),
                (false, true) => inside(from, c.front()) && !self.outer_way(c.mouth(), to, near, None).is_empty(),
                _ => false,
            };
            if there {
                return Some(Walk { to, lock: None, out });
            }
            // An airlock leads to the same outside, unless its room cannot be left.
            if away || inside(from, c.front()) {
                return None;
            }
        }
        let out = bare;
        if !away && !out || self.in_bay(to) {
            return None;
        }
        let near = if out { REACH } else { 0. };
        let mid = |l: &BayLock| self.ship.pods[l.pod].center;
        // The way back may be a long one, but there has to be one.
        self.hull_locks(if away { from } else { to }).into_iter().take(3).find_map(|lock| {
            let l = Some(lock);
            let there = match (away, out) {
                (true, true) => !self.outer_way(from, to, near, l).is_empty(),
                (true, false) => !self.outer_way(from, mid(&lock), 0., l).is_empty() && !self.lock_way(to, mid(&lock), lock).is_empty(),
                _ => !self.lock_way(from, mid(&lock), lock).is_empty() && !self.outer_way(mid(&lock), to, near, l).is_empty(),
            };
            there.then_some(Walk { to, lock: l, out })
        })
    }
    /// A way from an airlock over the hull and through holes in it, up to where there is a
    /// clear view of `to` from `near` cells away, or right there with 0.
    fn outer_way(&self, from: Vec3, to: Vec3, near: f32, l: Option<BayLock>) -> Vec<Vec3> {
        const STEP: i32 = 8;
        let _t = crate::watch::time(crate::watch::Part::Routes);
        let spot = |c: IVec3| (c * STEP + STEP / 2).as_vec3();
        let door = l.map(|l| &self.hatches[l.outer]).map(|h| (h.center.as_vec3() + 0.5, h.axis));
        // No farther from the ship than it takes to get around it.
        let ends = self.bots.bricks.iter().map(|b| crate::brick_origin(*b as usize));
        let (lo, hi) = ends.fold((IVec3::MAX, IVec3::MIN), |(lo, hi), b| (lo.min(b), hi.max(b)));
        let (lo, hi) = (lo / STEP - 3, hi / STEP + 4);
        let open = |c: IVec3| {
            let p = spot(c);
            let gate = door.is_some_and(|(door, axis)| {
                let d = (p - door).abs();
                d[axis] < 9. && d.max_element() < 12.
            });
            // A bot in the middle of a brick stays within it.
            c.cmpge(lo).all() && c.cmple(hi).all()
                && (gate || !crate::inside(c * STEP) || self.hull.counts[index(c * STEP) / CELLS] == 0 || !self.hull.solid_at(p, GIRTH + 1.))
                && self.room_of(p).is_none_or(|r| l.is_some_and(|l| l.pod == r) || self.airless(r))
        };
        let there = |p: Vec3| {
            let (off, far) = (to - p, p.distance(to));
            match near > 0. {
                true => far < near - 3. && self.hull.pick_within(p, off, (far - WALL).max(0.)).is_none() && l.is_none_or(|l| self.room_of(p) != Some(l.pod)),
                false => far < 9.,
            }
        };
        let left = |c: IVec3| (((spot(c) - to).abs().element_sum() - near * 1.8).max(0.) / STEP as f32) as i32;
        let n = (from / STEP as f32).floor().as_ivec3();
        let around = (-2..=2).flat_map(|z| (-2..=2).flat_map(move |y| (-2..=2).map(move |x| n + IVec3::new(x, y, z))));
        let start = around
            .filter(|c| open(*c) && self.hull.pick_within(from, spot(*c) - from, spot(*c).distance(from)).is_none())
            .min_by(|a, b| spot(*a).distance(from).total_cmp(&spot(*b).distance(from)));
        let Some(start) = start else { return Vec::new() };
        let full = |c: IVec3| crate::inside(c * STEP) && self.hull.counts[index(c * STEP) / CELLS] > 0;
        let grip = |c: IVec3| full(c) || IVec3::AXES.into_iter().any(|a| full(c + a) || full(c - a));
        // Where each was reached from, and at what cost.
        let wide = hi - lo + 1;
        let place = |c: IVec3| {
            let c = c - lo;
            (c.x + wide.x * (c.y + wide.y * c.z)) as usize
        };
        let mut came = vec![(IVec3::ZERO, i32::MAX); wide.element_product() as usize];
        came[place(start)] = (start, 0);
        // The most promising first. Numbers break ties, the same on every computer.
        let mut queue = std::collections::BinaryHeap::from([std::cmp::Reverse((left(start), 0, start.to_array()))]);
        let mut looked = 0;
        while let Some(std::cmp::Reverse((_, gone, c))) = queue.pop() {
            let c = IVec3::from(c);
            // Where there is a way it takes a few thousand. All of it would take too long.
            looked += 1;
            if looked > 30000 {
                break;
            }
            if came[place(c)].1 < gone {
                continue;
            }
            if there(spot(c)) {
                let mut all = vec![c];
                let mut c = c;
                while c != start {
                    c = came[place(c)].0;
                    all.push(c);
                }
                all.reverse();
                // Only the turns matter.
                let turn = |k: usize| k == 0 || k + 1 == all.len() || all[k + 1] - all[k] != all[k] - all[k - 1] || k % 6 == 0;
                return (0..all.len()).filter(|k| turn(*k)).map(|k| spot(all[k])).collect();
            }
            for d in IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
                let q = c + d;
                let within = q.cmpge(lo).all() && q.cmple(hi).all();
                // They would rather have hold of the hull than fly.
                let next = gone + if within && grip(q) { 1 } else { 2 };
                if within && came[place(q)].1 > next && open(q) {
                    came[place(q)] = (c, next);
                    queue.push(std::cmp::Reverse((next + left(q), next, q.to_array())));
                }
            }
        }
        Vec::new()
    }
    /// From outside in through the mouth of a hangar, and on to a place in there. It looks
    /// for the way out from there, since that is much faster to find.
    fn bay_trip(&self, from: Vec3, to: Vec3) -> Vec<Vec3> {
        let mut all = self.outer_way(to, from, 0., None);
        if !all.is_empty() {
            all.reverse();
            return all;
        }
        // Something is in the way right there, so go to the middle first.
        let Some(mid) = self.ship.tile_pod(to).map(|p| self.ship.pods[p].center) else { return all };
        all = self.outer_way(mid, from, 0., None);
        all.reverse();
        let on = self.bot_way(mid, to);
        if on.is_empty() {
            return on;
        }
        if !all.is_empty() {
            all.extend(on);
        }
        all
    }
    /// The next part of a trip.
    fn bot_trip(&self, b: &Bot, from: Vec3, to: Vec3, near: f32) -> Vec<Vec3> {
        // Within a hangar.
        if self.in_bay(from) && self.into_bay(b, to) {
            let way = self.bot_way(from, to);
            if !way.is_empty() {
                return way;
            }
        }
        if let Some(w) = b.walk {
            let within = w.lock.is_some_and(|l| self.room_of(from) == Some(l.pod));
            let away = self.outdoors(from) && !(w.lock.is_none() && self.at_home(b, from));
            if if within { w.out } else { away } {
                return match self.into_bay(b, to) {
                    true => self.bay_trip(from, to),
                    false => self.outer_way(from, to, near, w.lock),
                };
            }
        }
        self.bot_way(from, to)
    }
    fn bot_way(&self, from: Vec3, to: Vec3) -> Vec<Vec3> {
        // Not through the wall from outside.
        if self.cabin.is_some() && self.room_of(from).is_none() && !self.in_bay(from) {
            return Vec::new();
        }
        let lock = self.bay_lock(from);
        if let Some(l) = lock.filter(|_| self.in_bay(from) || self.in_bay(to)) {
            return self.bay_way(from, to, l, false);
        }
        let here = self.ship.tile_pod(from);
        let enters = |p: usize| here == Some(p) || self.cabin.as_ref().is_none_or(|c| !c.shunned(p));
        self.way_past(from, to, (GIRTH + 1., 3), self.shuns(from), |i| self.bot_door(i), enters)
    }
    /// Whether they may go through a door. Low air behind it is all right, if they are
    /// told to. A room where it is critical would take the air out of the next one, so
    /// they go around the outside. Only without an airlock to do that they use the door,
    /// if nobody is there and most of the walls still stand.
    fn bot_door(&self, i: usize) -> bool {
        if self.hatches[i].outer {
            return false;
        }
        let Some(c) = &self.cabin else { return true };
        let sides = self.beside(i);
        if sides.iter().any(|p| c.shunned(*p)) {
            return false;
        }
        let bad = |p: &&usize| c.grade(**p) == Air::Critical;
        let safe = || match sides.iter().any(|p| c.open(*p)) || !self.hull_locks(Vec3::ZERO).is_empty() {
            true => false,
            false if self.bots.all.iter().any(|b| self.clear_chute(b.home, b.bay).is_some()) => false,
            false => {
                let shares: Vec<usize> = sides.iter().filter(|p| !bad(p)).flat_map(|p| [vec![*p], c.reach(*p)].concat()).collect();
                self.crowd().all(|p| self.ship.tile_pod(p).is_none_or(|p| !shares.contains(&p)))
            }
        };
        match sides.iter().filter(bad).count() {
            0 => self.bots.orders.vacuum || sides.iter().all(|p| c.grade(*p) == Air::Good),
            n => self.bots.orders.vacuum && (n == sides.len() || safe()),
        }
    }
    /// Fly on toward a place, until there is a clear view of it from `near` cells away.
    /// With 0 for that it goes as close as it can. Between the rooms and a hangar that
    /// takes a lock.
    fn fly_bot(&mut self, k: usize, b: &mut Bot, to: Vec3, near: f32) -> Trip {
        if b.pause > 0. {
            b.pause -= DT;
            self.hover(k, b);
            return Trip::Going;
        }
        if let Some(w) = b.walk {
            // It goes somewhere else now, or there is air again.
            let aired = self.ship.tile_pod(to).is_some_and(|p| self.cabin.as_ref().is_some_and(|c| c.grade(p) != Air::Critical));
            // Through its flap it also goes to mend what is on the outside.
            let mends = w.lock.is_none() && (self.in_bay(to) || b.aim.is_some_and(|a| a.distance(to) < SAME));
            if w.to.distance(to) > 12. || w.out && aired && !mends {
                // One that is in the lock right now has to get out of there either way.
                let within = match w.lock {
                    Some(l) => self.room_of(b.pos) == Some(l.pod),
                    None => self.in_chute(b),
                };
                b.walk = within.then_some(Walk { to, out: mends || !aired && !self.in_bay(to), ..w });
                b.stop();
            }
        }
        // A hangar is outside too, so in and out of it they take the flap. Not halfway
        // through the lock.
        let locked = b.lag > 0. || self.bay_lock(b.pos).is_some_and(|l| self.ship.tile_pod(b.pos) == Some(l.pod));
        if b.walk.is_none() && self.in_bay(to) != self.in_bay(b.pos) && b.goal.is_none() && !locked {
            b.walk = self.outing(b, to).filter(|w| w.lock.is_none());
        }
        let trip = match self.pass_lock(k, b, to) {
            Some(t) => t,
            None => self.fly_to(k, b, to, near),
        };
        if trip != Trip::NoWay {
            return trip;
        }
        if b.walk.take().is_some() {
            return trip;
        }
        // Not through the rooms, but maybe around the outside. One at a time, as for hangars.
        let Some(walk) = self.outing(b, to) else { return trip };
        b.stop();
        match walk.lock.is_none() || self.may_leave(k, b) {
            true => b.walk = Some(walk),
            false => b.pause = 1.,
        }
        Trip::Going
    }
    /// Whether something at `at` keeps a door from shutting.
    fn in_doorway(&self, at: Vec3) -> bool {
        (0..self.hatches.len()).any(|i| !self.hatches[i].dead && self.within_door(i, at))
    }
    fn within_door(&self, i: usize, at: Vec3) -> bool {
        let h = &self.hatches[i];
        let d = (at - h.center.as_vec3() - 0.5).abs();
        d[h.axis] < 12. && d.max_element() < 26.
    }
    fn fly_to(&mut self, k: usize, b: &mut Bot, to: Vec3, near: f32) -> Trip {
        let far = b.pos.distance(to);
        let clear = |s: &Sim| {
            let way = (to - b.pos).normalize_or_zero();
            let deep = if b.walk.is_some_and(|w| w.out) && !s.into_bay(b, to) { WALL } else { 7. };
            s.hull.pick_within(b.pos, way, (far - deep).max(0.)).is_none()
        };
        let docked = self.bot_bay(b.home, b.bay).is_some_and(|q| q.0.distance(b.pos) < 12.);
        // Not from a doorway, where it would keep the door open.
        let ready = near > 0. && far < near && !docked && clear(self);
        if ready && !self.in_doorway(b.pos) {
            self.hover(k, b);
            return Trip::There;
        }
        if b.goal.is_none_or(|g| g.distance(to) > 12.) || b.stuck > 1.2 {
            let from = self.start(b);
            b.path = self.bot_trip(b, from, to, near);
            if from != b.pos && !b.path.is_empty() {
                b.path.insert(0, from);
            }
            b.goal = Some(to);
            b.stuck = 0.;
            if b.path.is_empty() {
                return if ready { Trip::There } else { Trip::NoWay };
            }
        }
        while b.path.first().is_some_and(|p| p.distance(b.pos) < 3.5) {
            b.path.remove(0);
        }
        let Some(&next) = b.path.first() else {
            self.hover(k, b);
            return Trip::There;
        };
        // A fire broke out on the way.
        if self.too_hot(next) && !self.too_hot(b.pos) {
            b.stop();
            self.hover(k, b);
            return Trip::Going;
        }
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
    /// Whether a place is in the room with its dock.
    fn at_home(&self, b: &Bot, at: Vec3) -> bool {
        let front = self.bot_bay(b.home, b.bay).map(|(at, into)| at + into * 16.);
        front.is_some_and(|f| self.room_of(f).is_some() && self.room_of(f) == self.room_of(at)) && !self.in_chute(b)
    }
    /// Whether it is on its way through the wall behind its bay.
    fn in_chute(&self, b: &Bot) -> bool {
        self.chute(b.home, b.bay).and_then(|c| c.along(b.pos)).is_some_and(|d| d > 0.2)
    }
    /// The part of a trip that leads through its flap: None if it is on the right side.
    fn pass_flap(&mut self, k: usize, b: &mut Bot, out: bool) -> Option<Trip> {
        let c = self.chute(b.home, b.bay)?;
        let (mouth, front, exit, up) = (c.mouth(), c.front(), c.exit, c.up());
        let along = c.along(b.pos);
        // Once it knows its way along the hull, that may lead past close to the flap.
        let (to, ready) = match (out, along) {
            (true, Some(d)) if d < exit + 1. || b.path.is_empty() && d < exit + 5.5 => (mouth, up.0 || !(-0.5..2.).contains(&d)),
            (false, Some(d)) if d > -15.5 => (front, up.1 || d < exit + 4.),
            _ => {
                let away = self.outdoors(b.pos) && !self.at_home(b, b.pos);
                if away == out {
                    if !out {
                        b.walk = None;
                    }
                    return None;
                }
                let to = if out { front } else { mouth };
                return Some(match self.fly_to(k, b, to, 0.) {
                    // The last bit in a straight line.
                    Trip::There if b.pos.distance(to) < 20. => {
                        b.pos += (to - b.pos).clamp_length_max(18. * DT);
                        Trip::Going
                    }
                    Trip::Going => Trip::Going,
                    _ => Trip::NoWay,
                });
            }
        };
        b.stop();
        b.velocity = Vec3::ZERO;
        // Head first, both ways.
        b.turn = b.turn.slerp(crate::camera::level((mouth - front).normalize() * if out { 1. } else { -1. }), 0.12).normalize();
        if ready {
            b.pos += (to - b.pos).clamp_length_max(22. * DT);
        }
        Some(Trip::Going)
    }
    /// Outside it holds on to the hull with magnets, belly down.
    fn hold_on(&mut self, b: &mut Bot) {
        let outside = b.walk.is_some() && self.room_of(b.pos).is_none() && !self.in_bay(b.pos) && !self.in_chute(b);
        let mut near: Option<(f32, Vec3)> = None;
        if outside {
            for a in Vec3::AXES.into_iter().flat_map(|a| [a, -a]) {
                let hit = self.hull.pick_within(b.pos, a, 20.);
                let far = hit.map(|p| (p - b.pos).dot(a).abs());
                if let Some(far) = far.filter(|f| near.is_none_or(|n| *f < n.0 - 0.5)) {
                    near = Some((far, -a));
                }
            }
        }
        if let Some((_, up)) = near {
            b.up = up;
        }
        let within = b.walk.is_some() && b.task != Task::Docked && self.in_chute(b);
        let toward = |v: f32, on: bool| (v + if on { DT } else { -DT } * 3.).clamp(0., 1.);
        if within {
            b.up = Vec3::Y;
        }
        b.cling = toward(b.cling, outside || within);
        b.edge = toward(b.edge, within);
    }
    fn hover(&mut self, k: usize, b: &mut Bot) {
        self.push_bot(k, b, Vec3::ZERO);
    }
    fn push_bot(&mut self, k: usize, b: &mut Bot, want: Vec3) {
        let mut want = want;
        // Out of the flames, and out of the way of people and of each other.
        want += self.off_flames(b.pos);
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
        if b.cling > 0. {
            // Belly to the hull.
            let way = way.normalize_or(b.turn * Vec3::NEG_Z);
            let rise = way.dot(b.up);
            let way = (way - b.up * rise).try_normalize().unwrap_or_else(|| (b.turn * Vec3::NEG_Z).reject_from(b.up).normalize_or(b.up.any_orthonormal_vector()));
            let way = (way + b.up * rise.clamp(-0.7, 0.7)).normalize();
            let right = way.cross(b.up).normalize();
            let goal = Quat::from_mat3(&glam::Mat3::from_cols(right, right.cross(way), -way));
            b.turn = b.turn.slerp(goal, 0.09).normalize();
            return;
        }
        if way.length() > 1. {
            let flat = way.with_y(way.y.clamp(-0.7 * way.length(), 0.7 * way.length()));
            let goal = crate::camera::level(flat.normalize());
            b.turn = b.turn.slerp(goal, 0.09).normalize();
        }
    }
    fn open_for(&mut self, b: &mut Bot, next: Vec3) {
        for i in 0..self.hatches.len() {
            let h = &self.hatches[i];
            if !h.closing || h.dead || h.sealed() {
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
            if c.distance(b.pos) < 45. && ahead && c.distance(next) < 45. && (self.bot_door(i) || self.lets_out(b, i)) {
                self.hatches[i].closing = false;
                b.doors.push(i);
            }
        }
    }
    /// Whether a door is that of a lock without air to a hangar, on its way through there.
    fn lets_out(&self, b: &Bot, i: usize) -> bool {
        let l = b.walk.and_then(|w| w.lock).or_else(|| self.bay_lock(b.pos)).filter(|l| l.outer == i);
        let here = self.ship.tile_pod(b.pos);
        l.is_some_and(|l| self.lock_dry(l) && (here == Some(l.pod) || self.in_bay(b.pos) || b.walk.is_some() && self.outdoors(b.pos)))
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
            // Next to a leak it only stays open for whoever is right in it.
            let leaks = self.cabin.as_ref().is_some_and(|c| self.beside(i).iter().any(|p| c.grade(*p) != Air::Good || c.holes.iter().any(|h| h.pod == *p)));
            let near = bots.chain(self.crowd()).any(|p| if leaks { self.within_door(i, p) } else { p.distance(c) < 32. });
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
/// Whether something is put away, or nobody has touched it for a while.
fn at_rest(i: &Item) -> bool {
    i.slot.is_some() || i.lying > LEFT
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
