//! The repair tool puts back what the ship was built with, a few cells at a time.
//! Work starts at sound metal and closes in, and replaces any foam in the way.
//! It is slow. Structure comes off the hull plate on the crew member's back, one
//! cell for each, and flies over to where it belongs. Copper has a supply of its own,
//! which is free for now. See `WIRE_USE`.
use crate::{
    body::Frame,
    flight::Input,
    index, pack,
    sim::{Mode, Sim, Tool, DT, RADIUS},
    tune::*,
};
use glam::{IVec3, Vec3};
/// Seconds a cell is on its way.
pub const FLIGHT: f32 = 0.4;
/// And for the plate to come off the back.
const REACH_OUT: f32 = 0.5;
/// Wire used up per cell of copper. At 0 copper is free, and nothing in the game
/// mentions wire. At 1 the tool runs out of it, and storage rooms stock spools.
pub const WIRE_USE: u32 = 0;
/// Wire in a full tool. A severed trunk is
/// about 150 cells.
pub const SPOOL: u32 = 600;
/// Foam cells cleared off finished work per second.
const CLEAN: f32 = 400.;
/// How far from the aim it works, in cells.
const WORK: i32 = 18;
/// Seconds between passes. Each one searches the whole work area.
const PASS: f32 = 0.1;
const SIDES: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];
/// A cell on its way into the hull.
#[derive(Clone, Copy, Debug)]
pub struct Chip {
    pub to: IVec3,
    from: Vec3,
    /// Seconds since it set off.
    t: f32,
    /// What it becomes.
    pub material: u8,
}
/// Damage around a place, each cell with how far it is from there, squared.
#[derive(Default)]
pub(crate) struct Found {
    /// Cells that have sound metal to start from.
    pub plate: Vec<(i32, IVec3)>,
    pub copper: Vec<(i32, IVec3)>,
    /// Foam where there never was any hull.
    pub foam: Vec<(i32, IVec3)>,
    /// All that is missing, and how much of that is copper.
    pub todo: u32,
    pub cut: u32,
    /// Somebody or something is in the way.
    pub blocked: bool,
}
impl Chip {
    pub(crate) fn new(to: IVec3, from: Vec3, material: u8) -> Self {
        Self { to, from, t: 0., material }
    }
    /// How far along it is, from 0 to 1.
    pub fn along(&self) -> f32 {
        (self.t / FLIGHT).min(1.)
    }
    pub fn pos(&self) -> Vec3 {
        let s = self.along();
        self.from
            .lerp(self.to.as_vec3() + 0.5, s * s * (3. - 2. * s))
    }
    pub fn copper(&self) -> bool {
        matches!(self.material, 9 | 13)
    }
}
#[derive(Clone)]
pub struct Weld {
    pub chips: Vec<Chip>,
    /// How far the plate is from the back to beside the work, from 0 to 1.
    pub out: f32,
    /// How much of the way there it can go before it meets a wall.
    pub near: f32,
    /// Wire left, and how much of it a cell of copper takes.
    pub wire: u32,
    pub wire_use: u32,
    /// Where the arc is burning.
    pub arc: Option<Vec3>,
    /// Damaged cells left within reach of the aim, and those of them that are copper.
    pub todo: u32,
    pub cut: u32,
    /// The most there was to do since the torch was lit.
    most: u32,
    wait: f32,
    /// Work done since the last full check of the ship, and whether foam that may
    /// have been holding something came off.
    worked: bool,
    cleared: bool,
}
/// Seconds until metal that was just laid no longer glows.
pub const COOLING: f32 = 3.5;
impl Default for Weld {
    fn default() -> Self {
        Self {
            chips: Vec::new(),
            out: 0.,
            near: 1.,
            wire: SPOOL,
            wire_use: WIRE_USE,
            arc: None,
            todo: 0,
            cut: 0,
            most: 0,
            wait: 0.,
            worked: false,
            cleared: false,
        }
    }
}
impl Weld {
    /// Percent of the wire left, if copper takes any.
    pub fn spool(&self) -> Option<u32> {
        (self.wire_use > 0).then(|| (self.wire * 100).div_ceil(SPOOL))
    }
    /// How much of that is done, from 0 to 1.
    pub fn done(&self) -> f32 {
        1. - self.todo as f32 / self.most.max(1) as f32
    }
    /// Seconds to finish what is in reach. Both kinds of work go on at once.
    pub fn time(&self) -> u32 {
        let (plate, wire) = ((self.todo - self.cut) as f32, self.cut as f32);
        (plate / REPAIR_RATE.get()).max(wire / REPAIR_WIRING.get()).ceil() as u32
    }
}
impl Sim {
    /// Cells the tool can put back. Grips move through theirs.
    pub(crate) fn broken(&self, c: IVec3) -> bool {
        crate::inside(c)
            && matches!(self.hull.get(c), 0 | 14)
            && !matches!(self.blueprint[index(c)], 0 | 14 | 19..=21)
    }
    pub(crate) fn occupied(&self, c: IVec3) -> bool {
        let p = c.as_vec3() + 0.5;
        self.crowd().any(|c| p.distance(c) < RADIUS + 1.)
            || self
                .items
                .iter()
                .any(|i| (p - i.pos).abs().max_element() < i.half() + 0.5)
    }
    /// First thing along the view that is solid, or was. This finds the edge of a
    /// hole and also the middle of one.
    fn workpiece(&self) -> Option<IVec3> {
        let ahead = self.basis()[0];
        (0..(REPAIR_REACH.get() * 2.) as i32)
            .map(|k| (self.pos + ahead * k as f32 * 0.5).floor().as_ivec3())
            .find(|&c| self.hull.get(c) != 0 || self.broken(c))
    }
    pub(crate) fn step_weld(&mut self, i: Input) {
        // Out of the way while it is worked with.
        let mut w = std::mem::take(&mut self.weld);
        self.land(&mut w);
        self.fuse(&mut w, i);
        let busy = w.arc.is_some() && w.todo > w.cut || w.chips.iter().any(|c| !c.copper());
        let by = DT / REACH_OUT;
        w.out = (w.out + if busy { by } else { -by }).clamp(0., 1.);
        let (way, far) = (self.head * pack::BESIDE, pack::BESIDE.length());
        let wall = self.hull.pick_within(self.pos, way, far + 12.);
        let near = wall.map_or(1., |p| (p.distance(self.pos) - 12.) / far);
        w.near += (near.clamp(0.55, 1.) - w.near) * 0.1;
        self.weld = w;
    }
    /// Cells that get there become part of the ship.
    fn land(&mut self, w: &mut Weld) {
        let (back, worked) = self.land_chips(&mut w.chips);
        w.worked |= worked;
        for c in back {
            self.recover(w, c);
        }
    }
    /// Those that found their place taken, and whether any did get there.
    /// Fresh metal cools down.
    pub(crate) fn cool_seams(&mut self) {
        for s in &mut self.seams {
            s.1 += DT;
        }
        self.seams.retain(|s| s.1 < COOLING);
    }
    pub(crate) fn land_chips(&mut self, chips: &mut Vec<Chip>) -> (Vec<Chip>, bool) {
        let (mut back, mut worked) = (Vec::new(), false);
        for k in (0..chips.len()).rev() {
            chips[k].t += DT;
            if chips[k].t < FLIGHT {
                continue;
            }
            let c = chips.remove(k);
            if !self.broken(c.to) || self.occupied(c.to) {
                back.push(c);
                continue;
            }
            self.hull.set(c.to, c.material);
            self.ship.mend(c.to);
            self.scrub(c.to.as_vec3() + 0.5);
            if self.seams.len() >= 96 {
                self.seams.remove(0);
            }
            // Glass cannot be seen, so it would glow in mid-air.
            if c.material != crate::hatch::GLASS {
                self.seams.push((c.to, 0.));
            }
            self.patched();
            worked = true;
        }
        (back, worked)
    }
    /// What there is to do within `work` cells of a place, leaving out what `taken`
    /// says is on its way.
    pub(crate) fn damage_near(&self, at: IVec3, work: i32, taken: impl Fn(IVec3) -> bool) -> Found {
        let mut f = Found::default();
        for z in -work..=work {
            for y in -work..=work {
                for x in -work..=work {
                    let d = IVec3::new(x, y, z);
                    let c = at + d;
                    let far = d.length_squared();
                    if far > work * work || !crate::inside(c) {
                        continue;
                    }
                    let (plan, now) = (self.blueprint[index(c)], self.hull.get(c));
                    if plan == 0 {
                        if now == 14 {
                            f.foam.push((far, c));
                        }
                    } else if self.broken(c) {
                        let wire = matches!(plan, 9 | 13);
                        f.todo += 1;
                        f.cut += wire as u32;
                        // Foam and grips are nothing to weld to.
                        let sound = |d: &IVec3| !matches!(self.hull.get(c + *d), 0 | 14 | 19..=21);
                        if taken(c) {
                            // Already taken care of.
                        } else if self.occupied(c) {
                            f.blocked = true;
                        } else if SIDES.iter().any(sound) {
                            if wire { &mut f.copper } else { &mut f.plate }.push((far, c));
                        }
                    }
                }
            }
        }
        f
    }
    /// Take foam that still covers a gap off the list of what to clean away.
    pub(crate) fn keep_seals(&self, foam: &mut Vec<(i32, IVec3)>) {
        let doorless = |c: IVec3| self.hatches.iter().any(|h| h.dead && h.covers(c, 6));
        foam.retain(|&(_, c)| {
            !doorless(c) && SIDES.iter().all(|d| {
                let q = c + *d;
                !crate::inside(q)
                    || matches!(self.blueprint[index(q)], 0 | 19..=21)
                    || !matches!(self.hull.get(q), 0 | 14)
            })
        });
    }
    /// Take back a cell that has nowhere to go.
    fn recover(&mut self, w: &mut Weld, c: Chip) {
        if c.copper() {
            w.wire += w.wire_use;
        } else if let Some(p) = self.back.as_mut().filter(|p| p.spec().plate) {
            p.left += 1;
        }
    }
    fn fuse(&mut self, w: &mut Weld, i: Input) {
        if !i.trigger || self.mode != Mode::Suit || self.tool != Tool::Weld {
            w.arc = None;
            w.wait = 0.;
            w.most = 0;
            if w.chips.is_empty() {
                self.inspect_work(w);
            }
            return;
        }
        w.wait -= DT;
        if w.wait > 0. {
            return;
        }
        w.wait += PASS;
        w.arc = None;
        let Some(at) = self.workpiece() else {
            (w.todo, w.cut) = (0, 0);
            self.hint("MOVE CLOSER TO THE DAMAGE");
            return;
        };
        let taken = |c: IVec3| w.chips.iter().any(|p| p.to == c);
        let Found { plate, copper, mut foam, todo, cut, blocked } = self.damage_near(at, WORK, taken);
        (w.todo, w.cut) = (todo, cut);
        w.most = w.most.max(todo);
        if !plate.is_empty() || !copper.is_empty() {
            // Running out of one does not hold up the other.
            let wire = w.wire.checked_div(w.wire_use).unwrap_or(u32::MAX);
            let stock = self.back.filter(|p| p.spec().plate).map_or(0, |p| p.left);
            let trunk = Frame::new(self.pos, self.head, self.crew.posture).trunk;
            let (mid, turn) = pack::place(self.pos, self.head, trunk, w.out, w.near);
            // Copper comes out of the tool.
            let tip = self.pos + self.head * Vec3::new(4.8, -2.4, -16.);
            let mut done = 0;
            for (mut ready, rate, stock) in [(plate, REPAIR_RATE.get(), stock), (copper, REPAIR_WIRING.get(), wire)] {
                ready.sort_unstable_by_key(|r| (r.0, r.1.to_array()));
                let n = ((rate * PASS) as usize).min(stock as usize);
                for &(_, c) in ready.iter().take(n) {
                    let material = self.blueprint[index(c)];
                    let mut from = tip;
                    if matches!(material, 9 | 13) {
                        w.wire -= w.wire_use;
                    } else if let Some(p) = &mut self.back {
                        from = mid + turn * pack::edge(p.left);
                        p.left -= 1;
                    }
                    w.chips.push(Chip::new(c, from, material));
                    w.arc = Some(c.as_vec3() + 0.5);
                    done += 1;
                }
            }
            if self.back.is_some_and(|p| p.spec().plate && p.left == 0) {
                self.back = None;
                self.notify("HULL PLATE USED UP   /   FETCH ANOTHER");
            }
            if done == 0 && w.chips.is_empty() {
                self.hint(if stock == 0 && todo > cut {
                    "NO HULL PLATE   /   TAKE ONE FROM STORAGE"
                } else {
                    "OUT OF WIRE   /   FETCH A WIRE SPOOL"
                });
            }
            return;
        }
        if let Some(c) = w.chips.last() {
            // The next ones have nothing to hold on to until these are in.
            w.arc = Some(c.to.as_vec3() + 0.5);
            return;
        }
        self.keep_seals(&mut foam);
        if !foam.is_empty() {
            foam.sort_unstable_by_key(|f| (f.0, f.1.to_array()));
            for &(_, c) in foam.iter().take((CLEAN * PASS) as usize) {
                self.hull.set(c, 0);
                w.arc = Some(c.as_vec3() + 0.5);
            }
            w.cleared = true;
            w.worked = true;
            self.patched();
            return;
        }
        if blocked {
            self.hint("SOMETHING IS IN THE WAY");
        } else if todo > 0 {
            self.hint("START AT THE EDGE");
        } else if w.worked {
            self.notify("REPAIRS DONE");
        } else {
            self.hint("NOTHING TO REPAIR HERE");
        }
        self.inspect_work(w);
    }
    /// Say something without talking over what is already there.
    fn hint(&mut self, text: &str) {
        if self.remaining <= 0. {
            self.notify(text);
        }
    }
    /// Wiring, mass and loose parts can wait until the arc is out.
    pub(crate) fn inspect_weld(&mut self) {
        let mut w = std::mem::take(&mut self.weld);
        for c in std::mem::take(&mut w.chips) {
            self.recover(&mut w, c);
        }
        self.inspect_work(&mut w);
        self.weld = w;
    }
    fn inspect_work(&mut self, w: &mut Weld) {
        if !std::mem::take(&mut w.worked) {
            return;
        }
        if std::mem::take(&mut w.cleared) {
            self.fracture();
        } else {
            self.survey();
        }
    }
}
