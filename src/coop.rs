//! Two people on one ship. Both computers run the whole simulation and trade
//! nothing but controls, so everything here has to come out the same on both:
//! the same frames in the same order always give the same shift.
use crate::{
    flight::Input,
    sensors::Key,
    ship::Role,
    sim::{Mode, Sim, Tool},
    track::Target,
};
use glam::Vec3;
/// Things people do once rather than hold down.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    /// Left and right mouse button.
    Primary,
    Secondary,
    /// F: take or leave a station, or handle something.
    Interact,
    Hatch,
    /// Z: drift damping at the helm, suit assist elsewhere.
    Assist,
    /// R: free spin at the helm. On foot, change what is in hand for what is ahead, or put
    /// it there.
    Spin,
    /// R held: let go of what is in hand.
    Drop,
    /// The key of a place on them held: change what is there for what is ahead.
    Trade(u8),
    /// T: lock on.
    Lock,
    Follow,
    Lamp,
    Snap,
    Draw(u8),
    /// Along the list of contacts.
    Cycle(i8),
    /// Zoom, or the width of the cut.
    Wheel(f32),
    Refill,
    /// F8: a small hole in whatever is ahead.
    Prick,
    /// J: lock onto the ring that leads away from here.
    Exit,
    /// Four bytes of a design for the shipyard, and the end of it.
    Paper([u8; 4]),
    Order,
    /// V: a fresh magazine.
    Reload,
    /// N: the flight path on the large screen.
    Path,
    /// Something done at the sensor station.
    Sense(Key),
    /// The colors that somebody has picked. See wardrobe.rs.
    Wear([u8; 4]),
}
/// Marks the action that carries raw bytes.
const PAPER: u8 = 16;
const WEAR: u8 = 19;
const SENSE: u8 = 22;
/// The most actions that fit in one tick.
pub const BUSY: usize = 32;
/// What one person did during one tick.
#[derive(Clone, Default)]
pub struct Frame {
    pub input: Input,
    pub actions: Vec<Action>,
}
impl Frame {
    pub fn encode(&self) -> Vec<u8> {
        let i = &self.input;
        let mut out: Vec<u8> = [i.axes.x, i.axes.y, i.axes.z, i.roll]
            .map(|v| v.clamp(-1., 1.) as i8 as u8)
            .into();
        let flags = [i.brake, i.fast, i.look, i.trigger];
        out.push((0..4).map(|k| (flags[k] as u8) << k).sum());
        for t in i.turn {
            out.extend(t.to_le_bytes());
        }
        for a in self.actions.iter().take(BUSY) {
            if let Action::Paper(bytes) = *a {
                out.push(PAPER);
                out.extend(bytes);
                continue;
            }
            if let Action::Wear(bytes) = *a {
                out.push(WEAR);
                out.extend(bytes);
                continue;
            }
            if let Action::Sense(key) = *a {
                out.push(SENSE);
                out.extend(key.write());
                continue;
            }
            let (tag, value) = match *a {
                Action::Primary => (0, 0.),
                Action::Secondary => (1, 0.),
                Action::Interact => (2, 0.),
                Action::Hatch => (3, 0.),
                Action::Assist => (4, 0.),
                Action::Spin => (5, 0.),
                Action::Lock => (6, 0.),
                Action::Follow => (7, 0.),
                Action::Lamp => (8, 0.),
                Action::Snap => (9, 0.),
                Action::Draw(n) => (10, n as f32),
                Action::Cycle(n) => (11, n as f32),
                Action::Wheel(n) => (12, n),
                Action::Refill => (13, 0.),
                Action::Exit => (14, 0.),
                Action::Order => (15, 0.),
                Action::Reload => (17, 0.),
                Action::Path => (18, 0.),
                Action::Drop => (20, 0.),
                Action::Trade(n) => (21, n as f32),
                Action::Prick => (22, 0.),
                Action::Paper(_) | Action::Wear(_) | Action::Sense(_) => unreachable!(),
            };
            out.push(tag);
            out.extend(f32::to_le_bytes(value));
        }
        out
    }
    /// Several ticks' worth of controls at once.
    pub fn merge(&mut self, next: Self) {
        let before = self.input.turn;
        self.input = next.input;
        self.input.turn[0] += before[0];
        self.input.turn[1] += before[1];
        self.actions.extend(next.actions);
    }
    /// What goes on when nothing new is heard: keys stay down, the mouse is still.
    pub fn held(&self) -> Self {
        let turn = [0.; 2];
        Self {
            input: Input { turn, ..self.input },
            actions: Vec::new(),
        }
    }
    /// None for anything that no honest game would send.
    pub fn decode(b: &[u8]) -> Option<Self> {
        let real = |b: &[u8], most: f32| {
            let v = f32::from_le_bytes(b.try_into().ok()?);
            (v.abs() <= most).then_some(v)
        };
        let (head, rest) = b.split_at_checked(13)?;
        let stick = |k: usize| (head[k] as i8).clamp(-1, 1) as f32;
        let flag = |k: u8| head[4] >> k & 1 != 0;
        let input = Input {
            axes: Vec3::new(stick(0), stick(1), stick(2)),
            roll: stick(3),
            turn: [real(&head[5..9], 1e3)?, real(&head[9..13], 1e3)?],
            brake: flag(0),
            fast: flag(1),
            look: flag(2),
            trigger: flag(3),
        };
        if rest.len() % 5 != 0 || rest.len() > BUSY * 5 {
            return None;
        }
        let actions = rest.chunks(5).map(|c| {
            if c[0] == PAPER {
                return Some(Action::Paper(c[1..].try_into().ok()?));
            }
            if c[0] == SENSE {
                return Key::read(c[1..].try_into().ok()?).map(Action::Sense);
            }
            if c[0] == WEAR {
                let bytes = c[1..].try_into().ok()?;
                return crate::wardrobe::Look::read(bytes).map(|_| Action::Wear(bytes));
            }
            let v = real(&c[1..], 1e3)?;
            Some(match c[0] {
                0 => Action::Primary,
                1 => Action::Secondary,
                2 => Action::Interact,
                3 => Action::Hatch,
                4 => Action::Assist,
                5 => Action::Spin,
                6 => Action::Lock,
                7 => Action::Follow,
                8 => Action::Lamp,
                9 => Action::Snap,
                10 => Action::Draw(v as u8),
                11 => Action::Cycle(v as i8),
                12 => Action::Wheel(v),
                13 => Action::Refill,
                14 => Action::Exit,
                15 => Action::Order,
                17 => Action::Reload,
                18 => Action::Path,
                20 => Action::Drop,
                21 => Action::Trade(v as u8),
                22 => Action::Prick,
                _ => return None,
            })
        });
        Some(Self {
            input,
            actions: actions.collect::<Option<_>>()?,
        })
    }
}
/// Fold bytes into a running fingerprint.
pub fn mix(start: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(start ^ 0xcbf29ce484222325, |h, b| {
        (h ^ *b as u64).wrapping_mul(0x100000001b3)
    })
}
impl Sim {
    /// Whether the trigger is being ignored until it is let go.
    pub fn latched(&self) -> bool {
        self.latched
    }
    /// Do something for each player, from where they are.
    pub fn each_player(&mut self, f: impl FnMut(&mut Self)) {
        self.each_crew(f)
    }
    /// One tick with controls for both people, the first of them in front.
    pub fn step_both(&mut self, frames: [&Frame; 2]) {
        for f in frames {
            // Nobody does anything after blacking out.
            if self.senseless() {
                let worn = f.actions.iter().filter(|a| matches!(a, Action::Wear(_)));
                worn.for_each(|a| self.act(*a));
                self.input = Input::default();
            } else {
                for a in &f.actions {
                    self.act(*a);
                }
                self.input = f.input;
            }
            self.swap_crew();
        }
        self.tick();
    }
    pub fn act(&mut self, a: Action) {
        if let Action::Wear(bytes) = a {
            self.look = crate::wardrobe::Look::read(bytes).or(self.look);
            return;
        }
        if self.under_way() {
            return;
        }
        let on_foot = self.mode == Mode::Suit;
        let helm = self.mode == Mode::Console(Role::Bridge);
        let nav = self.mode == Mode::Console(Role::Nav);
        let drone = self.mode == Mode::Console(Role::Drone);
        let seated = self.mode == Mode::Console(Role::Passenger);
        let screen =
            (seated || on_foot && self.tool == Tool::Hands) && self.aimed_screen().is_some();
        match a {
            Action::Wear(_) => {}
            Action::Interact if self.mirror.is_some() => self.mirror = None,
            Action::Draw(n) if self.mirror.is_some() => self.restyle(n),
            Action::Primary if self.mirror.is_some() => self.restyle(crate::wardrobe::ON),
            Action::Secondary if self.mirror.is_some() => self.restyle(crate::wardrobe::BACK),
            Action::Wheel(n) if self.mirror.is_some() => self.restyle(if n > 0. { crate::wardrobe::UP } else { crate::wardrobe::DOWN }),
            Action::Spin if self.mirror.is_some() => self.restyle(crate::wardrobe::ANY),
            Action::Interact if self.talk.is_some() => self.talk = None,
            Action::Draw(n) if self.talk.is_some() => self.answer(n.max(1) as usize - 1),
            Action::Interact if on_foot && self.speak() => {}
            Action::Primary if on_foot && self.tool == Tool::Hands && self.speak() => {}
            Action::Primary => self.click(),
            Action::Secondary if self.guiding().is_some() => self.cut_link(),
            Action::Secondary if screen => self.turn_channel(-1),
            Action::Secondary if seated => {}
            Action::Secondary if on_foot && self.tap_canister() => {}
            Action::Secondary if on_foot => self.tool = Tool::Hands,
            Action::Secondary if drone => self.next_hold(),
            Action::Secondary => self.use_station(),
            Action::Interact if on_foot => self.click(),
            Action::Interact => self.use_station(),
            Action::Hatch if drone => self.dock(),
            Action::Hatch => self.hatch(),
            Action::Assist if helm => self.toggle_damping(),
            Action::Assist => self.assist = !self.assist,
            Action::Drop if on_foot => self.drop_held(),
            Action::Trade(n @ 1..=7) if on_foot => self.trade_place(n as usize),
            Action::Drop | Action::Trade(_) => {}
            Action::Spin if helm => self.toggle_spin(),
            Action::Path if helm => self.toggle_path(),
            Action::Path => {}
            Action::Spin if screen => self.join_screens(),
            Action::Spin if seated => {}
            Action::Spin if drone => self.work_bay(),
            Action::Spin if on_foot && self.aimed_drone().is_some() => self.service_drone(),
            Action::Spin if on_foot && self.at_cart() => self.work_cart(),
            Action::Spin => self.put_down(),
            Action::Sense(key) if nav => self.press(key),
            Action::Sense(_) => {}
            // The rest of the keys there are for the page. See chart.rs.
            Action::Lock | Action::Draw(_) | Action::Cycle(_) | Action::Wheel(_) if nav => {}
            Action::Lock if on_foot => self.relabel(),
            Action::Lock => self.lock_on(),
            Action::Follow if on_foot => self.grapple(),
            Action::Follow => self.toggle_follow(),
            Action::Lamp => self.flash = !self.flash,
            Action::Snap => self.snap_zoom(),
            Action::Draw(n) if seated && screen => self.set_channel(n.max(1) as usize - 1),
            Action::Draw(n) if self.on_screens() => self.watch(n.max(1) as usize - 1),
            Action::Draw(n @ 2..=3) if on_foot => self.draw_tool(n as usize - 2),
            Action::Draw(1) if on_foot => self.tool = Tool::Hands,
            Action::Draw(4) if on_foot => self.use_back(),
            Action::Draw(n @ 5..=6) if on_foot => self.pocket(n as usize - crate::carry::FIRST),
            Action::Draw(7) if on_foot => self.work_gear(),
            Action::Draw(_) => {}
            Action::Cycle(_) => {}
            Action::Wheel(n) if on_foot && self.tool == Tool::Laser => {
                self.radius = (self.radius + n).clamp(1., 4.)
            }
            Action::Wheel(n) => self.magnify(n * 0.16),
            // A debug shortcut, with no place on the job.
            Action::Refill if self.job.is_none() => self.refill(),
            Action::Refill => {}
            Action::Prick => self.prick(),
            Action::Exit if self.job.is_some() && !on_foot && self.goal().is_none() => self.notify("NOWHERE TO GO YET   /   PICK THE NEXT PLACE ON THE MAP"),
            Action::Exit if self.job.is_some() && !on_foot => self.set_lock(Some(Target::Gate)),
            Action::Exit => {}
            Action::Paper(bytes) => self.order_part(bytes),
            Action::Order => self.order_done(),
            Action::Reload => self.reload(),
        }
        // The press that takes a gun must be let go before it can fire.
        if on_foot && self.mode != Mode::Suit {
            self.latched = true;
        }
    }
    /// Fingerprint of everything that matters. Both computers compare theirs, so
    /// that a difference is noticed before it is argued about. Take it with the
    /// first crew member in front.
    pub fn digest(&mut self) -> u64 {
        let mut h = 0;
        let mut add = |v: &[f32]| h = mix(h, bytemuck::cast_slice(v));
        add(&[self.timer]);
        for b in &self.debris.bodies {
            add(&b.pos.to_array());
            add(&b.rotation.to_array());
            add(&[b.cells as f32, b.rest.is_some() as u8 as f32]);
        }
        if let Some(j) = &self.job {
            add(&[j.number as f32, j.bank, j.finds.len() as f32]);
            add(&[j.place as u8 as f32, j.hush]);
            add(&[j.page as f32]);
            add(&j.cart.digest());
            if let Some(h) = &j.haul {
                add(&[h.crates.len() as f32, h.paid.len() as f32, h.earned]);
                add(&[h.here as u8 as f32, h.unloading as u8 as f32]);
            }
            Self::story_digest(j, &mut add);
            add(&j.run.digest());
            add(&[j.bridge.out, j.bridge.air, j.bridge.leaving as u8 as f32]);
            if let Some(t) = &j.trip {
                add(&[t.leg as u8 as f32, t.t]);
            }
        }
        let reach = self.scanned().unwrap_or(-1.);
        add(&[reach]);
        add(&self.nav.digest());
        add(&[self.keys as u8 as f32, self.ship.meter.page as f32]);
        for h in &self.hatches {
            add(&[h.locked as u8 as f32, h.closing as u8 as f32, h.idle, h.boards.len() as f32]);
        }
        let other = self.others().flat_map(|o| &o.ship.pods);
        for p in self.ship.pods.iter().chain(other) {
            if p.system == crate::modules::System::Viewing {
                add(&p.walls.feed.map(f32::from));
                add(&p.walls.joined.map(|j| j as u8 as f32));
            }
        }
        if let Some(j) = &self.job {
            add(&[j.wormhole.open, j.wormhole.to.0 as f32, j.wormhole.to.1 as f32]);
        }
        for u in &self.units {
            add(&[u.port as f32, u.left, u.kind as f32]);
        }
        for t in &self.ordnance.torpedoes {
            add(&t.pos.to_array());
            add(&t.rotation.to_array());
        }
        for s in &self.ordnance.shots {
            add(&s.pos.to_array());
        }
        for f in &self.foes {
            add(&f.person.pos.to_array());
            add(&f.person.crew.health.parts);
            add(&f.person.crew.health.remains);
            add(&f.person.crew.health.open.map(|o| o as u8 as f32));
            add(&[f.person.slot as f32, f.loot.is_some() as u8 as f32]);
        }
        add(&[self.truce]);
        for (slot, e) in self.sent() {
            add(&[slot as f32]);
            add(&e.digest());
        }
        for f in self.fights() {
            add(&[f.slot as f32, f.crew as f32, f.won as u8 as f32]);
        }
        for c in &self.charges {
            add(&[c.left]);
        }
        add(&[self.job.as_ref().map_or(0., |j| j.unlocked.len() as f32)]);
        for r in &self.rifts {
            add(&r.digest());
        }
        self.each_crew(|s| {
            add(&s.pos.to_array());
            add(&s.velocity.to_array());
            add(&s.head.to_array());
            let role = match s.mode {
                Mode::Suit => 0.,
                Mode::Console(r) => 1. + r as u8 as f32,
            };
            let lock = match s.lock {
                None => 0.,
                Some(Target::Ship(n)) => 1. + n as f32,
                Some(_) => -1.,
            };
            add(&[role, lock, s.foam.left as f32, s.weld.chips.len() as f32]);
            add(&[s.weld.wire as f32]);
            let (kind, left) = s.back.map_or((-1., 0), |p| (p.kind as f32, p.left));
            add(&[kind, left as f32, s.weld.out]);
            add(&s.pockets.each_ref().map(|p| p.as_ref().map_or(-1., |p| p.kind as f32)));
            add(&[s.gear.map_or(-1., |k| k as f32)]);
            let [a, b] = s.belt.map(|t| t.map_or(0., |t| t as u8 as f32));
            add(&[s.tool as u8 as f32, a, b]);
            add(&[s.crew.gasping, s.crew.tank, s.crew.charge, s.crew.suited as u8 as f32]);
            add(&s.crew.health.parts);
            add(&s.crew.health.remains);
            add(&s.crew.health.open.map(|o| o as u8 as f32));
            add(&s.crew.health.made.map(|m| m as u8 as f32));
            add(&s.crew.health.scars.map(|o| o as u8 as f32));
            add(&[s.crew.sealing.map_or(-1., |w| w.t)]);
            add(&[s.crew.mask, s.arms.bottle, s.arms.pistol.all() as f32]);
            add(&[s.crew.health.strain, s.arms.shotgun.all() as f32]);
            add(&[s.pressure().unwrap_or(-1.)]);
            let (who, talk) = s.talk.map_or((0, 0), |t| (t.who, t.talk));
            add(&[who as f32, talk as f32]);
            let look = s.look.map_or([255; 4], |l| l.bytes());
            add(&look.map(f32::from));
            add(&[s.mirror.is_some() as u8 as f32]);
        });
        let own = (
            (&self.flight, &self.hull, &self.ship, &self.items, &self.arm),
            &self.press,
            (&self.fleet, &self.bots, &self.depot),
            (self.slot, self.peace, self.prey),
        );
        let others = self.others().map(|o| {
            (
                (&o.flight, &o.hull, &o.ship, &o.items, &o.arm),
                &o.press,
                (&o.fleet, &o.bots, &o.depot),
                (o.slot, o.peace, o.prey),
            )
        });
        let ships: Vec<_> = std::iter::once(own).chain(others).collect();
        for (_, _, (x, bots, depot), (slot, peace, prey)) in &ships {
            let prey = prey.map_or(-1., |n| n as f32);
            add(&[*slot as f32, *peace as u8 as f32, prey]);
            for d in &x.all {
                add(&d.digest());
            }
            add(&[x.orders.len() as f32]);
            for b in bots.digest() {
                add(&b);
            }
            add(&depot.digest());
        }
        for ((f, hull, ship, items, arm), press, ..) in ships {
            add(&[press.tonnes()]);
            for suit in ship.pods.iter().flat_map(|p| p.suits) {
                let (color, tank) = suit.map_or((-1., 0.), |s| (s.color as f32, s.tank));
                add(&[color, tank]);
            }
            add(&press.stock);
            add(&[press.ice, press.work, press.product as f32, press.spot as f32]);
            for (a, b) in [press.want, press.order].into_iter().flatten() {
                add(&[a as f32, b as f32]);
            }
            add(&press.metals);
            if let Some(a) = arm {
                add(&a.at.to_array());
                add(&a.turn.to_array());
            }
            add(&f.pos.to_array());
            add(&f.velocity.to_array());
            add(&f.omega.to_array());
            add(&f.attitude.to_array());
            for p in &ship.pods {
                add(&[p.temp, p.charge, p.fuel, p.rounds, p.start, p.spin]);
            }
            for i in items.iter() {
                add(&i.pos.to_array());
                add(&[i.pack.len() as f32]);
            }
            // Bit patterns are as good as numbers here.
            add(bytemuck::cast_slice(&hull.counts));
        }
        h
    }
}
