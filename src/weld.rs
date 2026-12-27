//! The welder puts back what the ship was built with, a few cells at a time.
//! Work starts at sound metal and closes in, and replaces any foam in the way.
//! It is slow and uses up hull plates. Cut wiring stays cut.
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
    pub fn percent(&self) -> u32 {
        (self.left * 100).div_ceil(FULL)
    }
    /// Time to finish what is in reach.
    pub fn seconds(&self) -> u32 {
        (self.todo as f32 / RATE).ceil() as u32
    }
}
impl Sim {
    /// Cells the welder can put back. Grips move through theirs, and wiring is a
    /// separate job.
    fn broken(&self, c: IVec3) -> bool {
        crate::inside(c)
            && !matches!(self.blueprint[index(c)], 0 | 9 | 13 | 14 | 19..=21)
            && matches!(self.hull.get(c), 0 | 14)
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
        if !i.trigger || self.mode != Mode::Suit || self.tool != Tool::Weld {
            self.weld.arc = None;
            self.weld.wait = 0.;
            self.inspect_weld();
            return;
        }
        self.weld.wait -= DT;
        if self.weld.wait > 0. {
            return;
        }
        self.weld.wait += PASS;
        self.weld.arc = None;
        let Some(at) = self.workpiece() else {
            self.weld.todo = 0;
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
                    } else if self.broken(c) {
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
        self.weld.todo = todo;
        if !ready.is_empty() {
            if self.weld.left == 0 {
                self.hint("OUT OF PLATE   /   FETCH HULL PLATES");
                return;
            }
            ready.sort_unstable_by_key(|r| (r.0, r.1.to_array()));
            let n = ((RATE * PASS) as usize).min(self.weld.left as usize);
            for &(_, c) in ready.iter().take(n) {
                self.hull.set(c, self.blueprint[index(c)]);
                self.weld.left -= 1;
                self.ship.mend(c);
                self.weld.todo -= 1;
                self.weld.arc = Some(c.as_vec3() + 0.5);
            }
            self.weld.worked = true;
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
                self.weld.arc = Some(c.as_vec3() + 0.5);
            }
            self.weld.cleared = true;
            self.weld.worked = true;
            self.damaged = true;
            return;
        }
        if blocked {
            self.hint("SOMETHING IS IN THE WAY");
        } else if todo > 0 {
            self.hint("START AT THE EDGE");
        } else if wires {
            self.hint("STRUCTURE SOUND   /   WIRING STILL CUT");
        } else if self.weld.worked {
            self.notify("STRUCTURE RESTORED");
        } else {
            self.hint("NOTHING TO REPAIR HERE");
        }
        self.inspect_weld();
    }
    /// Say something without talking over what is already there.
    fn hint(&mut self, text: &str) {
        if self.remaining <= 0. {
            self.notify(text);
        }
    }
    /// Wiring, mass and loose parts can wait until the arc is out.
    pub(crate) fn inspect_weld(&mut self) {
        if !std::mem::take(&mut self.weld.worked) {
            return;
        }
        if std::mem::take(&mut self.weld.cleared) {
            self.fracture();
        } else {
            self.survey();
        }
    }
}
