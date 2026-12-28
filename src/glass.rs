//! Draws the pages of the sensor station that are not the radar.
use crate::{
    hud::Hud,
    radar::{Picture, ID},
};
use glam::{IVec3, Vec2};
use nominal::{
    life::{Supply, LOW},
    sensors::{Key, Page, DECK, DOORS, LOCK, PAGES, VALVE, VENT, VIEW},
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
    let power = match (on, p.pack && p.charge > 0.) {
        (true, _) => "POWER ON",
        (_, true) => "ON BATTERY",
        _ => "NO POWER",
    };
    let mut side = |row, style, text: &str| {
        h.cells(ID, row, 16, style, &format!("{text:16.16}"));
    };
    side(2, 3, &format!(" {}", s.room_name(pod)));
    side(3, if bad { 5 } else { 1 }, &format!(" {air}"));
    let fire = s.burning(pod);
    let temp = format!(" {:.0} C{}", p.temp, if fire { "    FIRE" } else { "" });
    side(4, if fire { 5 } else { 1 }, &temp);
    side(5, if on { 1 } else { 5 }, &format!(" {power}"));
    if s.linked(pod) {
        side(6, 1, &format!(" {}", life(s, pod)));
    } else {
        side(6, 5, " NO LINK");
    }
    let valve = s.valve_of(pod);
    let open = valve.is_some_and(|v| v.open);
    if valve.is_some() {
        let text = if open {
            " O2 VALVE  OPEN"
        } else {
            " O2 VALVE  SHUT"
        };
        side(VALVE, if open { 4 } else { 5 }, text);
        let lock = s.airlock(pod).is_some();
        let (style, text) = match (s.unsure(Key::Vent), lock) {
            (true, _) => (2, " SURE? CLICK"),
            (_, true) if s.switch_fills(pod) => (5, " LET AIR IN"),
            (_, true) => (4, " PUMP AIR OUT"),
            _ if s.dumping(pod) => (5, " STOP VENTING"),
            _ => (4, " VENT TO SPACE"),
        };
        side(VENT, style, text);
    }
    side(VIEW, 4, " VIEW CAMERA");
    let Some(plan) = s.plan() else { return };
    let decks = plan.span.1.y - plan.span.0.y + 1;
    if decks > 1 {
        let n = plan.deck - plan.span.0.y + 1;
        side(DECK, 4, &format!(" DECK {n} OF {decks}  >"));
    }
    let (row, taking) = (DOORS.0 - 1, s.unsure(Key::TakeOver));
    match (s.known(), taking) {
        (false, true) => h.screen(ID, row, 2, " SURE? CLICK AGAIN"),
        (false, _) => h.screen(ID, row, 5, " NOT YOUR DOORS  /  TAKE OVER"),
        _ => {
            h.screen(ID, row, 5, " SHUT THESE");
            let all = if s.locked_up() {
                "UNLOCK SHIP"
            } else {
                "LOCK SHIP"
            };
            h.cells(ID, row, 16, 5, &format!(" {all:15}"));
        }
    }
    let ways = s.ways(pod);
    let wide = ways.len() <= DOORS.1;
    for (n, w) in ways.iter().take(2 * DOORS.1).enumerate() {
        let state = match (s.unsure(Key::Door(w.hatch)), w.dead, w.open) {
            (true, ..) => "SURE",
            (_, true, _) => "DEAD",
            (.., true) => "OPEN",
            _ => "SHUT",
        };
        let style = match state {
            "SURE" => 2,
            "DEAD" => 5,
            "OPEN" if w.space => 5,
            "OPEN" => 3,
            _ => 4,
        };
        let (row, col) = (DOORS.0 + n % DOORS.1, n / DOORS.1 * 16);
        let text = if wide {
            format!(" {:5}{:15.15} {state:4}", w.side, w.to)
        } else {
            format!(" {:4} {:3.3} {state:3.3}", w.side, w.to)
        };
        h.cells(ID, row, col, style, &text);
        let lock = if w.locked { 5 } else { 4 };
        match (wide, w.locked) {
            (true, true) => h.cells(ID, row, LOCK, lock, "LOCKED"),
            (true, _) => h.cells(ID, row, LOCK, lock, " LOCK "),
            (_, true) => h.cells(ID, row, col + 13, lock, "LKD"),
            _ => h.cells(ID, row, col + 13, lock, " - "),
        }
    }
    h.screen(ID, 23, 1, " CLICK A ROOM, DOOR OR LOCK");
    let valves = s.valves();
    let tiles: Vec<(IVec3, usize)> = s.room_tiles().collect();
    let mut p = Picture(h.picture());
    let size = plan.size;
    for &(t, room) in tiles.iter().filter(|t| t.0.y == plan.deck) {
        let hot = s.troubled(room, &valves);
        let c = plan.place((t.as_vec3() + 0.5) * 64.);
        let half = size * 0.5 - 1.;
        for d in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            if tiles.contains(&(t + d, room)) {
                continue;
            }
            let (out, along) = (
                Vec2::new(d.x as f32, d.z as f32),
                Vec2::new(d.z as f32, d.x as f32),
            );
            let mid = c + out * half;
            // A door is a gap in the wall, with a bar across while it is shut.
            let face = (t.as_vec3() + 0.5 + d.as_vec3() * 0.5) * 64.;
            let door = s
                .hatches
                .iter()
                .find(|h| h.axis != 1 && h.center.as_vec3().distance(face) < 12.);
            let gap = if door.is_some() { half * 0.45 } else { 0. };
            for k in [-1., 1.] {
                p.line(mid + along * gap * k, mid + along * half * k, hot, 1);
            }
            if door.is_some_and(|h| h.closing) {
                let bar = mid - out;
                // Thicker if it is locked.
                let more = if door.is_some_and(|h| h.locked) {
                    2.
                } else {
                    1.
                };
                for q in [bar, bar - out, bar - out * more] {
                    p.line(q - along * gap, q + along * gap, hot, 1);
                }
            }
        }
        if room == pod {
            // Hatching over the chosen room.
            let n = half as i32 - 3;
            for (a, b) in (-n..=n).flat_map(|a| (-n..=n).map(move |b| (a, b))) {
                if (a + b).rem_euclid(5) == 0 {
                    p.dot(c + Vec2::new(a as f32, b as f32), hot);
                }
            }
        }
    }
    if s.scanned().is_some() {
        for (_, at) in s.living() {
            let on = s.ship.tile_pod(at).is_some();
            if on && (at.y / 64.).floor() as i32 == plan.deck {
                p.block(plan.place(at), 1, true);
            }
        }
    }
}
