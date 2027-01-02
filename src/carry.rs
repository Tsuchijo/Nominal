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
    fn hang(&mut self, place: usize, t: Tool, item: &Item) {
        self.belt[place] = Some(t);
        match t {
            Tool::Foam => self.foam.left = item.fill.unwrap_or(crate::foam::FULL),
            Tool::Weld => self.weld.wire = item.wire.unwrap_or(crate::weld::SPOOL),
            _ => self.arms.take(t, item.fill),
        }
    }
    /// Hang item `i`, a tool, on the belt. If that is full, one takes the place of the
    /// other. Hands stay free until it is drawn.
    pub(crate) fn take_tool(&mut self, i: usize, t: Tool) {
        let place = self.loop_for(t);
        let item = self.remove_item(i);
        let old = self.unhang(place);
        self.hang(place, t, &item);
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
    /// The place that is in use: 1 for hands, and 2 or 3 for the tool that is out.
    fn in_use(&self) -> usize {
        let out = |b: &Option<Tool>| self.tool != Tool::Hands && *b == Some(self.tool);
        self.belt.iter().position(out).map_or(1, |b| b + 2)
    }
    /// The item ahead that goes in one of the places on them, and the place where it ends
    /// up. Places have the numbers of their keys. The error says why it does not.
    fn trade_for(&self, place: usize) -> Result<(usize, usize), String> {
        let Some(i) = self.aimed_item() else {
            return Err("LOOK AT SOMETHING WITHIN REACH TO SWAP".into());
        };
        let spec = self.items[i].spec();
        let name = spec.name.as_str();
        if spec.gear.is_some() {
            let to = crate::gear::KEY;
            return match place == 1 || place == to {
                true => Ok((i, to)),
                false => Err(format!("{name}   /   HOLD {to} TO PUT IT ON")),
            };
        }
        if let Some(t) = spec.tool {
            // Nobody has two of a kind, so the one they have is changed for it.
            let same = self.belt.iter().position(|b| *b == Some(t));
            let free = || self.belt.iter().position(Option::is_none);
            return match (place, same) {
                (1..=3, Some(b)) => Ok((i, b + 2)),
                (2..=3, None) => Ok((i, place)),
                (1, None) if self.in_use() > 1 => Ok((i, self.in_use())),
                (1, None) => match free() {
                    Some(b) => Ok((i, b + 2)),
                    None => Err("YOUR BELT IS FULL   /   HOLD 2 OR 3 TO SWAP ONE".into()),
                },
                _ => Err(format!("{name}   /   GOES ON YOUR BELT")),
            };
        }
        match place {
            1 => Ok((i, 1)),
            4 if spec.plate || spec.charge || spec.seal || spec.ported() => Ok((i, 4)),
            4 => Err(format!("{name}   /   DOES NOT GO ON YOUR BACK")),
            5..=6 if spec.pocket => Ok((i, place)),
            5..=6 => Err(format!("{name}   /   TOO LARGE FOR A POCKET")),
            _ => Err(format!("{name}   /   NOT A TOOL")),
        }
    }
    /// The item that R would change what is in hand for.
    pub fn trade_ahead(&self) -> Option<usize> {
        self.trade_at(1)
    }
    /// The one that would go to a place on them.
    pub fn trade_at(&self, place: usize) -> Option<usize> {
        if self.mode != Mode::Suit || self.grab.is_some() {
            return None;
        }
        self.trade_for(place).ok().map(|t| t.0)
    }
    /// Name of what they would let go of.
    pub fn in_hand(&self) -> Option<&'static str> {
        let kind = match self.tool {
            Tool::Hands => self.carry.map(|i| self.items[i].kind).or(self.back.map(|p| p.kind)),
            t => catalog().items.iter().position(|i| i.tool == Some(t)),
        };
        kind.map(|k| catalog().items[k].name.as_str())
    }
    /// Take off or out what is in one of the places.
    fn take_from(&mut self, place: usize) -> Option<Item> {
        match place {
            1 => self.carry.map(|i| self.remove_item(i)),
            2..=3 => self.unhang(place - 2),
            4 => self.unpack(),
            crate::gear::KEY => self.take_gear(),
            _ => self.pockets.get_mut(place - FIRST)?.take(),
        }
    }
    /// Change what is in one of the places on them for the item ahead. The old one goes
    /// where the new one was if it fits there, and is let go of otherwise.
    pub(crate) fn trade_place(&mut self, place: usize) {
        if self.mode != Mode::Suit || self.maimed() {
            return;
        }
        if self.grab.is_some() {
            return self.notify("YOUR HANDS ARE FULL");
        }
        let (i, to) = match self.trade_for(place) {
            Ok(t) => t,
            Err(why) => return self.notify(why),
        };
        let mut new = self.remove_item(i);
        let slot = new.slot.take();
        // What leaves the hand is not always in the place that the new one goes to.
        let hand = self.in_use();
        let from = if place == 1 && (hand == 1 || to == 1) { hand } else { to };
        let mut olds = vec![self.take_from(from)];
        if to != from {
            olds.push(self.take_from(to));
        }
        let name = new.spec().name.as_str();
        let drawn = place == 1 || hand == to;
        match to {
            1 => {
                self.tool = Tool::Hands;
                (new.pos, new.velocity) = (self.pos, self.velocity);
                self.items.push(new);
                self.carry = Some(self.items.len() - 1);
            }
            2..=3 => {
                let t = new.spec().tool.expect("a tool");
                self.hang(to - 2, t, &new);
                if drawn {
                    self.draw_tool(to - 2);
                }
            }
            4 => {
                self.items.push(new);
                self.wear(self.items.len() - 1);
            }
            crate::gear::KEY => self.gear = Some(new.kind),
            _ => self.pockets[to - FIRST] = Some(new),
        }
        let mut free = slot;
        let mut text = name.to_owned();
        for mut old in olds.into_iter().flatten() {
            let was = old.spec().name.as_str();
            match free.filter(|s| self.slots[*s].takes(old.kind)) {
                Some(s) => {
                    free = None;
                    old.secure(s, &self.slots[s]);
                    self.items.push(old);
                    text += &format!("   /   {was} PUT IN ITS PLACE");
                }
                None => {
                    self.drop_item(old);
                    text += &format!("   /   {was} LET GO");
                }
            }
        }
        self.notify(text);
    }
    /// What is in hand, or else on the back.
    fn give(&mut self) -> Option<Item> {
        match self.in_use() {
            1 if self.carry.is_none() => self.unpack(),
            place => self.take_from(place),
        }
    }
    /// Let go of what is in hand, or else of what is on the back, wherever they look.
    pub(crate) fn drop_held(&mut self) {
        if self.mode != Mode::Suit || self.maimed() {
            return;
        }
        let Some(item) = self.give() else {
            return self.notify("NOTHING TO DROP");
        };
        let name = item.spec().name.as_str();
        self.drop_item(item);
        self.notify(format!("{name}   /   LET GO"));
    }
    /// Change what is in hand for the item ahead, or put it into the free place there.
    pub(crate) fn put_down(&mut self) {
        if self.mode != Mode::Suit || self.maimed() {
            return;
        }
        // A crate in hand is unpacked, and one ahead is there to take from.
        if self.unpack_crate() || self.take_out() {
            return;
        }
        let tool = |t: Tool| catalog().items.iter().position(|i| i.tool == Some(t));
        let kind = match self.tool {
            Tool::Hands => self.carry.map(|i| self.items[i].kind).or(self.back.map(|p| p.kind)),
            t => tool(t),
        };
        if let Some(at) = kind.and_then(|k| self.crate_for(k)) {
            if let Some(item) = self.give() {
                let name = item.spec().name.as_str();
                self.put_in(at, item);
                self.notify(format!("{name}   /   IN THE CRATE"));
            }
            return;
        }
        if self.aimed_item().is_some() {
            return self.trade_place(1);
        }
        let Some(kind) = kind else {
            return self.notify("NOTHING TO PUT DOWN");
        };
        if !self.room_ahead(kind) {
            return self.notify("NO FREE SLOT THERE   /   HOLD R TO DROP IT");
        }
        let Some(item) = self.give() else { return };
        let name = item.spec().name.as_str();
        let how = match self.set_down(item) {
            Put::Stowed => "STOWED",
            Put::Stacked => "STACKED",
            Put::Loose => "LET GO",
        };
        self.notify(format!("{name}   /   {how}"));
    }
    /// Whether there is a slot or a stack ahead for a kind of item.
    fn room_ahead(&self, kind: usize) -> bool {
        let small = catalog().items[kind].width <= crate::press::CUBE;
        let stack = || self.stack_ahead().is_some_and(|(pile, at)| self.vacant(self.piles[pile].place(at)));
        self.free_slot(kind).is_some() || small && stack()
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
        self.drop_item(item);
        Put::Loose
    }
    pub(crate) fn drop_item(&mut self, mut item: Item) {
        let ahead = self.basis()[0];
        // Nose against a wall there is still room where whoever holds it is.
        let clear = |p: &Vec3| !self.hull.solid_at(*p, item.half() * 1.5);
        let near = [12., 8., 4.].map(|far| self.pos + ahead * far);
        item.pos = near.into_iter().find(clear).unwrap_or(self.pos);
        item.slot = None;
        item.velocity = self.velocity + ahead * PUSH;
        item.spin = Vec3::new(0.3, 0.2, -0.25);
        self.items.push(item);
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
        fn on(kind: usize, belt: &[Option<Tool>; 2], back: Option<crate::pack::Pack>, pockets: &[Option<Item>; POCKETS], gear: crate::gear::Worn) -> usize {
            let tool = catalog().items[kind].tool;
            let belt = belt.iter().filter(|b| b.is_some() && **b == tool).count();
            let back = back.is_some_and(|b| b.kind == kind) as usize;
            let gear = (gear == Some(kind)) as usize;
            belt + back + gear + pockets.iter().flatten().filter(|p| p.kind == kind).count()
        }
        let mate = self.mate.as_ref();
        on(kind, &self.belt, self.back, &self.pockets, self.gear) + mate.map_or(0, |m| on(kind, &m.belt, m.back, &m.pockets, m.gear))
    }
}
