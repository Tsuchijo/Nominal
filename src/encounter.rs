//! Several ships in the same space. All of them are complete ships with a number of
//! their own, their slot: 0 is the crew's, and the rest are whatever they have come
//! across. Sim holds the one in front. The others wait in `other` and `more`, in the
//! order of their numbers. Going aboard trades places, so everything that works on
//! one ship works on all of them.
use crate::{
    body::{Frame, Part},
    brick_origin,
    flight::{Flight, Input},
    parts::Design,
    ship::Role,
    sim::{Mode, Sim, DT, RADIUS},
    Volume, BRICKS, CELLS, DIM,
};
use glam::{IVec3, Mat3, Quat, Vec3};
/// Where the raider waits, in metres. In view from the bridge, a little to
/// starboard.
pub const POST: Vec3 = Vec3::new(38., 5., -100.);
/// The most ships in one place, with the crew's own.
pub const SHIPS: usize = 8;
/// Hulls that met this many seconds ago are still in the same collision.
const TOUCH: f32 = 0.2;
/// A ship with less than this share of its mass left flies no more.
const WRECK: f32 = 0.6;
/// Most rooms of a ship that blow up in one tick.
const ROOMS: usize = 1;
/// Farther from each other than this, no two hulls touch. Corner to corner a build
/// volume is about 41 m.
const APART: f32 = 42.;
macro_rules! vessel {
    ($($(#[$doc:meta])* $field:ident: $kind:ty,)*) => {
        /// Everything that belongs to a ship rather than to the crew.
        pub struct Vessel { $($(#[$doc])* pub $field: $kind,)* }
        impl From<Sim> for Vessel {
            fn from(s: Sim) -> Self { Self { $($field: s.$field,)* } }
        }
        impl Sim {
            pub(crate) fn trade(&mut self, v: &mut Vessel) {
                $(std::mem::swap(&mut self.$field, &mut v.$field);)*
            }
        }
    };
}
vessel! {
    name: &'static str,
    mine: bool,
    slot: usize,
    autopilot: bool,
    shell: Vec<IVec3>,
    /// The box in cells that all of the hull is in.
    girth: (Vec3, Vec3),
    cracked: f32,
    /// Modules that have blown up since the last search for loose pieces.
    falling: Vec<&'static str>,
    /// Seconds until its computer and its pilot have control again after it was blown
    /// apart, and tonnes before that ever happened.
    reeling: f32,
    whole: f32,
    wear: std::collections::BTreeMap<usize, f32>,
    guns: Vec<crate::gunnery::Turret>,
    design: Option<Design>,
    mass: f32,
    bulk: crate::systems::Bulk,
    rig: crate::thrust::Rig,
    coolant: f32,
    rejecting: f32,
    items: Vec<crate::items::Item>,
    limbs: Vec<crate::limbs::Limb>,
    care: Vec<crate::medbay::Care>,
    units: Vec<crate::backup::Unit>,
    slots: Vec<crate::items::Slot>,
    foam: crate::foam::Foam,
    cabin: Option<crate::breach::Cabin>,
    damaged: bool,
    buffered: bool,
    hatches: Vec<crate::hatch::Hatch>,
    hull: Volume,
    blueprint: Vec<u8>,
    ship: crate::ship::Ship,
    flight: Flight,
    lock: Option<crate::track::Target>,
    follow: bool,
    path: bool,
    /// The robot arm, if the ship has one.
    arm: Option<crate::arm::Arm>,
    /// The compactor, and the stacks of cubes.
    press: crate::press::Press,
    piles: Vec<crate::press::Pile>,
    /// A wreck: no power, no air, and nobody's.
    derelict: bool,
    fires: Vec<crate::fire::Fire>,
    soot: Vec<crate::fire::Soot>,
    tilt: Vec3,
    nav: crate::sensors::Station,
    keys: crate::auth::Side,
    /// The drones, if the ship has a bay for them.
    fleet: crate::drone::Fleet,
    /// The repair bots, if there is a station for them.
    bots: crate::bots::Bots,
    /// Cells that were just welded on, and for how long. Only to be looked at.
    seams: Vec<(IVec3, f32)>,
    /// How much of everything it is meant to have aboard.
    depot: crate::depot::Depot,
    /// Built into rock that no weapon gets through.
    stone: bool,
    /// Its people do the players no harm.
    peace: bool,
    /// The ship that its guns are for.
    prey: Option<usize>,
    /// What it is there for, if a scenario has sent it.
    errand: Option<crate::story::Errand>,
}
macro_rules! crew {
    ($($(#[$doc:meta])* $field:ident: $kind:ty,)*) => {
        /// Everything that belongs to one crew member. Sim holds the one it is
        /// being run or drawn for, and a second person waits in `mate`.
        pub struct Crew {
            /// Ship they are on, and what is left in their sprayer.
            pub slot: usize,
            spray: u32,
            $($(#[$doc])* pub $field: $kind,)*
        }
        impl From<&Sim> for Crew {
            fn from(s: &Sim) -> Self {
                Self { slot: s.slot, spray: s.foam.left, $($field: s.$field.clone(),)* }
            }
        }
        impl Sim {
            fn relieve(&mut self, m: &mut Crew) {
                $(std::mem::swap(&mut self.$field, &mut m.$field);)*
            }
        }
    };
}
crew! {
    id: usize,
    input: Input,
    latched: bool,
    pos: Vec3,
    velocity: Vec3,
    head: Quat,
    mode: Mode,
    station: usize,
    tool: crate::sim::Tool,
    belt: [Option<crate::sim::Tool>; 2],
    weld: crate::weld::Weld,
    back: Option<crate::pack::Pack>,
    pockets: [Option<crate::items::Item>; crate::carry::POCKETS],
    /// The loop of the belt that was used last.
    grip: usize,
    gear: crate::gear::Worn,
    crew: crate::locker::Crew,
    carry: Option<usize>,
    /// The piece they have hold of.
    grab: Option<crate::haul::Grab>,
    /// Their grapple, while it is out.
    hook: Option<crate::grapple::Hook>,
    sawing: f32,
    bite: Option<crate::drill::Bite>,
    assist: bool,
    footing: crate::suit::Footing,
    arms: crate::arms::Arms,
    radius: f32,
    beam: f32,
    burn: Option<crate::sim::Burn>,
    glance: [f32; 2],
    /// Which camera is on the large screen at the helm.
    camera: usize,
    zoom: f32,
    power: f32,
    outlook: (Mode, bool),
    /// They asked to see the shipyard's plans, and what they are sending it.
    desk: bool,
    order: Vec<u8>,
    flash: bool,
    message: String,
    remaining: f32,
    /// Whoever they are talking to.
    talk: Option<crate::talk::Chat>,
    /// What they look like, once they have said so, and whether they look at that.
    look: Option<crate::wardrobe::Look>,
    mirror: Option<crate::wardrobe::Mirror>,
    /// Every door opens for them, on either ship.
    guest: bool,
}
/// Where somebody really was before a look ahead.
pub struct Present {
    crew: Crew,
    item: Option<(usize, Vec3, Quat)>,
}
/// Ticks that are looked ahead in full. After that only the head turns.
const AHEAD: usize = 90;
impl Sim {
    /// Move whoever is in front as they will have moved once controls that are still
    /// under way have been to the other computer and back. Only for drawing: `recall`
    /// has to follow before anything else happens.
    pub fn foresee<'a>(&mut self, inputs: impl Iterator<Item = &'a Input>) -> Present {
        let item = self.carry.and_then(|i| Some((i, self.items.get(i)?)));
        let now = Present {
            crew: Crew::from(&*self),
            item: item.map(|(i, item)| (i, item.pos, item.rotation)),
        };
        if self.senseless() {
            return now;
        }
        let (from, head) = (self.pos, self.head);
        let still = self.trip().is_some();
        let motion = self.flight.steady(crate::sim::DT);
        for (n, i) in inputs.enumerate() {
            self.input = *i;
            if still || n >= AHEAD {
                self.input = Input {
                    turn: i.turn,
                    look: true,
                    ..Default::default()
                };
            }
            self.focus_view();
            if self.mode != Mode::Console(Role::Nav) || i.look {
                self.look_about(self.input);
            }
            if self.mode != Mode::Suit {
                continue;
            }
            self.sense();
            if n < AHEAD {
                self.step_suit(self.input, &motion);
            } else {
                let t = self.input.turn;
                self.head *= Quat::from_rotation_y(-t[0]) * Quat::from_rotation_x(-t[1]);
            }
        }
        // What is in their hands comes along.
        if let Some((i, pos, rotation)) = now.item {
            let turn = (self.head * head.inverse()).normalize();
            self.items[i].pos = self.pos + turn * (pos - from);
            self.items[i].rotation = (turn * rotation).normalize();
        }
        now
    }
    pub fn recall(&mut self, now: Present) {
        let Present { mut crew, item } = now;
        self.relieve(&mut crew);
        if let Some((i, pos, rotation)) = item {
            (self.items[i].pos, self.items[i].rotation) = (pos, rotation);
        }
    }
}
/// Turns places in one ship's cells into places in another's.
#[derive(Clone, Copy)]
pub struct Link {
    pub turn: Quat,
    from: Vec3,
    to: Vec3,
}
impl Link {
    pub fn new(from: &Flight, to: &Flight) -> Self {
        let back = to.attitude.inverse();
        Self {
            turn: (back * from.attitude).normalize(),
            from: from.pivot,
            to: to.pivot + back * (from.pos - to.pos) * 20.,
        }
    }
    pub fn point(&self, p: Vec3) -> Vec3 {
        self.to + self.turn * (p - self.from)
    }
    /// The other way.
    pub fn back(&self, p: Vec3) -> Vec3 {
        self.from + self.turn.inverse() * (p - self.to)
    }
}
/// Something solid in the way of a ray.
#[derive(Clone, Copy, Debug)]
pub struct Strike {
    /// Slot of the ship that was hit, or of the one in front for a piece.
    pub ship: usize,
    /// Loose piece that was hit instead of a ship. `at` is then in cells of the
    /// ship it came from.
    pub body: Option<u32>,
    /// Cells of the ship that was hit, and the direction in its axes.
    pub at: Vec3,
    pub dir: Vec3,
    pub range: f32,
}
/// Bricks with anything in them.
pub(crate) fn shell(v: &Volume) -> Vec<IVec3> {
    (0..BRICKS)
        .filter(|b| v.counts[*b] > 0)
        .map(brick_origin)
        .collect()
}
/// The box in cells around all of these bricks.
pub(crate) fn girth(shell: &[IVec3]) -> (Vec3, Vec3) {
    let ends = shell.iter().fold(None, |e: Option<(IVec3, IVec3)>, p| {
        let (lo, hi) = e.unwrap_or((*p, *p));
        Some((lo.min(*p), hi.max(*p)))
    });
    // Nothing comes near a hull with nothing left of it.
    ends.map_or((Vec3::splat(-1e6), Vec3::splat(-1e6)), |(lo, hi)| (lo.as_vec3(), hi.as_vec3() + 8.))
}
impl Sim {
    /// Your ship, with a powered raider holding position nearby.
    pub fn with_raider(mut self) -> Self {
        let text = include_str!("../ships/armed_raider.txt");
        let mut s = Sim::from_design(&Design::from_text(text).expect("raider"));
        s.name = "RAIDER";
        s.mine = false;
        s.slot = 1;
        s.autopilot = true;
        s.flight.pos = POST;
        s.flight.attitude = Quat::from_rotation_y(2.3);
        self.other = Some(Box::new(s.into()));
        self
    }
    /// The design to go back to, even while aboard another ship.
    pub fn home(&self) -> (Option<&Design>, bool) {
        match &self.other {
            Some(o) if !self.mine && o.mine => (o.design.as_ref(), o.buffered),
            _ => (self.design.as_ref(), self.buffered),
        }
    }
    /// The way to the first of the other ships. That is the crew's own from anywhere
    /// else, and from there whatever the place they are at is about.
    pub fn link(&self) -> Option<Link> {
        let o = self.other.as_ref()?;
        Some(Link::new(&self.flight, &o.flight))
    }
    /// Every ship but the one in front, in the order of their numbers.
    pub fn others(&self) -> impl Iterator<Item = &Vessel> + '_ {
        self.other.iter().chain(&self.more).map(|v| &**v)
    }
    pub(crate) fn others_mut(&mut self) -> impl Iterator<Item = &mut Vessel> + '_ {
        self.other.iter_mut().chain(&mut self.more).map(|v| &mut **v)
    }
    /// One of the ships that are not in front.
    pub fn vessel(&self, slot: usize) -> Option<&Vessel> {
        self.others().find(|v| v.slot == slot)
    }
    /// Whether a ship belongs to the crew.
    pub(crate) fn ours(&self, slot: usize) -> bool {
        self.vessel(slot).map_or(self.mine, |o| o.mine)
    }
    /// The numbers of the others.
    pub fn slots_beside(&self) -> Vec<usize> {
        self.others().map(|v| v.slot).collect()
    }
    /// The way to one of the others.
    pub fn link_to(&self, slot: usize) -> Option<Link> {
        Some(Link::new(&self.flight, &self.vessel(slot)?.flight))
    }
    /// The ways to all of them.
    pub fn links(&self) -> Vec<(usize, Link)> {
        let to = |v: &Vessel| (v.slot, Link::new(&self.flight, &v.flight));
        self.others().map(to).collect()
    }
    /// A place in some ship's cells, in cells of the one in front.
    pub fn from_ship(&self, slot: usize, p: Vec3) -> Option<Vec3> {
        match slot == self.slot {
            true => Some(p),
            false => Some(self.link_to(slot)?.back(p)),
        }
    }
    /// Put the others back in order. There is only one order for each ship in front,
    /// so going somewhere and back leaves everything as it was.
    fn put_back(&mut self, mut all: Vec<Box<Vessel>>) {
        all.sort_by_key(|v| v.slot);
        let mut all = all.into_iter();
        self.other = all.next();
        self.more = all.collect();
    }
    fn fetch(&mut self) -> Vec<Box<Vessel>> {
        let mut all = std::mem::take(&mut self.more);
        all.extend(self.other.take());
        all
    }
    /// One more ship. Whatever had its number goes, and is given back.
    pub(crate) fn admit(&mut self, v: Vessel) -> Option<Box<Vessel>> {
        let old = self.dismiss(v.slot);
        let mut all = self.fetch();
        all.push(Box::new(v));
        self.put_back(all);
        old
    }
    /// Take one of the others out of the world.
    pub(crate) fn dismiss(&mut self, slot: usize) -> Option<Box<Vessel>> {
        let mut all = self.fetch();
        let at = all.iter().position(|v| v.slot == slot);
        let out = at.map(|k| all.remove(k));
        self.put_back(all);
        out
    }
    /// Whatever was lying about in something that is no ship any more is the crew's to find.
    pub(crate) fn spill(&mut self, o: &mut Vessel) {
        let link = Link::new(&self.flight, &o.flight);
        let back = link.turn.inverse();
        for mut i in o.items.drain(..) {
            let space = o.flight.pos + o.flight.attitude * ((i.pos - o.flight.pivot) * 0.05);
            let speed = o.flight.drift(space) + o.flight.attitude * i.velocity * 0.05 - self.flight.drift(space);
            i.velocity = self.flight.attitude.inverse() * speed * 20.;
            i.pos = link.back(i.pos);
            i.rotation = (back * i.rotation).normalize();
            i.spin = back * i.spin;
            i.slot = None;
            self.items.push(i);
        }
    }
    /// The lowest number that no ship has.
    pub(crate) fn free_number(&self) -> Option<usize> {
        (1..SHIPS).find(|n| *n != self.slot && self.vessel(*n).is_none())
    }
    /// Let a ship take the place of the one in front, and nothing else. Foam in the
    /// air or on the hull stays, but the crew keeps its sprayer.
    fn bring(&mut self, slot: usize) -> bool {
        if slot == self.slot {
            return true;
        }
        let mut all = self.fetch();
        let at = all.iter().position(|v| v.slot == slot);
        if let Some(k) = at {
            self.trade(&mut all[k]);
            std::mem::swap(&mut self.foam.left, &mut all[k].foam.left);
        }
        self.put_back(all);
        at.is_some()
    }
    /// Put another ship in front. The crew stays where it is in space.
    pub(crate) fn exchange(&mut self, slot: usize) {
        let Some(o) = self.vessel(slot) else {
            return;
        };
        let link = Link::new(&self.flight, &o.flight);
        let arm = self.pos - self.flight.pivot;
        let drift = self.velocity + self.flight.spin().cross(arm);
        let lead = (self.flight.velocity - o.flight.velocity) * 20.;
        let pos = link.point(self.pos);
        let velocity = o.flight.attitude.inverse() * lead + link.turn * drift
            - o.flight.spin().cross(pos - o.flight.pivot);
        (self.pos, self.velocity) = (pos, velocity);
        self.head = (link.turn * self.head).normalize();
        self.bring(slot);
    }
    /// Swap crew members who are on the same ship.
    fn change_places(&mut self) {
        let Some(mut m) = self.mate.take() else {
            return;
        };
        self.relieve(&mut m);
        std::mem::swap(&mut self.foam.left, &mut m.spray);
        self.mate = Some(m);
    }
    /// See everything as the other crew member, from their ship. Twice brings
    /// back exactly what there was.
    pub fn swap_crew(&mut self) {
        let Some(m) = &mut self.mate else { return };
        let goal = std::mem::replace(&mut m.slot, self.slot);
        self.change_places();
        assert!(self.bring(goal), "a ship for each");
    }
    /// The other crew member, if they are on this ship.
    pub(crate) fn mate_aboard(&mut self) -> Option<&mut Crew> {
        let slot = self.slot;
        self.mate.as_deref_mut().filter(|m| m.slot == slot)
    }
    /// Pull the dead out of a seat that somebody is about to take, to where that one was.
    pub(crate) fn clear_seat(&mut self, seat: Vec3) {
        let (slot, to) = (self.slot, self.pos);
        let foes = self.foes.iter_mut().map(|f| &mut f.person);
        for m in self.mate.as_deref_mut().into_iter().chain(foes) {
            if m.slot == slot && m.crew.lost && m.pos.distance(seat) < 24. {
                m.pos = to;
                m.velocity = (to - seat).normalize_or_zero() * 15.;
                m.footing.reset();
            }
        }
    }
    /// Do something for each crew member, wherever they are.
    pub(crate) fn each_crew(&mut self, mut f: impl FnMut(&mut Self)) {
        f(self);
        if self.mate.is_some() {
            self.swap_crew();
            f(self);
            self.swap_crew();
        }
    }
    /// Do something for each crew member on this ship.
    pub(crate) fn all_aboard(&mut self, mut f: impl FnMut(&mut Self)) {
        f(self);
        if self.mate_aboard().is_some() {
            self.change_places();
            f(self);
            self.change_places();
        }
    }
    /// Let one of the hostile crew take the place of whoever is in front. Their
    /// ship has to be in front already.
    pub(crate) fn with_foe<R>(
        &mut self,
        i: usize,
        f: impl FnOnce(&mut Self, &mut crate::foe::Mind) -> R,
    ) -> R {
        let mut mind = std::mem::take(&mut self.foes[i].mind);
        // Whoever was in front waits where the others can still find them.
        self.swap_foe(i);
        let out = f(self, &mut mind);
        self.swap_foe(i);
        self.foes[i].mind = mind;
        out
    }
    fn swap_foe(&mut self, i: usize) {
        let mut foes = std::mem::take(&mut self.foes);
        self.relieve(&mut foes[i].person);
        std::mem::swap(&mut self.foam.left, &mut foes[i].person.spray);
        self.foes = foes;
    }
    /// Tell everyone on this ship.
    pub(crate) fn announce(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.all_aboard(|s| s.notify(text.as_str()));
    }
    /// Tell one crew member.
    pub(crate) fn tell(&mut self, id: usize, text: impl Into<String>) {
        match &mut self.mate {
            Some(m) if m.id == id => {
                m.message = text.into();
                m.remaining = 3.;
            }
            _ if self.id == id => self.notify(text),
            // The enemy keeps to themselves.
            _ => {}
        }
    }
    /// Where people are, in cells of this ship.
    pub(crate) fn crowd(&self) -> impl Iterator<Item = Vec3> + '_ {
        // On another ship they are seldom near enough to matter, but they may be in a
        // doorway.
        let there = |c: &crate::locker::Crew| !c.health.destroyed();
        let mate = self.mate.as_ref().filter(|m| there(&m.crew));
        let mate = mate.and_then(|m| self.from_ship(m.slot, m.pos));
        let foes = self.foes.iter().map(|f| &f.person);
        let foes = foes.filter(move |p| p.slot == self.slot && there(&p.crew)).map(|p| p.pos);
        there(&self.crew).then_some(self.pos).into_iter().chain(mate).chain(foes)
    }
    /// Report damage to everyone, each in their own words.
    pub(crate) fn report(&mut self) {
        let Some((slot, lost)) = self.news.take() else {
            return;
        };
        self.each_crew(|s| {
            let name = s.vessel(slot).map_or(s.name, |o| o.name);
            s.notify(format!("{name} LOST {lost}"));
        });
    }
    /// Do something to the first of the other ships, then come back.
    pub fn visit<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        let slot = self.other.as_ref()?.slot;
        self.try_aboard(slot, f)
    }
    /// Do something to each of the others, one after another.
    pub(crate) fn visit_all(&mut self, mut f: impl FnMut(&mut Self)) {
        for slot in self.slots_beside() {
            self.try_aboard(slot, &mut f);
        }
    }
    /// Do something to any of the ships, whichever is in front. None if there is no
    /// such ship.
    pub fn try_aboard<R>(&mut self, slot: usize, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        if slot == self.slot {
            return Some(f(self));
        }
        self.vessel(slot)?;
        let home = self.slot;
        let kept = (self.pos, self.velocity, self.head, self.footing, self.mode);
        let (carry, input) = (self.carry.take(), std::mem::take(&mut self.input));
        let (message, remaining) = (std::mem::take(&mut self.message), self.remaining);
        self.exchange(slot);
        self.mode = Mode::Suit;
        let out = f(self);
        self.exchange(home);
        (self.pos, self.velocity, self.head, self.footing, self.mode) = kept;
        self.carry = carry;
        self.input = input;
        self.message = message;
        self.remaining = remaining;
        Some(out)
    }
    /// The same for a ship that is certainly there.
    pub(crate) fn aboard<R>(&mut self, slot: usize, f: impl FnOnce(&mut Self) -> R) -> R {
        self.try_aboard(slot, f).expect("that ship")
    }
    /// Move over to the first of the other ships for good, with whatever is in hand.
    pub fn board(&mut self) {
        if let Some(slot) = self.other.as_ref().map(|o| o.slot) {
            self.board_ship(slot);
        }
    }
    /// Move over to any of them.
    pub fn board_ship(&mut self, slot: usize) {
        // Finish checking the ship being left.
        self.inspect_weld();
        let Some(link) = self.link_to(slot) else {
            return;
        };
        let held = self.carry.take().map(|i| {
            let mut item = self.remove_item(i);
            item.pos = link.point(item.pos);
            item.velocity = Vec3::ZERO;
            item.rotation = (link.turn * item.rotation).normalize();
            item
        });
        self.exchange(slot);
        // Its name is on the wall.
        if let Some(o) = self.other.as_mut().filter(|o| o.mine) {
            o.nav.name(slot);
        }
        if let Some(item) = held {
            self.items.push(item);
            self.carry = Some(self.items.len() - 1);
        }
        self.footing.reset();
        self.notify(format!("NOW ABOARD   /   {}", self.name));
    }
    /// The crew belongs to the ship it is inside, or else to the nearest one.
    pub(crate) fn choose_ship(&mut self) {
        if self.other.is_none() || self.bay().is_some() {
            return;
        }
        let gap = |shell: &[IVec3], p: Vec3| {
            shell
                .iter()
                .map(|b| p.distance_squared(p.clamp(b.as_vec3(), b.as_vec3() + 8.)))
                .fold(f32::INFINITY, f32::min)
                .sqrt()
        };
        // Several may be close. A margin keeps the choice from flickering.
        let mut near = gap(&self.shell, self.pos) - 16.;
        let mut next = None;
        for o in self.others() {
            let p = Link::new(&self.flight, &o.flight).point(self.pos);
            if crate::sim::bay(&o.ship, o.design.is_some(), p).is_some() {
                next = Some(o.slot);
                break;
            }
            // Most are too far away to look at closely.
            if p.distance(p.clamp(Vec3::ZERO, DIM.as_vec3())) >= near {
                continue;
            }
            let far = gap(&o.shell, p);
            if far < near {
                (near, next) = (far, Some(o.slot));
            }
        }
        if let Some(slot) = next {
            self.board_ship(slot);
        }
    }
    /// Whether one of the other ships is in the way at `p`. `links` are the ways there.
    pub(crate) fn others_block(&self, links: &[(usize, Link)], p: Vec3) -> bool {
        let mut all = links.iter().zip(self.others());
        let around = |d: &Option<Design>, p| d.as_ref().and_then(crate::works::of).is_some_and(|w| w.solid_at(p, RADIUS, self.timer));
        around(&self.design, p)
            || all.any(|((_, l), o)| o.hull.solid_at(l.point(p), RADIUS) || around(&o.design, l.point(p)))
    }
    /// First thing hit within `far` cells of `o`, on any ship.
    pub fn strike(&self, o: Vec3, d: Vec3, far: f32) -> Option<Strike> {
        let hit = |ship, v: &Volume, o: Vec3, dir: Vec3, far| {
            v.pick_within(o, dir, far).map(|at| Strike {
                ship,
                body: None,
                at,
                dir,
                range: at.distance(o),
            })
        };
        let mut best = hit(self.slot, &self.hull, o, d, far);
        for v in self.others() {
            let l = Link::new(&self.flight, &v.flight);
            let far = best.map_or(far, |n| n.range);
            best = hit(v.slot, &v.hull, l.point(o), l.turn * d, far).or(best);
        }
        best
    }
    /// First thing hit by something that goes from one point in space to another within this
    /// tick, before the ships have moved, and how far it would go on that ship. The hulls move
    /// as well, and would otherwise pass over what is right in front of them.
    pub(crate) fn meets(&self, from: Vec3, to: Vec3) -> Option<(Strike, f32)> {
        let hit = |ship, v: &Volume, f: &Flight| {
            let (a, b) = passing(f, from, to);
            let (dir, far) = ((b - a).normalize_or_zero(), a.distance(b));
            let at = v.pick_within(a, dir, far)?;
            Some((Strike { ship, body: None, at, dir, range: at.distance(a) }, far))
        };
        let own = hit(self.slot, &self.hull, &self.flight);
        let all = own.into_iter().chain(self.others().filter_map(|v| hit(v.slot, &v.hull, &v.flight)));
        all.min_by(|a, b| part_of(a).total_cmp(&part_of(b)))
    }
    /// The same for people: who, where on them, how far along from 0 to 1, and where that is
    /// in cells of this ship. Nearest first.
    pub(crate) fn sweep_people(&self, folk: &[(usize, Frame, usize)], from: Vec3, to: Vec3, r: f32) -> Vec<(usize, Part, f32, Vec3)> {
        let own = passing(&self.flight, from, to);
        let mut out = Vec::new();
        for (who, body, slot) in folk {
            // They go along with the ship that they are on.
            let (a, b) = match self.vessel(*slot).filter(|_| *slot != self.slot) {
                Some(v) => (own.0, self.local(to - v.flight.drift(from) * DT)),
                None => own,
            };
            if let Some((part, t)) = body.meet(a, b, r, |p| !self.lacks(*who, p)) {
                out.push((*who, part, t, a + (b - a) * t));
            }
        }
        out.sort_by(|a, b| a.2.total_cmp(&b.2));
        out
    }
    /// Mass in tonnes and inverse inertia in ship axes.
    pub(crate) fn heft(&self) -> (f32, Mat3) {
        if self.mass > 0. {
            return (self.mass, self.flight.inertia.inverse());
        }
        // The stock ship is not weighed. Treat it as a long box.
        let cells: u32 = self.hull.counts.iter().sum();
        let m = cells as f32 / crate::systems::DENSITY + 20.;
        let across = 1. / (m * 22.);
        (
            m,
            Mat3::from_diagonal(Vec3::new(across, across, 1. / (m * 6.))),
        )
    }
    /// Hit this ship with an impulse, in kN s, at a point in space. Whatever
    /// floats aboard does not feel it.
    pub(crate) fn shove(&mut self, at: Vec3, kick: Vec3) {
        self.jolt(kick, (at - self.flight.pos).cross(kick));
    }
    /// The number of the newest loose piece, for `recoil`.
    pub(crate) fn newest(&self) -> u32 {
        self.debris.bodies.iter().map(|b| b.id).max().unwrap_or(0)
    }
    /// Whatever threw pieces off this ship pushes it the other way. They are all those
    /// that are newer than `last`.
    pub(crate) fn recoil(&mut self, last: u32) {
        let f = &self.flight;
        let middle = f.soon(DT).0;
        let (mut kick, mut twist) = (Vec3::ZERO, Vec3::ZERO);
        for b in self.debris.bodies.iter().filter(|b| b.id > last && b.owner == self.slot && b.rest.is_none()) {
            let arm = b.pos - middle;
            let push = (b.velocity - f.velocity - f.omega.cross(arm)) * b.mass();
            kick -= push;
            twist -= arm.cross(push) + (b.spin - f.omega) * b.inertia();
        }
        let (mass, inverse) = self.heft();
        // A small rest of a ship would be thrown about by what was most of it.
        let turn = f.attitude * (inverse * (f.attitude.inverse() * twist));
        let most = (0.6 / turn.length().max(1e-6)).min(1.);
        self.jolt(kick.clamp_length_max(mass * 3.), twist * most);
    }
    /// A push in kN s and a twist in kNm s, both in space.
    fn jolt(&mut self, kick: Vec3, twist: Vec3) {
        if self.fixed() {
            return;
        }
        let (mass, inverse) = self.heft();
        let f = &mut self.flight;
        let old = (f.attitude, f.velocity, f.omega);
        f.velocity += kick / mass;
        let torque = f.attitude.inverse() * twist;
        f.omega += f.attitude * (inverse * torque);
        let jolt = f.since(old.0, old.1, old.2);
        for i in self.items.iter_mut().filter(|i| i.slot.is_none()) {
            i.velocity = jolt.carry(i.pos - f.pivot, i.velocity, 0.).1;
        }
        if self.mode == Mode::Suit {
            self.velocity = jolt.carry(self.pos - f.pivot, self.velocity, 0.).1;
        }
        let slot = self.slot;
        if let Some(m) = self.mate.as_mut().filter(|m| m.slot == slot) {
            if m.mode == Mode::Suit {
                m.velocity = jolt.carry(m.pos - f.pivot, m.velocity, 0.).1;
            }
        }
        for m in self.foes.iter_mut().map(|x| &mut x.person) {
            if m.slot == slot && m.mode == Mode::Suit {
                m.velocity = jolt.carry(m.pos - f.pivot, m.velocity, 0.).1;
            }
        }
    }
    /// Keep hulls from passing through each other.
    pub(crate) fn collide(&mut self) {
        self.touch.iter_mut().for_each(|t| t.1 -= DT);
        self.touch.retain(|t| t.1 > 0.);
        if self.guided() {
            return;
        }
        let all = self.slots_beside();
        let at: Vec<Vec3> = self.others().map(|o| o.flight.pos).collect();
        let wide: Vec<bool> = self.others().map(|o| o.design.as_ref().is_some_and(|d| d.works > 0)).collect();
        for (k, a) in all.iter().enumerate() {
            self.collide_with(*a);
            // Going aboard costs more than a look at how far apart they are.
            for (_, b) in (k + 1..).zip(&all[k + 1..]).filter(|(j, _)| wide[k] || wide[*j] || at[k].distance(at[*j]) <= APART) {
                self.aboard(*a, |s| s.collide_with(*b));
            }
        }
    }
    fn collide_with(&mut self, slot: usize) {
        let Some(o) = self.vessel(slot) else { return };
        let built = |d: &Option<Design>| d.as_ref().is_some_and(|d| d.works > 0);
        if built(&self.design) && !built(&o.design) {
            // Whoever is on the station looks at it from the ship as well.
            let me = self.slot;
            return self.aboard(slot, |s| s.collide_with(me));
        }
        let works = o.design.as_ref().and_then(crate::works::of);
        let now = self.timer;
        if works.is_none() && o.flight.pos.distance(self.flight.pos) > APART {
            return;
        }
        let link = Link::new(&self.flight, &o.flight);
        let full = |b: IVec3| {
            let g = DIM / 8;
            b.cmpge(IVec3::ZERO).all()
                && b.cmplt(g).all()
                && o.hull.counts[(b.x + g.x * (b.y + g.y * b.z)) as usize] > 0
        };
        let steps = [Vec3::X, Vec3::Y, Vec3::Z].map(|a| link.turn * a);
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        let (mut sum, mut n) = (Vec3::ZERO, 0);
        let mut met = Vec::new();
        let solid = |q: Vec3| {
            o.hull.get(q.floor().as_ivec3()) != 0 || works.as_ref().is_some_and(|w| w.filled(q, now))
        };
        'all: for &b in &self.shell {
            let p = link.point(b.as_vec3() + 4.);
            let near = works.as_ref().is_some_and(|w| w.solid_at(p, 7., now));
            if !near && (p.cmplt(Vec3::splat(-7.)).any() || p.cmpgt(DIM.as_vec3() + 7.).any()) {
                continue;
            }
            let (a, z) = (
                ((p - 7.) / 8.).floor().as_ivec3(),
                ((p + 7.) / 8.).floor().as_ivec3(),
            );
            let close = (a.z..=z.z)
                .any(|z1| (a.y..=z.y).any(|y| (a.x..=z.x).any(|x| full(IVec3::new(x, y, z1)))));
            if !close && !near {
                continue;
            }
            let start = link.point(b.as_vec3() + 0.5);
            let base = crate::index(b);
            for k in (0..CELLS).filter(|k| self.hull.cells[base + k] != 0) {
                let q = start
                    + steps[0] * (k % 8) as f32
                    + steps[1] * (k / 8 % 8) as f32
                    + steps[2] * (k / 64) as f32;
                if solid(q) {
                    lo = lo.min(q);
                    hi = hi.max(q);
                    sum += q;
                    met.push(q);
                    n += 1;
                    if n > 3000 {
                        break 'all;
                    }
                }
            }
        }
        if n == 0 {
            return;
        }
        // Hulls are flat plates, so the overlap is thinnest along the normal.
        let spot = sum / n as f32;
        let size = hi - lo + 1.;
        let axis = (0..3).min_by(|a, b| size[*a].total_cmp(&size[*b])).unwrap();
        let mut normal = Vec3::ZERO;
        normal[axis] = 1.;
        let of = o.flight.attitude;
        let at = o.flight.pos + of * ((spot - o.flight.pivot) * 0.05);
        let speed = |f: &Flight| f.velocity + f.omega.cross(at - f.pos);
        let rush = speed(&self.flight) - speed(&o.flight);
        let mut out = of * normal;
        // How much would still overlap after backing out either way. That settles it
        // unless both are the same.
        let deep = normal * size[axis].min(12.);
        let stuck = |by: Vec3| {
            met.iter().filter(|q| solid(**q + by)).count() as f32
        };
        let better = stuck(-deep) - stuck(deep);
        // Which side they came from. Once they bounce the speed says the opposite,
        // so go by the first moment of the contact for as long as it lasts.
        let side = if self.slot < slot { 1. } else { -1. };
        let pair = (self.slot.min(slot), self.slot.max(slot));
        let last = self.touch.iter().find(|t| t.0 == pair).map(|t| t.2);
        let torn_before = self.touch.iter().any(|t| t.0 == pair && t.3);
        let known = last.unwrap_or(Vec3::ZERO) * side;
        let lean = if better != 0. {
            better
        } else if last.is_some() && known.dot(out).abs() > 0.6 {
            known.dot(out)
        } else if rush.dot(out).abs() > 0.05 {
            -rush.dot(out)
        } else {
            (self.flight.pos - at).dot(out)
        };
        out *= lean.signum();
        self.touch.retain(|t| t.0 != pair);
        self.touch.push((pair, TOUCH, out * side, false));
        let depth = size[axis].min(12.) * 0.05;
        let hit = -rush.dot(out);
        let give = |f: &Flight, (m, i): (f32, Mat3), d: Vec3| {
            let t = f.attitude.inverse() * (at - f.pos).cross(d);
            1. / m + (f.attitude * (i * t)).cross(at - f.pos).dot(d)
        };
        let ours = self.heft();
        let theirs = self.aboard(slot, |s| s.heft());
        let o = self.vessel(slot).unwrap();
        let ease = give(&self.flight, ours, out) + give(&o.flight, theirs, out);
        let fresh = last.is_none();
        let torn = self.ram(slot, &met, out, rush, 1. / ease, !torn_before);
        if let Some(t) = self.touch.last_mut() {
            t.3 = torn.is_some() || torn_before;
        }
        let first = torn.is_some() && !torn_before;
        // While one plows into the other they are in the same place.
        if torn.is_none() {
            let share = theirs.0 / (ours.0 + theirs.0);
            let o = self.others_mut().find(|v| v.slot == slot).unwrap();
            o.flight.pos -= out * depth * 0.4 * (1. - share);
            self.flight.pos += out * depth * 0.4 * share;
        }
        if hit <= 0. {
            return;
        }
        let slide = rush + out * hit;
        let push = torn.unwrap_or(1.1 * hit) / ease;
        let kick = out * push - slide.clamp_length_max(1.) * push * 0.2;
        self.shove(at, kick);
        self.aboard(slot, |s| s.shove(at, -kick));
        if torn.is_none() && hit > crate::tune::ICE_SMASH.get() * 0.4 {
            self.rap(None, at, kick);
            self.aboard(slot, |s| s.rap(None, at, -kick));
        }
        if fresh || first || torn.is_none() && hit > 0.5 {
            self.din_at("collision", at, hit);
        }
        if slide.length() > 0.2 {
            self.din_at("scrape", at, slide.length());
        }
        // How fast it was when they met, and not what is left of that.
        if (fresh || first) && hit > 0.5 {
            self.each_crew(|s| {
                if s.slot == pair.0 || s.slot == pair.1 {
                    s.notify(format!("COLLISION   {hit:.1} M/S"));
                }
            });
        }
    }
    /// Wait a moment before looking for loose pieces, so that a burst of hits
    /// costs one search.
    pub(crate) fn crack(&mut self) {
        if self.cracked <= 0. {
            self.cracked = 0.12;
        }
    }
    pub(crate) fn settle(&mut self) {
        if self.cracked <= 0. {
            return;
        }
        self.cracked -= DT;
        if self.cracked > 0. {
            return;
        }
        let works = |s: &Sim| -> Vec<bool> {
            let p = s.ship.pods.iter();
            p.map(|p| p.running() && p.connected).collect()
        };
        let before = works(self);
        self.hull.discard_undo();
        let mass = self.mass;
        self.whole = self.whole.max(mass);
        // A whole ship does not go in a single tick. The search waits for the last of it.
        if !self.fall_apart(ROOMS) {
            self.cracked = DT * 0.5;
            return;
        }
        let gone = std::mem::take(&mut self.falling);
        self.fracture();
        // Losing a large part throws it off course for a while. What is left of a ship
        // that lost most of itself never gets back on it, and drifts like the rest.
        let lost = 1. - self.mass / mass.max(1e-3);
        if mass > 0. && lost > 0.04 {
            self.reeling = self.reeling.max(3. + 30. * lost);
        }
        if self.mass < self.whole * WRECK {
            self.reeling = f32::MAX;
        }
        let after = works(self);
        let mut lost: Vec<&str> = before
            .iter()
            .zip(&after)
            .zip(&self.ship.pods)
            .filter(|((b, a), p)| **b && !**a && p.system != crate::modules::System::None)
            .map(|(_, p)| p.spec.name)
            .collect();
        lost.retain(|n| !gone.contains(n));
        lost.splice(0..0, gone);
        lost.dedup();
        if !lost.is_empty() {
            let more = lost.len().saturating_sub(2);
            lost.truncate(2);
            let tail = if more > 0 {
                format!(" AND {more} MORE")
            } else {
                String::new()
            };
            self.news = Some((self.slot, format!("{}{tail}", lost.join(", "))));
        }
    }
}
impl Vessel {
    /// Whether the ship can still act: power, drive, helm and guns.
    pub fn vital(&self) -> [(&'static str, bool); 4] {
        use crate::ship::Device;
        let helm = self
            .ship
            .pods
            .iter()
            .any(|p| p.spec.role == Role::Bridge && p.terminal);
        [
            ("POWER", self.ship.supply && !self.ship.tripped),
            ("DRIVE", self.ship.live(Device::Propulsion)),
            ("HELM", helm && self.ship.live(Device::Guidance)),
            ("GUNS", !self.ship.disarmed()),
        ]
    }
}
/// The way that something takes past a ship within a tick, in cells of that ship.
pub(crate) fn passing(f: &Flight, from: Vec3, to: Vec3) -> (Vec3, Vec3) {
    let place = |p: Vec3| f.pivot + f.attitude.inverse() * (p - f.pos) * 20.;
    (place(from), place(to - f.drift(from) * DT))
}
/// How far along its way something hit, from 0 to 1.
pub(crate) fn part_of((hit, far): &(Strike, f32)) -> f32 {
    hit.range / far.max(1e-3)
}
