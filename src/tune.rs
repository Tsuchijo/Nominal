//! The numbers in balance.toml. Everyone plays with those that the game was built
//! with. Only on the gun range can they change while it runs, and nobody else is
//! there: both computers of a shared game have to agree on all of them.
use std::sync::{
    atomic::{AtomicU32, Ordering::Relaxed},
    OnceLock,
};
/// The file as it was when the game was built.
pub const BUILT: &str = include_str!("../balance.toml");
/// One of the numbers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Num(usize);
macro_rules! numbers {
    ($($id:ident = $part:literal $key:literal,)*) => {
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        enum Id { $($id),* }
        $(pub const $id: Num = Num(Id::$id as usize);)*
        const NAMES: &[(&str, &str)] = &[$(($part, $key)),*];
        const COUNT: usize = NAMES.len();
    };
}
numbers! {
    RAIL_SPEED = "railgun" "speed",
    RAIL_PUNCH = "railgun" "punch",
    RAIL_HOLE = "railgun" "hole",
    RAIL_CYCLE = "railgun" "cycle",
    RAIL_HARM = "railgun" "harm",
    RAIL_SPLINTERS = "railgun" "splinters",
    RAIL_SHOCK = "railgun" "shock",
    RAIL_SHOCK_REACH = "railgun" "shock_reach",
    CHAIN_SPEED = "chaingun" "speed",
    CHAIN_PUNCH = "chaingun" "punch",
    CHAIN_HOLE = "chaingun" "hole",
    CHAIN_CYCLE = "chaingun" "cycle",
    CHAIN_SPREAD = "chaingun" "spread",
    CHAIN_HARM = "chaingun" "harm",
    CHAIN_CHIP = "chaingun" "chip",
    CHAIN_SPLINTERS = "chaingun" "splinters",
    BEAM_REACH = "beam" "reach",
    BEAM_BURN = "beam" "burn",
    BEAM_DEPTH = "beam" "depth",
    BEAM_WIDTH = "beam" "width",
    BEAM_DWELL = "beam" "dwell",
    BEAM_SLASH = "beam" "slash",
    BEAM_SCORCH = "beam" "scorch",
    TORPEDO_SPEED = "torpedo" "speed",
    TORPEDO_PUSH = "torpedo" "push",
    TORPEDO_EJECT = "torpedo" "eject",
    TORPEDO_TURN = "torpedo" "turn",
    TORPEDO_MOTOR = "torpedo" "motor",
    TORPEDO_LIFE = "torpedo" "life",
    TORPEDO_ARM = "torpedo" "arm",
    TORPEDO_RELOAD = "torpedo" "reload",
    TORPEDO_FUSE = "torpedo" "fuse",
    TORPEDO_CRATER = "torpedo" "crater",
    TORPEDO_CRATER_DEPTH = "torpedo" "crater_depth",
    TORPEDO_FRAGMENTS = "torpedo" "fragments",
    TORPEDO_FRAGMENT_HARM = "torpedo" "fragment_harm",
    TORPEDO_FRAGMENT_HOLE = "torpedo" "fragment_hole",
    TORPEDO_FRAGMENT_DEPTH = "torpedo" "fragment_depth",
    TORPEDO_SHOCK = "torpedo" "shock",
    TORPEDO_SHOCK_REACH = "torpedo" "shock_reach",
    AUTO_SPEED = "autocannon" "speed",
    AUTO_CYCLE = "autocannon" "cycle",
    AUTO_SPREAD = "autocannon" "spread",
    AUTO_DISH = "autocannon" "dish",
    AUTO_DISH_DEPTH = "autocannon" "dish_depth",
    AUTO_HOLE = "autocannon" "hole",
    AUTO_HOLE_DEPTH = "autocannon" "hole_depth",
    AUTO_GEAR_HOLE = "autocannon" "gear_hole",
    AUTO_GEAR_DEPTH = "autocannon" "gear_depth",
    AUTO_HARM = "autocannon" "harm",
    AUTO_SPLINTERS = "autocannon" "splinters",
    AUTO_SHOCK = "autocannon" "shock",
    AUTO_SHOCK_REACH = "autocannon" "shock_reach",
    HEAVY_SPEED = "artillery" "speed",
    HEAVY_CYCLE = "artillery" "cycle",
    HEAVY_ARM = "artillery" "arm",
    HEAVY_LIFE = "artillery" "life",
    HEAVY_FUSE = "artillery" "fuse",
    HEAVY_FRAGMENTS = "artillery" "fragments",
    HEAVY_FRAGMENT_HARM = "artillery" "fragment_harm",
    HEAVY_FRAGMENT_HOLE = "artillery" "fragment_hole",
    HEAVY_FRAGMENT_DEPTH = "artillery" "fragment_depth",
    HEAVY_SHOCK = "artillery" "shock",
    HEAVY_SHOCK_REACH = "artillery" "shock_reach",
    HEAVY_GUARD_RANGE = "artillery" "guard_range",
    HEAVY_GUARD_SHARE = "artillery" "guard_share",
    PULSE_REACH = "pulse_laser" "reach",
    PULSE_CYCLE = "pulse_laser" "cycle",
    PULSE_TIME = "pulse_laser" "time",
    PULSE_WIDTH = "pulse_laser" "width",
    PULSE_DEPTH = "pulse_laser" "depth",
    PULSE_CLOUD = "pulse_laser" "cloud",
    PULSE_CLOUD_GEAR = "pulse_laser" "cloud_gear",
    PULSE_HARM = "pulse_laser" "harm",
    BURST_SPEED = "burst_railgun" "speed",
    BURST_VOLLEY = "burst_railgun" "volley",
    BURST_GAP = "burst_railgun" "gap",
    BURST_CYCLE = "burst_railgun" "cycle",
    BURST_SPREAD = "burst_railgun" "spread",
    BURST_PUNCH = "burst_railgun" "punch",
    BURST_HOLE = "burst_railgun" "hole",
    FRAG_SPEED = "frag_cannon" "speed",
    FRAG_CYCLE = "frag_cannon" "cycle",
    FRAG_LIFE = "frag_cannon" "life",
    FRAG_CORE = "frag_cannon" "core",
    FRAG_CORE_SPREAD = "frag_cannon" "core_spread",
    FRAG_HALO = "frag_cannon" "halo",
    FRAG_HALO_SPREAD = "frag_cannon" "halo_spread",
    FRAG_HOLE = "frag_cannon" "hole",
    FRAG_DEPTH = "frag_cannon" "depth",
    FRAG_HARM = "frag_cannon" "harm",
    FRAG_SWATH = "frag_cannon" "swath",
    GUARD_RANGE = "point_defense" "range",
    GUARD_SWING = "point_defense" "swing",
    GUARD_SETTLE = "point_defense" "settle",
    GUARD_LOCK_ON = "point_defense" "lock_on",
    GUARD_SHARED = "point_defense" "shared",
    GUARD_QUICKEST = "point_defense" "quickest",
    GUARD_NOTICE = "point_defense" "notice",
    GUARD_DODGE = "point_defense" "dodge",
    GUARD_CYCLE = "point_defense" "cycle",
    GUARD_SPREAD = "point_defense" "spread",
    GUARD_SPEED = "point_defense" "speed",
    GUARD_NEAR = "point_defense" "near",
    PISTOL_HARM = "pistol" "harm",
    PISTOL_PELLETS = "pistol" "pellets",
    PISTOL_CLIP = "pistol" "clip",
    PISTOL_MOST = "pistol" "most",
    PISTOL_CYCLE = "pistol" "cycle",
    PISTOL_RELOAD = "pistol" "reload",
    PISTOL_SPREAD = "pistol" "spread",
    PISTOL_SPEED = "pistol" "speed",
    PISTOL_LIFE = "pistol" "life",
    PISTOL_KICK = "pistol" "kick",
    SHOTGUN_HARM = "shotgun" "harm",
    SHOTGUN_PELLETS = "shotgun" "pellets",
    SHOTGUN_CLIP = "shotgun" "clip",
    SHOTGUN_MOST = "shotgun" "most",
    SHOTGUN_CYCLE = "shotgun" "cycle",
    SHOTGUN_RELOAD = "shotgun" "reload",
    SHOTGUN_SPREAD = "shotgun" "spread",
    SHOTGUN_SPEED = "shotgun" "speed",
    SHOTGUN_LIFE = "shotgun" "life",
    SHOTGUN_KICK = "shotgun" "kick",
    CHARGE_FUSE = "charge" "fuse",
    CHARGE_HOLE = "charge" "hole",
    CHARGE_DEPTH = "charge" "depth",
    CHARGE_SHOCK = "charge" "shock",
    CHARGE_SHOCK_REACH = "charge" "shock_reach",
    CHARGE_SHOCK_INSIDE = "charge" "shock_inside",
    CHARGE_SPLINTERS = "charge" "splinters",
    LASER_REACH = "laser" "reach",
    LASER_DEPTH = "laser" "depth",
    SAW_REACH = "saw" "reach",
    SAW_TIME = "saw" "time",
    JETS_FORCE = "gear" "jets_force",
    JETS_SPEED = "gear" "jets_speed",
    EXO_FORCE = "gear" "exo_force",
    DRILL_REACH = "drill" "reach",
    DRILL_TIME = "drill" "time",
    DRILL_METAL = "drill" "metal",
    DRILL_ICE = "drill" "ice",
    DRILL_RADIUS = "drill" "radius",
    DRILL_CHUNK = "drill" "chunk",
    ICE_PLATE = "ice" "plate",
    ICE_GRAIN = "ice" "grain",
    ICE_SPEED = "ice" "speed",
    ICE_BLOW = "ice" "blow",
    ICE_JOLT = "ice" "jolt",
    ICE_DRILL = "ice" "drill",
    ICE_SMASH = "ice" "smash",
    ICE_LEAST = "ice" "least",
    ICE_MOST = "ice" "most",
    BREAKER_REACH = "breaker" "reach",
    BREAKER_BEAT = "breaker" "beat",
    BREAKER_POWER = "breaker" "power",
    BLAST_POWER = "blast" "power",
    BLAST_HOLE = "blast" "hole",
    BLAST_PUSH = "blast" "push",
    RAM_LEAST = "ram" "least",
    RAM_BITE = "ram" "bite",
    RAM_GRIT = "ram" "grit",
    RAM_CRUSH = "ram" "crush",
    RAM_SHOCK = "ram" "shock",
    RAM_SHOCK_REACH = "ram" "shock_reach",
    RAM_CRACK = "ram" "crack",
    COLLECT_FORCE = "collector" "force",
    SPRAY_TIME = "extinguisher" "time",
    SPRAY_REACH = "extinguisher" "reach",
    SPRAY_WIDTH = "extinguisher" "width",
    SPRAY_THROUGH = "extinguisher" "through",
    SPRAY_STRENGTH = "extinguisher" "strength",
    SPRAY_PUSH = "extinguisher" "push",
    REPAIR_RATE = "repair" "rate",
    REPAIR_WIRING = "repair" "wiring",
    REPAIR_REACH = "repair" "reach",
    FOAM_RATE = "foam" "rate",
    FOAM_SWELL = "foam" "swell",
    FOAM_SPEED = "foam" "speed",
    FOAM_SPREAD = "foam" "spread",
    COOK_SHOCK = "cookoff" "shock",
    COOK_SHOCK_REACH = "cookoff" "shock_reach",
    COOK_HOLE = "cookoff" "hole",
    COOK_SPLINTERS = "cookoff" "splinters",
    COOK_FIRES = "cookoff" "fires",
    COOK_BLAZE = "cookoff" "blaze",
    COOK_REACH = "cookoff" "reach",
    HULL_LAYER = "hull" "layer",
    HULL_RUIN = "hull" "ruin",
    HULL_CRACKS = "hull" "cracks",
    HULL_SPARK = "hull" "spark",
    HULL_SCRATCH = "hull" "scratch",
    SPLINTER_HARM = "hull" "splinter_harm",
    SPLINTER_SPEED = "hull" "splinter_speed",
    SPLINTER_LIFE = "hull" "splinter_life",
    RUN_START = "journey" "start",
    RUN_TOLL = "journey" "toll",
    RUN_STEP = "journey" "step",
    RUN_JUMP = "journey" "jump",
    RUN_FUEL = "journey" "fuel",
    RUN_EMERGENCY = "journey" "emergency",
    RUN_TRADE = "journey" "trade",
    RUN_REPAIR = "journey" "repair",
    RUN_FITTING = "journey" "fitting",
    PEOPLE_HEAD = "people" "head",
    PEOPLE_ARMOR = "people" "armor",
    PEOPLE_HELMET = "people" "helmet",
    PEOPLE_CRIPPLED = "people" "crippled",
    PEOPLE_BLEED = "people" "bleed",
    PEOPLE_CLOT = "people" "clot",
    PEOPLE_STUMP = "people" "stump",
    SURGEON_RATE = "people" "surgeon",
    PEOPLE_EXPOSURE = "people" "exposure",
    PEOPLE_FLAME = "people" "flame",
    PEOPLE_INSULATED = "people" "insulated",
    PEOPLE_BLAST_SUITED = "people" "blast_suited",
    PEOPLE_MUFFLED = "people" "muffled",
    PEOPLE_CORPSE = "people" "corpse",
}
/// What the file says about one of them.
struct Entry {
    value: f32,
    /// Written without a point, so it has to stay a whole number.
    whole: bool,
    note: &'static str,
}
static ENTRIES: OnceLock<Vec<Entry>> = OnceLock::new();
static NOW: OnceLock<[AtomicU32; COUNT]> = OnceLock::new();
fn entries() -> &'static [Entry] {
    ENTRIES.get_or_init(|| {
        let all: Vec<_> = lines(BUILT).collect();
        let one = |(part, key): &(&str, &str)| {
            let l = all.iter().find(|l| (l.part, l.key) == (*part, *key));
            let l = l.unwrap_or_else(|| panic!("balance.toml has no {part} {key}"));
            let value = l.value.parse().ok().filter(|v: &f32| v.is_finite() && *v > 0.);
            Entry {
                value: value.unwrap_or_else(|| panic!("balance.toml: {part} {key} has to be above 0")),
                whole: !l.value.contains('.'),
                note: l.note,
            }
        };
        NAMES.iter().map(one).collect()
    })
}
fn now() -> &'static [AtomicU32; COUNT] {
    NOW.get_or_init(|| std::array::from_fn(|i| AtomicU32::new(entries()[i].value.to_bits())))
}
impl Num {
    pub fn get(self) -> f32 {
        f32::from_bits(now()[self.0].load(Relaxed))
    }
    /// For those that count things.
    pub fn count(self) -> usize {
        self.get() as usize
    }
    pub fn part(self) -> &'static str {
        NAMES[self.0].0
    }
    pub fn key(self) -> &'static str {
        NAMES[self.0].1
    }
    /// What it means.
    pub fn note(self) -> &'static str {
        entries()[self.0].note
    }
    /// What the game was built with.
    pub fn built(self) -> f32 {
        entries()[self.0].value
    }
    /// Only for the gun range. It stays above 0, and whole if it has to be.
    pub(crate) fn set(self, v: f32) {
        let e = &entries()[self.0];
        if !v.is_finite() {
            return;
        }
        let least = if e.whole { 1. } else { e.value * 0.02 };
        let v = if e.whole { v.round() } else { v };
        // Far more than this only stalls the game.
        let v = v.clamp(least, e.value * 20.);
        now()[self.0].store(v.to_bits(), Relaxed);
    }
    /// One press up or down is about a twentieth of it.
    pub(crate) fn nudge(self, by: f32) {
        self.set(nudged(self.get(), self.built(), entries()[self.0].whole, by));
    }
    pub fn text(self) -> String {
        written(self.get(), entries()[self.0].whole)
    }
}
/// A round step for a number about as large as `size`.
fn step(size: f32) -> f32 {
    let rough = size.abs().max(1e-6) * 0.05;
    let ten = 10f32.powf(rough.log10().floor());
    let lead = rough / ten;
    ten * if lead < 1.5 {
        1.
    } else if lead < 3.5 {
        2.
    } else if lead < 7.5 {
        5.
    } else {
        10.
    }
}
pub(crate) fn nudged(v: f32, size: f32, whole: bool, by: f32) -> f32 {
    let step = if whole { step(size).max(1.) } else { step(size) };
    v + step * by
}
/// As short as it can be without losing anything that matters.
pub(crate) fn written(v: f32, whole: bool) -> String {
    if whole {
        return format!("{}", v.round() as i64);
    }
    let places = (4 - v.abs().max(1e-6).log10().floor() as i32).clamp(1, 9) as usize;
    let text = format!("{v:.places$}");
    let text = text.trim_end_matches('0');
    if text.ends_with('.') {
        format!("{text}0")
    } else {
        text.to_owned()
    }
}
/// All the numbers of one part of the file, in order.
pub fn part(name: &str) -> impl Iterator<Item = Num> + '_ {
    (0..COUNT).map(Num).filter(move |n| n.part() == name)
}
/// Back to what the game was built with.
pub fn reset() {
    (0..COUNT).map(Num).for_each(|n| n.set(n.built()));
}
/// A line of the file that has a number on it.
struct Line<'a> {
    part: &'a str,
    key: &'a str,
    value: &'a str,
    note: &'a str,
}
fn lines(text: &str) -> impl Iterator<Item = Line<'_>> {
    let mut part = "";
    text.lines().filter_map(move |l| read(l, &mut part))
}
fn read<'a>(line: &'a str, part: &mut &'a str) -> Option<Line<'a>> {
    let (body, note) = line.split_once('#').unwrap_or((line, ""));
    let body = body.trim();
    if let Some(name) = body.strip_prefix('[').and_then(|b| b.strip_suffix(']')) {
        *part = name.trim();
        return None;
    }
    let (key, value) = body.split_once('=')?;
    Some(Line {
        part,
        key: key.trim(),
        value: value.trim(),
        note: note.trim(),
    })
}
/// Take over the numbers of a file like balance.toml. Returns what is wrong with it,
/// which is left as it was.
pub(crate) fn load(text: &str) -> Vec<String> {
    let mut faults = Vec::new();
    for l in lines(text) {
        let n = NAMES.iter().position(|n| *n == (l.part, l.key));
        match (n, l.value.parse::<f32>()) {
            (Some(n), Ok(v)) if v.is_finite() && v > 0. => Num(n).set(v),
            _ => faults.push(format!("{} {} = {}", l.part, l.key, l.value)),
        }
    }
    faults
}
/// The same file with the numbers there are now. Everything else in it stays.
pub fn store(text: &str) -> String {
    let mut part = "";
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let l = read(line, &mut part);
        let n = l.as_ref().and_then(|l| NAMES.iter().position(|n| *n == (l.part, l.key)));
        match (l, n.map(Num)) {
            (Some(l), Some(n)) if l.value.parse() != Ok(n.get()) => {
                let (body, note) = match line.find('#') {
                    Some(at) => line.split_at(at),
                    None => (line, ""),
                };
                let new = format!("{} = {}", l.key, n.text());
                let wide = body.len().max(new.len() + 1);
                out += format!("{new:wide$}{note}").trim_end();
            }
            _ => out += line,
        }
        out.push('\n');
    }
    out
}
