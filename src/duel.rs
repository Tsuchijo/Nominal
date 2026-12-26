//! Two people, a ship each. Both computers run the whole simulation and trade
//! nothing but controls, so everything here has to come out the same on both:
//! the same frames in the same order always give the same battle.
use crate::{
    encounter::{Crew, Vessel},
    flight::Input,
    modules::System,
    parts::Design,
    ship::{Device, Role},
    sim::{Mode, Sim, Tool, DT},
    track::Target,
};
use glam::{Quat, Vec3};
/// Metres between the ships at the start.
pub const APART: f32 = 240.;
/// Seconds a ship has to be helpless before it has lost. Long enough to reset a
/// breaker.
pub const GRACE: f32 = 10.;
#[derive(Default)]
pub struct Duel {
    /// How long each ship has been unable to fly or shoot.
    pub down: [f32; 2],
    /// Set once it is decided. None inside means neither ship is left.
    pub over: Option<Option<usize>>,
    /// It was decided by somebody running out of air.
    pub blackout: bool,
}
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
    /// R: free spin at the helm, or put the tool away.
    Spin,
    /// T: lock on, or the next contact at the radar.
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
}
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
        for a in self.actions.iter().take(32) {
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
            };
            out.push(tag);
            out.extend(f32::to_le_bytes(value));
        }
        out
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
        if rest.len() % 5 != 0 || rest.len() > 32 * 5 {
            return None;
        }
        let actions = rest.chunks(5).map(|c| {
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
    /// Both ships facing each other, with a crew member aboard each. The first
    /// is in front, and stays there between ticks on both computers.
    pub fn duel(designs: [&Design; 2]) -> Self {
        let [mut a, mut b] = designs.map(Self::from_design);
        for s in [&mut a, &mut b] {
            s.message = "TAKE THE HELM   /   THE ENEMY IS DEAD AHEAD".into();
        }
        a.flight.pos = Vec3::Z * APART * 0.5;
        b.flight.pos = Vec3::NEG_Z * APART * 0.5;
        b.flight.attitude = Quat::from_rotation_y(std::f32::consts::PI);
        b.id = 1;
        b.slot = 1;
        b.mine = false;
        b.name = "ENEMY SHIP";
        a.mate = Some(Box::new(Crew::from(&b)));
        a.other = Some(Box::new(Vessel::from(b)));
        a.duel = Some(Duel::default());
        a
    }
    /// Whether the trigger is being ignored until it is let go.
    pub fn latched(&self) -> bool {
        self.latched
    }
    /// Do something for each player, from where they are.
    pub fn each_player(&mut self, f: impl FnMut(&mut Self)) {
        self.each_crew(f)
    }
    /// One tick of a duel.
    pub fn step_duel(&mut self, frames: [&Frame; 2]) {
        for f in frames {
            for a in &f.actions {
                self.act(*a);
            }
            self.input = f.input;
            self.swap_crew();
        }
        self.tick();
        self.judge();
    }
    pub fn act(&mut self, a: Action) {
        let on_foot = self.mode == Mode::Suit;
        let helm = self.mode == Mode::Console(Role::Bridge);
        let nav = self.mode == Mode::Console(Role::Nav);
        match a {
            Action::Primary => self.click(),
            Action::Secondary if self.guiding().is_some() => self.cut_link(),
            Action::Secondary if on_foot => self.tool = Tool::Hands,
            Action::Secondary => self.use_station(),
            Action::Interact if on_foot => self.click(),
            Action::Interact => self.use_station(),
            Action::Hatch => self.hatch(),
            Action::Assist if helm => {
                self.flight.damp = !self.flight.damp;
                let on = if self.flight.damp { "ON" } else { "OFF" };
                self.notify(format!("DRIFT DAMPING   /   {on}"));
            }
            Action::Assist => self.assist = !self.assist,
            Action::Spin if helm => {
                let free = !self.flight.free;
                self.flight.set_free(free);
                self.follow = false;
                self.notify(if free {
                    "FREE SPIN   /   THE SHIP KEEPS TURNING"
                } else {
                    "POINT TO STEER"
                });
            }
            Action::Spin => self.stash_tool(),
            Action::Lock if nav => self.cycle(1),
            Action::Lock if !on_foot => self.lock_on(),
            Action::Follow if !on_foot => self.toggle_follow(),
            Action::Lock | Action::Follow => {}
            Action::Lamp => self.flash = !self.flash,
            Action::Snap => self.snap_zoom(),
            Action::Draw(n) => self.draw_tool(match n {
                2 => Tool::Laser,
                3 => Tool::Foam,
                4 => Tool::Saw,
                5 => Tool::Weld,
                _ => Tool::Hands,
            }),
            Action::Cycle(n) if nav => self.cycle(n as i32),
            Action::Cycle(_) => {}
            Action::Wheel(n) if on_foot && self.tool == Tool::Laser => {
                self.radius = (self.radius + n).clamp(2., 17.)
            }
            Action::Wheel(n) => self.magnify(n * 0.16),
            // A debug shortcut has no place in a fight.
            Action::Refill if self.duel.is_none() => self.refill(),
            Action::Refill => {}
        }
        // The press that takes a gun must be let go before it can fire.
        if on_foot && self.mode != Mode::Suit {
            self.latched = true;
        }
    }
    /// Whether this ship can still do anything to win: fly, or shoot.
    pub fn able(&self) -> bool {
        let ship = &self.ship;
        let power = ship.supply && !ship.tripped;
        let helm = ship
            .pods
            .iter()
            .any(|p| p.spec.role == Role::Bridge && p.terminal);
        let moves = ship.live(Device::Propulsion) || ship.live(Device::Rcs);
        let armed = self.guns.iter().any(|g| {
            let p = &ship.pods[g.pod];
            p.terminal
                && ship.live_at(g.device(), p.spec.id)
                && (power || g.kind == System::Chaingun)
                && (g.kind == System::Beam
                    || p.rounds >= 1.
                    || self.reserve(g.pod).next().is_some())
        });
        armed || power && helm && moves && ship.live(Device::Guidance)
    }
    fn judge(&mut self) {
        let Some(mut d) = self.duel.take() else {
            return;
        };
        if d.over.is_none() {
            let here = (self.slot, self.able());
            let there = self.visit(|s| (s.slot, s.able()));
            for (slot, able) in std::iter::once(here).chain(there) {
                d.down[slot] = if able { 0. } else { d.down[slot] + DT };
            }
            let mut fainted = [false; 2];
            self.each_crew(|s| fainted[s.id] = s.crew.lost);
            d.blackout = fainted != [false; 2];
            let beaten = if d.blackout {
                fainted
            } else {
                d.down.map(|t| t >= GRACE)
            };
            d.over = match beaten {
                [false, false] => None,
                [true, true] => Some(None),
                [a, _] => Some(Some(a as usize)),
            };
        }
        self.duel = Some(d);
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
        }
        for t in &self.ordnance.torpedoes {
            add(&t.pos.to_array());
            add(&t.rotation.to_array());
        }
        for s in &self.ordnance.shots {
            add(&s.pos.to_array());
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
                Some(Target::Ship) => 1.,
                Some(_) => 2.,
            };
            add(&[role, lock, s.foam.left as f32, s.weld.left as f32]);
            add(&[s.crew.gasping, s.crew.suited as u8 as f32]);
            add(&[s.pressure().unwrap_or(-1.)]);
        });
        let ships = [
            Some((&self.flight, &self.hull, &self.ship, &self.items)),
            self.other
                .as_ref()
                .map(|o| (&o.flight, &o.hull, &o.ship, &o.items)),
        ];
        for (f, hull, ship, items) in ships.into_iter().flatten() {
            add(&f.pos.to_array());
            add(&f.velocity.to_array());
            add(&f.omega.to_array());
            add(&f.attitude.to_array());
            for p in &ship.pods {
                add(&[p.temp, p.charge, p.fuel, p.rounds]);
            }
            for i in items.iter() {
                add(&i.pos.to_array());
            }
            // Bit patterns are as good as numbers here.
            add(bytemuck::cast_slice(&hull.counts));
        }
        h
    }
}
