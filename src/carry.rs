//! What people have on them: two tools on the belt, two small things in the pockets,
//! one thing on the back and one in hand. All of it can be put down anywhere: into the
//! slot or onto the stack ahead, and otherwise it is let go of.
use crate::{
    items::Item,
    modules::catalog,
    sim::{Mode, Sim, Tool},
};
use glam::Vec3;
/// Pockets on a suit, and the key of the first one.
pub const POCKETS: usize = 2;
pub const FIRST: usize = 5;
/// How fast something leaves the hand, in cells per second.
const PUSH: f32 = 8.;
/// What became of something that was put down.
enum Put {
    Stowed,
    Stacked,
    Loose,
}
impl Sim {
    /// Whether a tool is on the belt. Hands always are.
    pub fn has(&self, t: Tool) -> bool {
        t == Tool::Hands || self.belt.contains(&Some(t))
    }
    /// Take the tool in one of the two loops of the belt in hand. Something small that
    /// was there goes into a pocket if one is free.
    pub fn draw_tool(&mut self, place: usize) {
        let Some(t) = self.belt[place] else {
            return self.notify("NO TOOL IN THAT LOOP   /   TAKE ONE FROM STORAGE");
        };
        if let (Some(i), Some(n)) = (self.carry, self.pockets.iter().position(Option::is_none)) {
            if self.items[i].spec().pocket {
                self.pocket(n);
            }
        }
        self.tool = t;
        self.grip = place;
    }
    /// The loop that a tool from storage goes in: that of another one like it, or a free
    /// one, or else the one that was used last.
    pub fn loop_for(&self, t: Tool) -> usize {
        let find = |what: Option<Tool>| self.belt.iter().position(|b| *b == what);
        find(Some(t)).or_else(|| find(None)).unwrap_or(self.grip)
    }
    /// Take a tool off the belt, with what is left in it.
    fn unhang(&mut self, place: usize) -> Option<Item> {
        let t = self.belt[place]?;
        let kind = catalog().items.iter().position(|i| i.tool == Some(t))?;
        let mut item = Item::new(kind, self.pos);
        match t {
            Tool::Foam => item.fill = Some(self.foam.left),
            Tool::Weld => item.wire = Some(self.weld.wire),
            _ => item.fill = self.arms.left(t),
        }
        self.belt[place] = None;
        if self.tool == t {
            self.tool = Tool::Hands;
        }
        Some(item)
    }
    /// Hang item `i`, a tool, on the belt. If that is full, one takes the place of the
    /// other. Hands stay free until it is drawn.
    pub(crate) fn take_tool(&mut self, i: usize, t: Tool) {
        let place = self.loop_for(t);
        let item = self.remove_item(i);
        let old = self.unhang(place);
        self.belt[place] = Some(t);
        match t {
            Tool::Foam => self.foam.left = item.fill.unwrap_or(crate::foam::FULL),
            Tool::Weld => self.weld.wire = item.wire.unwrap_or(crate::weld::SPOOL),
            _ => self.arms.take(t, item.fill),
        }
        let name = item.spec().name.as_str();
        let Some(mut old) = old else {
            return self.notify(format!("{name} ON YOUR BELT   /   {} TO USE IT", place + 2));
        };
        let was = old.spec().name.as_str();
        match item.slot.filter(|s| self.slots[*s].takes(old.kind)) {
            Some(s) => {
                old.secure(s, &self.slots[s]);
                self.items.push(old);
            }
            None => match self.crate_for(old.kind) {
                Some(at) => self.put_in(at, old),
                None => {
                    self.set_down(old);
                }
            },
        }
        self.notify(match was == name {
            true => format!("{name} CHANGED FOR ANOTHER   /   {} TO USE IT", place + 2),
            false => format!("{name} INSTEAD OF {was}   /   {} TO USE IT", place + 2),
        });
    }
    /// The tool ahead that R trades the one in hand for.
    pub fn trade_ahead(&self) -> Option<(usize, Tool)> {
        if self.tool == Tool::Hands || self.mode != Mode::Suit {
            return None;
        }
        let i = self.aimed_item()?;
        Some((i, self.items[i].spec().tool?))
    }
    /// Put down what is in hand, or else what is on the back.
    pub(crate) fn put_down(&mut self) {
        if self.mode != Mode::Suit || self.maimed() {
            return;
        }
        if let Some((i, t)) = self.trade_ahead() {
            // One of the same kind is changed, and otherwise the one in hand.
            let hand = self.belt.iter().position(|b| *b == Some(self.tool));
            self.grip = hand.unwrap_or(self.grip);
            self.take_tool(i, t);
            self.draw_tool(self.loop_for(t));
            return;
        }
        // A crate in hand is unpacked, and one ahead is there to take from.
        if self.unpack_crate() || self.take_out() {
            return;
        }
        let item = if self.tool != Tool::Hands {
            let place = self.belt.iter().position(|b| *b == Some(self.tool));
            place.and_then(|p| self.unhang(p))
        } else if let Some(i) = self.carry {
            Some(self.remove_item(i))
        } else {
            self.unpack()
        };
        let Some(item) = item else {
            return self.notify("NOTHING TO PUT DOWN");
        };
        let name = item.spec().name.as_str();
        if let Some(at) = self.crate_for(item.kind) {
            self.put_in(at, item);
            return self.notify(format!("{name}   /   IN THE CRATE"));
        }
        let how = match self.set_down(item) {
            Put::Stowed => "STOWED",
            Put::Stacked => "STACKED",
            Put::Loose => "LET GO",
        };
        self.notify(format!("{name}   /   {how}"));
    }
    /// Into the slot ahead, onto the stack ahead, or let go of.
    fn set_down(&mut self, mut item: Item) -> Put {
        let slot = self.free_slot(item.kind);
        // As with things in hand, the one that is looked at comes first.
        if slot.is_none_or(|s| !self.through(s)) && item.spec().width <= crate::press::CUBE {
            if let Some((pile, at)) = self.stack_ahead() {
                if self.vacant(self.piles[pile].place(at)) {
                    self.place_item(pile, at, item);
                    return Put::Stacked;
                }
            }
        }
        if let Some(s) = slot {
            item.secure(s, &self.slots[s]);
            self.items.push(item);
            return Put::Stowed;
        }
        let ahead = self.basis()[0];
        // Nose against a wall there is still room where whoever holds it is.
        let clear = |p: &Vec3| !self.hull.solid_at(*p, item.half() * 1.5);
        let near = [12., 8., 4.].map(|far| self.pos + ahead * far);
        item.pos = near.into_iter().find(clear).unwrap_or(self.pos);
        item.slot = None;
        item.velocity = self.velocity + ahead * PUSH;
        item.spin = Vec3::new(0.3, 0.2, -0.25);
        self.items.push(item);
        Put::Loose
    }
    /// Swap what is in hand with what is in a pocket. Either may be nothing.
    pub(crate) fn pocket(&mut self, n: usize) {
        if self.mode != Mode::Suit || self.maimed() {
            return;
        }
        if self.grab.is_some() {
            return self.notify("YOUR HANDS ARE FULL");
        }
        let hand = self.carry.filter(|_| self.tool == Tool::Hands);
        if let Some(i) = hand.filter(|i| !self.items[*i].spec().pocket) {
            let name = self.items[i].spec().name.as_str();
            return self.notify(format!("{name}   /   TOO LARGE FOR A POCKET"));
        }
        let put = hand.map(|i| self.remove_item(i));
        let Some(mut out) = std::mem::replace(&mut self.pockets[n], put) else {
            let text = match &self.pockets[n] {
                Some(p) => format!("{} IN YOUR POCKET   /   {} TO TAKE IT OUT", p.spec().name, n + FIRST),
                None => "NOTHING IN THAT POCKET   /   SMALL SUPPLIES GO THERE".into(),
            };
            return self.notify(text);
        };
        self.tool = Tool::Hands;
        out.pos = self.pos;
        out.velocity = self.velocity;
        self.notify(out.spec().name.as_str());
        self.items.push(out);
        self.carry = Some(self.items.len() - 1);
    }
    /// Open a box of rounds from a pocket. False if there is none.
    pub(crate) fn pocket_rounds(&mut self) -> bool {
        let box_of = |p: &Option<Item>| p.as_ref().is_some_and(|p| p.spec().arms);
        let Some(n) = self.pockets.iter().position(box_of) else {
            return false;
        };
        self.pockets[n] = None;
        self.restock_arms();
        true
    }
    /// How many of a kind this crew has on them.
    pub(crate) fn worn(&self, kind: usize) -> usize {
        fn on(kind: usize, belt: &[Option<Tool>; 2], back: Option<crate::pack::Pack>, pockets: &[Option<Item>; POCKETS]) -> usize {
            let tool = catalog().items[kind].tool;
            let belt = belt.iter().filter(|b| b.is_some() && **b == tool).count();
            let back = back.is_some_and(|b| b.kind == kind) as usize;
            belt + back + pockets.iter().flatten().filter(|p| p.kind == kind).count()
        }
        let mate = self.mate.as_ref();
        on(kind, &self.belt, self.back, &self.pockets) + mate.map_or(0, |m| on(kind, &m.belt, m.back, &m.pockets))
    }
}
