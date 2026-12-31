//! Draws the pages of the sensor station that are not the radar.
use crate::{
    hud::Hud,
    radar::{Picture, Print, ID},
};
use glam::{Vec2, Vec3};
use nominal::{
    journey::{Kind, Run, SIZE},
    life::{Supply, LOW},
    scan::{Layer, Pick, LAYERS, LAYERS_AT, RIGHT, ROWS},
    sensors::{
        wrap, Key, Model, Page, ANSWERS, CHART, DEPART, DOOR, LAST, LEAF, MORE, NAME, ORDERS, PAGES, TABS,
        VIEWS,
    },
    sim::Sim,
    track::{Blip, Target},
};
/// `ringing` makes the last tab blink.
pub fn tabs(h: &mut Hud, open: Page, ringing: bool) {
    for (k, (page, name)) in PAGES.iter().enumerate() {
        let style = match open == *page {
            true => 3,
            false if *page == Page::Comms && ringing => 2,
            false => 4,
        };
        let (col, wide) = TABS[k];
        h.cells(ID, 0, col, style, &format!(" {name:0$.0$}", wide - 1));
    }
}
/// Take the buttons off a page that is only for looking at, on the wall of a viewing
/// room. What they say about the state of things stays, as plain text.
pub fn plain(h: &mut Hud, s: &Sim, page: Page) {
    let mut put = |row, text: &str| h.screen(ID, row, 1, text);
    put(0, "");
    match page {
        Page::Radar => put(23, ""),
        Page::Tasks | Page::Comms => {}
        Page::Camera => {
            put(22, "");
            put(23, "");
        }
        Page::Rooms => {
            for row in [ORDERS, MORE, DOOR, LEAF, LAST, 23] {
                put(row, "");
            }
            if let Some(pod) = s.chosen().filter(|_| s.nav_lit()) {
                let valve = s.valve_of(pod).map_or("", |v| match v.open {
                    true => "O2 VALVE OPEN",
                    false => "O2 VALVE SHUT",
                });
                let vent = if s.dumping(pod) { "VENTING" } else { "" };
                put(ORDERS, &format!(" {valve:15} {vent}"));
                put(MORE, &format!(" {}", life(s, pod)));
                for (k, w) in s.ways(pod).iter().take(23 - DOOR + 1).enumerate() {
                    let state = match (w.dead, w.locked, w.open) {
                        _ if w.sealed => "SEALED",
                        (true, ..) => "WRECKED",
                        (_, true, _) => "LOCKED",
                        (.., true) => "OPEN",
                        _ => "SHUT",
                    };
                    put(DOOR + k, &format!(" {:5}{:17.17}{state:>8}", w.side, w.to));
                }
            }
        }
    }
    if page == Page::Rooms {
        h.cells(ID, 1, 21, 1, "           ");
    }
}
/// Numbers of a room: air, supply, and whether that is bad.
fn air(s: &Sim, pod: usize) -> (String, bool) {
    match s.valve_of(pod) {
        Some(v) => {
            let calm = matches!(
                v.supply,
                Supply::Good | Supply::Filling | Supply::Backup | Supply::Pumped
            );
            let text = format!("{:.2} {}% {}", v.air, s.air_share(v.air), v.supply.label());
            (text, !calm || v.air < LOW && v.supply != Supply::Pumped)
        }
        None => ("NO AIR HELD".into(), false),
    }
}
fn life(s: &Sim, pod: usize) -> String {
    match s.scanned() {
        Some(_) => match s.living_in(pod) {
            0 => "NO LIFE SIGNS".into(),
            1 => "1 LIFE SIGN".into(),
            n => format!("{n} LIFE SIGNS"),
        },
        None => "LIFE: NO SCAN".into(),
    }
}
pub fn draw(h: &mut Hud, s: &Sim, page: Page) {
    match page {
        Page::Tasks => return map(h, s),
        Page::Comms => return comms(h, s),
        _ => {}
    }
    let Some(pod) = s.chosen() else {
        h.screen(ID, 9, 1, "     NO ROOMS TO SHOW");
        return;
    };
    match page {
        Page::Camera => camera(h, s, pod),
        _ => rooms(h, s, pod),
    }
}
/// A mark on the map, `r` points from its middle to its edge.
fn icon(p: &mut Picture, kind: Kind, c: Vec2, r: f32, hot: bool, light: f32) {
    let shape = |p: &mut Picture, all: &[(f32, f32)]| {
        for (k, a) in all.iter().enumerate() {
            let b = all[(k + 1) % all.len()];
            p.stroke(c + Vec2::from(*a) * r, c + Vec2::from(b) * r, hot, light, 2.4, 0.);
        }
    };
    let ring = |p: &mut Picture, r: f32| {
        let at = |k: usize| c + Vec2::from_angle(k as f32 / 20. * std::f32::consts::TAU) * r;
        (0..20).for_each(|k| p.stroke(at(k), at(k + 1), hot, light, 2.4, 0.));
    };
    let square = [(-0.8, -0.8), (0.8, -0.8), (0.8, 0.8), (-0.8, 0.8)];
    match kind {
        Kind::Gate => {
            ring(p, r * 1.25);
            ring(p, r * 0.6);
        }
        Kind::Station => {
            shape(p, &square);
            p.spot(c, r * 0.35, hot, light);
        }
        Kind::Wreck => {
            shape(p, &[(-0.8, -0.8), (0.8, 0.8)]);
            shape(p, &[(0.8, -0.8), (-0.8, 0.8)]);
        }
        Kind::Rock => shape(p, &[(-0.3, -0.9), (0.6, -0.7), (0.9, 0.1), (0.3, 0.9), (-0.7, 0.7), (-0.9, -0.2)]),
        Kind::Bounty => {
            shape(p, &[(0., -1.2), (1.2, 0.), (0., 1.2), (-1.2, 0.)]);
            p.spot(c, r * 0.35, hot, light);
        }
        Kind::Freight => {
            shape(p, &square);
            shape(p, &[(-0.8, 0.), (0.8, 0.)]);
        }
        Kind::Outpost => shape(p, &[(0., -0.9), (0.9, 0.8), (-0.9, 0.8)]),
        // Letters stand for these.
        Kind::Signal | Kind::Task => {}
    }
}
/// The maps, and what the pointer is at or else where the course leads.
fn map(h: &mut Hud, s: &Sim) {
    let (Some(run), Some(job)) = (s.run(), &s.job) else {
        return;
    };
    let galaxy = s.nav.galaxy;
    let [a, b] = if galaxy { [4, 3] } else { [3, 4] };
    h.cells(ID, VIEWS, 0, a, &format!("{:^16}", format!("SYSTEM {}", run.systems[run.here].name)));
    h.cells(ID, VIEWS, 16, b, &format!("{:^16}", "GALAXY"));
    if galaxy {
        stars(h, s, run);
    } else {
        system(h, s, run);
    }
    if let Some(to) = s.gate_ahead() {
        let text = format!(" WARP TO {}  {:.0} CR", run.systems[to].name, run.toll());
        h.screen(ID, DEPART, if run.warp { 3 } else { 4 }, &text);
    } else if let Some(t) = s.chosen_task().and_then(|u| s.story()?.task(u)) {
        let sure = s.unsure(Key::Drop);
        let text = if sure { " TOUCH AGAIN TO GIVE IT UP".into() } else { format!(" GIVE UP {:.22}", t.plan().title.to_uppercase()) };
        h.screen(ID, DEPART, 4, &text);
    }
    let (toll, last) = (run.toll(), run.here == run.goal_system());
    let text = match last {
        true => format!(" CREDITS {:.0}", job.bank),
        false => format!(" CREDITS {:.0} / TOLL {toll:.0}", job.bank),
    };
    h.screen(ID, 23, if job.bank >= toll { 3 } else { 1 }, &text);
}
/// A place on either map in points of the picture, which has eight to a character.
fn point(p: Vec2) -> Vec2 {
    (p + Vec2::new(0., CHART as f32)) * 8.
}
/// Around a place that a contract or a task is about.
fn round(p: &mut Picture, c: Vec2, r: f32) {
    let at = |k: usize| c + Vec2::from_angle(k as f32 / 24. * std::f32::consts::TAU) * r;
    (0..24).for_each(|k| p.stroke(at(k), at(k + 1), true, 7., 3., 0.));
}
fn system(h: &mut Hud, s: &Sim, run: &Run) {
    let aim = match s.nav_aim() {
        Some(Key::Course(k)) => Some(k),
        _ => None,
    };
    let at = |k: usize| point(run.stops[k].pos);
    let way = run.dest.map_or(Vec::new(), |d| s.course(d));
    let mut p = Picture(h.picture());
    // As far as the fuel goes.
    let (reach, _) = s.jump_range();
    let (lo, hi) = (point(Vec2::ZERO), point(SIZE));
    for k in (0..120).step_by(2) {
        let on = |k: usize| at(run.at) + Vec2::from_angle(k as f32 / 120. * std::f32::consts::TAU) * reach * 8.;
        let (a, b) = (on(k), on(k + 1));
        if [a, b].iter().all(|q| q.cmpge(lo).all() && q.cmple(hi).all()) {
            p.stroke(a, b, false, 3., 1.6, 0.);
        }
    }
    let mut from = run.at;
    for &k in &way {
        let d = (at(k) - at(from)).normalize_or_zero() * 8.;
        p.stroke(at(from) + d, at(k) - d, true, 7., 4., 0.);
        from = k;
    }
    for (k, t) in run.stops.iter().enumerate() {
        let hot = way.contains(&k);
        let light = if t.seen && !t.kind.port() { 2. } else { 7. };
        icon(&mut p, t.kind, at(k), 5.5, hot, light);
        if s.wanted(k) {
            round(&mut p, at(k), 11.);
        }
    }
    let marked = (0..run.stops.len()).any(|k| s.wanted(k));
    if marked {
        round(&mut p, Vec2::new(12., 15. * 8. + 4.), 3.5);
    }
    p.frame(at(run.at), 11., false);
    if let Some(k) = aim {
        p.frame(at(k), 9., true);
    }
    // What the marks mean.
    let row = 14. * 8. + 4.;
    for (x, kind) in [(1.5, Kind::Station), (10.5, Kind::Wreck), (17.5, Kind::Rock)] {
        icon(&mut p, kind, Vec2::new(x * 8., row), 3.5, false, 5.);
    }
    for (x, text) in [(3, "STATION"), (12, "WRECK"), (19, "ROCK"), (24, "? SIGNAL")] {
        h.cells(ID, 14, x, 1, text);
    }
    for (k, t) in run.stops.iter().enumerate() {
        let c = t.pos + Vec2::new(0., CHART as f32);
        let (row, col) = (c.y as usize, c.x as usize);
        let style = if way.contains(&k) { 2 } else { 1 };
        match t.kind {
            Kind::Signal => h.cells(ID, row, col, style, if t.seen { "-" } else { "?" }),
            Kind::Task if !t.seen => h.cells(ID, row, col, 2, "!"),
            Kind::Gate => {
                if let Some(to) = t.on {
                    let name = run.systems[to].name;
                    h.cells(ID, row + 2, 32 - name.len(), style, name);
                }
            }
            _ => {}
        }
    }
    if marked {
        h.cells(ID, 15, 3, 2, "CONTRACT OR TASK");
    }
    let Some(k) = aim.or(run.dest).or((!run.warp).then_some(run.at)) else {
        return;
    };
    let t = &run.stops[k];
    h.screen(ID, 16, 3, &format!(" {:.30}", run.title(k)));
    let ahead = s.course(k);
    let text = if k == run.at {
        " YOU ARE HERE".into()
    } else if !run.open(k) {
        match t.kind {
            Kind::Outpost => " FOR CONTAINERS FROM A DEPOT".into(),
            _ => " NOTHING MORE TO DO THERE".into(),
        }
    } else {
        let mut far = 0.;
        let mut from = run.at;
        for &n in &ahead {
            far += run.far(from, n);
            from = n;
        }
        let jumps = if ahead.len() == 1 { "1 JUMP".into() } else { format!("{} JUMPS", ahead.len()) };
        format!(" {jumps} / {far:.0} AU / {:.0} T OF FUEL", far * s.thirst())
    };
    h.screen(ID, 17, 1, &text);
    let story = s.story();
    let task = t.task.and_then(|(u, _)| story?.task(u));
    let port = story.filter(|_| t.kind.port() && s.wanted(k));
    let task = task.or_else(|| port?.listed().find(|t| t.to_port()));
    let lines: Vec<String> = match (&t.offer, t.kind) {
        (_, Kind::Outpost) => vec![" IT TAKES CONTAINERS FROM ANY".into(), " DEPOT, ON ITS RACKS".into()],
        (_, kind) if kind.port() && task.is_some() => {
            wrap(&task.unwrap().step().task, 30).iter().map(|l| format!(" {l}")).collect()
        }
        (Some(c), _) => crate::hud::terms(c).into(),
        (_, Kind::Gate) if t.on.is_some() => vec![format!(" TOLL {:.0} CR", run.toll()), " FUEL, CONTRACTS, SHIPYARD".into()],
        (_, Kind::Gate) => vec![" THE WAY YOU CAME IN".into(), " FUEL, CONTRACTS, SHIPYARD".into()],
        (_, Kind::Station) => vec![" FUEL, CONTRACTS, SUPPLIES".into(), format!(" FUEL IS {:.0} CR A TONNE", nominal::tune::RUN_FUEL.get())],
        (_, Kind::Signal) => vec![" NOBODY KNOWS WHAT IT IS".into()],
        _ => task.map_or(Vec::new(), |t| wrap(&t.step().task, 30).iter().map(|l| format!(" {l}")).collect()),
    };
    for (n, l) in lines.iter().take(2).enumerate() {
        h.screen(ID, 18 + n, 1, l);
    }
    let ((have, most), need) = (s.tanks(), s.jump_fuel());
    if k != run.at && run.open(k) && !s.round_trip(k) {
        h.screen(ID, 20, 5, " NOT ENOUGH FUEL TO COME BACK");
    } else if need > 0. {
        h.screen(ID, 20, if need > have { 5 } else { 1 }, &format!(" THE NEXT JUMP TAKES {need:.1} T"));
    }
    h.screen(ID, 21, 1, &format!(" FUEL {have:.0} OF {most:.0} T, FOR {reach:.0} AU"));
}
fn stars(h: &mut Hud, s: &Sim, run: &Run) {
    let aim = match s.nav_aim() {
        Some(Key::System(k)) => Some(k),
        _ => None,
    };
    let at = |k: usize| point(run.systems[k].pos);
    let bound = run.dest.or(run.warp.then_some(run.at)).and_then(|d| {
        run.stops[d].on.filter(|_| run.stops[d].kind == Kind::Gate)
    });
    let last = run.goal_system();
    let mut p = Picture(h.picture());
    for (a, y) in run.systems.iter().enumerate() {
        for &b in &y.next {
            let d = (at(b) - at(a)).normalize_or_zero() * 8.;
            let hot = a == run.here && bound == Some(b);
            let light = if a == run.here || y.seen && run.systems[b].seen { 7. } else { 3. };
            p.stroke(at(a) + d, at(b) - d, hot, light, if hot { 4. } else { 2. }, 0.);
        }
    }
    for (k, y) in run.systems.iter().enumerate() {
        p.spot(at(k), 3.5, bound == Some(k), if y.seen { 7. } else { 4. });
        if k == last {
            icon(&mut p, Kind::Gate, at(k), 6., true, 7.);
        }
    }
    p.frame(at(run.here), 9., false);
    if let Some(k) = aim {
        p.frame(at(k), 9., true);
    }
    for (k, y) in run.systems.iter().enumerate() {
        let col = (y.pos.x - y.name.len() as f32 * 0.5 + 1.).max(0.).round() as usize;
        let col = col.min(32 - y.name.len());
        let row = (y.pos.y + 1.1).round() as usize + CHART;
        h.cells(ID, row, col, if k == last { 2 } else { 1 }, y.name);
    }
    let k = aim.or(bound).unwrap_or(run.here);
    let (y, here) = (&run.systems[k], &run.systems[run.here]);
    h.screen(ID, 16, 3, &format!(" {}", y.name));
    let text = match y.depth.cmp(&here.depth) {
        _ if k == run.here => " YOU ARE HERE".into(),
        std::cmp::Ordering::Greater => match y.depth - here.depth {
            1 => " 1 WARP AHEAD".into(),
            n => format!(" {n} WARPS AHEAD"),
        },
        _ => " THERE IS NO WAY BACK".into(),
    };
    h.screen(ID, 17, 1, &text);
    let text = match k {
        _ if k == last => " THE GOAL OF YOUR JOURNEY",
        _ if here.next.contains(&k) => " TOUCH IT TO GO TO ITS GATE",
        _ => "",
    };
    h.screen(ID, 18, 1, text);
    h.screen(ID, 20, 1, &format!(" YOUR GOAL IS {}", run.systems[last].name));
    let left = run.systems[last].depth - here.depth;
    h.screen(ID, 21, 1, &format!(" WARPS TO GO: {left}"));
}
/// The radio: who is calling, what they say and what to say to that.
fn comms(h: &mut Hud, s: &Sim) {
    let Some(who) = s.caller() else {
        h.screen(ID, 9, 1, "       NOBODY IS CALLING");
        return h.screen(ID, 11, 1, "    THE CHANNEL IS OPEN");
    };
    let Some((text, all)) = s.heard() else {
        h.screen(ID, 5, 2, "        INCOMING CALL");
        h.screen(ID, 8, 3, &format!(" {who:^30.30}"));
        return h.screen(ID, ANSWERS.0, 4, " 1 ANSWER");
    };
    h.screen(ID, 1, 3, &format!(" {who:.30}"));
    for (k, l) in wrap(text, 30).into_iter().take(ANSWERS.0 - 4).enumerate() {
        h.screen(ID, 3 + k, 1, &format!(" {l}"));
    }
    for (n, (text, _)) in all.iter().enumerate() {
        let lines = wrap(text, 28);
        for k in 0..ANSWERS.1 {
            let line = lines.get(k).map_or("", String::as_str);
            let mark = if k == 0 {
                format!("{}", n + 1)
            } else {
                " ".into()
            };
            let row = ANSWERS.0 + n * ANSWERS.1 + k;
            h.screen(ID, row, 4, &format!(" {mark} {line}"));
        }
    }
}
fn camera(h: &mut Hud, s: &Sim, pod: usize) {
    if s.room_view(pod).is_none() {
        h.screen(ID, 9, 2, "           NO SIGNAL");
    }
    let (air, bad) = air(s, pod);
    let style = if bad { 5 } else { 4 };
    h.screen(
        ID,
        20,
        style,
        &format!(" {:14.14} {air:>15.15}", s.room_name(pod)),
    );
    let fire = if s.burning(pod) { "FIRE" } else { "" };
    let style = if fire.is_empty() { 1 } else { 5 };
    h.screen(ID, 21, style, &format!(" {:16}{fire:>14}", life(s, pod)));
    h.screen(ID, 22, 4, " <  PREVIOUS           NEXT  >");
    h.screen(ID, 23, 3, "   CONTROLS FOR THIS ROOM");
}
/// Letters across the lists at the right.
const WIDTH: usize = ((32. - RIGHT) * 2.) as usize;
/// Plain lines at the right, one below the other: hot, name and value.
fn facts(p: &mut Picture, row: usize, all: &[(bool, &str, String)]) {
    for (k, (hot, name, value)) in all.iter().enumerate() {
        let row = (row + k) as f32;
        p.entry(RIGHT, row, WIDTH, if *hot { Print::Hot } else { Print::Plain }, name, value);
    }
}
fn money(c: f32) -> String {
    format!("{c:.0} CR")
}
/// What is known of the contact that the ship is locked onto.
pub fn contact(p: &mut Picture, s: &Sim, all: &[Blip], scale: f32) {
    let rim = [(false, "RIM", format!("{scale:.0} M"))];
    let Some(b) = all.iter().find(|b| Some(b.target) == s.lock) else {
        p.entry(RIGHT, 2., WIDTH, Print::Plain, "NOTHING LOCKED", "");
        p.entry(RIGHT, 3., WIDTH, Print::Plain, "CLICK A CONTACT", "");
        return facts(p, 5, &rim);
    };
    p.entry(RIGHT, 2., WIDTH, Print::HotPicked, b.name, "");
    let mut lines = vec![(false, "RANGE", format!("{:.0} M", b.range)), (false, "CLOSING", format!("{:+.1}", b.closing))];
    if let Some(n) = b.life {
        lines.push((n > 0, "ALIVE", n.to_string()));
    }
    if matches!(b.target, Target::Ship(_)) {
        lines.push((false, "SCANNED", format!("{:.0}%", s.depth() * 100.)));
    }
    lines.extend(rim);
    facts(p, 3, &lines);
}
/// The ship that is looked at, as far as the sensors aboard can tell.
pub fn ship(h: &mut Hud, s: &Sim) {
    let Some(o) = s.subject() else { return };
    let mut p = Picture(h.picture());
    let (end, rock) = (s.swept(), s.surveying_rock());
    let (layer, pick) = (s.nav.layer, s.nav.pick);
    let aim = s.nav_aim();
    let far = o.flight.pos.distance(s.flight.pos);
    let lines = s.scan_lines();
    if let Some(m) = s.other_model().filter(|_| s.read()) {
        crate::holo::draw(&mut p, &o.hull, &o.blueprint, &m, end);
        // The room under the pointer, the picked one, and those with people in them.
        let mut boxes: Vec<(usize, bool, Look)> = Vec::new();
        for l in lines.iter().filter(|_| layer == Layer::Crew) {
            if let Some(Pick::Room(pod)) = l.picks.first() {
                boxes.push((*pod, l.hot, Look::Outline));
            }
        }
        if let Some(Key::Part(Pick::Room(pod))) = aim {
            boxes.push((pod, false, Look::Outline));
        }
        if let Some(Pick::Room(pod)) = pick {
            boxes.push((pod, false, Look::Picked));
        }
        for (pod, hot, look) in boxes {
            if let Some(b) = s.other_box(pod) {
                shape(&mut p, &m, b, hot, look);
            }
        }
        if layer == Layer::Doors && s.system_sensor() {
            for (i, d) in o.hatches.iter().enumerate().filter(|d| (d.1.center.z as f32) < end) {
                let light = if d.outer { 7. } else { 5. };
                doorway(&mut p, &m, d, light, pick == Some(Pick::Door(i)));
            }
        }
        for e in s.shown_entries() {
            for part in e.parts.iter().filter(|q| q.at.z < end) {
                let c = m.place(part.at / 64.).0;
                let broken = part.left < 0.9;
                let r = if e.weapon { 2.6 } else { 1.6 };
                p.spot(c, r, e.weapon, if broken { 3. } else { 7. });
                if e.weapon && !broken {
                    p.frame(c, 4.4, true);
                }
            }
        }
        if matches!(layer, Layer::All | Layer::Crew) {
            for (c, hostile) in s.located().into_iter().filter(|c| c.0.z < end) {
                // Somebody standing up, with a head.
                let (c, foot) = (m.place(c / 64.).0, m.place(c / 64. - Vec3::Y * 0.3).0);
                p.stroke(c, foot, hostile, 7., 4., 0.);
                p.spot(c, 1.7, hostile, 7.);
            }
        }
        let aimed = match aim {
            Some(Key::Part(k)) => Some(k),
            _ => None,
        };
        for k in [aimed, pick].into_iter().flatten().filter(|k| !matches!(k, Pick::Room(_))) {
            if let Some(at) = s.spot_of(k) {
                p.frame(m.place(at).0, 7., false);
            }
        }
    }
    // What it is.
    p.plate(RIGHT, 1., 32. - RIGHT, 23., false, 0);
    p.plate(0., 1., 32., 1., false, 0);
    for (k, (l, name)) in LAYERS.iter().enumerate() {
        let (col, row) = (RIGHT + (k % 2) as f32 * WIDTH as f32 * 0.25, LAYERS_AT + k / 2);
        let look = Print::of(false, *l == layer);
        p.entry(col, row as f32, WIDTH / 2, look, name, "");
    }
    if !s.read() {
        let text = if s.scanning() { "SWEEPING" } else { "OUT OF RANGE" };
        p.entry(RIGHT, ROWS.0 as f32, WIDTH, Print::Hot, text, "");
        return facts(&mut p, ROWS.0 + 1, &[(false, "RANGE", format!("{far:.0} M"))]);
    }
    let head = match (layer, rock) {
        (_, true) => ("SEAMS", "VALUE"),
        (Layer::Crew, _) => ("ROOM", "ALIVE"),
        (Layer::Doors, _) => ("DOORS", ""),
        (Layer::Value, _) => ("PARTS", "VALUE"),
        _ => ("PARTS", "WHOLE"),
    };
    let missing = match layer {
        Layer::Crew if !rock => (!s.life_sensor()).then_some("LIFE SENSOR"),
        _ => (!s.system_sensor()).then_some("SYSTEM SENSOR"),
    };
    let first = ROWS.0;
    p.entry(RIGHT, first as f32 - 1., WIDTH, Print::Plain, head.0, head.1);
    if let Some(what) = missing {
        p.entry(RIGHT, first as f32, WIDTH, Print::Hot, &format!("NO {what}"), "");
    } else if lines.is_empty() {
        let text = if s.depth() < 1. { "SCANNING" } else { "NOTHING" };
        p.entry(RIGHT, first as f32, WIDTH, Print::Plain, text, "");
    }
    let (at, top) = s.listed_line(&lines);
    for (k, l) in lines.iter().enumerate().skip(top).take(ROWS.1) {
        let picked = Some(k) == at || aim == Some(Key::Entry(k));
        p.entry(RIGHT, (first + k - top) as f32, WIDTH, Print::of(l.hot, picked), &l.name, &l.note);
    }
    // More about what is picked, or else about all of it.
    let row = first + ROWS.1;
    let title = |p: &mut Picture, name: &str| p.entry(RIGHT, row as f32 + 0.5, WIDTH, Print::Picked, name, "");
    let row = row + 2;
    if let Some((e, part)) = s.picked_part() {
        title(&mut p, e.name);
        let mut all = vec![];
        if !rock {
            all.push((part.left < 0.9, "LEFT", format!("{:.0}%", part.left * 100.)));
            if let Pick::Part(pod) = part.pick {
                let q = &o.ship.pods[pod];
                let on = o.ship.supply && !o.ship.tripped && q.connected;
                all.push((false, "POWER", if on { "ON" } else { "OFF" }.into()));
                if e.weapon {
                    all.push((false, "ROUNDS", format!("{:.0}", q.rounds)));
                }
            }
        }
        all.push((false, "WORTH", money(part.price)));
        return facts(&mut p, row, &all);
    }
    match pick {
        Some(Pick::Room(pod)) if !rock => {
            title(&mut p, s.other_room_name(pod));
            let mut all = vec![];
            if s.life_sensor() {
                let inside = |c: &(Vec3, bool)| o.ship.tile_pod(c.0) == Some(pod);
                let n = s.located().iter().filter(|c| inside(c)).count();
                all.push((n > 0, "ALIVE", n.to_string()));
            }
            if s.system_sensor() {
                let air = o.cabin.as_ref().map_or(0., |c| c.air.pressure(pod));
                all.push((air < LOW, "AIR", format!("{air:.2} {}%", s.air_share(air))));
                let on = o.ship.supply && !o.ship.tripped && o.ship.pods[pod].connected;
                all.push((!on, "POWER", if on { "ON" } else { "OFF" }.into()));
            }
            facts(&mut p, row, &all);
        }
        Some(Pick::Door(i)) if o.hatches.len() > i => {
            title(&mut p, if o.hatches[i].outer { "WAY IN" } else { "DOOR" });
            let sides = s.other_sides(i).into_iter().flatten();
            let mut all: Vec<_> = sides.map(|pod| (false, s.other_room_name(pod), String::new())).collect();
            let d = &o.hatches[i];
            let lock = if d.locked { "LOCKED" } else { "UNLOCKED" };
            all.push((d.locked, if d.closing { "SHUT" } else { "OPEN" }, lock.into()));
            facts(&mut p, row, &all);
        }
        _ => {
            title(&mut p, s.other_name());
            let mut all = vec![(false, "RANGE", format!("{far:.0} M"))];
            if s.depth() < 1. {
                all.push((true, "SCANNING", format!("{:.0}%", s.depth() * 100.)));
            }
            let n = s.head_count().unwrap_or(0);
            all.push((n > 0, "ALIVE", n.to_string()));
            if let Some(v) = s.survey_of_other().filter(|_| s.depth() >= 1.) {
                all.push((false, if rock { "ROCK" } else { "HULL" }, format!("{:.0} T", v.tonnes)));
                all.push((false, "WORTH", money(v.total())));
            }
            facts(&mut p, row, &all);
        }
    }
}
/// The outline of a doorway, filled in while it is shut.
fn doorway(p: &mut Picture, m: &Model, h: &nominal::hatch::Hatch, light: f32, chosen: bool) {
    let c = (h.center.as_vec3() + 0.5) / 64.;
    let hot = h.locked || h.dead;
    let (a, b) = [(Vec3::Z, Vec3::Y), (Vec3::X, Vec3::Z), (Vec3::X, Vec3::Y)][h.axis];
    let round = |size: f32| {
        [
            (-1., -0.45),
            (-0.45, -1.),
            (0.45, -1.),
            (1., -0.45),
            (1., 0.45),
            (0.45, 1.),
            (-0.45, 1.),
            (-1., 0.45),
        ]
        .map(|(x, y): (f32, f32)| m.place(c + (a * x + b * y) * size).0)
    };
    let edge = round(0.24);
    for k in 0..8 {
        p.stroke(edge[k], edge[(k + 1) % 8], hot, light, 1.6, 0.);
    }
    if h.closing {
        p.tint(&edge, hot, if light > 6. { 3. } else { 1. });
    }
    if chosen {
        let ring = round(0.32);
        for k in 0..8 {
            p.stroke(ring[k], ring[(k + 1) % 8], hot, 7., 3., 0.);
        }
    }
}
fn rooms(h: &mut Hud, s: &Sim, pod: usize) {
    let p = &s.ship.pods[pod];
    let (air, bad) = air(s, pod);
    let on = s.ship.supply && !s.ship.tripped && p.connected;
    let power = match (s.linked(pod), on, p.pack && p.charge > 0.) {
        (false, ..) => "NO LINK",
        (_, true, _) => "POWER ON",
        (.., true) => "ON BATTERY",
        _ => "NO POWER",
    };
    let mut half = |row, right: bool, style, text: &str| {
        h.cells(
            ID,
            row,
            right as usize * 16,
            style,
            &format!(" {text:15.15}"),
        );
    };
    half(NAME + 1, false, if bad { 5 } else { 1 }, &air);
    half(NAME + 1, true, if on { 1 } else { 5 }, power);
    let valve = s.valve_of(pod);
    if let Some(v) = valve {
        let text = if v.open {
            "O2 VALVE OPEN"
        } else {
            "O2 VALVE SHUT"
        };
        half(ORDERS, false, if v.open { 4 } else { 5 }, text);
        let lock = s.airlock(pod).is_some();
        let (style, text) = match (s.unsure(Key::Vent), lock) {
            (true, _) => (2, "SURE? CLICK"),
            (_, true) if s.switch_fills(pod) => (5, "LET AIR IN"),
            (_, true) => (4, "PUMP AIR OUT"),
            _ if s.dumping(pod) => (5, "STOP VENTING"),
            _ => (4, "VENT TO SPACE"),
        };
        half(ORDERS, true, style, text);
    }
    half(MORE, false, 4, "VIEW CAMERA");
    match (s.known(), s.unsure(Key::TakeOver)) {
        (false, true) => half(MORE, true, 2, "SURE? CLICK"),
        (false, _) => half(MORE, true, 5, "TAKE OVER DOORS"),
        _ if s.locked_up() => half(MORE, true, 5, "UNLOCK SHIP"),
        _ => half(MORE, true, 4, "LOCK SHIP"),
    }
    let door = s.door();
    if let Some(w) = &door {
        let (leaf, style) = match (s.unsure(Key::Door(w.hatch)), w.dead, w.open) {
            _ if w.sealed => ("BOARDED UP", 4),
            (true, ..) => ("SURE? CLICK", 2),
            (_, true, _) => ("WRECKED", 5),
            (.., true) => ("SHUT DOOR", 4),
            _ => ("OPEN DOOR", 4),
        };
        half(LEAF, false, style, leaf);
        match w.locked {
            true => half(LEAF, true, 5, "UNLOCK DOOR"),
            false => half(LEAF, true, 4, "LOCK DOOR"),
        }
    }
    half(LAST, false, 4, "SHUT ALL DOORS");
    half(LAST, true, 4, "TURN VIEW");
    let fire = if s.burning(pod) { "FIRE  " } else { "" };
    let temp = format!("{fire}{:.0} C", p.temp);
    let style = if fire.is_empty() { 3 } else { 5 };
    h.screen(
        ID,
        NAME,
        style,
        &format!(" {:20.20}{temp:>10}", s.room_name(pod)),
    );
    let text = door.as_ref().map_or("NO DOORS".into(), |w| {
        let state = if w.open { "OPEN" } else { "SHUT" };
        format!("{} {:.16} {state}", w.side, w.to)
    });
    h.screen(ID, DOOR, 3, &format!(" < {text:26.26} >"));
    h.screen(ID, 23, 1, &format!(" {:16}A D W S TURN", life(s, pod)));
    let wide = s.wide();
    let zoom = if wide { "ZOOM IN" } else { "WHOLE SHIP" };
    h.cells(ID, 1, 21, 4, &format!("{zoom:>10} "));
    let Some(m) = s.model() else { return };
    let mut p = Picture(h.picture());
    let valves = s.valves();
    for room in s.rooms() {
        let Some(b) = s.room_box(room) else { continue };
        let look = match (room == pod, s.level(room, pod)) {
            (true, _) => Look::Chosen,
            (_, true) => Look::Near,
            _ => Look::Far,
        };
        shape(&mut p, &m, b, s.troubled(room, &valves), look);
        if room == pod || s.dumping(room) {
            let share = s.valve_of(room).map_or(0., |v| v.air / 0.2);
            breath(&mut p, &m, b, share, s.dumping(room).then_some(s.timer));
        }
    }
    let chosen = door.map(|w| w.hatch);
    for (i, h) in s.hatches.iter().enumerate() {
        let own = s.beside(i).contains(&pod);
        if !own && !s.door_shown(i) {
            continue;
        }
        doorway(&mut p, &m, h, if own { 7. } else { 4. }, Some(i) == chosen);
    }
    if s.scanned().is_some() {
        for (_, at) in s.living() {
            if s.ship.tile_pod(at).is_some() {
                p.spot(m.place(at / 64.).0, 2., true, 7.);
            }
        }
    }
    // Nothing of it goes over the text.
    p.keep(8 * NAME, 21 * 8);
}
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Chosen,
    /// Only lines, over the hull of another ship.
    Picked,
    Outline,
    /// On the same deck.
    Near,
    Far,
}
/// A room, a little apart from its neighbors. Its walls can be seen through.
fn shape(p: &mut Picture, m: &Model, b: (Vec3, Vec3), hot: bool, look: Look) {
    let (lo, hi) = (b.0 + 0.04, b.1 - 0.04);
    let corner = |k: usize| {
        let high = |n: usize| (k >> n & 1) as f32;
        lo + (hi - lo) * Vec3::new(high(0), high(1), high(2))
    };
    let deep = |k: usize| m.place(corner(k)).1;
    let far = (0..8).min_by(|a, b| deep(*a).total_cmp(&deep(*b))).unwrap();
    let tinted = look == Look::Chosen || hot && look == Look::Near;
    // The three walls away from the viewer.
    for n in (0..3).filter(|_| tinted) {
        let (a, b) = (1 << ((n + 1) % 3), 1 << ((n + 2) % 3));
        let wall = [far, far ^ a, far ^ a ^ b, far ^ b].map(|k| m.place(corner(k)).0);
        p.tint(&wall, hot, if n == 1 { 2. } else { 1. });
    }
    let (light, wide) = match look {
        Look::Chosen | Look::Picked => (7., 3.),
        Look::Outline => (6., 1.8),
        Look::Near => (4., 1.6),
        Look::Far => (2., 1.2),
    };
    for k in 0..8usize {
        for n in (0..3).filter(|n| k >> n & 1 == 0) {
            let q = k | 1 << n;
            let back = k == far || q == far;
            if back && look == Look::Far {
                continue;
            }
            let (light, wide) = if back {
                (light * 0.4, 1.2)
            } else {
                (light, wide)
            };
            let (a, b) = (m.place(corner(k)).0, m.place(corner(q)).0);
            p.stroke(a, b, hot, light, wide, 0.);
        }
    }
}
/// Specks for the air in a room. They stream out of the top while it is vented.
fn breath(p: &mut Picture, m: &Model, b: (Vec3, Vec3), share: f32, vent: Option<f32>) {
    let size = b.1 - b.0;
    let n = (size.element_product() * 90.).min(500.) as i32;
    for k in 0..n {
        // Spread evenly, in no visible order.
        let q = (Vec3::new(0.7549, 0.5698, 0.4302) * k as f32).fract();
        let at = b.0 + size * (q * 0.84 + 0.08);
        // No room for them in the distance.
        if m.size > 30. && (k as f32 + 0.5) / (n as f32) < share {
            p.spot(m.place(at).0, 0.4, false, 5.);
        }
        if let Some(t) = vent.filter(|_| k % 2 == 0) {
            let up = (t * 0.7 + q.x).fract();
            let from = at.with_y(b.1.y);
            let trail = |y: f32| m.place(from + Vec3::Y * y).0;
            let light = 7. * (1. - up);
            p.stroke(
                trail(up * 0.9),
                trail(up * 0.9 + 0.14),
                true,
                light,
                1.6,
                0.,
            );
        }
    }
}
