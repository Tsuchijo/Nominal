//! The welder puts back what the ship was built with, a few cells at a time.
//! Work starts at sound metal and closes in, and replaces any foam in the way.
//! It is slow and uses up hull plates. Cut wiring is left to the wiring tool, which
//! works the same way on copper alone and uses up wire.
use crate::{
    flight::Input,
    index,
    sim::{Mode, Sim, Tool, DT, RADIUS},
};
use glam::{IVec3, Vec3};
/// Cells in a full welder, enough for two holes from the cutter as it starts out.
pub const FULL: u32 = 2500;
/// Cells rebuilt per second. The same hole takes about half a minute.
const RATE: f32 = 40.;
/// The same for the wiring tool. A severed trunk is about 150 cells.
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
    /// Cells of plate or wire left.
    pub left: u32,
    /// Where the arc is burning.
    pub arc: Option<Vec3>,
    /// Damaged cells left within reach of the aim.
    pub todo: u32,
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
            arc: None,
            todo: 0,
            wait: 0.,
            worked: false,
            cleared: false,
        }
    }
}
impl Weld {
    /// A full wiring tool.
    pub fn wire() -> Self {
        Self {
            left: SPOOL,
            ..Default::default()
        }
    }
}
impl Sim {
    /// Cells the welder can put back. Grips move through theirs, and wiring is a
    /// separate job.
    fn broken(&self, c: IVec3, wire: bool) -> bool {
        crate::inside(c)
            && matches!(self.hull.get(c), 0 | 14)
            && match self.blueprint[index(c)] {
                9 | 13 => wire,
                0 | 14 | 19..=21 => false,
                _ => !wire,
            }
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
    fn workpiece(&self, wire: bool) -> Option<IVec3> {
        let ahead = self.basis()[0];
        (0..(REACH * 2.) as i32)
            .map(|k| (self.pos + ahead * k as f32 * 0.5).floor().as_ivec3())
            .find(|&c| self.hull.get(c) != 0 || self.broken(c, wire))
    }
    pub(crate) fn step_weld(&mut self, i: Input) {
        for wire in [false, true] {
            // Out of the way while it is worked with.
            let mut w = std::mem::take(self.welder(wire));
            self.fuse(&mut w, i, wire);
            *self.welder(wire) = w;
        }
    }
    fn welder(&mut self, wire: bool) -> &mut Weld {
        if wire {
            &mut self.wire
        } else {
            &mut self.weld
        }
    }
    fn fuse(&mut self, w: &mut Weld, i: Input, wire: bool) {
        let tool = if wire { Tool::Wire } else { Tool::Weld };
        if !i.trigger || self.mode != Mode::Suit || self.tool != tool {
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
        let Some(at) = self.workpiece(wire) else {
            w.todo = 0;
            self.hint("MOVE CLOSER TO THE DAMAGE");
            return;
        };
        let mut ready = Vec::new();
        let mut foam = Vec::new();
        let (mut todo, mut blocked, mut wires) = (0, false, false);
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
                    } else if self.broken(c, wire) {
                        todo += 1;
                        // Foam and grips are nothing to weld to.
                        let sound = |d: &IVec3| !matches!(self.hull.get(c + *d), 0 | 14 | 19..=21);
                        if self.occupied(c) {
                            blocked = true;
                        } else if SIDES.iter().any(sound) {
                            ready.push((far, c));
                        }
                    } else if matches!(plan, 9 | 13) && matches!(now, 0 | 14) {
                        wires = true;
                    }
                }
            }
        }
        w.todo = todo;
        if !ready.is_empty() {
            if w.left == 0 {
                self.hint(if wire {
                    "OUT OF WIRE   /   FETCH A WIRE SPOOL"
                } else {
                    "OUT OF PLATE   /   FETCH HULL PLATES"
                });
                return;
            }
            ready.sort_unstable_by_key(|r| (r.0, r.1.to_array()));
            let n = ((if wire { LAY } else { RATE } * PASS) as usize).min(w.left as usize);
            for &(_, c) in ready.iter().take(n) {
                self.hull.set(c, self.blueprint[index(c)]);
                w.left -= 1;
                self.ship.mend(c);
                w.todo -= 1;
                w.arc = Some(c.as_vec3() + 0.5);
            }
            w.worked = true;
            self.damaged = true;
            return;
        }
        if wire {
            if blocked {
                self.hint("SOMETHING IS IN THE WAY");
            } else if todo > 0 {
                self.hint("START AT THE EDGE");
            } else if w.worked {
                self.notify("WIRING RESTORED");
            } else {
                self.hint("NO CUT WIRING HERE");
            }
            self.inspect_work(w);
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
        } else if wires {
            self.hint("STRUCTURE SOUND   /   CUT WIRING NEEDS THE WIRING TOOL");
        } else if w.worked {
            self.notify("STRUCTURE RESTORED");
        } else {
            self.hint("NOTHING TO REPAIR HERE");
        }
        self.inspect_work(w);
    }
    /// Percent left in the welder or wiring tool, and the seconds to finish what is
    /// in reach.
    pub fn progress(&self) -> (u32, u32) {
        let (w, full, rate) = if self.tool == Tool::Wire {
            (&self.wire, SPOOL, LAY)
        } else {
            (&self.weld, FULL, RATE)
        };
        let time = (w.todo as f32 / rate).ceil() as u32;
        ((w.left * 100).div_ceil(full), time)
    }
    /// Say something without talking over what is already there.
    fn hint(&mut self, text: &str) {
        if self.remaining <= 0. {
            self.notify(text);
        }
    }
    /// Wiring, mass and loose parts can wait until the arc is out.
    pub(crate) fn inspect_weld(&mut self) {
        for wire in [false, true] {
            let mut w = std::mem::take(self.welder(wire));
            self.inspect_work(&mut w);
            *self.welder(wire) = w;
        }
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
