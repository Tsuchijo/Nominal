//! A surgeon built into the wall: two arms that patch up whoever stands in front of them.
//! It closes wounds first. Then it heals one part of the body at a time, the head and the
//! torso before arms and legs. In place of one that was blown off it puts on something simple
//! for the time being. Stations sell better ones, which it fits for whoever brings them along.
use crate::{
    body::{Frame, Make, Part, FOE, PARTS},
    modules::ItemSpec,
    encounter::Crew,
    modules::System,
    ship::Device,
    switches::Plate,
    sim::{Mode, Sim, DT},
    tune::*,
};
use glam::Vec3;
/// Cells from the wall that it gets to, and to either side.
const DEEP: f32 = 38.;
const WIDE: f32 = 22.;
/// Somebody it is at work on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Care {
    pub pod: usize,
    pub who: usize,
    pub part: Part,
}
/// One of the arms, for drawing: which it is, and where its shoulder is.
#[derive(Clone, Copy, Debug)]
pub struct Arm {
    pub pod: usize,
    pub side: usize,
    pub root: Plate,
    /// Where its tool is wanted, and whether it is at work.
    pub tip: Vec3,
    pub busy: bool,
}
/// Whether somebody is where a surgeon gets to them.
fn close(root: &Plate, pos: Vec3) -> bool {
    let to = pos - root.at;
    (0. ..DEEP).contains(&to.dot(root.out())) && to.dot(root.right).abs() < WIDE && to.dot(root.up).abs() < 40.
}
/// Length of either part of an arm.
pub const REACH: f32 = 17.;
impl Sim {
    /// Whether the surgeon in a room has power.
    pub fn surgeon_live(&self, pod: usize) -> bool {
        let p = &self.ship.pods[pod];
        p.system == System::Medbay && p.terminal && !p.wrecked && self.ship.live_at(Device::Medbay, p.spec.id)
    }
    /// Runs on a ship with people aboard, after they have moved.
    pub(crate) fn step_medbay(&mut self) {
        let was = std::mem::take(&mut self.care);
        for pod in 0..self.ship.pods.len() {
            let Some(root) = self.ship.pods[pod].mount.surgeon.filter(|_| self.surgeon_live(pod)) else { continue };
            let near = |c: &crate::locker::Crew, pos: Vec3, mode: Mode| {
                let needed = c.health.treatable() || PARTS.iter().any(|p| c.health.severed(*p));
                close(&root, pos) && mode == Mode::Suit && !c.lost && needed
            };
            let mut there = Vec::new();
            if near(&self.crew, self.pos, self.mode) {
                there.push(self.id);
            }
            let slot = self.slot;
            let mate = self.mate.as_deref().filter(|m: &&Crew| m.slot == slot && near(&m.crew, m.pos, m.mode));
            there.extend(mate.map(|m| m.id));
            there.retain(|w| *w < FOE && !self.care.iter().any(|c| c.who == *w));
            // It finishes with one before it begins with the next.
            let before = was.iter().find(|c| c.pod == pod).map(|c| c.who);
            let who = before.filter(|w| there.contains(w)).or(there.into_iter().min());
            let Some(who) = who else { continue };
            let Some(c) = self.body_of(who) else { continue };
            if !c.health.treatable() {
                // Everything else is fine, so there is time for what is missing.
                let Some(p) = PARTS.into_iter().find(|p| c.health.severed(*p)) else { continue };
                c.health.graft(p, Make::Temp);
                self.tell(who, format!("{}   /   FITTING A SPARE ONE", p.name()));
            }
            let Some(c) = self.body_of(who) else { continue };
            let Some(part) = c.health.mend(SURGEON_RATE.get() * DT) else { continue };
            let done = !c.health.treatable() && !PARTS.iter().any(|p| c.health.severed(*p));
            let short = c.health.made.contains(&Make::Temp);
            self.care.push(Care { pod, who, part });
            if done && short {
                self.tell(who, "HEALED   /   STATIONS SELL SOMETHING BETTER THAN THAT SPARE");
            } else if done {
                self.tell(who, "HEALED");
            }
        }
    }
    /// Which arm or leg of theirs a surgeon within reach would replace with this: one that is
    /// gone, then a spare one, then whatever they have, the right one first.
    pub fn graftable(&self, spec: &ItemSpec) -> Option<Part> {
        let (made, parts) = match (spec.arm, spec.leg) {
            (Some(m), _) => (m, [Part::RightArm, Part::LeftArm]),
            (_, Some(m)) => (m, [Part::RightLeg, Part::LeftLeg]),
            _ => return None,
        };
        let pods = self.ship.pods.iter().enumerate();
        let mut there = pods.filter_map(|(k, p)| p.mount.surgeon.filter(|r| close(r, self.pos) && self.surgeon_live(k)));
        there.next()?;
        let h = &self.crew.health;
        let rank = |p: &Part| match h.made[*p as usize] {
            _ if h.severed(*p) => 0,
            Make::Temp => 1,
            _ => 2,
        };
        let differs = |p: &Part| h.severed(*p) || h.made[*p as usize] != made;
        parts.into_iter().filter(differs).min_by_key(rank)
    }
    /// Have item `i` fitted. A machine that was there before is in hand after that.
    pub(crate) fn graft(&mut self, i: usize, p: Part) {
        let item = self.remove_item(i);
        let spec = item.spec();
        let Some(made) = spec.arm.or(spec.leg) else { return };
        let h = &mut self.crew.health;
        let old = h.made[p as usize];
        let had = !h.severed(p);
        h.graft(p, made);
        self.notify(format!("{}   /   {}", spec.name, p.name()));
        let same = |s: &ItemSpec| matches!(old, Make::Robot | Make::Claw) && (if p.arm() { s.arm } else { s.leg }) == Some(old);
        if let Some(kind) = crate::modules::catalog().items.iter().position(same).filter(|_| had) {
            self.to_hand(crate::items::Item::new(kind, self.pos));
        }
    }
    /// Where its arms want to be.
    pub fn surgeon_arms(&self) -> Vec<Arm> {
        let mut out = Vec::new();
        for (pod, p) in self.ship.pods.iter().enumerate() {
            let Some(root) = p.mount.surgeon.filter(|r| r.held(&self.hull)) else { continue };
            let care = self.care.iter().find(|c| c.pod == pod);
            let spot = care.and_then(|c| {
                let own = Frame::new(self.pos, self.head, self.crew.posture);
                let mate = self.mate.as_ref().filter(|m| m.id == c.who);
                let f = if c.who == self.id { own } else { mate.map(|m| Frame::new(m.pos, m.head, m.crew.posture))? };
                let b = f.bones().into_iter().find(|b| b.0 == c.part)?;
                Some(((b.1 + b.2) * 0.5, b.3))
            });
            for side in 0..2 {
                let s = side as f32 * 2. - 1.;
                let root = Plate { at: root.at + root.right * 11. * s, ..root };
                let (out_, up) = (root.out(), root.up);
                let tip = match spot {
                    Some((at, thick)) => {
                        // Each goes back and forth over its own half.
                        let t = self.timer * (2.3 + 0.9 * side as f32) + 2. * side as f32;
                        let sweep = root.right * (1.6 * s + 1.2 * t.sin()) + up * 2.6 * (0.71 * t).cos();
                        // Beside the face, and not in front of the eyes.
                        let head = care.is_some_and(|c| c.part == Part::Head);
                        let aside = if head { root.right * 4.5 * s - up * 2. } else { Vec3::ZERO };
                        at + aside + sweep - out_ * (thick + 1.4 + 0.5 * (3.1 * t).sin())
                    }
                    None => root.at + out_ * 7. - up * 15. + root.right * 2. * s,
                };
                out.push(Arm { pod, side, root, tip, busy: spot.is_some() });
            }
        }
        out
    }
}
