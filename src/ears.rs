//! What whoever plays hears. Every picture this looks at what has happened and at what goes
//! on, decides which of the sounds in sounds.toml that makes, and how much of each gets to
//! the ear. It only looks: nothing here changes the game.
//!
//! No sound comes through a vacuum. What there is comes through the air of the rooms, through
//! the metal of whatever somebody touches, or as a wave of gas from an explosion or a leak.
use crate::{
    mixer::{Order, Speaker, Talk, Tone},
    sounds::{self, By, Def, Store},
};
use glam::{Quat, Vec3};
use nominal::{
    hits::Outcome,
    airlock::Phase,
    arms::Rounds,
    burst::Burst,
    din::{Din, Way},
    encounter::Vessel,
    flight::Flight,
    foam::FULL,
    grapple::Hook,
    hatch::Hatch,
    modules::{Class, Stat, System},
    pressure::Breach,
    ship::{Device, Role},
    sim::{Mode, Sim, Tool},
    station::{Dock, Leg},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};
/// Cells to a metre.
const CELL: f32 = 0.05;
/// Less air than this carries nothing, as a share of what is usual.
const THIN: f32 = 0.03;
/// How fast the gas of an explosion spreads into a vacuum, in m/s.
const GAS: f32 = 2000.;
/// Fainter than this nobody notices.
const FAINT: f32 = 0.0025;
/// How much of a sound in one room gets into the next through a shut door or a wall: lows
/// and highs.
const WALL: (f32, f32) = (0.22, 0.015);
/// What a helmet leaves of whatever is outside of it.
const HELMET: (f32, f32) = (0.85, 0.38);
/// Of what comes through metal, how much are highs.
const DULL: f32 = 0.12;
/// Cells that go in a hit for each size of damage, and that come loose for each sort of
/// break.
const DAMAGE: [(f32, &str); 5] = [
    (40., "damage_tiny"),
    (120., "damage_small"),
    (700., "damage_medium"),
    (4000., "damage_large"),
    (f32::MAX, "damage_huge"),
];
const BREAKS: [(f32, &str); 3] = [(1500., "break_small"), (20000., "break_large"), (f32::MAX, "break_ship")];
/// Metres per second for each sort of collision, and what a loose piece brings along that
/// counts as wreckage, in tonne metres per second.
const CRASHES: [(f32, &str); 3] = [(1., "collision_light"), (5., "collision_medium"), (f32::MAX, "collision_heavy")];
const WRECKAGE: f32 = 0.6;
/// Seconds after which an alarm that is not urgent comes less often, and how much less at most.
const USED_TO: f32 = 25.;
const SELDOM: f32 = 4.;
/// Cells that somebody goes with each step, at a walk and at a run, and what counts as one.
const STRIDE: (f32, f32) = (15., 22.);
const RUNS: f32 = 60.;
/// Metres at which a loudspeaker of the ship has fallen to half, and somebody who talks.
const SPEAKER: f32 = 9.;
const TALKER: f32 = 4.;
/// What a helmet leaves of whoever talks inside it, and how loud a radio is at the ear.
const INSIDE: (f32, f32) = (0.6, 0.3);
const RADIO: f32 = 0.75;
/// Seconds after the last of it that somebody still counts as talking.
const PAUSE: f32 = 0.4;
/// Somewhere that a sound comes from.
#[derive(Clone, Copy)]
struct Spot {
    /// In space, in metres, and in cells of the ship in front.
    at: Vec3,
    cell: Vec3,
    /// The ship that it shakes.
    ship: Option<usize>,
    /// Whoever listens does it, so that it goes through their hands.
    own: bool,
    /// The way that a jet of gas goes, in space.
    jet: Option<Vec3>,
}
/// Whoever listens.
struct Ear {
    at: Vec3,
    cell: Vec3,
    right: Vec3,
    slot: usize,
    air: f32,
    ways: Vec<Option<Way>>,
    touch: bool,
    helmet: bool,
    /// Built-in radio: a suit, or a synth.
    radio: bool,
    joined: Vec<usize>,
    /// How deaf they are after a blast, and whether they are out cold.
    dazed: f32,
    out: bool,
    /// What the loudspeakers of the ship would get to them: lows, highs, and how far to the
    /// right. None without any, such as at a station.
    speakers: Option<(f32, f32, f32)>,
}
/// How a sound gets to the ear: lows, highs, how far to the right, and how late.
#[derive(Clone, Copy, Default)]
struct Heard {
    low: f32,
    high: f32,
    side: f32,
    late: f32,
}
#[derive(Clone, Copy, PartialEq)]
struct PodWas {
    runs: bool,
    terminal: bool,
    connected: bool,
    lit: bool,
    starts: bool,
    piped: bool,
    valve: bool,
    makes: bool,
    thrusts: bool,
}
#[derive(Clone, Copy)]
struct HatchWas {
    closing: bool,
    travel: i32,
    locked: bool,
    dead: bool,
    sealed: bool,
}
/// How the ship in front was when it was last looked at.
#[derive(Default)]
struct DeckWas {
    slot: usize,
    pods: Vec<PodWas>,
    hatches: Vec<HatchWas>,
    asked: Vec<bool>,
    leaks: Vec<Option<Breach>>,
    tripped: bool,
    fires: Vec<Vec3>,
    light: f32,
    guns: Vec<[f32; 2]>,
    arm: Option<(Vec3, Quat, bool)>,
    pumps: Vec<(usize, Phase)>,
    motion: (Vec3, Vec3),
    bots: Vec<(Vec3, bool)>,
    drones: Vec<(u32, bool)>,
    people: Vec<(usize, bool)>,
    loose: HashSet<u32>,
    clamped: HashSet<u32>,
}
/// The same for whoever listens.
struct Me {
    mode: Mode,
    station: usize,
    camera: usize,
    page: nominal::sensors::Page,
    tool: Tool,
    carry: bool,
    pockets: usize,
    back: bool,
    grab: bool,
    hook: Option<bool>,
    suited: bool,
    changing: bool,
    sealing: Option<bool>,
    parts: [f32; 6],
    out: bool,
    lost: bool,
    line: Option<usize>,
    modes: [bool; 6],
    lock: bool,
    loading: bool,
    message: String,
    remaining: f32,
    grips: bool,
    coasts: bool,
    grounded: bool,
    bank: Option<f32>,
    contacts: Option<usize>,
    charges: usize,
    dock: Option<bool>,
    bridge: (f32, bool),
    leg: Option<Leg>,
    sawn: f32,
    lamp: bool,
}
/// One set of alarms that take turns.
#[derive(Default)]
struct Alarms {
    /// Since when each is on, and when it is due.
    on: HashMap<&'static str, (f32, f32)>,
    busy: f32,
    urgent: bool,
    calm: f32,
}
pub struct Ears {
    store: Arc<Store>,
    speaker: Speaker,
    begun: Instant,
    /// Seconds since then, and since the last look.
    now: f32,
    dt: f32,
    clock: f32,
    seen: (u32, u32, u32),
    last: HashMap<usize, f32>,
    dice: u32,
    ear: Ear,
    deck: Option<DeckWas>,
    me: Option<Me>,
    alarms: [Alarms; 2],
    /// Where everybody was, how far they have gone since their last step, and seconds
    /// without a floor.
    feet: HashMap<usize, (Vec3, f32, f32)>,
    /// When something last burned into the ship or scraped along it, where, and how hard.
    burn: Option<(f32, Spot)>,
    scrape: Option<(f32, Spot, f32)>,
    /// When the next creak and the next spark are due.
    creak: f32,
    spark: f32,
    tired: f32,
    /// When the friend was last heard talking, whether that was over the air, and whether
    /// they were alive.
    talked: f32,
    on_air: bool,
    alive: bool,
    /// Print what is heard, and the loops that were in the last picture.
    log: bool,
    held: HashSet<u64>,
}
fn grade(all: &[(f32, &'static str)], size: f32) -> &'static str {
    all.iter().find(|a| size <= a.0).map_or("", |a| a.1)
}
/// A number for a loop, from what it is and which of them.
fn key(i: usize, n: usize) -> u64 {
    (i as u64) << 32 | n as u64 & 0xffff_ffff
}
impl Ears {
    pub fn new() -> Self {
        Self {
            store: Store::open(),
            speaker: Speaker::open(),
            begun: Instant::now(),
            now: 0.,
            dt: 0.,
            clock: 0.,
            seen: (0, 0, 0),
            last: HashMap::new(),
            dice: 0x9e37_79b9,
            ear: Ear {
                at: Vec3::ZERO,
                cell: Vec3::ZERO,
                right: Vec3::X,
                slot: 0,
                air: 1.,
                ways: Vec::new(),
                touch: false,
                helmet: false,
                radio: false,
                joined: Vec::new(),
                dazed: 0.,
                out: false,
                speakers: None,
            },
            deck: None,
            me: None,
            alarms: Default::default(),
            feet: HashMap::new(),
            burn: None,
            scrape: None,
            creak: 20.,
            spark: 3.,
            tired: 0.,
            talked: -10.,
            on_air: false,
            alive: true,
            log: std::env::var_os("NOMINAL_SOUND_LOG").is_some(),
            held: HashSet::new(),
        }
    }
    fn roll(&mut self) -> u32 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 17;
        self.dice ^= self.dice << 5;
        self.dice
    }
    fn chance(&mut self) -> f32 {
        self.roll() as f32 / u32::MAX as f32
    }
    /// A click in a menu and the like, which is nowhere in the world.
    pub fn click(&mut self, id: &'static str) {
        self.now = self.begun.elapsed().as_secs_f32();
        self.emit(id, Heard { low: 1., high: 1., ..Default::default() }, 1.);
    }
    /// Leave everything behind, for another game.
    pub fn forget(&mut self) {
        (self.deck, self.me) = (None, None);
        self.alarms = Default::default();
        self.feet.clear();
        (self.burn, self.scrape) = (None, None);
        self.speaker.give(Order::Hush);
    }
    /// Keep up with the game.
    pub fn step(&mut self, s: &Sim) {
        self.step_at(s, self.begun.elapsed().as_secs_f32());
    }
    fn step_at(&mut self, s: &Sim, now: f32) {
        self.dt = (now - self.now).clamp(0.001, 0.1);
        self.now = now;
        let newest = |s: &Sim| {
            let o = &s.ordnance;
            (o.bursts.all.back().map_or(0, |b| b.number), o.dins.all.back().map_or(0, |d| d.number), o.scores.all.back().map_or(0, |h| h.number))
        };
        // Another game, or a jump in this one.
        if s.timer < self.clock || s.timer > self.clock + 2. {
            self.forget();
            self.seen = newest(s);
        }
        self.clock = s.timer;
        if s.mate.is_some() {
            // They go on talking over a menu.
            self.listen(s);
            self.friend(s);
        }
        if s.paused || s.help {
            return;
        }
        self.listen(s);
        let was = std::mem::take(&mut self.held);
        let bursts: Vec<Burst> = s.ordnance.bursts.all.iter().filter(|b| b.number > self.seen.0).copied().collect();
        let dins: Vec<Din> = s.ordnance.dins.all.iter().filter(|d| d.number > self.seen.1).copied().collect();
        let scores = s.ordnance.scores.all.iter().filter(|h| h.number > self.seen.2 && h.who == s.id);
        let scores: Vec<Outcome> = scores.map(|h| h.what).collect();
        self.seen = newest(s);
        // One of each at most, however many fragments there were.
        for (what, id) in [(Outcome::Hit, "hit_confirm"), (Outcome::Armor, "hit_armor"), (Outcome::Lost, "hit_lost")] {
            if scores.contains(&what) {
                self.play(s, id, self.cell(s, s.pos), 1.);
            }
        }
        bursts.iter().for_each(|b| self.burst(s, b));
        dins.iter().for_each(|d| self.din(s, d));
        self.watch_ship(s);
        self.watch_me(s);
        self.watch_people(s);
        self.surroundings(s);
        self.sound_alarms(s);
        if self.log {
            for k in self.held.iter().filter(|k| !was.contains(k)) {
                println!("{:8.2}  loop   {}", self.now, sounds::defs()[(k >> 32) as usize].id);
            }
        }
    }
    fn listen(&mut self, s: &Sim) {
        let crew = &s.crew;
        let place = s.air_near(s.pos, 0.);
        self.ear = Ear {
            at: s.global(s.pos),
            cell: s.pos,
            right: s.flight.attitude * s.basis()[1],
            slot: s.slot,
            air: place,
            ways: s.air_ways(s.pos),
            touch: s.in_touch(),
            helmet: crew.suited && !s.synth(),
            radio: crew.suited || s.synth(),
            joined: s.joined(),
            dazed: (crew.health.daze * 1.2 - 0.1).clamp(0., 1.),
            out: crew.health.out() || crew.lost,
            speakers: None,
        };
        self.ear.speakers = self.loudspeakers(s);
    }
    /// What comes out of all of them together, which say the same at the same time.
    fn loudspeakers(&self, s: &Sim) -> Option<(f32, f32, f32)> {
        if s.ship.speakers.is_empty() {
            return None;
        }
        let (mut low, mut high, mut side) = (0f32, 0f32, 0f32);
        // Of all those behind walls only the nearest counts, or a big ship would hum with them.
        let mut behind = (0f32, 0f32);
        for cell in s.speakers() {
            let Some((l, h, from)) = self.through_air(s, &self.cell(s, cell), SPEAKER) else { continue };
            let open = s.ship.tile_pod(cell).is_some_and(|i| self.ear.ways.get(i).is_some_and(|w| w.is_some()));
            if !open {
                behind = (behind.0.max(l), behind.1.max(h));
                continue;
            }
            side += (from - self.ear.at).normalize_or_zero().dot(self.ear.right) * l * l;
            low += l * l;
            high += h * h;
        }
        let side = 0.75 * side / (low + behind.0 * behind.0).max(1e-6);
        let all = |a: f32, b: f32| (a + b * b).sqrt().min(1.1);
        Some((all(low, behind.0), all(high, behind.1), side))
    }
    /// How loud something gets through the air: lows, highs, and where it seems to come from.
    fn through_air(&self, s: &Sim, p: &Spot, reach: f32) -> Option<(f32, f32, Vec3)> {
        let e = &self.ear;
        let straight = p.at.distance(e.at);
        let there = if p.own { e.air } else { s.air_near(p.cell, 14.) };
        if e.air < THIN || there < THIN {
            return None;
        }
        let much = (e.air * there).sqrt().min(1.);
        let room = s.ship.tile_pod(p.cell);
        let way = room.and_then(|i| *e.ways.get(i)?);
        let (far, low, high, from) = match way {
            _ if p.own => (0.2, 1., 1., p.at),
            Some(Way { far, door: Some(door) }) => (far + door.distance(p.cell) * CELL, 1., 0.6, s.global(door)),
            Some(_) => (straight, 1., 1., p.at),
            None => (straight, WALL.0, WALL.1, p.at),
        };
        let g = much / (1. + far / reach);
        // Highs get lost on the way, and thin air has few of them.
        let dry = 1. / (1. + far / (reach * 4.));
        Some((g * low, g * high * dry * much, from))
    }
    /// What a helmet, ringing ears and a blackout leave of it.
    fn dulled(&self, out: (f32, f32), helmet: bool) -> [f32; 2] {
        let e = &self.ear;
        let (low, high) = if helmet && e.helmet { HELMET } else { (1., 1.) };
        let (a, b) = if e.out { (0.2, 0.01) } else { (1., 1.) };
        [out.0 * low * a * (1. - 0.5 * e.dazed), out.1 * high * b * (1. - 0.9 * e.dazed)]
    }
    /// Some of what the friend says, as it comes in.
    pub fn said(&mut self, samples: Vec<f32>) {
        // Their last words can arrive after the end of them.
        if !self.alive {
            return;
        }
        self.talked = self.begun.elapsed().as_secs_f32();
        self.speaker.give(Order::Say(samples));
    }
    /// Whether they talk right now, and if so, whether that is over the air.
    pub fn talking(&self) -> Option<bool> {
        (self.begun.elapsed().as_secs_f32() - self.talked < PAUSE).then_some(self.on_air)
    }
    /// Whether the two of them need a radio or the loudspeakers.
    pub fn apart(&self) -> bool {
        self.on_air
    }
    /// How the friend gets to the ear: straight from their mouth in the same room, and
    /// anywhere else over the radio of a suit or the loudspeakers of the ship.
    fn friend(&mut self, s: &Sim) {
        let Some(m) = &s.mate else { return };
        let died = self.alive && m.crew.lost;
        self.alive = !m.crew.lost;
        if died {
            // Cut off in the middle of a word.
            let cut = self.on_air && self.now - self.talked < PAUSE + 0.3;
            self.speaker.give(Order::Cut(cut));
        }
        let aboard = m.slot == s.slot;
        let room = |p| s.ship.tile_pod(p);
        let air = aboard && self.ear.air >= THIN && s.air_near(m.pos, 0.) >= THIN;
        let here = air && room(m.pos).is_some() && room(m.pos) == room(s.pos);
        let quiet = Tone { low: [0.; 2], high: [0.; 2], rate: 1. };
        let spread = |[low, high]: [f32; 2], side: f32| {
            let side = side.clamp(-0.9, 0.9);
            let ears = [(1. - side).sqrt(), (1. + side).sqrt()];
            Tone { low: ears.map(|e| e * low), high: ears.map(|e| e * high), rate: 1. }
        };
        let mut talk = Talk { near: quiet, deck: quiet, radio: 0. };
        if aboard && !s.crew.lost {
            if let Some((low, high, from)) = self.through_air(s, &self.cell(s, m.pos), TALKER) {
                let covered = m.crew.suited && !m.look.is_some_and(|l| l.machine());
                let (a, b) = if covered { INSIDE } else { (1., 1.) };
                let side = (from - self.ear.at).normalize_or_zero().dot(self.ear.right) * 0.75;
                talk.near = spread(self.dulled((low * a, high * b), true), side);
            }
        }
        if !here {
            match self.ear.speakers {
                _ if self.ear.radio || s.crew.lost => talk.radio = RADIO * self.dulled((1., 1.), false)[1],
                Some((low, high, side)) => talk.deck = spread(self.dulled((low, high), true), side),
                // A station has nothing of the kind, so there it is a small radio in a pocket.
                None => talk.radio = 0.6 * RADIO * self.dulled((1., 1.), false)[1],
            }
        }
        if s.crew.lost {
            talk.radio = RADIO;
        }
        self.on_air = !here;
        self.speaker.give(Order::Tune(talk));
    }
    // Places.
    fn here(&self, s: &Sim) -> Spot {
        Spot { at: self.ear.at, cell: s.pos, ship: self.ear.touch.then_some(s.slot), own: true, jet: None }
    }
    fn cell(&self, s: &Sim, cell: Vec3) -> Spot {
        Spot { at: s.global(cell), cell, ship: Some(s.slot), own: false, jet: None }
    }
    fn space(&self, s: &Sim, at: Vec3, ship: Option<usize>) -> Spot {
        Spot { at, cell: s.local(at), ship, own: false, jet: None }
    }
    /// The ship that something in space is no farther from than this, in metres.
    fn beside(s: &Sim, at: Vec3, near: f32) -> Option<usize> {
        let far = |f: &Flight, (lo, hi): (Vec3, Vec3)| {
            let c = f.pivot + f.attitude.inverse() * (at - f.pos) / CELL;
            c.distance(c.clamp(lo, hi.max(lo))) * CELL
        };
        let own = std::iter::once((s.slot, far(&s.flight, s.girth)));
        own.chain(s.others().map(|o: &Vessel| (o.slot, far(&o.flight, o.girth))))
            .filter(|f| f.1 <= near)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|f| f.0)
    }
    // What gets to the ear.
    fn heard(&self, s: &Sim, d: &Def, p: &Spot) -> Heard {
        let e = &self.ear;
        let straight = p.at.distance(e.at);
        // Squares, since these add up as powers do.
        let (mut out, mut inside) = ((0f32, 0f32), (0f32, 0f32));
        let (mut side, mut sides, mut late) = (0f32, 0f32, 0f32);
        let to_right = |at: Vec3| (at - e.at).normalize_or_zero().dot(e.right);
        let own = |low: f32, high: f32, to: &mut (f32, f32)| {
            to.0 += low * low;
            to.1 += high * high;
        };
        // How much of what goes through the metal gets to somebody.
        let felt = (if e.touch { 0.9f32 } else { 0. }).max(0.55 * e.air.min(1.).sqrt());
        let linked = |slot| slot == e.slot || e.joined.contains(&slot);
        for by in &d.by {
            match by {
                By::Flat | By::Helmet => own(1., 1., &mut inside),
                // Out of the loudspeakers of the ship. A suit picks it up on its radio where
                // they cannot be heard.
                By::Alarm => match e.speakers {
                    Some((low, high, to)) if low > 0.12 => {
                        own(low, high, &mut out);
                        side += to * low;
                        sides += low;
                    }
                    _ if e.radio => own(0.5, RADIO, &mut inside),
                    Some((low, high, _)) => own(low, high, &mut out),
                    None => own(e.air.min(1.).sqrt(), e.air.min(1.), &mut out),
                },
                By::Touch if p.own => own(0.9, if e.air < THIN { 0.3 } else { 0.8 }, &mut inside),
                By::Touch => {}
                By::Air => {
                    let Some((low, high, from)) = self.through_air(s, p, d.reach) else { continue };
                    own(low, high, &mut out);
                    let to = (from - e.at).normalize_or_zero().dot(e.right);
                    side += to * if p.own { 0. } else { 0.75 } * low;
                    sides += low;
                }
                By::Hull => {
                    if !p.ship.is_some_and(linked) || felt == 0. {
                        continue;
                    }
                    let share = if p.ship == Some(e.slot) { 1. } else { 0.4 };
                    let g = felt * share / (1. + straight / (d.reach * 3.));
                    own(g, g * DULL, if e.touch && e.air < THIN { &mut inside } else { &mut out });
                    side += to_right(p.at) * 0.35 * g;
                    sides += g;
                }
                By::Gas => {
                    // In a room it goes by the air there instead.
                    if s.air_near(p.cell, if p.jet.is_some() { 0. } else { 14. }) > 0.3 && p.jet.is_none() {
                        continue;
                    }
                    let spread = |far: f32| (d.reach / far.max(d.reach)).powi(2);
                    if e.air < THIN {
                        let to = e.cell - p.cell;
                        let way = to.normalize_or_zero();
                        let clear = s.hull.pick_within(p.cell + way * 3., way, to.length() - 3.).is_none();
                        // A jet only reaches whoever is in it.
                        let lies = p.jet.map_or(1., |j| (e.at - p.at).normalize_or_zero().dot(j).max(0.).powi(6));
                        let g = spread(straight) * lies * if clear { 1. } else { 0.2 };
                        own(g, g * 0.6, &mut out);
                        side += to_right(p.at) * 0.6 * g;
                        sides += g;
                    }
                    if felt > 0. && p.jet.is_none() {
                        // It washes over the hull around them.
                        let (lo, hi) = s.girth;
                        let far = p.cell.distance(p.cell.clamp(lo, hi.max(lo))) * CELL;
                        let g = spread(far) * felt / (1. + straight / (d.reach * 8.));
                        own(g, g * DULL * 0.5, &mut out);
                        side += to_right(p.at) * 0.35 * g;
                        sides += g;
                    }
                    if !d.looped {
                        late = late.max(straight / GAS);
                    }
                }
            }
        }
        let mut h = Heard {
            low: (out.0 * if e.helmet { HELMET.0 * HELMET.0 } else { 1. } + inside.0).sqrt(),
            high: (out.1 * if e.helmet { HELMET.1 * HELMET.1 } else { 1. } + inside.1).sqrt(),
            side: if sides > 0. { side / sides } else { 0. },
            late,
        };
        if !d.by.contains(&By::Flat) {
            // Ears that ring hear little else.
            let ring = if d.id == "ear_ring" { 0. } else { e.dazed };
            h.low *= 1. - 0.5 * ring;
            h.high *= 1. - 0.9 * ring;
            if e.out && !matches!(d.id.as_str(), "black_out" | "wake_up") {
                h.low *= 0.2;
                h.high *= 0.01;
            }
        }
        h
    }
    fn tone(&self, i: usize, h: Heard, gain: f32, rate: f32) -> Option<Tone> {
        let gain = gain * self.store.gain(i);
        if h.low.max(h.high) * gain < FAINT {
            return None;
        }
        let side = h.side.clamp(-0.9, 0.9);
        let ears = [(1. - side).sqrt(), (1. + side).sqrt()];
        Some(Tone { low: ears.map(|e| e * h.low * gain), high: ears.map(|e| e * h.high * gain), rate })
    }
    fn emit(&mut self, id: &'static str, h: Heard, gain: f32) {
        let Some(i) = sounds::find(id) else {
            debug_assert!(false, "no sound {id}");
            return;
        };
        let d = &sounds::defs()[i];
        let Some(mut tone) = self.tone(i, h, gain, 1.) else { return };
        if self.last.get(&i).is_some_and(|t| self.now - t < d.gap) {
            return;
        }
        self.last.insert(i, self.now);
        if self.log {
            println!("{:8.2}  play   {id:<20} low {:.2} high {:.2} side {:+.2} late {:.3}", self.now, h.low * gain, h.high * gain, h.side, h.late);
        }
        let roll = self.roll();
        // No two are quite the same. An alarm always is.
        if !d.by.contains(&By::Alarm) && d.every == 0. {
            tone.rate = 0.96 + 0.08 * self.chance();
        }
        if let Some(clip) = self.store.take(i, roll) {
            self.speaker.give(Order::Play(clip, tone, h.late));
        }
    }
    /// Something that happens.
    fn play(&mut self, s: &Sim, id: &'static str, p: Spot, gain: f32) {
        let Some(i) = sounds::find(id) else {
            debug_assert!(false, "no sound {id}");
            return;
        };
        if self.log || self.store.has(i) {
            let h = self.heard(s, &sounds::defs()[i], &p);
            self.emit(id, h, gain);
        }
    }
    /// Something that goes on. This has to be said every time it is looked at.
    fn hold(&mut self, s: &Sim, id: &'static str, n: usize, p: Spot, gain: f32, rate: f32) {
        let Some(i) = sounds::find(id) else {
            debug_assert!(false, "no sound {id}");
            return;
        };
        if gain <= 0. || !self.log && !self.store.has(i) {
            return;
        }
        let h = self.heard(s, &sounds::defs()[i], &p);
        let Some(tone) = self.tone(i, h, gain, rate.clamp(0.3, 3.)) else { return };
        self.held.insert(key(i, n));
        if let Some(clip) = self.store.take(i, n as u32) {
            self.speaker.give(Order::Hold(key(i, n), clip, tone));
        }
    }
    // What happens.
    fn burst(&mut self, s: &Sim, b: &Burst) {
        match b.what {
            "muzzle" => {
                let id = match b.by {
                    "SMALL_ARMS" => "fire_small",
                    "CHAINGUN" | "CHAIN_TURRET" | "POINT_DEFENSE" => "fire_light",
                    "RAILGUN" | "RAIL_TURRET" | "ARTILLERY" => "fire_heavy",
                    "TORPEDO_ROOM" | "TORPEDO_LAUNCHER" => "fire_launch",
                    "PULSE_TURRET" => "fire_pulse",
                    _ => "fire_medium",
                };
                let hand = b.by == "SMALL_ARMS";
                let mut p = self.space(s, b.at, Self::beside(s, b.at, 1.5).filter(|_| !hand));
                // A drone has hands of its own, far from here.
                p.own = hand && b.at.distance(self.ear.at) < 1.;
                self.play(s, id, p, 1.);
            }
            "hit" if b.by != "ROCK" => {
                let p = self.space(s, b.at, Self::beside(s, b.at, 0.6));
                if b.by == "PULSE_TURRET" {
                    self.burn = Some((self.now, p));
                }
                self.play(s, "damage_scuff", p, 1.);
            }
            "cut" if b.by != "TOOL" => {
                self.burn = Some((self.now, self.space(s, b.at, Self::beside(s, b.at, 0.6))));
            }
            "blast" => {
                let (bang, gas, near) = match b.by {
                    "ROOM" => ("blast_large", "gas_large", 8.),
                    "TORPEDO" | "HEAVY_SHELL" | "WARHEAD" => ("blast_medium", "gas_medium", 4.),
                    _ => ("blast_small", "gas_small", 1.5),
                };
                let p = self.space(s, b.at, Self::beside(s, b.at, near));
                self.play(s, bang, p, 1.);
                self.play(s, gas, p, 1.);
            }
            _ => {}
        }
    }
    fn din(&mut self, s: &Sim, d: &Din) {
        let mut p = self.space(s, d.at, Some(d.slot));
        let near = d.at.distance(self.ear.at) < 0.4;
        match d.what {
            "damage" => self.play(s, grade(&DAMAGE, d.size), p, 1.),
            "split" => self.play(s, grade(&BREAKS, d.size), p, 1.),
            "collision" => {
                let id = grade(&CRASHES, d.size);
                self.play(s, id, p, (0.4 + d.size).min(1.));
            }
            "scrape" => self.scrape = Some((self.now, p, d.size)),
            "bump" if d.size > 0.004 => {
                let (id, full) = if d.size < WRECKAGE { ("debris_small", 0.1) } else { ("debris_large", 2.) };
                self.play(s, id, p, (d.size / full).sqrt().clamp(0.25, 1.3));
            }
            "item" => self.play(s, "item_light", p, (d.size / 1.5).clamp(0.3, 1.2)),
            "freight" => self.play(s, "item_heavy", p, (d.size / 1.5).clamp(0.3, 1.2)),
            "body" => {
                p.own = near;
                let id = if d.size > 3. { "body_hard" } else { "body_soft" };
                self.play(s, id, p, (d.size / 3.).clamp(0.4, 1.2));
            }
            "flesh" if !near => self.play(s, "person_hit", p, (0.4 + d.size).min(1.2)),
            "jam" => self.play(s, "door_jam", p, 1.),
            "foam" => self.play(s, "foam_land", p, 1.),
            "press" => self.play(s, "press_crush", p, 1.),
            "crack" => {
                p.own = d.at.distance(self.ear.at) < 4.;
                self.play(s, "rock_crack", p, 1.);
            }
            _ => {}
        }
    }
    // The ship that they are on.
    fn watch_ship(&mut self, s: &Sim) {
        let ship = &s.ship;
        let cabin = s.cabin.as_ref();
        let live = |d: Device, i: usize| ship.live_at(d, ship.pods[i].spec.id);
        let moving = |h: &Hatch| h.center.as_vec3() + 0.5;
        let makes = |i: usize| {
            let id = ship.pods[i].spec.id;
            ship.circuits.iter().any(|c| matches!(c.device, Device::Crafter | Device::Refinery) && c.pod == id && c.live && c.mw > 0.5)
        };
        let mut leaks = vec![0; ship.pods.len()];
        for h in cabin.iter().flat_map(|c| &c.holes) {
            leaks[h.pod] += h.area;
        }
        let bank = s.debris.bodies.iter();
        let now = DeckWas {
            slot: s.slot,
            pods: ship
                .pods
                .iter()
                .enumerate()
                .map(|(i, p)| PodWas {
                    runs: p.running() && p.system == System::Reactor,
                    terminal: p.terminal,
                    connected: p.connected,
                    lit: p.lit,
                    starts: p.start > 0. && !p.lit && live(Device::Propulsion, i),
                    piped: cabin.is_none_or(|c| c.fed_from(i)),
                    valve: cabin.is_none_or(|c| c.valves.get(i) != Some(&false)),
                    makes: matches!(p.system, System::Crafter | System::Refinery) && makes(i),
                    thrusts: p.system == System::Rcs && s.rig.work(i) > 0.05,
                })
                .collect(),
            hatches: s
                .hatches
                .iter()
                .map(|h| HatchWas { closing: h.closing, travel: h.travel, locked: h.locked, dead: h.dead, sealed: h.sealed() })
                .collect(),
            asked: ship.circuits.iter().map(|c| c.requested).collect(),
            leaks: match cabin {
                Some(c) => leaks.iter().map(|a| c.air.settings.classify(*a)).collect(),
                None => vec![None; leaks.len()],
            },
            tripped: ship.tripped,
            fires: s.fires.iter().map(|f| f.pos).collect(),
            light: ship.brightness(s.timer),
            guns: s.guns.iter().map(|g| [g.yaw, g.pitch]).collect(),
            arm: s.arm.as_ref().map(|a| (a.at, a.turn, a.hold.is_some())),
            pumps: s.pumps(),
            motion: (s.flight.velocity, s.flight.omega),
            bots: s.bots.all.iter().map(|b| (b.pos, b.task == nominal::bots::Task::Docked)).collect(),
            drones: (0..s.fleet.all.len()).map(|k| (s.fleet.all[k].id, s.docked(k))).collect(),
            people: s.foes.iter().filter(|f| f.person.slot == s.slot).map(|f| (f.person.id, f.able())).collect(),
            loose: s.items.iter().filter(|i| i.slot.is_none()).map(|i| i.id).collect(),
            clamped: bank.filter(|b| b.rest.is_some_and(|r| r.0 == s.slot)).map(|b| b.id).collect(),
        };
        self.machines(s, &now);
        let same = |w: &DeckWas| w.slot == now.slot && w.pods.len() == now.pods.len() && w.hatches.len() == now.hatches.len();
        let Some(was) = self.deck.take().filter(same) else {
            self.deck = Some(now);
            return;
        };
        for (i, (a, b)) in was.pods.iter().zip(&now.pods).enumerate() {
            if a == b {
                continue;
            }
            let p = &ship.pods[i];
            let at = self.cell(s, p.center);
            let desk = self.cell(s, p.mount.panel.map_or(p.center, |q| q.corner));
            let mut say = |wrong: bool, id| {
                if wrong {
                    self.play(s, id, at, 1.);
                }
            };
            say(a.terminal && !b.terminal && p.system != System::None, "damage_machine");
            say(a.connected && !b.connected, "damage_wire");
            say(a.runs && !b.runs, "reactor_stop");
            say(!a.runs && b.runs, "reactor_start");
            say(!a.starts && b.starts && !a.lit, "engine_start");
            say(a.lit && !b.lit, "engine_stop");
            say(a.makes && !b.makes && p.terminal, "crafter_done");
            say(!a.thrusts && b.thrusts, "thruster_kick");
            say(a.piped && !b.piped && a.valve == b.valve, "damage_pipe");
            if a.valve != b.valve {
                self.play(s, if b.valve { "switch_on" } else { "switch_off" }, desk, 1.);
            }
        }
        for (i, (a, b)) in was.asked.iter().zip(&now.asked).enumerate() {
            let c = &ship.circuits[i];
            // The main breaker has a sound of its own.
            if a != b && was.tripped == now.tripped {
                let pod = ship.pods.iter().find(|p| p.spec.id == c.pod);
                let at = pod.map_or(s.pos, |p| p.mount.panel.map_or(p.center, |q| q.corner));
                // Whoever threw it may be at any panel, so rather near them than far off.
                let near = if at.distance(s.pos) > 80. { s.pos } else { at };
                self.play(s, if *b { "switch_on" } else { "switch_off" }, self.cell(s, near), 1.);
            }
        }
        if was.tripped != now.tripped {
            let deck = ship.pods.iter().find(|p| p.mount.breaker.is_some());
            let at = self.cell(s, deck.map_or(s.pos, |p| p.center));
            self.play(s, if now.tripped { "breaker_trip" } else { "breaker_reset" }, at, 1.);
        }
        for (k, (a, b)) in was.hatches.iter().zip(&now.hatches).enumerate() {
            let h = &s.hatches[k];
            let at = self.cell(s, moving(h));
            let big = h.class() == Class::Cargo;
            let went = (a.travel - b.travel).abs();
            if b.dead && !a.dead {
                self.play(s, "door_torn", at, 1.);
            } else if a.closing != b.closing && !b.dead && (b.travel * 2 > h.stroke()) != b.closing {
                // One that turns back halfway is still the same door on its way.
                let id = match (big, b.closing) {
                    (true, _) => "door_big",
                    (_, true) => "door_close",
                    _ => "door_open",
                };
                self.play(s, id, at, 1.);
            }
            let fast = went as f32 > (self.dt * 60. + 2.) * 2.5;
            if fast && !b.closing && a.closing == b.closing {
                self.play(s, "door_blown", at, 1.);
            }
            // The end of the way is where it stops.
            if b.closing && went > 0 && h.shut_now() && !b.sealed {
                self.play(s, "door_shut", at, if big { 1.4 } else { 1. });
            }
            if a.locked != b.locked && !b.dead {
                self.play(s, if b.locked { "door_lock" } else { "door_unlock" }, at, 1.);
            }
            if b.sealed && !a.sealed {
                self.play(s, "seal_done", at, 1.);
            }
        }
        for (i, (a, b)) in was.leaks.iter().zip(&now.leaks).enumerate() {
            let air = cabin.map_or(0., |c| c.air.pressure(i));
            let hole = cabin.and_then(|c| c.holes.iter().filter(|h| h.pod == i).max_by_key(|h| h.area));
            let at = self.cell(s, hole.map_or(ship.pods[i].center, |h| h.at));
            if b > a && (air > 0.02 || *b == Some(Breach::Wall)) {
                let id = match b {
                    Some(Breach::Small) => "breach_small",
                    Some(Breach::Medium) => "breach_medium",
                    Some(Breach::Large) => "breach_large",
                    _ => "breach_wall",
                };
                self.play(s, id, at, 1.);
            } else if b.is_none() && a.is_some() {
                self.play(s, "breach_sealed", at, 1.);
            }
        }
        let apart = |all: &[Vec3], p: Vec3| all.iter().all(|q| q.distance(p) > 1.);
        for p in now.fires.iter().filter(|p| apart(&was.fires, **p)) {
            self.play(s, "fire_start", self.cell(s, *p), 1.);
        }
        for p in was.fires.iter().filter(|p| apart(&now.fires, **p)) {
            self.play(s, "fire_out", self.cell(s, *p), 1.);
        }
        if now.light < was.light - 0.1 && !now.tripped {
            let near = self.cell(s, s.pos + Vec3::Y * 20.);
            self.play(s, "light_flicker", near, 1.);
        }
        for (k, (a, b)) in was.guns.iter().zip(&now.guns).enumerate() {
            let turned = (a[0] - b[0]).abs() + (a[1] - b[1]).abs();
            let pace = turned / self.dt;
            let at = ship.pods[s.guns[k].pod].center;
            self.hold(s, "turret_turn", k, self.cell(s, at), (pace / 0.4).min(1.), 0.8 + (pace * 0.3).min(0.5));
        }
        if let (Some(a), Some(b)) = (was.arm, now.arm) {
            let pace = (a.0.distance(b.0) + a.1.angle_between(b.1) * 20.) / self.dt;
            let at = self.cell(s, s.arm.as_ref().map_or(b.0, |a| a.shoulder));
            self.hold(s, "arm_move", 0, at, if pace > 1. { (pace / 25.).clamp(0.3, 1.) } else { 0. }, 1.);
            if a.2 != b.2 {
                self.play(s, "arm_grab", at, 1.);
            }
        }
        for (a, b) in was.pumps.iter().zip(&now.pumps).filter(|(a, b)| a != b) {
            let done = matches!((a.1, b.1), (Phase::Emptying, Phase::Empty) | (Phase::Filling, Phase::Normal));
            if done && s.ship.pods[a.0].center.distance(s.pos) < 160. {
                self.play(s, "pump_done", self.cell(s, ship.pods[a.0].center), 1.);
            }
        }
        for (k, (a, b)) in was.bots.iter().zip(&now.bots).enumerate() {
            let pace = a.0.distance(b.0) / self.dt;
            let at = self.cell(s, b.0);
            self.hold(s, "bot_move", k, at, if pace > 2. { (pace / 40.).clamp(0.3, 1.) } else { 0. }, 1.);
            if a.1 != b.1 {
                self.play(s, "bot_dock", at, 1.);
            }
        }
        for (k, (id, docked)) in now.drones.iter().enumerate() {
            if was.drones.iter().any(|w| w.0 == *id && w.1 != *docked) {
                if let Some(b) = s.drone_body(k) {
                    self.play(s, "drone_dock", self.space(s, b.pos, Some(s.slot)), 1.);
                }
            }
        }
        for (id, able) in &now.people {
            if !able && was.people.iter().any(|w| w.0 == *id && w.1) {
                if let Some(f) = s.foes.iter().find(|f| f.person.id == *id) {
                    self.play(s, "person_down", self.space(s, s.global(f.person.pos), None), 1.);
                }
            }
        }
        for i in s.items.iter().filter(|i| i.slot.is_some() && was.loose.contains(&i.id)) {
            let mut at = self.cell(s, i.seen(&s.slots));
            at.own = at.cell.distance(s.pos) < 60.;
            self.play(s, "item_stow", at, 1.);
        }
        for id in now.clamped.iter().filter(|id| !was.clamped.contains(id)) {
            if let Some(b) = s.debris.find(*id).map(|i| &s.debris.bodies[i]).filter(|b| !b.drone && b.owner != nominal::cart::CART) {
                self.play(s, "scrap_clamp", self.space(s, b.pos, Some(s.slot)), 1.);
            }
        }
        // A big structure gives a little when it is pushed about.
        let (push, twist) = (now.motion.0 - was.motion.0, now.motion.1 - was.motion.1);
        let load = (push.length() + twist.length() * 8.) / self.dt;
        if load > 2.5 && load < 400. {
            let hurt = 1. + 3. * self.scars(s);
            if self.chance() < self.dt * 0.12 * hurt * (load / 8.).min(2.) {
                let at = self.somewhere(s);
                self.play(s, "hull_groan", at, (load / 12.).clamp(0.5, 1.2));
            }
        }
        self.deck = Some(now);
    }
    /// Share of the ship's rooms and gear that are badly hurt.
    fn scars(&self, s: &Sim) -> f32 {
        let n = s.ship.pods.iter().filter(|p| p.wrecked || p.scars > p.built as f32 * 0.05).count();
        n as f32 / s.ship.pods.len().max(1) as f32
    }
    fn somewhere(&mut self, s: &Sim) -> Spot {
        let n = s.ship.pods.len().max(1);
        let i = self.roll() as usize % n;
        let at = s.ship.pods.get(i).filter(|p| !p.wrecked).map_or(s.pos, |p| p.center);
        self.cell(s, at)
    }
    /// What runs on the ship in front.
    fn machines(&mut self, s: &Sim, now: &DeckWas) {
        let ship = &s.ship;
        for (i, p) in ship.pods.iter().enumerate() {
            let at = self.cell(s, p.center);
            let live = |d: Device| ship.live_at(d, p.spec.id);
            match p.system {
                System::Engine if p.spin > 0.02 => {
                    self.hold(s, "engine_run", i, at, p.spin.sqrt(), 0.6 + 0.4 * p.spin);
                    if live(Device::Boost) {
                        self.hold(s, "engine_boost", i, at, p.spin, 1.);
                    }
                }
                System::Rcs => {
                    let work = s.rig.work(i);
                    self.hold(s, "thruster", i, at, if work > 0.02 { work.min(1.5).sqrt() } else { 0. }, 1.);
                }
                System::Helm => {
                    let work = s.rig.work(i);
                    self.hold(s, "gyro", i, at, if work > 0.02 { work.min(1.).sqrt() } else { 0. }, 0.8 + 0.4 * work.min(1.));
                }
                System::Reactor if now.pods[i].runs => {
                    let busy = (ship.load / ship.capacity.max(0.1)).clamp(0., 1.2);
                    self.hold(s, "reactor_run", i, at, 0.6 + 0.4 * busy, 0.85 + 0.3 * busy);
                }
                System::LifeSupport if live(Device::LifeSupport) => self.hold(s, "life_support_run", i, at, 1., 1.),
                System::Evaporator if live(Device::Evaporator) => {
                    let work = ((s.coolant - 25.) / 10.).clamp(0., 1.);
                    self.hold(s, "coolant_boil", i, at, work, 1.);
                }
                System::Crafter if now.pods[i].makes => self.hold(s, "crafter_run", i, at, 1., 1.),
                System::Refinery if now.pods[i].makes => self.hold(s, "coolant_boil", i, at, 1., 0.8),
                _ => {}
            }
            // A screen that is on.
            let lit = p.terminal && (ship.supply && !ship.tripped && p.connected || p.pack && p.charge > 0.);
            if let Some(q) = p.mount.panel.filter(|_| lit) {
                let mid = q.corner + q.across * q.wide * 0.5 + q.down * q.tall * 0.5;
                if mid.distance(s.pos) < 130. {
                    self.hold(s, "console_hum", i, self.cell(s, mid), 1., 1.);
                }
            }
        }
        for (k, g) in s.guns.iter().enumerate().filter(|(_, g)| g.kind == System::Beam && g.pulse > 0.) {
            self.hold(s, "fire_beam", k, self.cell(s, ship.pods[g.pod].center), 1., 1.);
        }
        if ship.supply && !ship.tripped && ship.strain() > 0.9 {
            let near = self.cell(s, s.pos + Vec3::Y * 25.);
            self.hold(s, "power_strain", 0, near, ((ship.strain() - 0.9) * 10.).clamp(0.2, 1.), 1.);
        }
        for (k, f) in s.fires.iter().enumerate() {
            let id = if f.size > 0.5 { "fire_roar" } else { "fire_burn" };
            self.hold(s, id, k, self.cell(s, f.pos), (f.size * 1.6).clamp(0.3, 1.), 0.95 + 0.1 * (k % 3) as f32);
        }
        for (i, phase) in &now.pumps {
            let id = match phase {
                Phase::Emptying => "pump_out",
                Phase::Filling => "pump_in",
                _ => continue,
            };
            self.hold(s, id, *i, self.cell(s, ship.pods[*i].center), 1., 1.);
        }
        for (k, u) in s.units.iter().enumerate().filter(|(_, u)| u.ready && u.left > 0.) {
            let at = ship.pods.get(u.port).map_or(s.pos, |p| p.center);
            match u.breather() {
                true => self.hold(s, "breather_run", k, self.cell(s, at), 1., 1.),
                false if u.rooms > 0 => self.hold(s, "tool_extinguisher", 1 + k, self.cell(s, at), 1., 0.8),
                false => {}
            }
        }
        for c in &s.care {
            self.hold(s, "surgeon_work", c.pod, self.cell(s, ship.pods[c.pod].center), 1., 1.);
        }
        if let Some(c) = &s.cabin {
            let area = |radius: f32| (std::f32::consts::PI * radius * radius) as u32;
            for (k, j) in c.jets.iter().enumerate().filter(|(_, j)| j.force > 0.01) {
                let id = match c.air.settings.classify(area(j.radius).max(1)) {
                    Some(Breach::Small) => "leak_small",
                    Some(Breach::Medium) => "leak_medium",
                    _ => "leak_large",
                };
                let mut at = self.cell(s, j.at);
                at.jet = Some(s.flight.attitude * j.out);
                // A whistle gets lower as the pressure behind it goes.
                self.hold(s, id, k, at, j.force.min(1.).sqrt(), 0.7 + 0.3 * j.force.min(1.));
            }
        }
        if let Some((t, at)) = self.burn {
            if self.now - t < 0.25 {
                self.hold(s, "beam_burn", 0, at, 1., 1.);
            }
        }
        if let Some((t, at, hard)) = self.scrape {
            if self.now - t < 0.25 {
                self.hold(s, "collision_scrape", 0, at, (hard / 3.).sqrt().clamp(0.3, 1.2), (0.8 + hard * 0.05).min(1.3));
            }
        }
        for (n, at) in [s.weld.arc, s.mate.as_ref().filter(|m| m.slot == s.slot).and_then(|m| m.weld.arc)].into_iter().enumerate() {
            if let Some(at) = at {
                let mut p = self.cell(s, at);
                p.own = n == 0;
                self.hold(s, "tool_weld", n, p, 1., 1.);
            }
        }
        for (k, b) in s.bots.all.iter().enumerate() {
            if let Some(at) = b.arc {
                self.hold(s, "tool_weld", 2 + k, self.cell(s, at), 0.7, 1.15);
            }
        }
        for c in &s.charges {
            // Faster and faster: this counts more and more beeps to a second.
            let beeps = |left: f32| ((left.max(0.) + 0.35).ln() * -5.).floor();
            if beeps(c.left) != beeps(c.left + self.dt) {
                let at = if c.slot == s.slot { Some(c.at) } else { s.from_ship(c.slot, c.at) };
                if let Some(at) = at {
                    let p = Spot { ship: Some(c.slot), ..self.cell(s, at) };
                    self.play(s, "charge_tick", p, 1.);
                }
            }
        }
    }
    // Whoever listens.
    fn watch_me(&mut self, s: &Sim) {
        let c = &s.crew;
        let f = &s.flight;
        let line = |t: nominal::talk::Chat| t.talk;
        let job = s.job.as_ref();
        let seated = matches!(s.mode, Mode::Console(Role::Bridge | Role::Weapons | Role::Nav));
        let bridge = s.at_station().then(|| job.map(|j| (j.bridge.reach(), j.bridge.ready()))).flatten();
        let now = Me {
            mode: s.mode,
            station: s.station,
            camera: s.camera,
            page: s.nav.page,
            tool: s.tool,
            carry: s.carry.is_some(),
            pockets: s.pockets.iter().flatten().count(),
            back: s.back.is_some(),
            grab: s.grab.is_some(),
            hook: s.hook.map(|h| !matches!(h, Hook::Out(..))),
            suited: c.suited,
            changing: c.changing.is_some(),
            sealing: c.sealing.map(|w| w.down),
            parts: c.health.parts,
            out: c.health.out(),
            lost: c.lost,
            line: s.talk.map(line),
            modes: [f.free, f.damp, s.follow, s.path, s.autopilot, s.assist],
            lock: s.lock.is_some(),
            loading: s.arms.reloading > 0.,
            message: s.message.clone(),
            remaining: s.remaining,
            grips: s.mode == Mode::Suit && s.gravity().is_none() && s.in_touch(),
            coasts: s.coasting(),
            grounded: s.footing.grounded,
            bank: job.map(|j| j.bank),
            contacts: seated.then(|| s.contacts().len()),
            charges: s.charges.len(),
            dock: job.filter(|_| s.at_station()).map(|j| j.dock == Dock::Held),
            bridge: bridge.unwrap_or_default(),
            leg: s.trip().map(|t| t.leg),
            sawn: s.sawn(),
            lamp: s.flash,
        };
        self.habits(s, &now);
        let Some(was) = self.me.replace(now) else { return };
        let now = self.me.take().expect("just put there");
        let here = self.here(s);
        let on = |b: bool| if b { "switch_on" } else { "switch_off" };
        if was.mode != now.mode || was.station != now.station {
            if now.mode != Mode::Suit {
                self.play(s, "seat_in", here, 1.);
            } else {
                self.play(s, "seat_out", here, 1.);
            }
        } else if was.camera != now.camera || was.page != now.page {
            self.play(s, "key_press", here, 1.);
        }
        if was.tool != now.tool {
            let id = if now.tool == Tool::Hands { "hand_away" } else { "hand_draw" };
            self.play(s, id, here, 1.);
        }
        if was.carry != now.carry {
            self.play(s, if now.carry { "item_take" } else { "item_drop" }, here, 1.);
        }
        if was.pockets < now.pockets || was.back != now.back {
            self.play(s, "item_pocket", here, 1.);
        }
        if was.grab != now.grab {
            self.play(s, "scrap_grab", here, 1.);
        }
        match (was.hook, now.hook) {
            (None, Some(_)) => self.play(s, "hook_fire", here, 1.),
            (Some(false), Some(true)) => self.play(s, "hook_catch", here, 1.),
            (Some(_), None) => self.play(s, "hook_free", here, 1.),
            _ => {}
        }
        if was.suited != now.suited {
            self.play(s, if now.suited { "suit_on" } else { "suit_off" }, here, 1.);
        }
        let worst = was.parts.iter().zip(&now.parts).map(|(a, b)| a - b).fold(0f32, f32::max);
        let best = was.parts.iter().zip(&now.parts).map(|(a, b)| b - a).fold(0f32, f32::max);
        if worst > 0.25 {
            self.play(s, "hurt_heavy", here, 1.);
        } else if worst > 0.02 {
            self.play(s, "hurt_light", here, (0.5 + worst * 4.).min(1.));
        } else if best > 0.2 {
            self.play(s, "item_use", here, 1.);
        }
        if now.lost && !was.lost {
            self.play(s, "death", here, 1.);
        } else if now.out != was.out {
            self.play(s, if now.out { "black_out" } else { "wake_up" }, here, 1.);
        }
        if was.line != now.line {
            self.play(s, if now.line.is_some() { "radio_line" } else { "radio_end" }, here, 1.);
        }
        if let Some(k) = (0..was.modes.len()).find(|k| was.modes[*k] != now.modes[*k]) {
            self.play(s, on(now.modes[k]), here, 0.8);
        }
        if was.lamp != now.lamp {
            self.play(s, on(now.lamp), here, 0.7);
        }
        if was.lock != now.lock && now.mode != Mode::Suit {
            self.play(s, if now.lock { "lock_on" } else { "lock_off" }, here, 1.);
        }
        if now.loading && !was.loading {
            self.play(s, "weapon_reload", here, 1.);
        }
        if now.grips && !was.grips && now.mode == was.mode {
            self.play(s, "hand_grip", here, 1.);
        }
        if now.coasts && !was.coasts {
            self.play(s, "push_off", here, 1.);
        }
        if was.sawn > 0.85 && now.sawn < 0.1 && s.at_work() == Some(Tool::Saw) {
            self.play(s, "tool_saw_done", here, 1.);
        }
        if now.charges > was.charges && s.charges.last().is_some_and(|c| c.slot == s.slot && c.at.distance(s.pos) < 80.) {
            self.play(s, "charge_set", here, 1.);
        }
        if let (Some(a), Some(b)) = (was.contacts, now.contacts) {
            if b > a {
                self.play(s, "contact_new", here, 1.);
            }
        }
        // Money, and what the game says.
        if let (Some(a), Some(b)) = (was.bank, now.bank) {
            if b > a + 0.5 {
                self.play(s, "note_paid", here, 1.);
            } else if b < a - 0.5 {
                self.play(s, "note_spent", here, 1.);
            }
        }
        if now.remaining > was.remaining && !now.message.is_empty() {
            let text = now.message.as_str();
            if text.starts_with("LOCKED   /") {
                self.play(s, "door_denied", here, 1.);
            } else if text != was.message && !text.starts_with("HIT") && !text.starts_with("HULL HOLDS") {
                self.play(s, "note", here, 1.);
            }
        }
        // The station, and trips.
        let clamps = Spot { ship: Some(0), own: false, ..self.cell(s, s.girth.0.midpoint(s.girth.1)) };
        match (was.dock, now.dock) {
            (Some(false), Some(true)) => self.play(s, "dock_clamp", clamps, 1.),
            (Some(true), Some(false)) => self.play(s, "dock_release", clamps, 1.),
            _ => {}
        }
        if was.dock.is_some() && now.dock.is_some() {
            if (was.bridge.0 - now.bridge.0).abs() > 1e-4 {
                self.hold(s, "bridge_move", 0, clamps, 1., 1.);
            }
            if now.bridge.1 && !was.bridge.1 {
                self.play(s, "bridge_lock", clamps, 1.);
            }
        }
        match (was.leg, now.leg) {
            (Some(Leg::Spool), Some(Leg::Burn | Leg::Transit)) => self.play(s, "jump_go", here, 1.),
            (Some(_), None) => self.play(s, "jump_end", here, 1.),
            _ => {}
        }
        self.me = Some(now);
    }
    /// What goes on with them.
    fn habits(&mut self, s: &Sim, now: &Me) {
        let here = self.here(s);
        let c = &s.crew;
        let b = &c.health;
        match now.leg {
            Some(Leg::Spool) => self.hold(s, "jump_spool", 0, here, 1., 1.),
            Some(_) => self.hold(s, "jump_run", 0, here, 1., 1.),
            None => {}
        }
        if self.ear.dazed > 0. {
            self.hold(s, "ear_ring", 0, here, self.ear.dazed, 1.);
        }
        if now.lost {
            return;
        }
        match s.at_work() {
            Some(Tool::Laser) if s.beam > 0. => self.hold(s, "tool_laser", 0, here, 1., 1.),
            Some(Tool::Saw) if now.sawn > 0. => self.hold(s, "tool_saw", 0, here, 1., 1. - 0.12 * now.sawn),
            Some(Tool::Drill) if s.drilled().is_some() => self.hold(s, "tool_drill", 0, here, 1., 1.),
            Some(Tool::Foam) if s.foam.left > 0 && s.foam.globs.iter().any(|g| !g.missed) => {
                // Lower as it runs dry.
                let left = s.foam.left as f32 / FULL as f32;
                self.hold(s, "tool_foam", 0, here, 1., 0.9 + 0.1 * left);
            }
            Some(Tool::Foam) if s.foam.left == 0 => self.play(s, "tool_empty", here, 1.),
            Some(Tool::Weld) if s.weld.wire == 0 => self.play(s, "tool_empty", here, 1.),
            Some(Tool::Extinguisher) if !s.arms.spraying => self.play(s, "tool_empty", here, 1.),
            Some(t @ (Tool::Pistol | Tool::Shotgun)) if s.arms.rounds(t).all() == Rounds::default().all() && !now.loading => {
                self.play(s, "weapon_empty", here, 1.)
            }
            _ => {}
        }
        if s.arms.spraying {
            self.hold(s, "tool_extinguisher", 0, here, 1., 1.);
        }
        if now.hook == Some(true) && s.velocity.length() > 30. {
            self.hold(s, "hook_reel", 0, here, 1., 0.8 + (s.velocity.length() / 160.).min(1.) * 0.4);
        }
        if now.changing {
            self.hold(s, "suit_change", 0, here, 1., 1.);
        }
        if now.sealing.is_some() {
            self.hold(s, "seal_work", 0, here, 1., 1.);
        }
        if s.drifting() && !now.coasts {
            let id = if now.suited { "suit_jets" } else { "body_move" };
            self.hold(s, id, 0, here, 1., 1.);
        }
        let wind = s.draft();
        if wind > 3. {
            self.hold(s, "wind_rush", 0, here, (wind / 150.).sqrt().clamp(0.15, 1.2), 0.8 + (wind / 300.).min(0.5));
        }
        // Breath, and what else a body does.
        let synth = s.synth();
        let worst = b.parts[0].min(b.parts[1]);
        let runs = s.velocity.length() > RUNS && now.grounded;
        self.tired = (self.tired + self.dt * if runs { 0.12 } else { -0.08 }).clamp(0., 1.);
        let danger = (c.gasping / 30.).max(b.strain).max(1. - worst * 1.6).max(b.daze * 0.6);
        if synth {
            if self.ear.air < 0.5 {
                self.hold(s, "synth_idle", 0, here, 1., 1.);
            }
        } else {
            if c.gasping > 0. {
                self.hold(s, "breath_choke", 0, here, (0.5 + c.gasping / 20.).min(1.), 1.);
            } else if self.tired > 0.5 || danger > 0.35 {
                self.hold(s, "breath_hard", 0, here, if now.suited { 1. } else { 0.6 }, 1.);
            } else if now.suited {
                self.hold(s, "breath_suit", 0, here, 1., 1.);
            }
            if danger > 0.3 {
                self.hold(s, "heartbeat", 0, here, (danger * 1.3).min(1.), 0.9 + danger * 0.9);
            }
            if b.bare {
                self.hold(s, "hurt_vacuum", 0, here, 1., 1.);
            }
        }
        if b.burning {
            self.hold(s, "hurt_burn", 0, here, 1., 1.);
        }
        if s.scanning() && matches!(now.mode, Mode::Console(Role::Nav)) {
            self.hold(s, "scan_run", 0, here, 1., 1.);
        }
        if s.guiding().is_some() {
            self.hold(s, "torpedo_eye", 0, here, 1., 1.);
        }
    }
    /// Steps, of anybody who is near.
    fn watch_people(&mut self, s: &Sim) {
        let mut all = vec![(s.id, s.pos, s.velocity, s.footing.grounded, true)];
        let others = s.mate.iter().map(|m| &**m).chain(s.foes.iter().filter(|f| f.able()).map(|f| &f.person));
        let near = others.filter(|m| m.slot == s.slot && m.mode == Mode::Suit && m.pos.distance(s.pos) < 500.);
        all.extend(near.map(|m| (m.id, m.pos, m.velocity, m.footing.grounded, false)));
        for (id, pos, velocity, grounded, own) in all {
            if own && s.mode != Mode::Suit {
                continue;
            }
            let (was, mut far, mut air) = self.feet.get(&id).copied().unwrap_or((pos, 0., 0.));
            let went = pos.distance(was);
            let fast = velocity.length() > RUNS;
            let p = Spot { own, ..self.cell(s, pos - s.flight.attitude.inverse() * Vec3::ZERO) };
            if grounded {
                if air > 0.25 && went < 40. {
                    self.play(s, "step_land", p, 1.);
                    far = 0.;
                }
                air = 0.;
                far += if went < 40. { went } else { 0. };
                if far > if fast { STRIDE.1 } else { STRIDE.0 } {
                    far = 0.;
                    self.play(s, if fast { "step_run" } else { "step_walk" }, p, 1.);
                }
            } else {
                air += self.dt;
            }
            self.feet.insert(id, (pos, far, air));
        }
    }
    /// Rooms, and whatever a ship does by itself.
    fn surroundings(&mut self, s: &Sim) {
        let here = self.here(s);
        let e = (self.ear.air.min(1.), if self.ear.helmet { 0.3 } else { 1. });
        let room = s.bay();
        if s.on_station_deck() {
            self.hold(s, "station_tone", 0, here, e.0 * e.1, 1.);
        } else if s.derelict && room.is_some() {
            self.hold(s, "wreck_tone", 0, here, 1., 1.);
        } else if room.is_some_and(|i| s.cabin.as_ref().is_none_or(|c| c.aired(i))) {
            self.hold(s, "room_tone", 0, here, e.0 * e.1, 1.);
        }
        if room.is_some() || self.ear.touch {
            self.creak -= self.dt * (1. + 5. * self.scars(s)) * if s.derelict { 2. } else { 1. };
            if self.creak <= 0. {
                self.creak = 15. + 45. * self.chance();
                let at = self.somewhere(s);
                self.play(s, "hull_creak", at, 1.);
            }
        }
        self.spark -= self.dt;
        if self.spark <= 0. {
            self.spark = 1. + 5. * self.chance();
            let ship = &s.ship;
            let live = ship.supply && !ship.tripped;
            let broken = |p: &&nominal::ship::Pod| p.connected && !p.terminal && !p.wrecked && p.stats.get(Stat::Draw) > 0.;
            let all: Vec<Vec3> = ship.pods.iter().filter(broken).map(|p| p.center).collect();
            if live && !all.is_empty() {
                let at = all[self.roll() as usize % all.len()];
                self.play(s, "damage_sparks", self.cell(s, at), 1.);
            }
        }
        let rings = s.story().and_then(|t| t.call.as_ref()).is_some_and(|c| !c.open);
        if rings {
            self.play(s, "radio_ring", here, 1.);
        }
    }
    // Alarms.
    fn sound_alarms(&mut self, s: &Sim) {
        let aboard = s.bay().is_some() && !s.derelict;
        let mut ship = match () {
            _ if s.on_station_deck() || s.crew.lost => Vec::new(),
            _ if aboard => s.ship_alarms(s.slot),
            // Out there, their own ship is on the radio.
            _ if self.ear.radio => s.ship_alarms(0),
            _ => Vec::new(),
        };
        if s.at_station() {
            // The clamps have it, and all of this can be bought here.
            ship.retain(|a| !matches!(*a, "alarm_fuel_low" | "alarm_guard_empty" | "alarm_fuel_out"));
        }
        self.take_turns(s, 0, &ship);
        self.take_turns(s, 1, &s.suit_alarms());
    }
    /// One alarm after the other, so that each can be told apart: the one that is most
    /// overdue goes first.
    fn take_turns(&mut self, s: &Sim, which: usize, on: &[&'static str]) {
        let now = self.now;
        let here = self.here(s);
        let def = |id: &str| sounds::find(id).map(|i| &sounds::defs()[i]);
        let mut a = std::mem::take(&mut self.alarms[which]);
        a.on.retain(|id, _| on.contains(id));
        for id in on {
            if self.log && !a.on.contains_key(id) {
                println!("{now:8.2}  alarm  {id}");
            }
            a.on.entry(id).or_insert((now, now));
        }
        let urgent = on.iter().any(|id| def(id).is_some_and(|d| d.urgent));
        a.calm = if urgent { 0. } else { a.calm + self.dt };
        if a.urgent && a.calm > 1.2 && which == 0 {
            self.play(s, "alarm_clear", here, 1.);
            a.urgent = false;
        }
        a.urgent |= urgent;
        if now >= a.busy {
            let ready = a.on.iter().filter(|(_, t)| t.1 <= now);
            let next = ready.filter_map(|(id, t)| Some((*id, def(id)?, *t))).max_by(|x, y| {
                let late = |z: &(&str, &Def, (f32, f32))| (now - z.2 .1 + 0.05) / z.1.every.max(0.1);
                late(x).total_cmp(&late(y)).then(y.0.cmp(x.0))
            });
            if let Some((id, d, (since, _))) = next {
                let used = if d.urgent { 1. } else { ((now - since) / USED_TO).clamp(1., SELDOM) };
                let long = sounds::find(id).and_then(|i| self.store.take(i, 0)).map_or(0., |c| c.seconds());
                let wait = if d.once { f32::MAX } else { (d.every * used).max(long) };
                a.on.insert(id, (since, now + wait));
                a.busy = now + long + if long > 0. { 0.12 } else { 0. };
                self.play(s, id, here, 1.);
            }
        }
        self.alarms[which] = a;
    }
}
