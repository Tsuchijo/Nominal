//! What people carry to fight with, and against fire: a pistol, a shotgun, an
//! extinguisher, and charges that blow a way in. Also what they patch themselves
//! up with.
use crate::{
    encounter::Strike,
    flight::Input,
    gunnery::Shot,
    sim::{Mode, Sim, Tool, DT},
    tune::*,
};
use glam::{IVec3, Vec3};
/// How one hand weapon works. The numbers are in balance.toml.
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
    pub harm: f32,
    /// Speed it gives whoever fires it, in cells per second.
    kick: f32,
    /// Metres per second, and seconds before a round is spent.
    speed: f32,
    life: f32,
}
impl Make {
    fn pistol() -> Self {
        Self {
            clip: PISTOL_CLIP.count() as u32,
            most: PISTOL_MOST.count() as u32,
            cycle: PISTOL_CYCLE.get(),
            reload: PISTOL_RELOAD.get(),
            pellets: PISTOL_PELLETS.count() as u32,
            spread: PISTOL_SPREAD.get(),
            harm: PISTOL_HARM.get(),
            kick: PISTOL_KICK.get(),
            speed: PISTOL_SPEED.get(),
            life: PISTOL_LIFE.get(),
        }
    }
    fn shotgun() -> Self {
        Self {
            clip: SHOTGUN_CLIP.count() as u32,
            most: SHOTGUN_MOST.count() as u32,
            cycle: SHOTGUN_CYCLE.get(),
            reload: SHOTGUN_RELOAD.get(),
            pellets: SHOTGUN_PELLETS.count() as u32,
            spread: SHOTGUN_SPREAD.get(),
            harm: SHOTGUN_HARM.get(),
            kick: SHOTGUN_KICK.get(),
            speed: SHOTGUN_SPEED.get(),
            life: SHOTGUN_LIFE.get(),
        }
    }
}
/// Seconds of oxygen in an emergency pack.
pub const PACK: f32 = 120.;
/// Farthest a charge can be stuck on, in cells.
const ARM: f32 = 48.;
impl Tool {
    pub fn make(self) -> Option<Make> {
        match self {
            Tool::Pistol => Some(Make::pistol()),
            Tool::Shotgun => Some(Make::shotgun()),
            _ => None,
        }
    }
    /// What a full one holds, in the units that items keep.
    pub fn full(self) -> Option<u32> {
        match self {
            Tool::Foam => Some(crate::foam::FULL),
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
            self.bottle = left.unwrap_or(100) as f32 * 0.01 * SPRAY_TIME.get();
        }
    }
    /// Fill one up.
    pub fn take_full(&mut self, t: Tool) {
        self.take(t, None);
    }
    pub(crate) fn empty(&mut self, t: Tool) {
        self.hold(t).clip = 0;
    }
    /// What is left in one, for putting it away.
    pub(crate) fn left(&self, t: Tool) -> Option<u32> {
        if t == Tool::Extinguisher {
            return Some((self.bottle / SPRAY_TIME.get() * 100.).ceil() as u32);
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
    /// Made for asteroids.
    pub blast: bool,
}
impl Sim {
    pub fn weapon(&self) -> Option<Make> {
        self.tool.make()
    }
    /// How far they are with a fresh magazine, from 0 to 1.
    pub fn reloaded(&self) -> f32 {
        self.weapon().map_or(0., |m| 1. - self.arms.reloading / (m.reload * self.slowed()))
    }
    /// One hand takes longer.
    fn slowed(&self) -> f32 {
        if self.crew.health.hands() < 2 { 2. } else { 1. }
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
        if r.spare == 0 && !self.pocket_rounds() {
            if self.remaining <= 0. {
                self.notify("NO ROUNDS LEFT   /   FIND A ROUNDS BOX");
            }
            return;
        }
        self.arms.reloading = m.reload * self.slowed();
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
        self.count_shot();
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
                life: m.life,
                radius: 0.4,
                by: "SMALL_ARMS",
                ..Shot::shell(from, own + d * m.speed, self.slot)
            });
        }
        let tip = from + way * 0.25;
        self.burst("muzzle", "SMALL_ARMS", tip, way, own, 1.);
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
        self.velocity -= ahead * SPRAY_PUSH.get() * DT;
        let eye = self.pos;
        let hull = &self.hull;
        for f in &mut self.fires {
            let to = f.pos - eye;
            let far = to.length();
            // Right at one's feet the cone would be too thin.
            let near = far < SPRAY_REACH.get() && to.angle_between(ahead) < SPRAY_WIDTH.get().max(6. / far);
            // It gets around and under furniture, but not through a wall.
            let solid = |n: &i32| hull.get((eye + to * (*n as f32 / far)).floor().as_ivec3()) != 0;
            let thick = || (0..(far - 4.) as i32).filter(solid).count();
            if near && thick() <= SPRAY_THROUGH.count() {
                f.size -= SPRAY_STRENGTH.get() * DT;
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
        let blast = self.carry.is_some_and(|i| self.items[i].spec().blast);
        self.charges.push(Charge {
            blast,
            slot: hit.ship,
            at: hit.at - hit.dir,
            dir: hit.dir,
            left: CHARGE_FUSE.get(),
        });
        self.count_shot();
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
            self.try_aboard(c.slot, |s| if c.blast { s.blast_rock(c) } else { s.breach_wall(c) });
        }
    }
    fn breach_wall(&mut self, c: Charge) {
        self.gouge(c.at - c.dir * 3., c.at + c.dir * CHARGE_DEPTH.get(), CHARGE_HOLE.get());
        self.crack();
        let at = self.global(c.at);
        let (dir, drift) = (self.flight.attitude * -c.dir, self.drift(at));
        self.burst("blast", "CHARGE", at, dir, drift, 1.);
        let kill = "A BREACHING CHARGE";
        self.concuss(c.at - c.dir * 4., CHARGE_SHOCK_REACH.get(), CHARGE_SHOCK.get(), kill);
        self.concuss(c.at + c.dir * (CHARGE_DEPTH.get() + 6.), 30., CHARGE_SHOCK_INSIDE.get(), kill);
        if let Some(p) = self.broke_through(c.at, c.dir, CHARGE_DEPTH.get() + 2.) {
            self.spall(p, c.dir, CHARGE_SPLINTERS.count());
        }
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
        let mate = self.mate.as_ref().filter(|m| !m.crew.lost && m.crew.health.treatable());
        let near = mate.and_then(|m| {
            let (_, f) = self.folk().into_iter().find(|f| f.0 == m.id)?;
            f.meet(self.pos, self.pos + d * 60., 4., |_| true)?;
            Some(m.id)
        });
        near.or(self.crew.health.treatable().then_some(self.id))
    }
}
/// Damage of the heavier things that fly about, and what to call them.
pub(crate) fn wounds(s: &Shot) -> (f32, &'static str) {
    match s.harm {
        Some(h) => (h, "GUNFIRE"),
        None if s.slug => (RAIL_HARM.get(), "A RAILGUN SLUG"),
        None if s.bomb => (AUTO_HARM.get(), "AN EXPLOSIVE SHELL"),
        None => (CHAIN_HARM.get(), "CANNON FIRE"),
    }
}

/// Voxels to a cell in tools, as in the hands that hold them.
pub const FINE: i32 = 3;
/// Tools have models of their own, in boxes of cells around the middle of their handle.
/// The muzzle is toward -Z. A closed hand takes up what is within 1.4 of that, so the
/// rest of a tool is above or below.
/// Without a tool it is a canister of foam, around its middle.
const PROPS: [(Option<Tool>, [f32; 3], [f32; 3]); 9] = [
    (Some(Tool::Pistol), [-0.5, -2., -4.], [0.5, 3., 1.]),
    (Some(Tool::Shotgun), [-0.5, -2., -13.], [0.5, 3., 6.]),
    (Some(Tool::Extinguisher), [-1.5, -8., -3.], [1.5, 3., 2.]),
    (Some(Tool::Laser), [-1.5, -2., -6.], [1.5, 4., 2.]),
    (Some(Tool::Foam), [-1.5, -2., -7.], [1.5, 4., 2.]),
    (Some(Tool::Saw), [-1.5, -2., -9.], [1.5, 5., 2.]),
    (Some(Tool::Weld), [-1.5, -2., -7.], [1.5, 5., 2.]),
    (Some(Tool::Drill), [-1.5, -2., -10.], [1.5, 4., 2.]),
    (None, [-2.5, -4., -2.5], [2.5, 4., 2.5]),
];
/// Where the other hand goes, from the handle, on tools that take both.
pub fn under(tool: Tool) -> Option<Vec3> {
    (tool == Tool::Shotgun).then_some(Vec3::new(0., 0.5, -5.8))
}
fn voxels(lo: [f32; 3], hi: [f32; 3]) -> IVec3 {
    ((Vec3::from(hi) - Vec3::from(lo)) * FINE as f32).round().as_ivec3()
}
/// Size of the model of a tool in voxels, where that begins among `props`, and its
/// middle from the handle.
pub fn prop(tool: Tool) -> Option<(IVec3, usize, Vec3)> {
    find(Some(tool))
}
/// The model of an item that is not a plain box: its size in voxels, where that begins
/// among `props`, and voxels to a cell. In a `small` place a shotgun is drawn smaller, or
/// it would not fit.
pub fn model(i: &crate::modules::ItemSpec, small: bool) -> Option<(IVec3, usize, f32)> {
    if i.tool.is_none() && !i.foam {
        return None;
    }
    let (size, at, _) = find(i.tool)?;
    let fine = if small && i.tool == Some(Tool::Shotgun) { 4.2 } else { FINE as f32 };
    Some((size, at, fine))
}
fn find(tool: Option<Tool>) -> Option<(IVec3, usize, Vec3)> {
    let mut at = 0;
    for (t, lo, hi) in PROPS {
        let size = voxels(lo, hi);
        if t == tool {
            return Some((size, at, (Vec3::from(lo) + Vec3::from(hi)) * 0.5));
        }
        at += (size.element_product() as usize).next_multiple_of(4);
    }
    None
}
/// Bytes of all of them.
pub fn bytes() -> usize {
    let each = PROPS.iter().map(|(_, lo, hi)| voxels(*lo, *hi).element_product() as usize);
    each.map(|n| n.next_multiple_of(4)).sum()
}
/// What a tool is made of at a place, in cells from its handle.
fn made(tool: Option<Tool>, p: Vec3) -> u8 {
    let Some(tool) = tool else { return canister(p) };
    let on = |x: f32, y: [f32; 2], z: [f32; 2]| p.x.abs() < x && (y[0]..y[1]).contains(&p.y) && (z[0]..z[1]).contains(&p.z);
    // Bars along the tool, upright, and disks that stand on edge.
    let along = |y: f32, r: f32, z: [f32; 2]| p.x.hypot(p.y - y) < r && (z[0]..z[1]).contains(&p.z);
    let post = |z: f32, r: f32, y: [f32; 2]| p.x.hypot(p.z - z) < r && (y[0]..y[1]).contains(&p.y);
    let disk = |y: f32, z: f32, r: f32| (p.y - y).hypot(p.z - z) < r;
    let handle = tool != Tool::Extinguisher && on(0.5, [-1.8, 1.4], [-0.5, 0.6]);
    // The color that it has in the catalog.
    let red = crate::press::PAINT + crate::modules::item("EXTINGUISHER").unwrap_or(0) as u8;
    match tool {
        _ if handle => 4,
        Tool::Pistol => match () {
            _ if on(0.17, [1.9, 2.3], [-4., -3.6]) => 4,
            _ if on(0.17, [2.6, 3.], [-3.7, -3.3]) || on(0.5, [2.6, 3.], [0.3, 0.7]) => 5,
            _ if on(0.5, [1.6, 2.6], [-4., 1.]) => 3,
            _ if on(0.5, [1., 1.6], [-3.3, 0.7]) => 4,
            _ => 0,
        },
        Tool::Shotgun => match () {
            _ if on(0.17, [2.6, 3.], [-12.7, -12.3]) => 5,
            _ if on(0.5, [1.6, 2.6], [-13., -2.]) => if p.z < -12.6 && p.x.abs() < 0.17 { 4 } else { 3 },
            // The pump, with grooves in it.
            _ if on(0.5, [0.6, 1.6], [-7.6, -4.]) => if (p.z * 1.5).rem_euclid(1.) < 0.45 { 3 } else { 5 },
            _ if on(0.4, [0.9, 1.6], [-11.6, -2.]) => 4,
            _ if on(0.5, [1., 2.6], [-2.6, 1.6]) => 3,
            _ if on(0.5, [2. - p.z * 0.45, 2.3], [1.6, 5.6]) => 5,
            _ if on(0.5, [-0.6, 2.3], [5.6, 6.]) => 4,
            _ => 0,
        },
        Tool::Extinguisher => match () {
            _ if post(0., 0.7, [-1.6, 1.4]) => 4,
            _ if on(0.5, [2.2, 2.6], [-1.4, 2.]) => 2,
            _ if on(0.5, [1.4, 2.2], [-1., 0.7]) => 3,
            _ if along(1.8, 0.4, [-3., -1.]) => 4,
            _ if post(0., 1.5, [-5.6, -4.6]) => 1,
            _ if post(0., 1.5, [-7.7, -2.3]) => red,
            _ if post(0., 1.2, [-8., -1.6]) => red,
            _ => 0,
        },
        // A dark housing with a lens in front, cooling ribs and an orange stripe.
        Tool::Laser => match () {
            _ if along(2.4, 0.55, [-6., -5.3]) => 8,
            _ if along(2.4, 1.15, [-6., -4.6]) => 2,
            _ if on(0.5, [3.4, 4.], [-3.7, 0.7]) => 5,
            _ if on(1.2, [1.4, 3.4], [-4.6, -2.]) => if (p.z * 1.5).rem_euclid(1.) < 0.45 { 4 } else { 3 },
            _ if on(1.2, [2., 2.6], [-2., 1.4]) => 5,
            _ if on(1.2, [1.4, 3.4], [-2., 2.]) => 3,
            _ => 0,
        },
        // A canister on a white body, with a wide nozzle.
        Tool::Foam => match () {
            _ if along(2., 0.35, [-7., -6.]) => 14,
            _ if along(2., 0.95, [-7., -6.]) => 3,
            _ if along(2., 0.5, [-6., -3.6]) => 4,
            _ if along(3., 1.05, [-3.3, 1.7]) && p.y > 2.4 => if (-1.1..-0.5).contains(&p.z) { 3 } else { 14 },
            _ if on(1.2, [1.4, 2.4], [-3.6, 2.]) => if p.z > 1.3 { 4 } else { 1 },
            _ => 0,
        },
        // A round blade with teeth, under a guard.
        Tool::Saw => {
            let (y, z) = (1.8, -5.8);
            let teeth = 2.75 + 0.3 * ((p.y - y).atan2(p.z - z) * 9.).sin().signum();
            match () {
                _ if p.x.abs() < 0.5 && disk(y, z, 0.7) => 4,
                _ if p.x.abs() < 0.17 && disk(y, z, teeth) => 2,
                _ if p.x.abs() < 0.5 && disk(y, z, 3.2) && !disk(y, z, 2.75) && p.y > 1.8 && p.z > -7.6 => 5,
                _ if on(0.8, [1.4, 2.4], [-3.4, -2.]) || on(0.5, [1.4, 2.2], [-5.6, -3.]) && p.x > 0.17 => 3,
                _ if on(1.2, [1.4, 3.4], [-2.4, 2.]) => if p.z > 1.3 || p.z < -1.7 { 4 } else { 5 },
                _ => 0,
            }
        }
        // A steel bit with a groove around it, in a heavy orange motor.
        Tool::Drill => {
            let r = (0.35 + (p.z + 10.) * 0.24).min(1.35);
            let groove = ((p.x.atan2(p.y - 2.4) / std::f32::consts::TAU) + p.z * 0.55).rem_euclid(1.) < 0.3;
            match () {
                _ if along(2.4, r, [-10., -5.]) => if groove && p.x.hypot(p.y - 2.4) > r - 0.4 { 4 } else { 2 },
                _ if along(2.4, 0.9, [-5., -4.3]) => 4,
                _ if along(2.4, 1.45, [-4.3, -3.3]) => 3,
                _ if on(1.2, [1.4, 3.4], [-3.3, 1.4]) => if (-1.6..-0.9).contains(&p.z) { 3 } else { 5 },
                _ if on(0.8, [3.4, 3.9], [-2.6, 0.7]) => 4,
                _ if on(1.2, [1.7, 3.1], [1.4, 2.]) => 4,
                _ => 0,
            }
        }
        // White, with a spool of copper wire on top and a copper tip.
        Tool::Weld => match () {
            _ if along(2.2, 0.35, [-7., -5.6]) => 9,
            _ if along(2.2, 0.65, [-5.6, -3.]) => 4,
            _ if p.x.abs() < 0.5 && disk(3.6, -0.3, 0.4) => 4,
            _ if p.x.abs() < 0.5 && disk(3.6, -0.3, 1.2) && p.y > 3.2 => 9,
            _ if p.x.abs() < 0.9 && disk(3.6, -0.3, 1.4) && p.y > 3.2 => 3,
            _ if on(1.2, [1.9, 2.4], [-2.4, 1.4]) => 5,
            _ if on(1.2, [1.4, 3.2], [-3., 2.]) => if p.z > 1.6 || p.z < -2.4 { 3 } else { 1 },
            _ => 0,
        },
        Tool::Hands => 0,
    }
}
/// A can with a rounded top, a cap and a white band with a stripe.
fn canister(p: Vec3) -> u8 {
    let r = p.x.hypot(p.z);
    let paint = crate::press::PAINT + crate::modules::item("FOAM").unwrap_or(0) as u8;
    match p.y {
        y if y < -3.6 => if r < 2.1 { 3 } else { 0 },
        y if y < 1.4 && r < 2.4 => match y {
            _ if (-2.2..0.4).contains(&y) => if (-1.3..-0.6).contains(&y) { 5 } else { 1 },
            _ => paint,
        },
        y if (1.4..2.4).contains(&y) => if r < 2.4 - (y - 1.4) * 1.1 { paint } else { 0 },
        y if (2.4..2.7).contains(&y) => if r < 1.1 { 4 } else { 0 },
        // The nozzle looks out to one side.
        y if (2.7..3.7).contains(&y) => match () {
            _ if r < 1.4 => 1,
            _ if p.z.abs() < 0.4 && (0. ..2.).contains(&p.x) && y < 3.4 => 4,
            _ => 0,
        },
        y if y >= 3.7 && r < 1. => 1,
        _ => 0,
    }
}
pub fn props() -> Vec<u8> {
    let mut out = Vec::new();
    for (tool, lo, hi) in PROPS {
        let size = voxels(lo, hi);
        for z in 0..size.z {
            for y in 0..size.y {
                for x in 0..size.x {
                    let p = (IVec3::new(x, y, z).as_vec3() + 0.5) / FINE as f32;
                    out.push(made(tool, Vec3::from(lo) + p));
                }
            }
        }
        out.resize(out.len().next_multiple_of(4), 0);
    }
    out
}
