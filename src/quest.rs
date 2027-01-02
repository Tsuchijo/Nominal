//! Encounters and quests as data. Every file in scenarios/ is one of them: the
//! ships it needs, who is aboard, what they say, and what happens when. This file
//! reads and checks them. story.rs plays them. scenarios/README.md explains the
//! format to whoever writes one.
use crate::{encounter::SHIPS as MOST, parts::Design};
use serde::Deserialize;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::OnceLock,
};
include!(concat!(env!("OUT_DIR"), "/scenarios.rs"));
/// The most answers there is room for, and the most letters of text and answer.
/// Answers that show at once. A talk can have twice as many, if it has conditions for them.
pub const ANSWERS: usize = 4;
pub const TEXT: usize = 270;
pub const REPLY: usize = 56;
const TITLE: usize = 28;
const TASK: usize = 84;
/// What spoils it, and how it ends.
const FAILS: usize = 44;
const ENDING: usize = 210;
const MARK: usize = 32;
const SUMMARY: usize = 116;
const BRIEF: usize = 30;
const FACTION: usize = 14;
/// The most people who can go across at once, and the most aboard one ship.
pub const PARTY: usize = 4;
const HANDS: usize = 12;
/// Metres that ships in one place have to be apart when they are put there.
const CLEAR: f32 = 45.;
/// Where people are who are not aboard a ship of the scenario.
pub const STATION: &str = "station";
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// Stops the crew on their way to somewhere else.
    Ambush,
    /// Comes in over the radio.
    Signal,
    /// Somebody picks up an item that was aboard an enemy ship.
    Item,
    /// Goes on all the time, and is not on the task board. For people who are
    /// always at the station.
    Always,
    /// Only another scenario begins it.
    Manual,
    /// Hangs on the board of a station with the other contracts.
    Board,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Start {
    pub kind: Kind,
    /// From 0 to 1, for each trip, or for each ship that may carry the item.
    #[serde(default = "sure")]
    pub chance: f32,
    /// Trips that the crew has to have made first.
    #[serde(default)]
    pub after: u32,
    /// Whether it can come up again once it is over.
    #[serde(default)]
    pub repeat: bool,
    pub item: Option<String>,
    /// Which ships carry the item.
    #[serde(default)]
    pub ships: Vec<String>,
    /// What it takes, for the board of a station.
    #[serde(default)]
    pub brief: String,
    /// The scenario that has to be won before this one is on the board.
    pub needs: Option<String>,
    /// Who it is for, as the board names them. Nobody in particular if it is empty.
    #[serde(default)]
    pub faction: String,
}
fn sure() -> f32 {
    1.
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    Running,
    /// No power and no drive, but whole and full of air.
    Disabled,
    /// Shot full of holes, and free to take apart.
    Wreck,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stance {
    /// Opens fire at once.
    Hostile,
    /// Peaceful until somebody hurts them or their ship.
    #[default]
    Wary,
    /// Never fights.
    Friendly,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Skill {
    #[default]
    Regular,
    Veteran,
}
/// What asteroids are made of, and what can be asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stuff {
    Rock,
    Metal,
    Ice,
    Gold,
}
impl Stuff {
    /// Its number among the ores. None for rock.
    pub fn ore(self) -> Option<usize> {
        use crate::asteroid::{GOLD, ICE, METAL};
        match self {
            Self::Rock => None,
            Self::Metal => Some(METAL),
            Self::Ice => Some(ICE),
            Self::Gold => Some(GOLD),
        }
    }
}
/// An asteroid that is at a site.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rock {
    pub of: Stuff,
    /// Radius in cells, more or less. One of 60 is about six metres across.
    pub size: f32,
    /// Metres from where the crew arrives. That of the site if it is left out.
    pub at: Option<[f32; 3]>,
    /// One lump of something else, hidden deep inside, and the tonnes of it.
    pub heart: Option<Load>,
}
/// So many tonnes of something.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Load {
    pub of: Stuff,
    pub t: f32,
}
/// Fuel in the tanks of a ship.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tanks {
    #[serde(default)]
    pub ship: Who,
    pub t: f32,
}
/// A ship or a place that the crew comes to. There can be several in one place.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Site {
    pub id: String,
    pub name: String,
    /// A file in ships/, without its ending. Without a ship, the place is the first of its
    /// asteroids.
    #[serde(default)]
    pub ship: String,
    /// Asteroids around it.
    #[serde(default)]
    pub rocks: Vec<Rock>,
    #[serde(default)]
    pub state: State,
    /// There is no fuel in its tanks. Everything but its engines works all the same.
    #[serde(default)]
    pub dry: bool,
    #[serde(default)]
    pub side: Stance,
    #[serde(default)]
    pub crew: usize,
    #[serde(default)]
    pub skill: Skill,
    /// Other sites that are in the same place.
    #[serde(default)]
    pub with: Vec<String>,
    /// Ships of one team stand up for each other when one of them is attacked.
    #[serde(default)]
    pub team: String,
    /// Metres from where the crew's ship arrives, or from where it is if this one
    /// comes later. The crew looks along -z.
    #[serde(default = "post")]
    pub at: [f32; 3],
    /// Degrees that it is turned to the left.
    #[serde(default)]
    pub turn: f32,
    /// Built into an asteroid. It stays where it is, and nothing gets through the
    /// rock.
    #[serde(default)]
    pub rock: bool,
    /// The tunnel to its airlock has caved in, and somebody has to dig their way in.
    #[serde(default)]
    pub buried: bool,
    /// Cubes of gold in its racks, and other things that are aboard.
    #[serde(default)]
    pub gold: usize,
    #[serde(default)]
    pub items: Vec<String>,
    /// Paid as soon as its crew is beaten.
    #[serde(default)]
    pub bounty: f32,
}
fn post() -> [f32; 3] {
    [40., 8., -220.]
}
/// Somebody with a name.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    pub id: String,
    pub name: String,
    /// The site whose crew they belong to, or "station".
    pub at: String,
    /// Name of the room they are in. Anywhere if it is left out.
    pub room: Option<String>,
    /// Only there during these stages.
    #[serde(default)]
    pub stages: Vec<String>,
    /// What they say when spoken to: the first of these that applies.
    #[serde(default)]
    pub talk: Vec<String>,
}
/// Something that somebody says, over the radio or face to face.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Talk {
    pub id: String,
    /// A person, or any other name.
    pub who: String,
    pub text: String,
    #[serde(default, rename = "if")]
    pub given: Vec<Cond>,
    /// What happens as soon as it is said.
    #[serde(default, rename = "do")]
    pub acts: Vec<Act>,
    #[serde(default, rename = "option")]
    pub options: Vec<Reply>,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reply {
    pub text: String,
    /// What they say to that. Without it the talk is over.
    pub to: Option<String>,
    #[serde(default, rename = "if")]
    pub given: Vec<Cond>,
    #[serde(default, rename = "do")]
    pub acts: Vec<Act>,
}
/// One step of a scenario. It begins with the first.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub id: String,
    /// What there is to do, for the task board.
    pub task: String,
    /// Where it goes on, which the map marks: a site, or "station" for any of them.
    pub go: Option<String>,
    /// What the map calls that site, from this stage on.
    pub mark: Option<String>,
    /// What it takes, which everybody sees while they get it: `ore`, `piece` or `fuel`.
    pub need: Option<Cond>,
    /// Seconds that there are for it, for the clock. A rule has to do the rest.
    pub limit: Option<f32>,
    /// How to spoil it, after the words "fails if".
    pub fails: Option<String>,
}
/// Something that happens by itself, once each time one of its stages begins.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// In any stage if it is left out.
    #[serde(default)]
    pub stage: Vec<String>,
    /// All of these have to hold.
    #[serde(default)]
    pub when: Vec<Cond>,
    #[serde(rename = "do")]
    pub acts: Vec<Act>,
}
/// Which ship something is about: the name of its site, or empty for all of those of
/// the scenario that are here.
pub type Who = String;
/// How far, and to which ship. The crew's own is one end of it.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Range {
    Any(f32),
    To { ship: Who, m: f32 },
}
impl Range {
    pub fn parts(&self) -> (&str, f32) {
        match self {
            Range::Any(m) => ("", *m),
            Range::To { ship, m } => (ship, *m),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case", remote = "Self")]
pub enum Cond {
    /// The crew's ship is where this site is.
    At(String),
    /// It is in its berth at the station.
    Docked,
    /// None of the guns on the crew's ship has power.
    Disarmed,
    /// Seconds since the stage began, not counting trips.
    After(f32),
    /// Metres to the nearest of the ships, at most or at least.
    Near(Range),
    Far(Range),
    Flag(String),
    /// Somebody of the crew has hurt them or their ship while it was peaceful.
    Attacked(Who),
    /// Nobody there can fight any more. Without a name, none of all who fought.
    Beaten(Who),
    /// The ship has flown away.
    Gone(String),
    /// A call has gone unanswered for so many seconds.
    Unanswered(f32),
    /// Those sent across are aboard the crew's ship, are back home, or are dead.
    Boarded(Who),
    Returned(Who),
    Lost(Who),
    /// Passengers are aboard the crew's ship.
    Riding,
    /// Somebody of the crew is aboard the ship.
    Aboard(Who),
    /// Somebody of the crew holds this item.
    Holding(String),
    /// Somebody with a name is dead.
    Dead(String),
    /// Something has been said.
    Heard(String),
    /// Their ship makes for the ring that leads away.
    Running,
    /// The crew leaves the place it is at.
    Leaving,
    /// So much of an ore is aboard the crew's ship, or lies in the bay of a station: all of
    /// it together, or in one piece.
    Ore(Load),
    Piece(Load),
    /// The tanks of a ship here hold at least so many tonnes.
    Fuel(Tanks),
    /// Another scenario has been won, or is going on.
    Done(String),
    Active(String),
    /// The crew has been cleared for a module or an item.
    Unlocked(String),
    Not(Box<Cond>),
    Any(Vec<Cond>),
}
/// Words that may stand alone, and are then about every ship.
const OPEN: [&str; 11] = [
    "attacked", "beaten", "boarded", "returned", "lost", "aboard", "hostile", "calm",
    "approach", "hold", "leave",
];
/// Read a word such as "beaten", or a table such as { beaten = "escort" }.
macro_rules! word_or_table {
    ($kind:ty, $what:expr) => {
        impl<'de> Deserialize<'de> for $kind {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                use serde::de::{self, value};
                struct Read;
                impl<'de> de::Visitor<'de> for Read {
                    type Value = $kind;
                    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                        f.write_str($what)
                    }
                    fn visit_str<E: de::Error>(self, word: &str) -> Result<$kind, E> {
                        if OPEN.contains(&word) {
                            let all = std::iter::once((word, ""));
                            let table = value::MapDeserializer::<_, E>::new(all);
                            return <$kind>::deserialize(value::MapAccessDeserializer::new(table));
                        }
                        <$kind>::deserialize(value::StrDeserializer::new(word))
                    }
                    fn visit_map<A: de::MapAccess<'de>>(self, m: A) -> Result<$kind, A::Error> {
                        <$kind>::deserialize(value::MapAccessDeserializer::new(m))
                    }
                }
                d.deserialize_any(Read)
            }
        }
    };
}
word_or_table!(Cond, "a condition");
word_or_table!(Act, "an effect");
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Boarding {
    pub crew: usize,
    /// How often they go. Each of them takes one thing every time.
    #[serde(default = "once")]
    pub trips: u32,
    /// Where they come from. The first ship here if it is left out.
    #[serde(default)]
    pub ship: Who,
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(untagged)]
pub enum Ride {
    Any(usize),
    From { ship: Who, crew: usize },
}
impl Ride {
    pub fn parts(&self) -> (&str, usize) {
        match self {
            Ride::Any(n) => ("", *n),
            Ride::From { ship, crew } => (ship, *crew),
        }
    }
}
fn once() -> u32 {
    1
}
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case", remote = "Self")]
pub enum Act {
    Stage(String),
    Flag(String),
    Unflag(String),
    /// Begin to talk over the radio, or stop.
    Call(String),
    HangUp,
    /// Show a line in every visor.
    Notice(String),
    /// A ship attacks, or stops. Friendly ones never do.
    Hostile(Who),
    Calm(Who),
    /// People come across from a ship here to take things, or, if they are at
    /// war with the crew, to fight.
    Board(Boarding),
    /// So many people come across and stay as passengers. They leave the ship again
    /// with `disembark`.
    Ride(Ride),
    Disembark,
    /// A ship comes close, stays where it is, or flies away for good.
    Approach(Who),
    Hold(Who),
    Leave(Who),
    /// Another ship takes the place of the first one here, which breaks up.
    Arrive(String),
    /// One more ship comes, and all the others stay.
    Join(String),
    Pay(f32),
    Fine(f32),
    Give(String),
    Take(String),
    /// Take so much of an ore from the crew, the largest pieces first.
    HandIn(Load),
    /// Clear the crew for a module or an item that is `locked`.
    Unlock(String),
    /// Begin another scenario.
    Start(String),
    /// It is over, one way or the other.
    Win(String),
    Fail(String),
}
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quest {
    /// Name of its file.
    #[serde(skip)]
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    /// For whoever works on it. The game does not use this.
    #[serde(default)]
    pub notes: String,
    pub start: Start,
    #[serde(default, rename = "site")]
    pub sites: Vec<Site>,
    #[serde(default, rename = "person")]
    pub people: Vec<Person>,
    #[serde(default, rename = "stage")]
    pub stages: Vec<Stage>,
    #[serde(default, rename = "talk")]
    pub talks: Vec<Talk>,
    #[serde(default, rename = "rule")]
    pub rules: Vec<Rule>,
}
/// The screens only have capital letters and no typographer's marks.
fn plain(s: &mut String) {
    let swap = |c: char| match c {
        '\u{2018}' | '\u{2019}' => "'".into(),
        '\u{201c}' | '\u{201d}' => "\"".into(),
        '\u{2013}' | '\u{2014}' => "-".into(),
        '\u{2026}' => "...".into(),
        '\n' | '\t' => " ".into(),
        c => c.to_ascii_uppercase().to_string(),
    };
    let text: String = s.chars().map(swap).collect();
    *s = text.split_whitespace().collect::<Vec<_>>().join(" ");
}
impl Quest {
    pub fn stage(&self, id: &str) -> Option<usize> {
        self.stages.iter().position(|s| s.id == id)
    }
    /// What the map calls the place where a stage goes on.
    pub fn mark(&self, stage: usize) -> &str {
        let go = &self.stages[stage].go;
        let same = self.stages[..=stage].iter().rev().filter(|s| s.go == *go);
        same.filter_map(|s| s.mark.as_ref()).next().unwrap_or(&self.title)
    }
    /// The most that it pays, in credits.
    pub fn pays(&self) -> f32 {
        acts(self).map(|a| if let Act::Pay(n) = a { *n } else { 0. }).fold(0., f32::max)
    }
    pub fn site(&self, id: &str) -> Option<usize> {
        self.sites.iter().position(|s| s.id == id)
    }
    pub fn talk(&self, id: &str) -> Option<usize> {
        self.talks.iter().position(|t| t.id == id)
    }
    /// The name to put above what somebody says.
    pub fn speaker<'a>(&'a self, who: &'a str) -> &'a str {
        let known = self.people.iter().find(|p| p.id == who);
        known.map_or(who, |p| &p.name)
    }
    /// Read one from the text of its file.
    pub fn read(id: &str, text: &str) -> Result<Self, String> {
        let mut q: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        q.id = id.to_owned();
        plain(&mut q.title);
        plain(&mut q.summary);
        plain(&mut q.start.brief);
        plain(&mut q.start.faction);
        q.sites.iter_mut().for_each(|s| plain(&mut s.name));
        q.people.iter_mut().for_each(|p| plain(&mut p.name));
        q.stages.iter_mut().for_each(|s| plain(&mut s.task));
        q.stages.iter_mut().filter_map(|s| s.mark.as_mut()).for_each(plain);
        q.stages.iter_mut().filter_map(|s| s.fails.as_mut()).for_each(plain);
        for t in &mut q.talks {
            plain(&mut t.text);
            if !q.people.iter().any(|p| p.id == t.who) {
                plain(&mut t.who);
            }
            for o in &mut t.options {
                plain(&mut o.text);
                o.acts.iter_mut().for_each(tidy);
            }
            t.acts.iter_mut().for_each(tidy);
        }
        for r in &mut q.rules {
            r.acts.iter_mut().for_each(tidy);
        }
        Ok(q)
    }
}
fn tidy(a: &mut Act) {
    if let Act::Notice(s) | Act::Win(s) | Act::Fail(s) = a {
        plain(s);
    }
}
/// Something wrong with a scenario. Only errors keep it from being played.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    pub fatal: bool,
    pub text: String,
}
struct Check<'a> {
    q: &'a Quest,
    others: &'a [String],
    faults: Vec<Fault>,
}
impl Check<'_> {
    fn error(&mut self, text: String) {
        self.faults.push(Fault { fatal: true, text });
    }
    fn warn(&mut self, text: String) {
        self.faults.push(Fault { fatal: false, text });
    }
    fn unique<'b>(&mut self, what: &str, ids: impl Iterator<Item = &'b String>) {
        let mut seen = HashSet::new();
        for id in ids {
            if id.is_empty() {
                self.error(format!("a {what} has no id"));
            } else if !seen.insert(id) {
                self.error(format!("two {what}s are called \"{id}\""));
            }
        }
    }
    fn line(&mut self, at: &str, text: &str, most: usize) {
        if let Some(c) = text.chars().find(|c| !(' '..='~').contains(c)) {
            self.error(format!("{at}: the screens have no letter \"{c}\""));
        }
        if text.is_empty() {
            self.error(format!("{at}: there is no text"));
        }
        if text.len() > most {
            let n = text.len();
            self.error(format!("{at}: {n} letters, and there is room for {most}"));
        }
    }
    fn number(&mut self, at: &str, n: f32, most: f32) {
        if !(0. ..=most).contains(&n) {
            self.error(format!("{at}: {n} is not from 0 to {most}"));
        }
    }
    fn stage(&mut self, at: &str, id: &str) {
        if self.q.stage(id).is_none() {
            self.error(format!("{at}: there is no stage \"{id}\""));
        }
    }
    fn site(&mut self, at: &str, id: &str) {
        if self.q.site(id).is_none() {
            self.error(format!("{at}: there is no site \"{id}\""));
        }
    }
    /// A ship by its site, or all of them.
    fn who(&mut self, at: &str, id: &str) {
        if !id.is_empty() {
            self.site(at, id);
        }
    }
    fn talk(&mut self, at: &str, id: &str) {
        if self.q.talk(id).is_none() {
            self.error(format!("{at}: there is no talk \"{id}\""));
        }
    }
    fn item(&mut self, at: &str, id: &str) {
        if crate::modules::item(id).is_none() {
            let text = format!("{at}: there is no item \"{id}\" in modules/items.toml");
            self.error(text);
        }
    }
    fn other(&mut self, at: &str, id: &String) {
        if !self.others.contains(id) {
            self.error(format!("{at}: there is no scenario \"{id}\""));
        }
    }
    fn load(&mut self, at: &str, l: &Load) {
        self.number(at, l.t, 500.);
        if l.of.ore().is_none() {
            self.error(format!("{at}: nobody can bring rock, only metal, ice or gold"));
        }
    }
    /// Something that is not sold to everybody.
    fn locked(&mut self, at: &str, id: &str) {
        let module = crate::modules::find(id).map(|m| m.locked.is_some());
        let item = || crate::modules::item(id).map(|i| crate::modules::catalog().items[i].locked.is_some());
        match module.or_else(item) {
            None => self.error(format!("{at}: there is no module or item \"{id}\"")),
            Some(false) => self.warn(format!("{at}: \"{id}\" is not locked, so anybody can buy it")),
            Some(true) => {}
        }
    }
    fn ship(&mut self, at: &str, id: &str) {
        match ship(id) {
            None => self.error(format!("{at}: there is no ship ships/{id}.txt")),
            Some(None) => {
                let why = ship_fault(id).unwrap_or_default();
                self.error(format!("{at}: ships/{id}.txt cannot be read: {why}"))
            }
            Some(Some(_)) => {}
        }
    }
    fn cond(&mut self, at: &str, c: &Cond) {
        match c {
            Cond::At(id) | Cond::Gone(id) => self.site(at, id),
            Cond::After(t) | Cond::Unanswered(t) => self.number(at, *t, 3600.),
            Cond::Near(r) | Cond::Far(r) => {
                let (who, m) = r.parts();
                self.who(at, who);
                self.number(at, m, 5000.);
            }
            Cond::Attacked(who)
            | Cond::Beaten(who)
            | Cond::Boarded(who)
            | Cond::Returned(who)
            | Cond::Lost(who)
            | Cond::Aboard(who) => self.who(at, who),
            Cond::Holding(id) => self.item(at, id),
            Cond::Ore(l) | Cond::Piece(l) => self.load(at, l),
            Cond::Fuel(f) => {
                self.who(at, &f.ship);
                self.number(at, f.t, 500.);
            }
            Cond::Done(id) | Cond::Active(id) => self.other(at, id),
            Cond::Unlocked(id) => self.locked(at, id),
            Cond::Heard(id) => self.talk(at, id),
            Cond::Dead(id) => {
                if !self.q.people.iter().any(|p| p.id == *id) {
                    self.error(format!("{at}: there is no person \"{id}\""));
                }
            }
            Cond::Flag(id) => {
                if !acts(self.q).any(|a| *a == Act::Flag(id.clone())) {
                    self.warn(format!("{at}: nothing ever sets the flag \"{id}\""));
                }
            }
            Cond::Not(c) => self.cond(at, c),
            Cond::Any(all) => all.iter().for_each(|c| self.cond(at, c)),
            _ => {}
        }
    }
    fn act(&mut self, at: &str, a: &Act) {
        match a {
            Act::Stage(id) => self.stage(at, id),
            Act::Call(id) => self.talk(at, id),
            Act::Arrive(id) | Act::Join(id) => self.site(at, id),
            Act::Hostile(who)
            | Act::Calm(who)
            | Act::Approach(who)
            | Act::Hold(who)
            | Act::Leave(who) => self.who(at, who),
            Act::Give(id) | Act::Take(id) => self.item(at, id),
            Act::Pay(n) | Act::Fine(n) => self.number(at, *n, 1e6),
            Act::Notice(t) => self.line(at, t, 90),
            Act::Win(t) | Act::Fail(t) => self.line(at, t, ENDING),
            Act::Start(id) => self.other(at, id),
            Act::HandIn(l) => self.load(at, l),
            Act::Unlock(id) => self.locked(at, id),
            Act::Board(b) => {
                self.who(at, &b.ship);
                if !(1..=PARTY).contains(&b.crew) || !(1..=9).contains(&b.trips) {
                    self.error(format!("{at}: 1 to {PARTY} can go, 1 to 9 times"));
                }
            }
            Act::Ride(r) => {
                let (who, n) = r.parts();
                self.who(at, who);
                if !(1..=PARTY).contains(&n) {
                    self.error(format!("{at}: 1 to {PARTY} can ride along"));
                }
            }
            _ => {}
        }
    }
    fn run(mut self) -> Vec<Fault> {
        let q = self.q;
        self.line("title", &q.title, TITLE);
        if q.start.kind != Kind::Always {
            self.line("summary", &q.summary, SUMMARY);
        }
        self.unique("site", q.sites.iter().map(|s| &s.id));
        self.unique("person", q.people.iter().map(|p| &p.id));
        self.unique("talk", q.talks.iter().map(|t| &t.id));
        self.unique("stage", q.stages.iter().map(|s| &s.id));
        let s = &q.start;
        self.number("start.chance", s.chance, 1.);
        match (&s.item, s.kind) {
            (Some(i), Kind::Item) => self.item("start.item", i),
            (None, Kind::Item) => self.error("start: which item begins it?".into()),
            (Some(_), _) => self.warn("start.item is only for kind = \"item\"".into()),
            _ => {}
        }
        if s.kind == Kind::Item && s.ships.is_empty() {
            self.warn("start.ships is empty, so nobody carries the item".into());
        }
        for id in &s.ships {
            self.ship("start.ships", id);
        }
        if s.kind == Kind::Board {
            self.line("start.brief", &s.brief, BRIEF);
            if !s.faction.is_empty() {
                self.line("start.faction", &s.faction, FACTION);
            }
            if q.pays() <= 0. {
                self.warn("it is on the board, but nothing in it pays".into());
            }
        } else if !s.brief.is_empty() || !s.faction.is_empty() || s.needs.is_some() {
            self.warn("start.brief, start.faction and start.needs are only for kind = \"board\"".into());
        }
        if let Some(id) = &s.needs {
            self.other("start.needs", id);
        }
        if q.stages.is_empty() {
            self.error("there has to be at least one [[stage]]".into());
        }
        let go = q.stages.first().and_then(|s| s.go.as_ref());
        if s.kind == Kind::Ambush && go.is_none_or(|g| g == STATION) {
            self.error("the first stage of an ambush needs go = the site it is at".into());
        }
        for s in &q.sites {
            let at = format!("site \"{}\"", s.id);
            if s.id == STATION {
                self.error(format!("{at}: that name is taken"));
            }
            self.line(&at, &s.name, 20);
            if !s.ship.is_empty() {
                self.ship(&at, &s.ship);
            } else if s.rocks.is_empty() {
                self.error(format!("{at}: there has to be a ship or one of its rocks"));
            } else if s.crew > 0 || s.rock || s.gold > 0 || !s.items.is_empty() {
                self.error(format!("{at}: without a ship, nobody and nothing can be aboard"));
            }
            if s.buried && !s.rock {
                self.error(format!("{at}: only a place in rock = true can be buried"));
            }
            for r in &s.rocks {
                if !(10. ..=105.).contains(&r.size) {
                    self.error(format!("{at}: an asteroid is from 10 to 105 cells in size"));
                }
                if let Some(h) = &r.heart {
                    // A ball of it has to fit in with plenty around it.
                    let ball = (h.t * crate::systems::DENSITY * 0.24).cbrt();
                    if h.t <= 0. || ball > r.size * 0.5 {
                        self.error(format!("{at}: {} t do not fit inside an asteroid of that size", h.t));
                    }
                }
            }
            if s.crew > HANDS {
                self.error(format!("{at}: at most {HANDS} people can be aboard"));
            }
            if s.gold > 27 || s.items.len() > 20 {
                self.error(format!("{at}: too much for its racks"));
            }
            for i in &s.items {
                self.item(&at, i);
            }
            let far = glam::Vec3::from(s.at).length();
            if !(30. ..=1500.).contains(&far) && !s.rock || !(45. ..=1500.).contains(&far) && s.rock
            {
                self.error(format!("{at}: {far:.0} m away is too close or too far"));
            }
            if let Some(d) = ship(&s.ship).flatten().filter(|_| s.crew > 0) {
                let lock = |p: &crate::parts::Part| p.module.id == "AIRLOCK";
                if !d.parts.iter().any(lock) {
                    let text = "no AIRLOCK, so nobody can go across in a suit";
                    self.warn(format!("{at}: ships/{}.txt has {text}", s.ship));
                }
                if d.attached().contains(&false) {
                    self.warn(format!("{at}: ships/{}.txt has loose parts", s.ship));
                }
            }
            self.company(&at, s);
            let with = |id: &String| q.site(id).map(|k| &q.sites[k]);
            let near = std::iter::once(s).chain(s.with.iter().filter_map(with));
            // The first asteroid of a site without a ship is that site itself.
            let count = |s: &Site| s.rocks.len() + !s.ship.is_empty() as usize;
            if near.map(count).sum::<usize>() >= MOST {
                self.error(format!("{at}: at most {} ships and asteroids can be in one place", MOST - 1));
            }
            for r in s.rocks.iter().skip(s.ship.is_empty() as usize) {
                let off = glam::Vec3::from(r.at.unwrap_or(s.at)) - glam::Vec3::from(s.at);
                if off.length() < 12. + r.size * 0.05 {
                    self.error(format!("{at}: one of its rocks is too close to it. Give it an at"));
                }
            }
            if s.side == Stance::Hostile && s.crew == 0 && s.state != State::Wreck {
                self.warn(format!("{at}: it is hostile, but nobody is aboard"));
            }
        }
        for p in &q.people {
            let at = format!("person \"{}\"", p.id);
            self.line(&at, &p.name, 24);
            if p.at != STATION {
                self.site(&at, &p.at);
            }
            p.stages.iter().for_each(|s| self.stage(&at, s));
            p.talk.iter().for_each(|t| self.talk(&at, t));
        }
        for s in &q.sites {
            let named = q.people.iter().filter(|p| p.at == s.id).count();
            if named > s.crew {
                self.error(format!(
                    "site \"{}\": {named} people with names, but only {} aboard",
                    s.id, s.crew
                ));
            }
        }
        for s in &q.stages {
            let at = format!("stage \"{}\"", s.id);
            self.line(&at, &s.task, TASK);
            if let Some(m) = &s.mark {
                self.line(&at, m, MARK);
            }
            if let Some(f) = &s.fails {
                self.line(&at, f, FAILS);
            }
            if let Some(c) = &s.need {
                self.cond(&at, c);
                if !matches!(c, Cond::Ore(_) | Cond::Piece(_) | Cond::Fuel(_)) {
                    self.error(format!("{at}: need has to be ore, piece or fuel"));
                }
            }
            if let Some(n) = s.limit {
                self.number(&at, n, 3600.);
                let ends = |r: &Rule| r.stage.contains(&s.id) && r.when.contains(&Cond::After(n));
                if !q.rules.iter().any(ends) {
                    self.warn(format!("{at}: no rule does anything after its {n} seconds"));
                }
            }
            if let Some(go) = s.go.as_ref().filter(|g| *g != STATION) {
                self.site(&at, go);
            }
        }
        for t in &q.talks {
            let at = format!("talk \"{}\"", t.id);
            self.line(&at, &t.text, TEXT);
            self.line(&at, q.speaker(&t.who), 24);
            t.given.iter().for_each(|c| self.cond(&at, c));
            t.acts.iter().for_each(|a| self.act(&at, a));
            let always = t.options.iter().filter(|o| o.given.is_empty()).count();
            if always > ANSWERS || t.options.len() > ANSWERS * 2 {
                self.error(format!("{at}: there is room for {ANSWERS} answers, and {} to choose those from", ANSWERS * 2));
            }
            for (k, o) in t.options.iter().enumerate() {
                let at = format!("{at}, answer {}", k + 1);
                self.line(&at, &o.text, REPLY);
                o.given.iter().for_each(|c| self.cond(&at, c));
                o.acts.iter().for_each(|a| self.act(&at, a));
                if let Some(to) = &o.to {
                    self.talk(&at, to);
                }
            }
        }
        for (k, r) in q.rules.iter().enumerate() {
            let at = format!("rule {}", k + 1);
            r.stage.iter().for_each(|s| self.stage(&at, s));
            r.when.iter().for_each(|c| self.cond(&at, c));
            r.acts.iter().for_each(|a| self.act(&at, a));
            if r.acts.is_empty() {
                self.warn(format!("{at} does nothing"));
            }
        }
        self.reach();
        self.faults
    }
    /// Whoever else is in the same place as a site.
    fn company(&mut self, at: &str, s: &Site) {
        let q = self.q;
        let mut all = vec![s];
        for id in &s.with {
            self.site(at, id);
            if all.iter().any(|a| a.id == *id) {
                self.error(format!("{at}: \"{id}\" is there already"));
            } else {
                all.extend(q.site(id).map(|k| &q.sites[k]));
            }
        }
        if all.len() >= MOST {
            let most = MOST - 1;
            self.error(format!("{at}: at most {most} ships can be in one place"));
        }
        let place = |s: &Site| glam::Vec3::from(s.at);
        for (k, a) in all.iter().enumerate() {
            for b in &all[k + 1..] {
                let far = place(a).distance(place(b));
                if far < CLEAR {
                    let (a, b) = (&a.id, &b.id);
                    let text = format!("\"{a}\" and \"{b}\" are {far:.0} m apart");
                    self.error(format!("{at}: {text}, and need {CLEAR:.0}"));
                }
            }
            if a.rock && k > 0 {
                self.error(format!("{at}: only the first can be built into rock"));
            }
        }
    }
    /// What nobody will ever get to see.
    fn reach(&mut self) {
        let q = self.q;
        for s in &q.sites {
            let gone_to = q.stages.iter().any(|t| t.go.as_ref() == Some(&s.id));
            let there = q.sites.iter().any(|o| o.with.contains(&s.id));
            let comes = |a: &Act| matches!(a, Act::Arrive(id) | Act::Join(id) if *id == s.id);
            if !gone_to && !there && !acts(q).any(comes) {
                self.warn(format!("nothing leads to site \"{}\"", s.id));
            }
        }
        for s in q.stages.iter().skip(1) {
            if !acts(q).any(|a| *a == Act::Stage(s.id.clone())) {
                self.warn(format!("nothing leads to stage \"{}\"", s.id));
            }
        }
        for t in &q.talks {
            let called = acts(q).any(|a| *a == Act::Call(t.id.clone()));
            let mut replies = q.talks.iter().flat_map(|t| &t.options);
            let answered = replies.any(|o| o.to.as_ref() == Some(&t.id));
            let asked = q.people.iter().any(|p| p.talk.contains(&t.id));
            if !called && !answered && !asked {
                self.warn(format!("nothing leads to talk \"{}\"", t.id));
            }
        }
        let over = |a: &Act| matches!(a, Act::Win(_) | Act::Fail(_));
        if q.start.kind != Kind::Always && !acts(q).any(over) {
            self.warn("it never ends: nothing does win or fail".into());
        }
    }
}
/// Everything that anything in a scenario does.
fn acts(q: &Quest) -> impl Iterator<Item = &Act> {
    let said = q.talks.iter().flat_map(|t| {
        let replies = t.options.iter().flat_map(|o| &o.acts);
        t.acts.iter().chain(replies)
    });
    said.chain(q.rules.iter().flat_map(|r| &r.acts))
}
/// Check one scenario, given the names of all of them.
pub fn check(q: &Quest, others: &[String]) -> Vec<Fault> {
    let faults = Vec::new();
    Check { q, others, faults }.run()
}
/// Where the files are while somebody works on them. The game itself has a copy of
/// all of them built in.
#[derive(Clone, Debug)]
pub struct Folder {
    pub scenarios: PathBuf,
    pub ships: PathBuf,
}
impl Folder {
    /// The folders of a project.
    pub fn of(root: &Path) -> Option<Self> {
        let f = Self {
            scenarios: root.join("scenarios"),
            ships: root.join("ships"),
        };
        (f.scenarios.is_dir() && f.ships.is_dir()).then_some(f)
    }
    /// Name and text of every file of one kind, by name.
    pub fn files(dir: &Path, end: &str) -> Vec<(String, String)> {
        let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
        let mut all: Vec<_> = all
            .filter_map(|f| {
                let path = f.path();
                let own = path.extension().is_some_and(|e| e == end);
                let name = path.file_stem()?.to_str()?.to_owned();
                own.then(|| Some((name, std::fs::read_to_string(&path).ok()?)))?
            })
            .collect();
        all.sort();
        all
    }
}
static FOLDER: OnceLock<Folder> = OnceLock::new();
static ALL: OnceLock<(Vec<Quest>, Vec<(String, Fault)>)> = OnceLock::new();
/// Read scenarios and ships from a project rather than from the copy that is built
/// in. Only before the game has begun, and never with a friend, whose copy may
/// differ.
pub fn work_in(f: Folder) -> bool {
    FOLDER.set(f).is_ok() && ALL.get().is_none()
}
/// Read and check a set of files. Those with errors are left out.
pub fn compile(files: &[(String, String)]) -> (Vec<Quest>, Vec<(String, Fault)>) {
    let names: Vec<String> = files.iter().map(|f| f.0.clone()).collect();
    let (mut good, mut faults) = (Vec::new(), Vec::new());
    for (name, text) in files {
        match Quest::read(name, text) {
            Ok(q) => {
                let found = check(&q, &names);
                let fine = !found.iter().any(|f| f.fatal);
                faults.extend(found.into_iter().map(|f| (name.clone(), f)));
                if fine {
                    good.push(q);
                }
            }
            Err(text) => faults.push((name.clone(), Fault { fatal: true, text })),
        }
    }
    (good, faults)
}
fn all() -> &'static (Vec<Quest>, Vec<(String, Fault)>) {
    ALL.get_or_init(|| {
        let own = || {
            let one = |f: &(&str, &str)| (f.0.to_owned(), f.1.to_owned());
            SCENARIOS.iter().map(one).collect()
        };
        let files: Vec<_> = FOLDER
            .get()
            .map_or_else(own, |f| Folder::files(&f.scenarios, "toml"));
        compile(&files)
    })
}
/// Every scenario that can be played, by name.
pub fn quests() -> &'static [Quest] {
    &all().0
}
/// What is wrong with any of them.
pub fn faults() -> &'static [(String, Fault)] {
    &all().1
}
pub fn find(id: &str) -> Option<usize> {
    quests().iter().position(|q| q.id == id)
}
/// The names of all ships in ships/.
pub fn ships() -> Vec<String> {
    match FOLDER.get() {
        Some(f) => {
            let all = Folder::files(&f.ships, "txt");
            all.into_iter().map(|f| f.0).collect()
        }
        None => SHIPS.iter().map(|s| s.0.to_owned()).collect(),
    }
}
fn ship_text(id: &str) -> Option<String> {
    // Not a way to other files.
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if id.is_empty() || !id.chars().all(word) {
        return None;
    }
    match FOLDER.get() {
        Some(f) => std::fs::read_to_string(f.ships.join(format!("{id}.txt"))).ok(),
        None => SHIPS.iter().find(|s| s.0 == id).map(|s| s.1.to_owned()),
    }
}
/// A ship from ships/. `Some(None)` if the file makes no sense.
pub fn ship(id: &str) -> Option<Option<Design>> {
    Some(Design::read(&ship_text(id)?))
}
/// The first line of a ship's file that makes no sense, and why.
pub fn ship_fault(id: &str) -> Option<String> {
    let text = ship_text(id)?;
    let lines: Vec<&str> = text.lines().collect();
    let bad = (1..=lines.len()).find(|n| Design::read(&lines[..*n].join("\n")).is_none())?;
    let line = lines[bad - 1].trim();
    let name = line.split_whitespace().next()?.trim_start_matches('@');
    let why = match crate::modules::find(name) {
        _ if name == "!STYLE" => "styles.toml has no such style",
        _ if name == "!WORKS" => "there is nothing of that name to build around a station",
        None => "there is no such part",
        Some(_) => "it does not fit there, or a number is missing",
    };
    Some(format!("line {bad}, {line:?}: {why}"))
}
