//! The component catalog and the ship design built from it. Everything here is
//! in tile coordinates (3.2 m) and knows nothing about voxels or rendering.
use glam::IVec3;
use std::collections::HashMap;
pub const TILE: i32 = 64;
/// The largest ship, in tiles. The hull volume is exactly this big.
pub const GRID: IVec3 = IVec3::new(7, 3, 8);
const FORE: IVec3 = IVec3::NEG_Z;
const AFT: IVec3 = IVec3::Z;
const PORT: IVec3 = IVec3::NEG_X;
const STARBOARD: IVec3 = IVec3::X;
const UP: IVec3 = IVec3::Y;
const DOWN: IVec3 = IVec3::NEG_Y;
const DIAGONAL: IVec3 = IVec3::new(1, 0, 1);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Bridge,
    Reactor,
    Engine,
    Battery,
    Rail,
    Hall,
    LongHall,
    Corner,
    Tee,
    Cross,
    Shaft,
    Lift,
    Hub,
    Hold,
    Cupola,
    Airlock,
    Truss,
}
pub const CATALOG: [Kind; 17] = [
    Kind::Bridge,
    Kind::Reactor,
    Kind::Engine,
    Kind::Battery,
    Kind::Rail,
    Kind::Hall,
    Kind::LongHall,
    Kind::Corner,
    Kind::Tee,
    Kind::Cross,
    Kind::Shaft,
    Kind::Lift,
    Kind::Hub,
    Kind::Hold,
    Kind::Cupola,
    Kind::Airlock,
    Kind::Truss,
];
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Bridge => "BRIDGE",
            Kind::Reactor => "REACTOR",
            Kind::Engine => "ENGINE",
            Kind::Battery => "BATTERY",
            Kind::Rail => "RAILGUN",
            Kind::Hall => "HALLWAY",
            Kind::LongHall => "GALLERY",
            Kind::Corner => "CORNER",
            Kind::Tee => "TEE",
            Kind::Cross => "CROSS",
            Kind::Shaft => "SHAFT",
            Kind::Lift => "LIFT",
            Kind::Hub => "HUB",
            Kind::Hold => "HOLD",
            Kind::Cupola => "CUPOLA",
            Kind::Airlock => "AIRLOCK",
            Kind::Truss => "TRUSS",
        }
    }
    pub fn note(self) -> &'static str {
        match self {
            Kind::Bridge => "HELM. ALWAYS FACES FORWARD",
            Kind::Reactor => "10 MW AND THE MAIN BREAKER",
            Kind::Engine => "THRUST. DRAWS 5 MW",
            Kind::Battery => "180 MJ FOR GUNS AND BOOST",
            Kind::Rail => "16 MW A SHOT. NEEDS OPEN SKY",
            Kind::Hall => "STRAIGHT CONNECTOR",
            Kind::LongHall => "TWO TILE HALL WITH WINDOWS",
            Kind::Corner => "90 DEGREE CONNECTOR",
            Kind::Tee => "THREE WAY CONNECTOR",
            Kind::Cross => "FOUR WAY CONNECTOR",
            Kind::Shaft => "PASSES THROUGH A DECK",
            Kind::Lift => "FORE, AFT, UP AND DOWN",
            Kind::Hub => "PORTS ON ALL SIX SIDES",
            Kind::Hold => "2 X 2 CARGO BAY, EIGHT PORTS",
            Kind::Cupola => "GLASS OBSERVATION ROOM",
            Kind::Airlock => "OUTER HATCH FOR SPACEWALKS",
            Kind::Truss => "OPEN FRAME. POWER, NO CREW",
        }
    }
    /// The shader and the breaker panel have room for this many.
    pub fn limit(self) -> usize {
        match self {
            Kind::Bridge => 1,
            Kind::Reactor => 3,
            Kind::Engine | Kind::Rail => 4,
            _ => usize::MAX,
        }
    }
    pub fn tiles(self) -> &'static [IVec3] {
        const FOUR: [IVec3; 4] = [IVec3::ZERO, IVec3::X, IVec3::Z, DIAGONAL];
        match self {
            Kind::Engine | Kind::LongHall => &[IVec3::ZERO, IVec3::Z],
            Kind::Hold => &FOUR,
            _ => &[IVec3::ZERO],
        }
    }
    pub fn ports(self) -> &'static [(IVec3, IVec3)] {
        const O: IVec3 = IVec3::ZERO;
        match self {
            Kind::Bridge | Kind::Rail => &[(O, AFT), (O, PORT), (O, STARBOARD)],
            Kind::Reactor => &[(O, FORE), (O, AFT), (O, STARBOARD)],
            Kind::Engine => &[(O, FORE), (O, PORT), (O, STARBOARD)],
            Kind::Battery | Kind::Hall | Kind::Truss => &[(O, AFT), (O, FORE)],
            Kind::LongHall => &[(O, FORE), (IVec3::Z, AFT)],
            Kind::Corner => &[(O, FORE), (O, STARBOARD)],
            Kind::Tee => &[(O, FORE), (O, AFT), (O, STARBOARD)],
            Kind::Cross => &[(O, FORE), (O, AFT), (O, STARBOARD), (O, PORT)],
            Kind::Shaft => &[(O, UP), (O, DOWN)],
            Kind::Lift => &[(O, FORE), (O, AFT), (O, UP), (O, DOWN)],
            Kind::Hub => &[
                (O, FORE),
                (O, AFT),
                (O, STARBOARD),
                (O, PORT),
                (O, UP),
                (O, DOWN),
            ],
            Kind::Hold => &[
                (O, FORE),
                (O, PORT),
                (IVec3::X, FORE),
                (IVec3::X, STARBOARD),
                (IVec3::Z, AFT),
                (IVec3::Z, PORT),
                (DIAGONAL, AFT),
                (DIAGONAL, STARBOARD),
            ],
            Kind::Cupola | Kind::Airlock => &[(O, AFT)],
        }
    }
    /// A tile that must stay empty: muzzle, exhaust or outer hatch.
    pub fn clear(self) -> Option<IVec3> {
        match self {
            Kind::Rail | Kind::Airlock => Some(FORE),
            Kind::Engine => Some(IVec3::Z * 2),
            _ => None,
        }
    }
    /// Helm and thrust share the ship's forward axis, so these never turn.
    pub fn fixed(self) -> bool {
        matches!(self, Kind::Bridge | Kind::Engine)
    }
    pub fn walkable(self) -> bool {
        self != Kind::Truss
    }
}
/// Quarter turns about +Y. One turn takes -Z to -X.
pub fn rotate(p: IVec3, turns: u8) -> IVec3 {
    (0..turns % 4).fold(p, |p, _| IVec3::new(p.z, p.y, -p.x))
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Part {
    pub kind: Kind,
    pub at: IVec3,
    pub rot: u8,
}
impl Part {
    pub fn tiles(self) -> impl Iterator<Item = IVec3> {
        self.kind
            .tiles()
            .iter()
            .map(move |&t| self.at + rotate(t, self.rot))
    }
    pub fn ports(self) -> impl Iterator<Item = (IVec3, IVec3)> {
        self.kind
            .ports()
            .iter()
            .map(move |&(t, d)| (self.at + rotate(t, self.rot), rotate(d, self.rot)))
    }
    pub fn clear(self) -> Option<IVec3> {
        self.kind.clear().map(|t| self.at + rotate(t, self.rot))
    }
}
/// Two mated ports. `tile` is on the negative side and `dir` is +X, +Y or +Z.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Joint {
    pub tile: IVec3,
    pub dir: IVec3,
    pub parts: (usize, usize),
    /// Crew can pass. False when either side is a bare truss.
    pub open: bool,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Design {
    pub parts: Vec<Part>,
}
impl Default for Design {
    fn default() -> Self {
        Self {
            parts: vec![Part {
                kind: Kind::Bridge,
                at: IVec3::ZERO,
                rot: 0,
            }],
        }
    }
}
impl Design {
    pub fn owners(&self) -> HashMap<IVec3, usize> {
        self.parts
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.tiles().map(move |t| (t, i)))
            .collect()
    }
    pub fn joints(&self) -> Vec<Joint> {
        let owners = self.owners();
        let mut out = Vec::new();
        for (i, p) in self.parts.iter().enumerate() {
            for (tile, dir) in p.ports() {
                if dir.element_sum() < 0 {
                    continue;
                }
                let Some(&j) = owners.get(&(tile + dir)) else {
                    continue;
                };
                let q = self.parts[j];
                if q.ports().any(|x| x == (tile + dir, -dir)) {
                    out.push(Joint {
                        tile,
                        dir,
                        parts: (i, j),
                        open: p.kind.walkable() && q.kind.walkable(),
                    });
                }
            }
        }
        out
    }
    pub fn bounds(&self) -> (IVec3, IVec3) {
        self.parts
            .iter()
            .flat_map(|p| p.tiles())
            .fold((IVec3::MAX, IVec3::MIN), |(a, b), t| (a.min(t), b.max(t)))
    }
    /// Tile offset that centers the design in the hull volume.
    pub fn offset(&self) -> IVec3 {
        let (lo, hi) = self.bounds();
        (GRID - (hi - lo + 1)) / 2 - lo
    }
    pub fn count(&self, kind: Kind) -> usize {
        self.parts.iter().filter(|p| p.kind == kind).count()
    }
    pub fn fits(&self, part: Part) -> Result<(), &'static str> {
        if self.count(part.kind) >= part.kind.limit() {
            return Err("NO MORE OF THIS PART ALLOWED");
        }
        if part.kind.fixed() && part.rot != 0 {
            return Err("THIS PART ONLY FACES FORWARD");
        }
        let owners = self.owners();
        if part.tiles().any(|t| owners.contains_key(&t)) {
            return Err("NOT ENOUGH ROOM HERE");
        }
        if part.clear().is_some_and(|t| owners.contains_key(&t))
            || self
                .parts
                .iter()
                .filter_map(|p| p.clear())
                .any(|t| part.tiles().any(|q| q == t))
        {
            return Err("BLOCKS A MUZZLE, EXHAUST OR AIRLOCK");
        }
        let mut next = self.clone();
        next.parts.push(part);
        let (lo, hi) = next.bounds();
        if (hi - lo).cmpge(GRID).any() {
            return Err("SHIP WOULD BE TOO LARGE");
        }
        let me = self.parts.len();
        if !self.parts.is_empty()
            && !next
                .joints()
                .iter()
                .any(|j| j.parts.0 == me || j.parts.1 == me)
        {
            return Err("NO MATCHING PORT");
        }
        Ok(())
    }
    /// Parts joined to the bridge, directly or through others.
    pub fn attached(&self) -> Vec<bool> {
        let mut seen: Vec<bool> = self.parts.iter().map(|p| p.kind == Kind::Bridge).collect();
        let joints = self.joints();
        loop {
            let mut grew = false;
            for j in &joints {
                let (a, b) = j.parts;
                if seen[a] != seen[b] {
                    seen[a] = true;
                    seen[b] = true;
                    grew = true;
                }
            }
            if !grew {
                return seen;
            }
        }
    }
    pub fn ready(&self) -> Result<(), &'static str> {
        for (kind, why) in [
            (Kind::Bridge, "ADD A BRIDGE"),
            (Kind::Reactor, "ADD A REACTOR"),
            (Kind::Engine, "ADD AN ENGINE"),
        ] {
            if self.count(kind) == 0 {
                return Err(why);
            }
        }
        if self.attached().contains(&false) {
            return Err("RECONNECT THE LOOSE PARTS");
        }
        Ok(())
    }
    /// One part per line: name, tile x y z, quarter turns.
    pub fn to_text(&self) -> String {
        self.parts
            .iter()
            .map(|p| {
                format!(
                    "{} {} {} {} {}\n",
                    p.kind.name(),
                    p.at.x,
                    p.at.y,
                    p.at.z,
                    p.rot
                )
            })
            .collect()
    }
    /// Rejects anything the editor itself could not have produced, since the
    /// assembler relies on those rules. Loose parts are allowed.
    pub fn from_text(text: &str) -> Option<Self> {
        let mut out = Self { parts: Vec::new() };
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let mut w = line.split_whitespace();
            let name = w.next()?;
            let kind = *CATALOG.iter().find(|k| k.name() == name)?;
            let mut n = || w.next()?.parse::<i32>().ok().filter(|n| n.abs() < 1000);
            let at = IVec3::new(n()?, n()?, n()?);
            let rot = n().filter(|r| (0..4).contains(r))? as u8;
            let part = Part { kind, at, rot };
            match out.fits(part) {
                Ok(()) | Err("NO MATCHING PORT") => out.parts.push(part),
                Err(_) => return None,
            }
        }
        (out.count(Kind::Bridge) == 1).then_some(out)
    }
}
/// Example ships for the yard.
pub const PRESETS: [(&str, &str); 3] = [
    (
        "SCOUT",
        "BRIDGE 0 0 0 0
HALLWAY 0 0 1 0
REACTOR 0 0 2 0
AIRLOCK 1 0 2 3
ENGINE 0 0 3 0",
    ),
    (
        "RING RUNNER",
        "BRIDGE 0 0 0 0
CROSS 0 0 1 0
CORNER -1 0 1 3
CORNER 1 0 1 2
HALLWAY -1 0 2 0
HALLWAY 1 0 2 0
CORNER -1 0 3 0
CORNER 1 0 3 1
REACTOR 0 0 2 0
CROSS 0 0 3 0
BATTERY 0 0 4 0
ENGINE 0 0 5 0",
    ),
    (
        "GUNSHIP",
        "BRIDGE 0 0 0 0
HUB 0 0 1 0
RAILGUN 1 0 1 3
RAILGUN -1 0 1 1
CUPOLA 0 1 2 2
LIFT 0 1 1 0
REACTOR 0 0 2 0
GALLERY 0 0 3 0
CROSS 0 0 5 0
REACTOR -1 0 5 1
BATTERY 1 0 5 1
ENGINE 0 0 6 0",
    ),
];
