use font8x8::{UnicodeFonts, BASIC_FONTS};
use nominal::{
    editor::Editor,
    items::Offer,
    modules::{Stat, System, STATS},
    ship::{Device, Role},
    sim::{Mode, Sim},
};
/// Font, visor text, six screens, then the radar picture.
pub const WORDS: usize = RADAR + 2 * crate::radar::PLANE;
const RADAR: usize = 256 + 100 * 56 + 6 * 32 * 24;
pub struct Hud(Vec<u32>);
impl Hud {
    fn new() -> Self {
        let mut words = vec![0; WORDS];
        for i in 0..128 {
            if let Some(g) = BASIC_FONTS.get(i as u8 as char) {
                for j in 0..2 {
                    words[i * 2 + j] = u32::from_le_bytes(g[j * 4..j * 4 + 4].try_into().unwrap())
                }
            }
        }
        Self(words)
    }
    fn line(&mut self, x: usize, y: usize, color: u32, text: &str) {
        if y >= 56 || x >= 100 {
            return;
        }
        for (k, c) in text.bytes().take(100 - x).enumerate() {
            self.0[256 + y * 100 + x + k] = c as u32 + color * 256;
        }
    }
    fn center(&mut self, y: usize, c: u32, t: &str) {
        self.line(100usize.saturating_sub(t.len()) / 2, y, c, t)
    }
    pub fn picture(&mut self) -> &mut [u32] {
        &mut self.0[RADAR..]
    }
    pub fn screen(&mut self, id: usize, row: usize, style: u32, text: &str) {
        for (k, c) in text
            .bytes()
            .chain(std::iter::repeat(b' '))
            .take(32)
            .enumerate()
        {
            self.0[5856 + id * 768 + 32 * row + k] = c as u32 + style * 256;
        }
    }
}
/// Parts list, statistics and buttons around the ship view.
fn yard(h: &mut Hud, s: &Sim, e: &Editor) {
    use nominal::{
        editor::{self, Ghost, Line, PALETTE_ROWS, PALETTE_WIDTH, PALETTE_X, PALETTE_Y},
        modules::catalog,
    };
    h.line(2, 2, 3, " NOMINAL   /   SHIPYARD ");
    let w = PALETTE_WIDTH;
    let find = match (e.typing, e.search.is_empty()) {
        (true, _) => format!(" / {}_", e.search),
        (_, false) => format!(" / {}", e.search),
        _ => " /  SEARCH PARTS".into(),
    };
    let style = if e.typing { 3 } else { 4 };
    h.line(PALETTE_X, editor::SEARCH_Y, style, &format!("{find:w$}"));
    let lines = e.lines();
    for (row, line) in lines.iter().skip(e.scroll).take(PALETTE_ROWS).enumerate() {
        let (style, text) = match *line {
            Line::Group(g) => {
                let name = catalog().groups[g];
                let n = catalog()
                    .specs
                    .iter()
                    .filter(|m| m.group == name && !m.retired)
                    .count();
                let open = e.search.is_empty() && g == e.open;
                let mark = if open { '-' } else { '+' };
                (1, format!(" {mark} {name:15}{n:>4} "))
            }
            Line::Module(i) => {
                let m = nominal::modules::all().nth(i).unwrap();
                let n = match e.design.count(m) {
                    0 => String::new(),
                    n => format!("X{n}"),
                };
                let mark = if i == e.pick { '>' } else { ' ' };
                (
                    if i == e.pick { 3 } else { 4 },
                    format!("  {mark} {:16.16}{n:>3} ", m.name),
                )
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
    let m = e.module();
    let (now, plain) = (m.stats(e.run), m.stats(0));
    side(h, 1, format!(" {}", m.name));
    side(
        h,
        1,
        match (m.mount, e.run) {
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
    if let Some(p) = e.magazine() {
        side(h, 1, " KEYS CHANGE STOCK".into());
        for (k, (n, name)) in p
            .cases()
            .iter()
            .zip(["SLUG", "SHELL", "TORPEDO"])
            .enumerate()
        {
            side(h, 3, format!(" {}  {name:8} CASES {n:3}", k + 1));
        }
    }
    // What the part under the mouse adds, placed or not.
    let parts = e.draft().parts.len();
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
    for (x, y, label, act) in editor::BUTTONS {
        let style = match act {
            editor::Act::Launch if ready => 3,
            _ => 4,
        };
        h.line(x, y, style, label);
    }
    let note = match e.ghost {
        Some(Err(why)) => (2, why.to_owned()),
        _ => (1, format!("{}   /   {}", m.name, m.note)),
    };
    h.center(50, note.0, &format!(" {} ", note.1));
    let broken = &catalog().errors;
    if let Some(first) = broken.first() {
        h.center(51, 2, &format!(" {:.90} ", first.replace('\n', " ")));
    } else if !e.message.is_empty() {
        h.center(51, 4, &format!(" {} ", e.message));
    }
    h.center(
        53,
        4,
        " CLICK PLACE    RIGHT CLICK REMOVE    DRAG ORBIT    WHEEL ZOOM    UP / DOWN PICK PART ",
    );
}
pub fn draw(s: &Sim, overlay: bool, editor: Option<&Editor>, notes: &[(u32, String)]) -> Vec<u32> {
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
        h.screen(1, 3, if warm { 2 } else { 1 }, &service);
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
    h.screen(1, 0, 3, " < CB   /   02   DISTRIBUTION");
    h.screen(
        1,
        2,
        if grid.tripped || grid.load > grid.capacity {
            2
        } else {
            1
        },
        &power,
    );
    h.screen(2, 0, 3, " 03   MAIN DRIVE    /    LOCAL");
    h.screen(2, 2, 1, &power);
    let mut j = 0;
    let pitch = grid.pitch();
    for (i, c) in grid.rows().iter().enumerate() {
        let status = if c.live {
            " ON"
        } else if c.requested {
            "ISO"
        } else {
            "OFF"
        };
        // Yard ships have many small loads that would round to nothing.
        let mw = if s.design.is_some() {
            format!("{:5.1}", c.mw)
        } else {
            format!(" {:2.0}", c.mw)
        };
        let label = format!("  [{status}]  {:12}  {mw} MW", c.label);
        let style = if c.live { 4 } else { 5 };
        h.screen(1, 4 + i * pitch, style, &label);
        if c.drive {
            h.screen(2, 4 + j * pitch, style, &label);
            j += 1;
        }
    }
    h.screen(
        1,
        21,
        1,
        &format!(
            " PACKS   {:3.0} MJ     MAIN  {}",
            grid.pods.iter().map(|p| p.charge).sum::<f32>(),
            if grid.tripped { "OPEN" } else { "SHUT" }
        ),
    );
    h.screen(1, 23, 3, " TOUCH ROW TO SWITCH CIRCUIT");
    let packs: Vec<_> = grid.pods.iter().filter(|p| p.spec.capacity > 0.).collect();
    let top = 5 + j * pitch;
    let gap = if top + packs.len() * 2 > 24 { 1 } else { 2 };
    for (i, p) in packs.iter().take((24 - top) / gap).enumerate() {
        h.screen(
            2,
            top + i * gap,
            1,
            &format!(
                " {:8}  {:3.0} MJ   {}",
                p.spec.name,
                p.charge,
                if p.connected { "GRID" } else { "ISLAND" }
            ),
        );
    }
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
    if grid.pods.iter().any(|p| p.mount.nav.is_some()) {
        crate::radar::draw(&mut h, s);
    }
    if let Some(e) = editor {
        yard(&mut h, s, e);
        for (i, (style, text)) in notes.iter().enumerate() {
            h.center(4 + 2 * i, *style, &format!(" {text} "));
        }
        return h.0;
    }
    if !overlay {
        return h.0;
    }
    duel(&mut h, s, notes);
    let gun = s.gunner().map(|k| &s.guns[k]);
    let fed = gun.is_some_and(|g| grid.live_at(g.device(), grid.pods[g.pod].spec.id));
    if s.help || s.paused {
        h.center(25, 3, " NOMINAL    /    FLIGHT 04 ");
        h.center(29, 1, " CLICK TO TAKE CONTROL ");
        h.center(
            32,
            4,
            " WASD   SPACE / C   Q / E    |    1 HANDS   2 LASER   3 FOAM   4 SAW   5 WELD   R STOW ",
        );
        h.center(
            35,
            1,
            " CLICK SCREENS OR GRIPS    F RELEASE    G HATCH    L LIGHT    WHEEL ZOOM ",
        );
        h.center(
            39,
            3,
            if s.duel.is_some() {
                " THE FIGHT GOES ON WHILE THIS IS OPEN    /    F2 TWICE ENDS IT "
            } else {
                " F2 OR B    SHIPYARD  /  BUILD A SHIP, OR DUEL A FRIEND "
            },
        );
        return h.0;
    }

    h.0[256] = 1;
    if s.design.is_some() {
        h.line(2, 4, if warm { 2 } else { 4 }, &format!("{service} "));
        if let Some((name, t)) = grid.hottest().filter(|p| p.1 > 85.) {
            h.line(2, 5, 2, &format!(" {name}  {t:.0} C "));
        }
    }
    match s.mode {
        Mode::Suit => {
            let tool = match s.tool {
                Tool::Hands => "1 HANDS",
                Tool::Laser => "2 LASER",
                Tool::Foam => "3 FOAM",
                Tool::Saw => "4 COLLAR SAW",
                Tool::Weld => "5 WELDER",
            };
            let zone =
                if s.design.is_none() && s.pos.x >= 134. && s.pos.x < 184. && s.bay().is_some() {
                    "T LINK"
                } else {
                    s.bay().map_or("EVA", |i| grid.pods[i].spec.name)
                };
            if s.other.is_some() {
                h.line(2, 49, if s.mine { 4 } else { 2 }, &format!(" {} ", s.name));
            }
            let suit = if s.crew.suited { "/  SUITED " } else { "" };
            h.line(2, 53, 3, &format!(" {zone}  /  {tool} {suit}"));
            if s.tool != Tool::Hands {
                if s.free_slot(nominal::modules::Size::Small).is_some() {
                    h.center(50, 4, " R   STOW TOOL HERE ");
                }
                if s.tool == Tool::Foam {
                    let n = s.foam.percent();
                    let style = if n < 20 { 2 } else { 4 };
                    h.line(78, 53, style, &format!(" FOAM {n} % "));
                    if n > 0 {
                        h.center(51, 3, " HOLD TO SPRAY THE EDGE OF A HOLE ");
                    }
                } else if s.tool == Tool::Weld {
                    let n = s.weld.percent();
                    let style = if n < 20 { 2 } else { 4 };
                    h.line(78, 53, style, &format!(" PLATE {n} % "));
                    if s.weld.arc.is_some() && s.weld.todo > 0 {
                        let t = s.weld.seconds();
                        h.center(51, 3, &format!(" WELDING   {t} S LEFT "));
                    } else if s.weld.arc.is_some() {
                        h.center(51, 3, " CLEARING FOAM ");
                    } else if n > 0 {
                        h.center(51, 3, " HOLD TO REBUILD DAMAGE ");
                    }
                } else if s.tool != Tool::Saw {
                    h.line(78, 53, 2, &format!(" DIA {:.2} M ", s.radius * 0.1));
                } else {
                    h.center(51, 2, " AIM AT COLLAR ");
                }
            } else if let Some(offer) = s.offer() {
                h.center(
                    51,
                    3,
                    &match offer {
                        Offer::Stow(_) => " SECURE HERE ".to_owned(),
                        Offer::Load(i) => format!(" LOAD {} ", grid.pods[i].spec.name),
                        Offer::LetGo => " LET GO ".to_owned(),
                        Offer::Refill => " REFILL SPRAYER ".to_owned(),
                        Offer::Restock => " RESTOCK WELDER ".to_owned(),
                    },
                );
            } else if let Some(i) = s.aimed_item() {
                let i = &s.items[i];
                let kg = i.mass() * 1000.;
                let belt = i.spec().tool.is_some_and(|t| !s.has(t));
                let verb = if belt { "PUT ON BELT" } else { "TAKE" };
                h.center(51, 3, &format!(" {verb} {}   {kg:.0} KG ", i.spec().name));
            } else if s.aimed_locker().is_some() && s.crew.changing.is_none() {
                let act = if s.crew.suited { "TAKE OFF" } else { "PUT ON" };
                h.center(51, 3, &format!(" {act} SUIT "));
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
            } else if let Some((m, _)) = s.point() {
                let label = match m {
                    15 | 19 => " TAKE HELM ",
                    26 if s.radar_aim().is_some() => " LOCK ON ",
                    16 | 17 => " TOUCH CIRCUIT ",
                    27 => " TOUCH VALVE ",
                    18 | 21 => " TAKE GUN ",
                    20 => {
                        if grid.tripped {
                            " RESET MAIN "
                        } else {
                            " OPEN MAIN "
                        }
                    }
                    _ => match s.focus() {
                        Some(Role::Bridge) => " TAKE HELM ",
                        Some(Role::Nav) => " TAKE NAVIGATION ",
                        _ => "",
                    },
                };
                h.center(51, 3, label);
            }
            if let Some(p) = s.pressure().filter(|_| s.bay().is_some()) {
                let low = p < 0.15;
                h.line(2, 51, if low { 2 } else { 4 }, &format!(" AIR {p:.2} ATM "));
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
            if let Some(i) = s.near_hatch() {
                let hatch = &s.hatches[i];
                let act = if hatch.closing { "OPEN" } else { "CLOSE" };
                if hatch.outer {
                    h.center(49, 2, &format!(" G   {act} OUTER HATCH "))
                } else {
                    h.center(49, 4, &format!(" G   {act} HATCH "))
                }
            }
        }
        Mode::Console(Role::Weapons) if s.guiding().is_some() => {
            use nominal::torpedo::{ARM, MOTOR};
            let t = s.guiding().unwrap();
            h.center(2, 3, " TV LINK ");
            let range = s.other.as_ref().map_or(String::new(), |o| {
                format!("{} {:.0} M    ", o.name, o.flight.pos.distance(t.pos))
            });
            let state = if t.age < ARM {
                "ARMING"
            } else if t.age > MOTOR {
                "MOTOR OUT"
            } else {
                "ARMED"
            };
            let motor = (MOTOR - t.age).max(0.);
            h.center(
                51,
                if t.age < ARM { 2 } else { 3 },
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
                    " EMPTY "
                } else if g.cooldown > 0. {
                    " NEXT TUBE "
                } else {
                    " READY "
                },
            );
        }
        Mode::Console(Role::Weapons) => {
            let Some(g) = gun else { return h.0 };
            let pod = &grid.pods[g.pod];
            let left = pod.rounds;
            let more = s.reserve(g.pod).count();
            let (hot, bus) = (pod.temp, grid.load);
            let line = match g.kind {
                System::Beam => {
                    let packs: f32 = grid.pods.iter().map(|p| p.charge).sum();
                    format!(" BEAM  30 M    {hot:.0} C    BUS {bus:02.0} MW    PACKS {packs:.0} MJ    HOLD TO CUT    F RELEASE ")
                }
                System::Chaingun => {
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
                } else if g.kind != System::Beam && left < 1. {
                    if pod.loading > 0. {
                        " LOADING "
                    } else {
                        " EMPTY "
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
        Mode::Console(Role::Nav) => {
            h.center(
                53,
                3,
                " NAVIGATION    CLICK A CONTACT    T NEXT    F RELEASE ",
            );
            lock_line(&mut h, s);
        }
        _ => {
            let locked = s.locked().filter(|_| s.sensing());
            let over = locked.map_or("THE STARS", |b| b.name);
            let speed = s.slip().length();
            h.center(
                46,
                3,
                &format!(
                    " {speed:.1} M/S OVER {over}    {:.1} DEG/S ",
                    f.omega.length().to_degrees()
                ),
            );
            let x = if locked.is_some() { "MATCH" } else { "STOP" };
            let t = match (s.sighted(), s.lock) {
                (Some(b), l) if l != Some(b.target) => "LOCK ON",
                (_, Some(_)) => "UNLOCK",
                _ => "LOCK ON",
            };
            h.center(
                53,
                4,
                &format!(" X {x}   T {t}   H FACE TARGET   Z DAMPING   R FREE SPIN   ALT LOOK   F LEAVE "),
            );
            let modes = [
                (f.free, "FREE SPIN"),
                (f.damp, "DRIFT DAMPING"),
                (s.follow, "FACING TARGET"),
                (!s.sensing(), "GUIDANCE OFFLINE"),
            ];
            let on: Vec<_> = modes.iter().filter(|m| m.0).map(|m| m.1).collect();
            if !on.is_empty() {
                h.center(44, 2, &format!(" {} ", on.join("   /   ")));
            }
            lock_line(&mut h, s);
        }
    }
    if s.zoom > 1. || s.power > 1.02 {
        h.line(88, 4, 3, &format!(" {:4.1}X ", s.power));
    } else if matches!(s.mode, Mode::Console(Role::Bridge | Role::Weapons)) {
        h.line(77, 4, 4, " WHEEL, SHIFT  ZOOM ");
    }
    if let Some((phase, left)) = s.bay().and_then(|i| s.airlock(i)) {
        use nominal::airlock::Phase;
        let text = match phase {
            Phase::Emptying => Some("PUMPING AIR OUT"),
            Phase::Filling => Some("LETTING AIR IN"),
            _ => None,
        };
        if let Some(text) = text {
            h.center(40, 3, &format!(" {text}   {:.0} S ", left.ceil()));
        }
    }
    if let Some((t, _)) = s.crew.changing {
        let left = (nominal::locker::CHANGE - t).ceil();
        h.center(44, 3, &format!(" CHANGING   {left:.0} S "));
    }
    if let Some(left) = s.crew.left() {
        let what = if s.breathable() || s.crew.suited {
            "CATCHING YOUR BREATH"
        } else {
            "NO AIR"
        };
        h.center(10, 2, &format!(" {what}   /   {left:.0} S LEFT "));
    }
    if let Some(why) = s.alarm().filter(|_| s.bay().is_some()) {
        // Flashes about once a second.
        if s.timer % 1. < 0.65 {
            h.center(
                8,
                2,
                &format!(" ALARM   /   LIFE SUPPORT DOWN   /   {why} "),
            );
        }
    }
    track(&mut h, s);
    if s.remaining > 0. {
        h.center(42, 2, &format!(" {} ", s.message))
    }
    h.0
}
/// How a duel stands, and anything about the connection.
fn duel(h: &mut Hud, s: &Sim, notes: &[(u32, String)]) {
    for (i, (style, text)) in notes.iter().enumerate() {
        h.center(20 + 2 * i, *style, &format!(" {text} "));
    }
    let Some(d) = &s.duel else { return };
    let (me, them) = (s.id, 1 - s.id);
    if let Some(winner) = d.over {
        let (style, text) = match winner {
            Some(w) if d.blackout && w == me => (3, " YOU WIN   /   THEY RAN OUT OF AIR "),
            Some(_) if d.blackout => (2, " YOU LOSE   /   YOU RAN OUT OF AIR "),
            None if d.blackout => (2, " NOBODY WINS   /   YOU BOTH RAN OUT OF AIR "),
            Some(w) if w == me => (3, " YOU WIN   /   THEIR SHIP IS DEAD "),
            Some(_) => (2, " YOU LOSE   /   YOUR SHIP IS DEAD "),
            None => (2, " NOBODY WINS   /   BOTH SHIPS ARE DEAD "),
        };
        h.center(14, style, text);
        h.center(16, 4, " F2   SHIPYARD AND REMATCH ");
        return;
    }
    let left = |k: usize| (nominal::duel::GRACE - d.down[k]).ceil();
    if d.down[me] > 0. {
        let n = left(me);
        h.center(
            14,
            2,
            &format!(" YOUR SHIP CANNOT FLY OR SHOOT   /   {n:.0} S TO FIX IT "),
        );
    }
    if d.down[them] > 0. {
        let n = left(them);
        h.center(16, 3, &format!(" ENEMY DISABLED   /   {n:.0} S "));
    }
}
/// The valve panel.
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
            Supply::Good | Supply::Filling if v.open => 4,
            Supply::Good | Supply::Filling | Supply::Pumped => 1,
            _ => 5,
        };
        let valve = if v.open { "OPEN" } else { "SHUT" };
        let name = s.ship.pods[v.pod].spec.name;
        let text = format!(" {valve}  {name:12.12} {:.2} {}", v.air, v.supply.label());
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
    let Some(b) = s.locked().filter(|_| s.sensing()) else {
        return;
    };
    let pace = if b.closing.abs() < 0.05 {
        "HOLDING".into()
    } else if b.closing > 0. {
        format!("CLOSING {:.1} M/S", b.closing)
    } else {
        format!("OPENING {:.1} M/S", -b.closing)
    };
    h.center(
        2,
        2,
        &format!(" LOCK  {}   {:.0} M   {pace} ", b.name, b.range),
    );
}
/// Mark the other ship in view, and say what still works aboard.
fn track(h: &mut Hud, s: &Sim) {
    let Some(o) = &s.other else { return };
    if s.mode == Mode::Suit && s.bay().is_some() || s.mode == Mode::Console(Role::Nav) {
        return;
    }
    let (eye, head) = s.eye();
    let to = head.inverse() * (s.local(o.flight.pos) - eye);
    let range = to.length() * 0.05;
    if to.z < 0. {
        let wide = s.lens();
        let (x, y) = (to.x / -to.z / wide * 28., to.y / -to.z / wide * 28.);
        // Above the hull rather than on top of it.
        let lift = (11. / range.max(1.) / wide * 28.).clamp(2., 22.);
        let (col, row) = (50. + x, 28. - y - lift);
        // The range of a lock is already up at the top.
        let text = match s.lock {
            Some(nominal::track::Target::Ship) => o.name.to_owned(),
            _ => format!("{} {range:.0} M", o.name),
        };
        let left = col - text.len() as f32 / 2.;
        if left >= 0. && left + text.len() as f32 <= 100. && (5. ..44.).contains(&row) {
            h.line(left as usize, row as usize, 2, &text);
        }
    }
    if s.mode == Mode::Console(Role::Weapons) {
        let mut x = 2;
        h.line(2, 7, 4, &format!(" {} ", o.name));
        x += o.name.len() + 3;
        for (name, up) in o.vital() {
            let text = format!(" {name} {} ", if up { "UP" } else { "DOWN" });
            h.line(x, 7, if up { 2 } else { 3 }, &text);
            x += text.len() + 1;
        }
    }
}
