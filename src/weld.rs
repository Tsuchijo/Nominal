//! The repair tool puts back what the ship was built with, a few cells at a time.
//! Work starts at sound metal and closes in, and replaces any foam in the way.
//! It is slow. Structure uses up hull plates, and copper has a supply of its own,
//! which is free for now. See `WIRE_USE`.
use crate::{
    flight::Input,
    index,
    sim::{Mode, Sim, Tool, DT, RADIUS},
};
use glam::{IVec3, Vec3};
/// Cells of plate in a full tool, enough for two holes from the cutter as it starts out.
pub const FULL: u32 = 2500;
/// Cells rebuilt per second. The same hole takes about half a minute.
const RATE: f32 = 40.;
/// Wire used up per cell of copper. At 0 copper is free, and nothing in the game
/// mentions wire. At 1 the tool runs out of it, and storage rooms stock spools.
pub const WIRE_USE: u32 = 0;
/// Wire in a full tool, and cells of copper laid per second. A severed trunk is
/// about 150 cells.
pub const SPOOL: u32 = 600;
const LAY: f32 = 20.;
/// Foam cells cleared off finished work per second.
const CLEAN: f32 = 400.;
/// How far from the crew member and from the aim it works, in cells.
const REACH: f32 = 50.;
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
#[derive(Clone)]
pub struct Weld {
    /// Cells of plate left.
    pub left: u32,
    /// Wire left, and how much of it a cell of copper takes.
    pub wire: u32,
    pub wire_use: u32,
    /// Where the arc is burning.
    pub arc: Option<Vec3>,
    /// Damaged cells left within reach of the aim, and those of them that are copper.
    pub todo: u32,
    pub cut: u32,
    wait: f32,
    /// Work done since the last full check of the ship, and whether foam that may
    /// have been holding something came off.
    worked: bool,
    cleared: bool,
}
impl Default for Weld {
    fn default() -> Self {
        Self {
            left: FULL,
            wire: SPOOL,
            wire_use: WIRE_USE,
            arc: None,
            todo: 0,
            cut: 0,
            wait: 0.,
            worked: false,
            cleared: false,
        }
    }
}
impl Weld {
    /// Percent of the plate left.
    pub fn plate(&self) -> u32 {
        (self.left * 100).div_ceil(FULL)
    }
    /// Percent of the wire left, if copper takes any.
    pub fn spool(&self) -> Option<u32> {
        (self.wire_use > 0).then(|| (self.wire * 100).div_ceil(SPOOL))
    }
    /// Seconds to finish what is in reach. Both kinds of work go on at once.
    pub fn time(&self) -> u32 {
        let (plate, wire) = ((self.todo - self.cut) as f32, self.cut as f32);
        (plate / RATE).max(wire / LAY).ceil() as u32
    }
}
impl Sim {
    /// Cells the tool can put back. Grips move through theirs.
    fn broken(&self, c: IVec3) -> bool {
        crate::inside(c)
            && matches!(self.hull.get(c), 0 | 14)
            && !matches!(self.blueprint[index(c)], 0 | 14 | 19..=21)
    }
    fn occupied(&self, c: IVec3) -> bool {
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
        (0..(REACH * 2.) as i32)
            .map(|k| (self.pos + ahead * k as f32 * 0.5).floor().as_ivec3())
            .find(|&c| self.hull.get(c) != 0 || self.broken(c))
    }
    pub(crate) fn step_weld(&mut self, i: Input) {
        // Out of the way while it is worked with.
        let mut w = std::mem::take(&mut self.weld);
        self.fuse(&mut w, i);
        self.weld = w;
    }
    fn fuse(&mut self, w: &mut Weld, i: Input) {
        if !i.trigger || self.mode != Mode::Suit || self.tool != Tool::Weld {
            w.arc = None;
            w.wait = 0.;
            self.inspect_work(w);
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
        let (mut plate, mut copper) = (Vec::new(), Vec::new());
        let mut foam = Vec::new();
        let (mut todo, mut cut, mut blocked) = (0, 0, false);
        for z in -WORK..=WORK {
            for y in -WORK..=WORK {
                for x in -WORK..=WORK {
                    let d = IVec3::new(x, y, z);
                    let c = at + d;
                    let far = d.length_squared();
                    if far > WORK * WORK || !crate::inside(c) {
                        continue;
                    }
                    let (plan, now) = (self.blueprint[index(c)], self.hull.get(c));
                    if plan == 0 {
                        if now == 14 {
                            foam.push((far, c));
                        }
                    } else if self.broken(c) {
                        let wire = matches!(plan, 9 | 13);
                        todo += 1;
                        cut += wire as u32;
                        // Foam and grips are nothing to weld to.
                        let sound = |d: &IVec3| !matches!(self.hull.get(c + *d), 0 | 14 | 19..=21);
                        if self.occupied(c) {
                            blocked = true;
                        } else if SIDES.iter().any(sound) {
                            if wire { &mut copper } else { &mut plate }.push((far, c));
                        }
                    }
                }
            }
        }
        (w.todo, w.cut) = (todo, cut);
        if !plate.is_empty() || !copper.is_empty() {
            // Running out of one does not hold up the other.
            let wire = w.wire.checked_div(w.wire_use).unwrap_or(u32::MAX);
            let mut done = 0;
            for (mut ready, rate, stock) in [(plate, RATE, w.left), (copper, LAY, wire)] {
                ready.sort_unstable_by_key(|r| (r.0, r.1.to_array()));
                let n = ((rate * PASS) as usize).min(stock as usize);
                for &(_, c) in ready.iter().take(n) {
                    let plan = self.blueprint[index(c)];
                    if matches!(plan, 9 | 13) {
                        w.wire -= w.wire_use;
                        w.cut -= 1;
                    } else {
                        w.left -= 1;
                    }
                    w.todo -= 1;
                    self.hull.set(c, plan);
                    self.ship.mend(c);
                    w.arc = Some(c.as_vec3() + 0.5);
                    done += 1;
                }
            }
            if done == 0 {
                self.hint(if w.left == 0 && todo > cut {
                    "OUT OF PLATE   /   FETCH HULL PLATES"
                } else {
                    "OUT OF WIRE   /   FETCH A WIRE SPOOL"
                });
                return;
            }
            w.worked = true;
            self.damaged = true;
            return;
        }
        // Leave foam that still covers a gap.
        foam.retain(|&(_, c)| {
            SIDES.iter().all(|d| {
                let q = c + *d;
                !crate::inside(q)
                    || matches!(self.blueprint[index(q)], 0 | 19..=21)
                    || !matches!(self.hull.get(q), 0 | 14)
            })
        });
        if !foam.is_empty() {
            foam.sort_unstable_by_key(|f| (f.0, f.1.to_array()));
            for &(_, c) in foam.iter().take((CLEAN * PASS) as usize) {
                self.hull.set(c, 0);
                w.arc = Some(c.as_vec3() + 0.5);
            }
            w.cleared = true;
            w.worked = true;
            self.damaged = true;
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
