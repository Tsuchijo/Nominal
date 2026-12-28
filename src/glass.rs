//! Draws the pages of the sensor station that are not the radar.
use crate::{
    hud::Hud,
    radar::{Picture, ID},
};
use glam::Vec3;
use nominal::{
    life::{Supply, LOW},
    sensors::{Key, Model, Page, DOOR, LAST, LEAF, MORE, NAME, ORDERS, PAGES},
    sim::Sim,
};
pub fn tabs(h: &mut Hud, s: &Sim) {
    for (k, (page, name)) in PAGES.iter().enumerate() {
        let style = if s.nav.page == *page { 3 } else { 4 };
        let (col, wide) = [(0, 11), (11, 11), (22, 10)][k];
        h.cells(ID, 0, col, style, &format!(" {name:0$.0$}", wide - 1));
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
pub fn draw(h: &mut Hud, s: &Sim) {
    let Some(pod) = s.chosen() else {
        h.screen(ID, 9, 1, "     NO ROOMS TO SHOW");
        return;
    };
    match s.nav.page {
        Page::Camera => camera(h, s, pod),
        _ => rooms(h, s, pod),
    }
}
fn camera(h: &mut Hud, s: &Sim, pod: usize) {
    if s.nav_view().is_none() {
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
    let wide = s.turned()[2] > 0.5;
    let zoom = if wide { "ZOOM IN" } else { "WHOLE SHIP" };
    h.cells(ID, 1, 21, 4, &format!("{zoom:>10} "));
    let Some(m) = s.model() else { return };
    let mut p = Picture(h.picture());
    let valves = s.valves();
    let all = s.rooms();
    for room in &all {
        let Some(b) = s.room_box(*room) else { continue };
        let hot = s.troubled(*room, &valves);
        let gap = match (*room == pod, s.level(*room, pod)) {
            (true, _) => 1,
            (_, true) if wide => 1,
            (_, true) => 2,
            _ => 5,
        };
        frame(&mut p, &m, b, hot, gap, *room == pod);
        let share = s.valve_of(*room).map_or(0., |v| v.air / 0.2);
        if *room == pod || s.dumping(*room) {
            breath(&mut p, &m, b, share, s.dumping(*room).then_some(s.timer));
        }
    }
    let chosen = door.map(|w| w.hatch);
    for (i, h) in s.hatches.iter().enumerate() {
        if !s.door_shown(i) {
            continue;
        }
        let c = (h.center.as_vec3() + 0.5) / 64.;
        let hot = h.locked || h.dead;
        // A frame in the wall, filled in while it is shut.
        let (a, b) = [(Vec3::Z, Vec3::Y), (Vec3::X, Vec3::Z), (Vec3::X, Vec3::Y)][h.axis];
        let corner = |x: f32, y: f32| m.place(c + (a * x + b * y) * 0.2).0;
        let round = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|k| corner(k.0, k.1));
        for k in 0..4 {
            p.line(round[k], round[(k + 1) % 4], hot, 1);
        }
        if h.closing {
            let n = (m.size * 0.1).max(2.) as i32;
            for k in -n..=n {
                let y = k as f32 / n as f32;
                p.line(corner(-1., y), corner(1., y), hot, 1);
            }
        }
        if Some(i) == chosen {
            p.frame(m.place(c).0, (m.size * 0.3).max(6.), true);
        }
    }
    if s.scanned().is_some() {
        for (_, at) in s.living() {
            if s.ship.tile_pod(at).is_some() {
                p.block(m.place(at / 64.).0, 1, true);
            }
        }
    }
    // Nothing of it goes over the text.
    p.keep(8 * NAME, 21 * 8);
}
/// The edges of a room, a little apart from its neighbors. Those at the back are
/// fainter.
fn frame(p: &mut Picture, m: &Model, b: (Vec3, Vec3), hot: bool, gap: usize, bold: bool) {
    let (lo, hi) = (b.0 + 0.06, b.1 - 0.06);
    let corner = |k: usize| {
        let high = |n: usize| (k >> n & 1) as f32;
        lo + (hi - lo) * Vec3::new(high(0), high(1), high(2))
    };
    let far = (0..8).min_by(|a, b| {
        let d = |k: usize| m.place(corner(k)).1;
        d(*a).total_cmp(&d(*b))
    });
    for k in 0..8usize {
        for n in (0..3).filter(|n| k >> n & 1 == 0) {
            let q = k | 1 << n;
            let (a, b) = (m.place(corner(k)).0, m.place(corner(q)).0);
            let back = Some(k) == far || Some(q) == far;
            if back && !bold {
                continue;
            }
            p.line(a, b, hot, if back { gap + 3 } else { gap });
            if bold && !back {
                p.line(a + glam::Vec2::Y, b + glam::Vec2::Y, hot, 1);
            }
        }
    }
}
/// Specks for the air in a room. They stream out of the top while it is vented.
fn breath(p: &mut Picture, m: &Model, b: (Vec3, Vec3), share: f32, vent: Option<f32>) {
    let size = b.1 - b.0;
    let n = (size.element_product() * 70.).min(420.) as i32;
    for k in 0..n {
        // Spread evenly, in no visible order.
        let q = (Vec3::new(0.7549, 0.5698, 0.4302) * k as f32).fract();
        let at = b.0 + size * (q * 0.8 + 0.1);
        if (k as f32 + 0.5) / (n as f32) < share {
            p.dot(m.place(at).0, false);
        }
        if let Some(t) = vent.filter(|_| k % 3 == 0) {
            let up = (t * 0.7 + q.x).fract();
            let from = at.with_y(b.1.y);
            let trail = |y: f32| m.place(from + Vec3::Y * y).0;
            p.line(trail(up * 0.8), trail(up * 0.8 + 0.12), true, 1);
        }
    }
}
