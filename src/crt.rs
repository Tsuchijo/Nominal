//! Screens are tubes: the glass bulges toward the crew, lies a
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
    look() == Look::Main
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
/// How much of the glass of a screen can go before the rest is dark.
const SHATTERED: f32 = 0.4;
/// What is wrong with the glass of a screen: the share that is gone, and a place in the
/// middle of that, from 0 to 1 each way.
#[derive(Clone, Copy, Debug, Default)]
pub struct Harm {
    pub share: f32,
    pub at: Vec2,
}
impl Harm {
    pub fn of(v: &Volume, m: &Monitor, material: u8) -> Self {
        let out = m.down.cross(m.across);
        let (wide, tall) = (m.size.x.round() as i32, m.size.y.round() as i32);
        let spots = (0..tall).flat_map(|y| (0..wide).map(move |x| Vec2::new(x as f32 + 0.5, y as f32 + 0.5)));
        let gone = |s: &Vec2| {
            let p = m.corner + m.across * s.x + m.down * s.y - out * 0.5;
            v.get(p.floor().as_ivec3()) != material
        };
        let gone: Vec<Vec2> = spots.filter(gone).collect();
        if gone.is_empty() {
            return Self::default();
        }
        let mid = gone.iter().sum::<Vec2>() / gone.len() as f32;
        // With two holes there may be sound glass between them.
        let at = gone.iter().copied().min_by(|a, b| a.distance_squared(mid).total_cmp(&b.distance_squared(mid)));
        Self { share: gone.len() as f32 / (wide * tall) as f32, at: at.unwrap_or(mid) / m.size }
    }
    pub fn dead(&self) -> bool {
        self.share > SHATTERED
    }
    /// For the shader, as a fraction next to a whole number. harm_of() in letters.wgsl
    /// takes it apart. Even a single hole shows.
    pub fn packed(&self) -> f32 {
        if self.share <= 0. {
            return 0.;
        }
        let much = match self.dead() {
            true => 63.,
            false => ((self.share / SHATTERED).sqrt() * 63.).round().clamp(4., 62.),
        };
        let place = (self.at * 63.).round().clamp(Vec2::ZERO, Vec2::splat(63.));
        (much * 4096. + place.x * 64. + place.y) / 262144.
    }
}
impl Panel {
    pub fn harm(&self, v: &Volume) -> Harm {
        let m = Monitor { corner: self.corner, across: self.across, down: self.down, size: self.size() };
        Harm::of(v, &m, self.material)
    }
}
impl Pod {
    /// The state of its screens taken together, if it has any that are more than a display.
    pub fn harm(&self, v: &Volume) -> Option<Harm> {
        if let Some(p) = &self.mount.panel {
            return Some(p.harm(v));
        }
        let all: Vec<&Monitor> = self.mount.monitors.iter().flatten().filter(|m| m.size.x >= 1.).collect();
        let area = |m: &Monitor| m.size.x * m.size.y;
        let whole: f32 = all.iter().map(|m| area(m)).sum();
        let gone: f32 = all.iter().map(|m| Harm::of(v, m, crate::camera::MATERIAL).share * area(m)).sum();
        (whole > 0.).then(|| Harm { share: gone / whole, at: Vec2::ZERO })
    }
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
        Vec2::new(self.wide, self.tall)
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
        if let Some(q) = &p.mount.display {
            frame(q.corner, q.across, q.down, q.size(), 1);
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
