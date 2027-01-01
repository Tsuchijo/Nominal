//! What the crew looks like. Everybody can change that at the bunks, where they see
//! themselves from outside. Looks are kept between sessions, and go to a friend along
//! with the controls.
use crate::{
    figure::{FURS, TAWNY},
    sim::{Mode, Sim},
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
}
impl Default for Look {
    fn default() -> Self {
        Self { fur: TAWNY as u8, eyes: 0, suit: 0, hair: 0, kind: 0, skull: 0 }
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
        Self {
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
    /// The skull is in with the suit, as looks from before there were any have only that.
    pub fn bytes(self) -> [u8; 4] {
        [self.fur, self.eyes, self.suit + SUITS.len() as u8 * self.skull, self.style()]
    }
    /// None if there are no such colors.
    pub fn read(b: [u8; 4]) -> Option<Self> {
        let [fur, eyes, suit, style] = b;
        let (skull, suit) = (suit / SUITS.len() as u8, suit % SUITS.len() as u8);
        let (kind, hair) = (style / crate::figure::CAT, style % crate::figure::CAT);
        let good = (fur as u32) < 3 * FURS
            && (eyes as usize) < EYES.len()
            && (skull as usize) < SKULLS.len()
            && (kind as usize) < KINDS.len()
            && (hair as usize) < styles(kind);
        good.then_some(Self { fur, eyes, suit, hair, kind, skull })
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
    /// What there is to choose, and what is chosen.
    pub fn rows(self) -> Vec<(&'static str, &'static str)> {
        let (color, hair) = (self.fur as usize / 3, self.hair as usize);
        let (synth, telly) = (self.synth(), self.telly());
        let mut rows = vec![
            ("KIND", KINDS[self.kind as usize]),
            if synth { ("SCALES", SCALES[color]) } else { (if telly { "PAINT" } else { "FUR" }, FUR[color]) },
            ("SHADE", SHADES[self.fur as usize % 3]),
            if synth { ("CREST", CRESTS[hair]) } else if telly { ("AERIAL", AERIALS[hair]) } else { ("HAIR", HAIR[hair]) },
            (if synth || telly { "SCREEN" } else { "EYES" }, EYES[self.eyes as usize]),
            ("SUIT", SUITS[self.suit as usize]),
        ];
        if synth || telly {
            rows.push((if telly { "CASE" } else { "SKULL" }, SKULLS[self.skull as usize]));
        }
        rows
    }
    fn next(&mut self, row: usize) {
        let around = |n: u8, all: usize| (n + 1) % all as u8;
        let (color, shade) = (self.fur / 3, self.fur % 3);
        match row {
            0 => {
                self.kind = around(self.kind, KINDS.len());
                self.hair %= styles(self.kind) as u8;
            }
            1 => self.fur = 3 * around(color, FUR.len()) + shade,
            2 => self.fur = 3 * color + around(shade, 3),
            3 => self.hair = around(self.hair, styles(self.kind)),
            4 => self.eyes = around(self.eyes, EYES.len()),
            5 => self.suit = around(self.suit, SUITS.len()),
            6 if self.machine() => self.skull = around(self.skull, SKULLS.len()),
            _ => {}
        }
    }
    pub fn store() -> Option<std::path::PathBuf> {
        Some(crate::editor::store()?.with_file_name(match cfg!(target_os = "macos") {
            true => "look.txt",
            false => ".nominal-look.txt",
        }))
    }
    pub fn to_text(self) -> String {
        let [fur, eyes, suit, style] = self.bytes();
        format!("{fur} {eyes} {suit} {style}\n")
    }
    pub fn from_text(t: &str) -> Option<Self> {
        let all: Result<Vec<u8>, _> = t.split_whitespace().map(str::parse).collect();
        match all.ok()?[..] {
            // Before there were hairstyles.
            [fur, eyes, suit] => Self::read([fur, eyes, suit, 0]),
            [fur, eyes, suit, hair] => Self::read([fur, eyes, suit, hair]),
            _ => None,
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
        self.mirror = Some(Mirror { at, way: best.0, far: best.1, head, suit: false });
    }
    /// Take the next color of a row.
    pub(crate) fn restyle(&mut self, row: usize) {
        let mut look = self.look.unwrap_or_default();
        look.next(row);
        self.look = Some(look);
        if let Some(m) = self.mirror.as_mut().filter(|_| row < 7) {
            m.suit = row == 5;
        }
    }
    pub(crate) fn step_mirror(&mut self) {
        let Some(m) = self.mirror else { return };
        let gone = self.pos.distance(m.at) > LEAVE;
        if gone || self.mode != Mode::Suit || self.senseless() {
            self.mirror = None;
        }
    }
    /// Where somebody who looks at themselves sees that from.
    pub fn outside(&self) -> Option<(Vec3, Quat)> {
        let m = self.mirror?;
        let eye = self.pos + m.way * m.far - Vec3::Y * 1.;
        let to = self.pos - Vec3::Y * 6. - eye;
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
