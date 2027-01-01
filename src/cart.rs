//! The cart that waits in the scrap buyer's bay. It is a loose piece like any other,
//! with thrusters of its own, so one person can push a whole load of cubes at once.
//! What stands on it is drawn into its cells. Here is also what the magnets of a
//! hold do with things that are thrown in: they stack them.
use crate::{
    items::Item,
    press::{look, CUBE},
    sim::{Mode, Sim, Tool, DT},
};
use glam::{IVec3, Vec3};
/// Owner of the cart. It is no scrap.
pub const CART: usize = usize::MAX - 2;
/// How many cubes stand on it: across, up and along.
const ROOM: IVec3 = IVec3::new(3, 2, 4);
/// The bed with its rim, and the corner of the first cube on it.
const SIZE: IVec3 = IVec3::new(46, 34, 62);
const BED: IVec3 = IVec3::new(2, 4, 2);
/// What its thrusters push with, in kN, and twist with, in kNm.
pub(crate) const PUSH: f32 = 60.;
/// Seconds between cubes as it is loaded or unloaded.
const PACE: f32 = 0.07;
/// Magnets of a hold: how firmly they take hold of a loose thing, the fastest they
/// pull it, in cells per second, how near it has to be to its place, and after how
/// many seconds it goes there anyway.
const GRIP: f32 = 7.;
const HASTE: f32 = 70.;
const NEAR: f32 = 6.;
const TIRED: f32 = 2.5;
#[derive(Default)]
pub struct Cart {
    /// The loose piece that it is, while it is about.
    pub id: Option<u32>,
    pub load: Vec<Item>,
    /// Being loaded, or unloaded, and seconds until the next cube.
    work: Option<(bool, f32)>,
    /// It was left at the station.
    parked: bool,
}
impl Cart {
    pub const fn room() -> usize {
        (ROOM.x * ROOM.y * ROOM.z) as usize
    }
    pub(crate) fn digest(&self) -> [f32; 2] {
        let work = self.work.map_or(0., |w| 1. + w.0 as u8 as f32);
        [self.load.len() as f32, work]
    }
}
/// Without anything on it.
fn frame() -> impl Iterator<Item = (IVec3, u8)> {
    let all = (0..SIZE.element_product())
        .map(|k| IVec3::new(k % SIZE.x, k / SIZE.x % SIZE.y, k / (SIZE.x * SIZE.y)));
    all.filter_map(|p| {
        let edge = p.min(SIZE - 1 - p);
        let rim = edge.x < 2 || edge.z < 2;
        let post = edge.x < 2 && edge.z < 2;
        let m = match p.y {
            // Nozzles in the corners.
            0 if edge.x < 8 && edge.z < 8 => 4,
            0 => return None,
            1..=2 if rim => 5,
            1 | 2 if p.x % 14 < 2 || p.z % 14 < 2 => 3,
            2 => 4,
            3 if rim => 5,
            _ if post => 5,
            // Boards at both ends, so that there is something to take hold of.
            4..=24 if edge.z < 1 => 3,
            14..=18 if edge.x < 1 => 5,
            // A bar to push it by at either end.
            32..=33 if edge.z < 2 => 11,
            _ => return None,
        };
        Some((p, m))
    })
}
/// The cells of one place on it, with something there or not.
fn place(i: usize, kind: Option<usize>) -> Vec<(IVec3, u8)> {
    let i = i as i32;
    let at = IVec3::new(i % ROOM.x, i / (ROOM.x * ROOM.z), i / ROOM.x % ROOM.z);
    let all = (0..CUBE.pow(3)).map(|k| IVec3::new(k % CUBE, k / CUBE % CUBE, k / CUBE / CUBE));
    all.map(|p| (BED + at * CUBE + p, kind.map_or(0, |k| look(k, p))))
        .collect()
}
impl Sim {
    pub fn cart(&self) -> Option<&Cart> {
        self.job.as_ref().map(|j| &j.cart)
    }
    /// Put the cart in the buyer's bay if there is none about. The station has to be
    /// there.
    pub(crate) fn fit_cart(&mut self) {
        let Some(cart) = self.job.as_mut().map(|j| &mut j.cart) else {
            return;
        };
        if cart.id.is_some_and(|id| self.debris.find(id).is_some()) {
            return;
        }
        // Whatever was on one that is lost is lost too.
        if !std::mem::take(&mut cart.parked) {
            cart.load.clear();
        }
        cart.work = None;
        let mut cells: Vec<_> = frame().collect();
        for (i, item) in cart.load.iter().enumerate() {
            cells.extend(place(i, Some(item.kind)));
        }
        let id = self.aboard(1, |s| {
            let bay = s.ship.pods.iter().find(|p| p.hold.is_some())?;
            let (lo, hi) = bay.hold?;
            // Between the pens, clear of the desk.
            let turn = bay.mount.facing;
            let mut at = (lo + hi + 1).as_vec3() * 0.5 + turn * Vec3::NEG_Z * 20.;
            at.y = lo.y as f32 + SIZE.y as f32 * 0.5 + 1.;
            let f = &s.flight;
            let pose = (s.global(at), (f.attitude * turn).normalize());
            s.debris.build(&cells, SIZE, pose, (1, at, turn))
        });
        if let Some(i) = id.and_then(|id| self.debris.find(id)) {
            let b = &mut self.debris.bodies[i];
            (b.drone, b.owner) = (false, CART);
        }
        self.job.as_mut().unwrap().cart.id = id;
    }
    /// The crew's ship is about to be broken up, and the cart stays with its load.
    pub(crate) fn save_cart(&mut self) {
        if self.cart_bay() != Some(0) {
            return;
        }
        let id = self.cart().and_then(|c| c.id).expect("a cart");
        self.free_piece(id);
        self.debris.bodies.retain(|b| b.id != id);
        self.job.as_mut().unwrap().cart.parked = true;
    }
    /// The crew leaves the station, with the cart aboard or without it.
    pub(crate) fn park_cart(&mut self) {
        let here = |c: &Cart| c.id.is_some_and(|id| self.debris.find(id).is_some());
        let parked = self.cart().is_some_and(|c| !here(c));
        if let Some(j) = &mut self.job {
            j.cart.parked = parked;
            j.cart.work = None;
        }
    }
    /// Take what is on the cart off its cells as well.
    pub(crate) fn clear_cart(&mut self, mut sold: impl FnMut(&Item) -> bool) {
        let Some(cart) = self.job.as_mut().map(|j| &mut j.cart) else {
            return;
        };
        let old = cart.load.len();
        cart.load.retain(|i| !sold(i));
        if cart.load.len() == old {
            return;
        }
        let mut cells = Vec::new();
        for i in 0..old {
            cells.extend(place(i, cart.load.get(i).map(|i| i.kind)));
        }
        if let Some(id) = cart.id {
            self.debris.mend(id, SIZE, &cells);
        }
    }
    /// The ship in whose hold the cart is.
    pub fn cart_bay(&self) -> Option<usize> {
        let b = &self.debris.bodies[self.debris.find(self.cart()?.id?)?];
        let mine = std::iter::once((self.slot, &self.ship, &self.flight));
        let mut all = mine.chain(self.others().map(|o| (o.slot, &o.ship, &o.flight)));
        let inside = |ship: &crate::ship::Ship, c: Vec3| {
            let mut holds = ship.pods.iter().filter_map(|p| p.hold);
            holds.any(|(a, z)| c.cmpge(a.as_vec3()).all() && c.cmple(z.as_vec3() + 1.).all())
        };
        all.find(|(_, ship, f)| inside(ship, b.relative(f).0))
            .map(|a| a.0)
    }
    /// Whether somebody is pushing the cart, or looks at it with empty hands.
    pub fn at_cart(&self) -> bool {
        let id = self.cart().and_then(|c| c.id);
        if id.is_none() || self.mode != Mode::Suit || self.tool != Tool::Hands {
            return false;
        }
        let ahead = || self.aimed_piece().map(|i| self.debris.bodies[i].id);
        self.carry.is_none() && (self.grab.map(|g| g.id) == id || ahead() == id)
    }
    /// Whether R would load it, or else unload it. Only next to pens.
    pub fn cart_job(&self) -> Option<bool> {
        let slot = self.cart_bay()?;
        let cart = self.cart()?;
        let piles = self.vessel(slot).map_or(&self.piles, |o| &o.piles);
        let stored = piles.iter().flat_map(|p| p.cubes.iter().flatten());
        let any = stored.filter(|s| wanted(slot, &s.item)).count() > 0;
        // Home to the buyer, that is the way it goes. Crates come off in the ship before
        // scrap goes on, as long as there is a place for them.
        let crates = || cart.load.iter().any(Item::crated);
        let full = || self.pens_full(slot);
        let more = cart.load.is_empty() || slot == 0 && (!crates() || full());
        let load = any && cart.load.len() < Cart::room() && more;
        (load || !cart.load.is_empty()).then_some(load)
    }
    /// Whether every pen of a ship is full.
    fn pens_full(&self, slot: usize) -> bool {
        let piles = self.vessel(slot).map_or(&self.piles, |o| &o.piles);
        let mut pens = piles.iter().filter(|p| !p.outlet());
        pens.all(|p| (0..p.cubes.len()).all(|i| p.next(i) != Some(i)))
    }
    /// Load the cart from the pens around it, or unload it into them.
    pub(crate) fn work_cart(&mut self) {
        let Some(load) = self.cart_job() else {
            return self.notify("TAKE THE CART TO CUBES IN A HANGAR");
        };
        let cart = &mut self.job.as_mut().unwrap().cart;
        if cart.work.take().is_some() {
            return self.notify("STOPPED");
        }
        cart.work = Some((load, 0.));
        self.notify(match load {
            true => "LOADING THE CART",
            false => "UNLOADING THE CART",
        });
    }
    /// Cubes go on or off one after another.
    pub(crate) fn step_cart(&mut self) {
        let Some((load, wait)) = self.cart().and_then(|c| c.work) else {
            return;
        };
        let cart = &mut self.job.as_mut().unwrap().cart;
        cart.work = Some((load, wait - DT));
        if wait > 0. {
            return;
        }
        let n = cart.load.len();
        let slot = self.cart_bay();
        let done = slot.is_none_or(|slot| {
            if load {
                let next = if n < Cart::room() {
                    self.aboard(slot, |s| s.next_cube(slot))
                } else {
                    None
                };
                let Some(item) = next else { return true };
                let cells = place(n, Some(item.kind));
                let cart = &mut self.job.as_mut().unwrap().cart;
                cart.load.push(item);
                let id = cart.id.expect("a cart");
                self.debris.mend(id, SIZE, &cells);
                return false;
            }
            let free = n > 0 && self.aboard(slot, |s| s.free_pen(s.cart_hold()).is_some());
            if !free {
                return true;
            }
            let cart = &mut self.job.as_mut().unwrap().cart;
            let (item, id) = (cart.load.pop().expect("a cube"), cart.id.expect("a cart"));
            self.debris.mend(id, SIZE, &place(n - 1, None));
            self.aboard(slot, |s| {
                if let Some((pile, i)) = s.free_pen(s.cart_hold()) {
                    s.place_item(pile, i, item);
                }
            });
            false
        });
        let cart = &mut self.job.as_mut().unwrap().cart;
        cart.work = (!done).then_some((load, PACE));
        if done {
            let n = cart.load.len();
            let text = match (load, n) {
                (true, _) => format!("LOADED   /   {n} OF {} ON THE CART", Cart::room()),
                (_, 0) => "UNLOADED".to_owned(),
                _ => format!("NO MORE ROOM IN THE PENS   /   {n} STILL ON THE CART"),
            };
            self.each_crew(|s| s.notify(text.clone()));
        }
    }
    /// Take a cube from the top of a stack in this ship. While there are crates to fetch
    /// at the station, scrap that is to be sold stays.
    fn next_cube(&mut self, slot: usize) -> Option<Item> {
        let mut stored = self.piles.iter().flat_map(|p| p.cubes.iter().flatten());
        let crates = slot == 1 && (stored.any(|s| s.item.crated()) || self.cart().is_some_and(|c| c.load.iter().any(Item::crated)));
        let hold = self.cart_hold();
        let near = |p: &crate::press::Pile| hold.is_none_or(|(_, (a, z))| {
            let c = p.middle(0);
            c.cmpge(a.as_vec3()).all() && c.cmple(z.as_vec3() + 1.).all()
        });
        let (pile, i) = self.piles.iter().enumerate().filter(|(_, p)| near(p)).find_map(|(k, p)| {
            let tops = (0..p.cubes.len()).filter(|i| p.top(*i) == Some(*i));
            let good = |i: &usize| {
                let s = p.cubes[*i].as_ref();
                s.is_some_and(|s| wanted(slot, &s.item) && (!crates || s.item.worth.is_none()))
            };
            Some((k, tops.into_iter().find(good)?))
        })?;
        let item = self.take_stored(pile, i);
        self.survey();
        item
    }
    /// The next free place in the pens of this ship, the nearest to something in a
    /// hold if there is one.
    pub(crate) fn free_pen(&self, near: Option<(Vec3, (IVec3, IVec3))>) -> Option<(usize, usize)> {
        let pens = self.piles.iter().enumerate().filter(|(_, p)| !p.outlet());
        let middle = |p: &crate::press::Pile, i: usize| {
            let (a, b) = p.place(i);
            (a + b + 1).as_vec3() * 0.5
        };
        let mut all: Vec<(f32, usize, usize)> = pens
            .flat_map(|(k, p)| {
                let free = (0..p.cubes.len()).filter(|i| p.next(*i) == Some(*i));
                free.map(move |i| (k, i, middle(p, i)))
            })
            .filter_map(|(k, i, c)| {
                let Some((at, (lo, hi))) = near else {
                    return Some((0., k, i));
                };
                let inside = c.cmpge(lo.as_vec3()).all() && c.cmple(hi.as_vec3() + 1.).all();
                inside.then(|| (c.distance(at), k, i))
            })
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter()
            .map(|a| (a.1, a.2))
            .find(|(k, i)| self.vacant(self.piles[*k].place(*i)))
    }
    /// Magnets take loose things that come into a hold of this ship. Crates and whatever
    /// sells go on a stack, and the rest comes to a stop.
    pub(crate) fn step_catch(&mut self) {
        if self.derelict || self.items.iter().all(|i| i.slot.is_some()) {
            return;
        }
        let holds: Vec<(IVec3, IVec3)> = (self.ship.pods.iter())
            .filter(|p| p.connected && (p.terminal || p.bounds.is_none()))
            .filter_map(|p| p.hold)
            .collect();
        let mut held = [self.carry, None];
        held[1] = self.mate_aboard().and_then(|m| m.carry);
        let arm = self.arm.as_ref().and_then(|a| a.hold).map(|h| h.what);
        let mut home = Vec::new();
        for i in 0..self.items.len() {
            let item = &self.items[i];
            let (at, half) = (item.pos, item.half());
            let hold = holds.iter().find(|(lo, hi)| {
                at.cmpge(lo.as_vec3() - half).all() && at.cmple(hi.as_vec3() + half + 1.).all()
            });
            let busy = held.contains(&Some(i)) || arm == Some(crate::arm::Held::Item(item.id));
            let Some(hold) = hold.filter(|_| !busy && item.slot.is_none()) else {
                self.items[i].caught = 0.;
                continue;
            };
            let sells = (item.worth.is_some() || item.crated()) && item.spec().width <= CUBE;
            let goal = sells.then(|| self.free_pen(Some((at, *hold)))).flatten();
            let to = goal.map(|(k, n)| {
                let (a, b) = self.piles[k].place(n);
                (a + b + 1).as_vec3() * 0.5 - at
            });
            let item = &mut self.items[i];
            item.caught += DT;
            let want = to.map_or(Vec3::ZERO, |to| (to * 4.).clamp_length_max(HASTE));
            item.velocity += (want - item.velocity) * GRIP * DT;
            item.spin *= 1. - 3. * DT;
            if to.is_some_and(|to| to.length() < NEAR || item.caught > TIRED) {
                home.push(item.id);
            }
        }
        for id in home {
            let Some(i) = self.items.iter().position(|i| i.id == id) else {
                continue;
            };
            let at = self.items[i].pos;
            let hold = holds.iter().find(|(lo, hi)| {
                let c = at.clamp(lo.as_vec3(), hi.as_vec3() + 1.);
                c.distance(at) < CUBE as f32
            });
            // Something else may have come to the same place first.
            let free = hold.and_then(|h| self.free_pen(Some((at, *h))));
            if let Some((pile, n)) = free {
                let item = self.remove_item(i);
                self.place_item(pile, n, item);
            }
        }
    }
    /// Loose things that leave this ship and come up against another one belong to
    /// that from then on, so that its walls stop them.
    pub(crate) fn pass_items(&mut self) {
        let links = self.links();
        if links.is_empty() || self.items.iter().all(|i| i.slot.is_some()) {
            return;
        }
        let mut held = [self.carry, None];
        held[1] = self.mate_aboard().and_then(|m| m.carry);
        let held: Vec<u32> = held.iter().flatten().map(|i| self.items[*i].id).collect();
        let arm = self.arm.as_ref().and_then(|a| a.hold).map(|h| h.what);
        let mut out = Vec::new();
        for i in &self.items {
            let busy = held.contains(&i.id) || arm == Some(crate::arm::Held::Item(i.id));
            if busy || i.slot.is_some() || self.ship.tile_pod(i.pos).is_some() {
                continue;
            }
            let space = self.global(i.pos);
            let speed = self.drift(space) + self.flight.attitude * i.velocity * 0.05;
            for ((_, link), o) in links.iter().zip(self.others()) {
                let g = &o.flight;
                let theirs = g.velocity + g.omega.cross(space - g.pos);
                let velocity = g.attitude.inverse() * (speed - theirs) * 20.;
                let pos = link.point(i.pos);
                // As soon as its front reaches them.
                let front = pos + velocity.normalize_or_zero() * (i.half() + 2.);
                if [pos, front].iter().any(|p| o.ship.tile_pod(*p).is_some()) {
                    out.push((i.id, o.slot, link.turn, pos, velocity));
                    break;
                }
            }
        }
        for (id, slot, turn, pos, velocity) in out {
            let i = self.items.iter().position(|i| i.id == id).expect("an item");
            let mut item = self.remove_item(i);
            (item.pos, item.velocity) = (pos, velocity);
            item.rotation = (turn * item.rotation).normalize();
            item.spin = turn * item.spin;
            let mut all = self.others_mut();
            let there = all.find(|o| o.slot == slot).expect("just found");
            there.items.push(item);
        }
    }
    /// What is on the cart if that is in a hold of the ship in this slot.
    pub(crate) fn carted(&self, slot: usize) -> &[Item] {
        let here = self.cart_bay() == Some(slot);
        self.cart().filter(|_| here).map_or(&[], |c| &c.load)
    }
    /// The same if it is in a hold of the station of this kind.
    pub(crate) fn carted_in(&self, kind: &str) -> &[Item] {
        let load = self.carted(1);
        let ship = if self.slot == 1 { Some((&self.ship, &self.flight)) } else { self.vessel(1).map(|o| (&o.ship, &o.flight)) };
        let at = self.cart().and_then(|c| self.debris.find(c.id?)).map(|i| &self.debris.bodies[i]);
        let here = ship.zip(at).is_some_and(|((ship, f), b)| ship.in_hold(kind, b.relative(f).0));
        if here { load } else { &[] }
    }
    /// The hold of this ship that the cart is in, and where, so that at a station the
    /// pens of the other bays are left alone.
    fn cart_hold(&self) -> Option<(Vec3, (IVec3, IVec3))> {
        let b = &self.debris.bodies[self.debris.find(self.cart()?.id?)?];
        let c = b.relative(&self.flight).0;
        let mut holds = self.ship.pods.iter().filter_map(|p| p.hold);
        let hold = holds.find(|(a, z)| c.cmpge(a.as_vec3()).all() && c.cmple(z.as_vec3() + 1.).all())?;
        (self.slot == 1).then_some((c, hold))
    }
    /// A few words about the cart.
    pub(crate) fn cart_tag(&self) -> String {
        let load = self.cart().map_or(&[][..], |c| &c.load);
        let worth: f32 = load
            .iter()
            .filter_map(|i| Some(self.price(i.worth.as_ref()?)))
            .fold(0., |a, b| a + b);
        format!("CART   {} OF {}   {worth:.0} CR", load.len(), Cart::room())
    }
}
/// From the crew's ship only what sells. At the station anything.
fn wanted(slot: usize, item: &Item) -> bool {
    slot == 1 || item.worth.is_some()
}
