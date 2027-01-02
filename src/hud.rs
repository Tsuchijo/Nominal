use nominal::{
    hits::Outcome,
    editor::Editor,
    meter::{Draw, BURNERS, KINDS, SPAN},
    items::Offer,
    modules::{Stat, System, STATS},
    sensors::wrap,
    ship::{Device, Role, FOOT, NAME},
    sim::{GridKey, Mode, Sim},
    switches::{COLUMNS, TOP},
    systems::{Fault, COOL, HOT},
};
/// The letters, which come after all text: 128 of 32 x 32 bytes, with the distance to
/// the outline. packaging/font.py makes them.
pub const FONT: &[u8; 128 * 1024] = include_bytes!("font.bin");
/// 256 words left free, visor text, six screens and labels.
pub const WORDS: usize = LABELS + LABEL * nominal::camera::SCREENS;
/// The same with all pages of the sensor station, for the walls of a viewing room, and
/// everything after those.
pub const MOST: usize = REFINE + 768;
/// The panel of the repair bots, a page after all others.
pub const BOTS: usize = WORDS + 4 * 768;
/// And that of the depot.
pub const DEPOT: usize = BOTS + 768;
/// The small screens of the crafter, the compactor and the refinery use a corner of theirs.
pub const CRAFT: usize = DEPOT + 768;
pub const PRESS: usize = CRAFT + 768;
pub const REFINE: usize = PRESS + 768;
/// A line of text along the top of each screen at the helm.
const LABELS: usize = 256 + 100 * 56 + 6 * 32 * 24;
const LABEL: usize = 40;
// The shaders have the same numbers, and FONT in letters.wgsl comes after the last page.
const _: () = assert!(WORDS == 10744 && BOTS == 13816 && DEPOT == 14584 && MOST == 17656);
pub enum Kind {
    /// On a room of the plans.
    Room,
    /// Over something out there.
    Pointer,
    /// On a hoop of the flight path.
    Hoop,
    /// On the large screen, which side of the place it is on from -1 to 1, and how large.
    Glass(i8, f32),
    /// The same, with a bar in front that is filled up this far.
    Gauge(f32, f32, Option<(f32, bool)>),
}
/// A name on something in view. It moves along smoothly, so it is not on the grid, but
/// its middle is still given in letters.
pub struct Tag {
    pub at: glam::Vec2,
    pub style: u32,
    pub text: String,
    pub kind: Kind,
}
/// Work that takes time: what it is, how much is done from 0 to 1, and the seconds left.
pub struct Bar {
    pub name: String,
    pub done: f32,
    pub left: Option<f32>,
}
pub struct Hud {
    grid: Vec<u32>,
    /// What is going on, from the lowest up.
    pub bars: Vec<Bar>,
    pub tags: Vec<Tag>,
    /// Lists at the left and at the right, with small letters: style, name and value.
    pub lists: [Vec<(u32, String, String)>; 2],
    /// What to do next, and below the money at the upper right: name, value, and whether it
    /// stands out. The second is how much of the toll is there, from 0 to 1.
    pub task: String,
    /// How far along that is and what may go wrong, each with its style.
    pub notes: Vec<(u32, String)>,
    pub purse: (Vec<(&'static str, String, bool)>, f32),
    pub menu: Option<Menu>,
    pub pause: Option<Pause>,
    pub graph: Option<Graph>,
    /// What hangs on the contracts board of the station.
    pub deals: Vec<Deal>,
    /// Where the crosshair goes, as shares of the picture, if that is not the middle.
    pub aim: Option<[f32; 2]>,
    /// What became of their shots: where, as shares of the picture, what, and how far along
    /// its time is, from 0 to 1.
    pub hits: Vec<([f32; 2], Outcome, f32)>,
    /// The line that is still being said, and how many of its letters are there. It is as wide
    /// as all of it from the beginning, so that it stays in its place.
    pub said: Option<(usize, usize)>,
    /// Somebody is on the radio: the line that their picture ends above, and how far it is
    /// to the left of the middle.
    pub caller: Option<(usize, f32)>,
}
/// One entry of the contracts board. What it is, who it is for and what it pays have a
/// column each.
#[derive(Clone, PartialEq)]
pub struct Deal {
    pub title: String,
    pub what: String,
    /// Empty for nobody in particular.
    pub faction: String,
    pub pays: f32,
    /// The crew has taken it.
    pub mine: bool,
    /// There will be a fight.
    pub hunt: bool,
}
impl Deal {
    fn new(s: &Sim, post: &nominal::station::Post) -> Self {
        use nominal::station::Post;
        match post {
            Post::Job(c) => {
                let what = if c.bounty > 0. {
                    match c.loot > 0. {
                        true => format!("HER GOLD IS WORTH {:.0} CR", c.loot),
                        false => format!("HER PARTS ARE WORTH {:.0} CR", c.value),
                    }
                } else {
                    terms(c)[0].trim().into()
                };
                Self {
                    title: c.title(),
                    what,
                    faction: String::new(),
                    pays: if c.bounty > 0. { c.bounty } else { c.value },
                    mine: s.run().is_some_and(|r| r.find(c).is_some()),
                    hunt: c.bounty > 0.,
                }
            }
            Post::Task(n) => {
                let q = &nominal::quest::quests()[*n];
                Self {
                    title: q.title.clone(),
                    what: q.start.brief.clone(),
                    faction: q.start.faction.clone(),
                    pays: q.pays(),
                    mine: s.task_of(*n).is_some(),
                    hunt: false,
                }
            }
        }
    }
}
impl Hud {
    fn new() -> Self {
        Self {
            grid: vec![0; WORDS],
            bars: Vec::new(),
            tags: Vec::new(),
            lists: Default::default(),
            task: String::new(),
            notes: Vec::new(),
            purse: Default::default(),
            menu: None,
            pause: None,
            graph: None,
            deals: Vec::new(),
            aim: None,
            hits: Vec::new(),
            said: None,
            caller: None,
        }
    }
    /// All text on the grids, and pictures.
    pub fn words(&self) -> &[u32] {
        &self.grid
    }
    fn line(&mut self, x: usize, y: usize, color: u32, text: &str) {
        if y >= 56 || x >= 100 {
            return;
        }
        for (k, c) in text.bytes().take(100 - x).enumerate() {
            self.grid[256 + y * 100 + x + k] = c as u32 + color * 256;
        }
    }
    /// Who talks right now, at the lower right.
    pub fn voices(&mut self, all: &[(u32, String)]) {
        if self.pause.is_some() {
            return;
        }
        for (k, (style, text)) in all.iter().enumerate() {
            let text = format!(" {text} ");
            self.line(98 - text.len(), 50 - 2 * k, *style, &text);
        }
    }
    fn bar(&mut self, name: impl Into<String>, done: f32, left: Option<f32>) {
        self.bars.push(Bar { name: name.into(), done: done.clamp(0., 1.), left });
    }
    /// A key that does something once it was down for long enough.
    pub fn hold(&mut self, s: &Sim, does: &nominal::coop::Action, done: f32) {
        use nominal::coop::Action;
        let name = match does {
            Action::Drop => s.in_hand().map(|n| format!("DROP {n}")),
            Action::Trade(n) => s.trade_at(*n as usize).map(|i| format!("TAKE {}", s.items[i].spec().name)),
            _ => None,
        };
        if let Some(name) = name {
            self.bar(name, done, None);
        }
    }
    fn point(&mut self, at: glam::Vec2, style: u32, text: String) {
        let kind = Kind::Pointer;
        self.tags.push(Tag {
            at,
            style,
            text,
            kind,
        });
    }
    /// Text on the large screen of a desk, `at` being 1 from its middle at the lower edge.
    fn glass(&mut self, s: &Sim, at: [f32; 2], style: u32, text: String, kind: impl Fn(f32) -> Kind) {
        let Some((spot, scale)) = crate::radar::frame(s) else { return };
        if let Some(p) = spot(at.into()) {
            self.tags.push(Tag { at: place(p), style, text, kind: kind(scale) });
        }
    }
    /// The row for a hatch: higher up if there is something about what is in hand already.
    fn spot(&self) -> usize {
        let used = (48..=49).any(|y| (20..80).any(|x| self.grid[256 + y * 100 + x] != 0));
        if used { 44 } else { 49 }
    }
    fn center(&mut self, y: usize, c: u32, t: &str) {
        self.line(100usize.saturating_sub(t.len()) / 2, y, c, t)
    }
    fn label(&mut self, screen: usize, style: u32, text: &str) {
        for (k, c) in text.bytes().take(LABEL).enumerate() {
            self.grid[LABELS + screen * LABEL + k] = c as u32 + style * 256;
        }
    }
    /// Part of a line, from a column on.
    pub fn cells(&mut self, id: usize, row: usize, col: usize, style: u32, text: &str) {
        for (k, c) in text.bytes().take(32 - col).enumerate() {
            self.grid[5856 + id * 768 + 32 * row + col + k] = c as u32 + style * 256;
        }
    }
    pub fn screen(&mut self, id: usize, row: usize, style: u32, text: &str) {
        for (k, c) in text
            .bytes()
            .chain(std::iter::repeat(b' '))
            .take(32)
            .enumerate()
        {
            self.grid[5856 + id * 768 + 32 * row + k] = c as u32 + style * 256;
        }
    }
}
/// The sensor station in letters alone, for the classic look.
fn pages(h: &mut Hud, s: &Sim, page: nominal::sensors::Page, at: usize) {
    use nominal::sensors::{Page, PAGES};
    if crate::styles::styled() || !s.nav_lit() {
        return;
    }
    let mut all: Vec<(u32, String)> = vec![(3, PAGES[page as usize].1.into())];
    match page {
        Page::System | Page::Sector => {
            if let Some(r) = s.run() {
                all.push((1, r.systems[r.here].name.into()));
                let next = r.dest.filter(|_| page == Page::System).map(|k| r.title(k));
                all.extend(next.map(|n| (4, format!("NEXT  {n}"))));
            }
        }
        Page::Tactical => {
            let near = s.contacts().into_iter().filter(|_| s.sensing()).take(9);
            all.extend(near.map(|b| (if Some(b.target) == s.lock { 3 } else { 1 }, format!("{:18.18}{:7.0} M", b.name, b.range))));
        }
        Page::Life => all.extend(s.valves().iter().take(9).map(|v| (1, format!("{:18.18}{:9.2}", s.room_name(v.pod), v.air)))),
    }
    for (k, (style, text)) in all.iter().enumerate() {
        for (n, c) in text.bytes().chain(std::iter::repeat(b' ')).take(30).enumerate() {
            h.grid[at + 32 * (2 * k + 1) + 1 + n] = c as u32 + style * 256;
        }
    }
}
/// What is on the screen while the game is paused.
pub struct Pause {
    pub title: &'static str,
    /// Keys, what they do, and more about that. The first one goes on with the game.
    pub acts: Vec<(&'static str, &'static str, &'static str)>,
    /// What to do now, and how a run goes.
    pub task: Option<&'static str>,
    pub steps: &'static [&'static str],
    /// About the crew, and what has just happened.
    pub notes: Vec<(u32, String)>,
}
/// What the reactor screen draws of the last minute: the draw of every kind of
/// equipment in each second, and the most that the ship makes.
pub struct Graph {
    pub past: Vec<Draw>,
    pub most: f32,
}
/// Styles on consoles that paint.rs draws in its own way. From KIND on there is one for
/// each kind of equipment.
pub const MIDDLE: u32 = 9;
pub const BAR: u32 = 11;
pub const DIM: u32 = 13;
pub const KIND: u32 = 16;
type Keys = (&'static str, &'static [(&'static str, &'static str)]);
/// The most important keys. The README has all of them.
pub const KEYS: [Keys; 3] = [
    ("ON FOOT", &[
        ("WASD", "MOVE"),
        ("SPACE / C", "UP / DOWN"),
        ("Q / E", "ROLL"),
        ("SHIFT", "FASTER"),
        ("X", "HOLD ON"),
        ("1", "EMPTY HANDS"),
        ("2 / 3", "TOOLS ON BELT"),
        ("4", "USE YOUR BACK"),
        ("5 / 6", "POCKETS"),
        ("R", "SWAP, OR STOW"),
        ("HOLD R", "DROP"),
        ("HOLD 1 TO 6", "SWAP THAT ONE"),
        ("T", "LOCK A SLOT"),
        ("H", "GRAPPLE"),
    ]),
    ("AT THE HELM", &[
        ("MOUSE", "STEER"),
        ("WASD", "THRUST"),
        ("Q / E", "ROLL"),
        ("X", "MATCH SPEED"),
        ("Z", "DRIFT DAMPING"),
        ("T", "LOCK ON"),
        ("H", "FACE THE LOCK"),
        ("J", "LOCK ONTO THE EXIT"),
        ("N", "FLIGHT PATH"),
        ("R", "FREE SPIN"),
        ("1 TO 6", "CAMERAS"),
        ("ALT", "LOOK AROUND"),
    ]),
    ("ANYWHERE", &[
        ("CLICK", "TOUCH OR USE"),
        ("R CLICK", "TOOL AWAY"),
        ("F", "USE, OR LEAVE"),
        ("G", "HATCH"),
        ("L", "SUIT LAMP"),
        ("V", "RELOAD, LEAKS"),
        ("WHEEL", "ZOOM"),
        ("TAB", "HIDE VISOR"),
        ("O", "THIRD PERSON"),
        ("U", "FREE CAMERA"),
        ("P", "PICTURE"),
        ("HOLD Y", "TALK TO CREW"),
        ("M", "MICROPHONE"),
    ]),
];
fn pause(h: &mut Hud, s: &Sim, notes: &[(u32, String)]) {
    let crew = s.mate.is_some();
    let mut acts = vec![("ESC", "BACK TO THE GAME", "OR CLICK ANYWHERE")];
    if s.berthed().is_ok() {
        acts.push(("B", "SHIPYARD", "CHANGE OR SWAP THE SHIP"));
    }
    acts.push(match crew {
        true => ("F2 TWICE", "END THE SHIFT", "FOR BOTH OF YOU"),
        false => ("F2 TWICE", "LEAVE THE RUN", "IT IS NOT SAVED"),
    });
    acts.push(("F10", "QUIT", "TO THE DESKTOP"));
    let mut notes = notes.to_vec();
    if s.remaining > 0. && !s.message.is_empty() {
        notes.push((2, s.message.clone()));
    }
    let p = Pause {
        title: if crew { "THE GAME GOES ON" } else { "PAUSED" },
        acts,
        task: s.task(),
        steps: if s.job.is_none() {
            &[]
        } else {
            &[
                "BOARD YOUR SHIP, PICK THE NEXT PLACE ON THE MAP, AND FLY TO THE EXIT MARK OR INTO THE WORMHOLE WITH EVERYONE SEATED",
                "CUT THE WRECK OR ROCK UP, BRING THE CHUNKS IN, AND BREAK THEM DOWN IN THE HANGAR",
                "FLY TO THE MARK THAT LEADS BACK, AND CARRY YOUR SCRAP OVER TO THE BUYER",
                "A BOUNTY PAYS ONCE THE CREW IS BEATEN: SHOOT THEM OUT, OR BOARD THEM",
            ]
        },
        notes,
    };
    if !crate::styles::styled() {
        // The classic look has it on the grid.
        h.line(2, 5, 3, " NOMINAL ");
        h.line(12, 5, 1, &format!(" {} ", p.title));
        for (n, (key, what, more)) in p.acts.iter().enumerate() {
            h.line(2, 9 + 3 * n, if n == 0 { 3 } else { 1 }, &format!(" {key:9}{what:17}"));
            h.line(2, 10 + 3 * n, 4, &format!(" {:9}{more:17.17}", ""));
        }
        for (n, (head, keys)) in KEYS.iter().enumerate() {
            let x = 31 + 23 * n;
            h.line(x, 9, 3, &format!(" {head:21}"));
            for (k, (key, what)) in keys.iter().enumerate() {
                h.line(x, 11 + 2 * k, 1, &format!(" {key}{what:>0$} ", 20 - key.len()));
            }
        }
        let lines = p.task.iter().map(|t| (3, *t)).chain(p.steps.iter().map(|t| (4, *t)));
        for (k, (style, t)) in lines.enumerate() {
            h.line(2, 38 + 2 * k, style, &format!(" {t:94.94} "));
        }
        for (k, (style, t)) in p.notes.iter().enumerate() {
            h.line(2, 23 + 2 * k, *style, &format!(" {t} "));
        }
    }
    h.pause = Some(p);
}
/// What is on the main menu besides its fixed lines.
pub struct Menu {
    /// The line that Enter picks, the ship, and the one that the mouse is on.
    pub marked: usize,
    pub ship: usize,
    pub over: Option<usize>,
    /// What sets the ship apart, and its numbers.
    pub gear: Vec<(String, String)>,
    pub facts: Vec<(String, String)>,
    /// About the crew, and what has just happened.
    pub notes: Vec<(u32, String)>,
    pub message: String,
}
/// The main menu, around a view of the ship to begin with. The look of paint.rs sets it
/// in type, and the classic one shows it on the grid.
fn start(h: &mut Hud, s: &Sim, e: &Editor, chosen: usize, notes: &[(u32, String)]) {
    use nominal::{
        editor::{line_place, ship_place, Act, START},
        parts::STARTERS,
    };
    // What sets her apart, and how much of it.
    let known = ["ROBOT_ARM", "HANGAR", "COMPACTOR", "DRONE_BAY", "POINT_DEFENSE"];
    let mut all: Vec<(&str, u32)> = Vec::new();
    for m in e.design.modules() {
        if !m.system.weapon() && !known.contains(&m.id) {
            continue;
        }
        match all.iter_mut().find(|a| a.0 == m.name) {
            Some(a) => a.1 += 1,
            None => all.push((m.name, 1)),
        }
    }
    let thirst = s.mass * nominal::tune::RUN_JUMP.get();
    let fuel = s.ship.tankage();
    let facts = [
        ("MASS", format!("{:.0} T", s.mass)),
        ("FUEL", format!("{fuel:.0} T")),
        ("JUMP RANGE", format!("{:.0} AU", fuel / thirst.max(0.01))),
        ("PLACES FOR ITEMS", s.slots.len().to_string()),
    ];
    let menu = Menu {
        // With a crew, Enter only ever begins.
        marked: if notes.is_empty() { e.marked } else { 0 },
        ship: chosen,
        over: match e.over {
            Some(Act::Ship(n)) => Some(n),
            _ => None,
        },
        gear: all.into_iter().map(|(name, n)| (name.to_owned(), n.to_string())).collect(),
        facts: facts.map(|(name, v)| (name.to_owned(), v)).into(),
        notes: notes.to_vec(),
        message: e.message.clone(),
    };
    h.line(4, 2, 3, " NOMINAL ");
    for (n, l) in START.iter().enumerate() {
        let (p, on) = (line_place(n), n == menu.marked);
        let w = p.w - 2;
        h.line(p.x, p.y, if on { 3 } else { 4 }, &format!(" {:6}{:2$.2$} ", l.key, l.label, w - 6));
        h.line(p.x, p.y + 1, if on { 1 } else { 4 }, &format!(" {:6}{:2$.2$} ", "", l.note, w - 6));
    }
    for (n, (name, note, _)) in STARTERS.iter().enumerate() {
        let (p, on) = (ship_place(n), n == chosen);
        let w = p.w - 2;
        h.line(p.x, p.y, if on { 3 } else { 4 }, &format!(" {} {name:1$.1$} ", n + 1, w - 2));
        for (k, l) in wrap(note, w).iter().take(2).enumerate() {
            h.line(p.x, p.y + 1 + k, if on { 1 } else { 4 }, &format!(" {l:w$.w$} "));
        }
    }
    for (row, (name, v)) in menu.gear.iter().chain(&menu.facts).enumerate() {
        h.line(71, 14 + row, 4, &format!(" {name:17.17}{v:>6} "));
    }
    if !menu.message.is_empty() {
        h.center(50, 4, &format!(" {} ", menu.message));
    }
    h.center(53, 4, " UP / DOWN  MENU    LEFT / RIGHT  SHIP    DRAG  LOOK AROUND    WHEEL  ZOOM ");
    h.menu = Some(menu);
}
/// Parts list, statistics and buttons around the ship view.
fn yard(h: &mut Hud, s: &Sim, e: &Editor) {
    use nominal::{
        editor::{self, Ghost, Line, PALETTE_ROWS, PALETTE_WIDTH, PALETTE_X, PALETTE_Y},
        modules::catalog,
    };
    // Names on the rooms, as many as there is space for.
    let mut used: Vec<(usize, usize, usize)> = Vec::new();
    let tags = if e.leaving { Vec::new() } else { e.tags() };
    for ([x, y], name, marked) in tags {
        let text = format!(" {name} ");
        let at = glam::Vec2::new((x * 9. / 16. + 1.) * 50., (y + 1.) * 28.);
        let (x, y) = ((at.x - text.len() as f32 * 0.5).round(), at.y.floor());
        if x < 34. || x + text.len() as f32 > 72. || !(4. ..49.).contains(&y) {
            continue;
        }
        let (x, y, end) = (x as usize, y as usize, x as usize + text.len());
        if used.iter().any(|u| u.2 == y && x < u.1 && u.0 < end) {
            continue;
        }
        used.push((x, end, y));
        h.tags.push(Tag {
            at,
            style: if marked { 3 } else { 4 },
            text,
            kind: Kind::Room,
        });
    }
    h.line(2, 2, 3, " NOMINAL   /   SHIPYARD ");
    let w = PALETTE_WIDTH;
    let find = match (e.typing, e.search.is_empty()) {
        (true, _) => format!(" / {}_", e.search),
        (_, false) => format!(" / {}", e.search),
        _ if e.shelf().is_some() => " STOCK THIS SHELF         CR".into(),
        _ => " /  SEARCH PARTS          CR".into(),
    };
    let style = if e.typing { 3 } else { 4 };
    h.line(PALETTE_X, editor::SEARCH_Y, style, &format!("{find:w$}"));
    let lines = e.lines();
    for (row, line) in lines.iter().skip(e.scroll).take(PALETTE_ROWS).enumerate() {
        let (style, text) = match *line {
            Line::Group(g) => {
                let name = catalog().groups[g];
                let all = &catalog().specs;
                let n = (0..all.len()).filter(|&i| all[i].group == name && e.offers(i)).count();
                let open = e.search.is_empty() && g == e.open;
                let mark = if open { '-' } else { '+' };
                (1, format!(" {mark} {name:22}{n:>4} "))
            }
            Line::Module(i) => {
                let m = nominal::modules::all().nth(i).unwrap();
                let n = match e.design.count(m) {
                    0 => String::new(),
                    n => format!("X{n}"),
                };
                let held = i == e.pick && !e.inspect;
                let mark = if held { '>' } else { ' ' };
                (
                    if held { 3 } else { 4 },
                    format!("  {mark} {:16.16}{n:>3}{:>7} ", m.name, match e.barred(m) {
                        Some(_) => "LOCKED".into(),
                        None if e.free(m) => "FREE".into(),
                        None => format!("{:.0}", m.cost),
                    }),
                )
            }
            Line::Back => (1, " <  BACK TO THE PARTS".into()),
            Line::Item(k) => {
                let n = e.shelf().map_or(0, |s| s.1.iter().filter(|i| **i as usize == k + 1).count());
                let count = if n > 0 { format!("X{n}") } else { String::new() };
                let cost = nominal::depot::cost(k).unwrap_or(0.);
                let name = &catalog().items[k].name;
                (if n > 0 { 3 } else { 4 }, format!("    {name:16.16}{count:>3}{cost:>7.0} "))
            }
        };
        h.line(PALETTE_X, PALETTE_Y + row, style, &format!("{text:w$.w$}"));
    }
    if lines.len() > e.scroll + PALETTE_ROWS {
        h.line(
            PALETTE_X,
            PALETTE_Y + PALETTE_ROWS,
            1,
            &format!("{:w$}", " MORE BELOW"),
        );
    }
    let mut row = 5;
    let mut side = |h: &mut Hud, style, text: String| {
        h.line(73, row, style, &format!("{text:25.25}"));
        row += 1;
    };
    let ship = &s.ship;
    let short = ship.load > ship.capacity || !ship.supply;
    let capacity = if ship.supply { ship.capacity } else { 0. };
    let a = &s.rig.authority;
    let bad = |b| if b { 2 } else { 4 };
    let burn: f32 = ship
        .pods
        .iter()
        .filter(|p| p.system == System::Engine)
        .map(|p| p.stats.get(Stat::Burn))
        .sum();
    let seconds = ship.fuel() * 1000. / burn.max(0.01);
    let (made, shed) = ship.heat_budget();
    side(h, 1, " THIS SHIP".into());
    let count = e.draft().modules().count();
    side(h, 4, format!(" {count:3} PARTS   {:6.0} T", s.mass));
    side(h, 3, format!(" PRICE NEW  {:9.0} CR", e.draft().worth()));
    side(
        h,
        bad(short),
        format!(" POWER    {:4.1} / {:4.1} MW", ship.load.abs(), capacity),
    );
    let stored: f32 = ship.pods.iter().map(|p| p.spec.capacity).sum();
    side(h, 4, format!(" STORED      {stored:6.0} MJ"));
    side(
        h,
        bad(made > shed),
        format!(" HEAT     {made:4.1} / {shed:4.1} MW"),
    );
    side(
        h,
        bad(ship.fuel() < 0.1),
        format!(" FUEL        {:6.1} T", ship.fuel()),
    );
    // Engines may point many ways, so rate the fuel by total thrust.
    let total: f32 = ship
        .pods
        .iter()
        .filter(|p| p.system == System::Engine)
        .map(|p| p.stats.get(Stat::Thrust))
        .sum();
    let v = total / s.mass.max(1.) * if burn > 0. { seconds } else { 0. };
    side(h, 4, format!(" DELTA V     {v:6.0} M/S"));
    side(h, 1, " MOVES           M/S2".into());
    let pairs = [
        ("FORE", 5, "AFT", 4),
        ("LEFT", 1, "RIGHT", 0),
        ("UP", 2, "DOWN", 3),
    ];
    for (p, i, q, j) in pairs {
        let (x, y) = (a.push[i], a.push[j]);
        side(
            h,
            bad(x.min(y) < 0.1),
            format!(" {p:5}{x:5.1}  {q:5}{y:5.1}"),
        );
    }
    side(h, 1, " TURNS           DEG/S2".into());
    let pairs = [("PITCH UP", 0, 1), ("YAW LEFT", 2, 3), ("ROLL LEFT", 4, 5)];
    for (name, i, j) in pairs {
        let (x, y) = (a.turn[i].to_degrees(), a.turn[j].to_degrees());
        let name = name.split(' ').next().unwrap();
        let ends = if name == "PITCH" {
            ("UP", "DN")
        } else {
            ("L", "R")
        };
        side(
            h,
            bad(x.min(y) < 3.),
            format!(" {name:5} {:2}{x:4.0}   {:2}{y:4.0}", ends.0, ends.1),
        );
    }
    // Hangars never hold any.
    let draft = e.draft();
    let airy = |p: &&nominal::parts::Part| {
        p.module.walkable && p.module.shape != nominal::modules::Shape::Hangar
    };
    let rooms = draft.parts.iter().filter(airy).count();
    let most: usize = ship.pods.iter().filter_map(|p| p.plant()).sum();
    side(
        h,
        bad(rooms > most),
        format!(" AIR      {most:3} / {rooms} ROOMS"),
    );
    let (used, places) = draft.breakers();
    side(h, bad(used > places), format!(" BREAKERS {used:3} / {places}"));
    if !s.slots.is_empty() {
        let freight: f32 = s.items.iter().map(|i| i.mass()).sum();
        let used = s.items.len();
        side(
            h,
            4,
            format!(" STORAGE  {used:3} / {:<3} {freight:4.1}T", s.slots.len()),
        );
    }
    let ready = e.design.ready();
    let weak = a.weakest_push() < 0.1 || a.weakest_turn() < 0.05;
    // Pushing hard one way should not set the ship spinning.
    let pulls = (0..6).any(|k| a.push[k] > 0.3 && a.drift[k] > 0.03);
    side(
        h,
        if ready.is_err() || short || weak || pulls || made > shed {
            2
        } else {
            3
        },
        match ready {
            Err(why) => format!(" {why}"),
            _ if short => " RUNS DOWN ITS BATTERIES".into(),
            _ if weak => " CANNOT MOVE EVERY WAY".into(),
            _ if pulls => " THRUST IS OFF CENTER".into(),
            _ if made > shed => " OVERHEATS AT FULL THRUST".into(),
            _ => " READY TO FLY".into(),
        },
    );
    row += 1;
    let mut side = |h: &mut Hud, style, text: String| {
        h.line(73, row, style, &format!("{text:25.25}"));
        row += 1;
    };
    let looked = e.target_module();
    let shown = if e.inspect {
        looked
    } else {
        Some((e.module(), e.run))
    };
    let (m, run) = shown.unwrap_or((e.module(), e.run));
    let (now, plain) = (m.stats(run), m.stats(0));
    if shown.is_none() {
        side(h, 1, " POINT AT A ROOM".into());
    } else {
        let name = match e.target() {
            Some((p, None)) => e.design.title(p),
            _ => m.name,
        };
        side(h, 1, format!(" {name}"));
        side(h, 3, match e.free(m) {
            true => " FREE    YOU HAVE ONE".into(),
            false => format!(" COSTS      {:9.0} CR", m.cost),
        });
        if let Some(who) = e.barred(m) {
            side(h, 2, format!(" LOCKED  /  {who}"));
        }
    }
    if shown.is_some() {
        side(
            h,
            1,
            match (m.mount, run) {
                _ if m.interior => " GOES INSIDE A ROOM".into(),
                (Some(size), _) => format!(" {} HARDPOINT", size.name()),
                (_, 0) => " FACTORY STATS".into(),
                (_, n) => format!(" RUN {n}"),
            },
        );
        for info in STATS {
            let (v, base) = (now.get(info.stat), plain.get(info.stat));
            if v == 0. || (info.stat == Stat::Toughness && v == 1.) {
                continue;
            }
            let change = (v / base - 1.) * 100.;
            let delta = if change.abs() < 0.5 {
                String::new()
            } else {
                format!("{change:+.0}%")
            };
            let style = if change.abs() < 0.5 {
                4
            } else if (change > 0.) == info.more {
                3
            } else {
                2
            };
            let digits = if v < 100. { 1 } else { 0 };
            side(
                h,
                style,
                format!(" {:9} {v:5.digits$} {:4}{delta:>4}", info.label, info.unit),
            );
        }
    }
    // Which of its doors lead somewhere.
    if let Some((p, None)) = e.target() {
        let all = e.design.parts[p].ports().count();
        let joints = e.design.joints();
        let used: Vec<_> = joints
            .iter()
            .filter(|j| j.parts.0 == p || j.parts.1 == p)
            .collect();
        side(h, 4, format!(" DOCKED    {} OF {all} PORTS", used.len()));
        for j in &used {
            let other = if j.parts.0 == p { j.parts.1 } else { j.parts.0 };
            side(h, 4, format!("   {}", e.design.title(other)));
        }
    }
    if let Some((m, stock)) = e.shelf() {
        let full: Vec<usize> = stock.iter().filter_map(|n| (*n as usize).checked_sub(1)).collect();
        let cost: f32 = full.iter().filter_map(|k| nominal::depot::cost(*k)).sum();
        side(h, 1, format!(" ON IT      {:4} OF {}", full.len(), nominal::parts::shelves(m).len()));
        side(h, 3, format!(" STOCK      {cost:9.0} CR"));
    }
    // What the part under the mouse adds, placed or not.
    let draft = e.draft();
    let parts = draft.parts.len() + draft.built().count();
    let pod = match (e.ghost, e.hover) {
        (Some(Ok(Ghost::Part(_))), _) => Some(parts - 1),
        (Some(Ok(Ghost::Gear(_))), _) => Some(ship.pods.len() - 1),
        (_, Some(h)) => Some(h.gear.map_or(h.part, |g| parts + g)),
        _ => None,
    };
    if let Some(p) = pod.filter(|p| *p < ship.pods.len()) {
        let (push, turn) = s.rig.gives(p);
        let both = |on: &[bool; 6], names: [[&str; 3]; 3]| -> String {
            (0..3)
                .filter_map(|k| match (on[2 * k], on[2 * k + 1]) {
                    (true, true) => Some(names[k][2]),
                    (true, _) => Some(names[k][0]),
                    (_, true) => Some(names[k][1]),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        let push = both(
            &push,
            [
                ["RIGHT", "LEFT", "L/R"],
                ["UP", "DOWN", "UP/DN"],
                ["AFT", "FORE", "F/A"],
            ],
        );
        let turn = both(
            &turn,
            [
                ["PITCH-UP", "PITCH-DN", "PITCH"],
                ["YAW-L", "YAW-R", "YAW"],
                ["ROLL-L", "ROLL-R", "ROLL"],
            ],
        );
        if !(push.is_empty() && turn.is_empty()) {
            side(h, 1, format!(" {} GIVES", ship.pods[p].spec.name));
            side(h, 3, format!(" PUSH {push}"));
            side(
                h,
                3,
                format!(" TURN {}", if turn.is_empty() { "NONE" } else { &turn }),
            );
        }
    }
    let ready = ready.is_ok();
    let more = editor::LOOKS.into_iter().filter(|_| e.workshop);
    if e.leaving {
        h.center(24, 2, " LEAVE THE SHIPYARD? ");
        h.center(26, 4, " WHAT YOU CHANGED HERE WILL BE LOST ");
        for (_, y, label, _) in editor::LEAVING {
            h.center(y, 3, label);
        }
    }
    for (x, y, label, act) in editor::BUTTONS.into_iter().chain(more) {
        let style = match act {
            editor::Act::Launch if ready => 3,
            editor::Act::Inspect if e.inspect => 3,
            _ => 4,
        };
        h.line(x, y, style, label);
    }
    let note = match e.ghost {
        _ if shown.is_none() => (
            4,
            "INSPECTING. POINT AT A ROOM, OR PICK A PART TO ADD".into(),
        ),
        Some(Err(why)) => (2, why.to_owned()),
        _ => (1, format!("{}   /   {}", m.name, m.note)),
    };
    h.center(50, note.0, &format!(" {} ", note.1));
    let broken = &catalog().errors;
    if let Some(first) = broken.first() {
        h.center(51, 2, &format!(" {:.90} ", first.replace('\n', " ")));
    } else if !e.message.is_empty() {
        h.center(48, 4, &format!(" {} ", e.message));
    }
    h.center(
        53,
        4,
        match (e.inspect, e.close_up()) {
            (true, true) if e.shelf().is_some() => " IN THE LIST:  CLICK ADD ONE    RIGHT CLICK TAKE ONE OFF        ON THE SHIP:  CLICK STEP BACK ",
            (true, true) => " CLICK STEP BACK    RIGHT CLICK REMOVE    DRAG ORBIT    WHEEL ZOOM    PICK A PART TO ADD ",
            (true, _) => " CLICK LOOK INSIDE    RIGHT CLICK REMOVE    DRAG ORBIT    WHEEL ZOOM    PICK A PART TO ADD ",
            _ => " CLICK PLACE    RIGHT CLICK REMOVE    DRAG ORBIT    UP / DOWN PICK PART    I INSPECT ",
        },
    );
}
/// What somebody flying a drone needs to know.
fn drone(h: &mut Hud, s: &Sim) {
    h.center(
        53,
        4,
        " WASD SPACE C  FLY   MOUSE, Q E  TURN   X STOP   RIGHT CLICK  NEXT TOOL   1-6 DRONE   F LEAVE ",
    );
    if let Some(pod) = s.my_bay() {
        let air = s.cabin.as_ref().map_or(0., |c| c.air.pressure(pod));
        let open = s.bay_open(pod);
        let busy = s.fleet.orders.iter().find(|o| o.pod == pod);
        let (state, act) = match (busy.map(|o| o.open), open) {
            (Some(true), _) => ("PUMPING OUT", "STOP AND FILL IT"),
            (Some(false), _) => ("CLOSING", "OPEN IT"),
            (_, true) => ("OPEN TO SPACE", "CLOSE AND FILL IT"),
            _ => ("CLOSED", "EMPTY AND OPEN IT"),
        };
        h.line(2, 51, 4, &format!(" BAY {state}   {air:.2} ATM   {} % ", s.air_share(air)));
        h.line(2, 49, 3, &format!(" R   {act} "));
    }
    let Some(k) = s.my_drone() else {
        h.center(50, 2, " NO DRONES   /   THEY COME WITH A DRONE BAY ");
        return;
    };
    let d = &s.fleet.all[k];
    let low = d.percent() < 25;
    let line = format!(
        " BATTERY {} %   {:.0} % WHOLE ",
        d.percent(),
        d.state.whole * 100.
    );
    h.line(70, 51, if low { 2 } else { 4 }, &line);
    let hold = |f: Option<nominal::drone::Fit>| f.map_or("EMPTY", |f| f.name());
    h.line(
        70,
        49,
        4,
        &format!(" {} + {} ", hold(d.mounts[0]), hold(d.mounts[1])),
    );
    if s.flying().is_none() {
        let why = if !d.state.brain {
            "ITS BRAIN IS GONE"
        } else if !d.state.battery {
            "ITS BATTERY IS GONE"
        } else if d.charge <= 0. {
            "ITS BATTERY IS FLAT"
        } else if s.drone_range(k) >= nominal::drone::RANGE {
            "OUT OF RANGE"
        } else {
            "CHECK FEED AND BREAKER"
        };
        h.center(50, 2, &format!(" NO SIGNAL   /   {why} "));
        return;
    }
    if s.docked(k) {
        h.center(50, 3, " IN ITS CRADLE   /   G   LET IT GO ");
        return;
    }
    if d.docking() {
        h.center(50, 3, " DOCKING   /   G   CALL IT OFF ");
        return;
    }
    let (left, name) = (d.supply(), d.hold_name());
    let text = match s
        .drone_grasp()
        .filter(|_| d.hold == nominal::drone::Hold::Hand)
    {
        Some((true, what)) => format!(" HOLDING   {what}   /   CLICK   LET GO "),
        Some((false, what)) => format!(" CLICK   GRAB   {what} "),
        None => format!(" {name}   {left} "),
    };
    h.center(50, 3, &text);
    let far = s.drone_range(k);
    let way = s.cradle_ahead();
    let act = if way.is_some_and(|w| w.3) { "   /   G   DOCK " } else { " " };
    h.center(48, 4, &format!(" {far:.0} M FROM THE SHIP{act}"));
    if let Some((at, _, far, near)) = way {
        if let Some((p, _)) = crate::radar::spot(s, at) {
            let p = place(p);
            if (1. ..99.).contains(&p.x) && (5. ..44.).contains(&p.y) {
                h.point(p, if near { 3 } else { 4 }, format!("DOCK {far:.0} M"));
            }
        }
    }
}
/// What can be done with the screen on the wall in the middle of the view.
fn screen_keys(h: &mut Hud, s: &Sim, seated: bool) {
    let Some(pod) = s.viewing() else { return };
    let all = s.wall_screens(pod);
    let Some(w) = s.aimed_screen().and_then(|k| all.get(k)) else {
        return;
    };
    let pair = s.ship.pods[pod].mount.walls[w.wall]
        .iter()
        .all(|m| m.is_some());
    let join = match (pair, w.joined) {
        (false, _) => "",
        (_, true) => "   R  SPLIT IN TWO",
        _ => "   R  DOUBLE SCREEN",
    };
    let pick = if seated { "   1-6 PICK" } else { "" };
    let text = format!(" CLICK  NEXT   RIGHT CLICK  BACK{pick}{join} ");
    h.center(51, 3, &text);
}
/// What R does with the cart here.
fn cart_keys(s: &Sim) -> &'static str {
    match s.cart_job() {
        Some(true) => "   /   R  LOAD IT",
        Some(false) => "   /   R  UNLOAD IT",
        None => "",
    }
}
/// The gun range: what has become of the target on the left, and the numbers that
/// can be changed on the right.
fn range(h: &mut Hud, r: &nominal::range::Range) {
    const TALL: usize = 24;
    let bad = |b: bool| if b { 2 } else { 4 };
    let plain = |t: &str| t.replace('_', " ").to_uppercase();
    let t = &r.toll;
    let mut left: Vec<(u32, String, String)> = Vec::new();
    let mut add = |style: u32, name: &str, value: String| left.push((style, name.to_owned(), value));
    add(3, &plain(&r.setup.target), format!("{:.0} M", r.setup.far));
    add(4, "ITS POINT DEFENSE", if r.setup.guard { "ON" } else { "OFF" }.into());
    add(4, "SHOTS FIRED", r.shots.to_string());
    add(4, "SECONDS SINCE THE FIRST", format!("{:.1}", r.time));
    let share = t.cells as f32 / t.whole.max(1) as f32 * 100.;
    add(4, "CELLS LOST", format!("{}   {share:.1} %", t.cells));
    add(4, "SINCE THE TRIGGER", t.cells.saturating_sub(t.last).to_string());
    add(bad(t.airless > 0), "ROOMS WITHOUT AIR", format!("{} / {}", t.airless, t.rooms));
    add(bad(t.fires > 0), "FIRES", t.fires.to_string());
    add(3, "MODULES HIT", t.modules.len().to_string());
    for (name, hurt) in t.modules.iter().take(7) {
        let gone = *hurt >= 1.;
        add(bad(gone), name, if gone { "GONE".into() } else { format!("{:.0} %", hurt * 100.) });
    }
    let dead = r.dummies.iter().filter(|d| d.dead.is_some()).count();
    add(3, "PEOPLE DEAD", format!("{dead} / {}", r.dummies.len()));
    // Whoever is worst off first, since there may not be space for all of them.
    let mut all: Vec<_> = r.dummies.iter().collect();
    let state = |d: &nominal::range::Dummy| match d.dead {
        Some((_, _, t)) => t - 1e6,
        None => d.left - 0.1 * d.limbs as f32,
    };
    all.sort_by(|a, b| state(a).total_cmp(&state(b)));
    for d in all.iter().take(12) {
        let name = format!("{}{}", d.room, if d.suited { ", SUIT" } else { "" });
        let value = match d.dead {
            Some((why, n, t)) => format!("{why}, SHOT {n}, {t:.1} S"),
            None => {
                let mut v = format!("{:.0} %", d.left * 100.);
                if d.limbs > 0 {
                    v = format!("{} LIMBS OUT, {v}", d.limbs);
                }
                if d.out {
                    v = format!("OUT COLD, {v}");
                } else if d.bleeds {
                    v = format!("BLEEDS, {v}");
                }
                v
            }
        };
        let hurt = d.dead.is_some() || d.left < 0.999 || d.limbs > 0;
        add(bad(hurt), &name, value);
    }
    let mut right = vec![(3, r.setup.arm.name().to_owned(), String::new())];
    // The row in use stays in sight.
    let from = r.row.saturating_sub(TALL / 2).min(r.rows.len().saturating_sub(TALL));
    let mut part = "";
    for (k, row) in r.rows.iter().enumerate().skip(from).take(TALL) {
        let (own, key, value, changed, _) = r.read(*row);
        if own != part {
            part = own;
            if k > 0 {
                right.push((1, plain(part), String::new()));
            }
        }
        let star = if changed { "* " } else { "" };
        right.push((if k == r.row { 3 } else { 4 }, plain(key), format!("{star}{value}")));
    }
    let there = if r.firing { "TO THE TARGET" } else { "TO THE WEAPON" };
    let save = if r.unsaved { "SAVE *" } else { "SAVE" };
    for (key, does) in [
        ("ARROWS", "CHANGE NUMBERS"),
        ("BACKSPACE", "AS BUILT"),
        ("F12", save),
        ("F3", there),
        ("F4", "WEAPON"),
        ("F5", "RESET"),
        ("F6", "TARGET SHIP"),
        ("F7", "DISTANCE"),
        ("F8", "POINT DEFENSE"),
        ("K", "TURN THE TARGET"),
    ] {
        right.push((1, key.to_owned(), does.to_owned()));
    }
    if let Some(row) = r.rows.get(r.row) {
        h.center(4, 4, &format!(" {} ", r.read(*row).4.to_uppercase()));
    }
    h.lists = [left, right];
}
pub fn draw(s: &Sim, overlay: bool, editor: Option<&Editor>, notes: &[(u32, String)]) -> Hud {
    use nominal::sim::Tool;
    let mut h = Hud::new();
    let grid = &s.ship;
    let f = &s.flight;
    let power = format!(
        " BUS   {:02.0} / {:.0} MW    {}",
        grid.load,
        grid.capacity,
        if grid.tripped {
            "TRIPPED"
        } else if !grid.supply {
            "OFFLINE"
        } else if grid.load > grid.capacity {
            "RESERVE"
        } else {
            "NOMINAL"
        }
    );
    use nominal::camera::Desk;
    let desk = s.screen_room().1;
    let aimed = s.aimed_screen();
    for k in 0..nominal::camera::SCREENS {
        let Some((n, feed)) = s.shown(k) else {
            let none = match desk {
                Desk::Guns => " NO WEAPONS ",
                Desk::Drones => " NO DRONES ",
                Desk::Viewing if k > 0 => "",
                _ => " NO CAMERA ",
            };
            h.label(k, 5, if k == 0 { none } else { "" });
            continue;
        };
        let live = s.lit(feed);
        let name = s.feed_name(n, feed);
        let picked = match desk {
            Desk::Viewing => aimed == Some(k),
            _ => k > 0 && n == s.camera,
        };
        let style = match (live, picked) {
            (false, _) => 5,
            (_, true) => 3,
            _ => 4,
        };
        let text = match (k, live) {
            _ if desk == Desk::Viewing => {
                format!(" {name}{} ", if live { "" } else { "   DEAD" })
            }
            (0, _) if desk == Desk::Guns => {
                let nominal::camera::Feed::Gun(g) = feed else {
                    continue;
                };
                let gun = &grid.pods[s.guns[g].pod];
                let state = match (live, s.nose().is_some() && s.gunner() == Some(g)) {
                    (false, _) => "   NO SIGNAL",
                    (_, true) => "   TV",
                    _ => "",
                };
                format!(" {}{state} ", gun.spec.name)
            }
            (0, _) if desk == Desk::Drones => {
                let state = if live { "" } else { "   NO SIGNAL" };
                format!(" DRONE {}{state} ", n + 1)
            }
            (0, true) => format!(" CAMERA {name} "),
            (0, false) => format!(" CAMERA {name}   /   NO SIGNAL "),
            (_, true) => format!(" {name} "),
            _ => format!(" {} DEAD", n + 1),
        };
        h.label(k, style, &text);
    }
    h.screen(0, 0, 3, " 01   HELM          /    NM 04");
    h.screen(
        0,
        2,
        1,
        &format!(
            " VEL  {:5.1} M/S   {:4.1} DEG/S",
            s.slip().length(),
            f.omega.length().to_degrees()
        ),
    );
    h.screen(
        0,
        4,
        2,
        &format!(
            " DRIVE  {:8} {}",
            if !grid.live(Device::Propulsion) {
                "OFF"
            } else if grid.rows().iter().any(|r| r.drive && r.starting) {
                "STARTING"
            } else if grid.live(Device::Boost) {
                "BOOST"
            } else {
                "ONLINE"
            },
            s.locked()
                .map_or(String::new(), |c| format!("{} {:.0} M", c.name, c.range))
        ),
    );
    h.screen(0, 6, 1, &power);
    let fuel = grid.fuel() / grid.tankage().max(0.001) * 100.;
    let service = format!(" FUEL {fuel:3.0} %      COOLANT {:3.0} C", s.coolant);
    let warm = s.coolant > 90. || fuel < 10.;
    if s.design.is_some() {
        h.screen(0, 7, if warm { 2 } else { 1 }, &service);
    }
    h.screen(
        0,
        8,
        3,
        if s.mode == Mode::Console(Role::Bridge) {
            " X  MATCH       F  RELEASE"
        } else {
            " ENGAGE FLIGHT CONTROL      >>"
        },
    );
    let mut j = 0;
    let pitch = grid.pitch();
    let most = grid.rows().iter().map(|r| r.mw).fold(0.1, f32::max);
    let listed = s.listed().and_then(|k| grid.panels().into_iter().nth(k));
    if let Some(p) = &listed {
        for row in (p.rows.len()..p.slots).map(|n| TOP + n * pitch).filter(|r| *r < FOOT) {
            h.screen(1, row, 1, "       - SPARE BREAKER -");
        }
    }
    for (i, c) in grid.rows().iter().enumerate() {
        // Yard ships have many small loads that would round to nothing.
        let mw = if c.gives >= 0.05 {
            format!("{:+5.1}", c.gives)
        } else if s.design.is_some() {
            format!("{:5.1}", c.mw)
        } else {
            format!(" {:2.0}", c.mw)
        };
        // The switch covers the start of the line, unless there is a board for them.
        let label = if nominal::crt::on() && s.design.is_some() {
            // The bar takes the columns from 12 to 18.
            format!(" {:16} {mw} MW", c.label)
        } else if s.design.is_some() {
            // What the switch and the state leave free, down to the last letter.
            let n = NAME + 4 - c.label.len().min(NAME);
            format!("{:w$} {:.*}{:>n$} MW", "", NAME, c.label, mw.trim(), w = COLUMNS)
        } else {
            format!("{:w$} {:10.10} {mw} MW", "", c.label, w = COLUMNS)
        };
        let started = format!(" {:2.0} % ", (c.up * 100.).min(99.));
        let (style, state) = match (c.live, c.requested) {
            (true, _) => (6, " LIVE "),
            _ if c.broken => (8, "BROKEN"),
            (_, false) => (7, " OFF  "),
            _ if c.fault == Some(Fault::Hot) => (8, " HOT  "),
            _ if c.fault == Some(Fault::Dry) => (8, "NOFUEL"),
            _ if c.starting => (7, started.as_str()),
            // Nothing is wrong with it, but there is no power.
            _ if grid.tripped || !grid.supply => (7, "NO PWR"),
            _ => (7, " WAIT "),
        };
        let bar = nominal::crt::on() && s.design.is_some();
        let mut line = |id: usize, row: usize| {
            // The engine has lines of its own for what comes in and what goes out.
            let label = if id == 2 && c.gives >= 0.05 { label.replace(&mw, &format!("{:5.1}", c.mw)) } else { label.clone() };
            h.screen(id, row, if c.live { 4 } else { DIM }, &label);
            if bar {
                // Next to whatever takes the most when it is on.
                let part = if c.live && c.gives < 0.05 { c.mw / most } else { 0. };
                h.cells(id, row, 12, KIND + c.kind as u32, &meter(6, part));
            }
            h.cells(id, row, 32 - state.len(), style, state);
        };
        let own = listed.as_ref().filter(|p| p.rows.contains(&i)).map(|p| TOP + (i - p.rows.start) * pitch);
        if let Some(row) = own.filter(|r| *r < FOOT) {
            line(1, row);
        }
        if c.drive {
            line(2, TOP + j * pitch);
            j += 1;
        }
    }
    reactor(&mut h, s);
    engine(&mut h, s, TOP + j * pitch + pitch % 2);
    h.screen(3, 0, 3, " 04   WEAPONS       /  TOUCH TO AIM");
    let shot = s.guns.iter().find(|g| g.kind == System::Railgun).map(|g| {
        let v = grid.pods[g.pod].stats.get(Stat::Shot);
        if v > 0. {
            v
        } else {
            16.
        }
    });
    let left: f32 = s
        .guns
        .iter()
        .filter(|g| g.tube())
        .map(|g| grid.pods[g.pod].rounds)
        .sum();
    let mut stock = String::new();
    if let Some(shot) = shot {
        stock += &format!(" SHOT {shot:.0} MW ");
    }
    if s.guns.iter().any(|g| g.tube()) {
        stock += &format!(" TORPEDOES {left:.0}");
    }
    h.screen(3, 2, 1, &stock);
    h.screen(3, 4, 2, &power);
    h.screen(
        3,
        6,
        1,
        if s.guns.iter().any(|g| grid.live(g.device())) {
            " GIMBAL ONLINE"
        } else {
            " CHECK FEED AT POWER"
        },
    );
    h.screen(3, 8, 3, " <<    ENGAGE FIRE CONTROL");
    valves(&mut h, s);
    if !s.bots.all.is_empty() {
        bots(&mut h, s);
    }
    if grid.pods.iter().any(|p| p.system == System::Depot) {
        depot(&mut h, s);
    }
    if grid.pods.iter().any(|p| p.mount.display.is_some()) {
        machines(&mut h, s);
    }
    station(&mut h, s);
    if grid.pods.iter().any(|p| p.mount.nav.is_some()) {
        // The main look has pictures there. See chart.rs.
        for page in s.wall_pages() {
            h.grid.resize(MOST, 0);
            pages(&mut h, s, page, WORDS + page as usize * 768);
        }
        pages(&mut h, s, s.nav.page, 5856 + 4 * 768);
    }
    if let Some(e) = editor {
        match e.first {
            Some(n) => start(&mut h, s, e, n, notes),
            None => yard(&mut h, s, e),
        }
        for (i, (style, text)) in notes.iter().enumerate() {
            // Over the lists at the sides, which are in the way further down.
            let top = if e.first.is_some() { 4 } else { 1 };
            h.center(top + 2 * i, *style, &format!(" {text} "));
        }
        return h;
    }
    if !overlay {
        return h;
    }
    if s.flying_free() && !s.help && !s.paused {
        // Nothing in the way of the picture but how to get back.
        h.center(53, 4, " FREE CAMERA   /   WASD SPACE C  FLY   /   WHEEL  SPEED   /   U  BACK ");
        if s.remaining > 0. {
            h.center(50, 2, &format!(" {} ", s.message));
        }
        return h;
    }
    if ending(&mut h, s) || job(&mut h, s) {
        return h;
    }
    let gun = s.gunner().map(|k| &s.guns[k]);
    let dry = if gun.is_some_and(|g| g.outside) {
        " EMPTY   /   LOAD IT AT ITS PORT "
    } else {
        " EMPTY "
    };
    let fed = gun.is_some_and(|g| grid.live_at(g.device(), grid.pods[g.pod].spec.id));
    if s.help || s.paused {
        pause(&mut h, s, notes);
        return h;
    }
    for (i, (style, text)) in notes.iter().enumerate() {
        h.center(20 + 2 * i, *style, &format!(" {text} "));
    }

    if let Some(r) = &s.range {
        range(&mut h, r);
    }
    h.grid[256] = 1;
    if s.onlooking() {
        let (eye, turn) = s.eye();
        h.grid[256] = 2;
        let at = crate::radar::project(s.lens(), turn, s.onlook_aim() - eye).map(place);
        h.aim = Some(at.map_or([-1.; 2], |p| [p.x / 100., p.y / 56.]));
    }
    if gun.is_some() || s.guiding().is_some() || s.mode == Mode::Suit {
        // Where the large screen is, for what cannot be seen on it.
        let middle = crate::radar::frame(s).filter(|_| s.on_screens()).and_then(|(spot, _)| spot(glam::Vec2::ZERO));
        for (hit, age) in s.scored() {
            let at = s.local(hit.at + hit.drift * age);
            let at = crate::radar::spot(s, at).map(|p| p.0).or(middle).unwrap_or_default();
            let p = place(at);
            h.hits.push(([p.x / 100., p.y / 56.], hit.what, age / hit.what.stays()));
        }
    }
    if s.design.is_some() && !s.on_station_deck() {
        let glass = on_glass(s);
        if !glass {
            h.line(2, 4, if warm { 2 } else { 4 }, &format!("{service} "));
        }
        if let Some((name, t)) = grid.hottest().filter(|p| p.1 > 85. && !glass) {
            h.line(2, 5, 2, &format!(" {name}  {t:.0} C "));
        }
        let guards = || {
            let all = grid.pods.iter().enumerate();
            all.filter(|(_, p)| p.system == System::PointDefense)
        };
        if guards().next().is_some() && s.mode != Mode::Suit && !glass {
            let left: f32 = guards().map(|(_, p)| p.rounds).sum();
            let more = guards()
                .map(|(i, _)| s.reserve(i).count())
                .max()
                .unwrap_or(0);
            let style = if left < 1. { 2 } else { 4 };
            let text = format!(" POINT DEFENSE  {left:.0} ROUNDS + {more} CASES ");
            h.line(2, 2, style, &text);
        }
    }
    match s.mode {
        Mode::Suit if s.mirror.is_some() => wardrobe(&mut h, s),
        Mode::Suit => {
            let zone =
                if s.design.is_none() && s.pos.x >= 134. && s.pos.x < 184. && s.bay().is_some() {
                    "T LINK"
                } else {
                    {
                        let out = if s.on_bridge() { "AIRBRIDGE" } else { "EVA" };
                        s.bay().map_or(out, |i| grid.pods[i].spec.name)
                    }
                };
            if s.other.is_some() {
                h.line(2, 49, if s.mine || s.peace { 4 } else { 2 }, &format!(" {} ", s.name));
            }
            let suit = if s.crew.suited { "/  SUITED " } else { "" };
            let quiet = if crate::styles::styled() { 1 } else { 3 };
            h.line(2, 53, quiet, &format!(" {zone} {suit}"));
            if let Some((speed, stop, fast)) = s.rushing() {
                let help = if s.assist { "" } else { "  ASSIST OFF" };
                h.line(2, 45, if fast { 2 } else { quiet }, &format!(" {speed:.1} M/S{help} "));
                if fast {
                    h.center(41, 2, &format!(" TOO FAST   /   X STOPS IN {stop:.0} M "));
                }
            }
            // Hands and the two loops of the belt, with the one in use lit.
            let mut x = 2;
            let loops = s.belt.iter().map(|t| t.map_or("EMPTY", tool_name));
            for (k, name) in std::iter::once("HANDS").chain(loops).enumerate() {
                let used = match k {
                    0 => s.tool == Tool::Hands,
                    _ => s.belt[k - 1] == Some(s.tool),
                };
                let text = format!(" {} {name} ", k + 1);
                h.line(x, 54, if used { 3 } else { 4 }, &text);
                x += text.len() + 1;
            }
            // What is on the back. Lit when it can be used from here.
            let text = match &s.back {
                None => " 4 EMPTY ".to_owned(),
                Some(p) => match p.percent() {
                    Some(n) => format!(" 4 {}   {n} % ", p.spec().name),
                    None => format!(" 4 {} ", p.spec().name),
                },
            };
            let used = s.back.is_some_and(|p| match p.spec() {
                i if i.plate => s.tool == Tool::Weld,
                i if i.ported() => s.free_socket().is_some(),
                i if i.seal => s.aimed_doorway().is_some_and(|h| s.sealable(h).is_ok()),
                _ => s.aimed_wall().is_some(),
            });
            h.line(x, 54, if used { 3 } else { 4 }, &text);
            x += text.len() + 1;
            for (k, p) in s.pockets.iter().enumerate() {
                let name = p.as_ref().map_or("EMPTY", |p| p.spec().name.as_str());
                let text = format!(" {} {name} ", k + nominal::carry::FIRST);
                h.line(x, 54, 4, &text);
                x += text.len() + 1;
            }
            let name = s.gear.map_or("EMPTY", |k| nominal::modules::catalog().items[k].name.as_str());
            h.line(x, 54, 4, &format!(" {} {name} ", nominal::gear::KEY));
            if s.hook.is_some() {
                h.center(48, 4, if s.reeled() { " WASD   LET GO OF THE LINE " } else { " H   LET GO OF THE LINE " });
            } else if s.wants_line() && s.grab.is_none() {
                if let Some(far) = s.hook_range().filter(|f| *f > 60.) {
                    h.center(48, 4, &format!(" H   GRAPPLE {:.0} M ", far * 0.05));
                }
            }
            if let Some((at, new)) = s.label_offer().filter(|_| s.aimed_crafter().is_none()) {
                let name = |k: usize| nominal::modules::catalog().items[k].name.as_str();
                let text = match new {
                    None => " T   UNLOCK THIS SLOT ".to_owned(),
                    Some(k) if s.label(at) != Some(k) => format!(" T   LOCK THIS SLOT FOR {} ", name(k)),
                    Some(k) => match s.rest_of_shelf(at, k).len() {
                        0 => String::new(),
                        n => format!(" T   LOCK {n} MORE HERE FOR {} ", name(k)),
                    },
                };
                if !text.is_empty() {
                    h.center(46, 4, &text);
                }
            }
            if s.tool == Tool::Hands && s.carry.is_none() {
                if let Some(p) = s.back.filter(|p| s.free_slot(p.kind).is_some() && s.aimed_socket().is_none()) {
                    h.center(50, 4, &format!(" R   PUT {} HERE ", p.spec().name));
                }
            }
            if s.tool != Tool::Hands {
                let mut all = nominal::modules::catalog().items.iter();
                let kind = all.position(|i| i.tool == Some(s.tool));
                if let Some(i) = s.trade_ahead() {
                    h.center(48, 4, &format!(" R   TAKE {} INSTEAD ", s.items[i].spec().name));
                } else if kind.is_some_and(|k| s.free_slot(k).is_some()) {
                    h.center(48, 4, " R   STOW TOOL HERE ");
                }
                if s.tool == Tool::Foam {
                    let n = s.foam.percent();
                    let style = if n < 20 { 2 } else { 4 };
                    h.line(78, 53, style, &format!(" FOAM {n} % "));
                    if s.aimed_canister().is_some() {
                        h.center(51, 3, " RIGHT CLICK   REFILL SPRAYER ");
                    } else if n > 0 {
                        h.center(51, 3, " HOLD TO SPRAY THE EDGE OF A HOLE ");
                    }
                } else if s.tool == Tool::Weld {
                    let w = &s.weld;
                    if let Some(n) = w.spool() {
                        let style = if n < 20 { 2 } else { 4 };
                        h.line(78, 53, style, &format!(" WIRE {n} % "));
                    }
                    if w.arc.is_some() && w.todo > 0 {
                        h.bar("REPAIRING", w.done(), Some(w.time() as f32));
                    } else if w.arc.is_some() {
                        h.center(51, 3, " CLEARING FOAM ");
                    } else {
                        h.center(51, 3, " HOLD TO REPAIR DAMAGE ");
                    }
                } else if let Some(m) = s.weapon() {
                    let r = s.arms.rounds(s.tool);
                    let style = if r.clip == 0 { 2 } else { 4 };
                    h.line(78, 53, style, &format!(" ROUNDS {} / {} ", r.clip, r.spare));
                    if s.arms.reloading > 0. {
                        h.bar("RELOADING", s.reloaded(), Some(s.arms.reloading));
                    } else if r.clip * 3 <= m.clip && (r.spare > 0 || s.pockets.iter().flatten().any(|p| p.spec().arms)) {
                        h.center(51, 4, " V   RELOAD ");
                    }
                } else if s.tool == Tool::Extinguisher {
                    let n = s.arms.bottle / nominal::tune::SPRAY_TIME.get() * 100.;
                    let style = if n < 20. { 2 } else { 4 };
                    h.line(78, 53, style, &format!(" SPRAY {n:.0} % "));
                    h.center(51, 4, " HOLD ON THE BASE OF A FIRE ");
                } else if s.tool == Tool::Drill {
                    match (s.drilled(), s.aimed_stone()) {
                        (Some((t, left, Some(of))), _) => h.bar(&format!("CRACKING THE {of}"), t, Some(left)),
                        (Some(_), _) | (_, Some((_, None))) => h.center(51, 4, " THE DRILL HARDLY GETS INTO SCRAP "),
                        (_, Some((_, Some(of)))) => h.center(51, 3, &format!(" HOLD TO CRACK THE {} ", nominal::drill::named(of))),
                        _ => h.center(51, 4, " THE DRILL BREAKS UP ASTEROIDS, FROM UP CLOSE "),
                    }
                } else if s.tool != Tool::Saw {
                    h.line(78, 53, 4, &format!(" {:.0} CM WIDE ", s.radius * 10.));
                    if s.scrap_ahead(s.torch()).is_some() {
                        h.center(51, 3, " HOLD AND SWEEP TO CUT ");
                    } else {
                        let far = s.torch() * 0.05;
                        h.center(51, 4, &format!(" THE LASER ONLY CUTS SCRAP, UP TO {far:.0} M AWAY "));
                    }
                } else if let Some((_, k)) = s.aimed_mount() {
                    let name = s.mounts()[k].name;
                    if s.sawn() > 0. {
                        h.bar(format!("FREEING {name}"), s.sawn(), None);
                    } else {
                        h.center(51, 3, &format!(" HOLD TO FREE {name} "));
                    }
                } else {
                    h.center(51, 4, " AIM AT EQUIPMENT OF A WRECK, INSIDE OR OUT ");
                }
            } else if let Some(g) = s.grab {
                let text = match (s.hopper_ahead(), s.hopper_takes(g.id)) {
                    (Some(p), Ok(())) if grid.pods[p].system == System::Refinery => " MELT IT DOWN ".to_owned(),
                    (Some(_), Ok(())) => " COMPACT IT ".to_owned(),
                    (Some(_), Err(why)) => format!(" {why} "),
                    _ if s.at_cart() => format!(" LET GO{} ", cart_keys(s)),
                    _ => " LET GO ".to_owned(),
                };
                h.center(51, 3, &text);
                if let Some(i) = s.debris.find(g.id) {
                    let text = s.describe(&s.debris.bodies[i]);
                    h.center(48, 4, &format!(" {text} "));
                }
            } else if let Some(offer) = s.offer() {
                if s.carry.is_some_and(|i| s.items[i].spec().pocket) {
                    if let Some(n) = s.pockets.iter().position(Option::is_none) {
                        h.center(49, 4, &format!(" {}   PUT IT IN A POCKET ", n + nominal::carry::FIRST));
                    }
                }
                if s.can_unpack() {
                    h.center(49, 4, " R   PUT ALL OF IT AWAY IN THIS ROOM ");
                }
                h.center(
                    51,
                    3,
                    &match offer {
                        Offer::Stow(_) => " SECURE HERE ".to_owned(),
                        Offer::Stack(..) => " STACK HERE ".to_owned(),
                        Offer::Load(i) => format!(" LOAD {} ", grid.pods[i].spec.name),
                        Offer::LetGo => " LET GO ".to_owned(),
                        Offer::Pack(_) => " PUT IT IN THE CRATE ".to_owned(),
                        Offer::Refill => " REFILL SPRAYER ".to_owned(),
                        Offer::Wear => " PUT IT ON YOUR BACK ".to_owned(),
                        Offer::Graft(p) => match s.crew.health.severed(p) {
                            true => format!(" HAVE IT FITTED   /   {} ", p.name()),
                            false => format!(" REPLACE YOUR {} WITH IT ", p.name()),
                        },
                        Offer::Fit(_) => " FIT IT TO THE PORT ".to_owned(),
                        Offer::Swap(u) if !s.units[u].breather() => " REFILL IT WITH FOAM ".to_owned(),
                        Offer::Swap(_) => " REPLACE THE TANK ".to_owned(),
                        Offer::Feed(k) => {
                            format!(" PUT THE {} IN ", nominal::asteroid::ORES[k].name)
                        }
                        Offer::Melt => " PUT THE ICE IN ".to_owned(),
                        Offer::Scrap => " PUT THE SCRAP IN   /   FOR NEW BOTS ".to_owned(),
                        Offer::Drone(k) => format!(" LOAD DRONE {} ", k + 1),
                        Offer::Rewire => " RESTOCK WIRE ".to_owned(),
                        Offer::Rearm => " TAKE THE ROUNDS ".to_owned(),
                        Offer::Heal if s.patient() == Some(s.id) => {
                            " PATCH YOURSELF UP ".to_owned()
                        }
                        Offer::Heal => " PATCH THEM UP ".to_owned(),
                        Offer::Breathe => " PUT IT ON   /   2 MINUTES OF AIR ".to_owned(),
                        Offer::Seal => " BOARD UP THE DOORWAY   /   2 S ".to_owned(),
                        Offer::Plant => {
                            format!(" SET THE CHARGE   /   {:.0} S FUSE ", nominal::tune::CHARGE_FUSE.get())
                        }
                    },
                );
            } else if let Some(i) = s.aimed_port().filter(|_| s.aimed_item().is_none()) {
                let p = &grid.pods[i];
                let most = p.stats.get(Stat::Rounds).floor();
                let case = p.system.ammo().unwrap_or("SHELLS");
                let text = if p.rounds < most {
                    format!("BRING {case} HERE")
                } else {
                    "FULL".to_owned()
                };
                let style = if p.rounds < 1. { 2 } else { 3 };
                let name = p.spec.name;
                let text = format!(" {name}   {:.0} OF {most:.0}   /   {text} ", p.rounds);
                h.center(51, style, &text);
            } else if let Some(i) = s.aimed_item() {
                take_out(&mut h, s);
                if s.aimed_canister().is_some() {
                    let n = s.foam.percent();
                    h.center(48, 4, &format!(" RIGHT CLICK   REFILL SPRAYER   {n} % "));
                }
                let i = &s.items[i];
                let name = &i.spec().name;
                let (style, text) = match i.spec().tool {
                    None if s.fits_back(i.spec()) => {
                        let full = nominal::pack::full(i.spec()).unwrap_or(1);
                        let left = i.fill.map_or(String::new(), |n| {
                            format!("   {} % LEFT", (n * 100).div_ceil(full))
                        });
                        (3, format!(" PUT {name} ON YOUR BACK{left} "))
                    }
                    None if i.spec().gear.is_some() && s.gear.is_none() => (3, format!(" PUT ON {name} ")),
                    None => (3, format!(" TAKE   {} ", s.item_tag(i))),
                    Some(t) => {
                        let full = t.full().unwrap_or(1);
                        let left = i.fill.map_or(String::new(), |n| {
                            format!("   {} % LEFT", (n * 100).div_ceil(full))
                        });
                        match s.belt[s.loop_for(t)] {
                            Some(o) if o == t => (3, format!(" CHANGE YOURS FOR THIS {name}{left} ")),
                            Some(o) => (3, format!(" TAKE {name} INSTEAD OF {}{left} ", tool_name(o))),
                            None => (3, format!(" PUT {name} ON BELT{left} ")),
                        }
                    }
                };
                h.center(51, style, &text);
            } else if let Some((pile, i)) = s.aimed_stored() {
                take_out(&mut h, s);
                if let Some(w) = &s.piles[pile].cubes[i] {
                    h.center(51, 3, &format!(" TAKE   {} ", s.item_tag(&w.item)));
                }
            } else if let Some(i) = s
                .aimed_piece()
                .filter(|i| s.debris.bodies[*i].rest.is_none() || !s.debris.bodies[*i].drone)
            {
                let text = s.describe(&s.debris.bodies[i]);
                let keys = if s.at_cart() { cart_keys(s) } else { "" };
                h.center(51, 3, &format!(" GRAB   {text}{keys} "));
            } else if let Some(n) = s.aimed_part() {
                h.center(51, 3, &format!(" GRAB   {} ", s.part_tag(n)));
            } else if s.aimed_bunk() {
                h.center(51, 4, " F   CHANGE YOUR LOOK ");
            } else if let Some((pod, k, _)) = s.aimed_rack().filter(|_| s.crew.changing.is_none()) {
                match (s.rack_ready(pod, k), s.crew.suited) {
                    (Err(why), _) => h.center(51, 4, &format!(" {why} ")),
                    (_, true) => h.center(51, 3, " HANG UP YOUR SUIT "),
                    _ => h.center(51, 3, " PUT ON SUIT "),
                }
            } else if let Some(u) = s.aimed_unit() {
                let u = &s.units[u];
                let t = (u.left / u.rooms.max(1) as f32) as u32;
                let time = format!("{}:{:02}", t / 60, t % 60);
                let (style, state) = if u.left <= 0. {
                    (2, "TANK EMPTY".to_owned())
                } else if !u.ready {
                    (2, format!("NO POWER   /   {time}"))
                } else if !u.breather() {
                    match u.rooms {
                        0 => (4, format!("COVERS {:.0} % OF THE ROOM   /   {:.0} % FOAM", s.coverage(u.port) * 100., u.left / u.full() * 100.)),
                        _ => (3, format!("PUTTING OUT A FIRE   /   {:.0} % FOAM", u.left / u.full() * 100.)),
                    }
                } else if u.rooms == 0 {
                    (4, format!("STANDBY   /   {time} FOR ONE ROOM"))
                } else {
                    let many = if u.rooms == 1 { "" } else { "S" };
                    (3, format!("{} ROOM{many}   /   {time} LEFT", u.rooms))
                };
                let name = if u.breather() { "LIFE SUPPORT" } else { "FIRE SUPPRESSION" };
                h.center(51, style, &format!(" {name}   /   {state} "));
                h.center(47, 4, " CLICK TO TAKE IT DOWN ");
            } else if let Some(pod) = s.aimed_crafter() {
                use nominal::craft::State;
                let p = &grid.pods[pod];
                let r = s.recipe();
                let (style, text) = match s.craft_state() {
                    State::Empty if r.ore == nominal::asteroid::ICE => {
                        (4, "BRING ICE CUBES".to_owned())
                    }
                    State::Empty => (4, "BRING METAL CUBES".to_owned()),
                    State::NoPower => (2, "NO POWER".to_owned()),
                    State::Full => (2, "CLEAR ITS TRAY".to_owned()),
                    State::Busy(t) => (
                        3,
                        format!(
                            "{t:.0} S   /   {:.0} MW",
                            r.effort * p.stats.get(Stat::Draw)
                        ),
                    ),
                };
                let whose = if s.ordered() { " FOR THE SHELVES" } else { "" };
                h.center(51, style, &format!(" {}{whose}   /   {text} ", r.name));
                if s.tool == Tool::Hands {
                    h.center(45, 4, " CLICK TO MAKE SOMETHING ELSE ");
                }
            } else if s.aimed_refinery().is_some() {
                use nominal::refine::State;
                let (now, most) = s.icebox();
                let (style, text) = match s.refining() {
                    State::NoPower => (2, "NO POWER".to_owned()),
                    State::Empty => (4, "BRING ICE, IN CUBES OR PIECES".to_owned()),
                    State::Full => (4, "THE TANKS ARE FULL".to_owned()),
                    State::Runs(t) => (3, format!("{t:.1} T OF FUEL A MINUTE")),
                };
                h.center(51, style, &format!(" {now:.1} OF {most:.0} T OF ICE   /   {text} "));
            } else if let Some(pod) = s.aimed_socket() {
                if let Some(p) = s.back.filter(|p| p.spec().ported() && s.free_socket().is_some()) {
                    let covers = match p.spec().quencher {
                        true => format!("   /   COVERS {:.0} % OF THE ROOM", s.coverage(pod) * 100.),
                        false => String::new(),
                    };
                    h.center(47, 3, &format!(" 4   FIT {}{covers} ", p.spec().name));
                }
                if s.socket_live(pod) {
                    h.center(51, 4, " POWER PORT   /   LIVE ");
                } else {
                    h.center(51, 2, " POWER PORT   /   NO POWER ");
                }
            } else if let Some(pod) = s.aimed_switch() {
                let fills = s.switch_fills(pod);
                h.center(
                    51,
                    3,
                    if fills {
                        " LET AIR IN "
                    } else {
                        " PUMP AIR OUT "
                    },
                );
            } else if let Some(w) = s.aimed_handle() {
                let [on, off] = w.words();
                let to = if w.on { off } else { on };
                let text = match s.on_station_deck() {
                    true => " STATION STAFF ONLY ".to_owned(),
                    false => match w.work {
                        nominal::switches::Work::Sensor(b) => format!(" {} ", b.does()),
                        _ => format!(" {}   /   TURN {to} ", w.label),
                    },
                };
                h.center(51, 3, &text);
            } else if s.aimed_seat().is_some() {
                h.center(51, 3, " STRAP IN ");
            } else if s.aimed_screen().is_some() && s.tool == Tool::Hands {
                screen_keys(&mut h, s, false);
            } else if let Some((m, _)) = s.point() {
                let deck = s.on_station_deck();
                // A controller does what the glass in front of it does.
                let m = match s.aimed_stick().is_some() {
                    true if s.focus() == Some(Role::Bridge) => 15,
                    true => 18,
                    false => m,
                };
                let touch;
                let label = match m {
                    17 if deck => " CONTRACTS ",
                    26 if deck => " BUY WHAT YOU TOUCH ",
                    15 if deck => " OPEN THE SHIPYARD'S PLANS ",
                    18 if deck => " SELL WHAT IS IN THE BAY ",
                    16 | 27 if deck => " STATION STAFF ONLY ",
                    15 => " TAKE HELM ",
                    26 => " TAKE THE SENSORS ",
                    16 | 17 => match s.point().and_then(|p| s.grid_key(p.0, p.1)) {
                        Some(GridKey::Page(0)) => " SHOW GRAPH ",
                        Some(GridKey::Page(n)) => {
                            touch = if grid.panels().len() == 1 { " SHOW CIRCUITS ".into() } else { format!(" SHOW PANEL {n} ") };
                            &touch
                        }
                        Some(GridKey::Circuit(n)) => {
                            let rows = grid.rows();
                            let row = rows.iter().filter(|r| m == 16 || r.drive).nth(n);
                            touch = row.map_or(String::new(), |r| {
                                format!(" {}   /   TURN {} ", r.label, if r.requested { "OFF" } else { "ON" })
                            });
                            &touch
                        }
                        None => "",
                    },
                    _ if s.point().is_some_and(|p| s.panel_at(p.0, p.1).is_some_and(|q| q.wide < 32.)) => "",
                    27 if s.point().is_some_and(|p| s.bot_panel(p.1).is_some()) => " TOUCH SETTING ",
                    27 if s.point().is_some_and(|p| s.depot_panel(p.1).is_some()) => {
                        use nominal::depot::{BUY, LESS, LIST, MORE, TABS};
                        let at = s.point().and_then(|p| s.depot_panel(p.1)).map_or((0., 0.), |d| d.1);
                        let row = at.1.max(0.) as usize;
                        let line = row.checked_sub(LIST.0).map(|r| r / LIST.1);
                        match line {
                            _ if row < TABS.0 && s.bots.orders.stock => " STOP CRAFTING ORDERS ",
                            _ if row < TABS.0 => " ALLOW CRAFTING ORDERS ",
                            _ if row >= BUY && s.shop_beside() => " BUY WHAT IS SHORT ",
                            Some(n) if row < BUY && s.depot_list().nth(n).is_some() => match at.0 {
                                u if u >= MORE as f32 => " KEEP MORE ",
                                u if u >= LESS as f32 => " KEEP FEWER ",
                                _ => " WHERE IS IT ",
                            },
                            _ => " TOUCH SCREEN ",
                        }
                    }
                    27 => " TOUCH VALVE ",
                    18 if s.focus() == Some(Role::Arm) => " TAKE ARM ",
                    18 if s.focus() == Some(Role::Drone) => " TAKE DRONES ",
                    18 if s.on_station() => " TAKE WEAPONS ",
                    18 => " TAKE GUN ",
                    20 => {
                        if grid.tripped {
                            " RESET MAIN "
                        } else {
                            " OPEN MAIN "
                        }
                    }
                    _ => match s.focus() {
                        Some(Role::Bridge) => " TAKE HELM ",
                        Some(Role::Nav) => " TAKE SENSORS ",
                        Some(Role::Arm) => " TAKE ARM ",
                        Some(Role::Drone) => " TAKE DRONES ",
                        Some(Role::Weapons) => " TAKE WEAPONS ",
                        _ => "",
                    },
                };
                match label.strip_prefix(" TAKE ") {
                    Some(what) => h.center(51, 3, &format!(" F   TAKE {what}")),
                    None => h.center(51, 3, label),
                }
            }
            if let Some((state, act)) = s.service_text() {
                h.center(46, 4, &format!(" {state} "));
                if let Some(act) = act {
                    h.center(44, 3, &format!(" R   {act} "));
                }
            }
            if let Some(p) = s.pressure().filter(|_| s.bay().is_some()) {
                let low = p < 0.15;
                h.line(2, 51, if low { 2 } else { 4 }, &format!(" AIR {p:.2} ATM   {} % ", s.air_share(p)));
            }
            if s.synth() {
                let (left, all) = (s.crew.charge, nominal::locker::CHARGE);
                let filling = s.powered();
                if left < all || !filling {
                    let t = left.ceil() as u32;
                    let style = if filling { 3 } else if left <= nominal::locker::RESERVE { 2 } else { 4 };
                    let more = if filling { "  CHARGING " } else { "" };
                    h.line(2, 47, style, &format!(" BATTERY {}:{:02} {more}", t / 60, t % 60));
                }
            } else if s.crew.suited {
                let t = s.crew.tank.ceil() as u32;
                let low = s.crew.tank <= nominal::locker::RESERVE;
                let filling = s.at_oxygen() && s.crew.tank < nominal::locker::TANK;
                let cut = s.near_oxygen().is_some_and(|p| s.hose_cut(p));
                let more = match (filling, cut) {
                    (true, _) => "  FILLING ",
                    (_, true) => "  STATION PIPE CUT ",
                    _ => "",
                };
                let text = format!(" SUIT OXYGEN {}:{:02} {more}", t / 60, t % 60);
                let style = match (low, filling) {
                    (_, true) => 3,
                    (true, _) => 2,
                    _ => 4,
                };
                h.line(2, 47, style, &text);
            }
            let pull = s.spin_pull();
            if pull > 0.03 {
                h.line(
                    76,
                    51,
                    if pull > 0.7 { 2 } else { 4 },
                    &if s.gravity().is_some() {
                        format!(" GRAVITY {pull:.1} G ")
                    } else {
                        format!(" SPIN {pull:.1} G ")
                    },
                );
            }
            let lost = s.aimed_doorway().filter(|h| s.hatches[*h].dead);
            if let Some(i) = lost.or(s.near_hatch()) {
                let hatch = &s.hatches[i];
                let act = if hatch.closing { "OPEN" } else { "CLOSE" };
                if s.crew.sealing.is_some() {
                } else if hatch.sealed() {
                    h.center(h.spot(), 5, " G   TAKE DOWN THE DOOR SEAL ")
                } else if hatch.dead {
                    let ready = s.back.is_some_and(|p| p.spec().seal);
                    let text = match ready && s.aimed_doorway().is_some() {
                        true => " 4   BOARD UP THE DOORWAY ",
                        false => " DOOR LOST   /   A DOOR SEAL CLOSES IT ",
                    };
                    h.center(h.spot(), 5, text)
                } else if s.barred(i) {
                    h.center(h.spot(), 5, " LOCKED ")
                } else if hatch.outer {
                    h.center(h.spot(), 2, &format!(" G   {act} OUTER HATCH "))
                } else {
                    h.center(h.spot(), 4, &format!(" G   {act} HATCH "))
                }
            }
        }
        Mode::Console(Role::Weapons) if s.guiding().is_some() => {
            let arm = nominal::tune::TORPEDO_ARM.get();
            let motor = nominal::tune::TORPEDO_MOTOR.get();
            let t = s.guiding().unwrap();
            h.center(2, 3, " TV LINK ");
            let range = s.subject().map_or(String::new(), |o| {
                format!(
                    "{} {:.0} M    ",
                    s.other_name(),
                    o.flight.pos.distance(t.pos)
                )
            });
            let state = if t.age < arm {
                "ARMING"
            } else if t.age > motor {
                "MOTOR OUT"
            } else {
                "ARMED"
            };
            let motor = (motor - t.age).max(0.);
            h.center(
                51,
                if t.age < arm { 2 } else { 3 },
                &format!(" {range}{state}    MOTOR {motor:4.1} S "),
            );
            h.center(
                53,
                4,
                " MOUSE STEERS    CLICK DETONATES    RIGHT CLICK LETS GO    F LEAVES ",
            );
        }
        Mode::Console(Role::Weapons) if gun.is_some_and(|g| g.tube()) => {
            let g = gun.unwrap();
            let left = grid.pods[g.pod].rounds;
            let more = s.reserve(g.pod).count();
            h.center(
                53,
                3,
                &format!(" TORPEDOES  {left:.0} + {more}    CLICK LAUNCHES    F RELEASE "),
            );
            h.center(
                50,
                2,
                if !fed {
                    " OFFLINE "
                } else if left < 1. {
                    dry
                } else if g.cooldown > 0. {
                    " NEXT TUBE "
                } else {
                    " READY "
                },
            );
        }
        Mode::Console(Role::Weapons) => {
            let Some(g) = gun else { return h };
            let pod = &grid.pods[g.pod];
            let left = pod.rounds;
            let more = s.reserve(g.pod).count();
            let (hot, bus) = (pod.temp, grid.load);
            let line = match g.kind {
                System::Beam => {
                    let packs: f32 = grid.pods.iter().map(|p| p.charge).sum();
                    format!(" BEAM  30 M    {hot:.0} C    BUS {bus:02.0} MW    PACKS {packs:.0} MJ    HOLD TO CUT    F RELEASE ")
                }
                System::Pulse => {
                    let packs: f32 = grid.pods.iter().map(|p| p.charge).sum();
                    let far = nominal::tune::PULSE_REACH.get() * 0.05;
                    format!(" PULSE  {far:.0} M    {hot:.0} C    BUS {bus:02.0} MW    PACKS {packs:.0} MJ    HOLD TO FIRE    F RELEASE ")
                }
                System::Artillery | System::Fragcannon => format!(
                    " {} {left:.0}    CASES {more}    {:04.1} S    F RELEASE ",
                    g.kind.ammo().unwrap(),
                    g.cooldown
                ),
                System::Chaingun | System::Autocannon => {
                    format!(" SHELLS {left:3.0}    CASES {more}    {hot:.0} C    HOLD TO FIRE    F RELEASE ")
                }
                _ => format!(
                    " SLUGS {left:.0}    CASES {more}    {:04.1} S    BUS {bus:02.0} MW    F RELEASE ",
                    g.cooldown
                ),
            };
            h.center(53, 3, &line);
            h.center(
                50,
                2,
                if !fed {
                    " OFFLINE "
                } else if g.kind.ammo().is_some() && left < 1. {
                    if pod.loading > 0. {
                        " LOADING "
                    } else {
                        dry
                    }
                } else if g.automatic() {
                    if g.pulse > 0. {
                        " FIRING "
                    } else {
                        " READY "
                    }
                } else if g.pulse > 0. {
                    " DISCHARGE "
                } else if g.cooldown > 0. {
                    " CYCLING "
                } else {
                    " READY "
                },
            );
        }
        Mode::Console(Role::Drone) => drone(&mut h, s),
        Mode::Console(Role::Passenger) => {
            h.center(
                53,
                4,
                " STRAPPED IN   /   LOOK AT A SCREEN TO CHANGE IT   /   F   GET UP ",
            );
            if s.aimed_screen().is_some() {
                screen_keys(&mut h, s, true);
            }
        }
        Mode::Console(Role::Arm) => {
            h.center(
                53,
                4,
                " WASD SPACE C  MOVE   MOUSE, Q E  TURN   CLICK  GRAB, LET GO   1-6 CAMERA   F LEAVE ",
            );
            let hold = s.arm.as_ref().and_then(|a| a.hold);
            let text = if !s.arm_live() {
                Some((2, " ARM OFFLINE ".to_owned()))
            } else if let Some(x) = hold {
                Some((3, format!(" HOLDING   {} ", s.held_name(x.what))))
            } else {
                let what = s.in_grasp();
                what.map(|w| (3, format!(" GRAB   {} ", s.held_name(w))))
            };
            if let Some((style, text)) = text {
                h.center(50, style, &text);
            }
            if s.arm_live() && s.arm.as_ref().is_some_and(|a| a.stretched) {
                h.center(48, 2, " FULL REACH   /   FLY THE SHIP CLOSER ");
            }
        }
        // The whole window is its screen. See chart.rs.
        Mode::Console(Role::Nav) => {
            let text = s.aimed_handle().map(|w| match w.work {
                nominal::switches::Work::Sensor(b) => b.does(),
                _ => w.label.to_owned(),
            });
            if let Some(text) = text {
                h.center(50, 3, &format!(" {text} "));
            }
            h.center(53, 4, " ALT BACK TO THE SCREEN   CLICK KEYS AND SWITCHES   F LEAVE ");
        }
        _ => {
            let locked = s.locked().filter(|_| s.sensing());
            let over = locked.map_or("THE STARS", |b| b.name);
            let speed = s.slip().length();
            let glass = on_glass(s);
            // The lock has its name on the screen already.
            let over = if glass && locked.is_some() { "TARGET" } else { over };
            let speed = format!("{speed:.1} M/S OVER {over}   {:.1} DEG/S", f.omega.length().to_degrees());
            let x = if locked.is_some() { "MATCH" } else { "STOP" };
            let t = match (s.sighted(), s.lock) {
                (Some(b), l) if l != Some(b.target) => "LOCK ON",
                (_, Some(_)) => "UNLOCK",
                _ => "LOCK ON",
            };
            for (at, text) in crate::outline::hoops(s).1 {
                if let Some((p, _)) = crate::radar::spot(s, at) {
                    let at = glam::Vec2::new((p.x * 9. / 16. + 1.) * 50., (p.y + 1.) * 28.);
                    h.tags.push(Tag { at, style: 1, text, kind: Kind::Hoop });
                }
            }
            if s.looking() {
                let text = if let Some(w) = s.aimed_handle() {
                    let [on, off] = w.words();
                    format!(" {}   /   TURN {} ", &w.label[2..], if w.on { off } else { on })
                } else if let Some(k) = s.aimed_picture() {
                    format!(" WATCH CAMERA {} ", k + 1)
                } else if let Some(b) = s.aimed_contact() {
                    let act = if s.lock == Some(b.target) { "LET GO OF" } else { "LOCK ONTO" };
                    format!(" {act} {} ", b.name)
                } else {
                    String::new()
                };
                h.center(50, 3, &text);
                h.center(53, 4, " ALT BACK TO STEERING   CLICK SHIPS, SCREENS AND SWITCHES   F LEAVE ");
            } else {
                h.center(
                    53,
                    4,
                    &match glass {
                        // The rest is written on the switches.
                        true => " 1-6 CAMERA   WHEEL, SHIFT  ZOOM   ALT LOOK AND USE SWITCHES   F LEAVE ".to_owned(),
                        false => format!(" 1-6 CAMERA   X {x}   T {t}   H FACE   Z DAMPING   R FREE SPIN   N PATH   ALT LOOK   F LEAVE "),
                    },
                );
            }
            let modes = [
                (f.free, "FREE SPIN"),
                (f.damp, "DRIFT DAMPING"),
                (s.follow, "FACING TARGET"),
                (!s.sensing(), "GUIDANCE OFFLINE"),
            ];
            let on: Vec<_> = modes.iter().filter(|m| m.0).map(|m| m.1).collect();
            let on = on.join("   /   ");
            if glass {
                instruments(&mut h, s, speed, on);
            } else {
                h.center(46, 3, &format!(" {speed} "));
                if !on.is_empty() {
                    h.center(44, 2, &format!(" {on} "));
                }
                lock_line(&mut h, s);
            }
        }
    }
    if on_glass(s) {
        // It is on the screen.
    } else if s.zoom > 1. || s.power > 1.02 {
        h.line(88, 4, 3, &format!(" {:4.1}X ", s.power));
    } else if matches!(
        s.mode,
        Mode::Console(Role::Bridge | Role::Weapons | Role::Drone)
    ) {
        h.line(77, 4, 4, " WHEEL, SHIFT  ZOOM ");
    }
    if s.mode == Mode::Console(Role::Weapons) && s.on_screens() {
        let n = s.armament().count();
        if n > 1 {
            h.line(77, 2, 4, &format!(" 1-{n}  PICK A WEAPON "));
        } else if n == 0 {
            h.center(
                50,
                2,
                " NO WEAPONS   /   MOUNT SOME ON THE HULL AT THE YARD ",
            );
        }
    }
    // Of the lock they are in, or whose switch they look at from outside.
    let near = match s.mode {
        Mode::Console(Role::Drone) => s.my_bay(),
        _ => s.aimed_switch().or_else(|| s.bay()),
    };
    if let Some((phase, left, done)) = near.and_then(|i| s.airlock(i)) {
        use nominal::airlock::Phase;
        let text = match phase {
            Phase::Emptying => Some("PUMPING AIR OUT"),
            Phase::Filling => Some("LETTING AIR IN"),
            _ => None,
        };
        if let Some(text) = text {
            h.bar(text, done, Some(left));
        }
    }
    if let Some((t, _)) = s.crew.changing {
        let all = nominal::locker::CHANGE;
        let what = if s.crew.suited { "TAKING THE SUIT OFF" } else { "PUTTING THE SUIT ON" };
        h.bar(what, t / all, Some(all - t));
    }
    if let Some(w) = s.crew.sealing {
        let what = if w.down { "TAKING DOWN THE SEAL" } else { "SEALING THE DOORWAY" };
        let all = nominal::seal::TIME;
        h.bar(what, w.t / all, Some(all - w.t));
    }
    if let Some(left) = s.crew.left() {
        let what = if s.synth() {
            if s.crew.charge > 0. { "STARTING UP" } else { "NO POWER" }
        } else if s.breathable() || s.crew.suited && s.crew.tank > 0. {
            "CATCHING YOUR BREATH"
        } else {
            "NO AIR"
        };
        h.center(10, 2, &format!(" {what}   /   {left:.0} S LEFT "));
    }
    if let Some(why) = s.alarm().filter(|_| s.bay().is_some()) {
        h.center(
            8,
            2,
            &format!(" ALARM   /   LIFE SUPPORT DOWN   /   {why} "),
        );
    }
    if s.coasting() {
        h.center(47, 4, " COASTING   /   ANY MOVE KEY OR X TO STOP ");
    } else if s.braced() {
        h.center(47, 4, " SPACE   PUSH OFF THE WAY YOU LOOK ");
    }
    people(&mut h, s);
    let called = radio(&mut h, s);
    track(&mut h, s);
    body(&mut h, s);
    if s.remaining > 0. {
        // Out of the way of what somebody says.
        let row = match s.talk.is_some() || called {
            true => 24,
            // Below the glass of the helm.
            false if on_glass(s) => 46,
            false => 42,
        };
        h.center(row, 2, &format!(" {} ", s.message))
    }
    h
}
/// How the person looking is doing, what is hurting them, and who is left to
/// fight.
fn body(h: &mut Hud, s: &Sim) {
    let c = &s.crew;
    let b = &c.health;
    // The panel of the task may take a line more than the letters do.
    let more = if crate::styles::styled() && !s.task_notes().is_empty() { 2 } else { 0 };
    let under = (8 + 2 * briefing(s).len() + more).max(12);
    if s.mode == Mode::Suit && c.mask > 0. {
        let t = c.mask.ceil() as u32;
        h.line(
            2,
            45,
            4,
            &format!(" EMERGENCY OXYGEN {}:{:02} ", t / 60, t % 60),
        );
    }
    // paint.rs shows how each part is.
    if let Some(p) = b.mending {
        h.line(2, under + 2, 3, &format!(" HEALING   /   {} ", p.name()));
    } else if b.open.contains(&true) {
        if s.timer % 0.6 < 0.4 {
            h.line(2, under + 2, 2, " HEAVY BLEEDING   /   USE A MEDKIT ");
        }
    } else if b.bleed > 0.0004 {
        h.line(2, under + 2, 2, " BLEEDING   /   USE A MEDKIT ");
    }
    let load = c.load;
    if load > 2. {
        let style = if load > nominal::body::STAND { 2 } else { 4 };
        h.line(80, 48, style, &format!(" {load:.1} G "));
    }
    let blink = s.timer % 0.8 < 0.55;
    let trouble = if c.lost {
        Some(format!("DEAD   /   {}", b.cause))
    } else if b.out() {
        Some("UNCONSCIOUS".to_owned())
    } else if b.bare {
        Some("OPEN SPACE   /   GET INTO A SUIT OR INTO AIR".to_owned())
    } else if b.burning {
        Some("BURNING".to_owned())
    } else if b.strain > 0.25 {
        Some("G FORCE   /   EASE OFF".to_owned())
    } else if b.hands() == 0 {
        Some("BOTH ARMS OUT OF ACTION".to_owned())
    } else {
        None
    };
    if let Some(text) = trouble.filter(|_| blink || c.lost) {
        h.center(12, 2, &format!(" {text} "));
    }
    if !s.fires.is_empty() {
        let n = s.fires.len();
        h.line(2, under, 2, &format!(" FIRE ABOARD   {n} "));
    }
    if s.trip().is_none() {
        let left: Vec<_> = s.fights().filter(|f| !f.won).collect();
        // The names help to tell them apart.
        let several = s.others().count() > 1;
        for (k, f) in left.iter().take(6).enumerate() {
            let own = s.vessel(f.slot).map_or(s.name, |o| s.name_for(o));
            let who = if several { own } else { "ENEMY" };
            let text = format!(" {who} CREW {} OF {} ", s.enemies_of(f.slot), f.crew);
            h.line(98 - text.len(), 16 + 2 * k, 2, &text);
        }
    }
}
/// What there is to change about oneself.
fn wardrobe(h: &mut Hud, s: &Sim) {
    h.line(6, 10, 3, " YOUR LOOK ");
    let now = s.mirror.map_or(0, |m| m.row);
    for (k, r) in s.look.unwrap_or_default().rows().into_iter().enumerate() {
        let on = k == now;
        h.line(6, 13 + 3 * k, if on { 3 } else { 4 }, &format!(" {:<8}", r.name));
        h.line(16, 13 + 3 * k, 3, &if on { format!(" < {} > ", r.all[r.now]) } else { format!("   {} ", r.all[r.now]) });
    }
    h.center(53, 4, " WASD   CHANGE       R   RANDOM       MOUSE   TURN       F   DONE ");
}
/// The names of people close by, who there is to talk to, and what they say.
fn people(h: &mut Hud, s: &Sim) {
    if s.mode != Mode::Suit || s.mirror.is_some() {
        return;
    }
    let talking = s.talk.map(|t| t.who);
    for f in s.foes.iter().filter(|f| f.person.slot == s.slot && f.able()) {
        let Some(name) = s.name_of(f).filter(|_| f.friend || s.peace_of(f.home)) else {
            continue;
        };
        let at = f.person.pos + glam::Vec3::Y * 9.;
        let eye = s.eye().0;
        let far = at.distance(eye);
        let to = (at - eye).normalize_or_zero();
        let clear = far < 260. && s.hull.pick_within(eye, to, far - 8.).is_none();
        if let Some((p, _)) = crate::radar::spot(s, at).filter(|_| clear) {
            let p = place(p);
            let shown = (1. ..99.).contains(&p.x) && (5. ..44.).contains(&p.y);
            if shown && talking != Some(f.person.id) {
                h.point(p, 4, name.to_owned());
            }
        }
    }
    let Some((name, text, answers)) = s.chatting() else {
        if let Some((_, name)) = s.aimed_person() {
            h.center(49, 4, &format!(" F   TALK TO {name} "));
        }
        return;
    };
    const WIDE: usize = 60;
    let lines = wrap(text, WIDE);
    let said = lines.into_iter().map(|l| (1, l));
    let answers = answers.iter().enumerate();
    let answers = answers.map(|(n, (text, _))| (4, format!("{}   {text}", n + 1)));
    let all: Vec<_> = std::iter::once((3, name.to_owned()))
        .chain(said)
        .chain(answers)
        .collect();
    // It grows up from the bottom.
    let top = 50usize.saturating_sub(2 * all.len());
    for (k, (style, text)) in all.iter().enumerate() {
        h.center(top + 2 * k, *style, &format!(" {text} "));
    }
    h.center(53, 4, " 1 TO 4   ANSWER       F   WALK AWAY ");
}
/// What is said on the radio once somebody has answered. Everyone hears it, but only
/// whoever sits at the sensors has the answers, on the screen there. True if it is shown.
fn radio(h: &mut Hud, s: &Sim) -> bool {
    if s.help || s.paused || s.trip().is_some() || s.mode == Mode::Console(Role::Nav) {
        return false;
    }
    // The screens of a desk have more along their lower edge. At the helm there is room
    // below the glass, for longer lines, and what is on the glass stays in view.
    let (low, wide, aside) = match s.on_screens() {
        _ if on_glass(s) => (53, 72, (52, 460.)),
        true => (40, 48, (40, 300.)),
        false => (46, 48, (46, 300.)),
    };
    h.caller = s.caller().filter(|_| s.chatting().is_none()).map(|_| aside);
    let call = s.caller().zip(s.heard());
    // They fill up letter by letter.
    let mut left = if call.is_some() { s.crawled() } else { usize::MAX };
    let all = match (call, s.word()) {
        (Some((who, (text, _))), _) => {
            let said = wrap(text, wide).into_iter().map(|l| (1, l));
            std::iter::once((3, format!("RADIO   /   {who}"))).chain(said).collect::<Vec<_>>()
        }
        // How something ended.
        (_, Some(w)) => {
            let mut all = vec![(if w.won { 3 } else { 2 }, w.head())];
            all.extend(wrap(&w.text, wide).into_iter().map(|l| (1, l)));
            all.extend(w.had.iter().map(|l| (4, l.clone())));
            all
        }
        _ => return false,
    };
    // Above whatever is said face to face, and otherwise above the keys.
    let end = match s.chatting() {
        Some((_, text, answers)) => 48usize.saturating_sub(2 * (1 + wrap(text, 60).len() + answers.len())),
        None => low,
    };
    let top = end.saturating_sub(2 * all.len());
    for (k, (style, text)) in all.iter().enumerate() {
        let row = top + 2 * k;
        if k == 0 || left >= text.len() {
            h.center(row, *style, &format!(" {text} "));
        } else {
            match crate::styles::styled() {
                true => h.center(row, *style, &format!(" {text} ")),
                false => h.center(row, *style, &format!(" {:1$} ", &text[..left], text.len())),
            }
            h.said = Some((row, left));
            break;
        }
        if k > 0 {
            left -= text.len();
            left = left.saturating_sub(1);
        }
    }
    true
}
/// What there is to do, over several lines if it is long, and how far along it is.
fn briefing(s: &Sim) -> Vec<(u32, String)> {
    let task = s.task().into_iter().flat_map(|t| wrap(t, 48)).map(|l| (3, l));
    let notes = s.task_notes().into_iter().flat_map(|(n, l)| {
        let all = if l.len() > 48 { wrap(&l, 48) } else { vec![l] };
        all.into_iter().map(move |l| ([4, 1, 2][n as usize], l))
    });
    task.chain(notes).collect()
}
/// With a gap between the thousands.
fn grouped(n: f32) -> String {
    let all = format!("{:.0}", n.abs());
    let digits = all.chars().enumerate().flat_map(|(k, c)| (k > 0 && (all.len() - k) % 3 == 0).then_some(' ').into_iter().chain([c]));
    format!("{}{}", if n <= -0.5 { "-" } else { "" }, digits.collect::<String>())
}
/// What the job has brought in so far, and the way to and from it. True on the
/// way, when there is nothing else to do.
fn job(h: &mut Hud, s: &Sim) -> bool {
    use nominal::station::{Dock, Leg, Place};
    let Some(j) = &s.job else { return false };
    if s.help || s.paused {
        return false;
    }
    if let Some(t) = s.trip() {
        let to = s.bound_for();
        match t.leg {
            Leg::Spool => {
                let left = s.leaves_in().unwrap_or(0.).ceil().max(1.);
                h.center(22, 3, &format!(" LEAVING FOR {to} IN {left:.0} "));
                h.center(24, 4, " STAY IN YOUR SEATS   /   F CALLS IT OFF ");
                if s.jammed() {
                    h.center(29, 2, " THEY ARE JAMMING YOUR DRIVE   /   SHOOT BACK OR HOLD OUT ");
                }
                if let Some(title) = s.spoils() {
                    h.center(27, 2, &format!(" {title} FAILS IF YOU LEAVE NOW "));
                }
            }
            Leg::Burn if t.pass.is_some() => {
                h.center(22, 3, &format!(" ENTERING THE WORMHOLE   /   {:.0} M/S ", s.trip_speed()));
            }
            Leg::Brake if t.pass.is_some() && s.in_wormhole().is_some() => {
                h.center(22, 3, &format!(" COMING OUT   /   {to} "));
            }
            Leg::Burn => {
                let speed = s.trip_speed();
                h.center(22, 3, &format!(" MAIN BURN   /   {speed:.0} M/S "));
            }
            Leg::Transit => {
                // One dark card over everything.
                for y in 0..56 {
                    h.line(0, y, 7, &" ".repeat(100));
                }
                h.center(24, 3, " IN TRANSIT ");
                h.center(27, 1, &format!(" TO {to} "));
                let n = (t.t * 8.) as usize % 24;
                let bar: String = (0..24).map(|k| if k == n { '>' } else { '-' }).collect();
                h.center(30, 4, &format!(" {bar} "));
            }
            Leg::Brake => {
                let (speed, left) = (s.trip_speed(), s.trip_left());
                h.center(22, 2, &format!(" BRAKING   /   {speed:.0} M/S "));
                h.center(24, 4, &format!(" {to}   {left:.0} M AHEAD "));
            }
        }
        return true;
    }
    let styled = crate::styles::styled();
    if styled {
        h.task = s.task().unwrap_or_default().to_string();
        h.notes = briefing(s).into_iter().filter(|l| l.0 != 3).collect();
    } else {
        for (k, (style, l)) in briefing(s).iter().enumerate() {
            h.line(2, 8 + 2 * k, *style, &format!(" {l} "));
        }
    }
    if let Some(who) = s.caller().filter(|_| s.call().is_some_and(|c| !c.open)) {
        if s.timer % 0.8 < 0.55 && s.mode != Mode::Console(Role::Nav) {
            let row = match s.word() {
                Some(_) => 22,
                None if on_glass(s) => 44,
                None => 39,
            };
            h.center(row, 2, &format!(" CALL FROM {who}   /   ANSWER AT THE SENSORS "));
        }
    }
    for (name, at) in s.signs() {
        let range = at.distance(s.pos) * 0.05;
        if let Some((p, _)) = crate::radar::spot(s, at) {
            let text = format!("{name} {range:.0} M");
            let at = place(p);
            if (1. ..99.).contains(&at.x) && (10. ..40.).contains(&at.y) {
                h.point(at, 4, text);
            }
        }
    }
    // The exit, for the pilot, and the berth, for anyone outside as well.
    let looking =
        s.mode == Mode::Console(Role::Bridge) || s.mode == Mode::Suit && s.bay().is_none();
    if looking {
        for b in s.contacts() {
            use nominal::track::Target;
            // The exit is only on the screens.
            if b.target == Target::Berth || b.target == Target::Gate && (s.on_screens() || s.leaves_through()) {
                mark(h, s, b.name, b.pos, s.lock == Some(b.target));
            }
        }
    }
    if s.slot == 0 && s.bay().is_some() {
        let far = s.flight.pos.distance(j.gate);
        let through = s.leaves_through();
        if if through { s.at_wormhole() } else { far < 45. } {
            match s.departure() {
                Err(why) => h.center(20, 2, &format!(" EXIT   /   {why} ")),
                Ok(()) if through => h.center(20, 3, " WORMHOLE   /   HOLD ON "),
                Ok(()) => h.center(20, 3, " EXIT   /   FLY TO THE MARK "),
            }
        } else if j.place == Place::Station && s.goal().is_none() {
            let far = s.flight.pos.distance(j.berth.0);
            if s.mode == Mode::Console(Role::Bridge) && far < 120. {
                h.center(20, 4, " THE CLAMPS TAKE OVER CLOSE TO YOUR BERTH ");
            }
        } else if j.dock == Dock::Held && j.place == Place::Station {
            if s.mode == Mode::Console(Role::Bridge) {
                h.center(20, 4, " DOCKED   /   FLY FORWARD TO LEAVE ");
            }
        }
    }
    let (tonnes, value) = s.takings();
    let share = tonnes / j.tonnes.max(0.1) * 100.;
    let text = match j.place {
        Place::Wreck if s.at_depot() => {
            let h = s.haul().unwrap();
            let all = h.crates.len();
            match h.unloading {
                true => format!(" DELIVERED {} OF {all}   {:.0} CR ", h.paid.len(), h.earned),
                false => format!(" LOADED {} OF {all} CONTAINERS ", s.stowed()),
            }
        }
        Place::Wreck if s.mining_here() => {
            match nominal::asteroid::present(&j.metals).first() {
                Some(&k) => {
                    // A little of something is not rounded to a whole tonne.
                    let fine = if j.metals[k] < 10. { 1 } else { 0 };
                    let (name, all) = (nominal::asteroid::ORES[k].name, j.metals[k]);
                    // What is aboard is then under the task, next to what that takes.
                    match s.counted() == Some(k) {
                        true => format!(" {all:.fine$} T OF {name} IN ALL   {value:.0} CR "),
                        false => format!(" {name} ABOARD {:.1} OF {all:.fine$} T   {value:.0} CR ", s.ore_in_hand(k).0),
                    }
                }
                None => format!(" ONLY ROCK   /   ABOARD {tonnes:.1} T   {value:.0} CR "),
            }
        }
        Place::Wreck => format!(" ABOARD {tonnes:.1} T   {share:.0} %   {value:.0} CR "),
        Place::Station => format!(" ABOARD {tonnes:.1} T   {value:.0} CR "),
    };
    let toll = j.run.toll();
    if styled {
        let mut rows = vec![("CREDITS", grouped(j.bank), true), ("TOLL", grouped(toll), false)];
        if let (Place::Wreck, true, Some(haul)) = (j.place, s.at_depot(), s.haul()) {
            let all = haul.crates.len();
            match haul.unloading {
                true => rows.extend([("DELIVERED", format!("{} OF {all}", haul.paid.len()), false), ("EARNED", grouped(haul.earned), false)]),
                false => rows.push(("LOADED", format!("{} OF {all}", s.stowed()), false)),
            }
        } else if j.place == Place::Wreck && s.mining_here() {
            rows.push(match nominal::asteroid::present(&j.metals).first() {
                Some(&k) => {
                    let fine = if j.metals[k] < 10. { 1 } else { 0 };
                    let all = j.metals[k];
                    // What is aboard is then in the task, next to what that takes.
                    let text = match s.counted() == Some(k) {
                        true => format!("{all:.fine$} T IN ALL"),
                        false => format!("{:.1} OF {all:.fine$} T", s.ore_in_hand(k).0),
                    };
                    (nominal::asteroid::ORES[k].name, text, false)
                }
                None => ("ASTEROID", "ONLY ROCK".into(), false),
            });
            if value > 0.5 {
                rows.push(("WORTH", grouped(value), false));
            }
        } else if tonnes > 0.05 {
            // Nothing aboard is nothing to tell.
            rows.push(("ABOARD", format!("{tonnes:.1} T"), false));
            if j.place == Place::Wreck {
                rows.push(("OF THE WRECK", format!("{share:.0} %"), false));
            }
            rows.push(("WORTH", grouped(value), false));
        }
        h.purse = (rows, j.bank / toll.max(1.));
    } else {
        h.line(98 - text.len(), 6, 3, &text);
        let text = format!(" {:.0} CR   TOLL {toll:.0} ", j.bank);
        h.line(98 - text.len(), 8, if j.bank >= toll { 3 } else { 4 }, &text);
    }
    let dead = s.crew.lost || s.mate.as_ref().is_some_and(|m| m.crew.lost);
    if dead && s.mate.is_some() {
        h.center(14, 2, " ONE OF YOU IS DEAD   /   BACK AT THE NEXT STATION ");
    }
    if s.mode == Mode::Suit {
        let (now, most) = s.hoppers();
        if most > 0. && s.in_hangar() {
            let text = format!(" COMPACTOR {now:.1} OF {most:.0} T ");
            h.line(98 - text.len(), 10, 4, &text);
            let (n, room) = s.penned();
            let text = format!(" STACKED {n} OF {room} ");
            h.line(98 - text.len(), 12, 4, &text);
        }
        // Clamped or not, only so many pieces can be about.
        let n = s.debris.bodies.len();
        let most = nominal::fracture::LIMIT;
        if n + 6 > most {
            let text = format!(" {n} OF {most} PIECES   /   STOW SOME ");
            h.line(98 - text.len(), 14, 2, &text);
        }
    }
    if let Some((f, works)) = s.aimed_find() {
        let text = if works {
            format!(" {}   {:.0} CR WHOLE ", f.name, f.price)
        } else {
            format!(" {}   RUINED ", f.name)
        };
        let row = if s.mode == Mode::Suit { 46 } else { 47 };
        h.center(row, if works { 3 } else { 5 }, &text);
    }
    if let Some(k) = s.aimed_ore() {
        let row = if s.mode == Mode::Suit { 46 } else { 47 };
        let o = &nominal::asteroid::ORES[k];
        h.center(row, 3, &format!(" {}   {:.0} CR A TONNE ", o.name, o.pay));
    }
    if s.mode == Mode::Console(Role::Bridge) && s.goal().is_some() {
        // Over the keys, clear of the switches and the first of the small screens.
        h.line(2, 51, 4, " J   LOCK ONTO THE EXIT ");
    }
    false
}
/// How a run ended. True once it has.
fn ending(h: &mut Hud, s: &Sim) -> bool {
    use nominal::journey::End;
    let Some((run, end)) = s.run().and_then(|r| Some((r, r.over?))) else {
        return false;
    };
    let (style, title) = match end {
        End::Won => (3, " YOU MADE IT TO THE END OF THE LINE "),
        End::Died => (2, " NOBODY IS LEFT ALIVE   /   THE RUN IS OVER "),
        End::Sunk => (2, " YOUR SHIP IS LOST   /   THE RUN IS OVER "),
    };
    h.center(22, style, title);
    let (jobs, warps) = (run.jobs, run.systems[run.here].depth);
    let bank = s.job.as_ref().map_or(0., |j| j.bank);
    h.center(26, 1, &format!(" WARPS {warps}      PLACES VISITED {jobs}      CREDITS LEFT {bank:.0} "));
    let next = if s.mate.is_some() { " F2 TWICE ENDS THE SHIFT. THE HOST BEGINS THE NEXT RUN WITH ENTER " } else { " F2 TWICE TO PICK A SHIP AND BEGIN AGAIN " };
    h.center(30, 4, next);
    true
}
/// What a contract is about and what it pays, in two lines.
pub fn terms(c: &nominal::station::Contract) -> [String; 2] {
    if c.bounty > 0. {
        let gold = match c.loot > 0. {
            true => format!("  HER GOLD {:8.0} CR", c.loot),
            false => format!("  HER PARTS {:7.0} CR", c.value),
        };
        [format!("  THE CREW {:8.0} CR", c.bounty), gold]
    } else if c.freight > 0 {
        [
            format!("  {} CONTAINERS. ARM OR DRONE", c.freight),
            format!("  ALL DELIVERED {:9.0} CR", c.value),
        ]
    } else if c.rock() {
        match nominal::asteroid::present(&c.metals).first() {
            Some(&k) => [
                format!("  ABOUT {:.0} T OF {}", c.metals[k], nominal::asteroid::ORES[k].name),
                format!("  IF YOU GET IT ALL {:7.0} CR", c.value),
            ],
            None => ["  NOTHING IN IT TO SELL".into(), "  SMALL ONES AROUND IT MAY BE".into()],
        }
    } else {
        [
            format!("  PARTS THAT MAY WORK  {:7}", c.parts),
            format!("  IF ALL OF THEM DO {:7.0} CR", c.value),
        ]
    }
}
/// The screens of the station, in place of those of a ship.
fn station(h: &mut Hud, s: &Sim) {
    use nominal::station::{Post, BOARD};
    let Some(j) = s.job.as_ref().filter(|_| s.on_station_deck()) else {
        return;
    };
    for id in [0, 2, 3, 4] {
        for row in 0..24 {
            h.screen(id, row, 1, "");
        }
    }
    h.screen(2, 0, 3, " CONTRACTS     /   TOUCH ONE");
    // A table does not fit into the letters of the screen. See paint.rs.
    if crate::styles::styled() {
        h.deals = j.offers.iter().map(|p| Deal::new(s, p)).collect();
    }
    for (k, post) in j.offers.iter().enumerate().filter(|_| !crate::styles::styled()) {
        let row = BOARD.0 + k * BOARD.1;
        let (mine, title, lines, style) = match post {
            Post::Job(c) => (j.run.find(c).is_some(), c.title(), terms(c), if c.bounty > 0. { 5 } else { 4 }),
            Post::Task(n) => {
                let q = &nominal::quest::quests()[*n];
                let who = match q.start.faction.as_str() {
                    "" => "PAYS".into(),
                    f => format!("{f} PAYS"),
                };
                let lines = [format!("  {}", q.start.brief), format!("  {who} {:>1$.0} CR", q.pays(), 26usize.saturating_sub(who.len()))];
                (s.task_of(*n).is_some(), q.title.clone(), lines, 4)
            }
        };
        let (mark, style) = if mine { (">>", 3) } else { (" ", style) };
        h.screen(2, row, style, &format!("{mark}{title}"));
        for (n, l) in lines.iter().enumerate() {
            h.screen(2, row + 1 + n, 1, l);
        }
    }
    let row = BOARD.0 + nominal::station::OFFERS * BOARD.1 + 1;
    if let Some(to) = s.gate_ahead() {
        h.screen(2, row, if j.run.warp { 3 } else { 4 }, &format!(" WARP TO {}", j.run.systems[to].name));
        let toll = j.run.toll();
        let short = j.bank < toll;
        h.screen(2, row + 1, if short { 5 } else { 1 }, &format!("  THE TOLL {toll:8.0} CR"));
        h.screen(2, row + 2, if short { 5 } else { 1 }, &format!("  YOU HAVE {:8.0} CR", j.bank));
    }
    h.screen(2, 22, 1, " TAKE ANY. THEY GO ON YOUR MAP.");
    shop(h, s, j.bank);
    h.screen(0, 0, 3, " SHIPYARD      /    BERTH 1");
    let (parts, mass) = s.other.as_ref().map_or((0, 0.), |o| {
        let n = o.design.as_ref().map_or(0, |d| d.modules().count());
        (n, o.mass)
    });
    h.screen(0, 2, 1, &format!(" YOUR SHIP  {parts} PARTS  {mass:.0} T"));
    match s.berthed() {
        Ok(()) => {
            h.screen(0, 4, 4, " TOUCH TO REBUILD YOUR SHIP");
            h.screen(0, 5, 4, " OR TRADE HER IN");
        }
        Err(why) => h.screen(0, 4, 5, &format!(" {why}")),
    }
    if let Some(d) = s.home().0 {
        h.screen(0, 7, 1, " REPAIRS, FUEL AND SUPPLIES");
        h.screen(0, 8, 1, &format!(" FOR HER AS SHE IS {:.0} CR", s.quote(d).total()));
        h.screen(0, 10, 1, " NEW PARTS COST THEIR PRICE.");
        h.screen(0, 11, 1, " OLD ONES PAY A SHARE OF IT.");
        let spares = s.spares();
        h.screen(0, 13, 1, " PARTS YOU SALVAGED ARE FREE.");
        if spares.is_empty() {
            h.screen(0, 14, 1, " LEAVE THEM IN THE BAY UPSTAIRS");
        }
        for (row, (id, n)) in spares.iter().take(6).enumerate() {
            let name = nominal::modules::find(id).map_or("", |m| m.name);
            h.screen(0, 14 + row, 3, &format!(" {n} X {name:.24}"));
        }
    }
    h.screen(3, 0, 3, " SCRAP BUYER");
    let (tonnes, value) = s.on_offer();
    h.screen(3, 2, 1, &format!(" IN THE BAY  {tonnes:15.1} T"));
    h.screen(3, 3, 1, &format!(" WE PAY      {value:14.0} CR"));
    let (style, text) = match tonnes > 0. {
        true => (3, " TOUCH TO SELL IT ALL"),
        false => (5, " BRING YOUR SCRAP IN HERE"),
    };
    h.screen(3, 5, style, text);
    h.screen(3, 7, 1, &format!(" YOUR ACCOUNT{:14.0} CR", j.bank));
    let Some(r) = &j.report else {
        h.screen(3, 10, 1, " THROW CUBES IN, OR BRING A");
        h.screen(3, 11, 1, " LOAD ON THE CART. SET LARGE");
        h.screen(3, 12, 1, " PIECES DOWN ON THE DECK.");
        return;
    };
    h.screen(3, 9, 4, " LAST SALE");
    let mut row = 10;
    let mut line = |h: &mut Hud, style, name: &str, cr: f32| {
        if row < 23 {
            h.screen(3, row, style, &format!(" {name:19.19}{cr:8.0} CR"));
            row += 1;
        }
    };
    let found = nominal::asteroid::present(&r.metals);
    let scrap = r.tonnes - nominal::asteroid::tonnes(&r.metals) - r.rock;
    if scrap > 0.05 || found.is_empty() && r.rock <= 0. {
        line(h, 1, &format!("{scrap:.1} T SCRAP"), r.scrap);
    }
    for &k in &found {
        let (o, t) = (&nominal::asteroid::ORES[k], r.metals[k]);
        line(h, 4, &format!("{t:.2} T {}", o.name), t * o.pay);
    }
    if r.rock > 0. {
        line(h, 1, &format!("{:.1} T ROCK", r.rock), 0.);
    }
    // Always with room for the total.
    let most = 7.min(8 - found.len());
    for (name, n, paid) in r.parts.iter().take(most) {
        line(h, 1, &format!("{n} X {name}"), *paid);
    }
    if r.parts.len() > most {
        let rest = r.parts[most..].iter().map(|p| p.2).sum();
        line(h, 1, "OTHER PARTS", rest);
    }
    line(h, 3, "TOTAL", r.total);
    if r.buried > 0 {
        h.screen(3, 23, 5, &format!(" {} PAID A THIRD. CUT CLOSER", r.buried));
    }
}
/// The price list of the supply shop.
fn shop(h: &mut Hud, s: &Sim, bank: f32) {
    use nominal::shop::{LIST, TURN};
    h.screen(4, 0, 3, &format!(" SUPPLIES  /  YOU HAVE {bank:.0} CR"));
    for (n, (_, name, price, barred)) in s.price_list().enumerate() {
        let row = LIST.0 + n * LIST.1;
        if let Some(who) = barred {
            h.screen(4, row, 1, &format!(" {name:22.22}{:>8}", "LOCKED"));
            h.screen(4, row + 1, 1, &format!("   ASK THE {who}"));
            continue;
        }
        let style = if price <= bank { 4 } else { 1 };
        h.screen(4, row, style, &format!(" {name:22.22}{price:5.0} CR"));
        let text = if price <= bank {
            ""
        } else {
            "   NOT ENOUGH CREDITS"
        };
        h.screen(4, row + 1, if price <= bank { 4 } else { 1 }, text);
    }
    let page = s.job.as_ref().map_or(0, |j| j.page) + 1;
    let of = s.price_pages();
    h.screen(4, TURN, 3, &format!(" MORE  >        PAGE {page} OF {of}"));
    h.screen(4, TURN + 1, 3, "");
}
/// What is in the crate in view, and what R would take out.
fn take_out(h: &mut Hud, s: &Sim) {
    let Some(c) = s.aimed_crate().and_then(|at| s.crate_at(at)) else {
        return;
    };
    h.center(46, 4, &format!(" {} ", c.contents()));
    if let Some(i) = c.pack.last() {
        h.center(49, 4, &format!(" R   TAKE {} OUT ", i.spec().name));
    }
}
/// The panel of the repair bots. The rows to touch are in bots.rs.
fn bots(h: &mut Hud, s: &Sim) {
    use nominal::bots::{Task, ROWS};
    h.grid.resize(MOST, 0);
    let mut line = |row: usize, style: u32, text: &str| {
        for (k, c) in text.bytes().chain(std::iter::repeat(b' ')).take(32).enumerate() {
            h.grid[BOTS + 32 * row + k] = c as u32 + style * 256;
        }
    };
    let (b, o) = (&s.bots, s.bots.orders);
    line(0, 3, " 07   REPAIR BOTS");
    let (all, far) = b.damage();
    let (style, text) = match () {
        _ if b.deaf => (5, " OFFLINE  /  ROUTER DAMAGED".into()),
        _ if !s.bots_live(b.all[0].home) => (5, " NO POWER".into()),
        _ if all == 0 => match b.lack {
            Some(why) => (1, format!(" {why}")),
            None => {
                let stock = ["PLATES", "FOAM", "DOOR_SEAL"].map(|id| s.on_shelves(id));
                let style = if stock.contains(&0) { 5 } else { 1 };
                (style, format!(" {} PLATES  {} FOAM  {} SEALS", stock[0], stock[1], stock[2]))
            }
        },
        _ if far == all => (5, format!(" {far} SPOTS OUT OF REACH")),
        _ => (5, format!(" DAMAGE IN {all} SPOTS")),
    };
    line(1, style, &text);
    let on = |b: bool| if b { "ON" } else { "OFF" };
    let rows = [
        ("AUTO DEPLOY", on(o.auto).to_string(), o.auto),
        ("SEAL LEAKS", on(o.foam).into(), o.foam),
        ("WELD DAMAGE", on(o.weld).into(), o.weld),
        ("WIRES FIRST", on(o.wires).into(), o.wires),
        ("AIRLESS ROOMS", on(o.vacuum).into(), o.vacuum),
        ("KEEP ON SHELVES", format!("{} OF EACH", o.keep), o.keep > 0),
        ("CRAFT FOR DEPOT", if o.stock { "ALLOWED" } else { "OFF" }.into(), o.stock),
        ("STOCK SHELVES", if o.tidy { "BY LABEL" } else { "OFF" }.into(), o.tidy),
        ("RELOAD GUNS", on(o.arm).into(), o.arm),
    ];
    for (row, (name, text, lit)) in ROWS.into_iter().zip(rows) {
        line(row, if lit { 4 } else { 1 }, &format!(" {name:19}{text:>10}"));
    }
    let call = if o.auto || b.sent { " CALL THEM BACK" } else { " SEND THEM OUT" };
    line(ROWS[9], 3, call);
    for (k, bot) in b.all.iter().take(3).enumerate() {
        let load = match (bot.load, bot.percent()) {
            (Some(l), Some(n)) if l.spec().foam => format!("FOAM {n:3} %"),
            (Some(l), Some(n)) if l.spec().plate => format!("PLATE {n:3} %"),
            (Some(l), _) => l.spec().name.clone(),
            _ if bot.health < 0.95 => format!("HULL {:3.0} %", bot.health * 100.),
            _ => String::new(),
        };
        let (style, doing, load) = match bot.task {
            _ if bot.lost && bot.built > 0. => (5, "REBUILDING", format!("{:3.0} %", bot.built * 100.)),
            _ if bot.lost => (5, "DESTROYED", if b.scrap < nominal::bots::COST { "NEEDS SCRAP".into() } else { "NEXT".into() }),
            _ if s.ship.pods[bot.home].deaf => (4, "NO SIGNAL", load),
            Task::Docked => (1, bot.doing(), load),
            _ => (4, bot.doing(), load),
        };
        line(21 + k, style, &format!(" {}  {doing:13}{load:>13}", k + 1));
    }
}
/// What is aboard, and how much of it there should be. The places to touch are in depot.rs.
fn depot(h: &mut Hud, s: &Sim) {
    use nominal::depot::{Page, BUY, LESS, LEVEL, LIST, MORE, PAGES, TABS};
    h.grid.resize(MOST, 0);
    for c in &mut h.grid[DEPOT..DEPOT + 768] {
        *c = b' ' as u32 + 256;
    }
    // Text from a column up to another.
    let mut put = |row: usize, cols: std::ops::Range<usize>, style: u32, text: &str| {
        for (k, c) in cols.zip(text.bytes().chain(std::iter::repeat(b' '))) {
            h.grid[DEPOT + 32 * row + k] = c as u32 + style * 256;
        }
    };
    put(0, 0..32, 3, " 08   DEPOT");
    let pods = &s.ship.pods;
    if !pods.iter().any(|p| p.system == System::Depot && p.connected && p.terminal) {
        put(2, 0..32, 5, " NO LINK TO THE TRUNK");
        return;
    }
    let allowed = s.bots.orders.stock;
    put(1, 0..32, if allowed { 4 } else { 1 }, &format!(" CRAFTING ORDERS{:>15} ", if allowed { "ALLOWED" } else { "OFF" }));
    for (k, (page, name)) in PAGES.into_iter().enumerate() {
        let style = if page == s.depot.page { 3 } else { 4 };
        // Apart, or those that do not show would be one line.
        put(TABS.0, 8 * k..8 * k + 8, 0, "");
        put(TABS.0, 8 * k..8 * k + if k < 3 { 7 } else { 8 }, style, &format!(" {name}"));
    }
    if s.depot.page == Page::Metals {
        for (n, b) in s.bulk().iter().enumerate() {
            let row = LIST.0 + n * LIST.1;
            let what = if b.name == "PARTS" { "CRATE" } else { "CUBE" };
            let what = format!("{what}{}", if b.count == 1 { "" } else { "S" });
            put(row, 0..32, 4, &format!(" {:14}{:>13.1} T ", b.name, b.tonnes));
            put(row + 1, 0..32, 1, &format!("   {:3} {what:12}{:>9.0} CR ", b.count, b.value));
        }
    } else {
        for (n, kind) in s.depot_list().enumerate() {
            let row = LIST.0 + n * LIST.1;
            let (have, due, keep) = (s.in_stock(kind), s.on_order(kind), s.depot.keep[kind]);
            // Whole words, as far as there is room.
            let mut name = nominal::modules::catalog().items[kind].name.as_str();
            while name.len() >= LESS {
                name = name.rsplit_once(' ').map_or(&name[..LESS - 1], |n| n.0);
            }
            let style = if have + due < keep { 5 } else { 4 };
            put(row, 0..LESS, style, &format!(" {name}"));
            put(row + 1, 0..32, 1, &format!("   {:20}{:>5.0} CR", if due > 0 { format!("{have} + {due} DUE") } else { format!("{have} ABOARD") }, s.worth_of(kind)));
            // Enough of it, and in the slots that are labelled for it.
            let (slots, full) = s.labelled(kind);
            let (style, state) = match () {
                _ if have + due < keep && nominal::depot::cost(kind).is_some() && s.shop_beside() => (3, format!(" BUY {}", keep - have - due)),
                _ if have + due < keep => (5, format!("SHORT {}", keep - have - due)),
                _ if have < keep => (1, "ON ORDER".into()),
                _ if full < slots && full + s.carried(kind) >= slots => (4, format!("{} CARRIED", s.carried(kind))),
                _ if full < slots => (5, format!("SHELF {full}/{slots}")),
                _ if have == 0 => (1, "NONE".into()),
                _ => (4, "STOCKED".into()),
            };
            put(row + 1, 13..22, style, &state);
            put(row, LESS..LEVEL, 3, " - ");
            put(row, LEVEL..MORE, style, &if keep > 0 { format!(" MIN{keep:2}") } else { " ANY".into() });
            put(row, MORE..32, 3, " + ");
        }
    }
    let (short, bill) = s.shortage();
    let total = s.depot_total();
    put(BUY, 0..32, 1, &format!(" ALL ABOARD{total:>17.0} CR "));
    match short {
        0 => put(BUY + 1, 0..32, 4, " FULLY STOCKED"),
        n if s.shop_beside() => put(BUY + 1, 0..32, 3, &format!(" BUY {n} SHORT{bill:>15.0} CR ")),
        n => put(BUY + 1, 0..32, 5, &format!(" {n} SHORT{bill:>19.0} CR ")),
    }
}
/// The small screens on the arms of the crafter, the compactor and the refinery.
fn machines(h: &mut Hud, s: &Sim) {
    use nominal::{asteroid::{tonnes, ICE, METAL}, craft::State};
    const WIDE: usize = 16;
    h.grid.resize(MOST, 0);
    for c in &mut h.grid[CRAFT..REFINE + 768] {
        *c = b' ' as u32 + 256;
    }
    let mut put = |page: usize, row: usize, from: usize, style: u32, text: &str| {
        for (k, c) in text.bytes().take(WIDE - from).enumerate() {
            h.grid[page + 32 * row + from + k] = c as u32 + style * 256;
        }
    };
    // How far along or how full, over 14 letters.
    let bar = |share: f32| ((share * 14.).round() as usize).min(14);
    let r = s.recipe();
    let state = s.craft_state();
    let (style, text, done) = match state {
        State::Empty => (5, format!("NEEDS {}", if r.ore == ICE { "ICE" } else { "METAL" }), 0.),
        State::NoPower => (5, "NO POWER".into(), 0.),
        State::Full => (5, "CLEAR ITS TRAY".into(), 0.),
        State::Busy(t) => (4, format!("{:.0} S LEFT", t.ceil()), 1. - t / r.time),
    };
    put(CRAFT, 0, 0, 3, &format!(" {:15}", if s.ordered() { "FOR THE DEPOT" } else { "CRAFTER" }));
    put(CRAFT, 2, 0, 1, &format!(" {}", r.name));
    put(CRAFT, 3, 0, style, &format!(" {text:15}"));
    put(CRAFT, 4, 1, 7, &" ".repeat(14));
    put(CRAFT, 4, 1, 3, &" ".repeat(bar(done)));
    put(CRAFT, 6, 0, 1, &format!(" METAL {:>6.1} T", s.press.stock[METAL]));
    put(CRAFT, 7, 0, 1, &format!(" WATER {:>6.1} T", s.press.stock[ICE]));
    {
        use nominal::refine::State;
        let (now, most) = s.icebox();
        let (fuel, tanks) = (s.ship.fuel(), s.ship.tankage());
        let (style, text) = match s.refining() {
            State::NoPower => (5, "NO POWER".to_owned()),
            State::Empty => (5, "NEEDS ICE".into()),
            State::Full => (4, "TANKS FULL".into()),
            State::Runs(t) => (4, format!("{t:.1} T/MIN")),
        };
        put(REFINE, 0, 0, 3, " ICE REFINERY   ");
        put(REFINE, 2, 0, style, &format!(" {text:15}"));
        put(REFINE, 3, 0, 1, &format!(" ICE  {now:>4.1}/{most:.0} T"));
        put(REFINE, 4, 1, 7, &" ".repeat(14));
        put(REFINE, 4, 1, 3, &" ".repeat(bar(now / most.max(0.1))));
        put(REFINE, 6, 0, 1, &format!(" FUEL {fuel:>4.1}/{tanks:.0} T"));
        put(REFINE, 7, 1, 7, &" ".repeat(14));
        put(REFINE, 7, 1, 3, &" ".repeat(bar(fuel / tanks.max(0.1))));
    }
    let (now, most) = s.hoppers();
    put(PRESS, 0, 0, 3, " COMPACTOR      ");
    if most <= 0. {
        put(PRESS, 2, 0, 5, " NO LINK        ");
        return;
    }
    let full = now / most;
    put(PRESS, 2, 0, if full > 0.9 { 5 } else { 1 }, &format!(" {:15}", format!("{now:.1} OF {most:.0} T")));
    put(PRESS, 3, 1, 7, &" ".repeat(14));
    put(PRESS, 3, 1, 3, &" ".repeat(bar(full)));
    put(PRESS, 5, 0, 1, &format!(" SCRAP {:>6.1} T", s.press.scrap));
    put(PRESS, 6, 0, 1, &format!(" METAL {:>6.1} T", tonnes(&s.press.metals)));
    let (n, room) = s.penned();
    put(PRESS, 7, 0, 1, &format!(" PENS {:>8}", format!("{n}/{room}")));
}
/// The valve panel.
/// A bar for paint.rs to draw: full cells, tenths of the next one, and empty ones.
fn meter(wide: usize, part: f32) -> String {
    let tenths = (part.clamp(0., 1.) * wide as f32 * 10.).round() as usize;
    let mut out = "=".repeat(tenths / 10);
    if tenths % 10 > 0 {
        out += &(tenths % 10).to_string();
    }
    format!("{out:-<wide$}")
}
/// The screen at the reactor, but for the list of circuits.
fn reactor(h: &mut Hud, s: &Sim) {
    let grid = &s.ship;
    let main = if grid.tripped { "MAIN OFF" } else { "MAIN ON" };
    let (style, text) = advice(s);
    h.screen(1, FOOT, style, &format!(" {text}"));
    let (panels, listed) = (grid.panels(), s.listed());
    if nominal::crt::on() {
        for (k, t) in nominal::meter::tabs(panels.len()).into_iter().enumerate() {
            let name = match k {
                0 => "GRAPH".to_owned(),
                _ if panels.len() == 1 => "CIRCUITS".to_owned(),
                _ if t.len() < 8 => k.to_string(),
                _ => format!("PANEL {k}"),
            };
            let on = k == listed.map_or(0, |n| n + 1);
            h.cells(1, 23, t.start, if on { 3 } else { 4 }, &format!(" {name:<w$}", w = t.len() - 2));
        }
    }
    if grid.graphed() {
        h.screen(1, 0, 3, &format!(" 02   POWER USE   /   {main}"));
        h.screen(1, 1, 1, &format!(" LAST {SPAN} S"));
        let now = grid.drawn();
        for (k, (name, mw)) in KINDS.iter().zip(now).enumerate() {
            let (row, col) = (18 + k % 4, 1 + 16 * (k / 4));
            h.cells(1, row, col, KIND + k as u32, "#");
            h.cells(1, row, col + 1, 1, &format!(" {name}"));
            h.cells(1, row, col + 11, MIDDLE, &format!("{mw:4.1}"));
        }
        let past = grid.meter.past.iter().copied().collect();
        h.graph = Some(Graph { past, most: if grid.supply { grid.capacity } else { 0. } });
        return;
    }
    let title = listed.map_or(String::new(), |k| {
        let p = &panels[k];
        let name = if panels.len() == 1 { "CIRCUITS".to_owned() } else { format!("PANEL {}", k + 1) };
        format!("{name}  {} OF {} USED", p.rows.len(), p.slots)
    });
    h.screen(1, 0, 3, &format!(" 02   {title}"));
    let packs = || grid.pods.iter().filter(|p| p.spec.capacity > 0.);
    let (charge, room) = packs().fold((0., 0.), |a, p| (a.0 + p.charge, a.1 + p.spec.capacity));
    let reactors = || grid.pods.iter().filter(|p| p.system == System::Reactor);
    let hot = reactors().map(|p| p.temp).fold(0., f32::max);
    let down = reactors().any(|p| p.fault.is_some());
    let share = grid.load / grid.capacity.max(0.1);
    let mut all = vec![
        ("POWER", format!("{:.0}/{:.0} MW", grid.load, grid.capacity), share, grid.tripped || !grid.supply || share > 1.),
        ("BATTERY", format!("{charge:.0} MJ"), charge / room.max(0.1), charge < 0.15 * room),
    ];
    if s.design.is_some() {
        let text = if down { "SHUT DOWN".to_owned() } else { format!("{hot:.0} C") };
        all.insert(1, ("CORE", text, hot / HOT, down || hot > COOL));
    }
    for (k, (name, value, part, bad)) in all.into_iter().enumerate() {
        // Something has to stay empty between them.
        let (col, off) = ([1, 12, 22][k], bad as u32);
        h.cells(1, 1, col, MIDDLE, &format!("{name:^9}"));
        h.cells(1, 2, col, MIDDLE + off, &format!("{value:^9}"));
        if nominal::crt::on() {
            h.cells(1, 3, col, BAR + off, &format!("{} ", meter(8, part)));
        }
    }
}
/// Minutes and seconds that the fuel lasts.
fn lasts(tonnes: f32, burn: f32) -> String {
    let t = tonnes * 1000. / burn.max(1e-6);
    match t < 3600. {
        true => format!("{}:{:02}", t as u32 / 60, t as u32 % 60),
        false => "OVER 1 H".into(),
    }
}
/// The screen at an engine, but for its switches. The rest starts at `row`.
fn engine(h: &mut Hud, s: &Sim, mut row: usize) {
    let grid = &s.ship;
    let on = grid.live(Device::Propulsion);
    let state = match on {
        false => "OFF",
        _ if grid.rows().iter().any(|r| r.drive && r.starting) => "STARTING",
        _ if grid.live(Device::Boost) => "OVERDRIVE",
        _ => "ONLINE",
    };
    h.screen(2, 0, 3, &format!(" 03   ENGINE   /   {state}"));
    if s.design.is_none() {
        return;
    }
    let bars = nominal::crt::on();
    let (fuel, room) = (grid.fuel(), grid.tankage());
    let share = fuel / room.max(0.001);
    let (burn, full) = (grid.meter.burn, grid.full_burn());
    let (now, most) = (burn.iter().sum::<f32>(), full.iter().sum::<f32>());
    let low = share < 0.1;
    let left = format!("{:.0} % / {fuel:.1} OF {room:.0} T", share * 100.);
    // Something has to stay empty between them.
    for (col, wide, name, value, part, bad) in [
        (1, 20, "FUEL LEFT", left, share, low),
        (22, 9, "BURN", format!("{now:.1} KG/S"), now / most.max(0.1), false),
    ] {
        let off = bad as u32;
        h.cells(2, 1, col, MIDDLE, &format!("{name:^wide$}"));
        h.cells(2, 2, col, MIDDLE + off, &format!("{value:^wide$}"));
        if bars {
            h.cells(2, 3, col, BAR + off, &format!("{} ", meter(wide - 1, part)));
        }
    }
    // Only what goes into the engines and what they make, and not the rest of the ship.
    let engines = || grid.pods.iter().filter(|p| p.system == System::Engine);
    let taken: f32 = grid.circuits.iter().filter(|c| c.live && matches!(c.device, Device::Propulsion | Device::Boost)).map(|c| c.mw).sum();
    let made: f32 = engines().filter(|p| p.connected && p.running()).map(|p| p.spin * p.stats.get(Stat::Power)).sum();
    h.screen(2, row, 1, &format!(" {:16}{taken:10.1} MW", "POWER IN"));
    h.screen(2, row + 1, 1, &format!(" {:16}{made:10.1} MW", "POWER OUT"));
    row += 3;
    for (k, (name, color)) in BURNERS.iter().enumerate() {
        // Every ship has life support, but it has no most.
        if full[k] <= 0. && k < 3 {
            continue;
        }
        h.screen(2, row, if burn[k] >= 0.05 { 4 } else { DIM }, &format!(" {name:16}{:8.1} KG/S", burn[k]));
        if bars {
            h.cells(2, row, 12, KIND + *color as u32, &meter(6, burn[k] / full[k].max(1.)));
        }
        row += 1;
    }
    row += 1;
    let mut line = |style: u32, name: &str, value: String| {
        h.screen(2, row, style, &format!(" {name:16}{value:>13}"));
        row += 1;
    };
    line(1, "LASTS NOW", if now < 0.05 { "NO BURN".into() } else { lasts(fuel, now) });
    line(1, "AT FULL THRUST", if full[0] > 0. { lasts(fuel, full[0]) } else { "NO ENGINE".into() });
    let jump = s.jump_fuel();
    if jump > 0. {
        line(if jump > fuel { 2 } else { 1 }, "NEXT JUMP TAKES", format!("{jump:.1} T"));
    }
    let cut: f32 = grid.pods.iter().filter(|p| !p.connected && p.system != System::Reactor).map(|p| p.fuel).sum();
    let cut_off = format!("{cut:.1} T CUT OFF / MEND PIPES");
    let rows = grid.rows();
    let drive = rows.iter().find(|r| r.drive);
    let (style, text) = if fuel < 0.01 {
        (5, "OUT OF FUEL")
    } else if engines().any(|p| p.fault == Some(Fault::Hot)) {
        (5, "TOO HOT / SHUT DOWN TO COOL")
    } else if drive.is_none_or(|r| r.broken) {
        (5, "ENGINE BROKEN / REPAIR IT")
    } else if drive.is_some_and(|r| !r.requested) {
        (5, "TURN MAIN DRIVE ON")
    } else if grid.tripped || !grid.supply {
        (5, "NO POWER / CHECK THE REACTOR")
    } else if engines().any(|p| p.temp > COOL) {
        (5, "RUNS HOT / EASE OFF")
    } else if jump > fuel {
        (5, "JUMP NEEDS A TANKER / COSTS 3X")
    } else if low {
        (5, "FUEL IS LOW")
    } else if cut >= 0.05 {
        (2, &*cut_off)
    } else {
        (1, "ALL GOOD")
    };
    // The glass of an engine ends below this.
    h.screen(2, 19, style, &format!(" {text}"));
}
/// How the power is doing, and what to do about it.
fn advice(s: &Sim) -> (u32, String) {
    let grid = &s.ship;
    let packs = || grid.pods.iter().filter(|p| p.connected && p.pack && p.charge > 0.);
    let over = grid.load - grid.capacity;
    let reactors = || grid.pods.iter().filter(|p| p.system == System::Reactor);
    let rows = grid.rows();
    let broken = rows.iter().filter(|r| r.broken).count();
    if !grid.supply {
        return match reactors().any(|p| p.fault == Some(Fault::Hot)) {
            true => (5, format!("CORE TOO HOT / WAIT FOR {COOL:.0} C")),
            false => (5, "NO REACTOR RUNS / REPAIR IT".into()),
        };
    }
    if grid.tripped {
        return match over > packs().map(|p| p.spec.discharge).sum::<f32>() {
            true => (5, format!("TURN {:.0} MW OFF, THEN MAIN ON", over.ceil())),
            false => (5, "NO POWER / TURN MAIN BREAKER ON".into()),
        };
    }
    if reactors().any(|p| p.fault == Some(Fault::Hot)) {
        return (5, "A REACTOR IS TOO HOT".into());
    }
    if reactors().any(|p| p.temp > COOL) {
        return (5, "CORE RUNS HOT / TURN LOADS OFF".into());
    }
    if over > 0. {
        let left = packs().map(|p| p.charge).sum::<f32>() / over;
        return (5, format!("ON BATTERY / {left:.0} S LEFT"));
    }
    if broken > 0 {
        return (2, format!("{broken} BROKEN / {:.0} MW TO SPARE", -over));
    }
    (1, format!("ALL GOOD / {:.0} MW TO SPARE", -over))
}
fn valves(h: &mut Hud, s: &Sim) {
    use nominal::life::{Supply, LOW, PAGE, TOP};
    h.screen(5, 0, 3, " 06   LIFE SUPPORT");
    let fuel = s.ship.fuel() / s.ship.tankage().max(0.001) * 100.;
    match s.alarm() {
        Some(why) => h.screen(5, 2, 5, &format!(" DOWN  /  {why}")),
        None => h.screen(5, 2, 1, &format!(" RUNNING        FUEL {fuel:3.0} %")),
    }
    let all = s.valves();
    let bad = all
        .iter()
        .filter(|v| v.air < LOW && v.supply != Supply::Pumped)
        .count();
    if bad > 0 {
        h.screen(
            5,
            3,
            5,
            &format!(" O2 FAULT  /  {bad} OF {} ROOMS", all.len()),
        );
    }
    let (page, pages) = s.valve_page();
    for (n, v) in all.iter().skip(page * PAGE).take(PAGE).enumerate() {
        let style = match v.supply {
            Supply::Backup => 4,
            Supply::Good | Supply::Filling if v.open => 4,
            Supply::Good | Supply::Filling | Supply::Pumped => 1,
            _ => 5,
        };
        let valve = if v.open { "ON" } else { "OFF" };
        let name = s.ship.pods[v.pod].spec.name;
        // Without the zero, or it does not fit.
        let air = format!("{:.2}", v.air);
        let air = air.trim_start_matches('0');
        let text = format!(" {valve:3} {name:12.12} {air} {:3}% {}", s.air_share(v.air), v.supply.label());
        h.screen(5, TOP + n, style, &text);
    }
    if pages > 1 {
        let text = format!(" PAGE {} OF {pages}    TOUCH FOR NEXT", page + 1);
        h.screen(5, 23, 3, &text);
    } else {
        h.screen(5, 23, 3, " TOUCH ROOM TO TURN VALVE");
    }
}
/// Range and closing speed of the lock.
fn lock_line(h: &mut Hud, s: &Sim) {
    // The sensor station has it on the glass.
    if s.mode == Mode::Console(Role::Nav) {
        return;
    }
    if let Some(text) = lock_text(s) {
        h.center(2, 2, &format!(" {text} "));
    }
}
fn lock_text(s: &Sim) -> Option<String> {
    let b = s.locked().filter(|_| s.sensing())?;
    let pace = if b.closing.abs() < 0.05 {
        "HOLDING".into()
    } else if b.closing > 0. {
        format!("CLOSING {:.1} M/S", b.closing)
    } else {
        format!("OPENING {:.1} M/S", -b.closing)
    };
    Some(format!("LOCK  {}   {:.0} M   {pace}", b.name, b.range))
}
/// Whether what the pilot has to know is on the large screen rather than the visor. That
/// takes one that works.
pub(crate) fn on_glass(s: &Sim) -> bool {
    let room = s.screen_room().0;
    s.mode == Mode::Console(Role::Bridge) && s.on_screens() && room.is_some_and(|r| s.ship.picture(r))
}
/// Along the edges of the large screen at the helm: the lock at the top, and speed, modes,
/// zoom and what is left of the fuel at the bottom.
fn instruments(h: &mut Hud, s: &Sim, speed: String, modes: String) {
    let Some(m) = s.monitors() else { return };
    // Clear of the rounded corners of the glass.
    let edge = m[0].size.x / m[0].size.y - 0.17;
    let (left, middle, right) = (|k| Kind::Glass(-1, k), |k| Kind::Glass(0, k), |k| Kind::Glass(1, k));
    if let Some(text) = lock_text(s) {
        h.glass(s, [edge, -0.84], 2, text, right);
    }
    if !modes.is_empty() {
        h.glass(s, [0., 0.71], 2, modes, middle);
    }
    h.glass(s, [0., 0.84], 1, speed, middle);
    h.glass(s, [edge, 0.84], 1, format!("ZOOM {:.1}X", s.power), right);
    let grid = &s.ship;
    let (style, drive) = match grid.live(Device::Propulsion) {
        false => (2, "OFF"),
        _ if grid.rows().iter().any(|r| r.drive && r.starting) => (2, "STARTING"),
        _ if grid.live(Device::Boost) => (1, "BOOST"),
        _ => (1, "ONLINE"),
    };
    h.glass(s, [edge, 0.71], style, format!("DRIVE {drive}"), right);
    let state = match (grid.tripped, grid.supply) {
        (true, _) => "   TRIPPED",
        (_, false) => "   OFFLINE",
        _ if grid.load > grid.capacity => "   ON RESERVE",
        _ => "",
    };
    let text = format!("POWER {:.0} / {:.0} MW{state}", grid.load, grid.capacity);
    h.glass(s, [edge, 0.58], if state.is_empty() { 1 } else { 2 }, text, right);
    if s.design.is_some() {
        let fuel = s.ship.fuel() / s.ship.tankage().max(0.001);
        let style = |bad| if bad { 2 } else { 1 };
        let text = format!("FUEL {:.0} %", fuel * 100.);
        h.glass(s, [-edge, 0.71], style(fuel < 0.1), text, |k| Kind::Gauge(fuel, k, s.jump_mark()));
        let hot = s.coolant;
        let text = format!("COOLANT {hot:.0} C");
        h.glass(s, [-edge, 0.84], style(hot > 90.), text, |k| Kind::Gauge(hot / 120., k, None));
        h.glass(s, [-edge, 0.45], 1, format!("HEAT SEEN FROM {:.0} M", (s.glow() * 0.1).round() * 10.), left);
        let guards = s.ship.pods.iter().enumerate().filter(|(_, p)| p.system == System::PointDefense);
        let guards = guards.map(|(i, p)| (p.rounds, s.reserve(i).count())).reduce(|a, b| (a.0 + b.0, a.1.max(b.1)));
        if let Some((left, more)) = guards {
            h.glass(s, [edge, 0.45], style(left < 1.), format!("POINT DEFENSE {left:.0} + {more} CASES"), right);
        }
        if let Some((name, t)) = s.ship.hottest().filter(|p| p.1 > 85.) {
            h.glass(s, [-edge, 0.58], 2, format!("{name}  {t:.0} C"), left);
        }
    } else {
        h.glass(s, [-edge, 0.84], 1, format!("COOLANT {:.0} C", s.coolant), left);
    }
}
/// Mark the other ship in view, and say what still works aboard.
fn track(h: &mut Hud, s: &Sim) {
    let Some(o) = s.subject() else { return };
    if s.mode == Mode::Suit && s.bay().is_some() || s.mode == Mode::Console(Role::Nav) {
        return;
    }
    let name = s.other_name();
    // The one that was picked first.
    let rest = s.others().filter(|v| v.slot != o.slot && s.shows(v));
    for v in std::iter::once(o).chain(rest) {
        let locked = s.lock == Some(nominal::track::Target::Ship(v.slot));
        let style = if s.friendly(v.slot) { 4 } else { 2 };
        mark_as(h, s, style, s.name_for(v), v.flight.pos, locked);
    }
    // Out here it is easy to lose sight of the way back.
    let home = s.flight.pos;
    let gone = s.global(s.pos).distance(home);
    if s.mode == Mode::Suit && gone > 20. && !mark(h, s, s.name, home, false) {
        h.center(43, 2, &format!(" {}   {gone:.0} M   TURN AROUND ", s.name));
    }
    if s.mode == Mode::Console(Role::Weapons) {
        // Only a system sensor can tell what runs over there.
        let mut text = format!(" {name} ");
        let knows = s.knows_power() || o.derelict;
        for (part, up) in o.vital().into_iter().filter(|_| knows) {
            text += &format!("  {part} {} ", if up { "UP" } else { "DOWN" });
        }
        // Under the large screen, or in the corner without one.
        match s.on_screens() {
            true => h.center(46, 2, &text),
            false => h.line(2, 7, 2, &text),
        }
        // What whoever is at the sensors wants to be hit.
        let down = s.sight().map_or(glam::Vec3::NEG_Y, |v| v.1 * glam::Vec3::NEG_Y);
        for m in s.painted().into_iter().filter(|m| m.picked && s.on_screens()) {
            if let Some((p, _)) = crate::radar::spot(s, m.at + down * (m.size + 12.)) {
                let text = format!("{}  {}", m.name, m.power.name());
                h.tags.push(Tag { at: place(p), style: 2, text, kind: Kind::Hoop });
            }
        }
        let guards = s.guards().len();
        if s.on_screens() && s.defense_sensor() && s.read() {
            // Seen from the camera, which is close enough to where torpedoes start.
            let from = s.sight().map_or(s.pos, |v| v.0);
            let (style, text) = match (guards, s.guarded_from(from)) {
                (0, _) => (4, " NO POINT DEFENSE ACTIVE ".to_owned()),
                (n, 0) => (
                    4,
                    format!(" POINT DEFENSE {n} ACTIVE   BLIND TO THIS SIDE "),
                ),
                (n, k) => (
                    2,
                    format!(" POINT DEFENSE {n} ACTIVE   {k} COVERING THIS SIDE "),
                ),
            };
            h.center(48, style, &text);
        }
    }
}
/// Letters across and down, for a place that goes from -1 to 1 down the view.
fn place(at: glam::Vec2) -> glam::Vec2 {
    glam::Vec2::new(50. + at.x * 28.125, 28. + at.y * 28.)
}
/// Name a ship on the view, with its range unless that is shown elsewhere. False
/// when it is out of sight.
fn mark(h: &mut Hud, s: &Sim, name: &str, pos: glam::Vec3, locked: bool) -> bool {
    mark_as(h, s, 2, name, pos, locked)
}
fn mark_as(h: &mut Hud, s: &Sim, style: u32, name: &str, pos: glam::Vec3, locked: bool) -> bool {
    let to = s.local(pos);
    let from = s.sight().filter(|_| s.on_screens());
    let range = to.distance(from.map_or(s.eye().0, |f| f.0)) * 0.05;
    if let Some((at, scale)) = crate::radar::spot(s, to) {
        let lens = from.map_or(s.lens(), |f| f.2);
        // Above the hull rather than on top of it.
        let half = |size: f32| size / range.max(1.) / lens;
        let lift = match name {
            // On top of its ring, see radar::marks.
            "EXIT" | "WAY ON" => half(nominal::station::RING).clamp(0.07, 0.6) * 1.12 * 28. * scale,
            _ => (half(11.) * 28. * scale).clamp(2., 22.),
        };
        let at = place(at) - glam::Vec2::Y * lift;
        // The range of a lock is already up at the top.
        let text = match locked {
            true => name.to_owned(),
            false => format!("{name} {range:.0} M"),
        };
        if (1. ..99.).contains(&at.x) && (5. ..44.).contains(&at.y) {
            h.point(at, style, text);
            return true;
        }
    }
    false
}
pub fn tool_name(t: nominal::sim::Tool) -> &'static str {
    use nominal::sim::Tool;
    match t {
        Tool::Hands => "HANDS",
        Tool::Laser => "LASER",
        Tool::Foam => "FOAM",
        Tool::Saw => "SAW",
        Tool::Drill => "DRILL",
        Tool::Weld => "REPAIR TOOL",
        Tool::Pistol => "PISTOL",
        Tool::Shotgun => "SHOTGUN",
        Tool::Extinguisher => "EXTINGUISHER",
    }
}
