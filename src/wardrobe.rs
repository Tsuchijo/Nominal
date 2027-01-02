//! What the crew looks like. Everybody can change that at the bunks, where they see
//! themselves from outside. Looks are kept between sessions, and go to a friend along
//! with the controls.
use crate::{
    attire::{FACES, HATS, NECKS, OUTFITS},
    figure::{FURS, TAWNY},
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Quat, Vec3};
/// Colors, as trace.wgsl has them.
const FUR: [&str; FURS as usize] = ["RED", "ORANGE", "BROWN", "GREY", "BLACK", "WHITE"];
const SHADES: [&str; 3] = ["DARK", "MEDIUM", "LIGHT"];
pub const HAIR: [&str; crate::figure::HAIRS as usize] =
    ["CREST", "MOHAWK", "SWEPT", "PONYTAIL", "TOPKNOT", "MANE", "CURLS", "SHORT"];
/// What synths have for fur, and for hair.
const SCALES: [&str; FURS as usize] = ["GREEN", "TEAL", "BROWN", "GREY", "BLACK", "WHITE"];
const CRESTS: [&str; crate::figure::CRESTS as usize] = ["FINS", "SPINES", "ANTENNA", "BARE"];
/// And robots with a screen for a face, who have an aerial.
const AERIALS: [&str; crate::figure::AERIALS as usize] = ["RABBIT EARS", "MAST", "DISH", "BARE"];
/// What kind of animal somebody is, a synth, who is only partly one, or a robot.
pub const KINDS: [&str; 5] = ["FOX", "CAT", "SYNTH", "WEASEL", "TELLY"];
const TELLY: u8 = crate::figure::TELLY / crate::figure::CAT;
const SYNTH: u8 = crate::figure::SYNTH / crate::figure::CAT;
pub const EYES: [&str; 8] = ["YELLOW", "AMBER", "GREEN", "BLUE", "BROWN", "PINK", "VIOLET", "GREY"];
pub const SUITS: [&str; 8] = ["ORANGE", "BLUE", "GREEN", "YELLOW", "RED", "PURPLE", "PINK", "WHITE"];
/// The metal that the top of the skull of a synth is made of.
pub const SKULLS: [&str; 8] = ["GUNMETAL", "STEEL", "WHITE", "BLACK", "BRASS", "RED", "BLUE", "GREEN"];
/// Farthest that somebody sees themselves from, in cells, and what is close.
const FAR: f32 = 28.;
const CLOSE: f32 = 12.;
/// Walking this far from the bunk is enough of it.
const LEAVE: f32 = 8.;
/// From how far they see only their face, and how fast the picture gets there.
const FACE: f32 = 15.;
const ZOOM: f32 = 5.;
/// How many of each there are, in the order of `Look::digits`.
const BASE: [u32; 10] = [
    3 * FURS, EYES.len() as u32, SUITS.len() as u32, HAIR.len() as u32, KINDS.len() as u32,
    SKULLS.len() as u32, OUTFITS.len() as u32, FACES.len() as u32, HATS.len() as u32, NECKS.len() as u32,
];
// It has to fit into what goes to a friend.
const _: () = {
    let (mut n, mut k) = (1u64, 0);
    while k < BASE.len() {
        n *= BASE[k] as u64;
        k += 1;
    }
    assert!(n < 1 << 32);
};
/// What a row of the list is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
    Kind,
    Color,
    Shade,
    Hair,
    Eyes,
    Skull,
    Face,
    Hat,
    Outfit,
    Neck,
    Suit,
}
/// A row: the heading it is under, its name, and which one of all there is.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub part: &'static str,
    pub name: &'static str,
    pub all: &'static [&'static str],
    pub now: usize,
    pub what: Choice,
}
/// Keys while somebody looks at themselves, as `Action::Draw`.
pub const UP: u8 = 11;
pub const DOWN: u8 = 12;
pub const BACK: u8 = 13;
pub const ON: u8 = 14;
pub const ANY: u8 = 15;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Look {
    /// Three shades of each color, as in figure.rs.
    pub fur: u8,
    pub eyes: u8,
    pub suit: u8,
    pub hair: u8,
    pub kind: u8,
    /// Only synths and robots show it.
    pub skull: u8,
    /// Clothes, and what is on the face, the head and around the neck. See attire.rs.
    pub outfit: u8,
    pub face: u8,
    pub hat: u8,
    pub neck: u8,
}
impl Default for Look {
    fn default() -> Self {
        Self { fur: TAWNY as u8, eyes: 0, suit: 0, hair: 0, kind: 0, skull: 0, outfit: 0, face: 0, hat: 0, neck: 0 }
    }
}
/// How many hairstyles there are for a kind, or whatever it has in place of hair.
fn styles(kind: u8) -> usize {
    match kind {
        SYNTH => CRESTS.len(),
        TELLY => AERIALS.len(),
        _ => HAIR.len(),
    }
}
impl Look {
    /// For somebody who has not picked anything yet.
    pub fn random(seed: u32) -> Self {
        Self {
            fur: crate::figure::fur(seed, 0) as u8,
            eyes: 0,
            suit: (crate::figure::fur(seed, 1) as usize % SUITS.len()) as u8,
            hair: crate::figure::hair_of(seed, 0),
            // Nobody has to look after a battery without having asked for it.
            kind: [0, 1, crate::figure::WEASEL / crate::figure::CAT][crate::figure::fur(seed, 2) as usize % 3],
            skull: 0,
            outfit: (crate::figure::fur(seed, 3) as usize % OUTFITS.len()) as u8,
            ..Default::default()
        }
    }
    /// Everybody who is not played by anyone. Somebody with a name always looks the same.
    pub fn npc(name: Option<&str>, seed: u32, id: u32) -> Self {
        use crate::figure::{fur, fur_of_name, hair_of, hair_of_name, luck, luck_of_name};
        let (fur, hair, luck) = match name {
            Some(n) => (fur_of_name(n), hair_of_name(n), luck_of_name(n)),
            None => (fur(seed, id), hair_of(seed, id), luck(seed, id)),
        };
        // Those who were around before there were robots mostly stay what they are.
        let kind = if (luck >> 20) % 5 == 0 { TELLY } else { (luck % TELLY as u32) as u8 };
        // Plain clothes are the most common, and few have anything on their faces.
        let (a, b) = (luck.wrapping_mul(0x9e37_79b1) >> 8, luck.wrapping_mul(0x85eb_ca77) >> 8);
        let some = |n: u32, one_in: u32, all: usize| if n % one_in == 0 { (1 + n / one_in % (all as u32 - 1)) as u8 } else { 0 };
        Self {
            outfit: if a % 3 == 0 { 0 } else { (a / 3 % OUTFITS.len() as u32) as u8 },
            face: some(a >> 10, 4, FACES.len()),
            hat: some(b, 4, HATS.len()),
            neck: some(b >> 10, 4, NECKS.len()),
            fur: fur as u8,
            eyes: (luck >> 4) as u8 % EYES.len() as u8,
            suit: 0,
            hair: hair % styles(kind) as u8,
            kind,
            skull: (luck >> 12) as u8 % SKULLS.len() as u8,
        }
    }
    /// The hair together with the kind of head it is on, as figure.rs has it.
    pub fn style(self) -> u8 {
        self.hair + crate::figure::CAT * self.kind
    }
    /// Everything in one number, where each choice has as many values as there are.
    pub fn bytes(self) -> [u8; 4] {
        let n = self.digits().into_iter().zip(BASE).fold(0, |n, (d, all)| n * all + d as u32);
        n.to_le_bytes()
    }
    /// None if there are no such colors.
    pub fn read(b: [u8; 4]) -> Option<Self> {
        let mut n = u32::from_le_bytes(b);
        let mut d = [0; 10];
        for (d, all) in d.iter_mut().zip(BASE).rev() {
            *d = (n % all) as u8;
            n /= all;
        }
        (n == 0).then(|| Self::of(d)).flatten()
    }
    fn digits(self) -> [u8; 10] {
        [self.fur, self.eyes, self.suit, self.hair, self.kind, self.skull, self.outfit, self.face, self.hat, self.neck]
    }
    fn of(d: [u8; 10]) -> Option<Self> {
        let [fur, eyes, suit, hair, kind, skull, outfit, face, hat, neck] = d;
        let good = d.into_iter().zip(BASE).all(|(d, all)| (d as u32) < all) && (hair as usize) < styles(kind);
        good.then_some(Self { fur, eyes, suit, hair, kind, skull, outfit, face, hat, neck })
    }
    /// The same for attire.rs, without what has happened to them.
    pub fn dress(self) -> crate::attire::Dress {
        crate::attire::Dress { outfit: self.outfit, face: self.face, hat: self.hat, neck: self.neck, ..Default::default() }
    }
    pub fn synth(self) -> bool {
        self.kind == SYNTH
    }
    pub fn telly(self) -> bool {
        self.kind == TELLY
    }
    /// Whether they run on a battery, do not breathe, and wear no helmet.
    pub fn machine(self) -> bool {
        self.synth() || self.telly()
    }
    /// The number of the fur in trace.wgsl, which has more colors for scales.
    pub fn coat(self) -> u32 {
        let more = self.synth() && self.fur < 6;
        self.fur as u32 + if more { 3 * FURS } else { 0 }
    }
    /// What there is to choose, in the order of the list.
    pub fn rows(self) -> Vec<Row> {
        let (synth, telly) = (self.synth(), self.telly());
        let row = |part, name, all: &'static [&'static str], now: u8, what| Row { part, name, all, now: now as usize, what };
        let (colors, color): (&[_], _) = if synth { (&SCALES, "SCALES") } else { (&FUR, if telly { "PAINT" } else { "FUR" }) };
        let (styles, style): (&[_], _) = match () {
            _ if synth => (&CRESTS, "CREST"),
            _ if telly => (&AERIALS, "AERIAL"),
            _ => (&HAIR, "HAIR"),
        };
        let mut rows = vec![
            row("BODY", "KIND", &KINDS, self.kind, Choice::Kind),
            row("BODY", color, colors, self.fur / 3, Choice::Color),
            row("BODY", "SHADE", &SHADES, self.fur % 3, Choice::Shade),
            row("HEAD", style, styles, self.hair, Choice::Hair),
            row("HEAD", if self.machine() { "SCREEN" } else { "EYES" }, &EYES, self.eyes, Choice::Eyes),
        ];
        match self.machine() {
            true => rows.push(row("HEAD", if telly { "CASE" } else { "SKULL" }, &SKULLS, self.skull, Choice::Skull)),
            // There is no space for those on the heads of the others.
            false => {
                rows.push(row("HEAD", "FACE", &FACES, self.face, Choice::Face));
                rows.push(row("HEAD", "HAT", &HATS, self.hat, Choice::Hat));
            }
        }
        rows.push(row("CLOTHES", "OUTFIT", &OUTFITS, self.outfit, Choice::Outfit));
        rows.push(row("CLOTHES", "NECK", &NECKS, self.neck, Choice::Neck));
        rows.push(row("CLOTHES", "SUIT", &SUITS, self.suit, Choice::Suit));
        rows
    }
    /// The one before or after in a row.
    fn turn(&mut self, row: &Row, by: i32) {
        let now = (row.now as i32 + by).rem_euclid(row.all.len() as i32) as u8;
        match row.what {
            Choice::Kind => {
                self.kind = now;
                self.hair %= styles(now) as u8;
            }
            Choice::Color => self.fur = 3 * now + self.fur % 3,
            Choice::Shade => self.fur = self.fur / 3 * 3 + now,
            Choice::Hair => self.hair = now,
            Choice::Eyes => self.eyes = now,
            Choice::Skull => self.skull = now,
            Choice::Face => self.face = now,
            Choice::Hat => self.hat = now,
            Choice::Outfit => self.outfit = now,
            Choice::Neck => self.neck = now,
            Choice::Suit => self.suit = now,
        }
    }
    pub fn store() -> Option<std::path::PathBuf> {
        Some(crate::editor::store()?.with_file_name(match cfg!(target_os = "macos") {
            true => "look.txt",
            false => ".nominal-look.txt",
        }))
    }
    pub fn to_text(self) -> String {
        self.digits().map(|d| d.to_string()).join(" ") + "\n"
    }
    pub fn from_text(t: &str) -> Option<Self> {
        let all: Result<Vec<u8>, _> = t.split_whitespace().map(str::parse).collect();
        let all = all.ok()?;
        match all[..] {
            // Before there were clothes, and before there were hairstyles. The skull was in with
            // the suit, and the kind with the hair.
            [fur, eyes, suit] | [fur, eyes, suit, _] => {
                let (style, suits) = (all.get(3).copied().unwrap_or(0), SUITS.len() as u8);
                Self::of([fur, eyes, suit % suits, style % crate::figure::CAT, style / crate::figure::CAT, suit / suits, 0, 0, 0, 0])
            }
            _ => Self::of(all.try_into().ok()?),
        }
    }
    /// The one from last time.
    pub fn load() -> Option<Self> {
        Self::from_text(&std::fs::read_to_string(Self::store()?).ok()?)
    }
    pub fn save(self) -> std::io::Result<()> {
        let Some(path) = Self::store() else { return Ok(()) };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, self.to_text())
    }
}
/// Somebody who looks at themselves.
#[derive(Clone, Copy, Debug)]
pub struct Mirror {
    /// Where they stand, the way from them to the eye, and how far that is.
    at: Vec3,
    way: Vec3,
    far: f32,
    /// Where they looked when they began. Turning from there shows other sides.
    head: Quat,
    /// The suit is what they changed last, so it is on for as long as they look.
    pub suit: bool,
    /// The row that the keys change, and how near the face is, 0 to 1.
    pub row: usize,
    near: f32,
}
impl Sim {
    /// Whether there is a bunk under the crosshair, within reach.
    pub fn aimed_bunk(&self) -> bool {
        let none: Option<(IVec3, IVec3)> = None;
        let beds = |m: &crate::ship::Mount| [m.beds[0], m.beds[1], none, none];
        self.mode == Mode::Suit && self.aimed_box(beds).is_some()
    }
    pub(crate) fn open_mirror(&mut self) {
        // From wherever there is the most space, and in front if it does not matter.
        let ahead = self.basis()[0].with_y(0.).normalize_or(Vec3::NEG_Z);
        let mut best = (Vec3::ZERO, 0.);
        for k in 0..16 {
            let way = Quat::from_rotation_y(k as f32 * std::f32::consts::TAU / 16.) * ahead;
            // Nothing may be in between, nor close to the eye on any side.
            let side = way.cross(Vec3::Y) * 6.;
            let rays = [Vec3::Y * -9., Vec3::ZERO, Vec3::Y * 9., side, -side];
            let far = rays.map(|r| {
                let from = self.pos + r;
                let hit = self.hull.pick_within(from, way, FAR + 3.);
                hit.map_or(FAR, |p| p.distance(from) - 3.)
            });
            let far = far.into_iter().fold(FAR, f32::min);
            if far > best.1 + 1. {
                best = (way, far);
            }
        }
        if best.1 < CLOSE {
            return self.notify("NOT ENOUGH SPACE TO CHANGE HERE");
        }
        let (at, head) = (self.pos, self.head);
        self.mirror = Some(Mirror { at, way: best.0, far: best.1, head, suit: false, row: 0, near: 0. });
    }
    /// One of the keys above, or the number of a row for the next one in that.
    pub(crate) fn restyle(&mut self, key: u8) {
        let Some(mut m) = self.mirror else { return };
        let mut look = self.look.unwrap_or_default();
        let rows = look.rows();
        m.row = m.row.min(rows.len() - 1);
        let by = match key {
            UP | DOWN => {
                m.row = (m.row + if key == UP { rows.len() - 1 } else { 1 }) % rows.len();
                0
            }
            BACK => -1,
            ON => 1,
            ANY => {
                // All of it except what they are. Every time is different, but not by chance.
                let seed = self.timer.to_bits() ^ 0x10c5;
                let some = Look::npc(None, seed, self.id as u32);
                let hair = some.hair % styles(look.kind) as u8;
                look = Look { kind: look.kind, hair, suit: (crate::figure::fur(seed, 5) % SUITS.len() as u32) as u8, ..some };
                0
            }
            n if n as usize <= rows.len() && n > 0 => {
                m.row = n as usize - 1;
                1
            }
            _ => 0,
        };
        if by != 0 {
            look.turn(&rows[m.row], by);
        }
        // Another kind may have fewer rows.
        m.row = m.row.min(look.rows().len() - 1);
        m.suit = look.rows()[m.row].what == Choice::Suit;
        (self.look, self.mirror) = (Some(look), Some(m));
    }
    pub(crate) fn step_mirror(&mut self) {
        let Some(m) = self.mirror else { return };
        let gone = self.pos.distance(m.at) > LEAVE;
        if gone || self.mode != Mode::Suit || self.senseless() {
            self.mirror = None;
            return;
        }
        let face = self.look.unwrap_or_default().rows().get(m.row).is_some_and(|r| r.part == "HEAD");
        let goal = face as u8 as f32;
        let m = self.mirror.as_mut().expect("just seen");
        m.near += (goal - m.near).clamp(-ZOOM * DT, ZOOM * DT) * 0.5;
    }
    /// Where somebody who looks at themselves sees that from.
    pub fn outside(&self) -> Option<(Vec3, Quat)> {
        let m = self.mirror?;
        let s = m.near * m.near * (3. - 2. * m.near);
        let eye = self.pos + m.way * (m.far + (FACE.min(m.far) - m.far) * s) - Vec3::Y * (1. - 1.5 * s);
        let to = self.pos - Vec3::Y * 6. * (1. - s) - eye;
        Some((eye, crate::camera::level(to.normalize())))
    }
    /// The way they face in that picture.
    pub fn posing(&self) -> Option<Quat> {
        let m = self.mirror?;
        let yaw = |q: Quat| {
            let d = q * Vec3::NEG_Z;
            (-d.x).atan2(-d.z)
        };
        let turned = yaw(self.head) - yaw(m.head);
        Some(Quat::from_rotation_y((-m.way.x).atan2(-m.way.z) + turned))
    }
}
