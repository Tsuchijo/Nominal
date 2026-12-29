//! People's bodies. The eyes are what moves, and a body hangs from them: it
//! swings and tucks to fit where the person is. Whatever flies through the ship
//! is tested against all of it. Each part keeps its own damage. Lengths are in
//! 5 cm cells.
use crate::{
    encounter::Link,
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Mat3, Quat, Vec3};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Head,
    Torso,
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
}
pub const PARTS: [Part; 6] = [
    Part::Head,
    Part::Torso,
    Part::LeftArm,
    Part::RightArm,
    Part::LeftLeg,
    Part::RightLeg,
];
impl Part {
    pub fn name(self) -> &'static str {
        match self {
            Part::Head => "HEAD",
            Part::Torso => "TORSO",
            Part::LeftArm => "LEFT ARM",
            Part::RightArm => "RIGHT ARM",
            Part::LeftLeg => "LEFT LEG",
            Part::RightLeg => "RIGHT LEG",
        }
    }
    /// How much worse a hit is here than on the torso.
    fn frail(self) -> f32 {
        match self {
            Part::Head => 2.5,
            _ => 1.,
        }
    }
}
// Everything to adjust for gameplay balance.
/// A limb with less than this left is of no use.
pub const CRIPPLED: f32 = 0.35;
/// Blood lost for each unit of damage, and how quickly wounds close, per second.
const BLEED: f32 = 0.03;
const CLOT: f32 = 0.0006;
/// Below this, in atmospheres, bare skin is in open space. It then takes this
/// much from every part each second.
pub const BARE: f32 = 0.04;
const EXPOSURE: f32 = 0.05;
/// Air this hot burns, in Celsius, and how much each degree more does.
const SCALD: f32 = 60.;
const WARMTH: f32 = 0.6;
const SEAR: f32 = 0.0006;
/// Standing in a fire, and the share of heat and of blasts that a suit lets by.
const FLAME: f32 = 0.16;
const INSULATED: f32 = 0.3;
/// Share of a bullet or a pellet that gets through a suit, and through its helmet.
/// Heavier things go through as if it were not there.
const ARMOR: f32 = 0.5;
const HELMET: f32 = 0.3;
/// Pull that a person can take for as long as they like, in g, and how quickly
/// any more than that wears them down. At 1 they are out, and past the last
/// number their heart gives up.
pub const STAND: f32 = 4.;
const STRAIN: f32 = 0.09;
const REVIVE: f32 = 0.22;
const FAILING: f32 = 1.6;
const FAILURE: f32 = 0.12;
/// Share of a blast that reaches the other side of a wall.
const MUFFLED: f32 = 0.35;
/// Share of a stun that wears off each second.
const CLEAR: f32 = 0.3;
/// They come to once it has worn off this far.
const WAKE: f32 = 0.55;
/// Seconds that a fresh wound shows on the visor.
const ACHE: f32 = 0.7;
/// What surrounds a person.
#[derive(Clone, Copy, Debug)]
pub struct Around {
    /// Atmospheres, and Celsius.
    pub pressure: f32,
    pub heat: f32,
    /// Fire on their skin, 0 to 1 or so.
    pub flames: f32,
    /// Push of the ship on them, in g.
    pub load: f32,
}
#[derive(Clone, Debug)]
pub struct Health {
    /// What is left of each part, 0 to 1.
    pub parts: [f32; 6],
    /// Share of the torso lost each second.
    pub bleed: f32,
    /// Stunned by a blast. At 1 they are out.
    pub daze: f32,
    /// Blood kept from the head by a hard turn.
    pub strain: f32,
    /// Out cold, until they have mostly recovered.
    pub dark: bool,
    pub pain: f32,
    /// What hurts now, for the visor.
    pub bare: bool,
    pub burning: bool,
    /// What did it, in the end.
    pub cause: &'static str,
}
impl Default for Health {
    fn default() -> Self {
        Self {
            parts: [1.; 6],
            bleed: 0.,
            daze: 0.,
            strain: 0.,
            dark: false,
            pain: 0.,
            bare: false,
            burning: false,
            cause: "",
        }
    }
}
impl Health {
    pub fn part(&self, p: Part) -> f32 {
        self.parts[p as usize]
    }
    pub fn works(&self, p: Part) -> bool {
        self.part(p) >= CRIPPLED
    }
    pub fn dead(&self) -> bool {
        self.part(Part::Head) <= 0. || self.part(Part::Torso) <= 0.
    }
    /// Out cold, for now.
    pub fn out(&self) -> bool {
        self.dark
    }
    pub fn whole(&self) -> bool {
        self.parts.iter().all(|p| *p >= 1.) && self.bleed <= 0.
    }
    pub fn hands(&self) -> usize {
        [Part::LeftArm, Part::RightArm]
            .into_iter()
            .filter(|p| self.works(*p))
            .count()
    }
    pub fn feet(&self) -> usize {
        [Part::LeftLeg, Part::RightLeg]
            .into_iter()
            .filter(|p| self.works(*p))
            .count()
    }
    /// Share of the usual speed. Legs matter most with a floor under them, and
    /// arms when there is none.
    pub fn pace(&self, walking: bool) -> f32 {
        let n = if walking { self.feet() } else { self.hands() };
        let least = if walking { 0.25 } else { 0.6 };
        let limbs = least + (1. - least) * n as f32 * 0.5;
        limbs * (1. - 0.5 * self.daze.min(1.))
    }
    /// How far a weapon wanders in these hands, in radians.
    pub fn tremor(&self) -> f32 {
        0.03 * (2 - self.hands()) as f32 + 0.05 * self.daze.min(1.) + 0.01 * self.pain
    }
    /// A wound. Those that cut also bleed.
    pub fn hit(&mut self, p: Part, amount: f32, cuts: bool, cause: &'static str) {
        if amount <= 0. {
            return;
        }
        let was = self.dead();
        let old = self.parts[p as usize];
        self.parts[p as usize] = (old - amount * p.frail()).max(0.);
        // What a limb cannot take goes on into the body.
        let rest = amount - old / p.frail();
        if rest > 0. && !matches!(p, Part::Head | Part::Torso) {
            let t = &mut self.parts[Part::Torso as usize];
            *t = (*t - rest * 0.4).max(0.);
        }
        if cuts {
            self.bleed += amount * BLEED;
        }
        self.pain = (self.pain + 0.3 + amount).min(1.5);
        if self.dead() && !was {
            self.cause = cause;
        }
    }
    /// Close every wound and get the limbs to work again, more or less.
    pub fn treat(&mut self) {
        self.bleed = 0.;
        self.daze = 0.;
        for p in &mut self.parts {
            *p = (*p + 0.5).min(1.);
        }
    }
    /// Somebody looks after them, on the station.
    pub(crate) fn rest(&mut self) {
        self.bleed = 0.;
        for p in &mut self.parts {
            *p = (*p + 0.1 * DT).min(1.);
        }
    }
    fn all(&mut self, amount: f32, cause: &'static str) {
        let was = self.dead();
        for p in &mut self.parts {
            *p = (*p - amount).max(0.);
        }
        if self.dead() && !was {
            self.cause = cause;
        }
    }
    /// One tick of everything that is not a hit.
    pub fn suffer(&mut self, a: Around, suited: bool) {
        self.pain = (self.pain - DT / ACHE).max(0.);
        self.daze = (self.daze - self.daze.clamp(0.2, 1.) * CLEAR * DT).max(0.);
        if self.bleed > 0. {
            let was = self.dead();
            let t = &mut self.parts[Part::Torso as usize];
            *t = (*t - self.bleed * DT).max(0.);
            self.bleed = (self.bleed - CLOT * DT).max(0.);
            if self.dead() && !was {
                self.cause = "BLED OUT";
            }
        }
        self.bare = !suited && a.pressure < BARE;
        if self.bare {
            self.all(EXPOSURE * DT, "OPEN SPACE WITHOUT A SUIT");
        }
        let share = if suited { INSULATED } else { 1. };
        // Hot air needs to be there to burn.
        let air = (a.pressure / 0.1).min(1.);
        let burn = a.flames * FLAME + (a.heat - SCALD).max(0.) * SEAR * air;
        self.burning = burn * share > 0.004;
        if burn > 0. {
            self.all(burn * share * DT, "BURNS");
        }
        if a.load > STAND {
            self.strain += (a.load - STAND) * STRAIN * DT;
        } else {
            self.strain = (self.strain - REVIVE * DT).max(0.);
        }
        if self.strain > FAILING {
            let t = Part::Torso as usize;
            self.parts[t] = (self.parts[t] - FAILURE * DT).max(0.);
            if self.dead() {
                self.cause = "CRUSHED BY G FORCES";
            }
        }
        self.strain = self.strain.min(FAILING + 0.4);
        let worst = self.strain.max(self.daze);
        self.dark = worst >= if self.dark { WAKE } else { 1. };
    }
}
/// How a body hangs from the eyes.
#[derive(Clone, Copy, Debug)]
pub struct Posture {
    /// From head to hips, in axes of the ship.
    pub spine: Vec3,
    /// Legs straight at 0, and folded forward at 1.
    pub tuck: f32,
}
impl Default for Posture {
    fn default() -> Self {
        Self {
            spine: Vec3::NEG_Y,
            tuck: 0.,
        }
    }
}
/// A rounded bar: its ends and radius.
pub type Bone = (Part, Vec3, Vec3, f32);
/// Where every part of somebody is.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub eye: Vec3,
    /// Turn of the trunk. The spine runs along -Y and the chest faces -Z.
    pub trunk: Quat,
    /// The same for the legs, which hang from the hips.
    pub legs: Quat,
}
/// From the eyes down to the chest, and to where the legs begin.
const CHEST: (f32, f32) = (6., 13.);
pub const HIPS: f32 = 14.;
/// Length of the legs, and how far they fold.
const LEGS: f32 = 10.;
const FOLD: f32 = 1.35;
impl Frame {
    pub fn new(eye: Vec3, head: Quat, p: Posture) -> Self {
        let up = -p.spine.normalize_or(Vec3::NEG_Y);
        let ahead = head * Vec3::NEG_Z;
        // Looking along the spine, the top of the head tells which way is front.
        let lean = ahead.dot(up);
        let ahead = if lean.abs() > 0.95 {
            head * Vec3::Y * -lean.signum()
        } else {
            ahead
        };
        let front = ahead
            .reject_from_normalized(up)
            .normalize_or(up.any_orthonormal_vector());
        let trunk = Quat::from_mat3(&Mat3::from_cols(front.cross(up), up, -front)).normalize();
        Self {
            eye,
            trunk,
            legs: (trunk * Quat::from_rotation_x(p.tuck * FOLD)).normalize(),
        }
    }
    pub fn hips(&self) -> Vec3 {
        self.eye + self.trunk * Vec3::new(0., -HIPS, 0.)
    }
    /// The same in the axes of the other ship.
    pub fn moved(&self, l: Link, back: bool) -> Self {
        let turn = if back { l.turn.inverse() } else { l.turn };
        Self {
            eye: if back {
                l.back(self.eye)
            } else {
                l.point(self.eye)
            },
            trunk: (turn * self.trunk).normalize(),
            legs: (turn * self.legs).normalize(),
        }
    }
    pub fn bones(&self) -> [Bone; 6] {
        let at = |x: f32, y: f32| self.eye + self.trunk * Vec3::new(x, -y, 0.5);
        let hips = self.hips();
        let leg = |x: f32, y: f32| hips + self.legs * Vec3::new(x, -y, 0.);
        [
            (Part::Head, at(0., 0.), at(0., 1.), 3.2),
            (Part::Torso, at(0., CHEST.0 + 1.), at(0., CHEST.1), 3.6),
            (Part::LeftArm, at(-5., CHEST.0), at(-5., CHEST.1), 1.7),
            (Part::RightArm, at(5., CHEST.0), at(5., CHEST.1), 1.7),
            (Part::LeftLeg, leg(-2., 1.), leg(-2., LEGS), 1.9),
            (Part::RightLeg, leg(2., 1.), leg(2., LEGS), 1.9),
        ]
    }
    /// First part that something of radius `r` going from `a` to `b` touches, and
    /// how far along that is, 0 to 1.
    pub fn meet(&self, a: Vec3, b: Vec3, r: f32) -> Option<(Part, f32)> {
        let way = b - a;
        let mid = self.eye + self.trunk * Vec3::NEG_Y * 11.;
        let t = ((mid - a).dot(way) / way.length_squared().max(1e-6)).clamp(0., 1.);
        if (a + way * t).distance(mid) > 20. + r {
            return None;
        }
        self.bones()
            .into_iter()
            .filter_map(|(part, p, q, thick)| {
                let (t, gap) = closest(a, way, p, q - p);
                (gap < thick + r).then_some((part, t))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}
/// Where along the first of two segments they come closest, and how close.
fn closest(a: Vec3, u: Vec3, b: Vec3, v: Vec3) -> (f32, f32) {
    let w = a - b;
    let (uu, uv, vv) = (u.length_squared().max(1e-9), u.dot(v), v.length_squared());
    let (uw, vw) = (u.dot(w), v.dot(w));
    let flat = uu * vv - uv * uv;
    let mut s = if flat > 1e-6 * uu * vv {
        ((uv * vw - vv * uw) / flat).clamp(0., 1.)
    } else {
        0.
    };
    let t = ((uv * s + vw) / vv.max(1e-9)).clamp(0., 1.);
    s = ((uv * t - uw) / uu).clamp(0., 1.);
    (s, (w + u * s - v * t).length())
}
/// Enemies are numbered from here on, and crew members below it.
pub const FOE: usize = 8;
impl Sim {
    /// Everyone's number and body, in cells of this ship.
    pub fn folk(&self) -> Vec<(usize, Frame)> {
        let links = self.links();
        let of = |m: &crate::encounter::Crew| {
            let f = Frame::new(m.pos, m.head, m.crew.posture);
            if m.slot == self.slot {
                return Some((m.id, f));
            }
            let (_, l) = links.iter().find(|l| l.0 == m.slot)?;
            Some((m.id, f.moved(*l, true)))
        };
        let own = Frame::new(self.pos, self.head, self.crew.posture);
        let mut out = vec![(self.id, own)];
        out.extend(self.mate.as_deref().and_then(of));
        out.extend(self.foes.iter().filter_map(|f| of(&f.person)));
        out
    }
    pub(crate) fn body_of(&mut self, id: usize) -> Option<&mut crate::locker::Crew> {
        if id == self.id {
            return Some(&mut self.crew);
        }
        if let Some(m) = self.mate.as_mut().filter(|m| m.id == id) {
            return Some(&mut m.crew);
        }
        let mut foes = self.foes.iter_mut();
        foes.find(|f| f.person.id == id).map(|f| &mut f.person.crew)
    }
    /// Hurt one part of somebody.
    pub fn wound(
        &mut self,
        who: usize,
        part: Part,
        amount: f32,
        cuts: bool,
        cause: &'static str,
    ) {
        if who >= FOE {
            // Security at the station sees to it that nobody comes to harm.
            if self.at_station() {
                return;
            }
            if let Some(f) = self.foes.iter().find(|f| f.person.id == who) {
                self.provoke_ship(f.home);
            }
        }
        let Some(c) = self.body_of(who) else { return };
        if c.lost {
            return;
        }
        let worked = c.health.works(part);
        c.health.hit(part, amount, cuts, cause);
        c.lost |= c.health.dead();
        let lost = worked && !c.health.works(part) && !c.lost;
        let limb = !matches!(part, Part::Head | Part::Torso);
        if who < FOE && lost && limb {
            self.tell(who, format!("{} OUT OF ACTION", part.name()));
        }
    }
    /// Hit by a round. A suit takes part of what personal weapons do.
    pub(crate) fn shot(
        &mut self,
        who: usize,
        part: Part,
        harm: f32,
        small: bool,
        cause: &'static str,
    ) {
        let suited = self.body_of(who).is_some_and(|c| c.suited);
        let share = match part {
            _ if !small || !suited => 1.,
            Part::Head => HELMET,
            _ => ARMOR,
        };
        self.wound(who, part, harm * share, true, cause);
    }
    /// Knock somebody about without breaking the skin.
    pub(crate) fn stun(&mut self, who: usize, amount: f32) {
        if let Some(c) = self.body_of(who) {
            c.health.daze = (c.health.daze + amount).min(1.8);
            c.health.pain = (c.health.pain + amount).min(1.5);
        }
    }
    /// Everyone that something of radius `r` meets on a line, in cells of this
    /// ship: who, where on them and how far along. Nearest first.
    pub(crate) fn people_on(&self, a: Vec3, b: Vec3, r: f32) -> Vec<(usize, Part, f32)> {
        let mut out: Vec<_> = self
            .folk()
            .into_iter()
            .filter_map(|(who, f)| f.meet(a, b, r).map(|(p, t)| (who, p, t)))
            .collect();
        out.sort_by(|a, b| a.2.total_cmp(&b.2));
        out
    }
    /// A blast at `at`, in cells of this ship. `reach` is where its force has
    /// fallen to half.
    pub(crate) fn concuss(&mut self, at: Vec3, reach: f32, force: f32, cause: &'static str) {
        for (who, f) in self.folk() {
            let mid = f.eye + f.trunk * Vec3::NEG_Y * 9.;
            let to = mid - at;
            let hard = force / (1. + to.length_squared() / (reach * reach));
            if hard < 0.04 || to.length() > reach * 6. {
                continue;
            }
            let far = (to.length() - 8.).max(0.);
            // Part of it comes through a wall.
            let wall = self.strike(at, to.normalize_or_zero(), far);
            // Nothing comes through solid rock.
            if wall.is_some_and(|w| self.stony(w.ship) && !self.own_room(at, w.ship)) {
                continue;
            }
            let walled = wall.is_some();
            let hard = hard * if walled { MUFFLED } else { 1. };
            let suited = self.body_of(who).is_some_and(|c| c.suited);
            let share = if suited { 0.6 } else { 1. };
            self.stun(who, hard * 0.9 * share);
            self.wound(
                who,
                Part::Torso,
                (hard - 0.25).max(0.) * share,
                false,
                cause,
            );
            self.wound(
                who,
                Part::Head,
                (hard - 0.5).max(0.) * 0.3 * share,
                false,
                cause,
            );
        }
    }
    /// What the person in front has around them. `load` is the push on them.
    pub(crate) fn around(&self, at: Vec3, load: f32) -> Around {
        let pressure = match &self.cabin {
            Some(c) => self.pressure_at(c, at),
            // The stock ship has no air model. Indoors is good enough.
            None if crate::sim::bay(&self.ship, self.design.is_some(), at).is_some() => 0.2,
            None => 0.,
        };
        let room = self.ship.tile_pod(at);
        Around {
            pressure,
            // A room is never as hot as the machine in it.
            heat: 20. + room.map_or(0., |i| (self.ship.pods[i].temp - 20.) * WARMTH),
            // Whatever part of them is closest to a fire.
            flames: if self.fires.is_empty() {
                0.
            } else {
                Frame::new(at, self.head, self.crew.posture)
                    .bones()
                    .iter()
                    .map(|b| self.flames_at((b.1 + b.2) * 0.5))
                    .fold(0., f32::max)
            },
            load,
        }
    }
    /// Let the body hang where there is room for it. Runs after the eyes have
    /// moved.
    pub(crate) fn settle_body(&mut self) {
        let seated = self.mode != Mode::Suit;
        let want = match self.gravity() {
            Some(down) => down,
            None => self.head * Vec3::NEG_Y,
        };
        let p = &mut self.crew.posture;
        if seated {
            *p = Posture {
                spine: want,
                tuck: 1.,
            };
            return;
        }
        let limp = self.crew.lost || self.crew.health.out();
        let turn = p.spine.angle_between(want);
        let ease = if limp { 0.2 } else { 5. };
        let spine = if turn < 0.01 {
            want
        } else {
            // Straight across there is no shortest way around.
            let by = (ease * DT / turn).min(0.15);
            let side = p
                .spine
                .cross(want)
                .normalize_or(p.spine.any_orthonormal_vector());
            Quat::from_axis_angle(side, turn * by) * p.spine
        };
        let old = *p;
        let crouch = self.footing.grounded && self.input.axes.y < 0.;
        let rest = if crouch { 0.9 } else { 0. };
        let straight = old.tuck + (rest - old.tuck).clamp(-4. * DT, 4. * DT);
        let tries = [
            (spine, straight),
            (spine, old.tuck),
            (old.spine, straight),
            (old.spine, (old.tuck + 8. * DT).min(1.)),
            (spine, (old.tuck + 8. * DT).min(1.)),
        ];
        let (eye, head) = (self.pos, self.head);
        let fits = |&(spine, tuck): &(Vec3, f32)| {
            let f = Frame::new(eye, head, Posture { spine, tuck });
            let hips = f.hips();
            let feet = hips + f.legs * Vec3::new(0., -LEGS, 0.);
            let clear = |p: Vec3, r: f32| !self.hull.solid_at(p, r);
            clear(hips, 2.5) && clear(feet, 1.4) && clear(hips.lerp(feet, 0.5), 1.4)
        };
        let next = tries.iter().find(|t| fits(t)).copied();
        // With no room at all, keep folding and turning until there is some.
        let (spine, tuck) = next.unwrap_or(tries[4]);
        self.crew.posture = Posture {
            spine: spine.normalize_or(Vec3::NEG_Y),
            tuck,
        };
    }
}
/// Drawn like pieces of debris: a head, a trunk with arms, and legs. Width, height
/// and depth in cells.
pub const HEAD: IVec3 = IVec3::new(7, 8, 7);
pub const TRUNK: IVec3 = IVec3::new(13, 10, 8);
pub const SHANKS: IVec3 = IVec3::new(7, 11, 6);
/// How the models of one kind of person are colored: suit, trim and visor.
pub const LIVERY: [[u8; 3]; 3] = [[1, 5, 8], [3, 4, 13], [1, 11, 8]];
pub fn figure([suit, trim, visor]: [u8; 3]) -> Vec<u8> {
    let draw = |size: IVec3, boxes: &[([i32; 3], [i32; 3], u8)]| {
        let mut out = vec![0; (size.x * size.y * size.z) as usize];
        for (lo, hi, m) in boxes {
            for z in lo[2]..=hi[2] {
                for y in lo[1]..=hi[1] {
                    for x in lo[0]..=hi[0] {
                        out[(x + size.x * (y + size.y * z)) as usize] = *m;
                    }
                }
            }
        }
        out.resize(out.len().next_multiple_of(4), 0);
        out
    };
    // Forward is -Z.
    let head = [
        ([0, 1, 1], [6, 6, 5], suit),
        ([1, 0, 1], [5, 7, 5], suit),
        ([1, 1, 0], [5, 6, 6], suit),
        ([1, 2, 0], [5, 5, 0], visor),
    ];
    let trunk = [
        ([3, 0, 1], [9, 9, 4], suit),
        ([3, 3, 1], [9, 4, 4], trim),
        ([4, 1, 5], [8, 8, 7], trim),
        ([0, 0, 2], [1, 9, 4], suit),
        ([11, 0, 2], [12, 9, 4], suit),
        ([2, 8, 2], [10, 9, 4], suit),
        ([0, 0, 2], [1, 1, 4], trim),
        ([11, 0, 2], [12, 1, 4], trim),
    ];
    let legs = [
        ([0, 2, 1], [2, 10, 3], suit),
        ([4, 2, 1], [6, 10, 3], suit),
        ([0, 0, 0], [2, 1, 4], trim),
        ([4, 0, 0], [6, 1, 4], trim),
        ([0, 10, 1], [6, 10, 3], suit),
    ];
    [draw(HEAD, &head), draw(TRUNK, &trunk), draw(SHANKS, &legs)].concat()
}
impl Frame {
    /// Middle, turn and size of each model. The head looks where the eyes do.
    pub fn models(&self, head: Quat) -> [(Vec3, Quat, IVec3); 3] {
        let hips = self.hips();
        [
            (self.eye + head * Vec3::new(0., -0.5, 0.8), head, HEAD),
            (
                self.eye + self.trunk * Vec3::new(0., -9.5, 1.),
                self.trunk,
                TRUNK,
            ),
            (
                hips + self.legs * Vec3::new(0., -5., 0.5),
                self.legs,
                SHANKS,
            ),
        ]
    }
}
