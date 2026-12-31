//! Labels of storage slots: small tags on the front of each, with the name of what is in
//! it and a padlock. T locks a slot for a kind of thing, which puts that on the order of
//! the depot: it never asks for less than there are slots locked for it. The bots fill
//! those from the storage rooms, hangars and crates. See bots.rs.
use crate::{
    depot::{page_of, Page},
    items::Slot,
    modules::{catalog, slot_half, System},
    sim::{Mode, Sim, Tool},
    switches::Plate,
};
use glam::{IVec3, Vec2, Vec3};
/// How far a shelf goes to each side of a slot, in cells.
const SHELF: f32 = 45.;
/// Letters on a line of a tag.
pub const WIDE: usize = 16;
/// What one of the tags shows: what the slot is for, or else what is in it.
#[derive(Clone, Debug)]
pub struct Tag {
    pub slot: usize,
    pub plate: Plate,
    pub half: Vec2,
    /// How far it goes back to what it hangs on.
    pub deep: f32,
    pub name: String,
    /// Whether the slot is kept for that, and so on the order of the depot.
    pub locked: bool,
}
/// As much of a name as fits on a line, in whole words.
fn short(name: &str) -> String {
    let mut name = name;
    while name.len() > WIDE {
        name = name.rsplit_once(' ').map_or(&name[..WIDE], |n| n.0);
    }
    name.to_owned()
}
/// Whether the bots carry these to shelves. They leave tools and metals alone.
pub(crate) fn supply(kind: usize) -> bool {
    matches!(page_of(&catalog().items[kind]), Some(Page::Supplies | Page::Ammo))
}
impl Sim {
    /// What a slot is meant for.
    pub fn label(&self, s: usize) -> Option<usize> {
        self.depot.labels.get(s).copied().flatten()
    }
    /// Find out which way every slot faces, and lock those that supplies start out in for
    /// them, and those of cases for guns. Whoever is aboard decides about weapons.
    pub(crate) fn fit_labels(&mut self) {
        self.depot.fronts = self.slots.iter().map(|s| self.front_of(s)).collect();
        self.depot.labels = vec![None; self.slots.len()];
        for i in &self.items {
            let spec = i.spec();
            let peaceful = page_of(spec) == Some(Page::Supplies) && !spec.arms && !spec.charge;
            let ours = peaceful || !spec.feeds.is_empty();
            if let Some(s) = i.slot.filter(|s| self.slots[*s].only.is_none() && ours) {
                self.depot.labels[s] = Some(i.kind);
            }
        }
        self.depot.keep_labelled();
        // What the ship came with is what should be there, so it shows once it is used up.
        for kind in 0..catalog().items.len() {
            if page_of(&catalog().items[kind]).is_some() && crate::depot::cost(kind).is_some() {
                let have = self.items.iter().filter(|i| i.slot.is_some() && i.kind == kind).count();
                self.depot.keep[kind] = self.depot.keep[kind].max(have);
            }
        }
    }
    fn wall(&self, at: IVec3) -> bool {
        !matches!(self.hull.get(at), 0 | 14)
    }
    /// The side of a slot that people take things out of: away from the wall that it is
    /// on, or else the one with the most space.
    fn front_of(&self, s: &Slot) -> IVec3 {
        if s.up.y == 0 {
            return s.up;
        }
        let from = slot_half(s.size) + 1;
        let free = |d: &IVec3| (from..from + 60).take_while(|n| !self.wall(s.pos.floor().as_ivec3() + *d * *n)).count();
        // The first of those that are as good as each other.
        let all = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];
        all.into_iter().rev().max_by_key(free).expect("four sides")
    }
    /// Take the labels along to a new ship, as far as it has the same slots.
    pub(crate) fn hand_down(&self, slots: &[Slot], home: Vec3, labels: &mut [Option<usize>]) {
        let Some(from) = self.ship.pods.iter().find(|p| p.system == System::Helm).map(|p| p.center) else {
            return;
        };
        for (new, label) in slots.iter().zip(labels) {
            let same = |s: &Slot| (s.pos - from).distance(new.pos - home) < 0.5 && s.size == new.size;
            // What the new one was laid out for comes first.
            if let Some(s) = self.slots.iter().position(same).filter(|_| label.is_none()) {
                *label = self.label(s);
            }
        }
    }
    /// The storage slot in view, whether there is something in it or not.
    pub fn aimed_slot(&self) -> Option<usize> {
        if self.mode != Mode::Suit || self.on_station_deck() {
            return None;
        }
        let d = self.basis()[0];
        let near = |s: &usize| {
            let to = self.slots[*s].pos - self.pos;
            to.length() < 58. && to.dot(d) > 0.
        };
        let all = (0..self.slots.len()).filter(|s| self.slots[*s].only.is_none());
        let mut all: Vec<usize> = all.filter(near).filter(|s| self.empty_slot(*s) || self.held_by(*s).is_some()).collect();
        all.retain(|s| self.through(*s));
        let far = |s: usize| self.slots[s].pos.distance(self.pos);
        all.into_iter().min_by(|a, b| far(*a).total_cmp(&far(*b)))
    }
    /// The item in a slot.
    fn held_by(&self, s: usize) -> Option<usize> {
        self.items.iter().position(|i| i.slot == Some(s))
    }
    /// What the slot in view would be labelled: what is in hand, or else what is in it.
    /// With empty hands a label comes off again.
    pub fn label_offer(&self) -> Option<(usize, Option<usize>)> {
        let s = self.aimed_slot()?;
        let hand = match self.tool {
            Tool::Hands => self.carry.map(|i| self.items[i].kind),
            t => catalog().items.iter().position(|i| i.tool == Some(t)),
        };
        if let Some(kind) = hand {
            return self.slots[s].takes(kind).then_some((s, Some(kind)));
        }
        match (self.label(s), self.held_by(s)) {
            (Some(_), _) => Some((s, None)),
            (None, Some(i)) => Some((s, Some(self.items[i].kind))),
            _ => None,
        }
    }
    /// The other slots on the same shelf that could do with the same label.
    pub fn rest_of_shelf(&self, s: usize, kind: usize) -> Vec<usize> {
        let one = &self.slots[s];
        let room = self.ship.tile_pod(one.pos);
        let near = |o: &usize| {
            let q = &self.slots[*o];
            q.only.is_none() && q.up == one.up && self.depot.fronts[*o] == self.depot.fronts[s]
                && q.pos.distance(one.pos) < SHELF && self.ship.tile_pod(q.pos) == room
        };
        let free = |o: &usize| self.held_by(*o).is_none_or(|i| self.items[i].kind == kind);
        let all = (0..self.slots.len()).filter(|o| *o != s && self.label(*o).is_none());
        all.filter(|o| self.slots[*o].takes(kind)).filter(near).filter(free).collect()
    }
    /// T: label the slot in view. Once more does the rest of the shelf.
    pub(crate) fn relabel(&mut self) {
        let Some((s, new)) = self.label_offer().filter(|_| !self.maimed()) else { return };
        let old = self.label(s);
        let Some(kind) = new else {
            self.set_labels(&[s], None);
            let name = &catalog().items[old.expect("a label")].name;
            return self.notify(format!("SLOT UNLOCKED   /   {name}{}", self.kept(old.expect("a label"))));
        };
        let name = &catalog().items[kind].name;
        if old != Some(kind) {
            self.set_labels(&[s], Some(kind));
            return self.notify(format!("SLOT LOCKED FOR {name}{}", self.kept(kind)));
        }
        let rest = self.rest_of_shelf(s, kind);
        if rest.is_empty() {
            return self.notify(format!("THIS IS LOCKED FOR {name} ALREADY"));
        }
        self.set_labels(&rest, Some(kind));
        self.notify(format!("{} MORE SLOTS LOCKED FOR {name}{}", rest.len(), self.kept(kind)));
    }
    fn kept(&self, kind: usize) -> String {
        match page_of(&catalog().items[kind]) {
            Some(_) => format!("   /   DEPOT KEEPS {}", self.depot.keep[kind]),
            None => String::new(),
        }
    }
    /// Change labels, and with them what the depot asks for.
    fn set_labels(&mut self, slots: &[usize], new: Option<usize>) {
        let count = |d: &crate::depot::Depot, k: usize| d.labels.iter().filter(|l| **l == Some(k)).count();
        let mut kinds: Vec<usize> = slots.iter().filter_map(|s| self.label(*s)).chain(new).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let before: Vec<usize> = kinds.iter().map(|k| count(&self.depot, *k)).collect();
        for s in slots {
            self.depot.labels[*s] = new;
        }
        for (k, was) in kinds.into_iter().zip(before) {
            let now = count(&self.depot, k);
            let keep = &mut self.depot.keep[k];
            if page_of(&catalog().items[k]).is_none() {
                continue;
            }
            // More than there are labels for is what somebody asked for.
            if now > was {
                *keep = (*keep).max(now);
            } else if *keep == was {
                *keep = now;
            }
        }
    }
    /// How many slots are meant for a kind, and how many of those have one in them.
    pub fn labelled(&self, kind: usize) -> (usize, usize) {
        let all = (0..self.slots.len()).filter(|s| self.label(*s) == Some(kind));
        all.fold((0, 0), |n, s| {
            let full = self.held_by(s).is_some_and(|i| self.items[i].kind == kind);
            (n.0 + 1, n.1 + full as usize)
        })
    }
    /// All tags near somebody's eye that can be seen from there.
    pub fn tags(&self) -> Vec<Tag> {
        if self.depot.fronts.len() != self.slots.len() || self.on_station_deck() {
            return Vec::new();
        }
        let offer = self.label_offer().filter(|o| o.1 != self.label(o.0) && o.1.is_some());
        let eye = self.eye().0;
        let mut out = Vec::new();
        for (s, slot) in self.slots.iter().enumerate() {
            let front = self.depot.fronts[s].as_vec3();
            let to = eye - slot.pos;
            if slot.only.is_some() || to.length() > 220. || matches!(self.hull.get(slot.root), 0 | 14) {
                continue;
            }
            let h = slot_half(slot.size) as f32;
            let (at, deep) = if slot.up.y == 0 {
                // Between the rows of a shelf that hangs on a wall.
                (slot.pos - Vec3::Y * (h + 1.) - front * (h - 3.), 3.)
            } else {
                // On the edge of the tray, or of the board in front of that.
                let tray = slot.pos - slot.up.as_vec3() * (h + 1.);
                let edge = |n: &i32| self.wall((tray + front * (h + 1. + *n as f32)).floor().as_ivec3());
                let lip = (0..4).take_while(edge).count() as f32;
                (tray + front * (h + 0.55 + lip) - Vec3::Y * 0.2, 0.6)
            };
            // Not from behind it. Those of a shelf are farther back than what they are for.
            if (eye - at).dot(front) < 0. {
                continue;
            }
            // Whatever is in hand shows on the tag ahead.
            let offered = offer.filter(|o| o.0 == s).and_then(|o| o.1);
            let locked = offered.is_none() && self.label(s).is_some();
            let shown = offered.or(self.label(s)).or_else(|| Some(self.items[self.held_by(s)?].kind));
            let name = shown.map_or(String::new(), |k| short(&catalog().items[k].name));
            out.push(Tag {
                slot: s,
                plate: Plate::new(at, front, Vec3::Y),
                half: Vec2::new(h - 0.5, 1.15),
                deep,
                name,
                locked,
            });
        }
        out.sort_by(|a, b| a.plate.at.distance(eye).total_cmp(&b.plate.at.distance(eye)));
        out
    }
}
