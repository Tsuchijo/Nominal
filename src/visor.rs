//! The glass of a helmet bends the edges of the view. The shaders do the same in visor.wgsl.
use crate::sim::{Mode, Sim};
use glam::Vec2;
/// How much farther out one sees at the sides of the view, as a share.
const BEND: f32 = 0.13;
/// Width of the view for its height that the glass is made for.
const WIDE: f32 = 16. / 9.;
/// The middle is clear up to here, as a share of the way to the sides.
const CLEAR: f32 = 0.45;
/// From a place on the glass, 1 at the lower edge, to the one that is seen there.
fn bend(p: Vec2, much: f32) -> Vec2 {
    let out = ((p / Vec2::new(WIDE, 1.)).length() - CLEAR).max(0.) / (1. - CLEAR);
    p * (1. + much * out * out)
}
impl Sim {
    /// How strongly the helmet of whoever is in front bends their view. A desk has their
    /// eyes on its screens, or on what a camera shows.
    pub fn visor(&self) -> f32 {
        if self.crew.suited && !self.synth() && self.mode == Mode::Suit && !self.onlooking() { BEND } else { 0. }
    }
    /// Where on the glass something is seen that would be at `p` without a helmet.
    pub fn on_visor(&self, p: Vec2) -> Vec2 {
        let much = self.visor();
        if much == 0. {
            return p;
        }
        let far = p.length();
        let way = p.normalize_or_zero();
        // It only ever grows on the way out, so halving finds it.
        let (mut lo, mut hi) = (0., far);
        for _ in 0..16 {
            let mid = (lo + hi) * 0.5;
            if bend(way * mid, much).length() < far { lo = mid } else { hi = mid }
        }
        way * hi
    }
}
