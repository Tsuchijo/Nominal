//! A second ship in the same space. Both are complete ships. Sim holds the one
//! the crew is on, and the other waits in `other`. Going aboard trades places,
//! so everything that works on one ship works on both.
use crate::{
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
/// Hulls that met this many seconds ago are still in the same collision.
const TOUCH: f32 = 0.2;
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
    cracked: f32,
    wear: std::collections::BTreeMap<usize, f32>,
    guns: Vec<crate::gunnery::Turret>,
    design: Option<Design>,
    mass: f32,
    bulk: crate::systems::Bulk,
    rig: crate::thrust::Rig,
    coolant: f32,
    rejecting: f32,
    items: Vec<crate::items::Item>,
    units: Vec<crate::backup::Unit>,
    slots: Vec<crate::items::Slot>,
    foam: crate::foam::Foam,
    cabin: Option<crate::breach::Cabin>,
    damaged: bool,
    breaker_up: bool,
    buffered: bool,
    hatches: Vec<crate::hatch::Hatch>,
    hull: Volume,
    blueprint: Vec<u8>,
    ship: crate::ship::Ship,
    flight: Flight,
    lock: Option<crate::track::Target>,
    follow: bool,
    /// The robot arm, if the ship has one.
    arm: Option<crate::arm::Arm>,
    /// The compactor, and the stacks of cubes.
    press: crate::press::Press,
    piles: Vec<crate::press::Pile>,
    /// A wreck: no power, no air, and nobody's.
    derelict: bool,
    fires: Vec<crate::fire::Fire>,
    nav: crate::sensors::Station,
    keys: crate::auth::Side,
    /// The drones, if the ship has a bay for them.
    fleet: crate::drone::Fleet,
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
    crew: crate::locker::Crew,
    carry: Option<usize>,
    /// The piece they have hold of.
    grab: Option<crate::haul::Grab>,
    sawing: f32,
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
            self.look_about(self.input);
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
    pub other: bool,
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
impl Sim {
    /// Your ship, with a powered raider holding position nearby.
    pub fn with_raider(mut self) -> Self {
        let text = include_str!("../ships/raider.txt");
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
    pub fn link(&self) -> Option<Link> {
        let o = self.other.as_ref()?;
        Some(Link::new(&self.flight, &o.flight))
    }
    /// Put the other ship in the foreground. The crew stays where it is in space.
    pub(crate) fn exchange(&mut self) {
        let Some(mut o) = self.other.take() else {
            return;
        };
        let link = Link::new(&self.flight, &o.flight);
        let arm = self.pos - self.flight.pivot;
        let drift = self.velocity + self.flight.spin().cross(arm);
        let lead = (self.flight.velocity - o.flight.velocity) * 20.;
        self.pos = link.point(self.pos);
        self.velocity = o.flight.attitude.inverse() * lead + link.turn * drift
            - o.flight.spin().cross(self.pos - o.flight.pivot);
        self.head = (link.turn * self.head).normalize();
        self.trade(&mut o);
        // Foam in the air or on the hull stays, but the crew keeps its sprayer.
        std::mem::swap(&mut self.foam.left, &mut o.foam.left);
        self.other = Some(o);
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
        if goal != self.slot {
            let mut o = self.other.take().expect("a ship for each");
            self.trade(&mut o);
            std::mem::swap(&mut self.foam.left, &mut o.foam.left);
            self.other = Some(o);
        }
    }
    /// The other crew member, if they are on this ship.
    pub(crate) fn mate_aboard(&mut self) -> Option<&mut Crew> {
        let slot = self.slot;
        self.mate.as_deref_mut().filter(|m| m.slot == slot)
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
        let mate = self.mate.as_ref().and_then(|m| {
            if m.slot == self.slot {
                Some(m.pos)
            } else {
                // Seldom near enough to matter, but they may be in a doorway.
                Some(self.link()?.back(m.pos))
            }
        });
        let foes = self.foes.iter().map(|f| &f.person);
        let foes = foes.filter(|p| p.slot == self.slot).map(|p| p.pos);
        std::iter::once(self.pos).chain(mate).chain(foes)
    }
    /// Report damage to everyone, each in their own words.
    pub(crate) fn report(&mut self) {
        let Some((slot, lost)) = self.news.take() else {
            return;
        };
        self.each_crew(|s| {
            let name = match &s.other {
                Some(o) if slot != s.slot => o.name,
                _ => s.name,
            };
            s.notify(format!("{name} LOST {lost}"));
        });
    }
    /// Do something to the other ship, then come back.
    pub fn visit<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> Option<R> {
        self.other.as_ref()?;
        let kept = (self.pos, self.velocity, self.head, self.footing, self.mode);
        let (carry, input) = (self.carry.take(), std::mem::take(&mut self.input));
        let (message, remaining) = (std::mem::take(&mut self.message), self.remaining);
        self.exchange();
        self.mode = Mode::Suit;
        let out = f(self);
        self.exchange();
        (self.pos, self.velocity, self.head, self.footing, self.mode) = kept;
        self.carry = carry;
        self.input = input;
        self.message = message;
        self.remaining = remaining;
        Some(out)
    }
    /// Do something to one ship or the other.
    pub(crate) fn aboard<R>(&mut self, other: bool, f: impl FnOnce(&mut Self) -> R) -> R {
        if other {
            self.visit(f).expect("another ship")
        } else {
            f(self)
        }
    }
    /// Move over to the other ship for good, with whatever is in hand.
    pub fn board(&mut self) {
        // Finish checking the ship being left.
        self.inspect_weld();
        let Some(link) = self.link() else { return };
        let held = self.carry.take().map(|i| {
            let mut item = self.remove_item(i);
            item.pos = link.point(item.pos);
            item.velocity = Vec3::ZERO;
            item.rotation = (link.turn * item.rotation).normalize();
            item
        });
        self.exchange();
        // Its name is on the wall.
        if let Some(o) = self.other.as_mut().filter(|o| o.mine) {
            o.nav.named = true;
        }
        if let Some(item) = held {
            self.items.push(item);
            self.carry = Some(self.items.len() - 1);
        }
        self.footing.reset();
        self.notify(format!("NOW ABOARD   /   {}", self.name));
    }
    /// The crew belongs to the ship it is inside, or else to the nearer one.
    pub(crate) fn choose_ship(&mut self) {
        let Some(link) = self.link() else { return };
        if self.bay().is_some() {
            return;
        }
        let o = self.other.as_ref().unwrap();
        let p = link.point(self.pos);
        let inside = crate::sim::bay(&o.ship, o.design.is_some(), p).is_some();
        let gap = |shell: &[IVec3], p: Vec3| {
            shell
                .iter()
                .map(|b| p.distance_squared(p.clamp(b.as_vec3(), b.as_vec3() + 8.)))
                .fold(f32::INFINITY, f32::min)
                .sqrt()
        };
        // Both may be close. A margin keeps the choice from flickering.
        if inside || gap(&o.shell, p) + 16. < gap(&self.shell, self.pos) {
            self.board();
        }
    }
    /// Whether the other ship is in the way at `p`.
    pub(crate) fn other_blocks(&self, link: Option<Link>, p: Vec3) -> bool {
        match (link, &self.other) {
            (Some(l), Some(o)) => o.hull.solid_at(l.point(p), RADIUS),
            _ => false,
        }
    }
    /// First thing hit within `far` cells of `o`, on either ship.
    pub fn strike(&self, o: Vec3, d: Vec3, far: f32) -> Option<Strike> {
        let hit = |other, v: &Volume, o: Vec3, dir: Vec3, far| {
            v.pick_within(o, dir, far).map(|at| Strike {
                other,
                body: None,
                at,
                dir,
                range: at.distance(o),
            })
        };
        let near = hit(false, &self.hull, o, d, far);
        let far = near.map_or(far, |n| n.range);
        self.link()
            .zip(self.other.as_ref())
            .and_then(|(l, v)| hit(true, &v.hull, l.point(o), l.turn * d, far))
            .or(near)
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
        if self.fixed() {
            return;
        }
        let (mass, inverse) = self.heft();
        let f = &mut self.flight;
        let old = (f.attitude, f.velocity, f.omega);
        f.velocity += kick / mass;
        let torque = f.attitude.inverse() * (at - f.pos).cross(kick);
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
    /// Keep the two hulls from passing through each other.
    pub(crate) fn collide(&mut self) {
        self.touch.0 -= DT;
        if self.guided() {
            return;
        }
        let Some(link) = self.link() else { return };
        let o = self.other.as_ref().unwrap();
        // Corner to corner a build volume is about 41 m.
        if o.flight.pos.distance(self.flight.pos) > 42. {
            return;
        }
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
        'all: for &b in &self.shell {
            let p = link.point(b.as_vec3() + 4.);
            if p.cmplt(Vec3::splat(-7.)).any() || p.cmpgt(DIM.as_vec3() + 7.).any() {
                continue;
            }
            let (a, z) = (
                ((p - 7.) / 8.).floor().as_ivec3(),
                ((p + 7.) / 8.).floor().as_ivec3(),
            );
            let close = (a.z..=z.z)
                .any(|z1| (a.y..=z.y).any(|y| (a.x..=z.x).any(|x| full(IVec3::new(x, y, z1)))));
            if !close {
                continue;
            }
            let start = link.point(b.as_vec3() + 0.5);
            let base = crate::index(b);
            for k in (0..CELLS).filter(|k| self.hull.cells[base + k] != 0) {
                let q = start
                    + steps[0] * (k % 8) as f32
                    + steps[1] * (k / 8 % 8) as f32
                    + steps[2] * (k / 64) as f32;
                if o.hull.get(q.floor().as_ivec3()) != 0 {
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
            let all = met.iter().map(|q| (*q + by).floor().as_ivec3());
            all.filter(|p| o.hull.get(*p) != 0).count() as f32
        };
        let better = stuck(-deep) - stuck(deep);
        // Which side they came from. Once they bounce the speed says the opposite,
        // so go by the first moment of the contact for as long as it lasts.
        let side = if self.slot == 0 { 1. } else { -1. };
        let known = self.touch.1 * side;
        let lean = if better != 0. {
            better
        } else if self.touch.0 > 0. && known.dot(out).abs() > 0.6 {
            known.dot(out)
        } else if rush.dot(out).abs() > 0.05 {
            -rush.dot(out)
        } else {
            (self.flight.pos - at).dot(out)
        };
        out *= lean.signum();
        self.touch = (TOUCH, out * side);
        let depth = size[axis].min(12.) * 0.05;
        let give = |f: &Flight, (m, i): (f32, Mat3), d: Vec3| {
            let t = f.attitude.inverse() * (at - f.pos).cross(d);
            1. / m + (f.attitude * (i * t)).cross(at - f.pos).dot(d)
        };
        let ours = self.heft();
        let theirs = self.visit(|s| s.heft()).unwrap();
        let o = self.other.as_mut().unwrap();
        let share = theirs.0 / (ours.0 + theirs.0);
        self.flight.pos += out * depth * 0.4 * share;
        o.flight.pos -= out * depth * 0.4 * (1. - share);
        let hit = -rush.dot(out);
        if hit <= 0. {
            return;
        }
        let ease = give(&self.flight, ours, out) + give(&o.flight, theirs, out);
        let slide = rush + out * hit;
        let push = 1.1 * hit / ease;
        let kick = out * push - slide.clamp_length_max(1.) * push * 0.2;
        self.shove(at, kick);
        self.visit(|s| s.shove(at, -kick));
        if hit > 0.5 {
            self.each_crew(|s| s.notify(format!("COLLISION   {hit:.1} M/S")));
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
        let gone = self.fall_apart();
        self.fracture();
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
    /// Whether the ship can still act: power, drive and helm.
    pub fn vital(&self) -> [(&'static str, bool); 3] {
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
        ]
    }
}
