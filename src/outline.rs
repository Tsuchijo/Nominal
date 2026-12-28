//! Outlines of people that the life sensor sees through walls, over the picture of
//! whichever camera is being looked through.
use crate::radar::{frame, project};
use glam::{Quat, Vec2, Vec3};
use nominal::{
    editor::LENS,
    sensors::VIDEO,
    ship::Role,
    sim::{Mode, Sim},
};
/// Rounded bars that can be drawn at once, six to a person.
pub const BONES: usize = 60;
/// Rows of the buffer: a count, the corners of the picture and two for each bar.
pub const ROWS: usize = 3 + 2 * BONES;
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
    } else if s.mode == Mode::Console(Role::Nav) {
        // The camera of a room, on the glass of the sensor station.
        let (eye, turn) = s.nav_view()?;
        let panel = s.ship.pods.iter().find_map(|p| p.mount.nav)?.panel;
        let (top, size) = VIDEO;
        let half = size * 0.5;
        let middle = panel.corner + panel.across * half.x + panel.down * (top + half.y);
        let place = |p: Vec2| {
            let at = middle + (panel.across * p.x + panel.down * p.y) * half.y;
            project(s.lens(), s.head, at - s.pos)
        };
        let scale = half.y / (middle.distance(s.pos) * s.lens());
        let view = (eye, turn, LENS);
        draw(s, true, view, size.x / size.y, scale, place)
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
    (n > 0).then_some(out)
}
