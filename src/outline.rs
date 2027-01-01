//! What the sensors add to the picture of whichever camera is being looked through:
//! outlines of people through walls, and what point defense covers.
use crate::radar::{frame, project};
use glam::{Quat, Vec2, Vec3};
use nominal::{
    ship::Role,
    sim::{Mode, Sim},
    torpedo::{open, COVER},
    tune::GUARD_RANGE,
};
use std::f32::consts::TAU;
/// Rounded bars that can be drawn at once, six to a person.
pub const BONES: usize = 60;
/// Lines that can be drawn at once, for four turrets.
pub const LINES: usize = 4 * TURRET;
/// Lines to a turret: around the edge, out to it, and over the top.
const TURRET: usize = AROUND + SPOKES + OVER * STEPS;
const AROUND: usize = 24;
const SPOKES: usize = 8;
const OVER: usize = 4;
const STEPS: usize = 6;
/// Rows of the buffer: counts, the corners of the picture, two for each bar, one for
/// each line and one for how bright every four of those are.
pub const ROWS: usize = LINES_AT + LINES + LINES / 4;
const LINES_AT: usize = 3 + 2 * BONES;
/// Nobody is ever thinner than this, as a share of half the view.
const LEAST: f32 = 0.0022;
/// Everything resolve.wgsl needs, or nothing to draw.
pub fn rows(s: &Sim) -> Option<[[f32; 4]; ROWS]> {
    if s.on_screens() {
        let (eye, turn, lens) = s.sight()?;
        let screen = s.monitors()?[0];
        let (place, scale) = frame(s)?;
        let wide = screen.size.x / screen.size.y;
        draw(s, false, (eye, turn, lens), wide, scale, place)
    } else {
        None
    }
}
fn draw(
    s: &Sim,
    inside: bool,
    (eye, turn, lens): (Vec3, Quat, f32),
    wide: f32,
    scale: f32,
    place: impl Fn(Vec2) -> Option<Vec2>,
) -> Option<[[f32; 4]; ROWS]> {
    let mut out = [[0.; 4]; ROWS];
    let corner = |x: f32, y: f32| place(Vec2::new(x * wide, y));
    let (a, b) = (corner(-1., -1.)?, corner(1., -1.)?);
    let (c, d) = (corner(1., 1.)?, corner(-1., 1.)?);
    out[1] = [a.x, a.y, b.x, b.y];
    out[2] = [c.x, c.y, d.x, d.y];
    let mut people = s.outlined(inside);
    // The nearest ones, if there are too many.
    people.sort_by(|a, b| a.0.eye.distance(eye).total_cmp(&b.0.eye.distance(eye)));
    let mut n = 0;
    for (k, (f, hostile)) in people.iter().enumerate() {
        for (_, p, q, r) in f.bones() {
            let at = |p: Vec3| {
                let depth = -(turn.inverse() * (p - eye)).z;
                let on = place(project(lens, turn, p - eye)?)?;
                Some((on, (r / (depth * lens) * scale).max(LEAST)))
            };
            let (Some((p, thick)), Some((q, thin))) = (at(p), at(q)) else {
                continue;
            };
            if n < BONES {
                out[3 + 2 * n] = [p.x, p.y, q.x, q.y];
                out[4 + 2 * n] = [thick, thin, k as f32, *hostile as u8 as f32];
                n += 1;
            }
        }
    }
    out[0][0] = n as f32;
    let mut m = 0;
    let lines = match s.mode {
        Mode::Console(Role::Weapons) => {
            let mut all = painted(s, turn);
            all.extend(cover(s));
            all
        }
        Mode::Console(Role::Bridge) => hoops(s).0,
        Mode::Console(Role::Drone) => cradle(s),
        _ => Vec::new(),
    };
    {
        for (a, b, light) in lines {
            let [a, b] = [a, b].map(|p| turn.inverse() * (p - eye));
            let Some((a, b)) = trim(a, b, lens, wide) else {
                continue;
            };
            if let (Some(a), Some(b), true) = (place(a), place(b), m < LINES) {
                out[LINES_AT + m] = [a.x, a.y, b.x, b.y];
                out[LINES_AT + LINES + m / 4][m % 4] = light;
                m += 1;
            }
        }
    }
    out[0][1] = m as f32;
    (n + m > 0).then_some(out)
}
/// How far ahead the hoops are, in metres, and whether that is written on them.
const HOOPS: [(f32, bool); 6] = [(10., true), (20., true), (40., true), (70., false), (110., true), (170., false)];
/// Frames as large as the ship looks along the chosen camera, where it is about to be if
/// it goes on drifting the way it does, or straight ahead of the camera while it lies still. Blue, which is what
/// brightness below 0 stands for. Then the places of labels, and what those say.
pub fn hoops(s: &Sim) -> (Vec<(Vec3, Vec3, f32)>, Vec<(Vec3, String)>) {
    let (mut lines, mut labels) = (Vec::new(), Vec::new());
    if !s.path || s.mode != Mode::Console(Role::Bridge) || !s.on_screens() || s.trip().is_some() {
        return (lines, labels);
    }
    let view = s.outlook();
    let (ahead, drift) = (view * Vec3::NEG_Z, s.slip());
    let speed = drift.length();
    // Swings over to the drift as that builds up.
    let way = (drift + ahead * (0.4 - speed).max(0.)).normalize_or(ahead);
    // Square to the picture and as large as the ship is from there, so that turning does
    // not change their shape.
    let (side, up) = (view * Vec3::X, view * Vec3::Y);
    let (middle, half) = s.extent();
    let reach = |d: Vec3| d.abs().dot(half);
    let (x, y) = (side * reach(side), up * reach(up));
    let sure = (speed / 0.4).clamp(0.5, 1.);
    for (k, (far, named)) in HOOPS.into_iter().enumerate() {
        let c = middle + way * (reach(ahead) + far * 20.);
        let light = -sure * (1. - 0.11 * k as f32);
        for (a, b) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
            let corner = c + x * a + y * b;
            lines.push((corner, corner - x * a * 0.45, light));
            lines.push((corner, corner - y * b * 0.45, light));
        }
        if named {
            let text = match far / speed {
                t if speed > 0.4 && t < 600. => format!("{far:.0} M  {t:.0} S"),
                _ => format!("{far:.0} M"),
            };
            labels.push((c + x + y, text));
        }
    }
    (lines, labels)
}
/// Brackets around the parts that the system sensor has found: dim ones around those
/// without power, and large red ones around the one that is to be hit.
fn painted(s: &Sim, turn: Quat) -> Vec<(Vec3, Vec3, f32)> {
    let mut lines = Vec::new();
    for m in s.painted() {
        let on = matches!(m.power, nominal::ship::Power::On);
        let (size, light) = match m.picked {
            true => (m.size + 5., 1.9),
            false => (m.size * 0.7, if on { 0.75 } else { 0.25 }),
        };
        let (side, up) = (turn * Vec3::X * size, turn * Vec3::Y * size);
        for (a, b) in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
            let c = m.at + side * a + up * b;
            if m.picked {
                lines.push((c, c - side * a * 0.6, light));
                lines.push((c, c - up * b * 0.6, light));
            } else if a * b > 0. {
                lines.push((c, c - side * a * 0.5, light));
                lines.push((c, c - up * b * 0.5, light));
            }
        }
    }
    lines
}
/// A box around the cradle that a drone would dock with. Brighter once it is near enough.
fn cradle(s: &Sim) -> Vec<(Vec3, Vec3, f32)> {
    let Some((at, turn, _, near)) = s.cradle_ahead() else { return Vec::new() };
    let half = nominal::drone::SIZE.as_vec3() * 0.5 + 1.;
    let light = if near { -1. } else { -0.6 };
    let mut lines = Vec::new();
    for k in 0..8 {
        let side = |bit: i32| if k & bit == 0 { -1. } else { 1. };
        let corner = Vec3::new(side(1), side(2), side(4)) * half;
        for (n, axis) in Vec3::AXES.into_iter().enumerate() {
            // Each edge once.
            if k & (1 << n) == 0 {
                lines.push((at + turn * corner, at + turn * (corner + axis * half[n] * 2.), light));
            }
        }
    }
    lines
}
/// The part of a line in camera axes that is in the picture, on the picture.
fn trim(a: Vec3, b: Vec3, lens: f32, wide: f32) -> Option<(Vec2, Vec2)> {
    const NEAR: f32 = -2.;
    let cut = |a: Vec3, b: Vec3| match a.z > NEAR {
        true => a + (b - a) * ((NEAR - a.z) / (b.z - a.z)),
        false => a,
    };
    if a.z > NEAR && b.z > NEAR {
        return None;
    }
    let [a, b] = [cut(a, b), cut(b, a)].map(|v| Vec2::new(v.x, -v.y) / (-v.z * lens));
    let (d, edge) = (b - a, Vec2::new(wide, 1.));
    let (mut from, mut to) = (0f32, 1f32);
    for (d, a, e) in [(d.x, a.x, edge.x), (d.y, a.y, edge.y)] {
        if d.abs() < 1e-6 {
            if a.abs() > e {
                return None;
            }
            continue;
        }
        let (p, q) = ((-e - a) / d, (e - a) / d);
        from = from.max(p.min(q));
        to = to.min(p.max(q));
    }
    (from < to).then_some((a + d * from, a + d * to))
}
/// Lines around everything that working point defense on the ship looked at can hit, in
/// cells of this one, and how bright. Over 1 once it has a lock on a torpedo. There are
/// none where its own hull is in the way.
fn cover(s: &Sim) -> Vec<(Vec3, Vec3, f32)> {
    let (Some(o), Some(link)) = (s.subject(), s.subject_link()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let far = GUARD_RANGE.get() * 20.;
    for p in s.guards() {
        let (from, up) = (p.muzzle(), p.normal.as_vec3());
        let (side, front) = up.any_orthonormal_pair();
        let locked = p.mark.is_some() && p.lock <= 0.;
        let tracking = p.mark.is_some() && !locked;
        // A turn around the turret, and an angle away from straight up.
        let edge = COVER.acos();
        let way = |turn: f32, tilt: f32| {
            let (s, c) = (turn * TAU).sin_cos();
            (side * c + front * s) * tilt.sin() + up * tilt.cos()
        };
        let reach = |way: Vec3| from + way * open(&o.hull, from, way);
        let mut line = |a: Vec3, b: Vec3, light: f32| {
            let light = match (locked, tracking) {
                (true, _) => 1. + light,
                (_, true) => 1.,
                _ => light * 0.8,
            };
            out.push((link.back(a), link.back(b), light));
        };
        let whole = |a: Vec3| a.distance(from) > far - 1.;
        let mut arc = |ways: Vec<Vec3>, light| {
            let ends: Vec<Vec3> = ways.into_iter().map(|w| reach(w)).collect();
            for e in ends.windows(2).filter(|e| whole(e[0]) && whole(e[1])) {
                line(e[0], e[1], light);
            }
        };
        let around = 0..=AROUND;
        let around = around.map(|k| way(k as f32 / AROUND as f32, edge));
        arc(around.collect(), 1.);
        for k in 0..OVER {
            let steps = 0..=STEPS;
            let turn = k as f32 / OVER as f32;
            let over = steps.map(|i| way(turn, edge * i as f32 / STEPS as f32));
            arc(over.collect(), 0.4);
        }
        for k in 0..SPOKES {
            line(from, reach(way(k as f32 / SPOKES as f32, edge)), 0.7);
        }
    }
    out
}
