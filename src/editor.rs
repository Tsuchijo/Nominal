//! Shipyard state: camera, picking and edits. The window loop feeds it input
//! and draws the ship it previews. No GPU or window types here.
use crate::{
    modules::{across, all, at_spot, catalog, spot, Hardpoint, Module, Size, System, WALL},
    parts::{
        held, middle, restocked, rotate, shelves, starter, upright, Bounds, Design, Gear, Part, Stock, STARTERS,
        TILE, TURNS,
    },
    sim::Sim,
};
use glam::{IVec3, Quat, Vec3};
/// Horizontal field scale shared with the trace shader.
pub const LENS: f32 = 0.72;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Launch,
    /// Look at what is there instead of adding to it.
    Inspect,
    Turn,
    /// Tip the part over about the port it docks with.
    Tip,
    /// Roll fresh stats for the whole ship.
    Run,
    /// Back to factory stats.
    Factory,
    Undo,
    Cut,
    Preset,
    Clear,
    /// The next of the looks in styles.toml, and what is built around a station. Only
    /// in the workshop.
    Style,
    Works,
    /// Ask whether to go without the changes, and the two answers.
    Leave,
    Gone,
    Stay,
    /// Play with a friend on the same network.
    Host,
    Join,
    /// Try out weapons, with nothing at stake.
    Range,
    Quit,
    /// One of the ships that a run can begin with.
    Ship(usize),
}
/// A line of the main menu.
pub struct Entry {
    pub key: &'static str,
    pub label: &'static str,
    pub note: &'static str,
    pub act: Act,
}
const fn entry(key: &'static str, label: &'static str, note: &'static str, act: Act) -> Entry {
    Entry { key, label, note, act }
}
pub const START: [Entry; 5] = [
    entry("ENTER", "BEGIN THE RUN", "WITH THE SHIP BELOW", Act::Launch),
    entry("H", "HOST A CREW", "A FRIEND USES A CODE", Act::Host),
    entry("J", "JOIN A CREW", "FLY WITH A FRIEND", Act::Join),
    entry("G", "GUN RANGE", "TEST GUNS AND TOOLS", Act::Range),
    entry("F10", "QUIT", "BACK TO THE DESKTOP", Act::Quit),
];
/// Where text controls are, in letters.
pub struct Place {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}
impl Place {
    fn holds(&self, x: usize, y: usize) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}
/// Where a line of the main menu is.
pub const fn line_place(n: usize) -> Place {
    Place { x: 4, y: 14 + 4 * n, w: 28, h: 3 }
}
/// And one of the ships to choose from.
pub const fn ship_place(n: usize) -> Place {
    Place { x: 4 + 31 * n, y: 44, w: 30, h: 5 }
}
/// Text buttons as (column, row, label), on the 100 x 56 glyph screen.
pub const BUTTONS: [(usize, usize, &str, Act); 11] = [
    (73, 39, " ENTER   ORDER THIS SHIP ", Act::Launch),
    (73, 40, " R       TURN PART       ", Act::Turn),
    (73, 41, " T       ROLL PART       ", Act::Tip),
    (73, 42, " G       NEW RUN STATS   ", Act::Run),
    (73, 43, " F       FACTORY STATS   ", Act::Factory),
    (73, 44, " Z       UNDO            ", Act::Undo),
    (73, 45, " V       CUTAWAY         ", Act::Cut),
    (73, 46, " N       NEXT EXAMPLE    ", Act::Preset),
    (73, 47, " BKSP    START OVER      ", Act::Clear),
    (73, 48, " ESC     KEEP THE OLD ONE", Act::Leave),
    (73, 49, " I       INSPECT ROOMS   ", Act::Inspect),
];
/// The answers to whether to leave.
pub const LEAVING: [(usize, usize, &str, Act); 2] = [
    (43, 29, " Y   LEAVE    ", Act::Gone),
    (43, 31, " ESC STAY HERE", Act::Stay),
];
/// More of them for the workshop.
pub const LOOKS: [(usize, usize, &str, Act); 2] = [
    (73, 1, " P       NEXT STYLE      ", Act::Style),
    (73, 3, " O       BUILT AROUND IT ", Act::Works),
];
pub const PALETTE_X: usize = 2;
pub const PALETTE_WIDTH: usize = 31;
pub const SEARCH_Y: usize = 4;
pub const PALETTE_Y: usize = 6;
pub const PALETTE_ROWS: usize = 42;
/// One line of the parts list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Line {
    Group(usize),
    Module(usize),
    /// Something for the shelf that is looked at.
    Item(usize),
    /// Away from that, to the parts.
    Back,
}
/// What a click would add.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ghost {
    Part(Part),
    Gear(Gear),
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Line(Line),
    Search,
    Act(Act),
    /// Blank part of the list.
    Nothing,
}
/// Side of a placed tile under the mouse.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hover {
    pub part: usize,
    pub tile: IVec3,
    pub dir: IVec3,
    /// Hardpoint slot nearest the mouse, if this side has any.
    pub slot: Option<u16>,
    /// Equipment under the mouse, in front of the hull.
    pub gear: Option<usize>,
}
/// Something in the ship, and the view to go back to after a close look at it.
#[derive(Clone, Copy, Debug)]
struct Close {
    part: usize,
    gear: Option<usize>,
    pitch: f32,
    distance: f32,
    cut: i32,
}
/// How a close look is framed.
const STEEP: f32 = -0.95;
pub struct Editor {
    /// Whether this is for a file in ships/, which can be a station or a raider.
    pub workshop: bool,
    /// Whether it asks if somebody really wants to go.
    pub leaving: bool,
    /// How many of each module the crew does not have to pay for: those in their ship, and
    /// those they salvaged.
    pub owned: std::collections::BTreeMap<&'static str, u32>,
    /// Modules and items that somebody has cleared the crew for.
    pub cleared: std::collections::BTreeSet<&'static str>,
    /// Which of the ships to begin with is shown, before a run. None in the yard.
    pub first: Option<usize>,
    /// Line of the main menu that Enter picks, and what the mouse is on there.
    pub marked: usize,
    pub over: Option<Act>,
    pub design: Design,
    pub pick: usize,
    pub turn: usize,
    pub tip: usize,
    pub hover: Option<Hover>,
    /// Part that a click would place, or why it cannot.
    pub ghost: Option<Result<Ghost, &'static str>>,
    /// Production run that new parts come from. 0 is factory spec.
    pub run: u32,
    /// Filter typed into the parts list, and whether keys go to it.
    pub search: String,
    pub typing: bool,
    /// The group unfolded in the parts list.
    pub open: usize,
    pub scroll: usize,
    /// Decks hidden from the top.
    pub cut: i32,
    /// Whether that is only for the sake of what is being placed.
    peek: bool,
    pub message: String,
    /// The preview no longer matches the design.
    pub stale: bool,
    /// How far the hull on the screen is moved from the design. It can be a little
    /// behind the draft.
    pub shown: Option<IVec3>,
    /// The last draft that a preview was made of.
    asked: Option<Design>,
    undo: Vec<Design>,
    preset: usize,
    yaw: f32,
    pitch: f32,
    distance: f32,
    focus: Vec3,
    mouse: Option<[f32; 2]>,
    /// Nothing is held, and a click looks into what is under the mouse.
    pub inspect: bool,
    close: Option<Close>,
    /// Pitch and distance that the camera is on its way to.
    goal: Option<(f32, f32)>,
}
impl Editor {
    /// The choice of a ship to begin with.
    pub fn start() -> Self {
        let mut e = Self::new(starter(0));
        e.first = Some(0);
        e.inspect = true;
        e
    }
    /// The next one of them, or the one before.
    pub fn browse(&mut self, by: i32) {
        let n = self.first.unwrap_or(0) as i32 + by;
        self.act(Act::Ship(n.rem_euclid(STARTERS.len() as i32) as usize));
    }
    /// Move along the main menu.
    pub fn mark(&mut self, by: i32) {
        self.marked = (self.marked as i32 + by).rem_euclid(START.len() as i32) as usize;
    }
    /// The mouse is on this in the main menu.
    pub fn hover(&mut self, hit: Option<Hit>) {
        self.over = match hit {
            Some(Hit::Act(a)) => Some(a),
            _ => None,
        };
        if let Some(n) = START.iter().position(|l| Some(l.act) == self.over) {
            self.marked = n;
        }
    }
    pub fn new(design: Design) -> Self {
        let mut e = Self {
            workshop: false,
            leaving: false,
            cleared: Default::default(),
            owned: Default::default(),
            first: None,
            marked: 0,
            over: None,
            run: design.parts.last().map_or(0, |p| p.run),
            design,
            pick: 0,
            search: String::new(),
            typing: false,
            open: 0,
            scroll: 0,
            turn: 0,
            tip: 0,
            hover: None,
            ghost: None,
            cut: 0,
            peek: false,
            message: "PARTS DOCK AT MINT RINGS. EQUIPMENT GOES ON MARKED HARDPOINTS".into(),
            stale: true,
            shown: None,
            asked: None,
            undo: Vec::new(),
            preset: 0,
            yaw: 0.7,
            pitch: -0.55,
            distance: 0.,
            focus: Vec3::ZERO,
            mouse: None,
            inspect: false,
            close: None,
            goal: None,
        };
        e.show("HALLWAY");
        // Nothing is placed until a part is picked.
        e.inspect = true;
        e.focus = e.middle();
        e.step_back();
        e
    }
    pub fn module(&self) -> Module {
        all().nth(self.pick).unwrap()
    }
    /// Select by id. Unknown ids are ignored.
    pub fn show(&mut self, id: &str) {
        if let Some(i) = all().position(|m| m.id == id) {
            self.select(i)
        }
    }
    /// The design including the part under the cursor.
    pub fn draft(&self) -> Design {
        let mut d = self.design.clone();
        match self.ghost {
            Some(Ok(Ghost::Part(p))) => d.parts.push(p),
            Some(Ok(Ghost::Gear(g))) => d.gear.push(g),
            _ => {}
        }
        d
    }
    /// The parts list as shown: one open group, or everything that matches.
    pub fn lines(&self) -> Vec<Line> {
        let c = catalog();
        let mut out = Vec::new();
        if let Some((m, stock)) = self.shelf() {
            let most = shelves(m).iter().map(|p| p.0).max();
            let cleared = |k: &usize| c.items[*k].locked.is_none() || self.workshop || self.cleared.contains(c.items[*k].id.as_str());
            let sold = |k: &usize| Some(c.items[*k].size) <= most && crate::depot::cost(*k).is_some() && cleared(k);
            let all = (0..c.items.len()).filter(|k| sold(k) || stock.contains(&(*k as u8 + 1)));
            out.push(Line::Back);
            out.extend(all.map(Line::Item));
            return out;
        }
        for (g, name) in c.groups.iter().enumerate() {
            let found: Vec<_> = (0..c.specs.len())
                .filter(|&i| c.specs[i].group == *name && self.offers(i))
                .filter(|&i| self.search.is_empty() && g == self.open || self.matches(i))
                .map(Line::Module)
                .collect();
            let any = (0..c.specs.len()).any(|i| c.specs[i].group == *name && self.offers(i));
            if self.search.is_empty() && any || !found.is_empty() {
                out.push(Line::Group(g));
                out.extend(found);
            }
        }
        out
    }
    /// Whether one more of a part costs nothing.
    pub fn free(&self, m: Module) -> bool {
        let own = self.owned.get(m.id).copied().unwrap_or(0) as usize;
        own > 0 && self.design.modules().filter(|o| o.id == m.id).count() < own
    }
    /// Whoever has to clear the crew first before they can have one more of a part.
    pub fn barred(&self, m: Module) -> Option<&'static str> {
        let who = m.locked.as_ref().filter(|_| !self.workshop && !self.cleared.contains(m.id));
        match self.free(m) {
            true => None,
            false => who.and_then(|_| catalog().specs.iter().find(|s| s.id == m.id)?.locked.as_deref()),
        }
    }
    /// Whether a part can be picked. Those of stations only in the workshop.
    pub fn offers(&self, i: usize) -> bool {
        let m = &catalog().specs[i];
        !m.retired || self.workshop && m.group == crate::modules::STATION
    }
    fn matches(&self, i: usize) -> bool {
        let m = &catalog().specs[i];
        let size = m.mount.map_or("", |s| s.name());
        !self.search.is_empty()
            && self.search.split_whitespace().all(|w| {
                [m.name, m.group, m.note, size]
                    .iter()
                    .any(|t| t.contains(w))
            })
    }
    /// Move through the parts list, opening groups along the way.
    pub fn walk(&mut self, by: i32) {
        let c = catalog();
        let me = &*self;
        let order: Vec<usize> = c
            .groups
            .iter()
            .flat_map(|g| {
                (0..c.specs.len()).filter(move |&i| c.specs[i].group == *g && me.offers(i))
            })
            .filter(|&i| me.search.is_empty() || me.matches(i))
            .collect();
        if order.is_empty() {
            return;
        }
        let next = match order.iter().position(|&i| i == self.pick) {
            Some(at) => (at as i32 + by).rem_euclid(order.len() as i32) as usize,
            None => 0,
        };
        self.select(order[next]);
    }
    pub fn unfold(&mut self, group: usize) {
        self.search.clear();
        self.typing = false;
        self.open = group;
        self.reveal();
    }
    pub fn roll(&mut self, by: i32) {
        let most = self.lines().len().saturating_sub(PALETTE_ROWS);
        self.scroll = (self.scroll as i32 + by).clamp(0, most as i32) as usize;
    }
    /// Scroll until the picked part shows.
    fn reveal(&mut self) {
        let lines = self.lines();
        if let Some(at) = lines.iter().position(|l| *l == Line::Module(self.pick)) {
            self.scroll = self
                .scroll
                .clamp((at + 1).saturating_sub(PALETTE_ROWS), at.max(1) - 1);
        }
        self.roll(0);
    }
    /// Characters for the filter. None deletes one.
    pub fn typed(&mut self, c: Option<char>) {
        match c {
            Some(c) if self.search.len() < 18 && (c.is_ascii_alphanumeric() || c == ' ') => {
                self.search.push(c.to_ascii_uppercase())
            }
            None => {
                self.search.pop();
            }
            _ => {}
        }
        self.scroll = 0;
        if !self.search.is_empty() && !self.matches(self.pick) {
            self.walk(0);
        }
    }
    /// Rebuild every part from another production run.
    pub fn reroll(&mut self, run: u32) {
        let mut d = self.design.clone();
        self.run = run;
        d.parts.iter_mut().for_each(|p| p.run = run);
        d.gear.iter_mut().for_each(|g| g.run = run);
        self.change(d);
    }
    pub fn preview(&self) -> Sim {
        Sim::from_design(&self.draft())
    }
    /// The draft, if the preview has to be made again. Placing what was already shown
    /// changes nothing.
    pub fn changed(&mut self) -> Option<Design> {
        if !std::mem::take(&mut self.stale) {
            return None;
        }
        let draft = self.draft();
        if self.asked.as_ref() == Some(&draft) {
            return None;
        }
        self.asked = Some(draft.clone());
        Some(draft)
    }
    /// The part or equipment being inspected: the one up close, or else the one
    /// under the mouse.
    pub fn target(&self) -> Option<(usize, Option<usize>)> {
        let close = self.close.map(|c| (c.part, c.gear));
        let over = self.hover.map(|h| (h.part, h.gear));
        close.or(over).filter(|_| self.inspect)
    }
    /// What it is, and the run it was made in.
    pub fn target_module(&self) -> Option<(Module, u32)> {
        Some(match self.target()? {
            (_, Some(g)) => (self.design.gear[g].module, self.design.gear[g].run),
            (p, _) => (self.design.parts[p].module, self.design.parts[p].run),
        })
    }
    pub fn close_up(&self) -> bool {
        self.close.is_some()
    }
    /// Name tags for the rooms in view, nearest first: where on the screen, as from
    /// aim(), and whether it is the one being inspected.
    pub fn tags(&self) -> Vec<([f32; 2], &'static str, bool)> {
        if !self.inspect {
            return Vec::new();
        }
        let (eye, head) = self.camera();
        let ceiling = self.ceiling().unwrap_or(f32::INFINITY);
        let mut boxes = Vec::new();
        for (i, p) in self.design.parts.iter().enumerate() {
            for t in p.tiles() {
                let lo = (t * TILE).as_vec3() + 4.;
                let hi = lo + TILE as f32 - 8.;
                if lo.y < ceiling {
                    boxes.push((i, lo, hi.min(Vec3::new(hi.x, ceiling, hi.z))));
                }
            }
        }
        // The room that is seen first on the way to a point.
        let first = |at: Vec3| {
            let inv = (at - eye).map(|v| 1. / if v.abs() < 1e-4 { 1e-4 } else { v });
            let met = boxes.iter().filter_map(|(i, lo, hi)| {
                let (a, b) = ((*lo - eye) * inv, (*hi - eye) * inv);
                let near = a.min(b).max_element();
                (near > 0. && near < a.max(b).min_element()).then_some((near, *i))
            });
            met.min_by(|a, b| a.0.total_cmp(&b.0)).map(|m| m.1)
        };
        let mut out = Vec::new();
        for (i, p) in self.design.parts.iter().enumerate() {
            let marked = self.target() == Some((i, None));
            // In the middle, or else on a side that nothing is in front of.
            let sides = boxes.iter().filter(|b| b.0 == i).flat_map(|(_, lo, hi)| {
                let (c, half) = ((*lo + *hi) * 0.5, (*hi - *lo) * 0.5);
                let axes = [Vec3::Y, Vec3::X, Vec3::Z];
                let all = axes.into_iter().flat_map(|a| [a, -a]);
                all.map(move |a| c + a * half * 0.9)
            });
            let mut spots = std::iter::once(center(p)).chain(sides);
            let Some(at) = spots.find(|at| marked || first(*at) == Some(i)) else {
                continue;
            };
            let to = head.inverse() * (at - eye);
            if to.z < -1. {
                let uv = [to.x / -to.z / LENS, to.y / to.z / LENS];
                out.push((-to.z, (uv, self.design.title(i), marked)));
            }
        }
        out.sort_by(|a, b| (!a.1 .2, a.0).partial_cmp(&(!b.1 .2, b.0)).unwrap());
        out.into_iter().map(|t| t.1).collect()
    }
    /// Go up to what is under the mouse, with the decks above it cut away. Again, or
    /// on nothing, goes back.
    fn look_closer(&mut self) {
        let over = self.hover.map(|h| (h.part, h.gear));
        let now = self.close.map(|c| (c.part, c.gear));
        let Some((part, gear)) = over.filter(|_| over != now) else {
            return self.step_away();
        };
        let was = self.close.unwrap_or(Close {
            part,
            gear,
            pitch: self.pitch,
            distance: self.distance,
            cut: self.cut,
        });
        self.close = Some(Close { part, gear, ..was });
        let p = self.design.parts[part];
        let tiles = || p.tiles().map(|t| t.y);
        let (low, high) = (tiles().min().unwrap(), tiles().max().unwrap());
        // Equipment outside may be on the very roof that a cut would hide.
        let outside = gear.is_some_and(|g| !self.design.gear[g].inside());
        self.cut = match outside {
            true => 0,
            false => self.design.core().1.y - high + 1,
        };
        let size = p.module.size.max_element().max(high - low + 1);
        self.goal = Some((STEEP, 90. + 75. * size as f32));
        self.refresh();
    }
    /// Back to where a close look began.
    fn step_away(&mut self) {
        if let Some(c) = self.close.take() {
            self.cut = c.cut;
            self.goal = Some((c.pitch, c.distance));
        }
    }
    /// What the camera turns about.
    fn middle(&self) -> Vec3 {
        if let Some(c) = self.close {
            return center(&self.design.parts[c.part]);
        }
        let (lo, hi) = self.design.core();
        (lo + hi + 1).as_vec3() * TILE as f32 * 0.5
    }
    /// Fit the whole ship in view.
    fn step_back(&mut self) {
        let (lo, hi) = self.design.core();
        self.distance = 150. + ((hi - lo + 1).max_element() * TILE) as f32 * 0.5;
    }
    /// Ease the view toward the middle of the ship. True while moving.
    pub fn glide(&mut self) -> bool {
        let mut moving = false;
        if let Some((pitch, distance)) = self.goal {
            let (a, b) = (pitch - self.pitch, distance - self.distance);
            self.pitch += a * 0.18;
            self.distance += b * 0.18;
            moving = a.abs() > 0.003 || b.abs() > 0.3;
            self.goal = self.goal.filter(|_| moving);
        }
        let to = self.middle() - self.focus;
        if to.length() >= 0.3 {
            self.focus += to * 0.18;
            moving = true;
        }
        moving
    }
    /// Design cells to hull cells. The draft may be centered differently.
    pub fn shift(&self) -> Vec3 {
        (self.shown.unwrap_or_else(|| self.draft().offset()) * TILE).as_vec3()
    }
    /// Camera in hull cells.
    pub fn pose(&self) -> (Vec3, Quat) {
        let (eye, head) = self.camera();
        (eye + self.shift(), head)
    }
    fn camera(&self) -> (Vec3, Quat) {
        let head = Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch);
        // In the main menu the ship is between the lists, above the ones to choose from.
        let off = if self.first.is_some() { Vec3::new(-0.055, -0.12, 1.38) } else { Vec3::Z };
        (self.focus + head * off * self.distance, head)
    }
    /// Height above which the cutaway hides the ship, in design cells.
    fn ceiling(&self) -> Option<f32> {
        let top = self.design.core().1.y;
        (self.cut > 0).then(|| ((top + 1 - self.cut) * TILE + TILE / 2 + 12) as f32)
    }
    /// The same height in hull cells, for the renderer.
    pub fn clip(&self) -> Option<f32> {
        self.ceiling().map(|y| y + self.shift().y)
    }
    /// Box around the tiles of the part being placed, in hull cells.
    pub fn frame(&self) -> Option<(Vec3, Vec3, bool)> {
        let s = self.shift();
        let cells = |(lo, hi): Bounds, ok| (lo.as_vec3() + s, (hi + 1).as_vec3() + s, ok);
        if let Some((part, gear)) = self.target() {
            let Some(g) = gear.map(|g| self.design.gear[g]) else {
                return Some(cells(around(&self.design.parts[part]), true));
            };
            return Some(cells(g.bounds(&self.design.hardpoint(&g)?), true));
        }
        Some(match (self.ghost?, self.hover) {
            (Ok(Ghost::Part(p)), _) => cells(around(&p), true),
            (Ok(Ghost::Gear(g)), _) => cells(g.bounds(&self.design.hardpoint(&g)?), true),
            (Err(_), Some(h)) => {
                let host = self.design.parts[h.part];
                if let Some((a, b)) = h.slot.and_then(at_spot) {
                    let p = Hardpoint {
                        tile: h.tile,
                        dir: h.dir,
                        slot: 0,
                        size: Size::Medium,
                        cell: across(h.dir, -WALL, a, b),
                    };
                    return Some(cells(plate(&p), false));
                }
                let mut all = host.hardpoints().filter(|p| p.inside());
                let at = |p: &Hardpoint| (p.tile, p.dir, Some(p.slot)) == (h.tile, h.dir, h.slot);
                if let Some(p) = all.find(at) {
                    return Some(cells(plate(&p), false));
                }
                let t = (h.tile + h.dir) * TILE;
                cells((t, t + TILE - 1), false)
            }
            _ => return None,
        })
    }
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.goal = None;
        self.yaw -= dx;
        self.pitch = (self.pitch - dy).clamp(-1.5, 1.5);
    }
    pub fn zoom(&mut self, n: f32) {
        self.goal = None;
        self.distance = (self.distance * (-n * 0.08).exp()).clamp(120., if self.design.works > 0 { 5000. } else { 1100. });
    }
    /// Which text control is at a glyph cell.
    pub fn control(&self, x: usize, y: usize) -> Option<Hit> {
        let on = |b: &&(usize, usize, &str, Act)| b.1 == y && (b.0..b.0 + b.2.len()).contains(&x);
        if self.first.is_some() {
            if let Some(n) = (0..STARTERS.len()).find(|n| ship_place(*n).holds(x, y)) {
                return Some(Hit::Act(Act::Ship(n)));
            }
            let line = (0..START.len()).find(|n| line_place(*n).holds(x, y));
            return line.map(|n| Hit::Act(START[n].act));
        }
        if self.leaving {
            return Some(LEAVING.iter().find(on).map_or(Hit::Nothing, |b| Hit::Act(b.3)));
        }
        if (PALETTE_X..PALETTE_X + PALETTE_WIDTH).contains(&x) {
            if y == SEARCH_Y {
                return Some(Hit::Search);
            }
            if (PALETTE_Y..PALETTE_Y + PALETTE_ROWS).contains(&y) {
                let line = self.lines().get(y - PALETTE_Y + self.scroll).copied();
                // Below a short list the ship is still in view.
                return line.map(Hit::Line);
            }
        }
        if x >= 73 && (5..39).contains(&y) {
            return Some(Hit::Nothing);
        }
        let more = LOOKS.iter().filter(|_| self.workshop);
        BUTTONS.iter().chain(more).find(on).map(|b| Hit::Act(b.3))
    }
    /// Move the mouse. `uv` spans -1 to 1 vertically, y down. None is off the ship view.
    pub fn aim(&mut self, uv: Option<[f32; 2]>) {
        self.mouse = uv;
        let hover = uv.and_then(|uv| self.find(uv));
        if hover != self.hover {
            self.hover = hover;
            // Equipment keeps its turn from one mount to the next.
            if self.module().mount.is_none() {
                self.turn = 0;
                self.tip = 0;
            }
        }
        self.refresh();
    }
    fn refresh(&mut self) {
        let ghost = self.hover.filter(|_| !self.inspect).map(|h| {
            if self.barred(self.module()).is_some() {
                return Err("LOCKED   /   THE MINING GUILD CLEARS SHIPS FOR THIS");
            }
            if self.module().mount.is_some() {
                return self.mounting(h).map(Ghost::Gear);
            }
            if h.gear.is_some() {
                return Err("EQUIPMENT IS IN THE WAY");
            }
            let options = self.options(h);
            match self.good(&options) {
                good if good.is_empty() => Err(options
                    .first()
                    .and_then(|o| o.first())
                    .map_or_else(|| self.no_port(h), |p| self.allows(*p).unwrap_err())),
                good => {
                    let ways = &good[self.turn % good.len()];
                    Ok(Ghost::Part(ways[self.tip % ways.len()]))
                }
            }
        });
        if ghost != self.ghost {
            self.stale |= ghost.and_then(Result::ok) != self.ghost.and_then(Result::ok);
            self.ghost = ghost;
        }
    }
    fn allows(&self, p: Part) -> Result<(), &'static str> {
        self.design.fits(p).and_then(|_| self.design.sealed(p))
    }
    /// Only the options that fit, still grouped by port.
    fn good(&self, options: &[Vec<Part>]) -> Vec<Vec<Part>> {
        options
            .iter()
            .map(|o| {
                o.iter()
                    .copied()
                    .filter(|p| self.allows(*p).is_ok())
                    .collect::<Vec<_>>()
            })
            .filter(|o| !o.is_empty())
            .collect()
    }
    fn no_port(&self, h: Hover) -> &'static str {
        if self.design.parts[h.part]
            .ports()
            .any(|p| (p.tile, p.dir) == (h.tile, h.dir))
        {
            "THIS PART HAS NO PORT FOR THAT SIDE"
        } else {
            "NO PORT ON THIS SIDE"
        }
    }
    fn mounting(&self, h: Hover) -> Result<Gear, &'static str> {
        if h.gear.is_some() {
            return Err("HARDPOINT IN USE");
        }
        let place = h.slot.and_then(at_spot);
        if let Some((a, b)) = place.filter(|_| h.gear.is_none()) {
            return self.furnish(h, a, b);
        }
        if self.module().interior {
            return Err("THIS GOES INSIDE A ROOM. V OPENS THE DECK");
        }
        let gear = |slot: u16| Gear {
            module: self.module(),
            tile: h.tile,
            dir: h.dir,
            slot,
            // Sideways a plate would stick out over the edge of the hull.
            turn: if self.module().id == "ARMOR_HALF" { 0 } else { (self.turn % 4) as u8 },
            run: self.run,
            stock: None,
        };
        let first = gear(h.slot.ok_or("NO HARDPOINT ON THIS SIDE")?);
        // Old ships may still have turrets elsewhere, so they only count here.
        let loaded = !first.inside() && first.module.stats(0).get(crate::modules::Stat::Rounds) > 0.;
        if loaded && !self.design.parts[h.part].module.walkable {
            return Err("NEEDS A ROOM BEHIND IT TO LOAD FROM");
        }
        let Err(why) = self.design.fits_gear(first) else {
            return Ok(first);
        };
        // The closest other place on this side that is still free.
        let from = self.design.hardpoint(&first).ok_or(why)?;
        let host = self.design.parts[h.part].hardpoints();
        let mut near: Vec<_> = host.filter(|p| !p.inside() && (p.tile, p.dir) == (h.tile, h.dir)).collect();
        near.sort_by_key(|p| (p.cell - from.cell).length_squared());
        let mut near = near.into_iter().map(|p| gear(p.slot));
        near.find(|g| self.design.fits_gear(*g).is_ok()).ok_or(why)
    }
    /// Equipment on the inside of a room, as close to the mouse as it fits.
    fn furnish(&self, h: Hover, a: i32, b: i32) -> Result<Gear, &'static str> {
        /// Cells that it moves by.
        const STEP: i32 = 2;
        let module = self.module();
        let (lo, hi) = self.design.parts[h.part].interior();
        let mut h = h;
        let mut at = middle(h.tile) + across(h.dir, -WALL, a, b);
        if module.upright && h.dir.y != 0 {
            // It stands against the wall that is closest to that spot on the floor.
            let walls = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];
            let far = |d: &IVec3| {
                let v = if d.min_element() < 0 {
                    hi - at
                } else {
                    at - lo
                };
                (v * d.abs()).element_sum()
            };
            h.dir = walls.into_iter().min_by_key(far).unwrap();
            at = at.with_y(middle(h.tile).y);
        }
        let turn = if module.upright {
            upright(h.dir)
        } else {
            (self.turn % 4) as u8
        };
        let gear = |s: IVec3| Gear {
            module,
            tile: h.tile,
            dir: h.dir,
            slot: match h.dir {
                d if d.y != 0 => spot(s.x, s.z),
                d if d.z != 0 => spot(s.x, s.y),
                _ => spot(s.z, s.y),
            },
            turn,
            run: self.run,
            stock: None,
        };
        let none = gear(IVec3::ZERO);
        let base = self
            .design
            .hardpoint(&none)
            .ok_or("THIS GOES INSIDE A ROOM")?;
        let own = none.bounds(&base);
        let (least, most) = (lo - own.0, hi - own.1);
        let along = IVec3::ONE - h.dir.abs();
        if (least * along).cmpgt(most * along).any() {
            return Err("IT DOES NOT FIT THERE");
        }
        let want = (at - middle(h.tile)) * along;
        let snap = |v: IVec3| {
            (v.div_euclid(IVec3::splat(STEP)) * STEP)
                .max(least)
                .min(most)
                * along
        };
        let best = gear(snap(want));
        let why = match self.design.fits_gear(best) {
            Ok(()) => return Ok(best),
            Err(why) => why,
        };
        // Something is in the way. See whether it fits right beside that.
        for far in [4, 8, 14, 22, 30] {
            for (p, q) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let near = gear(snap(want + across(h.dir, 0, p * far, q * far)));
                if near != best && self.design.fits_gear(near).is_ok() {
                    return Ok(near);
                }
            }
        }
        Err(why)
    }
    /// Every way the current part can mate with a port, grouped by which of its
    /// own ports it uses. Within a group it rolls about the port, upright first.
    fn options(&self, h: Hover) -> Vec<Vec<Part>> {
        let host = self.design.parts[h.part];
        if !host.ports().any(|p| (p.tile, p.dir) == (h.tile, h.dir)) {
            return Vec::new();
        }
        let module = self.module();
        // Bare passages look the same from several sides. Offer each shape once.
        let plain = module.fixtures.is_empty() && module.draw.is_empty() && module.store.is_empty();
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for p in &module.ports {
            let mut ways: Vec<Part> = Vec::new();
            for rot in 0..if module.fixed { 1 } else { TURNS } {
                if rotate(p.dir, rot) != -h.dir {
                    continue;
                }
                let part = Part {
                    module,
                    at: h.tile + h.dir - rotate(p.tile, rot),
                    rot,
                    run: self.run,
                    stock: None,
                };
                let mut shape: Vec<_> = part
                    .ports()
                    .map(|p| (p.tile.to_array(), p.dir.to_array()))
                    .collect();
                shape.sort_unstable();
                let mut tiles: Vec<_> = part.tiles().map(|t| t.to_array()).collect();
                tiles.sort_unstable();
                if !plain || seen.insert((shape, tiles)) {
                    ways.push(part);
                }
            }
            if !ways.is_empty() {
                out.push(ways);
            }
        }
        out
    }
    /// Nearest placed tile under the mouse. Tests tile boxes, not voxels, so
    /// the previewed part never gets in its own way.
    fn find(&self, uv: [f32; 2]) -> Option<Hover> {
        let (mut eye, head) = self.camera();
        let ray = head * Vec3::new(uv[0] * LENS, -uv[1] * LENS, -1.).normalize();
        let ceiling = self.ceiling().unwrap_or(f32::INFINITY);
        if eye.y > ceiling {
            if ray.y >= 0. {
                return None;
            }
            eye += ray * ((ceiling - eye.y) / ray.y);
        }
        let inv = ray.map(|v| 1. / if v.abs() < 1e-7 { 1e-7 } else { v });
        let mut best = None;
        let mut nearest = f32::INFINITY;
        let mut test = |(lo, hi): (Vec3, Vec3), make: &dyn Fn(IVec3, Vec3) -> Hover| {
            if lo.y > ceiling {
                return;
            }
            let (a, b) = ((lo - eye) * inv, (hi - eye) * inv);
            let (near, far) = (a.min(b), a.max(b));
            let t = near.max_element();
            if t < far.min_element() && far.min_element() > 0. && t < nearest {
                let axis = (0..3).find(|&k| near[k] == t).unwrap();
                let mut dir = IVec3::ZERO;
                if t > 0. {
                    dir[axis] = -ray[axis].signum() as i32;
                } else {
                    dir = IVec3::Y;
                }
                nearest = t;
                best = Some(make(dir, eye + ray * t.max(0.)));
            }
        };
        for (i, p) in self.design.parts.iter().enumerate() {
            let need = self.module().mount;
            let fits = |h: &Hardpoint| !h.inside() && need.is_none_or(|n| n <= h.size);
            let points: Vec<_> = p.hardpoints().filter(fits).collect();
            for tile in p.tiles() {
                let lo = (tile * TILE).as_vec3() + 4.;
                test((lo, lo + TILE as f32 - 8.), &|dir, at| Hover {
                    part: i,
                    tile,
                    dir,
                    slot: points
                        .iter()
                        .filter(|h| (h.tile, h.dir) == (tile, dir))
                        .min_by_key(|h| {
                            (at.floor().as_ivec3() - middle(tile) - h.cell).length_squared()
                        })
                        .map(|h| h.slot),
                    gear: None,
                });
            }
        }
        for (i, g) in self.design.gear.iter().enumerate() {
            if g.inside() {
                continue;
            }
            let Some(h) = self.design.hardpoint(g) else {
                continue;
            };
            let host = self.design.parts.iter();
            let part = host.clone().position(|p| p.tiles().any(|t| t == g.tile));
            let (lo, hi) = g.bounds(&h);
            test((lo.as_vec3(), (hi + 1).as_vec3()), &|_, _| Hover {
                part: part.unwrap_or(0),
                tile: g.tile,
                dir: g.dir,
                slot: Some(g.slot),
                gear: Some(i),
            });
        }
        let within = best.and_then(|h: Hover| self.look_in(h, eye, ray, ceiling));
        within.or(best)
    }
    /// What the mouse is on inside a hangar or room, seen through its open front or with
    /// the deck above cut away.
    fn look_in(&self, over: Hover, eye: Vec3, ray: Vec3, ceiling: f32) -> Option<Hover> {
        let p = self.design.parts[over.part];
        let bay = p.module.shape == crate::modules::Shape::Hangar;
        let roomy = p.module.roomy();
        if over.gear.is_some() || !roomy && !p.hardpoints().any(|h| h.inside()) {
            return None;
        }
        let into = |t: IVec3| {
            let lo = (t * TILE).as_vec3();
            eye.cmpge(lo).all() && eye.cmple(lo + TILE as f32).all()
        };
        if !p.clear().any(|t| t == over.tile + over.dir) && !p.tiles().any(into) {
            return None;
        }
        let inv = ray.map(|v| 1. / if v.abs() < 1e-7 { 1e-7 } else { v });
        let meets = |(lo, hi): Bounds| {
            let (a, b) = (lo.as_vec3(), (hi + 1).as_vec3());
            let (s, t) = ((a - eye) * inv, (b - eye) * inv);
            let (near, far) = (s.min(t).max_element(), s.max(t).min_element());
            (a.y < ceiling && near < far && far > 0.).then_some(near.max(0.))
        };
        let taken = |h: &Hardpoint| {
            let all = self.design.gear.iter();
            all.clone()
                .any(|g| (g.tile, g.dir, g.slot) == (h.tile, h.dir, h.slot))
        };
        let fitted = self.design.gear.iter().enumerate().filter_map(|(i, g)| {
            let h = self.design.hardpoint(g).filter(|h| h.inside())?;
            // There may be space in front of a console, beside its chair.
            let solid = g.solids(&h).into_iter().filter_map(meets);
            Some((h, Some(i), solid.min_by(f32::total_cmp)?))
        });
        // Free places only matter with something to put there.
        let free = p
            .hardpoints()
            .filter(|h| h.inside() && !self.inspect && !roomy)
            .filter(|h| self.module().indoors() && !taken(h))
            .filter(|_| bay || self.module().system.flat())
            .filter(|h| ray.dot(h.dir.as_vec3()) < 0.)
            .filter_map(|h| Some((h, None, meets(plate(&h))?)));
        // In a room it can go anywhere, so find the wall behind.
        let anywhere = Some(p).filter(|_| roomy && !self.inspect && self.module().fits_rooms());
        let anywhere = anywhere.and_then(|p| {
            let (lo, hi) = p.interior();
            let (a, b) = (lo.as_vec3(), (hi + 1).as_vec3());
            let (s, t) = ((a - eye) * inv, (b - eye) * inv);
            let (near, far) = (s.min(t).max_element(), s.max(t));
            let end = far.min_element();
            if near >= end || end <= 0. {
                return None;
            }
            let axis = (0..3).find(|&k| far[k] == end)?;
            let mut dir = IVec3::ZERO;
            dir[axis] = -ray[axis].signum() as i32;
            let at = (eye + ray * end).floor().as_ivec3().clamp(lo, hi);
            let tile = at.div_euclid(IVec3::splat(TILE));
            let s = at - middle(tile);
            let slot = match axis {
                0 => spot(s.z, s.y),
                1 => spot(s.x, s.z),
                _ => spot(s.x, s.y),
            };
            let h = Hardpoint {
                tile,
                dir,
                slot,
                size: Size::Large,
                cell: across(dir, -WALL, 0, 0),
            };
            // Whatever stands there is in front of it.
            Some((h, None, end))
        });
        fitted
            .chain(free)
            .chain(anywhere)
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(h, gear, _)| Hover {
                part: over.part,
                tile: h.tile,
                dir: h.dir,
                slot: Some(h.slot),
                gear,
            })
    }
    fn change(&mut self, next: Design) {
        self.undo.push(std::mem::replace(&mut self.design, next));
        self.settle();
    }
    /// Indices moved, so anything derived from them has to be found again.
    fn settle(&mut self) {
        self.step_away();
        self.hover = None;
        self.ghost = None;
        self.stale = true;
        let decks = self.design.core();
        self.cut = self.cut.min(decks.1.y - decks.0.y + 1);
        self.aim(self.mouse);
    }
    pub fn place(&mut self) {
        if self.inspect {
            return self.look_closer();
        }
        match self.ghost {
            Some(Ok(_)) => {
                self.message = format!("{} ADDED", self.module().name);
                self.change(self.draft());
            }
            Some(Err(why)) => self.message = why.into(),
            None => {}
        }
    }
    pub fn remove(&mut self) {
        let Some(h) = self.hover else { return };
        let mut d = self.design.clone();
        let name = if let Some(i) = h.gear {
            d.gear.remove(i).module.name
        } else {
            let module = d.parts[h.part].module;
            if module.system == System::Helm {
                self.message = "EVERY SHIP KEEPS ITS COMMAND DECK".into();
                return;
            }
            d.remove(h.part);
            module.name
        };
        self.message = format!("{name} REMOVED");
        self.change(d);
    }
    /// The shelf that is looked at from up close, and what is on it.
    pub fn shelf(&self) -> Option<(Module, Stock)> {
        let c = self.close.filter(|_| self.inspect)?;
        let (m, stock) = match c.gear {
            Some(g) => self.design.gear.get(g).map(|g| (g.module, g.stock))?,
            None => self.design.parts.get(c.part).map(|p| (p.module, p.stock))?,
        };
        (!shelves(m).is_empty()).then(|| (m, held(m, stock)))
    }
    pub fn leave_shelf(&mut self) {
        self.step_away();
        self.scroll = 0;
    }
    /// Put one more of something on that shelf, or take one off.
    pub fn stock(&mut self, kind: usize, more: bool) {
        let Some((c, (m, now))) = self.close.zip(self.shelf()) else { return };
        let name = catalog().items[kind].name.as_str();
        let Some(next) = restocked(m, Some(now), kind, more) else {
            self.message = if more { format!("NO ROOM ON IT FOR {name}") } else { format!("NO {name} ON IT") };
            return;
        };
        let mut d = self.design.clone();
        let stock = Some(next).filter(|n| *n != held(m, None));
        match c.gear {
            Some(g) => d.gear[g].stock = stock,
            None => d.parts[c.part].stock = stock,
        }
        self.message = format!("{name}   /   {}", if more { "ONE MORE" } else { "ONE LESS" });
        // Nothing moved, so the close look goes on.
        self.undo.push(std::mem::replace(&mut self.design, d));
        self.stale = true;
    }
    pub fn select(&mut self, i: usize) {
        let c = catalog();
        self.pick = i % c.specs.len();
        self.inspect = false;
        self.step_away();
        self.turn = 0;
        self.tip = 0;
        self.message.clear();
        // What goes inside needs the deck open to see where.
        self.unveil();
        let group = c.specs[self.pick].group;
        self.open = c.groups.iter().position(|g| *g == group).unwrap_or(0);
        self.reveal();
        self.refresh();
    }
    /// Open the top deck for what goes inside, and close it again after that.
    fn unveil(&mut self) {
        if !self.inspect && self.module().interior {
            if self.cut == 0 {
                self.cut = 1;
                self.peek = true;
                self.message = "CUTAWAY ON   V GOES DOWN A DECK".into();
            }
        } else if self.peek && (self.inspect || !self.module().fits_rooms()) {
            self.cut = 0;
            self.peek = false;
        }
    }
    /// Everything but launching and leaving, which belong to the window loop.
    pub fn act(&mut self, act: Act) {
        match act {
            Act::Inspect => {
                self.step_away();
                self.inspect = !self.inspect;
                self.message.clear();
                self.unveil();
                self.aim(self.mouse);
            }
            Act::Turn | Act::Tip => {
                // With a single port to dock by, both keys roll the part.
                let ports = self.hover.map_or(0, |h| self.good(&self.options(h)).len());
                if act == Act::Turn && (self.module().mount.is_some() || ports > 1) {
                    self.turn += 1;
                } else {
                    self.tip += 1;
                }
                if self.module().mount.is_some() && act == Act::Tip {
                    self.turn += 1;
                }
                self.refresh();
            }
            Act::Run => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |t| t.as_nanos());
                self.reroll((now / 1000 % 9999) as u32 + 1);
                self.message = format!("RUN {}   EVERY MODULE HAS NEW STATS", self.run);
            }
            Act::Factory => {
                self.reroll(0);
                self.message = "FACTORY STATS".into();
            }
            Act::Undo => {
                if let Some(d) = self.undo.pop() {
                    self.run = d.parts.last().map_or(0, |p| p.run);
                    self.design = d;
                    self.message = "UNDONE".into();
                    self.settle();
                }
            }
            Act::Cut => {
                let (lo, hi) = self.design.core();
                self.cut = (self.cut + 1) % (hi.y - lo.y + 2);
                self.peek = false;
                self.message = if self.cut > 0 {
                    format!("CUTAWAY   DECK {}", hi.y - lo.y + 2 - self.cut)
                } else {
                    "CUTAWAY OFF".into()
                };
                self.aim(self.mouse);
            }
            Act::Preset => {
                let (name, _, text) = STARTERS[self.preset % STARTERS.len()];
                self.preset += 1;
                self.change(Design::from_text(text).expect("presets are tested"));
                self.run = 0;
                self.step_back();
                self.message = format!("EXAMPLE   {name}");
            }
            Act::Clear => {
                self.change(Design { style: self.design.style, works: self.design.works, ..Design::default() });
                self.step_back();
                self.message = "BACK TO A BARE COMMAND DECK. Z TO UNDO".into();
            }
            Act::Style | Act::Works if !self.workshop => {}
            Act::Style => {
                let all = crate::style::all();
                let mut d = self.design.clone();
                d.style = (d.style + 1) % all.len() as u8;
                self.message = format!("STYLE   {}", all[d.style as usize].name);
                self.change(d);
            }
            Act::Works => {
                let kinds = crate::works::KINDS;
                let mut d = self.design.clone();
                d.works = (d.works + 1) % (kinds.len() as u8 + 1);
                self.message = match d.works {
                    0 => "NOTHING BUILT AROUND IT".into(),
                    n => format!("BUILT AROUND IT   {}. ZOOM OUT TO SEE IT", kinds[n as usize - 1].0.to_uppercase()),
                };
                self.change(d);
            }
            Act::Ship(n) => {
                let n = n % STARTERS.len();
                self.first = Some(n);
                self.design = starter(n);
                self.stale = true;
            }
            Act::Leave => self.leaving = true,
            Act::Stay => self.leaving = false,
            Act::Launch | Act::Gone | Act::Host | Act::Join | Act::Range | Act::Quit => {}
        }
    }
}
/// The cells of all tiles of a part.
fn around(p: &Part) -> Bounds {
    let ends = (IVec3::MAX, IVec3::MIN);
    let (lo, hi) = p.tiles().fold(ends, |(a, b), t| (a.min(t), b.max(t)));
    (lo * TILE, hi * TILE + TILE - 1)
}
fn center(p: &Part) -> Vec3 {
    let (lo, hi) = around(p);
    (lo + hi + 1).as_vec3() * 0.5
}
/// The space over the brackets of a hardpoint inside.
fn plate(h: &Hardpoint) -> Bounds {
    let n = match h.size {
        Size::Large => crate::modules::INDOORS,
        _ => 13,
    };
    let c = middle(h.tile) + h.cell;
    let (a, b) = (c - across(h.dir, 0, n, n), c + across(h.dir, 2, n, n));
    (a.min(b), a.max(b))
}
/// Where the last design used to be kept. Other things still go next to it.
pub fn store() -> Option<std::path::PathBuf> {
    let home = std::path::PathBuf::from(std::env::var_os("HOME")?);
    Some(if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Nominal/ship.txt")
    } else {
        home.join(".nominal-ship.txt")
    })
}
