//! Draws the pages of the sensor station that are not the radar.
use crate::{
    hud::Hud,
    radar::{Picture, ID},
};
use glam::{Vec2, Vec3};
use nominal::{
    journey::{Kind, Run, SIZE},
    life::{Supply, LOW},
    sensors::{
        wrap, Key, Model, Page, ANSWERS, CHART, DEPART, DOOR, LAST, LEAF, MORE, NAME, ORDERS, PAGES, TABS,
        VIEWS,
    },
    sim::Sim,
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
        Page::Radar | Page::Scan => {
            let text = match s.scanned() {
                Some(m) if s.scanning() => format!("       SCANNING   {m:4.0} M"),
                _ => String::new(),
            };
            put(23, &text);
        }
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
    if page != Page::Camera {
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
            let text = format!("AIR {:.2} {}", v.air, v.supply.label());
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
        Page::Scan => return scan(h, s),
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
    } else if s.story().is_some_and(|t| t.tracked.is_some()) {
        let sure = s.unsure(Key::Drop);
        h.screen(ID, DEPART, 4, if sure { " TOUCH AGAIN TO GIVE IT UP" } else { " GIVE UP THIS TASK" });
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
fn system(h: &mut Hud, s: &Sim, run: &Run) {
    let aim = match s.nav_aim() {
        Some(Key::Course(k)) => Some(k),
        _ => None,
    };
    let at = |k: usize| point(run.stops[k].pos);
    let way = run.dest.map_or(Vec::new(), |d| s.course(d));
    // The outpost shows once there is something for it.
    let shown = |k: usize| run.stops[k].kind != Kind::Outpost || (0..run.stops.len()).any(|d| run.stops[d].on == Some(k) && run.stops[d].kind == Kind::Freight && d == run.at) || k == run.at;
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
    for (k, t) in run.stops.iter().enumerate().filter(|t| shown(t.0)) {
        let hot = way.contains(&k);
        let light = if t.seen && !t.kind.port() { 2. } else { 7. };
        icon(&mut p, t.kind, at(k), 5.5, hot, light);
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
    let Some(k) = aim.or(run.dest).or((!run.warp).then_some(run.at)) else {
        return;
    };
    let t = &run.stops[k];
    h.screen(ID, 16, 3, &format!(" {:.30}", run.title(k)));
    let ahead = s.course(k);
    let text = if k == run.at {
        " YOU ARE HERE".into()
    } else if !run.open(k) {
        " NOTHING MORE TO DO THERE".into()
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
    let lines: Vec<String> = match (&t.offer, t.kind) {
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
        &format!(" {:14.14}{air:>16.16}", s.room_name(pod)),
    );
    let fire = if s.burning(pod) { "FIRE" } else { "" };
    let style = if fire.is_empty() { 1 } else { 5 };
    h.screen(ID, 21, style, &format!(" {:16}{fire:>14}", life(s, pod)));
    h.screen(ID, 22, 4, " <  PREVIOUS           NEXT  >");
    h.screen(ID, 23, 3, "   CONTROLS FOR THIS ROOM");
}
/// The ship nearby, as far as the sensors aboard can tell.
fn scan(h: &mut Hud, s: &Sim) {
    let button = |h: &mut Hud, text| h.screen(ID, 23, 3, text);
    if !s.sensing() {
        return h.screen(ID, 9, 2, "        SENSORS OFFLINE");
    }
    let Some(o) = s.subject() else {
        return h.screen(ID, 9, 1, "       NO SHIP TO SCAN");
    };
    let far = o.flight.pos.distance(s.flight.pos);
    h.screen(ID, 1, 3, &format!(" {:19.19}", s.other_name()));
    h.cells(ID, 1, 21, 4, " TURN VIEW ");
    if !s.read() {
        let text = match s.scanned() {
            Some(m) if s.scanning() => format!("       SCANNING   {m:4.0} M"),
            Some(_) => "          OUT OF RANGE".into(),
            None => "        NOT SCANNED YET".into(),
        };
        h.screen(ID, 9, 1, &text);
        h.screen(ID, 11, 1, &format!("          {far:6.0} M AWAY"));
        return button(h, "           SCAN IT");
    }
    let n = s.head_count().unwrap_or(0);
    let crew = match n {
        0 => "NOBODY ABOARD".to_owned(),
        n => format!("{n} ABOARD"),
    };
    h.screen(ID, 12, 5, &format!(" {crew:18}{far:8.0} M"));
    let (survey, people) = (s.survey_of_other(), s.located());
    let (at, top) = s.listed_part();
    let (first, rows) = nominal::scan::ROWS;
    if let Some(v) = survey {
        let rock = s.surveying_rock();
        let head = match rock {
            true => " SEAMS                     VALUE",
            false => " PARTS            WHOLE    VALUE",
        };
        h.screen(ID, 13, 1, head);
        for (k, e) in v.entries.iter().enumerate().skip(top).take(rows) {
            let style = match (k == at, e.weapon) {
                (true, _) => 3,
                (_, true) => 5,
                _ => 4,
            };
            let share = match rock {
                true => String::new(),
                false => format!("{}/{}", e.whole, e.count),
            };
            let text = format!(" {:17.17}{share:>5}{:9.0}", e.name, e.price);
            h.screen(ID, first + k - top, style, &text);
        }
        let hull = format!("{} {:.0} T", if rock { "ROCK" } else { "HULL" }, v.tonnes);
        h.screen(ID, 22, 1, &format!(" {hull:13}ALL {:10.0} CR", v.total()));
    } else {
        h.screen(ID, 16, 1, " FIT A SYSTEM SENSOR TO LIST");
        h.screen(ID, 17, 1, " WEAPONS, SYSTEMS AND VALUE");
    }
    if !s.life_sensor() {
        let row = if survey.is_some() { 11 } else { 19 };
        h.screen(ID, row, 1, " FIT A LIFE SENSOR TO SEE WHERE");
        if survey.is_none() {
            h.screen(ID, 20, 1, " PEOPLE ARE");
        }
    }
    button(h, "            SCAN AGAIN");
    let Some(m) = s.other_model() else { return };
    let mut p = Picture(h.picture());
    for b in s.other_rooms() {
        shape(&mut p, &m, b, false, Look::Near);
    }
    for (k, e) in survey.iter().flat_map(|v| v.entries.iter().enumerate()) {
        for c in &e.at {
            let c = m.place(*c / 64.).0;
            let (r, light) = if k == at { (2.4, 7.) } else { (1.2, 5.) };
            p.spot(c, r, e.weapon, light);
            if k == at {
                p.frame(c, 5., e.weapon);
            }
        }
    }
    for (c, hostile) in people {
        // Somebody standing up, with a head.
        let (c, foot) = (m.place(c / 64.).0, m.place(c / 64. - Vec3::Y * 0.3).0);
        p.stroke(c, foot, hostile, 7., 3., 0.);
        p.spot(c, 1.3, hostile, 7.);
    }
    p.keep(8 * 11, 0);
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
        let c = (h.center.as_vec3() + 0.5) / 64.;
        let hot = h.locked || h.dead;
        // The outline of the opening, filled in while it is shut.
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
        let light = if own { 7. } else { 4. };
        for k in 0..8 {
            p.stroke(edge[k], edge[(k + 1) % 8], hot, light, 1.6, 0.);
        }
        if h.closing {
            p.tint(&edge, hot, if own { 3. } else { 1. });
        }
        if Some(i) == chosen {
            let ring = round(0.32);
            for k in 0..8 {
                p.stroke(ring[k], ring[(k + 1) % 8], hot, 7., 3., 0.);
            }
        }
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
        Look::Chosen => (7., 3.),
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
