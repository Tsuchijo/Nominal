//! What people carry to fight with, and against fire: a pistol, a shotgun, an
//! extinguisher, and charges that blow a way in. Also what they patch themselves
//! up with.
use crate::{
    encounter::Strike,
    flight::Input,
    gunnery::Shot,
    sim::{Mode, Sim, Tool, DT},
    torpedo::Flash,
};
use glam::{IVec3, Vec3};
/// How one hand weapon works. Everything to adjust for gameplay balance.
#[derive(Clone, Copy, Debug)]
pub struct Make {
    /// Rounds in a magazine, and all that somebody carries.
    pub clip: u32,
    pub most: u32,
    /// Seconds between shots, and to change magazines.
    cycle: f32,
    reload: f32,
    pellets: u32,
    /// How far they stray, in radians.
    spread: f32,
    /// Share of a torso that one takes.
    harm: f32,
    /// Speed it gives whoever fires it, in cells per second.
    kick: f32,
}
pub const PISTOL: Make = Make {
    clip: 12,
    most: 60,
    cycle: 0.22,
    reload: 1.4,
    pellets: 1,
    spread: 0.008,
    harm: 0.3,
    kick: 4.,
};
pub const SHOTGUN: Make = Make {
    clip: 6,
    most: 30,
    cycle: 0.85,
    reload: 2.4,
    pellets: 9,
    spread: 0.06,
    harm: 0.14,
    kick: 22.,
};
/// Metres per second, and seconds before a round is spent.
const SPEED: f32 = 280.;
const LIFE: f32 = 0.8;
/// Seconds of spray in a full extinguisher, how far that reaches in cells, how
/// wide, and how quickly it puts a fire out.
pub const BOTTLE: f32 = 14.;
const REACH: f32 = 75.;
const CONE: f32 = 0.3;
const DOUSE: f32 = 1.1;
/// Seconds of oxygen in an emergency pack.
pub const PACK: f32 = 120.;
/// Farthest a charge can be stuck on, the seconds until it goes off, the hole it
/// makes and how deep, in cells. A docked wall is about twenty thick.
const ARM: f32 = 48.;
pub const FUSE: f32 = 5.;
const HOLE: f32 = 15.;
const DEPTH: f32 = 26.;
impl Tool {
    pub fn make(self) -> Option<Make> {
        match self {
            Tool::Pistol => Some(PISTOL),
            Tool::Shotgun => Some(SHOTGUN),
            _ => None,
        }
    }
    /// What a full one holds, in the units that items keep.
    pub fn full(self) -> Option<u32> {
        match self {
            Tool::Foam => Some(crate::foam::FULL),
            Tool::Weld => Some(crate::weld::FULL),
            Tool::Wire => Some(crate::weld::SPOOL),
            Tool::Extinguisher => Some(100),
            _ => self.make().map(|m| m.most),
        }
    }
}
/// Rounds in a weapon and in the pockets.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Rounds {
    pub clip: u32,
    pub spare: u32,
}
impl Rounds {
    pub fn all(&self) -> u32 {
        self.clip + self.spare
    }
    fn of(n: u32, m: Make) -> Self {
        let clip = n.min(m.clip);
        Self {
            clip,
            spare: n - clip,
        }
    }
}
#[derive(Clone, Default, Debug)]
pub struct Arms {
    pub pistol: Rounds,
    pub shotgun: Rounds,
    /// Seconds of spray left.
    pub bottle: f32,
    /// Seconds until the next shot, and until a magazine is in.
    wait: f32,
    pub reloading: f32,
    /// Spraying right now.
    pub spraying: bool,
}
impl Arms {
    pub fn rounds(&self, t: Tool) -> Rounds {
        match t {
            Tool::Shotgun => self.shotgun,
            _ => self.pistol,
        }
    }
    fn hold(&mut self, t: Tool) -> &mut Rounds {
        match t {
            Tool::Shotgun => &mut self.shotgun,
            _ => &mut self.pistol,
        }
    }
    /// Take up a tool that has `left` in it.
    pub(crate) fn take(&mut self, t: Tool, left: Option<u32>) {
        if let Some(m) = t.make() {
            *self.hold(t) = Rounds::of(left.unwrap_or(m.most), m);
        } else if t == Tool::Extinguisher {
            self.bottle = left.unwrap_or(100) as f32 * 0.01 * BOTTLE;
        }
    }
    pub(crate) fn empty(&mut self, t: Tool) {
        self.hold(t).clip = 0;
    }
    /// What is left in one, for putting it away.
    pub(crate) fn left(&self, t: Tool) -> Option<u32> {
        if t == Tool::Extinguisher {
            return Some((self.bottle / BOTTLE * 100.).ceil() as u32);
        }
        t.make().map(|_| self.rounds(t).all())
    }
}
/// A charge stuck to a hull, in the cells of that ship.
#[derive(Clone, Copy, Debug)]
pub struct Charge {
    pub slot: usize,
    pub at: Vec3,
    /// Into the wall.
    pub dir: Vec3,
    pub left: f32,
}
impl Sim {
    pub fn weapon(&self) -> Option<Make> {
        self.tool.make()
    }
    /// Put in a fresh magazine.
    pub fn reload(&mut self) {
        let Some(m) = self.weapon().filter(|_| self.mode == Mode::Suit) else {
            return;
        };
        let r = self.arms.rounds(self.tool);
        if self.arms.reloading > 0. || r.clip >= m.clip {
            return;
        }
        if r.spare == 0 {
            if self.remaining <= 0. {
                self.notify("NO ROUNDS LEFT   /   FIND A ROUNDS BOX");
            }
            return;
        }
        // One hand takes longer.
        let slow = if self.crew.health.hands() < 2 { 2. } else { 1. };
        self.arms.reloading = m.reload * slow;
    }
    /// Fill the pockets from a box, for each weapon on the belt.
    pub(crate) fn restock_arms(&mut self) {
        for t in [Tool::Pistol, Tool::Shotgun] {
            if let Some(m) = t.make().filter(|_| self.has(t)) {
                let r = self.arms.hold(t);
                r.spare = m.most - r.clip;
            }
        }
    }
    pub fn short_of_rounds(&self) -> bool {
        [Tool::Pistol, Tool::Shotgun].iter().any(|&t| {
            let most = t.make().map_or(0, |m| m.most);
            self.has(t) && self.arms.rounds(t).all() < most
        })
    }
    pub(crate) fn step_arms(&mut self, i: Input) {
        self.arms.wait = (self.arms.wait - DT).max(0.);
        self.arms.spraying = false;
        let on_foot = self.mode == Mode::Suit;
        if self.arms.reloading > 0. {
            self.arms.reloading -= DT;
            let make = self.weapon().filter(|_| on_foot);
            let Some(m) = make else {
                self.arms.reloading = 0.;
                return;
            };
            if self.arms.reloading > 0. {
                return;
            }
            let r = self.arms.hold(self.tool);
            *r = Rounds::of(r.all(), m);
        }
        if !i.trigger || !on_foot {
            return;
        }
        let armed = self.tool == Tool::Extinguisher || self.weapon().is_some();
        if armed && self.crew.health.hands() == 0 {
            if self.remaining <= 0. {
                self.maimed();
            }
            return;
        }
        if self.tool == Tool::Extinguisher {
            return self.douse();
        }
        let Some(m) = self.weapon().filter(|_| self.arms.wait <= 0.) else {
            return;
        };
        if self.on_station_deck() {
            if self.remaining <= 0. {
                self.notify("NOT ON THE STATION");
            }
            return;
        }
        if self.arms.rounds(self.tool).clip == 0 {
            return self.reload();
        }
        let r = self.arms.hold(self.tool);
        r.clip -= 1;
        self.arms.wait = m.cycle;
        self.discharge(m);
    }
    fn discharge(&mut self, m: Make) {
        let [ahead, right, up] = self.basis();
        // A bead on whatever is in the middle of the view.
        let muzzle = self.pos + ahead * 5. + right * 2.5 - up * 2.5;
        let far = self.strike(self.pos, ahead, 400.);
        let aim = self.pos + ahead * far.map_or(400., |h| h.range.max(12.));
        let clear = self.strike(self.pos, muzzle - self.pos, 7.).is_none();
        let muzzle = if clear { muzzle } else { self.pos };
        let way = self.flight.attitude * (aim - muzzle).normalize_or(ahead);
        let (from, own) = (self.global(muzzle), self.drift(self.global(muzzle)));
        let sway = self.crew.health.tremor();
        for _ in 0..m.pellets {
            let d = self.scatter(way, m.spread + sway);
            self.ordnance.shots.push(Shot {
                gunner: self.id,
                harm: Some(m.harm),
                life: LIFE,
                radius: 0.4,
                ..Shot::shell(from, own + d * SPEED, self.slot)
            });
        }
        let tip = from + way * 0.25;
        self.ordnance.flashes.push(Flash {
            a: tip,
            b: tip,
            age: 0.,
            life: 0.05,
            size: 0.14,
            hot: true,
        });
        self.velocity -= ahead * m.kick;
    }
    /// Hold the extinguisher on something.
    fn douse(&mut self) {
        if self.arms.bottle <= 0. {
            if self.remaining <= 0. {
                self.notify("EXTINGUISHER EMPTY   /   SWAP IT FOR ANOTHER");
            }
            return;
        }
        self.arms.bottle = (self.arms.bottle - DT).max(0.);
        self.arms.spraying = true;
        let ahead = self.basis()[0];
        // It pushes back.
        self.velocity -= ahead * 14. * DT;
        let eye = self.pos;
        let hull = &self.hull;
        for f in &mut self.fires {
            let to = f.pos - eye;
            let near = to.length() < REACH && to.angle_between(ahead) < CONE.max(6. / to.length());
            let wall = hull.pick_within(eye, to.normalize_or_zero(), to.length() - 7.);
            if near && wall.is_none() {
                f.size -= DOUSE * DT;
            }
        }
        self.fires.retain(|f| f.size > 0.);
    }
    /// Where a charge in hand would go.
    pub fn aimed_wall(&self) -> Option<Strike> {
        let hit = self.strike(self.pos, self.basis()[0], ARM)?;
        (!self.at_station()).then_some(hit)
    }
    pub(crate) fn plant(&mut self) -> bool {
        let Some(hit) = self.aimed_wall() else {
            return false;
        };
        let slot = if hit.other { 1 - self.slot } else { self.slot };
        self.charges.push(Charge {
            slot,
            at: hit.at - hit.dir,
            dir: hit.dir,
            left: FUSE,
        });
        self.notify("CHARGE SET   /   GET BACK");
        true
    }
    pub(crate) fn step_charges(&mut self) {
        let mut due = Vec::new();
        self.charges.retain_mut(|c| {
            c.left -= DT;
            if c.left <= 0. {
                due.push(*c);
            }
            c.left > 0.
        });
        for c in due {
            // The ship may have gone while it burned down.
            if c.slot != self.slot && self.other.is_none() {
                continue;
            }
            self.aboard(c.slot != self.slot, |s| s.breach_wall(c));
        }
    }
    fn breach_wall(&mut self, c: Charge) {
        self.gouge(c.at - c.dir * 3., c.at + c.dir * DEPTH, HOLE);
        self.crack();
        let at = self.global(c.at);
        for (life, size, hot) in [(0.5, 1.6, true), (0.15, 3., false)] {
            self.ordnance.flashes.push(Flash {
                a: at,
                b: at,
                age: 0.,
                life,
                size,
                hot,
            });
        }
        let kill = "A BREACHING CHARGE";
        self.concuss(c.at - c.dir * 4., 26., 1.1, kill);
        self.concuss(c.at + c.dir * (DEPTH + 6.), 30., 0.8, kill);
        self.spall(c.at + c.dir * DEPTH, c.dir, 26);
    }
    /// Patch up whoever is in view, or else oneself. False if nobody needs it.
    pub(crate) fn patch_up(&mut self) -> bool {
        let Some(id) = self.patient() else {
            return false;
        };
        let own = id == self.id;
        if let Some(c) = self.body_of(id) {
            c.health.treat();
        }
        self.tell(id, "PATCHED UP");
        if !own {
            self.notify("THEY WILL LIVE");
        }
        true
    }
    pub fn patient(&self) -> Option<usize> {
        let d = self.basis()[0];
        let mate = self.mate.as_ref().filter(|m| !m.crew.health.whole());
        let near = mate.and_then(|m| {
            let (_, f) = self.folk().into_iter().find(|f| f.0 == m.id)?;
            f.meet(self.pos, self.pos + d * 60., 4.)?;
            Some(m.id)
        });
        near.or((!self.crew.health.whole()).then_some(self.id))
    }
}
/// Damage of the heavier things that fly about, and what to call them.
pub(crate) fn wounds(s: &Shot) -> (f32, &'static str) {
    match s.harm {
        Some(h) => (h, "GUNFIRE"),
        None if s.slug => (3., "A RAILGUN SLUG"),
        None => (0.7, "CANNON FIRE"),
    }
}

/// Drawn like people, as models of their own.
const PROPS: [(Tool, IVec3); 3] = [
    (Tool::Pistol, IVec3::new(1, 3, 6)),
    (Tool::Shotgun, IVec3::new(1, 4, 16)),
    (Tool::Extinguisher, IVec3::new(3, 9, 4)),
];
/// Size of the model of a tool, and where that begins among `props`.
pub fn prop(tool: Tool) -> Option<(IVec3, usize)> {
    let mut at = 0;
    for (t, size) in PROPS {
        if t == tool {
            return Some((size, at));
        }
        at += (size.element_product() as usize).next_multiple_of(4);
    }
    None
}
pub fn props() -> Vec<u8> {
    // The muzzle is toward -Z.
    let look = |tool, p: IVec3| match tool {
        Tool::Pistol => match (p.y, p.z) {
            (2, 0..=4) => 3,
            (1, 3..=4) => 4,
            (0, 4..=5) => 4,
            _ => 0,
        },
        Tool::Shotgun => match (p.y, p.z) {
            (3, 0..=10) => 3,
            (2, 0..=9) if (3..=7).contains(&p.z) => 5,
            (2, 0..=9) => 4,
            (2, 10..=12) | (3, 11) => 3,
            (1, 11..=15) | (0, 14..=15) => 5,
            _ => 0,
        },
        _ => match (p.y, p.z) {
            (0..=5, 1..) => 5,
            (6, 2) if p.x == 1 => 4,
            (7, 0..=3) if p.x == 1 => 4,
            (8, 1..=3) if p.x == 1 => 2,
            _ => 0,
        },
    };
    let mut out = Vec::new();
    for (tool, size) in PROPS {
        for z in 0..size.z {
            for y in 0..size.y {
                for x in 0..size.x {
                    out.push(look(tool, IVec3::new(x, y, z)));
                }
            }
        }
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}
