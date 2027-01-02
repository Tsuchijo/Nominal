//! Loose objects aboard. They live in the ship's frame, so thrust sends
//! anything unsecured drifting the other way.
use crate::{
    flight::Motion,
    modules::{catalog, slot_half, ItemSpec, Size, Stat},
    sim::{Mode, Sim, Tool, DT},
    Volume,
};
use glam::{IVec3, Quat, Vec3};
/// Arm's length, in cells.
const REACH: f32 = 50.;
/// Seconds for a case to get from a shelf to a gun.
pub const HOIST: f32 = 4.;
#[derive(Clone)]
pub struct Item {
    /// Tells the sensors which one this is.
    pub id: u32,
    pub kind: usize,
    pub pos: Vec3,
    /// Cells per second relative to the ship.
    pub velocity: Vec3,
    pub rotation: Quat,
    pub spin: Vec3,
    pub slot: Option<usize>,
    /// What is left in a sprayer or a tank, or of a hull plate. None is full.
    pub fill: Option<u32>,
    /// Wire left in a repair tool.
    pub wire: Option<u32>,
    /// What a cube of scrap or a crate of parts would fetch.
    pub worth: Option<crate::salvage::Worth>,
    /// What is in a crate.
    pub pack: Vec<Item>,
    /// Seconds that the magnets of a hold have had it.
    pub(crate) caught: f32,
    /// Seconds that it has been adrift with nobody at it.
    pub(crate) lying: f32,
}
impl Item {
    /// At rest and unsecured.
    pub fn new(kind: usize, pos: Vec3) -> Self {
        Self::numbered(crate::track::serial(), kind, pos)
    }
    fn numbered(id: u32, kind: usize, pos: Vec3) -> Self {
        Self {
            id,
            kind,
            pos,
            velocity: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            spin: Vec3::ZERO,
            slot: None,
            fill: None,
            wire: None,
            worth: None,
            pack: Vec::new(),
            caught: 0.,
            lying: 0.,
        }
    }
    /// Rest on the tray of slot `i` rather than hang in the middle of it.
    pub fn secure(&mut self, i: usize, slot: &Slot) {
        let held = slot.only.map(|o| o.1);
        let gap = slot_half(slot.size) as f32 + 0.5 - self.half();
        self.slot = Some(i);
        self.pos = slot.pos - slot.up.as_vec3() * if held.is_some() { 0. } else { gap };
        self.velocity = Vec3::ZERO;
        self.spin = Vec3::ZERO;
        self.rotation = held.unwrap_or_else(|| self.lie(slot));
    }
    /// How something with a model of its own lies in a slot. Boxes are straight.
    fn lie(&self, slot: &Slot) -> Quat {
        let spec = self.spec();
        if crate::arms::model(spec, true).is_none() {
            return Quat::IDENTITY;
        }
        let stands = spec.foam || spec.tool == Some(Tool::Extinguisher);
        if stands && slot.up.y != 0 {
            return Quat::IDENTITY;
        }
        // Too long to lie straight.
        let tilt = if spec.tool == Some(Tool::Shotgun) { 0.75 } else { 0. };
        slot.pose * Quat::from_rotation_x(tilt)
    }
    /// Whether it is in a slot between others, rather than on a hook or bracket.
    pub fn boxed(&self, slots: &[Slot]) -> bool {
        self.slot.and_then(|i| slots.get(i)).is_some_and(|s| s.only.is_none())
    }
    /// How far to each side of its middle one can point at it.
    fn reach(&self, slots: &[Slot]) -> Vec3 {
        let long = self.spec().tool == Some(Tool::Shotgun) && self.slot.is_some() && !self.boxed(slots);
        match crate::arms::model(self.spec(), false).filter(|_| long) {
            Some((size, _, fine)) => (self.rotation * (size.as_vec3() * 0.5 / fine)).abs().max(Vec3::splat(1.5)),
            None => Vec3::splat(self.half()),
        }
    }
    /// The middle of what is drawn. Models are flatter than their box, and lie on the
    /// tray all the same.
    pub fn seen(&self, slots: &[Slot]) -> Vec3 {
        let slot = self.slot.and_then(|i| slots.get(i)).filter(|s| s.only.is_none());
        let (Some(slot), Some((size, _, fine))) = (slot, crate::arms::model(self.spec(), true)) else {
            return self.pos;
        };
        let up = slot.up.as_vec3();
        let half = (self.rotation.inverse() * up).abs().dot(size.as_vec3()) * 0.5 / fine;
        self.pos - up * (self.half() - half)
    }
    /// The corners of the space that what is drawn takes up, whichever way it is turned.
    pub fn space(&self, slots: &[Slot]) -> (Vec3, Vec3) {
        let half = match crate::arms::model(self.spec(), self.boxed(slots)) {
            Some((size, _, fine)) => size.as_vec3() * 0.5 / fine,
            None => Vec3::splat(self.half()),
        };
        let turn = glam::Mat3::from_quat(self.rotation);
        let far = turn.x_axis.abs() * half.x + turn.y_axis.abs() * half.y + turn.z_axis.abs() * half.z + 0.3;
        let at = self.seen(slots);
        (at - far, at + far)
    }
    pub fn spec(&self) -> &'static ItemSpec {
        &catalog().items[self.kind]
    }
    pub fn mass(&self) -> f32 {
        let worth = self.worth.as_ref();
        let inside: f32 = self.pack.iter().map(Item::mass).sum();
        worth.map_or(self.spec().mass, |w| w.tonnes) + inside
    }
    /// Whether it goes up when something goes through it: cases for guns, and charges.
    pub(crate) fn volatile(&self) -> bool {
        let s = self.spec();
        !s.feeds.is_empty() || s.charge
    }
    pub fn half(&self) -> f32 {
        self.spec().width as f32 * 0.5
    }
    /// From its middle to where hands hold it.
    pub fn girth(&self) -> f32 {
        crate::arms::model(self.spec(), false).map_or(self.half(), |(size, _, fine)| size.x as f32 * 0.5 / fine)
    }
}
/// A place to secure one item.
#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub pos: Vec3,
    pub size: Size,
    /// Tray cell. Without it there is nothing to hold on to.
    pub root: IVec3,
    pub up: IVec3,
    /// A bracket for one kind of item, and how that hangs there.
    pub only: Option<(usize, Quat)>,
    /// How a tool lies there, with its side to whoever stands in front.
    pub pose: Quat,
}
impl Slot {
    /// Whether an item of a kind goes here.
    pub fn takes(&self, kind: usize) -> bool {
        let size = catalog().items[kind].size;
        self.only.map_or(self.size >= size, |o| o.0 == kind)
    }
}
/// Where something would be secured.
pub enum Place {
    /// As it would lie in a slot.
    Slot(Item),
    /// The corners of the space it would fill.
    Space(Vec3, Vec3),
}
/// What a click would do with the item in hand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Offer {
    Stow(usize),
    /// Onto a pile, at one of its places.
    Stack(usize, usize),
    Load(usize),
    Refill,
    /// A plate or the like, onto the back.
    Wear,
    /// Emergency life support onto a power port, and a new tank for one.
    Fit(usize),
    Swap(usize),
    /// Metal or ice into a crafter.
    Feed(usize),
    /// Ice, for the refinery.
    Melt,
    /// Scrap into the station of the repair bots.
    Scrap,
    /// Into the drone ahead.
    Drone(usize),
    Rewire,
    /// Rounds for a hand weapon.
    Rearm,
    /// Patch up a wound, and put on an oxygen pack.
    Heal,
    Breathe,
    /// Stick a charge to the wall ahead.
    Plant,
    /// Board up a doorway.
    Seal,
    /// An arm or a leg, which the surgeon puts on.
    Graft(crate::body::Part),
    /// Into the crate ahead.
    Pack(crate::parcel::Spot),
    LetGo,
}
/// Whether the leading face of a box at `p` would touch the hull.
pub(crate) fn bump(v: &Volume, p: Vec3, half: f32, axis: usize, forward: bool) -> bool {
    let mut lo = (p - half + 0.05).floor().as_ivec3();
    let mut hi = (p + half - 0.05).floor().as_ivec3();
    if forward {
        lo[axis] = hi[axis]
    } else {
        hi[axis] = lo[axis]
    }
    v.any(lo, hi)
}
impl Sim {
    /// Loose item under the crosshair, within reach and not behind the hull.
    pub fn aimed_item(&self) -> Option<usize> {
        self.aimed_past(None)
    }
    /// The space around the item that hands would take, or that the tool in hand would be
    /// changed for, and which one it is unless it is on a stack.
    pub fn item_box(&self) -> Option<(Vec3, Vec3, Option<usize>)> {
        if self.mode != Mode::Suit || self.carry.is_some() || self.grab.is_some() {
            return None;
        }
        let i = match self.tool {
            Tool::Hands => self.aimed_item(),
            _ => self.trade_ahead(),
        };
        let Some((i, item)) = i.map(|i| (i, &self.items[i])) else {
            let (pile, i) = self.aimed_stored().filter(|_| self.tool == Tool::Hands)?;
            let (lo, hi) = self.piles[pile].place(i);
            return Some((lo.as_vec3(), (hi + 1).as_vec3(), None));
        };
        let (lo, hi) = item.space(&self.slots);
        Some((lo, hi, Some(i)))
    }
    /// Where what they hold would be secured: in the slot or on the stack in view, or on a
    /// power port. What is on the back counts with empty hands.
    pub fn place_ahead(&self) -> Option<Place> {
        if self.mode != Mode::Suit || self.grab.is_some() {
            return None;
        }
        let socket = |p: usize| self.unit_space(p).map(|(lo, hi)| Place::Space(lo, hi));
        let stack = |pile: usize, at: usize| {
            let (lo, hi) = self.piles[pile].place(at);
            Place::Space(lo.as_vec3(), (hi + 1).as_vec3())
        };
        let hands = self.tool == Tool::Hands;
        if let Some(c) = self.carry.filter(|_| hands) {
            let kind = self.items.get(c)?.kind;
            return match self.offer()? {
                Offer::Stow(s) => Some(Place::Slot(self.ghost(kind, s))),
                Offer::Stack(pile, at) => Some(stack(pile, at)),
                Offer::Fit(p) => socket(p),
                _ => None,
            };
        }
        let kind = match self.tool {
            Tool::Hands => self.back?.kind,
            t => catalog().items.iter().position(|i| i.tool == Some(t))?,
        };
        if let Some(p) = self.free_socket().filter(|_| hands && catalog().items[kind].ported()) {
            return socket(p);
        }
        // Those come first.
        if self.aimed_item().is_some() || self.crate_for(kind).is_some() || hands && self.aimed_stored().is_some() {
            return None;
        }
        let slot = self.free_slot(kind);
        if slot.is_none_or(|s| !self.through(s)) && catalog().items[kind].width <= crate::press::CUBE {
            if let Some((pile, at)) = self.stack_ahead().filter(|(p, at)| self.vacant(self.piles[*p].place(*at))) {
                return Some(stack(pile, at));
            }
        }
        slot.map(|s| Place::Slot(self.ghost(kind, s)))
    }
    /// One of a kind as it would lie in a slot, only to look at. It takes no number, since
    /// those have to stay the same on both computers.
    fn ghost(&self, kind: usize, slot: usize) -> Item {
        let mut item = Item::numbered(0, kind, Vec3::ZERO);
        item.secure(slot, &self.slots[slot]);
        item
    }
    /// The same, except for one of them.
    pub(crate) fn aimed_past(&self, not: Option<usize>) -> Option<usize> {
        let d = self.basis()[0];
        let wall = self
            .hull
            .pick(self.pos, d)
            .map_or(REACH, |h| h.distance(self.pos));
        let inv = d.map(|v| 1. / if v.abs() < 1e-6 { 1e-6 } else { v });
        self.items
            .iter()
            .enumerate()
            .filter(|(i, _)| Some(*i) != not)
            .filter_map(|(i, item)| {
                let to = item.pos - self.pos;
                let reach = item.reach(&self.slots);
                let (a, b) = ((to - reach) * inv, (to + reach) * inv);
                let near = a.min(b).max_element();
                (near < a.max(b).min_element() && near > 0. && near < wall + 1.)
                    .then_some((i, near))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    /// Every ship leaves port with one of each tool. If its rooms do not come with
    /// them, they go in free lockers, or else drift where the crew wakes up.
    pub(crate) fn outfit(&mut self) {
        for (kind, spec) in catalog().items.iter().enumerate() {
            let have = self.items.iter().filter(|i| i.kind == kind).count();
            let want = spec.issue.max(spec.tool.is_some() as usize);
            for _ in have..want {
                let mut item = Item::new(kind, self.pos + Vec3::Y * 6.);
                let used: Vec<usize> = self.items.iter().filter_map(|i| i.slot).collect();
                // On its own hook or bracket if there is one.
                let slots = self.slots.iter().enumerate();
                let free = slots.filter(|(i, s)| s.size == spec.size && s.takes(kind) && !used.contains(i));
                if let Some((i, s)) = free.min_by_key(|(_, s)| s.only.is_none())
                {
                    item.secure(i, s);
                }
                self.items.push(item);
            }
        }
    }
    /// Empty storage slot in view that takes this size.
    pub fn free_slot(&self, kind: usize) -> Option<usize> {
        let d = self.basis()[0];
        let used: Vec<usize> = self.items.iter().filter_map(|i| i.slot).collect();
        self.slots
            .iter()
            .enumerate()
            .filter(|(i, s)| {
                s.takes(kind) && !used.contains(i) && !matches!(self.hull.get(s.root), 0 | 14)
            })
            .filter_map(|(i, s)| {
                let to = s.pos - self.pos;
                let along = to.dot(d);
                let off = (to - d * along).length();
                (along > 0. && to.length() < REACH + 14. && off < slot_half(s.size) as f32 + 3.)
                    .then_some((i, off + to.length() * 0.1))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }
    /// Whether the view passes through a storage slot before it meets a wall.
    pub(crate) fn through(&self, slot: usize) -> bool {
        let s = &self.slots[slot];
        let d = self.basis()[0];
        let half = slot_half(s.size) as f32 + 0.5;
        let inv = d.map(|v| 1. / if v.abs() < 1e-6 { 1e-6 } else { v });
        let to = s.pos - self.pos;
        let (a, b) = ((to - half) * inv, (to + half) * inv);
        let near = a.min(b).max_element();
        let wall = self.hull.pick(self.pos, d);
        near < a.max(b).min_element() && wall.is_none_or(|h| near < h.distance(self.pos))
    }
    /// Where the item in hand would go.
    pub fn offer(&self) -> Option<Offer> {
        let item = &self.items[self.carry?];
        // A port takes what fits its weapon, and only while someone aims at it.
        let port = self.aimed_port().map(|g| (g, &self.ship.pods[g]));
        if let Some((g, p)) = port {
            let room = p.rounds < p.stats.get(Stat::Rounds).floor();
            if item.spec().feeds.contains(&p.system) && p.terminal && room {
                return Some(Offer::Load(g));
            }
        }
        if let Some(p) = self.graftable(item.spec()) {
            return Some(Offer::Graft(p));
        }
        if let Some(p) = self.free_socket().filter(|_| item.spec().ported()) {
            return Some(Offer::Fit(p));
        }
        if let Some(u) = self.aimed_unit().filter(|u| self.units[*u].takes(item.spec())) {
            return Some(Offer::Swap(u));
        }
        if item.spec().seal {
            let door = self.aimed_doorway();
            if door.is_some_and(|h| self.sealable(h).is_ok()) {
                return Some(Offer::Seal);
            }
        }
        if let Some(k) = self.crafter_wants(item) {
            return Some(Offer::Feed(k));
        }
        if self.refinery_wants(item) {
            return Some(Offer::Melt);
        }
        if self.station_wants(item) {
            return Some(Offer::Scrap);
        }
        if let Some(k) = self.drone_wants(item.spec()) {
            return Some(Offer::Drone(k));
        }
        if let Some(at) = self.crate_for(item.kind) {
            return Some(Offer::Pack(at));
        }
        // Racks may hang right over a pen. The view has to pass through a slot for
        // it to come first.
        let slot = self.free_slot(item.kind);
        if let Some(i) = slot.filter(|i| self.through(*i)) {
            return Some(Offer::Stow(i));
        }
        if item.spec().width <= crate::press::CUBE {
            if let Some((pile, at)) = self.stack_ahead() {
                return Some(Offer::Stack(pile, at));
            }
        }
        if let Some(i) = slot {
            return Some(Offer::Stow(i));
        }
        // Weapons in this room, or mounted outside it.
        if let Some(room) = self.bay() {
            let mut pods = self.ship.pods.iter().enumerate();
            let gun = pods.position(|(i, p)| {
                (i == room || p.host == Some(room))
                    && p.mount.port.is_none()
                    && item.spec().feeds.contains(&p.system)
                    && p.terminal
                    && p.rounds < p.stats.get(Stat::Rounds).floor()
            });
            if let Some(g) = gun {
                return Some(Offer::Load(g));
            }
        }
        if item.spec().foam && self.has(Tool::Foam) && self.foam.left < crate::foam::FULL {
            return Some(Offer::Refill);
        }
        if self.fits_back(item.spec()) {
            return Some(Offer::Wear);
        }
        let short = self.weld.wire_use > 0 && self.weld.wire < crate::weld::SPOOL;
        if item.spec().wire && self.has(Tool::Weld) && short {
            return Some(Offer::Rewire);
        }
        if item.spec().arms && self.short_of_rounds() {
            return Some(Offer::Rearm);
        }
        if item.spec().heals && self.patient().is_some() {
            return Some(Offer::Heal);
        }
        if item.spec().oxygen && !self.synth() && self.crew.mask < crate::arms::PACK * 0.5 {
            return Some(Offer::Breathe);
        }
        if item.spec().charge && self.aimed_wall().is_some() {
            return Some(Offer::Plant);
        }
        Some(Offer::LetGo)
    }
    /// Weapon whose loading port is under the crosshair and within reach.
    pub fn aimed_port(&self) -> Option<usize> {
        if self.mode != Mode::Suit {
            return None;
        }
        let hit = self.hull.pick(self.pos, self.basis()[0])?;
        if self.pos.distance(hit) > REACH + 14. {
            return None;
        }
        self.ship.pods.iter().position(|p| {
            let port = p.mount.port;
            port.is_some_and(|(a, b)| {
                hit.cmpge(a.as_vec3() - 2.).all() && hit.cmple(b.as_vec3() + 3.).all()
            })
        })
    }
    /// Take, stow, load or let go. False when there is nothing to handle.
    pub fn handle(&mut self) -> bool {
        if self.mode != Mode::Suit || self.tool != Tool::Hands {
            return false;
        }
        if self.maimed() {
            return true;
        }
        let Some(offer) = self.offer() else {
            let Some(i) = self.aimed_item() else {
                if let Some(u) = self.aimed_unit() {
                    self.take_unit(u);
                    return true;
                }
                return self.unstack() || self.next_product();
            };
            self.pick_up(i);
            return true;
        };
        let i = self.carry.take().unwrap();
        match offer {
            Offer::Stow(s) => {
                let slot = self.slots[s];
                let item = &mut self.items[i];
                item.secure(s, &slot);
                self.notify("SECURED");
            }
            Offer::Stack(pile, at) => self.stack(i, pile, at),
            Offer::Load(g) => {
                let case = self.remove_item(i);
                self.load(g, case.spec());
            }
            Offer::Refill => {
                if !self.top_up_foam(i) {
                    self.carry = Some(i);
                }
            }
            Offer::Wear => self.wear(i),
            Offer::Graft(p) => self.graft(i, p),
            Offer::Fit(p) => {
                let kind = self.items[i].kind;
                let most = crate::pack::full(self.items[i].spec()).unwrap_or(0);
                let left = self.items[i].fill.unwrap_or(most) as f32;
                if self.fit_unit(p, kind, left) {
                    self.remove_item(i);
                } else {
                    self.carry = Some(i);
                }
            }
            Offer::Swap(u) => self.swap_tank(u, i),
            Offer::Feed(k) => self.feed(i, k),
            Offer::Melt => self.feed_refinery(i),
            Offer::Scrap => self.feed_station(i),
            Offer::Drone(k) => {
                let item = self.remove_item(i);
                self.supply_drone(k, &item);
            }
            Offer::Rewire => {
                self.remove_item(i);
                self.weld.wire = crate::weld::SPOOL;
                self.notify("WIRE RESTOCKED");
            }
            Offer::Rearm => {
                self.remove_item(i);
                self.restock_arms();
                self.notify("ROUNDS TAKEN");
            }
            Offer::Heal => {
                self.remove_item(i);
                self.patch_up();
            }
            Offer::Breathe => {
                self.remove_item(i);
                self.crew.mask = crate::arms::PACK;
                self.notify("EMERGENCY OXYGEN ON   /   NO HELP IN OPEN SPACE");
            }
            Offer::Plant => {
                self.remove_item(i);
                self.plant();
            }
            Offer::Seal => {
                // It stays in hand until the work is done.
                self.carry = Some(i);
                self.seal();
            }
            Offer::Pack(at) => {
                let item = self.remove_item(i);
                self.notify(format!("{}   /   IN THE CRATE", item.spec().name));
                self.put_in(at, item);
            }
            Offer::LetGo => {
                let push = self.basis()[0] * 8.;
                let item = &mut self.items[i];
                item.velocity = self.velocity + push;
                item.spin = Vec3::new(0.3, 0.2, -0.25);
            }
        }
        true
    }
    /// Take item `i`: onto the belt or the back if it goes there, and else in hand.
    pub(crate) fn pick_up(&mut self, i: usize) {
        if let Some(m) = self.mate_aboard().filter(|m| m.carry == Some(i)) {
            // Snatched.
            m.carry = None;
        }
        if let Some(t) = self.items[i].spec().tool {
            return self.take_tool(i, t);
        }
        if self.fits_back(self.items[i].spec()) {
            return self.wear(i);
        }
        // Anything else to wear is in hand first, to choose between the two.
        if self.items[i].spec().gear.is_some() && self.gear.is_none() {
            return self.put_on(i);
        }
        self.items[i].slot = None;
        self.carry = Some(i);
        self.notify(self.items[i].spec().name.as_str());
    }
    pub(crate) fn load(&mut self, gun: usize, case: &ItemSpec) {
        let p = &mut self.ship.pods[gun];
        let most = p.stats.get(Stat::Rounds).floor();
        p.rounds = case.rounds.map_or(most, |n| (p.rounds + n).min(most));
        p.loading = 0.;
        let name = p.spec.name;
        self.notify(format!("{name} LOADED"));
    }
    /// Cases that fit a weapon, on any shelf on the same trunk.
    pub fn reserve(&self, gun: usize) -> impl Iterator<Item = usize> + '_ {
        let system = self.ship.pods[gun].system;
        self.items.iter().enumerate().filter_map(move |(i, item)| {
            let place = self.slots[item.slot?].pos;
            let fits = item.spec().feeds.contains(&system);
            let room = self.ship.tile_pod(place).filter(|_| fits)?;
            self.ship.pods[room].connected.then_some(i)
        })
    }
    /// Whether a weapon has room for a case, without wasting much of it.
    pub(crate) fn takes(&self, gun: usize, case: &ItemSpec) -> bool {
        let p = &self.ship.pods[gun];
        let most = p.stats.get(Stat::Rounds).floor();
        case.feeds.contains(&p.system)
            && match case.rounds {
                Some(n) => p.rounds + n <= most,
                // Turrets must not run dry in a fight.
                None if p.system == crate::modules::System::PointDefense => p.rounds <= most * 0.5,
                None => p.rounds <= most * 0.25,
            }
    }
    /// Hoists bring cases from the shelves to the guns of old ships, which have a room of
    /// their own or none at all. All others are loaded by hand.
    pub(crate) fn supply(&mut self) {
        for g in 0..self.ship.pods.len() {
            let p = &self.ship.pods[g];
            let most = p.stats.get(Stat::Rounds).floor();
            if p.host.is_some() && !p.mount.hoist || most < 1. || p.rounds >= most || !p.connected || !p.terminal {
                continue;
            }
            // A full case tops up a gun that is nearly out.
            let case = self.reserve(g).find(|&i| self.takes(g, self.items[i].spec()));
            let Some(i) = case else {
                self.ship.pods[g].loading = 0.;
                continue;
            };
            self.ship.pods[g].loading += DT;
            if self.ship.pods[g].loading < HOIST {
                continue;
            }
            let case = self.remove_item(i);
            self.load(g, case.spec());
        }
    }
    /// Take an item off the ship. The last one gets its number, so whoever was
    /// holding either must hear of it.
    pub(crate) fn remove_item(&mut self, i: usize) -> Item {
        let item = self.items.swap_remove(i);
        let last = self.items.len();
        let fix = |c: &mut Option<usize>| {
            if *c == Some(i) {
                *c = None
            } else if *c == Some(last) {
                *c = Some(i)
            }
        };
        fix(&mut self.carry);
        if let Some(m) = self.mate_aboard() {
            fix(&mut m.carry);
        }
        // Whoever is in front may have traded places with one of these.
        let slot = self.slot;
        for f in self.foes.iter_mut().filter(|f| f.person.slot == slot) {
            fix(&mut f.person.carry);
        }
        item
    }
    pub fn step_items(&mut self, ship: &Motion) {
        // Item, eye and direction of view of everyone with something in hand.
        let mut hands: [Option<(usize, Vec3, Vec3)>; 2] = [None; 2];
        let mut n = 0;
        self.all_aboard(|s| {
            if s.tool != Tool::Hands {
                s.carry = None;
            }
            hands[n] = s.carry.map(|i| (i, s.pos, s.basis()[0]));
            n += 1;
        });
        let crowd: Vec<Vec3> = self.crowd().collect();
        let tube = self.tube();
        let mut knocks = Vec::new();
        for i in 0..self.items.len() {
            let held = hands.iter().flatten().find(|h| h.0 == i);
            let item = &mut self.items[i];
            if let Some(s) = item.slot {
                if matches!(self.hull.get(self.slots[s].root), 0 | 14) {
                    item.slot = None;
                    item.spin = Vec3::new(0.1, 0.3, 0.2);
                }
                continue;
            }
            let half = item.half();
            let mut travel;
            if let Some((_, eye, ahead)) = held {
                let goal = *eye + *ahead * (half * 1.5 + 13.);
                item.velocity = ((goal - item.pos) * 9.).clamp_length_max(150.);
                travel = item.velocity * DT;
                item.rotation = item.rotation.slerp(Quat::IDENTITY, 0.1);
            } else {
                if self.ship.tile_pod(item.pos).is_some() {
                    // Cabin air turns with the ship and slows things down.
                    item.velocity *= 1. - 0.08 * DT;
                }
                for p in &crowd {
                    let away = item.pos - *p;
                    if away.length() < half + 6. {
                        item.velocity += away.normalize_or_zero() * 90. * DT;
                    }
                }
                item.spin = ship.turn() * item.spin;
                item.rotation =
                    (Quat::from_scaled_axis(item.spin * DT) * ship.turn() * item.rotation)
                        .normalize();
                (travel, item.velocity) =
                    ship.carry(item.pos - self.flight.pivot, item.velocity, DT);
            }
            if item.velocity.length_squared() < 0.01 && travel.length_squared() < 1e-4 {
                continue;
            }
            // Most of the time there is nothing in the way, and in space it may go far.
            let end = item.pos + travel;
            let lo = (item.pos.min(end) - half - 1.).floor().as_ivec3();
            let hi = (item.pos.max(end) + half + 1.).floor().as_ivec3();
            if tube.is_none() && !self.hull.any(lo, hi) {
                item.pos = end;
                continue;
            }
            let n = (travel.abs().max_element() / 0.9).ceil().max(1.);
            for _ in 0..n as usize {
                for axis in 0..3 {
                    let step = travel[axis] / n;
                    if step == 0. {
                        continue;
                    }
                    let mut p = item.pos;
                    p[axis] += step;
                    let walled =
                        tube.is_some_and(|t| t.blocks(p, half) && !t.blocks(item.pos, half));
                    if walled || bump(&self.hull, p, half, axis, step > 0.) {
                        let hit = item.velocity[axis].abs();
                        if hit > 8. {
                            let what = if item.mass() < 0.05 { "item" } else { "freight" };
                            knocks.push((what, item.pos, hit * 0.05));
                        }
                        item.velocity[axis] *= -0.35;
                        travel[axis] = 0.;
                        // Walls grip a little, so freight does not slide forever.
                        item.velocity -= item.velocity.clamp_length_max(hit * 0.2);
                        item.spin *= 0.8;
                    } else {
                        item.pos = p;
                    }
                }
            }
        }
        for (what, at, size) in knocks {
            self.din(what, at, size);
        }
        // Snagged behind something.
        let mut idle = true;
        self.all_aboard(|s| {
            let Some(i) = s.carry else { return };
            if s.items[i].pos.distance(s.pos) > 90. {
                s.carry = None;
                s.notify("LOST YOUR GRIP");
            } else {
                idle = false;
            }
        });
        // Lost in space. Nobody is going back for it.
        let pivot = self.flight.pivot;
        if idle {
            self.items.retain(|i| i.pos.distance(pivot) < 6000.);
        }
    }
}
