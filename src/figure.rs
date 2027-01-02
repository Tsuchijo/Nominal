//! What people look like, and how they hold themselves. Only for the eye: what can be
//! hit is in body.rs, and nothing here changes the game.
//!
//! Every piece is described in cells from the joint it turns about, with up along Y and
//! the front along -Z, and then cut into voxels of whatever size.
use crate::body::Frame;
use glam::{IVec3, Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};
/// Voxels to a cell, each way, or SMOOTH. People are made of whole cells, like ships.
pub const GRAIN: i32 = 1;
/// Of half the size.
pub const HALF: i32 = 2;
/// Not in voxels at all, but as a rounded surface through a finer grid.
pub const SMOOTH: i32 = 0;
/// Points of that grid to a cell.
pub const FINE: i32 = 6;
/// How people are drawn in the game. NOMINAL_FIGURES can be fine or smooth, for
/// the other bodies.
pub fn grain() -> i32 {
    static CHOICE: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    *CHOICE.get_or_init(|| match std::env::var("NOMINAL_FIGURES").as_deref() {
        Ok("fine") => HALF,
        Ok("smooth") => SMOOTH,
        _ => GRAIN,
    })
}
/// What a voxel is made of. The colors are in trace.wgsl, and those from CLOTH on depend
/// on who it is. Eyes and mouths are drawn there too, since they are finer than voxels.
pub(crate) mod ink {
    pub const FUR: u8 = 1;
    pub const PALE: u8 = 2;
    pub const DARK: u8 = 4;
    pub const PAD: u8 = 6;
    pub const HAIR: u8 = 7;
    pub const SHELL: u8 = 8;
    pub const METAL: u8 = 9;
    /// Stripes, of the same color as brows.
    pub const MARK: u8 = 14;
    /// The metal of a skull, which has a color of its own.
    pub const STEEL: u8 = 15;
    pub const LAMP: u8 = 11;
    pub const CLOTH: u8 = 16;
    pub const TRIM: u8 = 17;
    pub const SUIT: u8 = 19;
    pub const BAND: u8 = 20;
    /// Lit, in the color of the eyes.
    pub const GLOW: u8 = 26;
    /// For what is in attire.rs.
    pub const SCAR: u8 = 29;
    pub const LEATHER: u8 = 30;
    pub const HAZARD: u8 = 31;
    /// That of teeth, and of wool.
    pub const CREAM: u8 = 5;
}
use ink::*;
/// Voxels to a cell in hands, which have fingers.
pub(crate) const FINGERS: i32 = 3;
/// What a hand does.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Fist {
    Loose,
    /// Closed around a handle.
    Round,
    /// Flat against something.
    Flat,
}
/// How somebody has hold of a thing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Clasp {
    Loose,
    /// Around a handle, with the thumb toward this way along it.
    Round(Vec3),
    /// With the palm facing this way.
    Flat(Vec3),
}
impl Clasp {
    fn fist(self) -> Fist {
        match self {
            Clasp::Loose => Fist::Loose,
            Clasp::Round(_) => Fist::Round,
            Clasp::Flat(_) => Fist::Flat,
        }
    }
    /// From the wrist to what is held, along the forearm and out of the palm.
    fn at(self) -> Vec3 {
        match self {
            Clasp::Round(_) => Vec3::new(0., -1.95, 0.75),
            _ => Vec3::new(0., -1.5, 0.7),
        }
    }
    /// Turn of a forearm that goes along `way`. The left one is mirrored.
    fn turn(self, way: Vec3, side: f32) -> Option<Quat> {
        let y = -way;
        let x = match self {
            Clasp::Loose => return None,
            Clasp::Round(up) => -up * side,
            Clasp::Flat(palm) => y.cross(palm),
        };
        let x = x.reject_from_normalized(y).try_normalize()?;
        Some(Quat::from_mat3(&glam::Mat3::from_cols(x, y, x.cross(y))).normalize())
    }
}
/// How somebody is dressed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Livery {
    /// The players, in a suit of this color.
    Crew(u8),
    Raider,
    /// Those who live at a station or fly with the crew.
    Staff,
}
impl Livery {
    /// Its number in trace.wgsl.
    pub fn code(self) -> u32 {
        match self {
            Livery::Crew(suit) => suit as u32,
            Livery::Raider => 8,
            Livery::Staff => 9,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Piece {
    /// With one of the hairstyles, and 16 more for a cat.
    Head(u8),
    Torso,
    /// The same for that: a fox or a cat.
    Tail(u8),
    Upper,
    /// Forearm and hand, one for each side.
    Fore(Fist),
    ForeLeft(Fist),
    Thigh,
    Shin,
    /// From the ankle, which is off the ground, to the toes.
    Hock,
    Foot,
    /// The same of a synth. The left forearm and both legs are machines.
    SynthTorso,
    SynthUpper,
    SynthFore(Fist),
    SynthForeLeft(Fist),
    SynthThigh,
    SynthShin,
    SynthHock,
    SynthFoot,
    /// And of a weasel, who is slim and has dark hands and feet.
    WeaselTorso,
    WeaselFore(Fist),
    WeaselForeLeft(Fist),
    WeaselHock,
    WeaselFoot,
    /// And of a robot with a screen for a face. It has the legs of a person, and no tail.
    TellyTorso,
    TellyUpper,
    TellyFore(Fist),
    TellyForeLeft(Fist),
    TellyThigh,
    TellyShin,
    TellyHock,
    TellyFoot,
}
/// Nobody's head at all, for a suit on its rack.
pub const EMPTY: u8 = HAIRS as u8;
/// What is added to a hairstyle for the head of a cat.
pub const CAT: u8 = 16;
/// And for that of a synth, which has crests in place of hair.
pub const SYNTH: u8 = 2 * CAT;
pub const CRESTS: u8 = 4;
/// And for that of a weasel.
pub const WEASEL: u8 = 3 * CAT;
/// And for that of a robot, with an aerial on top.
pub const TELLY: u8 = 4 * CAT;
pub const AERIALS: u8 = 4;
const PIECES: [Piece; 60 + 3 * HAIRS as usize] = {
    use {Fist::*, Piece::*};
    [Head(0), Head(1), Head(2), Head(3), Head(4), Head(5), Head(6), Head(7), Head(EMPTY), Head(16), Head(17), Head(18), Head(19), Head(20), Head(21), Head(22), Head(23), Torso, Tail(0), Tail(1), Upper, Fore(Loose), Fore(Round), Fore(Flat), ForeLeft(Loose), ForeLeft(Round), ForeLeft(Flat), Thigh, Shin, Hock, Foot,
        Head(32), Head(33), Head(34), Head(35), Head(SYNTH + EMPTY), Tail(2), SynthTorso, SynthUpper, SynthFore(Loose), SynthFore(Round), SynthFore(Flat), SynthForeLeft(Loose), SynthForeLeft(Round), SynthForeLeft(Flat), SynthThigh, SynthShin, SynthHock, SynthFoot,
        Head(48), Head(49), Head(50), Head(51), Head(52), Head(53), Head(54), Head(55), Tail(3), WeaselTorso, WeaselFore(Loose), WeaselFore(Round), WeaselFore(Flat), WeaselForeLeft(Loose), WeaselForeLeft(Round), WeaselForeLeft(Flat), WeaselHock, WeaselFoot,
        Head(64), Head(65), Head(66), Head(67), Head(TELLY + EMPTY), TellyTorso, TellyUpper, TellyFore(Loose), TellyFore(Round), TellyFore(Flat), TellyForeLeft(Loose), TellyForeLeft(Round), TellyForeLeft(Flat), TellyThigh, TellyShin, TellyHock, TellyFoot]
};
/// Pieces that somebody is drawn with.
pub const COUNT: usize = 15;
/// Middle of the helmet from the eyes, its outer radius, and that of the visor.
pub const BALL: (Vec3, f32, f32) = (Vec3::new(0., 0.2, 0.7), 6.6, 6.1);
/// Middle of the right eye from the point between both, and its size. They are round and
/// have lids of their own, so trace.wgsl draws them. The head has sockets for them.
pub const EYE: (Vec3, Vec3) = (Vec3::new(2.05, 0.1, -1.95), Vec3::new(1.65, 1.85, 0.95));
/// How much larger the lids are than the eye below them.
pub const LID: f32 = 1.08;
/// How far the opening of the helmet reaches around, as a cosine, and how far down it
/// is tipped, so that there is room for a snout.
pub const OPEN: f32 = 0.42;
pub const TIP: f32 = 0.16;
/// Joints, from the eyes, on the right side.
pub const SHOULDER: Vec3 = Vec3::new(4.0, -6.4, 0.3);
const HIP: Vec3 = Vec3::new(1.75, -13.4, 0.3);
const RUMP: Vec3 = Vec3::new(0., -12.6, 1.6);
/// Lengths of the limbs, to the wrist and to the ankle, and from there to the toes.
const ARM: (f32, f32) = (4.4, 4.2);
const LEG: (f32, f32) = (5.1, 5.2);
const HOCK: f32 = 3.9;
/// The same for somebody whose heels are on the ground.
const FLAT: ((f32, f32), f32, f32) = ((5.4, 5.4), 1.2, 0.);
/// Lengths of a leg, as above, and how far its last part leans.
pub(crate) fn legs(kin: u8) -> ((f32, f32), f32, f32) {
    if kin == TELLY / CAT { FLAT } else { (LEG, HOCK, LEAN) }
}
/// How far that leans back over the toes, standing.
const LEAN: f32 = 0.55;
/// From the joint of the toes to the sole.
const SOLE: f32 = 1.;
pub(crate) fn boxed(p: Vec3, lo: [f32; 3], hi: [f32; 3]) -> bool {
    p.cmpge(lo.into()).all() && p.cmple(hi.into()).all()
}
/// A box with its corners taken off.
pub(crate) fn blob(p: Vec3, middle: [f32; 3], half: [f32; 3], round: f32) -> bool {
    let q = (p - Vec3::from(middle)).abs() - Vec3::from(half) + round;
    q.max(Vec3::ZERO).length() <= round && q.max_element() <= round
}
impl Piece {
    /// The same for another kind of body.
    fn of(self, kin: u8) -> Self {
        match self {
            Piece::Torso if kin == WEASEL / CAT => Piece::WeaselTorso,
            Piece::Fore(f) if kin == WEASEL / CAT => Piece::WeaselFore(f),
            Piece::ForeLeft(f) if kin == WEASEL / CAT => Piece::WeaselForeLeft(f),
            Piece::Hock if kin == WEASEL / CAT => Piece::WeaselHock,
            Piece::Foot if kin == WEASEL / CAT => Piece::WeaselFoot,
            Piece::Torso if kin == TELLY / CAT => Piece::TellyTorso,
            Piece::Upper if kin == TELLY / CAT => Piece::TellyUpper,
            Piece::Fore(f) if kin == TELLY / CAT => Piece::TellyFore(f),
            Piece::ForeLeft(f) if kin == TELLY / CAT => Piece::TellyForeLeft(f),
            Piece::Thigh if kin == TELLY / CAT => Piece::TellyThigh,
            Piece::Shin if kin == TELLY / CAT => Piece::TellyShin,
            Piece::Hock if kin == TELLY / CAT => Piece::TellyHock,
            Piece::Foot if kin == TELLY / CAT => Piece::TellyFoot,
            Piece::Tail(_) if kin == TELLY / CAT => Piece::Head(TELLY + EMPTY),
            _ if kin != SYNTH / CAT => self,
            Piece::Torso => Piece::SynthTorso,
            Piece::Upper => Piece::SynthUpper,
            Piece::Fore(f) => Piece::SynthFore(f),
            Piece::ForeLeft(f) => Piece::SynthForeLeft(f),
            Piece::Thigh => Piece::SynthThigh,
            Piece::Shin => Piece::SynthShin,
            Piece::Hock => Piece::SynthHock,
            Piece::Foot => Piece::SynthFoot,
            p => p,
        }
    }
    /// The box it is in, in cells.
    pub(crate) fn bounds(self, suited: bool) -> (IVec3, IVec3) {
        let v = IVec3::new;
        let same = match self {
            Piece::Head(h) => Piece::Head(h % CAT),
            Piece::WeaselTorso => Piece::Torso,
            Piece::WeaselFore(f) | Piece::WeaselForeLeft(f) => Piece::Fore(f),
            Piece::WeaselHock => Piece::Hock,
            Piece::WeaselFoot => Piece::Foot,
            Piece::TellyTorso => Piece::Torso,
            Piece::TellyUpper => Piece::Upper,
            Piece::TellyFore(f) | Piece::TellyForeLeft(f) => Piece::Fore(f),
            Piece::TellyThigh => Piece::Thigh,
            Piece::TellyShin => Piece::Shin,
            Piece::TellyHock => Piece::Hock,
            Piece::TellyFoot => Piece::Foot,
            p => p,
        };
        match (self, suited) {
            (Piece::Head(h), _) if h == SYNTH + EMPTY || h == TELLY + EMPTY => return (v(-1, -1, -1), v(1, 1, 1)),
            (Piece::Head(h), _) if h >= TELLY => return (v(-7, -5, -5), v(7, 11, 7)),
            (Piece::Head(h), _) if (SYNTH..WEASEL).contains(&h) => return (v(-7, -8, -8), v(7, 5, 11)),
            _ => {}
        }
        match (same, suited) {
            (Piece::Head(MOHAWK), false) => (v(-8, -4, -6), v(8, 10, 9)),
            (Piece::Head(PONYTAIL), false) => (v(-8, -6, -6), v(8, 8, 11)),
            (Piece::Head(MANE), false) => (v(-8, -7, -6), v(8, 8, 8)),
            (Piece::Head(_), false) => (v(-8, -4, -6), v(8, 8, 7)),
            (Piece::Head(_), true) => (v(-7, -8, -7), v(7, 7, 8)),
            (Piece::Torso, false) => (v(-5, -15, -4), v(5, -2, 3)),
            (Piece::Torso, true) => (v(-6, -15, -4), v(6, -4, 7)),
            (Piece::Tail(0), _) => (v(-2, -2, 0), v(2, 2, 6)),
            (Piece::Tail(2), _) => (v(-3, -10, -3), v(3, 4, 18)),
            (Piece::Tail(3), _) => (v(-3, -6, -1), v(3, 4, 17)),
            (Piece::Tail(_), _) => (v(-2, -4, -1), v(2, 7, 13)),
            (Piece::Upper, _) => (v(-2, -6, -2), v(2, 2, 2)),
            (Piece::Fore(_) | Piece::ForeLeft(_), _) => (v(-3, -9, -2), v(3, 2, 3)),
            (Piece::Thigh, _) => (v(-3, -8, -3), v(3, 3, 3)),
            (Piece::Shin, _) => (v(-3, -8, -3), v(3, 3, 3)),
            (Piece::Hock, _) => (v(-2, -6, -2), v(2, 2, 2)),
            (Piece::Foot, _) => (v(-2, -2, -4), v(2, 2, 2)),
            (Piece::SynthTorso, _) => (v(-6, -15, -4), v(6, -2, 6)),
            (Piece::SynthUpper, _) => (v(-3, -6, -3), v(3, 3, 3)),
            (Piece::SynthFore(_) | Piece::SynthForeLeft(_), _) => (v(-3, -9, -2), v(3, 2, 3)),
            (Piece::SynthThigh | Piece::SynthShin, _) => (v(-3, -8, -3), v(3, 3, 3)),
            (Piece::SynthHock, _) => (v(-2, -6, -2), v(2, 2, 2)),
            (Piece::SynthFoot, _) => (v(-3, -2, -6), v(3, 2, 3)),
            // Those are the size of the others.
            _ => unreachable!(),
        }
    }
    /// Voxels to a cell for somebody of this grain.
    pub(crate) fn grain(self, grain: i32) -> i32 {
        match self {
            Piece::Fore(_) | Piece::ForeLeft(_) | Piece::WeaselFore(_) | Piece::WeaselForeLeft(_) | Piece::SynthFore(_) | Piece::SynthForeLeft(_) | Piece::SynthFoot | Piece::TellyFoot | Piece::TellyFore(_) | Piece::TellyForeLeft(_) if grain != SMOOTH => FINGERS,
            _ => grain,
        }
    }
    pub(crate) fn look(self, p: Vec3, suited: bool, grain: i32) -> u8 {
        let a = Vec3::new(p.x.abs(), p.y, p.z);
        match self {
            Piece::Head(h) if h == SYNTH + EMPTY || h == TELLY + EMPTY => 0,
            Piece::Head(h) if h >= TELLY => telly_head(a, p, h - TELLY),
            Piece::Head(h) if (SYNTH..WEASEL).contains(&h) => synth_head(a, p, grain, h - SYNTH).unwrap_or(0),
            Piece::Head(EMPTY) => helmet(p).filter(|_| suited).unwrap_or(0),
            Piece::Head(h) if suited => helmet(p).or_else(|| face(a, p, true, grain, h)).unwrap_or(0),
            Piece::Head(h) => face(a, p, false, grain, h).unwrap_or(0),
            Piece::Torso if suited => pack(a, p),
            Piece::Torso => jumpsuit(a, p),
            Piece::Tail(2) => synth_tail(p, suited),
            Piece::Tail(1) => cat_tail(p, suited),
            Piece::Tail(3) => weasel_tail(p, suited),
            Piece::Tail(_) => {
                // Thickest past the middle, and pale at the tip.
                let thick = 0.75 + 0.7 * (p.z / 5. * PI).sin().max(0.);
                let whole = p.x.abs().max(p.y.abs()) <= thick && (0. ..5.).contains(&p.z);
                match (whole, suited) {
                    (false, _) => 0,
                    (_, true) if p.z > 4. => BAND,
                    (_, true) => SUIT,
                    _ if p.z > 3.6 => PALE,
                    _ => FUR,
                }
            }
            Piece::Upper => match suited {
                true if !blob(p, [0., -2.1, 0.], [1.75, 3.1, 1.75], 0.7) => 0,
                true if (-2.6..-1.4).contains(&p.y) => BAND,
                true => SUIT,
                _ if !blob(p, [0., -2.1, 0.], [1.25, 2.9, 1.25], 0.45) => 0,
                _ => CLOTH,
            },
            Piece::ForeLeft(f) => Piece::Fore(f).look(Vec3::new(-p.x, p.y, p.z), suited, grain),
            Piece::Fore(f) if grain != SMOOTH => {
                if let Some(ink) = fingers(p, f, suited) {
                    return ink;
                }
                // The arm itself is as coarse as the rest of the body.
                let p = ((p * grain as f32).floor() + 0.5) / grain as f32;
                match suited {
                    true if p.x.abs().max(p.z.abs()) <= 1.75 && (-4.1..-3.4).contains(&p.y) => METAL,
                    true if blob(p, [0., -1.6, 0.], [1.6, 2.4, 1.6], 0.5) => SUIT,
                    true => 0,
                    _ if blob(p, [0., -0.9, 0.], [1.2, 1.7, 1.2], 0.4) => match p.y < -2. {
                        true => TRIM,
                        false => CLOTH,
                    },
                    _ if blob(p, [0., -3., 0.], [0.85, 1.2, 0.85], 0.2) => FUR,
                    _ => 0,
                }
            }
            Piece::Fore(_) => match suited {
                // Gloves, with a ring at the wrist.
                true if a.x.max(p.z.abs()) <= 1.75 && (-4.1..-3.4).contains(&p.y) => METAL,
                true if hand(p, 0.14).is_some() => BAND,
                true if blob(p, [0., -1.6, 0.], [1.6, 2.4, 1.6], 0.5) => SUIT,
                true => 0,
                _ if blob(p, [0., -0.9, 0.], [1.2, 1.7, 1.2], 0.4) => match p.y < -2. {
                    true => TRIM,
                    false => CLOTH,
                },
                _ => match limb(p - Vec3::NEG_Y * 1.5, 2.6, 0.95, 0.72, grain) {
                    true => FUR,
                    false => hand(p, 0.).unwrap_or(0),
                },
            },
            Piece::Thigh => match suited {
                true if limb(p, LEG.0, 2.1, 1.75, grain) => SUIT,
                false if limb(p, LEG.0, 1.85, 1.35, grain) => CLOTH,
                _ => 0,
            },
            Piece::Shin => match suited {
                true if blob(p, [0., -0.2, -1.3], [1.3, 1.1, 0.8], 0.3) => BAND,
                true if limb(p, LEG.1, 1.75, 1.5, grain) => match p.y < -4.4 {
                    true => METAL,
                    false => SUIT,
                },
                true => 0,
                // The jumpsuit goes down to the ankle and no farther.
                _ if p.y < -4.4 && p.y > -5.5 && a.x.max(p.z.abs()) < 1.2 => TRIM,
                _ if limb(p, LEG.1 - 0.4, 1.4, 1., grain) => CLOTH,
                _ if limb(p, LEG.1, 0.9, 0.9, grain) => FUR,
                _ => 0,
            },
            Piece::Hock => match suited {
                true if limb(p, HOCK, 1.45, 1.35, grain) => match p.y > -1. {
                    true => METAL,
                    false => BAND,
                },
                false if limb(p, HOCK, 0.95, 0.85, grain) => FUR,
                // A bit of fluff at the heel.
                false if tuft(p, [0., 0., 0.4], [0., 0.9, 1.9], 0.8) => FUR,
                _ => 0,
            },
            Piece::Foot => foot(p, suited, grain),
            Piece::WeaselTorso if suited => pack(a, p),
            // Slim, with a pale throat.
            Piece::WeaselTorso => match jumpsuit(Vec3::new(a.x * 1.18, a.y, a.z), Vec3::new(p.x * 1.18, p.y, p.z)) {
                FUR if p.z < 0. => PALE,
                ink => ink,
            },
            Piece::WeaselFore(f) => socks(Piece::Fore(f).look(p, suited, grain)),
            Piece::WeaselForeLeft(f) => socks(Piece::ForeLeft(f).look(p, suited, grain)),
            Piece::WeaselHock => socks(Piece::Hock.look(p, suited, grain)),
            Piece::WeaselFoot => socks(Piece::Foot.look(p, suited, grain)),
            Piece::TellyTorso if suited => pack(a, p),
            // A neck of metal rings, and nothing of fur.
            Piece::TellyTorso => match jumpsuit(a, p) {
                _ if a.x < 1. && p.z.abs() < 1. && (-6. ..-3.).contains(&p.y) => ribbed(p.y),
                FUR if p.y < -4. && p.z < -1. => DARK,
                FUR | PALE => 0,
                ink => ink,
            },
            Piece::TellyUpper if suited => Piece::Upper.look(p, suited, grain),
            // Short sleeves, and a joint at the elbow.
            Piece::TellyUpper => match Piece::Upper.look(p, suited, grain) {
                CLOTH if p.y < -4. => DARK,
                CLOTH if p.y < -3. => METAL,
                CLOTH if p.y < -2. => TRIM,
                ink => ink,
            },
            Piece::TellyForeLeft(f) => Piece::TellyFore(f).look(Vec3::new(-p.x, p.y, p.z), suited, grain),
            Piece::TellyFore(f) => match Piece::Fore(f).look(p, suited, grain) {
                ink if suited => ink,
                // A shell in their color, and hands of metal.
                CLOTH => FUR,
                TRIM => DARK,
                FUR => METAL,
                PAD => DARK,
                ink => ink,
            },
            Piece::TellyThigh => match suited {
                true if limb(p, FLAT.0.0, 2.1, 1.75, grain) => SUIT,
                false if limb(p, FLAT.0.0, 1.85, 1.5, grain) => CLOTH,
                _ => 0,
            },
            Piece::TellyShin => match suited {
                true if blob(p, [0., -0.2, -1.3], [1.3, 1.1, 0.8], 0.3) => BAND,
                true if limb(p, FLAT.0.1, 1.75, 1.6, grain) => if p.y < -4.4 { METAL } else { SUIT },
                true => 0,
                // A plate over the knee, trousers down to the middle, and a shell below.
                _ if blob(p, [0., -0.4, -1.3], [1.1, 1.2, 0.7], 0.3) => STEEL,
                _ if !limb(p, FLAT.0.1, 1.5, 1.4, grain) => 0,
                _ if p.y > -1. => CLOTH,
                _ if p.y > -2. => TRIM,
                _ if p.y < -5. => DARK,
                _ => FUR,
            },
            Piece::TellyHock => match limb(p, FLAT.1, 1.2, 1.2, grain) {
                true => if suited { BAND } else { METAL },
                false => 0,
            },
            // A boot with a toe cap.
            Piece::TellyFoot => match blob(p, [0., 0., -0.9], [if suited { 1.7 } else { 1.45 }, 0.98, 2.6], 0.4) && !(p.z < -2. && p.y > 0.4) {
                false => 0,
                true if p.y < -0.1 && suited || p.y < -0.5 => DARK,
                true if suited => BAND,
                true if p.z < -2. => STEEL,
                true => FUR,
            },
            Piece::SynthTorso => synth_torso(a, p, suited),
            Piece::SynthForeLeft(f) => {
                if claws(Vec3::new(-p.x, p.y, p.z), f, suited) {
                    return if suited { METAL } else { DARK };
                }
                let ink = Piece::ForeLeft(f).look(p, suited, grain);
                match ink {
                    _ if suited => ink,
                    FUR | TRIM => METAL,
                    PAD | CLOTH => DARK,
                    _ => ink,
                }
            }
            Piece::SynthFore(f) if claws(p, f, suited) => if suited { METAL } else { DARK },
            // Sleeves end at the shoulders, and there are no pads on these hands.
            Piece::SynthFore(f) => match Piece::Fore(f).look(p, suited, grain) {
                CLOTH if !suited => FUR,
                PAD => PALE,
                ink => ink,
            },
            Piece::SynthUpper if suited => Piece::Upper.look(p, suited, grain),
            Piece::SynthUpper => match () {
                // Guards over the shoulders, of the same metal as the skull.
                _ if blob(p, [0., 0.2, 0.], [1.6, 1.2, 1.6], 0.5) => STEEL,
                _ if !blob(p, [0., -2.1, 0.], [1.4, 2.9, 1.4], 0.45) => 0,
                _ if (-3.1..-2.).contains(&p.y) => TRIM,
                _ => FUR,
            },
            Piece::SynthThigh if suited => Piece::Thigh.look(p, suited, grain),
            Piece::SynthThigh => match limb(p, LEG.0, 1.9, 1.4, grain) {
                true if p.y < -4.4 => METAL,
                true => CLOTH,
                false => 0,
            },
            Piece::SynthShin if suited => Piece::Shin.look(p, suited, grain),
            // A plate in front, and a piston behind it.
            Piece::SynthShin => match () {
                _ if blob(p, [0., -2., -0.9], [1.1, 2.8, 0.9], 0.3) => if p.y > -2. { STEEL } else { METAL },
                _ if boxed(a, [0., -LEG.1, 0.], [1., 0., 1.]) => DARK,
                _ if boxed(a, [0., -4.2, 1.], [1., -1., 2.]) => if p.y < -2.9 { TRIM } else { METAL },
                _ if limb(p, LEG.1, 1.2, 1., grain) => DARK,
                _ => 0,
            },
            Piece::SynthHock if suited => Piece::Hock.look(p, suited, grain),
            Piece::SynthHock => match limb(p, HOCK, 1.3, 1.2, grain) {
                true if p.y > -1. || p.y < -3. => METAL,
                true => DARK,
                false => 0,
            },
            Piece::SynthFoot => synth_foot(a, p, suited, grain),
        }
    }
}
/// The right hand of the voxel models: a palm, three fingers and a thumb, with gaps in
/// between. The palm is at the back, which is below when the arm reaches out. Gloves
/// are thicker, but not on the side that holds something.
pub(crate) fn fingers(p: Vec3, fist: Fist, glove: bool) -> Option<u8> {
    let m = if glove { 0.34 } else { 0. };
    let on = |x: [f32; 2], y: [f32; 2], z: [f32; 2]| {
        let within = |v: f32, [lo, hi]: [f32; 2]| (lo..=hi).contains(&v);
        within(p.x, x) && within(p.y, y) && within(p.z, z)
    };
    let wide = 1.34 + m;
    let palm = on([-wide, wide], [-5.68, -4.01], [-0.68 - m, 0.68]);
    let mut tip = false;
    let mut finger = false;
    for c in [-1., 0., 1.] {
        let x = [c - 0.34, c + 0.34];
        let long = if c == 0. { 0.34 } else { 0. };
        match fist {
            Fist::Loose => {
                finger |= on(x, [-6.68, -5.68], [-0.68 - m, 0.01]);
                tip |= on(x, [-7.34 - long, -6.68], [-0.34 - m, 0.34]);
            }
            Fist::Flat => {
                finger |= on(x, [-6.68, -5.68], [-m, 0.68]);
                tip |= on(x, [-7.34 - long, -6.68], [-m, 0.68]);
            }
            Fist::Round => {
                finger |= on(x, [-6.68, -5.68], [-0.68 - m, 0.01]);
                finger |= on(x, [-7.34 - m, -6.68], [-0.68 - m, 1.34]);
                tip |= on(x, [-7.34 - m, -5.99], [1.32, 2.01]);
            }
        }
    }
    let side = |from: f32, to: f32| [-to - m, -from - m];
    let thumb = match fist {
        Fist::Loose => {
            on(side(1.32, 2.01), [-5.68, -4.68], [-0.34, 0.34]) || on(side(1.66, 2.34), [-6.34, -5.68], [-0.01, 0.68])
        }
        Fist::Flat => {
            on(side(1.32, 2.01), [-5.34, -4.68], [-0.01, 0.68]) || on(side(1.66, 2.34), [-6.34, -5.34], [-0.01, 0.68])
        }
        // Over the ends of the fingers.
        Fist::Round => {
            on(side(1.32, 2.01), [-5.68, -4.68], [-0.01, 1.34]) || on([-2.01 - m, 0.01], [-5.68, -5.01], [1.32, 2.01])
        }
    };
    if !(palm || finger || tip || thumb) {
        return None;
    }
    let inner = p.z > 0.01 && fist != Fist::Round;
    Some(match () {
        _ if glove => BAND,
        _ if palm && p.z > 0.34 && on([-0.68, 0.68], [-5.34, -4.68], [0., 1.]) => PAD,
        _ if tip && inner && p.y < -7.01 => PAD,
        _ => FUR,
    })
}
/// The claws on the right hand of a synth, which take the place of the ends of the fingers
/// and bend to the palm. They stick out of gloves as well.
fn claws(p: Vec3, fist: Fist, glove: bool) -> bool {
    let on = |x: [f32; 2], y: [f32; 2], z: [f32; 2]| {
        let within = |v: f32, [lo, hi]: [f32; 2]| (lo..=hi).contains(&v);
        within(p.x, x) && within(p.y, y) && within(p.z, z)
    };
    let m = if glove { 0.34 } else { 0. };
    let fingers = [-1., 0., 1.].iter().any(|&c| {
        // Two voxels wide, and one at the point.
        let (x, point) = ([c - 0.34, c + 0.34], [c - 0.34, c + 0.01]);
        let from = if c == 0. { -7.34 } else { -7.01 };
        match fist {
            Fist::Loose => {
                on(x, [from - 0.67, from], [-0.34, 0.34]) || on(point, [from - 1.34, from - 0.66], [-0.01, 0.67])
            }
            Fist::Flat => on(x, [from - 0.67, from], [-0.01, 0.67]) || on(point, [from - 1.34, from - 0.66], [-0.01, 0.34]),
            Fist::Round => on(x, [-6.34, -5.66], [1.66, 2.34]) || on(point, [-5.68, -5.01], [1.99, 2.34]),
        }
    });
    let side = |from: f32, to: f32| [-to - m, -from - m];
    fingers
        || match fist {
            Fist::Round => on([-0.34, 0.67], [-5.68, -5.34], [1.66, 2.01]),
            _ => on(side(1.99, 2.34), [-7.34, -6.01], [0.32, 0.67]),
        }
}
/// A part of a limb that hangs down from its joint, with its width at both ends.
pub(crate) fn limb(p: Vec3, long: f32, top: f32, low: f32, grain: i32) -> bool {
    let s = (-p.y / long).clamp(0., 1.);
    let wide = top + (low - top) * s;
    let past = (p.y + long * s).abs();
    match grain == SMOOTH {
        true => Vec3::new(p.x, past, p.z).length() <= wide,
        false => p.x.abs().max(p.z.abs()) <= wide && p.x.abs() + p.z.abs() <= wide * 1.7 && past <= wide * 0.6,
    }
}
/// A bar with round ends.
pub(crate) fn bar(p: Vec3, a: [f32; 3], b: [f32; 3], wide: f32) -> bool {
    let (a, b) = (Vec3::from(a), Vec3::from(b));
    let s = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0., 1.);
    p.distance(a.lerp(b, s)) <= wide
}
/// The right hand of the smooth model, with the palm to the back and somewhat curled:
/// three fingers of two joints and a thumb. Gloves are thicker.
fn hand(p: Vec3, more: f32) -> Option<u8> {
    let palm = round(p, [0., -4.95, 0.], [1.3 + more, 1.25 + more, 0.72 + more], 2.4);
    let fingers = [(-1., 1.35, -0.12), (0., 1.6, 0.), (1., 1.25, 0.14)];
    let tips = fingers.map(|(x, long, out)| {
        let knuckle = [x * 0.88, -5.7, -0.1];
        let middle = [x * 0.98 + out, -5.7 - long * 0.62, 0.];
        let tip = [x + out, -5.7 - long * 1.15, 0.5];
        let on = bar(p, knuckle, middle, 0.44 + more) || bar(p, middle, tip, 0.4 + more);
        (on, p.distance(tip.into()) < 0.62 && p.z > 0.55)
    });
    let thumb = bar(p, [-0.9, -4.5, 0.], [-1.65, -5.4, 0.2], 0.46 + more)
        || bar(p, [-1.65, -5.4, 0.2], [-1.75, -6.2, 0.5], 0.4 + more);
    if !palm && !thumb && !tips.iter().any(|t| t.0) {
        return None;
    }
    let pad = p.z > 0.38 && round(p, [0.05, -5., 0.6], [0.8, 0.62, 0.6], 2.);
    let ball = p.z > 0.55 && p.distance(Vec3::new(-1.75, -6.2, 0.5)) < 0.6;
    Some(if pad || ball || tips.iter().any(|t| t.0 && t.1) { PAD } else { FUR })
}
/// Toes flat on the ground, from the joint at the end of the hock.
fn foot(p: Vec3, suited: bool, grain: i32) -> u8 {
    if suited {
        return match blob(p, [0., 0., -0.8], [1.75, 0.98, 2.4], 0.6) {
            false => 0,
            true if p.y < -0.6 => DARK,
            true => BAND,
        };
    }
    if grain == SMOOTH {
        let ball = round(p, [0., -0.2, -0.3], [1.4, 0.8, 1.4], 2.3);
        let toes = [(-1., 1.9), (0., 2.3), (1., 1.9)];
        let on = |(x, z): (f32, f32)| {
            let toe = round(p, [x * 0.92, -0.35, -z + 0.5], [0.6, 0.65, 1.15], 2.2);
            (toe, toe && p.y < -0.62 && p.z < -z + 0.6)
        };
        let toes = toes.map(on);
        let pad = ball && p.y < -0.62 && p.x.abs() < 0.85 && (-0.9..0.6).contains(&p.z);
        return match ball || toes.iter().any(|t| t.0) {
            false => 0,
            true if pad || toes.iter().any(|t| t.1) => PAD,
            true => FUR,
        };
    }
    let whole = blob(p, [0., -0.25, -0.4], [1.4, 0.75, 1.5], 0.3);
    let toes = p.z < -1.6 && p.z > -3.1 && p.y > -1. && p.y < 0.1 && p.x.abs() < 1.5;
    let toes = toes && (p.x.abs() < 0.5 || p.x.abs() > 1.) && (p.x.abs() < 0.5 || p.z > -2.6);
    match (whole, toes) {
        (false, false) => 0,
        // Pads on the sole, with fur between them.
        (_, true) if p.y < -0.5 => PAD,
        (true, _) if p.y < -0.5 && p.x.abs() < 1. && (-1.1..0.6).contains(&p.z) => PAD,
        _ => FUR,
    }
}
fn jumpsuit(a: Vec3, p: Vec3) -> u8 {
    // Fluff that does not fit into the collar.
    if tuft(a, [0., -4.4, -1.], [0.2, -6.6, -3.], 1.2) || tuft(a, [1., -4.2, -0.8], [1.7, -5.6, -2.8], 0.9) {
        return PALE;
    }
    // A short neck, in an open collar.
    if boxed(a, [0., -6., -1.2], [1.3, -2.2, 1.6]) && !(a.x > 1. && p.z.abs() > 1.) {
        return FUR;
    }
    // Narrower at the waist.
    let taper = 3.3 - 0.5 * (1. - ((p.y + 11.2) / 1.8).abs()).max(0.);
    let chest = blob(p, [0., -9.2, 0.2], [taper, 4.6, 1.9], 0.6);
    if boxed(a, [0., -5.4, -1.8], [2.3, -4.1, 2.1]) {
        // The collar is open at the throat.
        return if a.x < 0.6 && p.z < -1. { FUR } else { TRIM };
    }
    if !chest {
        return 0;
    }
    let front = p.z < -1.2;
    match p.y {
        y if (-12.6..-11.6).contains(&y) => match front && a.x < 0.6 {
            true => METAL,
            false => TRIM,
        },
        // Down the front to the belt.
        y if front && a.x < 0.3 && y > -11.6 => TRIM,
        _ => CLOTH,
    }
}
fn pack(a: Vec3, p: Vec3) -> u8 {
    let ring = Vec3::new(p.x, 0., p.z - 0.4).length();
    match p.y {
        // Rings at the neck.
        y if (-6.3..-5.4).contains(&y) && ring < 4.1 => return METAL,
        y if y >= -5.4 => return 0,
        _ => {}
    }
    // Life support on the back.
    if blob(p, [0., -9.2, 4.3], [3.4, 3.9, 1.9], 0.5) {
        return match a.x > 2.4 || p.y < -12. {
            true => METAL,
            false => SHELL,
        };
    }
    // Controls on the chest.
    if blob(p, [0., -8.9, -2.7], [1.9, 1.1, 0.8], 0.2) {
        let lamp = p.z < -3. && (-8.9..-8.2).contains(&p.y);
        return match (lamp, p.x) {
            (true, x) if (-1.5..-0.9).contains(&x) => LAMP,
            (true, x) if (0.4..1.5).contains(&x) => BAND,
            _ => SHELL,
        };
    }
    if !blob(p, [0., -9.8, 0.3], [3.8, 4.4, 2.4], 0.8) {
        return 0;
    }
    match p.y {
        y if (-12.9..-12.).contains(&y) => BAND,
        _ => SUIT,
    }
}
/// The shell of the helmet, open in front.
fn helmet(p: Vec3) -> Option<u8> {
    let q = p - BALL.0;
    let r = q.length();
    // Thicker at the sides, where whole cells would leave a hole.
    let thick = if q.x.abs() > 5.2 { 1.25 } else { 0.75 };
    if !(BALL.1 - thick..=BALL.1).contains(&r) || p.y < -6. {
        return None;
    }
    let ahead = Vec3::new(0., -TIP, -1.).normalize().dot(q / r);
    match ahead {
        a if a > OPEN => None,
        a if a > OPEN - 0.13 => Some(METAL),
        // A stripe over the top.
        _ if q.x.abs() < 0.8 && q.y > 0. => Some(BAND),
        _ => Some(SHELL),
    }
}
/// A pointed bit of fur, from its root to its tip.
fn tuft(p: Vec3, root: [f32; 3], tip: [f32; 3], wide: f32) -> bool {
    let (root, tip) = (Vec3::from(root), Vec3::from(tip));
    let way = tip - root;
    let s = (p - root).dot(way) / way.length_squared();
    (-0.3..=1.).contains(&s) && (p - root - way * s).length() <= wide * (1. - s.max(0.)).powf(0.8)
}
/// Between a ball and a box.
pub(crate) fn round(p: Vec3, middle: [f32; 3], half: [f32; 3], n: f32) -> bool {
    let q = ((p - Vec3::from(middle)) / Vec3::from(half)).abs();
    q.x.powf(n) + q.y.powf(n) + q.z.powf(n) <= 1.
}
/// Somewhere from 0 to 1, the same for every voxel each time.
fn speck(p: Vec3) -> f32 {
    let v = (p * 2.).floor().as_ivec3();
    let mut h = (v.x.wrapping_mul(374761393) ^ v.y.wrapping_mul(668265263) ^ v.z.wrapping_mul(1274126177)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1103515245);
    ((h ^ (h >> 16)) & 1023) as f32 / 1023.
}
/// Hairstyles, in the order that wardrobe.rs names them.
pub const HAIRS: u32 = 8;
const MOHAWK: u8 = 1;
const PONYTAIL: u8 = 3;
const MANE: u8 = 5;
/// The hair on top of a head, and what is tied around it.
fn hair(style: u8, a: Vec3, p: Vec3) -> Option<u8> {
    let any = |all: &[([f32; 3], [f32; 3], f32)]| all.iter().any(|t| tuft(p, t.0, t.1, t.2));
    let ball = |x: f32, y: f32, z: f32, r: f32| p.distance(Vec3::new(x, y, z)) <= r;
    // A lock from one place to another, as thick everywhere.
    let lock = |from: Vec3, to: Vec3, r: f32| {
        let way = to - from;
        let s = ((p - from).dot(way) / way.length_squared()).clamp(0., 1.);
        p.distance(from + way * s) <= r
    };
    // A bit of a fringe, for those with the rest of it tied up.
    let fringe = any(&[([0.8, 3.4, -1.2], [2.1, 2.8, -3.4], 1.), ([-0.6, 3.4, -1.4], [-1.6, 2.7, -3.5], 1.)]);
    let there = match style {
        // A crest that falls over the forehead.
        0 => any(&[
            ([0.1, 3.4, -0.6], [0.9, 6.7, -1.5], 1.3),
            ([-0.9, 3.5, 0.2], [-1.9, 6., 0.1], 1.2),
            ([0.9, 3.4, 1.2], [1.9, 5.6, 2.1], 1.2),
            ([0.2, 3.3, -1.6], [0.5, 2., -3.9], 1.1),
            ([-1., 3.3, -1.5], [-1.5, 2.6, -3.5], 1.),
            ([1.2, 3.3, -1.4], [2.1, 2.7, -3.3], 0.9),
        ]),
        // A mohawk, highest at the front and lower toward the neck.
        MOHAWK => {
            let (y, z) = (p.y - 0.3, p.z - 0.9);
            let around = z.atan2(y);
            let tall = 7.6 - 0.9 * around.max(0.) + 0.8 * (around * 7.).cos();
            a.x <= 1. && (-0.8..2.3).contains(&around) && y.hypot(z) <= tall
        }
        // Swept over to one side, with a fringe over the brow there.
        2 => any(&[
            ([2.4, 3.8, -1.9], [-5.6, 2.4, -3.4], 1.9),
            ([2.4, 4.6, -0.8], [-5.4, 5.6, -3.], 2.3),
            ([2., 4.6, 1.2], [-4.4, 7.2, -0.4], 2.1),
            ([1.2, 4., 2.8], [-3.6, 5.8, 3.4], 1.8),
        ]),
        PONYTAIL => {
            let (tie, bow, end) = (Vec3::new(0., 3.4, 4.6), Vec3::new(0., 4., 7.4), Vec3::new(0., -2.6, 8.8));
            if (4.9..5.9).contains(&p.z) && lock(tie, bow, 1.5) {
                return Some(TRIM);
            }
            lock(tie, bow, 1.2) || lock(bow, end, 1.7) || tuft(p, end.into(), [0., -5.4, 8.2], 1.7) || fringe
        }
        // A knot on top.
        4 => {
            if (4.2..5.).contains(&p.y) && p.with_y(0.).distance(Vec3::new(0., 0., 1.4)) <= 1.5 {
                return Some(TRIM);
            }
            ball(0., 5.9, 1.4, 1.95) || fringe
        }
        // Plenty of it, all around the face.
        MANE => {
            let ragged = 0.9 * (p.x * 1.7).sin() * (p.y * 1.9 + p.z).cos();
            let half = [5.7 + ragged, 5.2 + ragged, 3.9 + ragged];
            p.z > -0.4 && round(p, [0., -0.4, 2.6], half, 2.2) || fringe
        }
        // Curls.
        6 => [
            (0., 4.5, -1.7, 1.5), (2., 4., -1.9, 1.3), (-2., 4., -1.9, 1.3), (1.1, 5.3, 0.1, 1.6),
            (-1.2, 5.2, 0.3, 1.6), (0.2, 5.2, 2.2, 1.7), (2.2, 4.3, 3., 1.4), (-2.2, 4.3, 3., 1.4),
            (0.8, 3.6, 4.3, 1.5), (-1.2, 2.8, 4.6, 1.5),
        ]
        .iter()
        .any(|b| ball(b.0, b.1, b.2, b.3)),
        // Kept short.
        _ => false,
    };
    there.then_some(FUR)
}
/// The long tail of a cat, which hangs and then curls up at the end, with rings.
fn cat_tail(p: Vec3, suited: bool) -> u8 {
    const WAY: [Vec2; 6] = [
        Vec2::new(0., 0.),
        Vec2::new(3., -1.5),
        Vec2::new(6.5, -2.),
        Vec2::new(9.5, -0.5),
        Vec2::new(10.8, 2.5),
        Vec2::new(10., 5.4),
    ];
    let q = Vec2::new(p.z, p.y);
    let mut best = (f32::MAX, 0.);
    for (k, w) in WAY.windows(2).enumerate() {
        let way = w[1] - w[0];
        let s = ((q - w[0]).dot(way) / way.length_squared()).clamp(0., 1.);
        let off = q.distance(w[0] + way * s);
        if off < best.0 {
            best = (off, k as f32 + s);
        }
    }
    let (off, along) = best;
    if off.hypot(p.x) > 1.12 {
        return 0;
    }
    let ring = along > 4.4 || (3.2..3.75).contains(&along) || (2.1..2.45).contains(&along);
    match (suited, ring) {
        (true, true) => BAND,
        (true, false) => SUIT,
        (_, true) => MARK,
        _ => FUR,
    }
}
/// The head of a cat, with the same eyes and hair.
fn cat(a: Vec3, p: Vec3, suited: bool, grain: i32, style: u8) -> Option<u8> {
    if suited && p.distance(BALL.0) > BALL.1 - 1.2 {
        return None;
    }
    // Two round pads side by side below the nose, and a small chin.
    if round(a, [0.95, -1.95, -3.1], [1.15, 0.98, 1.05], 2.8) || round(p, [0., -2.7, -2.9], [1.15, 0.8, 0.85], 2.8) {
        return Some(PALE);
    }
    // The bridge of the nose.
    if boxed(a, [0., -1.1, -2.6], [1., 0.6, -2.]) {
        return Some(FUR);
    }
    let fur = if grain != SMOOTH && speck(p) > 0.82 { HAIR } else { FUR };
    if !suited {
        // Ears that stand up in line with the sides of the head, and slope inward.
        let (inner, outer) = (1. + 0.8 * (p.y - 4.), 5.2 - 0.15 * (p.y - 3.));
        if (3. ..8.).contains(&p.y) && (inner..=outer).contains(&a.x) && (0. ..=2.).contains(&p.z) {
            let open = p.z < 1. && a.x > inner + 0.7 && a.x < 4.1 && (4. ..6.4).contains(&p.y);
            return Some(if open { PAD } else { fur });
        }
    }
    let q = (a - EYE.0) / EYE.1;
    let room = if q.y > 0. { 1.09 } else { 0.98 };
    if q.length() < room && p.z < EYE.0.z + 0.6 {
        return None;
    }
    if round(a, [2., 1.95, -1.5], [2., 0.75, 1.5], 2.3) {
        return Some(fur);
    }
    if let Some(ink) = hair(style, a, p) {
        return Some(if ink == FUR { fur } else { ink });
    }
    // Full cheeks that end in a short ruff.
    let ruff = [([3.4, -1.3, 0.2], [5.8, -2.3, 0.8], 1.6), ([2.6, -2.2, 0.4], [4.2, -4., 0.8], 1.3)];
    if ruff.iter().any(|t| tuft(a, t.0, t.1, t.2)) {
        return Some(PALE);
    }
    if !round(p, [0., 0.2, 0.9], [4.7, 3.9, 3.95], 2.7) {
        return None;
    }
    // Stripes over the brow and back over the top, and on the cheeks.
    let top = p.y > 2.4 && (a.x < 1. && p.z < 3. || (2. ..3.).contains(&a.x) && p.z < 2.);
    let side = a.x > 3.6 && p.z > 0. && ((0. ..1.).contains(&p.y) && p.z < 4. || (2. ..3.).contains(&p.y));
    Some(match () {
        _ if top || side => MARK,
        _ if p.y < -1.7 && p.z < 1. => PALE,
        _ => fur,
    })
}
/// Hoses and the spine of a synth: rings of metal with something darker in between.
fn ribbed(y: f32) -> u8 {
    if (y.floor() as i32) % 2 == 0 { METAL } else { DARK }
}
/// How far the nose of a synth points down. All of the head is built at that angle, so
/// that its long sides are smooth and not in steps.
const SLANT: f32 = 0.36;
/// The head of a synth: that of a lizard with a square muzzle. All of the skull is a
/// machine, with a screen around it, and only the lower jaw and the neck are alive.
fn synth_head(a: Vec3, p: Vec3, grain: i32, style: u8) -> Option<u8> {
    // Two short horns that go on along the line of the head.
    if bar(a, [2.1, 1.1, 3.6], [2.4, 1.9, 6.6], 0.95) || bar(a, [2.4, 1.9, 6.6], [2.4, 2.9, 8.6], 0.65) {
        return Some(if p.z > 7. { DARK } else { PALE });
    }
    let there = match style {
        // Fins that lie back, a ridge of spines, or an antenna.
        0 => {
            let root = boxed(a, [3., -1., 2.], [4., 1., 5.]);
            (root || boxed(a, [3., 0., 5.], [4., 1., 7.]) || boxed(a, [4., 0., 4.], [5., 1., 8.])).then_some(MARK)
        }
        1 => {
            let tall = if (p.z.floor() as i32) % 2 == 0 { 4. } else { 3. };
            (a.x < 1. && (3. ..7.).contains(&p.z) && (0. ..tall).contains(&p.y)).then_some(MARK)
        }
        2 => boxed(p, [3., 0., 2.], [4., 1., 9.]).then_some(if p.z > 8. { GLOW } else { DARK }),
        _ => None,
    };
    if there.is_some() {
        return there;
    }
    // Hoses from the jaw to the neck, which is upright.
    let up = Quat::from_rotation_x(-SLANT) * a;
    if bar(up, [2.2, -2.4, 1.6], [1.4, -6.2, 3.], 0.7) {
        return Some(ribbed(p.y));
    }
    // Room for the screen of trace.wgsl, which leans back at 45 degrees from the muzzle. Its
    // glass hides the ends of what is left behind it.
    if p.y > 0. && p.z - p.y < -0.42 {
        return None;
    }
    // The muzzle gets narrower toward the nose by less than a voxel, so trace.wgsl draws it.
    // This is what is inside, for its shadow.
    if p.z < -3. {
        return boxed(a, [0., -2., -5.], [1., -1., -3.]).then_some(STEEL);
    }
    // A block that is only narrower to the back.
    let behind = ((p.z - 2.) / 4.).clamp(0., 1.);
    let (wide, low) = (3.2 - 1.2 * behind, -3. + 2.4 * behind);
    if p.z > 6. || a.x > wide || p.y > 2. || p.y < low {
        return None;
    }
    let scale = if grain != SMOOTH && speck(p) > 0.75 { HAIR } else { FUR };
    Some(match () {
        // The hinge of the jaw, and a socket at the back.
        _ if p.y > -2. && p.y < 0. && a.x > 2. && (0. ..1.).contains(&p.z) => DARK,
        _ if p.z > 5. && a.x < 1. && p.y < 1. => DARK,
        _ if p.y > -2. => STEEL,
        _ => scale,
    })
}
/// Thick at the root and heavy, down to the ground and out along it.
fn synth_tail(p: Vec3, suited: bool) -> u8 {
    const WAY: [Vec2; 5] =
        [Vec2::new(-1., 0.), Vec2::new(4., -2.2), Vec2::new(8.5, -5.4), Vec2::new(13., -7.6), Vec2::new(16.6, -7.4)];
    let q = Vec2::new(p.z, p.y);
    let mut best = (f32::MAX, 0., 0.);
    for (k, w) in WAY.windows(2).enumerate() {
        let way = w[1] - w[0];
        let s = ((q - w[0]).dot(way) / way.length_squared()).clamp(0., 1.);
        let near = w[0] + way * s;
        if q.distance(near) < best.0 {
            best = (q.distance(near), k as f32 + s, q.y - near.y);
        }
    }
    let (off, along, over) = best;
    let thick = 2.75 - 0.45 * along;
    // Nothing of it may show between the legs.
    if off.hypot(p.x) > thick || p.z < 1. && p.y < 0. {
        return 0;
    }
    // Rings of metal around it, with a lamp on top of each.
    let ring = [0.9, 1.9, 2.8].iter().any(|r| (r - 0.13..r + 0.13).contains(&along));
    match (suited, ring) {
        (true, true) => BAND,
        (true, false) => SUIT,
        (_, true) if p.x.abs() < 1. && over > thick - 1.2 => GLOW,
        (_, true) => METAL,
        _ if p.x.abs() < 1. && over > thick - 1.2 => MARK,
        _ if over < -0.35 * thick => PALE,
        _ => FUR,
    }
}
/// A vest with a core of light in it, and the spine on the outside. In a suit there is a
/// collar, but no helmet goes on it, and a flat battery on the back.
fn synth_torso(a: Vec3, p: Vec3, suited: bool) -> u8 {
    let front = p.z < -1.;
    // The light is level with the plate around it.
    if (-2. ..-1.).contains(&p.z) && a.x < 1. && (-10. ..if suited { -8. } else { -9. }).contains(&p.y) {
        return GLOW;
    }
    // The neck, with hoses down its back.
    if p.y > -5. {
        return match () {
            _ if suited && p.y < -4. && a.x < 3. && (-2. ..3.).contains(&p.z) => METAL,
            _ if a.x < 2. && (-1. ..2.).contains(&p.z) => FUR,
            _ if (1. ..2.).contains(&a.x) && (2. ..4.).contains(&p.z) => ribbed(p.y),
            _ => 0,
        };
    }
    if suited {
        if blob(p, [0., -9., 3.6], [2.8, 3.2, 1.6], 0.5) {
            return match () {
                _ if a.x > 1. && a.x < 2. && p.z > 4. && (-11. ..-7.).contains(&p.y) => GLOW,
                _ if a.x > 2. => METAL,
                _ => DARK,
            };
        }
        return match blob(p, [0., -9.8, 0.3], [3.8, 4.9, 2.4], 0.8) {
            false => 0,
            true if front && a.x < 2. && (-11. ..-7.).contains(&p.y) => SHELL,
            true if (-12.9..-12.).contains(&p.y) => BAND,
            true => SUIT,
        };
    }
    if a.x < 1. && (2. ..3.).contains(&p.z) && p.y > -14. {
        return ribbed(p.y);
    }
    // Broad at the shoulders and slim at the waist.
    let taper = if p.y > -8. { 3.5 } else { 2.9 };
    match blob(p, [0., -9.4, 0.2], [taper, 4.8, 2.], 0.6) {
        false => 0,
        true if front && a.x < 2. && (-11. ..-8.).contains(&p.y) => METAL,
        true if (-12.6..-11.6).contains(&p.y) => TRIM,
        // Hoses into both sides.
        true if a.x > 2. && (-10. ..-9.).contains(&p.y) => DARK,
        true => CLOTH,
    }
}
/// The head of a robot: a box for the screen, which trace.wgsl draws in front of it, the
/// back of the tube behind that, and an aerial.
fn telly_head(a: Vec3, p: Vec3, style: u8) -> u8 {
    let aerial = match style {
        // Two rods in a V, a mast with a lamp, or a dish that looks ahead.
        0 => {
            let rod = bar(a, [0.6, 4., 1.5], [4.6, 9.4, 1.5], 0.62);
            let foot = boxed(a, [0., 4., 0.], [2., 5., 3.]);
            if bar(a, [4.6, 9.4, 1.5], [4.8, 9.6, 1.5], 0.9) { STEEL } else if foot { DARK } else if rod { METAL } else { 0 }
        }
        1 => match () {
            _ if boxed(p, [-4., 4., 1.], [-3., 9., 2.]) => METAL,
            _ if boxed(p, [-4., 9., 1.], [-3., 10., 2.]) => GLOW,
            _ => 0,
        },
        2 => match () {
            _ if boxed(a, [0., 4., 1.], [1., 6., 3.]) => DARK,
            _ if boxed(a, [0., 7., -1.], [1., 8., 0.]) => GLOW,
            _ if a.x < 3. && (5. ..10.).contains(&p.y) && !(a.x > 2. && (p.y < 6. || p.y > 9.)) => match p.z {
                z if (1. ..2.).contains(&z) => METAL,
                z if (0. ..1.).contains(&z) && (a.x > 2. || p.y < 6. || p.y > 9.) => METAL,
                _ => 0,
            },
            _ => 0,
        },
        _ => 0,
    };
    if aerial != 0 {
        return aerial;
    }
    // Knobs on one side.
    if (5. ..6.).contains(&p.x) && (-3. ..-2.).contains(&p.z) && ((-2. ..-1.).contains(&p.y) || (1. ..2.).contains(&p.y)) {
        return METAL;
    }
    let corner = a.x > 4. && p.y.abs() > 3.;
    match p.z {
        // The front edge is rounded, and a chin below the glass has a speaker and a lamp.
        z if (-4. ..1.).contains(&z) => match a.x < 5. && p.y.abs() < 4. && !corner {
            false => 0,
            true if z < -3. && p.y < -2. && p.y > -3. && p.x > 0. && p.x < 4. => DARK,
            true if z < -3. && p.y < -2. && p.y > -3. && (-4. ..-3.).contains(&p.x) => GLOW,
            true => STEEL,
        },
        z if (1. ..3.).contains(&z) && a.x < 4. && p.y.abs() < 3. => if z > 2. && a.x < 3. || p.y > 2. { DARK } else { STEEL },
        z if (3. ..5.).contains(&z) && a.x < 2. && p.y.abs() < 2. => if z < 4. { DARK } else { METAL },
        _ => 0,
    }
}
/// The foot of a large lizard: three long toes with a claw on each, and one more at the heel.
/// Boots leave room for all of them.
fn synth_foot(a: Vec3, p: Vec3, suited: bool, grain: i32) -> u8 {
    let claw = if suited { METAL } else { DARK };
    for (mid, from) in [(0., -4.34), (1.67, -3.67)] {
        let off = (a.x - mid).abs();
        // Claws go down to the ground in two steps.
        let base = off < 0.34 && (from - 0.67..from).contains(&p.z) && (-0.67..0.01).contains(&p.y);
        let point = off < 0.34 && (from - 1.34..from - 0.66).contains(&p.z) && (-1. ..-0.33).contains(&p.y);
        if base || point {
            return claw;
        }
        if !suited && off < 0.67 && (from..-1.66).contains(&p.z) && (-1. ..0.34).contains(&p.y) {
            return if p.y < -0.67 { PALE } else { FUR };
        }
    }
    if a.x < 0.34 && (2. ..2.67).contains(&p.z) && (-1. ..-0.33).contains(&p.y) {
        return claw;
    }
    if suited {
        // The boot is as coarse as the rest of the suit, lower and split where the toes are.
        let g = if grain == SMOOTH { FINE } else { grain } as f32;
        let q = ((p * g).floor() + 0.5) / g;
        let toes = q.z < -2.;
        return match blob(q, [0., 0., -1.], [2.3, 0.98, 3.4], 0.6) && !(toes && q.y > 0.) {
            false => 0,
            true if q.y < -0.6 || toes && (0.67..1.).contains(&a.x) => DARK,
            true => BAND,
        };
    }
    // The instep slopes down to the toes, and a cuff of metal holds the ankle.
    let slope = 1. - 0.67 * ((-p.z) / 2.).clamp(0., 1.);
    match () {
        _ if a.x < 1.67 && (0. ..2.).contains(&p.z) && (-1. ..1.).contains(&p.y) => match p.y < -0.33 {
            true => DARK,
            false => METAL,
        },
        _ if a.x < 2. && (-2. ..0.).contains(&p.z) && (-1. ..slope).contains(&p.y) => FUR,
        _ => 0,
    }
}
/// `a` is the same place with both sides folded onto one.
/// Fur as dark as the mask of a weasel.
fn socks(ink: u8) -> u8 {
    match ink {
        FUR | PALE | HAIR => MARK,
        _ => ink,
    }
}
/// Long and bushy, held low, with a dark end that comes up again.
fn weasel_tail(p: Vec3, suited: bool) -> u8 {
    const WAY: [Vec2; 5] = [
        Vec2::new(0., 0.),
        Vec2::new(4., -1.8),
        Vec2::new(8., -2.9),
        Vec2::new(12., -2.4),
        Vec2::new(15.2, 0.2),
    ];
    let q = Vec2::new(p.z, p.y);
    let mut best = (f32::MAX, 0.);
    for (k, w) in WAY.windows(2).enumerate() {
        let way = w[1] - w[0];
        let s = ((q - w[0]).dot(way) / way.length_squared()).clamp(0., 1.);
        let off = q.distance(w[0] + way * s);
        if off < best.0 {
            best = (off, k as f32 + s);
        }
    }
    let (off, along) = best;
    let thick = 1.1 + 0.85 * (along / 4. * PI * 0.9).sin().max(0.);
    if off.hypot(p.x) > thick {
        return 0;
    }
    match (suited, along > 2.75) {
        (true, true) => BAND,
        (true, false) => SUIT,
        (_, true) => MARK,
        _ => FUR,
    }
}
/// The head of a weasel: long and low, with small round ears and a dark mask.
fn weasel(a: Vec3, p: Vec3, suited: bool, grain: i32, style: u8) -> Option<u8> {
    if suited && p.distance(BALL.0) > BALL.1 - 1.2 {
        return None;
    }
    // A snout like that of a fox, and as pale as the chin.
    let t = ((-2. - p.z) / 2.).clamp(0., 1.);
    let q = Vec3::new(a.x / (2.1 - 0.75 * t), (p.y + 1.85) / (1.25 - 0.3 * t), 0.);
    let snout = p.z > -4.1 && p.z < 0. && q.x.powf(2.6) + q.y.abs().powf(2.6) <= 1.;
    if snout || round(p, [0., -2.35, -3.45], [1.15, 0.68, 0.7], 2.8) {
        return Some(PALE);
    }
    let fur = if grain != SMOOTH && speck(p) > 0.82 { HAIR } else { FUR };
    if !suited {
        // Low on the sides and round at the top, with a pale rim.
        let off = (a - Vec3::new(3.5, 3.5, 0.)).truncate();
        let there = off.length() <= 1.3 || off.abs().max_element() <= 1.3 && off.y < 0.;
        if there && (0. ..=2.).contains(&p.z) {
            return Some(match () {
                _ if p.z < 1. && off.length() < 0.95 => PAD,
                _ if p.z < 1. => PALE,
                _ => fur,
            });
        }
    }
    let q = (a - EYE.0) / EYE.1;
    let room = if q.y > 0. { 1.09 } else { 0.98 };
    if q.length() < room && p.z < EYE.0.z + 0.6 {
        return None;
    }
    // Across the eyes and back along the sides, with a pale spot above each eye.
    let coat = match () {
        _ if (-1. ..2.).contains(&p.y) && p.z < 2.5 - 0.6 * (p.y - 0.5).abs() => MARK,
        _ if (2. ..3.).contains(&p.y) && (1. ..3.).contains(&a.x) && p.z < 0. => PALE,
        _ if p.y < -1. && p.z < 2. => PALE,
        _ => fur,
    };
    // The edge of the sockets, no farther out than the forehead.
    if round(a, [2., 1.6, -1.4], [2., 0.6, 1.4], 2.3) {
        return Some(coat);
    }
    if let Some(ink) = hair(style, a, p) {
        return Some(if ink == FUR { fur } else { ink });
    }
    // Short cheeks.
    if tuft(a, [3., -1.6, 0.2], [4.7, -2.6, 0.8], 1.3) {
        return Some(PALE);
    }
    round(p, [0., 0.2, 1.1], [4., 3.7, 4.4], 2.4).then_some(coat)
}
fn face(a: Vec3, p: Vec3, suited: bool, grain: i32, style: u8) -> Option<u8> {
    if style >= WEASEL {
        return weasel(a, p, suited, grain, style - WEASEL);
    }
    if style >= CAT {
        return cat(a, p, suited, grain, style - CAT);
    }
    // Nothing sticks out through the helmet.
    if suited && p.distance(BALL.0) > BALL.1 - 1.2 {
        return None;
    }
    // The snout is short, and gets narrower toward the nose, which trace.wgsl draws.
    let t = ((-2. - p.z) / 2.).clamp(0., 1.);
    let q = Vec3::new(a.x / (2.1 - 0.75 * t), (p.y + 1.85) / (1.25 - 0.3 * t), 0.);
    if p.z > -4.1 && p.z < 0. && q.x.powf(2.6) + q.y.abs().powf(2.6) <= 1. {
        return Some(if p.y < -1.6 { PALE } else { FUR });
    }
    // A chin with a full lower lip, which the mouth is drawn on.
    if round(p, [0., -2.35, -3.45], [1.15, 0.68, 0.7], 2.8) {
        return Some(PALE);
    }
    // Two shades that are nearly the same, so that it looks soft.
    let fur = if grain != SMOOTH && speck(p) > 0.82 { HAIR } else { FUR };
    if !suited {
        // Large ears that lean out to the sides, open toward the front.
        let (base, tip) = (Vec3::new(2.3, 2., 0.9), Vec3::new(6.9, 7., 1.3));
        let along = (tip - base).truncate();
        let from = (a - base).truncate();
        let s = from.dot(along) / along.length_squared();
        let off = (from - along * s).length();
        let wide = 2.2 * (1. - s) * (0.75 + 1.1 * s) + 0.1;
        // Fluff inside of them.
        if tuft(a, [2.7, 2.4, 0.2], [4.9, 4.4, -0.5], 0.85) {
            return Some(PALE);
        }
        if (0. ..=1.).contains(&s) && off <= wide && (p.z - 1.).abs() < 0.9 - 0.35 * s {
            let inner = p.z < 0.8 && off < wide - 0.6 && s < 0.82;
            return Some(if inner { PAD } else { fur });
        }
    }
    // Room for the eyes, with a brow over them.
    // There is more of it above, for the lid and its lashes.
    let q = (a - EYE.0) / EYE.1;
    let room = if q.y > 0. { 1.09 } else { 0.98 };
    if q.length() < room && p.z < EYE.0.z + 0.6 {
        return None;
    }
    if round(a, [2., 1.95, -1.5], [2., 0.75, 1.5], 2.3) {
        return Some(fur);
    }
    let fuzz = if grain == 2 && p.z > -1. { 0.2 * speck(p) } else { 0. };
    let half = [4.1 + fuzz, 3.9 + fuzz, 3.9 + fuzz];
    let head = round(p, [0., 0.3, 0.9], half, 2.5);
    // Tufts: cheeks, then the sides and the back. What is on top is up to them.
    if tuft(a, [3., -1.2, 0.3], [5.7, -2.7, 0.7], 1.5) {
        return Some(PALE);
    }
    let sides = [
        ([3.2, 0., 1.2], [5.4, -0.9, 2.2], 1.2),
        ([2.4, 2.8, 2.4], [3.9, 3., 4.6], 1.2),
        ([1.8, 0.8, 3.6], [2.5, 0.1, 5.8], 1.4),
        ([1.4, -1.6, 3.2], [1.7, -3.4, 4.8], 1.3),
    ];
    let middle = [
        ([0., 2.4, 3.6], [0.2, 2.5, 6.4], 1.4),
        ([0., -0.8, 3.8], [-0.2, -2.2, 6.2], 1.4),
    ];
    let own = |q: Vec3| move |t: &([f32; 3], [f32; 3], f32)| tuft(q, t.0, t.1, t.2);
    if let Some(ink) = hair(style, a, p) {
        return Some(if ink == FUR { fur } else { ink });
    }
    if sides.iter().any(own(a)) || middle.iter().any(own(p)) {
        return Some(fur);
    }
    head.then_some(match p.y < -1.7 && p.z < 1. {
        true => PALE,
        false => fur,
    })
}
/// Size of a piece in voxels, and where it begins among `models`.
fn place(piece: Piece, suited: bool, grain: i32) -> (IVec3, usize) {
    let mut at = 0;
    for coat in [false, true] {
        for p in PIECES {
            let (lo, hi) = p.bounds(coat);
            let size = (hi - lo) * if grain == SMOOTH { FINE } else { p.grain(grain) };
            if (p, coat) == (piece, suited) {
                return (size, at);
            }
            // Smooth ones have as many bytes again.
            let each = if grain == SMOOTH { 2 } else { 1 };
            at += (size.element_product() as usize).next_multiple_of(4) * each;
        }
    }
    unreachable!()
}
/// Bytes of all models of one kind.
pub fn bytes(grain: i32) -> usize {
    let (size, at) = place(PIECES[PIECES.len() - 1], true, grain);
    let each = if grain == SMOOTH { 2 } else { 1 };
    at + (size.element_product() as usize).next_multiple_of(4) * each
}
/// Where the models of one kind begin among all of them.
pub fn first(grain: i32) -> usize {
    match grain {
        1 => 0,
        SMOOTH => bytes(1) + bytes(2),
        _ => bytes(1),
    }
}
/// All models, with the smooth ones only if they are asked for.
pub fn atlas(smooth: bool) -> Vec<u8> {
    let mut out = [models(1), models(2)].concat();
    if smooth {
        out.extend(models(SMOOTH));
    }
    out
}
pub fn models(grain: i32) -> Vec<u8> {
    let mut out = Vec::new();
    for suited in [false, true] {
        for piece in PIECES {
            let fine = if grain == SMOOTH { FINE } else { piece.grain(grain) };
            let (lo, hi) = piece.bounds(suited);
            let size = (hi - lo) * fine;
            let from = out.len();
            for z in 0..size.z {
                for y in 0..size.y {
                    for x in 0..size.x {
                        let p = (IVec3::new(x, y, z).as_vec3() + 0.5) / fine as f32;
                        out.push(piece.look(lo.as_vec3() + p, suited, grain));
                    }
                }
            }
            out.resize(out.len().next_multiple_of(4), 0);
            if grain == SMOOTH {
                let soft = soften(&out[from..], size);
                out.extend(soft);
                out.resize(out.len().next_multiple_of(4), 0);
            }
        }
    }
    out
}
/// How much there is around every point, from 0 to 255. Halfway is the surface.
fn soften(cells: &[u8], size: IVec3) -> Vec<u8> {
    let n = size.element_product() as usize;
    let mut now: Vec<f32> = cells[..n].iter().map(|c| (*c != 0) as u8 as f32).collect();
    let steps = [(1, size.x), (size.x, size.y), (size.x * size.y, size.z)];
    for (step, long) in steps {
        for _ in 0..2 {
            let was = now.clone();
            for (i, v) in now.iter_mut().enumerate() {
                let at = i as i32 / step % long;
                let near = |k: i32| match (0..long).contains(&(at + k)) {
                    true => was[(i as i32 + k * step) as usize],
                    false => 0.,
                };
                *v = (near(-1) + near(0) + near(1)) / 3.;
            }
        }
    }
    now.into_iter().map(|v| (v * 255.) as u8).collect()
}
/// Where somebody at a desk looks next, right and up in radians, and for how many seconds.
/// Mostly at the large screen, now and then at those beside it, or down at the panel.
pub fn glance(id: u32, count: u32) -> (Vec2, f32) {
    let n = mixed(mixed(id ^ 0x91a2) ^ count.wrapping_mul(7919));
    let part = |shift: u32| (n >> shift & 255) as f32 / 255.;
    let (a, b) = (part(8) * 2. - 1., part(16) * 2. - 1.);
    let time = 0.5 + 1.9 * part(24) * part(24);
    match n % 10 {
        0 | 1 => (Vec2::new(0.8 * a.signum(), 0.3 * b), time * 0.8),
        2 => (Vec2::new(0.3 * a, -0.6), time * 0.8),
        _ => (Vec2::new(0.45 * a, 0.27 * b), time),
    }
}
/// How far eyes are closed at a time: they blink every few seconds.
pub fn blink(time: f32) -> f32 {
    let t = time.rem_euclid(4.3) / 0.1 - 1.;
    (1.3 - t.abs() * 1.3).clamp(0., 1.)
}
/// How far a mouth is open while somebody speaks.
pub fn speak(time: f32) -> f32 {
    let word = 0.55 + 0.45 * (time * 2.3).sin();
    (time * 9.).sin().abs() * word
}
/// Colors of fur: red, orange, brown, grey, black and white. Each comes in three shades.
/// They are in trace.wgsl.
pub const FURS: u32 = 6;
/// Light brown.
pub const TAWNY: u32 = 2 * 3 + 2;
fn mixed(mut x: u32) -> u32 {
    x = (x ^ (x >> 16)).wrapping_mul(0x7fea_b52d);
    x = (x ^ (x >> 15)).wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}
/// The fur of somebody without a name. It is the same on every screen.
pub fn fur(seed: u32, id: u32) -> u32 {
    mixed(mixed(seed) ^ id.wrapping_mul(104_729)) % (3 * FURS)
}
/// The fur of either player. They never have the same color.
pub fn fur_of_player(seed: u32, id: u32) -> u32 {
    let first = fur(seed, 0);
    if id % 2 == 0 {
        return first;
    }
    let other = mixed(seed ^ 0x5eed);
    let color = (first / 3 + 1 + other % (FURS - 1)) % FURS;
    3 * color + (other >> 8) % 3
}
/// Somebody with a name always looks the same.
pub fn fur_of_name(name: &str) -> u32 {
    let sum = name.bytes().fold(7, |k: u32, b| mixed(k ^ b as u32));
    sum % (3 * FURS)
}
/// The hairstyle of somebody without a name.
pub fn hair_of(seed: u32, id: u32) -> u8 {
    (mixed(mixed(seed ^ 0x4a17) ^ id.wrapping_mul(104_729)) % HAIRS) as u8
}
/// And of somebody with one.
pub fn hair_of_name(name: &str) -> u8 {
    (name.bytes().fold(3, |k: u32, b| mixed(k ^ b as u32)) % HAIRS) as u8
}
/// Any number for somebody without a name, and for somebody with one, for the rest of what
/// they look like.
pub fn luck(seed: u32, id: u32) -> u32 {
    mixed(mixed(seed ^ 0x0ddba11) ^ id.wrapping_mul(104_729))
}
/// It begins with a number that gives the people in scenarios/ a good mix of kinds, and the
/// Marlows the same one.
pub fn luck_of_name(name: &str) -> u32 {
    name.bytes().fold(112, |k: u32, b| mixed(k ^ b as u32))
}
/// What is on the tag of somebody called this: the last of their names.
pub fn tag(name: &str) -> &str {
    let last = name.split_whitespace().last().unwrap_or("");
    last.get(..12).unwrap_or(last)
}
/// What station people are called whom no scenario has named.
pub fn stand_in(seed: u32, id: u32) -> &'static str {
    const NAMES: [&str; 16] = [
        "ABARA", "BECK", "CORTEZ", "DUNN", "EKLUND", "FARROW", "GRIGG", "HOLT", "IMAI", "JOSHI",
        "KOVAC", "LINDE", "MORROW", "NKOSI", "ORTIZ", "REYES",
    ];
    NAMES[(mixed(seed ^ 0x7a6) as usize).wrapping_add(id as usize) % NAMES.len()]
}
/// What somebody is doing, as far as it shows.
#[derive(Clone, Copy, Debug)]
pub struct Act {
    /// Seconds, which are different for everybody, and how far along a walk is, in turns.
    pub time: f32,
    pub stride: f32,
    /// Speed over the ship, in its axes and cells per second.
    pub speed: Vec3,
    /// Cells from the eyes to the floor, for somebody with their feet on it.
    pub floor: Option<f32>,
    /// How far they have left that floor: 0 with their weight on it, 1 in the air.
    pub lift: f32,
    /// Speed away from the floor of somebody who jumps or falls. None when afloat.
    pub rise: Option<f32>,
    /// How far along the slow kick of somebody afloat is, in radians.
    pub kick: f32,
    /// At a desk, with what they do there from -1 to 1: push and turn, across and ahead.
    pub sit: Option<[f32; 4]>,
    /// Strapped in with nothing to do.
    pub idle: bool,
    /// How far the eyes are closed, and what the brows say: 1 is anger and -1 is pain.
    pub shut: f32,
    pub mood: f32,
    /// Where the pupils are, right and up from the middle, and how hard they look.
    pub gaze: Vec3,
    /// How far the mouth is open.
    pub open: f32,
    /// What a robot has on its screen.
    pub show: crate::telly::Show,
    /// Where the right hand holds something, and the left one.
    pub hold: [Option<Vec3>; 2],
    /// What the palms are on, and how far they are there already, 0 to 1.
    pub grip: [Option<(Vec3, f32)>; 2],
    /// And how they hold on to that.
    pub clasp: [Clasp; 2],
    /// Turn of the feet from the way the trunk faces, and how much they step in place.
    pub twist: f32,
    pub shuffle: f32,
    /// How badly hurt the right and left arm are, and both legs, 0 to 1.
    pub hurt: [f32; 4],
    /// What is wrong with the head, the trunk, the right and left arm and the legs, 0 to
    /// 1. An arm or a leg with 1 is gone, and a head with more than that.
    pub wounds: [f32; 6],
    pub limp: bool,
    pub suited: bool,
    pub hair: u8,
    /// What they have on. See attire.rs.
    pub dress: crate::attire::Dress,
}
impl Default for Act {
    fn default() -> Self {
        Self {
            time: 0.,
            stride: 0.,
            speed: Vec3::ZERO,
            floor: None,
            lift: 0.,
            rise: None,
            kick: 0.,
            sit: None,
            idle: false,
            shut: 0.,
            mood: 0.,
            gaze: Vec3::ZERO,
            open: 0.,
            show: Default::default(),
            hold: [None; 2],
            grip: [None; 2],
            clasp: [Clasp::Loose; 2],
            twist: 0.,
            shuffle: 0.,
            hurt: [0.; 4],
            limp: false,
            suited: false,
            hair: 0,
            dress: Default::default(),
            wounds: [0.; 6],
        }
    }
}
/// Cells that a foot goes forward and back, at a speed.
pub fn pace(speed: f32) -> f32 {
    (speed * 0.11).min(5.)
}
/// How much somebody afloat streams along behind their head, 0 to 1.
pub fn rush(speed: f32) -> f32 {
    (speed / 70.).min(1.)
}
/// How quickly they kick, in radians per second. This has to be added up over time:
/// multiplied by it, any change of speed would be a burst of kicks.
pub fn kicking(speed: f32) -> f32 {
    1.1 + 1.6 * rush(speed)
}
/// A limb of a trunk turned like `t` that goes along `way`. It turns there the shortest
/// way from hanging down, so it never spins around itself.
fn along(way: Vec3, t: Quat) -> Quat {
    let way = way.normalize_or(t * Vec3::NEG_Y);
    (Quat::from_rotation_arc(t * Vec3::NEG_Y, way) * t).normalize()
}
/// Bend a limb so that its end gets to a place, or as near as it goes. Gives the joint
/// in the middle and the end.
fn reach(from: Vec3, to: Vec3, (upper, lower): (f32, f32), bend: Vec3) -> (Vec3, Vec3) {
    let way = to - from;
    let far = way.length().clamp((upper - lower).abs() + 0.8, upper + lower - 0.02);
    let way = way.normalize_or(Vec3::NEG_Y);
    let along = (upper * upper - lower * lower + far * far) / (2. * far);
    let out = (upper * upper - along * along).max(0.).sqrt();
    let side = bend.reject_from_normalized(way);
    let side = side.normalize_or(way.any_orthonormal_vector());
    (from + way * along + side * out, from + way * far)
}
/// The joint of the right arm, for side 1, or the left one, for -1.
pub fn shoulder(f: &Frame, side: f32) -> Vec3 {
    f.eye + f.trunk * Vec3::new(SHOULDER.x * side, SHOULDER.y, SHOULDER.z)
}
/// From the wrist to the palm, and how far from the shoulder that gets.
const PALM: f32 = 1.9;
pub const SPAN: f32 = ARM.0 + ARM.1 + PALM;
/// Where the left hand holds a line that goes to a place.
pub fn line(f: &Frame, to: Vec3) -> Vec3 {
    let from = shoulder(f, -1.);
    from + (to - from).normalize_or(f.trunk * Vec3::NEG_Z) * (SPAN - 1.6)
}
/// Where somebody carries a thing so large, and where their hands are on it. The one who
/// looks out over it has it lower and farther away.
/// `haul` is 1 for somebody who pushes it ahead and -1 for one who pulls it along.
pub fn cargo(f: &Frame, half: f32, own: bool, haul: f32) -> (Vec3, [(Vec3, Clasp); 2]) {
    let stretch = Vec3::Z * if haul > 0. { 0.9 * haul } else { 1.3 * haul };
    let middle = stretch + match own {
        true => Vec3::new(0., -4. - 0.9 * half, -half - 7.5),
        false => Vec3::new(0., -10.8, -half - 4.4),
    };
    let at = |v: Vec3| f.eye + f.trunk * (middle + v);
    let hand = |side: f32| match half < 5.6 {
        // On both sides of it.
        true => (at(Vec3::new(half * side, 0., 0.25 * half)), Clasp::Flat(f.trunk * Vec3::X * -side)),
        // Or against the front, if that is too wide: palms flat on it to push, and around
        // its edges otherwise.
        false => {
            let push = haul.clamp(0., 1.);
            let wide = (half - 0.4).min(5.4) + (4.2 - (half - 0.4).min(5.4)) * push;
            let clasp = match haul > 0.4 {
                true => Clasp::Flat(f.trunk * Vec3::NEG_Z),
                false => Clasp::Flat(f.trunk * Vec3::new(-0.8 * side, 0., -0.6)),
            };
            (at(Vec3::new(wide * side, half * (0.55 - 0.25 * push), half + 0.2)), clasp)
        }
    };
    (at(Vec3::ZERO), [hand(1.), hand(-1.)])
}
/// A piece in place: the middle of its voxels, its turn, its size in voxels, where its
/// model begins, and its voxels to a cell.
pub type Placed = (Vec3, Quat, IVec3, usize, i32);
/// Whose wounds show on a piece of `pose`, as `Act` has them.
pub fn wounded(k: usize) -> usize {
    match k {
        0 => 0,
        1 | 2 => 1,
        k if k > 10 => 2 + (k - 11) % 2,
        k => 4 + (k - 3) % 2,
    }
}
/// Whether a piece is gone along with an arm or a leg. What is above the elbow or the knee
/// stays.
pub fn missing(k: usize, act: &Act) -> bool {
    k == 0 && act.wounds[0] > 1. || matches!(k, 5..=10 | 13..) && act.wounds[wounded(k)] >= 1.
}
/// The same for a piece with something on it, whose voxels are from attire.rs. Its place
/// there is marked with `WORN`.
#[allow(clippy::too_many_arguments)]
fn worn(piece: Piece, k: usize, kin: u8, d: crate::attire::Dress, suited: bool, grain: i32, joint: Vec3, turn: Quat) -> Option<Placed> {
    if grain == SMOOTH {
        return None;
    }
    let (lo, hi, at) = crate::attire::dressed(piece, k, kin, d, suited, grain)?;
    Some((joint + turn * ((lo + hi).as_vec3() * 0.5), turn, (hi - lo) * FINGERS, at | WORN, FINGERS))
}
/// Added to where the model of a piece begins if that is in attire.rs.
pub const WORN: usize = 1 << 40;
/// Where a model begins among everything that trace.wgsl has: what people have on first,
/// then `atlas`.
pub fn begins(at: usize, grain: i32) -> usize {
    match at & WORN {
        0 => crate::attire::ROOM + first(grain) + at,
        _ => at & !WORN,
    }
}
/// An arm or a leg by itself, with its middle at a place.
pub fn stray(arm: bool, left: bool, at: Vec3, turn: Quat, suited: bool, grain: i32, kin: u8, dress: crate::attire::Dress) -> Vec<Placed> {
    let put = |piece: Piece, y: f32| -> Placed {
        let joint = at + turn * Vec3::Y * y;
        // Its number among the pieces of a whole body.
        let k = match piece {
            Piece::Shin => 5,
            Piece::Hock => 7,
            Piece::Foot => 9,
            _ => 13,
        };
        let piece = piece.of(kin);
        if let Some(p) = worn(piece, k + left as usize, kin, dress, suited, grain, joint, turn) {
            return p;
        }
        let (lo, hi) = piece.bounds(suited);
        let (size, from) = place(piece, suited, grain);
        (joint + turn * ((lo + hi).as_vec3() * 0.5), turn, size, from, piece.grain(grain))
    };
    match (arm, left) {
        (true, true) => vec![put(Piece::ForeLeft(Fist::Loose), 3.)],
        (true, false) => vec![put(Piece::Fore(Fist::Loose), 3.)],
        _ => {
            let ((_, shin), hock, _) = legs(kin);
            vec![put(Piece::Shin, 4.5), put(Piece::Hock, 4.5 - shin), put(Piece::Foot, 4.5 - shin - hock)]
        }
    }
}
/// Every piece of somebody, the head first.
pub fn pose(f: &Frame, head: Quat, act: &Act, grain: i32) -> [Placed; COUNT] {
    let kin = act.hair / CAT;
    let (leg_, hock_, lean) = legs(kin);
    let put = |piece: Piece, k: usize, joint: Vec3, turn: Quat| -> Placed {
        let piece = piece.of(kin);
        if let Some(p) = worn(piece, k, kin, act.dress, act.suited, grain, joint, turn) {
            return p;
        }
        let (lo, hi) = piece.bounds(act.suited);
        let (size, at) = place(piece, act.suited, grain);
        (joint + turn * ((lo + hi).as_vec3() * 0.5), turn, size, at, piece.grain(grain))
    };
    let t = f.trunk;
    let world = |p: Vec3| f.eye + t * p;
    let sway = |rate: f32, shift: f32| match act.limp {
        true => 0.,
        false => (act.time * rate + shift).sin(),
    };
    let mut out = [put(Piece::Head(act.hair), 0, f.eye, head); COUNT];
    if kin == SYNTH / CAT {
        out[0] = put(Piece::Head(act.hair), 0, f.eye, head * Quat::from_rotation_x(-SLANT));
    }
    out[1] = put(Piece::Torso, 1, f.eye, t);
    // Share of the weight that is on the feet.
    let weight = act.floor.map_or(0., |_| 1. - act.lift.clamp(0., 1.));
    let weight = weight * weight * (3. - 2. * weight);
    let wag = 0.3 * sway(1.7, 0.) + 0.25 * (act.stride * TAU).sin() * weight;
    let lift = if act.sit.is_some() { -0.9 } else { -0.45 + 0.1 * sway(0.8, 1.) };
    // A long one stays below what a suit has on its back, and beside a chair.
    let (aside, lift) = match (kin, act.sit.is_some()) {
        (0, _) => (0., lift),
        (_, true) => (1.1, 0.35),
        // A heavy one hangs, and only gives a little.
        (2, _) => (0., if act.floor.is_some() { 0.04 } else { -0.2 + 0.1 * sway(0.8, 1.) }),
        _ => (0., lift + if act.suited { 0.75 } else { 0.3 }),
    };
    let tail = t * Quat::from_rotation_y(wag + aside) * Quat::from_rotation_x(lift);
    out[2] = put(Piece::Tail(kin), 2, world(RUMP), tail);
    let speed = t.inverse() * act.speed;
    let rush = rush(speed.length());
    // In a jump, 1 on the way up and 0 on the way down.
    let up = act.rise.map(|r| (0.5 + r / 40.).clamp(0., 1.));
    for (k, side) in [(0, 1.), (1, -1.)] {
        let own = |v: Vec3| Vec3::new(v.x * side, v.y, v.z);
        // Legs first.
        let hip = world(own(HIP));
        let half = 0.5 * k as f32;
        // Which way the knee goes, the ankle, the way from there to the toes, and the
        // turn of the foot. First off the floor:
        let mut leg = {
            let (hips, knees, ankles, apart) = if act.sit.is_some() {
                (1.42, 1.75, lean + 0.33, 0.06)
            } else if let Some(up) = up {
                // One knee goes up in a jump. Both legs reach for the floor after that.
                let (hips, knees) = if k == 0 { (1.05, 1.45) } else { (0.05, 0.6) };
                let hips = 0.5 + 0.1 * side + (hips - 0.5 - 0.1 * side) * up;
                let knees = 0.85 + (knees - 0.85) * up;
                (hips, knees, knees - hips + lean + 0.25, 0.08)
            } else {
                // The way a body rests with nothing pulling on it, with a slow kick, and
                // straighter at speed.
                let kick = if act.limp { 0. } else { (act.kick + half * TAU).sin() };
                let bent = 1. - 0.75 * rush;
                (0.72 * bent + 0.16 * kick, 1.35 * bent + 0.2 - 0.14 * kick, 0.95 * bent + 0.1, 0.1)
            };
            // Feet that stand flat hang down a little.
            let ankles = if kin == TELLY / CAT && act.sit.is_none() { 0.25 * ankles } else { ankles };
            let base = match act.sit {
                Some(_) => t,
                None => f.legs,
            };
            let thigh = base * Quat::from_rotation_z(side * apart) * Quat::from_rotation_x(hips);
            let knee = thigh * Vec3::NEG_Y * leg_.0;
            let shin = thigh * Quat::from_rotation_x(-knees);
            let hock = shin * Quat::from_rotation_x(ankles);
            let sole = match act.sit {
                Some(_) => t,
                None => hock * Quat::from_rotation_x(-lean - 0.35),
            };
            (knee.normalize(), hip + knee + shin * Vec3::NEG_Y * leg_.1, hock * Vec3::NEG_Y, sole)
        };
        // Then on it, and anywhere in between.
        if let Some(floor) = act.floor.filter(|_| act.sit.is_none()) {
            let turn = (act.stride + half) * TAU;
            // A hurt leg takes short steps, and only its toes are put down.
            let hurt = act.hurt[2 + k];
            let step = pace(speed.with_y(0.).length()) * (1. - 0.55 * hurt);
            let way = speed.with_y(0.).normalize_or_zero();
            let rise = turn.sin().max(0.) * (step * 0.45 + act.shuffle * 1.3);
            let round = Quat::from_rotation_y(act.twist);
            let toes = round * own(Vec3::new(if kin == 2 { 2.9 } else { 1.9 }, SOLE - floor + rise, -0.7)) - way * turn.cos() * step;
            // On the way forward the heel comes up and the toes hang.
            let lift = turn.sin().max(0.) * (step / 5. + act.shuffle * 0.5) + 0.7 * hurt;
            let hock = round * Quat::from_rotation_x(lean + 0.55 * lift);
            let ankle = world(toes + hock * Vec3::Y * hock_);
            let sole = t * round * Quat::from_rotation_x(-0.6 * lift);
            leg.0 = leg.0.lerp(t * Quat::from_rotation_y(act.twist * 0.7) * own(Vec3::new(0.12, 0., -1.)), weight);
            leg.1 = leg.1.lerp(ankle, weight);
            // The ankle may not get all the way there.
            let (_, end) = reach(hip, leg.1, leg_, leg.0);
            leg.2 = leg.2.lerp((world(toes) - end).normalize_or(t * Vec3::NEG_Y), weight);
            leg.3 = leg.3.slerp(sole, weight);
        }
        let (bend, ankle, down, sole) = leg;
        let (knee, ankle) = reach(hip, ankle, leg_, bend);
        let toes = ankle + down.normalize_or(t * Vec3::NEG_Y) * hock_;
        out[3 + k] = put(Piece::Thigh, 3 + k, hip, along(knee - hip, t));
        out[5 + k] = put(Piece::Shin, 5 + k, knee, along(ankle - knee, t));
        out[7 + k] = put(Piece::Hock, 7 + k, ankle, along(toes - ankle, t));
        out[9 + k] = put(Piece::Foot, 9 + k, toes, sole);
        // Then arms.
        let shoulder = world(own(SHOULDER));
        // Elbows go down, back and out.
        let bend = t * own(Vec3::new(0.7, -1., 0.8));
        let (mut elbow, mut wrist) = if let Some(at) = act.hold[k] {
            reach(shoulder, at, ARM, bend)
        } else if let Some(way) = act.sit {
            // On the ends of the armrests, moving with the controllers.
            let [x, y] = if k == 0 { [way[2], way[3]] } else { [way[0], way[1]] };
            let rest = match act.idle {
                true => Vec3::new(3.2, -11.6, -4.6),
                false => Vec3::new(5.6, -9., -5.6),
            };
            reach(shoulder, world(own(rest) + Vec3::new(x * 0.7, 0., -y * 0.9)), ARM, bend)
        } else {
            let turn = (act.stride + half) * TAU;
            let step = pace(speed.with_y(0.).length()) / 5.;
            // Against the leg on the same side.
            let walk = Vec3::new(0.05 + 0.55 * step * turn.cos(), 0.3 + 0.55 * step, 0.12);
            let loose = if let Some(up) = up {
                // They swing up along with a jump, and go out to the sides after it.
                let swing = if k == 0 { -0.35 } else { 1.1 };
                Vec3::new(0.35, 0.75, 0.75).lerp(Vec3::new(swing, 0.9, 0.3), up)
            } else {
                let drift = sway(0.7, half * 5.);
                Vec3::new(0.8 - 1.1 * rush + 0.12 * drift, 1.05 - 0.6 * rush + 0.1 * drift, 0.4 - 0.1 * rush)
            };
            let [raise, elbow, spread] = loose.lerp(walk, weight).to_array();
            let upper = t * Quat::from_rotation_z(side * spread) * Quat::from_rotation_x(raise);
            let elbow_at = shoulder + upper * Vec3::NEG_Y * ARM.0;
            let fore = upper * Quat::from_rotation_x(elbow);
            (elbow_at, elbow_at + fore * Vec3::NEG_Y * ARM.1)
        };
        // Hands on something, or an arm that hurts and is kept close.
        let hurt = if act.hold[k].is_some() { 0. } else { act.hurt[k] };
        let close = (hurt > 0.).then(|| (world(own(Vec3::new(-0.6, -10.2, -4.4))), hurt));
        let palm = act.grip[k].map(|(at, share)| (at - (at - shoulder).normalize_or_zero() * PALM, share));
        if let Some((to, share)) = palm.or(close) {
            let share = share * share * (3. - 2. * share);
            let side = (elbow - shoulder).normalize_or_zero().lerp(bend.normalize(), share);
            (elbow, wrist) = reach(shoulder, wrist.lerp(to, share), ARM, side);
        }
        // A hand that holds something turns to it, and is put around it exactly.
        let clasp = act.clasp[k];
        let held = act.grip[k].filter(|g| g.1 > 0.99 && clasp != Clasp::Loose);
        let mut turned = None;
        if let Some((at, _)) = held {
            for _ in 0..3 {
                let way = (wrist - elbow).normalize_or(t * Vec3::NEG_Y);
                let Some(turn) = clasp.turn(way, side) else { break };
                turned = Some(turn);
                (elbow, wrist) = reach(shoulder, at - turn * clasp.at(), ARM, bend);
            }
            // The rest of the way comes out of the sleeve.
            if let Some(turn) = turned {
                let rest = at - turn * (clasp.at() + Vec3::NEG_Y * ARM.1) - elbow;
                elbow += rest.clamp_length_max(1.8);
            }
        }
        out[11 + k] = put(Piece::Upper, 11 + k, shoulder, along(elbow - shoulder, t));
        let fist = if turned.is_some() { clasp.fist() } else { Fist::Loose };
        let fore = if k == 0 { Piece::Fore(fist) } else { Piece::ForeLeft(fist) };
        out[13 + k] = put(fore, 13 + k, elbow, turned.unwrap_or_else(|| along(wrist - elbow, t)));
    }
    out
}
