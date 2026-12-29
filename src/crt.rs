//! Screens of the cassette look are tubes: the glass bulges toward the crew, lies a
//! little below its bezel at the edges, and its picture bows with it. The shader does
//! the same in `tube`, src/styles/common.wgsl, so a touch and the marks on a picture
//! land where they are seen. Places are in cells from the top left corner.
use crate::{
    camera::Monitor,
    dress::{look, Look},
    ship::{Panel, Pod},
    Volume,
};
use glam::{IVec3, Vec2, Vec3};
/// How far the picture bows, and how deep the corners lie as a share of the width.
const BOW: f32 = 0.05;
fn deep(size: Vec2) -> f32 {
    (size.x * 0.035).min(1.6)
}
pub fn on() -> bool {
    look() == Look::Cassette
}
fn sag(q: Vec2, size: Vec2) -> f32 {
    deep(size) * 0.5 * q.length_squared()
}
/// What is seen at `at` on the flat front of a screen. `lean` is how far the line of
/// sight moves across it for each cell that it goes in.
pub fn seen(at: Vec2, size: Vec2, lean: Vec2) -> Vec2 {
    if !on() {
        return at;
    }
    let half = size * 0.5;
    let mut q = (at - half) / half;
    for _ in 0..3 {
        q = (at + lean * sag(q, size) - half) / half;
    }
    half + half * q * (1. + BOW * Vec2::new(q.y * q.y, q.x * q.x))
}
/// The other way around: where a part of the picture is, and how deep.
pub fn shown(part: Vec2, size: Vec2) -> (Vec2, f32) {
    if !on() {
        return (part, 0.);
    }
    let half = size * 0.5;
    let c = (part - half) / half;
    let mut q = c;
    for _ in 0..6 {
        q = c / (1. + BOW * Vec2::new(q.y * q.y, q.x * q.x));
    }
    (half + half * q, sag(q, size))
}
impl Monitor {
    /// Where a part of its picture is.
    pub fn place(&self, part: Vec2) -> Vec3 {
        let (at, depth) = shown(part, self.size);
        self.corner + self.across * at.x + self.down * at.y - self.down.cross(self.across) * depth
    }
}
impl Panel {
    pub fn size(&self) -> Vec2 {
        Vec2::new(32., self.tall)
    }
    pub fn place(&self, part: Vec2) -> Vec3 {
        let (at, depth) = shown(part, self.size());
        self.corner + self.across * at.x + self.down * at.y - self.normal() * depth
    }
    /// The part of its picture that somebody sees who looks along `d` at a point on
    /// its front. Points on the frame count as its edge.
    pub fn touched(&self, p: Vec3, d: Vec3) -> Vec3 {
        if !on() {
            return p;
        }
        let r = p - self.corner;
        let flat = |v: Vec3| Vec2::new(v.dot(self.across), v.dot(self.down));
        let lean = flat(d) / d.dot(self.normal()).abs().max(0.1);
        let c = seen(flat(r), self.size(), lean).clamp(Vec2::splat(0.01), self.size() - 0.01);
        self.corner + self.across * c.x + self.down * c.y
    }
}
/// Raised frames of real cells, stepped down toward the glass.
pub(crate) fn bezels(v: &mut Volume, pods: &mut [Pod]) {
    if !on() {
        return;
    }
    let mut frame = |corner: Vec3, across: Vec3, down: Vec3, size: Vec2, wide: i32| {
        let (u, w) = (across.round().as_ivec3(), down.round().as_ivec3());
        let out = w.cross(u);
        let first = (corner + (across + down) * 0.5 - out.as_vec3() * 0.5).floor().as_ivec3();
        let glass = |v: &Volume, p: IVec3| {
            let m = v.get(p);
            crate::ship::screen(m) || m == crate::camera::MATERIAL
        };
        let (a, b) = (size.x.round() as i32, size.y.round() as i32);
        for x in -wide..a + wide {
            for y in -wide..b + wide {
                let k = (-x).max(x - a + 1).max(-y).max(y - b + 1);
                let p = first + u * x + w * y;
                if k <= 0 || glass(v, p) {
                    continue;
                }
                // Small ones are flush, or the frame would hide their names.
                let tall = if size.x < 15. { 0 } else { k };
                for h in 0..=tall {
                    let q = p + out * h;
                    // Handles and the like stay as they are.
                    match v.get(q) {
                        0 => v.set(q, 3),
                        _ if h == 0 => {}
                        _ => break,
                    }
                }
            }
        }
    };
    for p in pods {
        let slim = p.mount.breaker.is_some();
        for q in p.mount.panel.iter_mut().chain(p.mount.nav.as_mut().map(|n| &mut n.panel)) {
            frame(q.corner, q.across, q.down, q.size(), if slim { 1 } else { 2 });
        }
        let desk = p.mount.monitors.iter().flatten();
        let walls = p.mount.walls.iter().flatten().flatten();
        for m in desk.chain(walls).filter(|m| m.size.x >= 1.) {
            frame(m.corner, m.across, m.down, m.size, 1);
        }
    }
}
/// How many rows of a panel there is glass for. Those over a low desk have fewer.
pub(crate) fn measure(v: &Volume, p: &mut Panel) {
    let first = p.corner + p.across * 16.5 + p.down * 0.5 - p.normal() * 0.5;
    let n = (0..24).take_while(|n| v.get((first + p.down * *n as f32).floor().as_ivec3()) == p.material);
    p.tall = n.count().max(4) as f32;
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_touch_lands_on_what_is_seen() {
        assert!(crate::dress::choose("cassette"));
        for size in [Vec2::new(32., 24.), Vec2::new(32., 10.), Vec2::new(37., 21.)] {
            for (x, y) in [(0.5, 0.5), (0.03, 0.04), (0.9, 0.2), (0.97, 0.97)] {
                let part = size * Vec2::new(x, y);
                let (at, depth) = shown(part, size);
                // From an angle: the line of sight meets the front before the glass.
                let lean = Vec2::new(0.6, -0.3);
                let back = seen(at - lean * depth, size, lean);
                assert!(back.distance(part) < 0.06, "{part} {back}");
            }
        }
    }
}
