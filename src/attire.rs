//! What is on people besides their fur and the plain jumpsuit: clothes, things on their
//! heads, scars, limbs that are machines, and equipment. The pieces of figure.rs are painted
//! over here and made again in finer voxels. That happens once for everything that somebody
//! near has on, and the results are kept after one another for trace.wgsl.
use crate::{
    body::{Health, Make, Part},
    figure::{bar, blob, boxed, fingers, limb, round, Fist, Piece, BALL, CAT, EYE, FINGERS, WEASEL},
    figure::ink::*,
    gear::Gear,
};
use glam::{IVec3, Vec3};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};
pub const OUTFITS: [&str; 7] = ["JUMPSUIT", "BOMBER JACKET", "LAB COAT", "HOODIE", "WORK VEST", "LONG COAT", "OVERALLS"];
pub const FACES: [&str; 6] = ["NOTHING", "LEFT EYEPATCH", "RIGHT EYEPATCH", "GLASSES", "SHADES", "GOGGLES"];
pub const HATS: [&str; 6] = ["NOTHING", "CAP", "BEANIE", "BANDANA", "HEADSET", "BOW"];
pub const NECKS: [&str; 4] = ["NOTHING", "SCARF", "KERCHIEF", "DOG TAGS"];
const JACKET: u8 = 1;
const LAB: u8 = 2;
const HOODIE: u8 = 3;
const VEST: u8 = 4;
const COAT: u8 = 5;
const OVERALLS: u8 = 6;
/// Everything that somebody has on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Dress {
    pub outfit: u8,
    pub face: u8,
    pub hat: u8,
    pub neck: u8,
    pub gear: Option<Gear>,
    /// What the right and left arm and the legs are, in the order of `Act::wounds`.
    pub made: [Make; 4],
    /// Scars on the head, and on those.
    pub scars: [bool; 5],
}
impl Dress {
    /// With what has happened to somebody.
    pub fn with(self, h: &Health, gear: Option<Gear>) -> Self {
        use Part::*;
        let all = [RightArm, LeftArm, RightLeg, LeftLeg];
        let mut scars = [h.scars[Head as usize]; 5];
        for (k, p) in all.iter().enumerate() {
            scars[k + 1] = h.scars[*p as usize];
        }
        Self { gear, made: all.map(|p| h.made[p as usize]), scars, ..self }
    }
    /// What of it shows on a piece of `figure::pose`. None if that is as plain as ever.
    fn on(self, k: usize, kin: u8, suited: bool) -> Option<Layer> {
        let living = kin < 2 || kin == WEASEL / CAT;
        // Right first, then left.
        let side = if k % 2 == 1 { 1. } else { -1. };
        let nth = match k {
            11.. => (k - 11) % 2,
            3.. => 2 + (k - 3) % 2,
            _ => 0,
        };
        let mut l = Layer { kin, side, outfit: if suited { 0 } else { self.outfit }, ..Default::default() };
        l.exo = self.gear == Some(Gear::Exo) && k != 0 && k != 2 && !matches!(k, 7..=10);
        match k {
            0 => {
                l.outfit = 0;
                if living {
                    (l.face, l.hat) = (self.face, if suited { 0 } else { self.hat });
                }
                l.scar = self.scars[0];
            }
            1 => {
                l.neck = if suited { 0 } else { self.neck };
                l.jets = suited && self.gear == Some(Gear::Jets);
            }
            2 => return None,
            _ => {
                l.made = self.made[nth];
                let end = matches!(k, 9 | 10 | 13 | 14);
                l.scar = end && self.scars[nth + 1] && l.made == Make::Own && !suited;
                l.hook = k == 14 && self.gear == Some(Gear::Grapple);
                if k == 9 || k == 10 {
                    l.outfit = 0;
                }
                // Those end where the sleeve or the trousers do.
                if l.made == Make::Temp && matches!(k, 3 | 4 | 11 | 12) {
                    l.made = Make::Own;
                }
            }
        }
        let plain = Layer { kin, side, ..Default::default() };
        (l != plain).then_some(l)
    }
}
/// The same for one piece.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
struct Layer {
    kin: u8,
    side: f32,
    outfit: u8,
    face: u8,
    hat: u8,
    neck: u8,
    made: Make,
    scar: bool,
    exo: bool,
    jets: bool,
    hook: bool,
}
/// Which part of the body a piece is, for any kind of body.
#[derive(Clone, Copy, PartialEq)]
enum Bit {
    Head,
    Torso,
    Upper,
    Fore(Fist),
    Thigh,
    Shin,
    Hock,
    Foot,
}
fn bit(p: Piece) -> Bit {
    use Piece::*;
    match p {
        Torso | SynthTorso | WeaselTorso | TellyTorso => Bit::Torso,
        Upper | SynthUpper | TellyUpper => Bit::Upper,
        Fore(f) | ForeLeft(f) | SynthFore(f) | SynthForeLeft(f) | WeaselFore(f) | WeaselForeLeft(f) | TellyFore(f) | TellyForeLeft(f) => Bit::Fore(f),
        Thigh | SynthThigh | TellyThigh => Bit::Thigh,
        Shin | SynthShin | TellyShin => Bit::Shin,
        Hock | SynthHock | WeaselHock | TellyHock => Bit::Hock,
        Foot | SynthFoot | WeaselFoot | TellyFoot => Bit::Foot,
        _ => Bit::Head,
    }
}
fn near(v: f32, lo: f32, hi: f32) -> bool {
    (lo..=hi).contains(&v)
}
/// Stripes of warning paint.
fn hazard(p: Vec3) -> u8 {
    if (p.x + p.y + p.z).rem_euclid(1.99) < 1. { HAZARD } else { DARK }
}
impl Layer {
    /// How much farther out it reaches than the piece does.
    fn bounds(&self, b: Bit, (lo, hi): (IVec3, IVec3)) -> (IVec3, IVec3) {
        let v = IVec3::new;
        let (a, z) = match b {
            Bit::Head => (v(-8, -5, -8), v(8, 8, 8)),
            Bit::Torso => (v(-7, -18, -5), v(7, -2, 8)),
            Bit::Upper => (v(-3, -6, -3), v(3, 3, 3)),
            Bit::Fore(_) => (v(-4, -9, -4), v(4, 2, 4)),
            Bit::Thigh | Bit::Shin => (v(-4, -8, -3), v(4, 3, 3)),
            Bit::Hock => (v(-2, -6, -2), v(2, 2, 2)),
            Bit::Foot => (v(-3, -2, -5), v(3, 2, 3)),
        };
        (lo.min(a), hi.max(z))
    }
    /// What is at `p`, where the piece itself has `base`. `q` is the middle of the whole cell
    /// around it, for shapes as coarse as those of the body.
    fn paint(&self, b: Bit, p: Vec3, q: Vec3, base: u8, suited: bool) -> u8 {
        // Arms and legs as if they were all on the right.
        let out = Vec3::new(p.x * self.side, p.y, p.z);
        let mut ink = base;
        if !matches!(b, Bit::Head | Bit::Torso) && self.made != Make::Own {
            let inner = Vec3::new(q.x * self.side, q.y, q.z);
            ink = match self.made {
                Make::Robot => robot(b, out, inner, self.kin),
                Make::Claw => claw(b, out, self.kin),
                _ => spare(b, out, self.kin),
            };
        } else {
            ink = self.clothes(b, p, q, ink);
        }
        if self.scar && matches!(ink, FUR | PALE | MARK) && scarred(b, out) {
            ink = SCAR;
        }
        if b == Bit::Head {
            ink = self.face(p, ink, suited);
            ink = self.hat(p, ink);
        }
        if b == Bit::Torso && ink == 0 {
            ink = self.collar(p);
        }
        if self.jets && b == Bit::Torso && ink == 0 {
            ink = thruster(p);
        }
        if self.hook {
            ink = launcher(p, suited).unwrap_or(ink);
        }
        if self.exo {
            ink = frame(b, out, suited, self.kin).unwrap_or(ink);
        }
        ink
    }
    fn clothes(&self, b: Bit, p: Vec3, q: Vec3, base: u8) -> u8 {
        let cloth = matches!(base, CLOTH | TRIM);
        let a = Vec3::new(q.x.abs(), q.y, q.z);
        let fine = Vec3::new(p.x.abs(), p.y, p.z);
        let synth = self.kin == 2;
        let (sleeve, cuff, long) = match self.outfit {
            JACKET => (LEATHER, DARK, true),
            LAB => (CREAM, CREAM, true),
            HOODIE => (TRIM, CLOTH, true),
            COAT => (DARK, TRIM, true),
            VEST => (CLOTH, CLOTH, false),
            OVERALLS => (TRIM, CREAM, false),
            _ => return base,
        };
        // The skin of those who have none of it under their clothes.
        let skin = if self.kin == 4 { METAL } else { FUR };
        match b {
            Bit::Upper if base == 0 || synth && base == STEEL => base,
            Bit::Upper if !long && q.y < -3. => if synth || self.kin == 4 { base } else { cuff },
            Bit::Upper if !long && synth => base,
            Bit::Upper => sleeve,
            Bit::Fore(_) if !long => if cloth { if q.y > -1. { cuff } else { skin } } else { base },
            Bit::Fore(_) if base != 0 && p.y > -2.7 => if p.y < -2. { cuff } else { sleeve },
            Bit::Thigh if base == CLOTH || base == TRIM => match self.outfit {
                // A pocket on the outside.
                VEST if p.x * self.side > 0.9 && near(p.y, -4., -2.) => if p.y > -2.67 { DARK } else { LEATHER },
                VEST => LEATHER,
                COAT => DARK,
                _ => base,
            },
            Bit::Shin if cloth => match self.outfit {
                VEST => if base == TRIM { DARK } else { LEATHER },
                COAT => DARK,
                JACKET | LAB => base,
                OVERALLS if base == TRIM || q.y < -3. => CREAM,
                _ => if base == TRIM { CLOTH } else { base },
            },
            Bit::Torso => self.top(a, fine, p, q, base, skin),
            _ => base,
        }
    }
    /// What is over the chest.
    fn top(&self, a: Vec3, fine: Vec3, p: Vec3, q: Vec3, base: u8, skin: u8) -> u8 {
        let cloth = matches!(base, CLOTH | TRIM) || self.kin == 2 && matches!(base, FUR | PALE | METAL) && q.y < -5.;
        let front = q.z < -1.;
        let (belt, above) = (near(q.y, -12.6, -11.6), q.y > -12.);
        match self.outfit {
            // Short, with ribbed wool at the neck and the waist, and open over the jumpsuit.
            JACKET => {
                let ribs = |v: f32| if v.rem_euclid(0.67) < 0.34 { DARK } else { CLOTH };
                let collar = blob(q, [0., -5.1, 0.6], [3.2, 0.9, 2.5], 0.8) && !(a.x < 1.5 && q.z < -0.5);
                match () {
                    _ if collar && !matches!(base, FUR | PALE | DARK) => ribs(p.x + p.z),
                    _ if !cloth || q.y < -12.9 => base,
                    _ if front && fine.x < 1.34 => base,
                    _ if belt || !above => ribs(p.x + p.z),
                    _ if front && fine.x < 1.67 => METAL,
                    _ if front && near(fine.x, 1.9, 2.9) && (p.y + 10.6 + 0.6 * (fine.x - 1.9)).abs() < 0.2 => DARK,
                    // A patch on one side.
                    _ if front && near(p.x, 2., 2.9) && near(p.y, -8.2, -7.3) => TRIM,
                    _ if near(p.y, -7.2, -6.95) && !front => DARK,
                    _ => LEATHER,
                }
            }
            // White, down to the knees, and open over the jumpsuit.
            LAB => {
                let tail = near(q.y, -18., -11.) && blob(q, [0., -13.5, 0.7], [3.9 + 0.1 * (-12. - q.y).max(0.), 5.5, 2.4], 0.7) && !(q.z < -0.9 && a.x < 2.5);
                let collar = boxed(a, [0., -6., -2.], [3., -4., 3.]) && !blob(q, [0., -5., 0.], [1.9, 2., 2.4], 0.3);
                match () {
                    _ if base == 0 && (collar || tail) => {
                        // A slit behind, and pockets at the sides.
                        let slit = fine.x < 0.17 && p.z > 1. && p.y < -13.5;
                        let pocket = p.z < 1. && near(p.y, -14.1, -13.8);
                        if slit || pocket { METAL } else { CREAM }
                    }
                    _ if !cloth => base,
                    _ if front && fine.x < 1. + 0.34 * ((p.y + 9.) * 0.5).clamp(0., 1.) => base,
                    _ if front && near(fine.x, 1.9, 2.2) && p.y > -7.5 => METAL,
                    // Pens in the pocket on the chest.
                    _ if front && near(p.x, 1.5, 2.9) && near(p.y, -9.9, -8.3) => match () {
                        _ if p.y > -8.67 => if near(p.x, 1.7, 2.) { TRIM } else if near(p.x, 2.3, 2.67) { DARK } else { CREAM },
                        _ if p.y > -9. => METAL,
                        _ => CREAM,
                    },
                    _ => CREAM,
                }
            }
            HOODIE => match () {
                // The hood hangs down behind.
                _ if base == 0 && blob(q, [0., -5.9, 2.6], [2.9, 1.5, 1.7], 0.9) => TRIM,
                _ if !cloth => base,
                _ if belt => CLOTH,
                _ if !above => CLOTH,
                _ if front && near(fine.x, 0.6, 1.) && p.y > -7.7 => CREAM,
                // A pocket for both hands.
                _ if front && near(p.y, -11.6, -9.4) && fine.x < 2.5 => {
                    let edge = p.y > -9.7 || fine.x > 2.2 - 0.25 * (p.y + 11.6) && fine.x < 2.6 - 0.25 * (p.y + 11.6);
                    if edge { CLOTH } else { TRIM }
                }
                _ => TRIM,
            },
            VEST => {
                let pocket = near(q.z, -3., -1.6) && near(fine.x, 0.7, 2.7) && (near(p.y, -11., -9.) || near(p.y, -8.3, -6.7));
                match () {
                    _ if pocket && p.z > -2.35 => if near(p.y, -9.7, -9.) || near(p.y, -7.34, -6.7) { DARK } else { LEATHER },
                    _ if !cloth => base,
                    _ if belt || !above => if belt { DARK } else { LEATHER },
                    _ if front && fine.x < 0.34 => METAL,
                    _ if front && fine.x < 0.67 => CLOTH,
                    // Bright stripes, so that nobody gets run over in a hangar.
                    _ if near(p.y, -12., -11.3) || near(fine.x, 2.4, 2.9) && !front && a.z > 1.9 => CREAM,
                    _ => TRIM,
                }
            }
            COAT => {
                // It goes on below the belt at the sides and behind.
                let tail = near(q.y, -18., -12.) && blob(q, [0., -14., 1.2], [3.6 + 0.12 * (-12. - q.y).max(0.), 5., 1.9], 0.7) && q.z > -0.6;
                let collar = boxed(a, [0., -6., 0.], [3., -4., 3.]) && !blob(q, [0., -5., 0.5], [1.6, 2., 1.6], 0.3);
                match () {
                    _ if base == 0 && collar => if p.y > -4.35 { TRIM } else { DARK },
                    _ if base == 0 && tail => if q.z > 1. { DARK } else { TRIM },
                    _ if !cloth => base,
                    _ if front && fine.x < 0.34 => CREAM,
                    _ if belt => if fine.x < 0.8 && front { METAL } else { LEATHER },
                    _ if front && near(fine.x, 1., 1.34) && (p.y + 11.).rem_euclid(1.67) < 0.35 && above => METAL,
                    _ => DARK,
                }
            }
            OVERALLS => match () {
                _ if !cloth => base,
                _ if !above => CLOTH,
                // A bib with a pocket, and straps over the shoulders.
                _ if front && fine.x < 1.9 && p.y < -8. => match () {
                    _ if near(p.y, -9.9, -9.6) && fine.x < 1.1 => DARK,
                    _ if fine.x > 1.3 && p.y > -8.7 => METAL,
                    _ => CLOTH,
                },
                _ if near(fine.x, 1.3, 2.05) => CLOTH,
                _ if p.y < -10.6 => CLOTH,
                _ => TRIM,
            },
            _ => base,
        }
        .max(if cloth && skin == 0 { 1 } else { 0 })
    }
    fn face(&self, p: Vec3, base: u8, suited: bool) -> u8 {
        if self.face == 0 || base != 0 || suited && p.distance(BALL.0) > BALL.1 - 1.2 {
            return base;
        }
        let a = Vec3::new(p.x.abs(), p.y, p.z);
        // Close around the head.
        let skull = |m: f32| round(p, [0., 0.25, 0.95], [if self.kin == 1 { 4.7 } else { 4.15 } + m, 3.9 + m, 4.05 + m], 2.5);
        let strap = skull(0.42) && !skull(-0.3);
        let eye = a - EYE.0;
        match self.face {
            1 | 2 => {
                let s = if self.face == 1 { -1. } else { 1. };
                let (x, y) = (p.x * s - EYE.0.x, p.y - 0.1);
                let wide = x.abs().max(y.abs() * 0.95);
                let patch = wide < 1.85 && x.abs() + y.abs() < 2.9 && (near(p.z, -3.67, -3.) || wide > 1.5 && near(p.z, -3.1, -1.4));
                let line = 1. + 0.5 * (2. - p.x * s);
                match () {
                    _ if patch => if wide > 1.5 && p.z < -3.4 { LEATHER } else { DARK },
                    _ if strap && (p.y - line.min(3.4)).abs() < 0.34 => DARK,
                    _ => 0,
                }
            }
            3 | 4 => {
                let wide = (eye.x.abs() + 0.05).max(eye.y.abs() * 0.95);
                let dark = self.face == 4;
                let lens = wide < 1.95 && eye.x.abs() + eye.y.abs() < 3.1 && near(p.z, -3.67, -3.3);
                let bridge = a.x < 0.5 && near(p.y, 0.35, 0.8) && near(p.z, -4., -3.3);
                let arms = a.x > 3.6 && near(p.y, 0.35, 0.7) && near(p.z, -3.4, 1.4) && (strap || p.z < -2. && a.x < 4.1);
                match () {
                    _ if dark && lens && p.y < 1.45 => if p.y > 1. && eye.x < -0.3 && eye.x > -1.3 { METAL } else { DARK },
                    _ if !dark && lens && wide > 1.62 => DARK,
                    _ if bridge || arms => DARK,
                    _ => 0,
                }
            }
            _ => {
                // Pushed up over the brow.
                let (x, y) = (a.x - 1.75, p.y - 3.45);
                let wide = x.hypot(y);
                match () {
                    _ if wide < 1.55 && near(p.z, -3.4, -1.) => if wide < 1.05 && p.z < -3. { HAZARD } else { METAL },
                    _ if a.x < 0.5 && y.abs() < 0.4 && near(p.z, -3.4, -1.) => DARK,
                    _ if strap && near(p.y, 2.9, 3.6) => LEATHER,
                    _ => 0,
                }
            }
        }
    }
    fn hat(&self, p: Vec3, base: u8) -> u8 {
        let a = Vec3::new(p.x.abs(), p.y, p.z);
        // Ears stay out of it.
        let ear = base != 0 && a.x > 2.7 && p.y > 3.;
        if self.hat == 0 || ear || matches!(base, PAD) {
            return base;
        }
        let wide = if self.kin == 1 { 4.7 } else { 4.15 };
        let skull = |m: f32| round(p, [0., 0.25, 0.95], [wide + m, 3.9 + m, 4.05 + m], 2.5);
        match self.hat {
            1 => {
                let brim = near(p.y, 2.7, 3.1) && near(p.z, -6.3, -1.) && a.x < 2.9 - 0.25 * (-p.z - 5.).max(0.);
                match () {
                    _ if brim => DARK,
                    _ if p.y > 2.7 && skull(0.75) => if p.y < 4.1 && p.z < -1.7 && a.x < 1.1 { CREAM } else { TRIM },
                    _ => base,
                }
            }
            2 => match () {
                _ if p.distance(Vec3::new(0., 5.6, 0.9)) < 1.25 => CREAM,
                _ if near(p.y, 2.2, 3.35) && skull(0.95) => if (p.x + p.z).rem_euclid(1.33) < 0.67 { CREAM } else { TRIM },
                _ if p.y > 2.2 && skull(0.65) => TRIM,
                _ => base,
            },
            3 => match () {
                _ if near(p.y, 2.5, 3.6) && skull(0.5) => if (p.x * 1.5).sin() * (p.z * 1.5 + p.y * 3.).cos() > 0.75 { CREAM } else { TRIM },
                _ if bar(p, [0.3, 2.9, 5.], [1.6, 1.2, 7.2], 0.5) || bar(p, [-0.3, 2.9, 5.], [-1.1, 0.4, 7.], 0.5) => TRIM,
                _ => base,
            },
            4 => match () {
                _ if (p.z - 0.9).abs() < 0.5 && skull(0.7) && !skull(-0.2) && p.y > 0.4 => DARK,
                _ if near(a.x, wide - 0.4, wide + 1.) && (p.y + 0.3).abs() < 1.3 && (p.z - 0.9).abs() < 1.3 => {
                    if a.x > wide + 0.6 && (p.y + 0.3).hypot(p.z - 0.9) < 0.8 { TRIM } else { DARK }
                }
                _ if bar(p, [-wide - 0.4, -1., 0.4], [-3., -2.9, -3.6], 0.26) => METAL,
                _ if p.distance(Vec3::new(-2.8, -3., -3.8)) < 0.6 => DARK,
                _ => base,
            },
            _ => {
                let (x, y) = (p.x + 2.9, p.y - 4.6);
                let bow = near(p.z, -1.9, -0.9) && x.abs() < 2.1 && y.abs() < 0.35 + 0.62 * x.abs();
                match () {
                    _ if near(p.z, -2.2, -0.6) && x.abs() < 0.5 && y.abs() < 0.6 => CREAM,
                    _ if bow => TRIM,
                    _ => base,
                }
            }
        }
    }
    fn collar(&self, p: Vec3) -> u8 {
        let a = Vec3::new(p.x.abs(), p.y, p.z);
        match self.neck {
            1 => {
                let stripe = |v: f32| if v.rem_euclid(1.99) < 0.67 { CREAM } else { TRIM };
                match () {
                    _ if blob(p, [0., -4.9, 0.1], [3.3, 1.15, 2.7], 1.) => stripe(p.x + p.z + 9.),
                    // One end hangs down in front.
                    _ if near(p.x, 0.7, 2.1) && near(p.y, -9.7, -5.) && near(p.z, -2.6, -1.) => if p.y < -9.3 { CREAM } else { stripe(p.y) },
                    _ => 0,
                }
            }
            2 => {
                let point = a.x < 0.75 * (p.y + 8.2) && near(p.y, -8.2, -5.) && near(p.z, -2.4, -1.);
                let ring = blob(p, [0., -5., 0.1], [2.8, 0.6, 2.3], 0.5);
                if point || ring { if (p.x * 2.1).sin() * (p.y * 2.1).sin() > 0.7 { CREAM } else { TRIM } } else { 0 }
            }
            3 => {
                let chain = near(p.z, -2.1, -1.) && (a.x - 0.45 * (p.y + 8.)).abs() < 0.24 && near(p.y, -8., -4.6);
                let tag = near(p.z, -2.3, -1.) && near(p.x, -0.3, 0.7) && near(p.y, -9.4, -7.9);
                if chain || tag { METAL } else { 0 }
            }
            _ => 0,
        }
    }
}
/// Healed wounds: thin lines without any fur. None of them go over the torso.
fn scarred(b: Bit, p: Vec3) -> bool {
    match b {
        // Between the eyes, which would hide it, and a longer one down the cheek with a short
        // one across it.
        Bit::Head => {
            let brow = near(p.y, -0.6, 3.6) && (p.x - 0.35 * (p.y - 1.3)).abs() < 0.24;
            let line = p.z + 1.5 - 0.55 * p.y;
            let cheek = near(p.y, -3.2, 2.4) && line.abs() < 0.26 || near(line, -1., 1.) && (p.y + 0.6 + 0.4 * line).abs() < 0.2;
            p.z < -1.5 && brow || p.x > 2.6 && cheek
        }
        // Across the back of the hand.
        Bit::Fore(_) => p.z < 0. && near(p.y, -6.4, -3.) && (p.x - 0.7 * (p.y + 4.9)).abs() < 0.19,
        Bit::Foot => p.y > -0.2 && near(p.z, -2.6, 0.6) && (p.x - 0.1 - 0.5 * (p.z + 1.2)).abs() < 0.19,
        _ => false,
    }
}
/// How long the parts of a leg are, to the knee, to the ankle and to the toes.
fn leg(kin: u8) -> [f32; 3] {
    let ((thigh, shin), hock, _) = crate::figure::legs(kin);
    [thigh, shin, hock]
}
/// An axle from side to side.
fn axle(p: Vec3, y: f32, r: f32, half: f32) -> bool {
    (p.y - y).hypot(p.z) < r && p.x.abs() < half
}
/// An arm or a leg in the shape of their own, but in white plates over dark joints.
fn robot(b: Bit, p: Vec3, q: Vec3, kin: u8) -> u8 {
    let [thigh, shin, hock] = leg(kin);
    let panel = |p: Vec3, y: f32| if near(p.y, y - 0.17, y + 0.17) { DARK } else { SHELL };
    match b {
        Bit::Upper => match () {
            _ if blob(q, [0., 0., 0.], [1.7, 1.5, 1.7], 0.6) => if near(p.y, -0.34, 0.01) && p.x > 0. { TRIM } else { SHELL },
            _ if axle(p, -4.4, 1., 1.25) => METAL,
            _ if blob(p, [0., -2.6, 0.], [1.2, 1.25, 1.2], 0.35) => panel(p, -2.2),
            _ if limb(p, 4.4, 0.8, 0.8, 1) => DARK,
            _ => 0,
        },
        Bit::Fore(f) => match fingers(p, f, false) {
            Some(PAD) => DARK,
            Some(_) => if p.y > -5.35 { SHELL } else { METAL },
            None => match () {
                _ if axle(p, 0., 1.05, 1.35) => METAL,
                _ if blob(p, [0., -2., 0.], [1.35, 1.35, 1.35], 0.35) => if near(p.y, -3., -2.67) { TRIM } else { panel(p, -1.) },
                _ if p.x.abs().max(p.z.abs()) < 0.75 && near(p.y, -4.3, 0.) => DARK,
                _ => 0,
            },
        },
        Bit::Thigh => match () {
            _ if blob(q, [0., 0., 0.], [1.9, 1.4, 1.9], 0.6) => if near(p.y, -0.34, 0.01) && p.x > 0. { TRIM } else { SHELL },
            _ if axle(p, -thigh, 1.25, 1.5) => METAL,
            _ if blob(p, [0., -2.8, 0.], [1.6, 1.4, 1.6], 0.4) => panel(p, -2.4),
            _ if limb(p, thigh, 1., 0.9, 1) => DARK,
            _ => 0,
        },
        Bit::Shin => match () {
            _ if axle(p, 0., 1.25, 1.55) => METAL,
            _ if blob(p, [0., -2.3, -0.3], [1.35, 1.5, 1.35], 0.4) => if near(p.y, -3.5, -3.1) { TRIM } else { panel(p, -1.6) },
            _ if axle(p, -shin, 0.9, 1.1) => METAL,
            _ if limb(p, shin, 0.85, 0.8, 1) => DARK,
            _ => 0,
        },
        Bit::Hock => match () {
            _ if hock > 2. && blob(p, [0., -hock * 0.5, -0.1], [1.1, hock * 0.3, 1.05], 0.3) => SHELL,
            _ if limb(p, hock, 0.9, 0.8, 1) => DARK,
            _ => 0,
        },
        // Two toes, and a dark sole.
        Bit::Foot => match blob(p, [0., -0.1, -0.9], [1.45, 0.88, 2.4], 0.3) && !(p.z < -2. && (p.x.abs() < 0.17 || p.y > 0.3)) {
            false => 0,
            true if p.y < -0.6 => DARK,
            true if p.z < -2. => METAL,
            true => SHELL,
        },
        _ => 0,
    }
}
/// Pistons and a claw with three fingers, which look like they came off a loader.
fn claw(b: Bit, p: Vec3, kin: u8) -> u8 {
    let [thigh, shin, hock] = leg(kin);
    // Two of them side by side, thick above and thin below.
    let pistons = |long: f32, wide: f32| {
        let off = (p.x.abs() - wide).hypot(p.z);
        match -p.y / long {
            s if (0.15..0.6).contains(&s) && off < 0.62 => METAL,
            s if (0. ..1.).contains(&s) && off < 0.36 => SHELL,
            s if (0. ..1.).contains(&s) && p.x.abs() < 0.3 && (p.z - 0.7).abs() < 0.3 => DARK,
            _ => 0,
        }
    };
    let band = |y: f32, wide: f32| near(p.y, y - 0.5, y + 0.5) && p.x.abs().max(p.z.abs()) < wide;
    match b {
        Bit::Upper => match () {
            _ if p.length() < 1.75 => DARK,
            _ if band(-1.5, 1.5) => hazard(p),
            _ if axle(p, -4.4, 1.05, 1.5) => METAL,
            _ => pistons(4.4, 0.8),
        },
        Bit::Fore(f) => {
            // From the wrist over the knuckle to the tip, for the two in front and the thumb.
            let (front, thumb) = match f {
                Fist::Loose => ([[-4.3, -0.5], [-5.8, -1.5], [-7.7, -0.7]], [[-4.3, 0.5], [-5.6, 1.5], [-7.3, 1.1]]),
                Fist::Round => ([[-4.3, -0.5], [-6.9, -0.7], [-7.5, 1.5]], [[-4.3, 0.5], [-4.7, 1.7], [-5.9, 2.5]]),
                Fist::Flat => ([[-4.3, -0.4], [-5.9, -0.5], [-7.9, 0.]], [[-4.3, 0.4], [-4.7, 0.9], [-5.6, 0.8]]),
            };
            let finger = |x: f32, at: [[f32; 2]; 3]| {
                let [a, b, c] = at.map(|[y, z]| [x, y, z]);
                match () {
                    _ if p.distance(b.into()) < 0.62 => METAL,
                    _ if bar(p, a, b, 0.48) => HAZARD,
                    _ if bar(p, b, c, 0.4) => METAL,
                    _ => 0,
                }
            };
            match () {
                _ if axle(p, 0., 1.05, 1.5) => METAL,
                _ if blob(p, [0., -2., 0.], [1.45, 1.35, 1.45], 0.3) => if near(p.y, -2.7, -1.7) { hazard(p) } else { METAL },
                _ if near(p.y, -4.6, -3.2) && p.x.hypot(p.z) < 1.15 => DARK,
                _ => [finger(1., front), finger(-1., front), finger(0., thumb)].into_iter().max().unwrap_or(0),
            }
        }
        Bit::Thigh => match () {
            _ if p.length() < 1.9 => DARK,
            _ if band(-1.9, 1.75) => hazard(p),
            _ if axle(p, -thigh, 1.25, 1.6) => METAL,
            _ => pistons(thigh, 1.),
        },
        Bit::Shin => match () {
            _ if axle(p, 0., 1.25, 1.6) => METAL,
            _ if band(-1.7, 1.45) => hazard(p),
            _ if axle(p, -shin, 1., 1.3) => METAL,
            _ => pistons(shin, 0.8),
        },
        Bit::Hock => if limb(p, hock, 0.75, 0.75, 1) { METAL } else { 0 },
        Bit::Foot => {
            let toe = |x: f32, z: f32| match () {
                _ if bar(p, [0., 0.3, 0.], [x * 0.6, 0.2, z * 0.6], 0.55) => METAL,
                _ if bar(p, [x * 0.6, 0.2, z * 0.6], [x, -0.65, z], 0.42) => DARK,
                _ => 0,
            };
            let hub = if p.length() < 1. { HAZARD } else { 0 };
            [hub, toe(0., -3.6), toe(1.9, -2.6), toe(-1.9, -2.6), toe(0., 2.1)].into_iter().max().unwrap_or(0)
        }
        _ => 0,
    }
}
/// What a medbay aboard a ship has: a cup, a rod, and a hook or a rubber foot.
fn spare(b: Bit, p: Vec3, kin: u8) -> u8 {
    let [_, shin, hock] = leg(kin);
    let rod = |r: f32| p.x.hypot(p.z) < r;
    match b {
        Bit::Fore(_) => {
            let (y, z) = (p.y + 6.3, p.z - 0.3);
            let hook = p.x.abs() < 0.36 && near(y.hypot(z), 0.8, 1.45) && !(z > 0.2 && y > 0.2);
            match () {
                _ if blob(p, [0., -0.8, 0.], [1.3, 1.5, 1.3], 0.4) => if near(p.y, -1.7, -1.3) { METAL } else { LEATHER },
                _ if hook || near(p.y, -5.2, -1.) && rod(0.45) => METAL,
                _ => 0,
            }
        }
        Bit::Shin => match () {
            _ if blob(p, [0., -0.6, 0.], [1.5, 1.5, 1.5], 0.4) => if near(p.y, -1.6, -1.2) { METAL } else { LEATHER },
            _ if near(p.y, -shin - 0.5, -1.) && rod(0.55) => METAL,
            _ => 0,
        },
        Bit::Hock => if near(p.y, -hock - 0.5, 0.5) && rod(0.55) { METAL } else { 0 },
        Bit::Foot => match () {
            _ if blob(p, [0., -0.55, 0.], [1., 0.45, 1.], 0.3) => DARK,
            _ if near(p.y, -0.6, 1.) && rod(0.55) => METAL,
            _ => 0,
        },
        _ => 0,
    }
}
/// Two nozzles beside what a suit has on its back.
fn thruster(p: Vec3) -> u8 {
    let a = Vec3::new(p.x.abs(), p.y, p.z);
    match () {
        _ if blob(a, [4.6, -8.9, 3.9], [1.25, 3.3, 1.35], 0.5) => match p.y {
            y if near(y, -7.7, -6.9) => HAZARD,
            y if near(y, -11.5, -11.1) => DARK,
            _ => SHELL,
        },
        _ if near(p.y, -13.6, -12.2) && (a.x - 4.6).hypot(a.z - 3.9) < 0.8 - 0.22 * (p.y + 12.2) => METAL,
        // What holds them.
        _ if near(p.y, -9.3, -8.3) && near(p.z, 2., 4.) && a.x < 4. => DARK,
        _ => 0,
    }
}
/// The grapple on the back of the left wrist, with its drum and hook.
fn launcher(p: Vec3, suited: bool) -> Option<u8> {
    let out = if suited { 1.5 } else { 1.1 };
    let q = Vec3::new(p.x, p.y, -p.z - out);
    let barrel = near(p.y, -4.9, -1.) && q.x.abs() < 0.7 && near(q.z, -0.2, 1.2);
    let drum = (p.y + 1.5).hypot(q.z - 0.7) < 1.05 && q.x.abs() < 1.05 && q.z > -0.3;
    let tip = near(p.y, -5.7, -4.9) && near(q.z, 0.3, 0.8) && q.x.abs() < 0.25 + 1.1 * (p.y + 5.7);
    let strap = near(p.y, -3., -2.4) && p.x.abs().max(p.z.abs()) < out + 0.3;
    match () {
        _ if drum => Some(if q.x.abs() > 0.7 { DARK } else { HAZARD }),
        _ if barrel => Some(if p.y < -4.3 { DARK } else { METAL }),
        _ if tip => Some(METAL),
        _ if strap => Some(DARK),
        _ => None,
    }
}
/// A frame on the outside of every limb, which hangs from a belt and a yoke.
fn frame(b: Bit, p: Vec3, suited: bool, kin: u8) -> Option<u8> {
    let [thigh, shin, _] = leg(kin);
    let a = Vec3::new(p.x.abs(), p.y, p.z);
    let more = if suited { 0.45 } else { 0. };
    // A rail along a limb, with a motor at its upper end.
    let rail = |out: f32, long: f32, r: f32| match () {
        _ if near(p.x, out - 0.2, out + 0.85) && p.y.hypot(p.z) < r => Some(if p.y.hypot(p.z) < 0.5 { HAZARD } else { DARK }),
        _ if near(p.x, out, out + 0.67) && near(p.y, -long, 0.) && p.z.abs() < 0.5 => Some(if near(p.y, -long * 0.7, -long * 0.35) { HAZARD } else { METAL }),
        _ => None,
    };
    match b {
        Bit::Torso => {
            let behind = if suited { near(p.z, 6.1, 6.9) } else { near(p.z, 2.1, 2.9) };
            let belt = near(p.y, -13.7, -12.7) && blob(p, [0., -13.2, 0.2], [4. + more, 2., 2.5 + more], 0.6);
            let yoke = near(p.y, -5.9, -5.) && near(a.x, 2.6, 4.5) && near(p.z, -0.8, 2.9);
            match () {
                _ if belt => Some(if a.x < 1. && p.z < 0. { METAL } else { HAZARD }),
                _ if yoke => Some(HAZARD),
                _ if behind && a.x < 0.7 && near(p.y, -13.2, -5.) => Some(if (p.y * 0.75).rem_euclid(1.) < 0.3 { DARK } else { METAL }),
                _ if behind && near(p.y, -6.2, -5.4) && a.x < 3.6 => Some(METAL),
                _ => None,
            }
        }
        Bit::Upper => rail(1.35 + more, 4.4, 1.15),
        Bit::Fore(_) => rail(1.3 + more, 3.6, 1.05).or_else(|| (near(p.y, -3.7, -3.) && p.x.abs().max(p.z.abs()) < 1.4 + more).then_some(DARK)),
        Bit::Thigh => rail(1.85 + 0.6 * more, thigh, 1.2),
        Bit::Shin => rail(1.5 + more, shin, 1.15).or_else(|| (near(p.y, -4.1, -3.4) && p.x.abs().max(p.z.abs()) < 1.5 + more).then_some(DARK)),
        _ => None,
    }
}
type Key = (Piece, bool, i32, [u8; 11]);
/// Bytes that there is space for, and when to begin again.
pub const ROOM: usize = 12 << 20;
const FULL: usize = ROOM - (3 << 20);
#[derive(Default)]
struct Store {
    places: HashMap<Key, (IVec3, IVec3, usize)>,
    cells: Vec<u8>,
    sent: usize,
}
fn store() -> std::sync::MutexGuard<'static, Store> {
    static ALL: OnceLock<Mutex<Store>> = OnceLock::new();
    ALL.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}
/// The box of piece `k` of `figure::pose` with everything that is on it, and where its cells
/// begin. None if there is nothing on it.
pub(crate) fn dressed(piece: Piece, k: usize, kin: u8, d: Dress, suited: bool, grain: i32) -> Option<(IVec3, IVec3, usize)> {
    let l = d.on(k, kin, suited)?;
    let flags = l.scar as u8 | (l.exo as u8) << 1 | (l.jets as u8) << 2 | (l.hook as u8) << 3 | ((l.side > 0.) as u8) << 4;
    let key = (piece, suited, grain, [kin, l.outfit, l.face, l.hat, l.neck, l.made as u8, flags, 0, 0, 0, 0]);
    let mut all = store();
    if let Some(p) = all.places.get(&key) {
        return Some(*p);
    }
    let b = bit(piece);
    let own = piece.bounds(suited);
    let (lo, hi) = l.bounds(b, own);
    let size = (hi - lo) * FINGERS;
    if all.cells.len() + size.element_product() as usize > ROOM {
        return None;
    }
    // Hair that would stick out of a cap is under it.
    let base = match (piece, l.hat) {
        (Piece::Head(h), 1 | 2) if h % CAT != 3 && h % CAT != 5 => Piece::Head(h / CAT * CAT + 7),
        (p, _) => p,
    };
    let coarse = piece.grain(grain) != FINGERS;
    let at = all.cells.len();
    for z in 0..size.z {
        for y in 0..size.y {
            for x in 0..size.x {
                let p = lo.as_vec3() + (IVec3::new(x, y, z).as_vec3() + 0.5) / FINGERS as f32;
                let q = ((p * grain as f32).floor() + 0.5) / grain as f32;
                let inside = p.cmpge(own.0.as_vec3()).all() && p.cmplt(own.1.as_vec3()).all();
                let was = if inside { base.look(if coarse { q } else { p }, suited, grain) } else { 0 };
                let q = (p.floor()) + 0.5;
                all.cells.push(l.paint(b, p, q, was, suited));
            }
        }
    }
    let end = all.cells.len().next_multiple_of(4);
    all.cells.resize(end, 0);
    all.places.insert(key, (lo, hi, at));
    Some((lo, hi, at))
}
/// Before a picture: begin again once it is nearly full. What is on nobody near by then is
/// gone, and everything else is made again.
pub fn tidy() {
    let mut all = store();
    if all.cells.len() > FULL {
        *all = Store::default();
    }
}
/// What has been added since this was last asked, and where it goes.
pub fn fresh() -> Option<(usize, Vec<u8>)> {
    let mut all = store();
    let end = all.cells.len();
    let from = std::mem::replace(&mut all.sent, end);
    (from < all.cells.len()).then(|| (from, all.cells[from..].to_vec()))
}
/// A copy of the cells of one piece.
pub fn cells(at: usize, n: usize) -> Vec<u8> {
    store().cells[at..at + n].to_vec()
}
