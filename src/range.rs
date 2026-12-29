//! The gun range: any weapon or tool against a ship that stays where it is, with a
//! dummy in every room. Whoever is there can go back and forth between the firing
//! point and the target, and change the numbers in balance.toml as they shoot. It is
//! for one player only, since a second computer would not know of the changes.
use crate::{
    body::{Part, PARTS},
    encounter::Vessel,
    foe::{Foe, Mind},
    modules::{Module, Stat, System},
    pack::Pack,
    parts::Design,
    salvage::Fitting,
    sim::{Mode, Sim, Tool, DT, RADIUS},
    tune::{self, Num},
};
use glam::{IVec3, Quat, Vec3};
use std::path::{Path, PathBuf};
/// Slot of the ship that is shot at.
pub const TARGET: usize = 1;
/// A small ship around one weapon, which goes where the `*` is.
const POINT: &str = "COMMAND_DECK 0 0 0 0
HUB 0 0 3 0
HUB 0 0 4 0
HUB 0 1 3 0
ENGINE 1 0 3 0
AIRLOCK -1 0 3 1 0
@* 0 1 3 up 0 0 0
@WEAPONS_CONSOLE 0 0 3 port 3080 0 0
@REACTOR_UNIT_HEAVY 0 0 4 starboard 3080 2 0
@CAMERA_DOME 0 0 3 down 0 0 0
@RADIATOR 0 0 4 up 0 0
@RADIATOR 0 0 4 down 0 0
";
/// Metres between the firing point and the target, for ships and for people.
const FAR: [&[f32]; 2] = [&[20., 40., 80., 150., 300.], &[3., 6., 12., 25.]];
/// Most dummies, and ticks between looks at the damage.
const CROWD: usize = 16;
const LOOK: u32 = 10;
/// Something to try out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Arm {
    /// On a hull.
    Gun(Module),
    Hand(Tool),
    Charge,
}
impl Arm {
    /// All there are. A new weapon in modules/ is among them by itself.
    pub fn all() -> Vec<Arm> {
        let guns = crate::modules::all().filter(|m| m.system.weapon() && m.mount.is_some() && !m.retired);
        let guns = guns.filter(|m| point(*m).is_some()).map(Arm::Gun);
        let hand = [
            Tool::Pistol,
            Tool::Shotgun,
            Tool::Laser,
            Tool::Saw,
            Tool::Extinguisher,
            Tool::Weld,
            Tool::Foam,
        ];
        let hand = hand.into_iter().map(Arm::Hand);
        guns.chain(hand).chain([Arm::Charge]).collect()
    }
    pub fn name(self) -> &'static str {
        match self {
            Arm::Gun(m) => m.name,
            Arm::Charge => "BREACHING CHARGE",
            Arm::Hand(t) => match t {
                Tool::Hands => "HANDS",
                Tool::Laser => "LASER CUTTER",
                Tool::Foam => "FOAM SPRAYER",
                Tool::Saw => "MOUNT SAW",
                Tool::Weld => "REPAIR TOOL",
                Tool::Pistol => "PISTOL",
                Tool::Shotgun => "SHOTGUN",
                Tool::Extinguisher => "EXTINGUISHER",
            },
        }
    }
    /// The one with some text in its name, whatever the case and the spaces. Best is
    /// one that begins with it.
    pub fn find(text: &str) -> Option<Arm> {
        let plain = |t: &str| t.to_uppercase().replace([' ', '_', '-'], "");
        let want = plain(text);
        let at = |a: &Arm| {
            let id = match a {
                Arm::Gun(m) => plain(m.id).find(&want),
                _ => None,
            };
            [id, plain(a.name()).find(&want)].into_iter().flatten().min()
        };
        let all = Self::all().into_iter().filter_map(|a| Some((at(&a)?, a)));
        all.min_by_key(|x| x.0).map(|x| x.1).filter(|_| !want.is_empty())
    }
    /// The parts of balance.toml that matter to it, its own first.
    fn parts(self) -> &'static [&'static str] {
        match self {
            Arm::Gun(m) => match m.system {
                System::Chaingun => &["chaingun", "hull", "people"],
                System::Beam => &["beam", "hull", "people"],
                System::Torpedo => &["torpedo", "point_defense", "hull", "people"],
                System::Autocannon => &["autocannon", "hull", "people"],
                System::Artillery => &["artillery", "point_defense", "hull", "people"],
                System::Pulse => &["pulse_laser", "hull", "people"],
                System::Burstrail => &["burst_railgun", "railgun", "hull", "people"],
                System::Fragcannon => &["frag_cannon", "hull", "people"],
                _ => &["railgun", "hull", "people"],
            },
            Arm::Charge => &["charge", "hull", "people"],
            Arm::Hand(t) => match t {
                Tool::Pistol => &["pistol", "people"],
                Tool::Shotgun => &["shotgun", "people"],
                Tool::Laser => &["laser"],
                Tool::Saw => &["saw"],
                Tool::Extinguisher => &["extinguisher"],
                Tool::Weld => &["repair"],
                Tool::Foam => &["foam"],
                Tool::Hands => &[],
            },
        }
    }
    fn distances(self) -> &'static [f32] {
        FAR[!matches!(self, Arm::Gun(_)) as usize]
    }
}
/// The firing point with a weapon on it, if that fits there.
fn point(m: Module) -> Option<Design> {
    Design::from_text(&POINT.replace('*', m.id)).filter(|d| d.ready().is_ok())
}
/// What somebody has picked.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub arm: Arm,
    /// A file in ships/.
    pub target: String,
    /// Metres to it.
    pub far: f32,
    /// Quarter turns that it has made.
    pub turn: u8,
    /// Whether its point defense has any rounds.
    pub guard: bool,
}
impl Setup {
    pub fn new(arm: Arm, target: &str) -> Self {
        let mut s = Self { arm, target: target.into(), far: 0., turn: 1, guard: false };
        s.rearm(arm);
        s
    }
    /// Another weapon, at a distance that suits it.
    fn rearm(&mut self, arm: Arm) {
        self.arm = arm;
        let close = [System::Beam, System::Fragcannon];
        let close = matches!(arm, Arm::Gun(m) if close.contains(&m.system));
        self.far = arm.distances()[!close as usize];
    }
}
/// One line of the list of numbers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row {
    Num(Num),
    /// Of the module, in its own file.
    Stat(Stat),
}
/// Somebody to shoot at, and how they are.
#[derive(Clone, Debug)]
pub struct Dummy {
    pub id: usize,
    pub room: &'static str,
    pub suited: bool,
    /// What is left of head and torso, whichever is less, and limbs out of action.
    pub left: f32,
    pub limbs: usize,
    pub out: bool,
    pub bleeds: bool,
    /// What killed them, after how many shots, and seconds from the first.
    pub dead: Option<(&'static str, u32, f32)>,
}
/// What has become of the target.
#[derive(Clone, Default, Debug)]
pub struct Toll {
    /// Cells gone from the ship, whether shot away or broken off, and all it had.
    pub cells: u32,
    pub whole: u32,
    /// The part of that since the trigger was last pressed.
    pub last: u32,
    /// Rooms without air, of those that had any.
    pub airless: usize,
    pub rooms: usize,
    pub fires: usize,
    /// Modules that are damaged, worst first, 1 being gone.
    pub modules: Vec<(&'static str, f32)>,
}
pub struct Range {
    pub setup: Setup,
    pub rows: Vec<Row>,
    /// The row that the keys change.
    pub row: usize,
    /// The project whose files it reads and writes, if there is one.
    pub root: Option<PathBuf>,
    /// Changed since they were last saved.
    pub unsaved: bool,
    pub dummies: Vec<Dummy>,
    pub toll: Toll,
    /// Fired so far, and seconds since the first.
    pub shots: u32,
    pub time: f32,
    begun: bool,
    held: bool,
    ticks: u32,
    /// Stats of the module that differ from its file.
    stats: Vec<(Stat, f32)>,
    /// Equipment on the target, for the saw.
    pub(crate) mounts: Vec<Fitting>,
    /// Where things stay: place and turn of both ships.
    still: [(Vec3, Quat); 2],
    /// The last place on the target that something tore open.
    pub(crate) struck: Option<Vec3>,
    /// Where people with hand tools stand on or beside the target, and look.
    stand: (Vec3, Vec3),
    /// Rooms that had air.
    aired: Vec<Vec3>,
    /// At the firing point rather than looking at the damage.
    pub firing: bool,
}
impl Range {
    fn set_rows(&mut self) {
        let parts = self.setup.arm.parts().iter();
        let mut rows: Vec<Row> = Vec::new();
        for (k, p) in parts.enumerate() {
            rows.extend(tune::part(p).map(Row::Num));
            if let (0, Arm::Gun(m)) = (k, self.setup.arm) {
                let own = [Stat::Rounds, Stat::Shot, Stat::Toughness];
                let own = own.into_iter().filter(|s| m.stats(0).get(*s) > 0.);
                rows.extend(own.map(Row::Stat));
            }
        }
        self.rows = rows;
    }
    fn module(&self) -> Option<Module> {
        match self.setup.arm {
            Arm::Gun(m) => Some(m),
            _ => None,
        }
    }
    /// A stat of the module as it is now.
    fn stat(&self, s: Stat) -> f32 {
        let own = self.stats.iter().find(|x| x.0 == s).map(|x| x.1);
        own.unwrap_or_else(|| self.module().map_or(0., |m| m.stats(0).get(s)))
    }
    /// How a line of the list reads: heading, name, number, whether it differs from
    /// what the game was built with, and what it means.
    pub fn read(&self, r: Row) -> (&'static str, &'static str, String, bool, &'static str) {
        match r {
            Row::Num(n) => (n.part(), n.key(), n.text(), n.get() != n.built(), n.note()),
            Row::Stat(s) => {
                let info = &crate::modules::STATS[s as usize];
                let v = self.stat(s);
                let was = self.module().map_or(v, |m| m.stats(0).get(s));
                let note = match s {
                    Stat::Rounds => "Shots until it has to be loaded",
                    Stat::Shot => "Megawatts while it fires",
                    _ => "Divides the size of hits on it",
                };
                ("module", info.key, tune::written(v, v.fract() == 0.), v != was, note)
            }
        }
    }
    /// Write everything into the files of the project.
    fn save(&mut self) -> Result<(), String> {
        let root = self.root.as_deref().ok_or("RUN IT INSIDE THE PROJECT TO SAVE")?;
        let say = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
        let path = root.join("balance.toml");
        let text = std::fs::read_to_string(&path).map_err(|e| say(&path, e))?;
        let mut files = vec![(path, tune::store(&text))];
        if let Some(m) = self.module().filter(|_| !self.stats.is_empty()) {
            let dir = root.join("modules");
            let all = std::fs::read_dir(&dir).map_err(|e| say(&dir, e))?;
            let all = all.flatten().map(|f| f.path());
            let mut all = all.filter(|p| p.extension().is_some_and(|e| e == "toml"));
            let found = all.find_map(|p| {
                let mut text = std::fs::read_to_string(&p).ok()?;
                for (s, v) in &self.stats {
                    let key = crate::modules::STATS[*s as usize].key;
                    text = restat(&text, m.id, key, &tune::written(*v, v.fract() == 0.))?;
                }
                Some((p, text))
            });
            files.push(found.ok_or_else(|| format!("NO PLACE FOR THE STATS OF {} IN MODULES/", m.id))?);
        }
        for (p, text) in files {
            // Never half a file.
            let part = p.with_extension("part");
            std::fs::write(&part, text).map_err(|e| say(&part, e))?;
            std::fs::rename(&part, &p).map_err(|e| say(&p, e))?;
        }
        self.unsaved = false;
        Ok(())
    }
}
/// The text of a file in modules/ with one stat of a module changed. None if that
/// module is not in it.
pub fn restat(text: &str, id: &str, key: &str, value: &str) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let trim = |l: &str| l.split_whitespace().collect::<String>();
    let own = format!("id=\"{id}\"");
    let at = lines.iter().position(|l| trim(l) == own)?;
    let after = lines[at + 1..].iter().position(|l| l.starts_with("[["));
    let end = after.map_or(lines.len(), |n| at + 1 + n);
    let Some(k) = (at..end).find(|k| trim(&lines[*k]).starts_with("stats={")) else {
        lines.insert(at + 1, format!("stats = {{ {key} = {value} }}"));
        return Some(lines.join("\n") + "\n");
    };
    let (open, close) = (lines[k].find('{')?, lines[k].find('}')?);
    let inner = lines[k][open + 1..close].split(',').map(str::trim);
    let mut all: Vec<String> = inner.filter(|s| !s.is_empty()).map(str::to_owned).collect();
    let new = format!("{key} = {value}");
    match all.iter().position(|s| s.split('=').next().is_some_and(|n| n.trim() == key)) {
        Some(i) => all[i] = new,
        None => all.push(new),
    }
    let rest = lines[k][close..].to_owned();
    lines[k] = format!("{}{{ {} {rest}", &lines[k][..open], all.join(", "));
    Some(lines.join("\n") + "\n")
}
/// Keys of the range.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    /// Between the firing point and the damage.
    Switch,
    /// Along each list, forward or back.
    Arm(i32),
    Target(i32),
    Far(i32),
    /// Turn the target by a quarter.
    Turn,
    Guard,
    Row(i32),
    /// Change the number in the row, in steps.
    Change(i32),
    /// That number as the game was built.
    Undo,
    Save,
    /// A whole target, with the same numbers.
    Reset,
}
fn along<T: PartialEq + Clone>(all: &[T], now: &T, by: i32) -> T {
    let at = all.iter().position(|x| x == now).unwrap_or(0) as i32;
    all[(at + by).rem_euclid(all.len() as i32) as usize].clone()
}
impl Sim {
    /// Begin at the range, with the numbers in the files of a project if there is
    /// one. The second part is what is wrong with those.
    pub fn begin_range(setup: Setup, root: Option<PathBuf>) -> Result<(Self, Vec<String>), String> {
        tune::reset();
        let file = root.as_ref().and_then(|r| std::fs::read_to_string(r.join("balance.toml")).ok());
        let faults = file.map_or(Vec::new(), |t| tune::load(&t));
        let s = Self::set_up(setup, root, Vec::new(), false)?;
        Ok((s, faults))
    }
    fn set_up(setup: Setup, root: Option<PathBuf>, stats: Vec<(Stat, f32)>, unsaved: bool) -> Result<Self, String> {
        let design = crate::quest::ship(&setup.target).flatten();
        let design = design.ok_or(format!("there is no ship \"{}\"", setup.target))?;
        let gun = match setup.arm {
            Arm::Gun(m) => m,
            // Nobody uses it, but there has to be somewhere to come from.
            _ => crate::modules::module("RAIL_TURRET"),
        };
        let own = point(gun).ok_or(format!("{} does not fit at the firing point", gun.name))?;
        let mut s = Self::from_design(&own);
        s.name = "FIRING POINT";
        s.autopilot = false;
        s.crew.suited = true;
        s.items.clear();
        s.back = None;
        let mut t = Self::from_design(&design);
        t.name = "TARGET";
        t.slot = TARGET;
        t.mine = false;
        t.peace = true;
        t.autopilot = false;
        t.flight.attitude = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2 * setup.turn as f32);
        if !setup.guard {
            let guards = t.ship.pods.iter_mut().filter(|p| p.system == System::PointDefense);
            guards.for_each(|p| p.rounds = 0.);
        }
        let mounts = crate::salvage::fittings(&t);
        // Its middle straight ahead of the barrel, and its near side at the distance.
        let far = if matches!(setup.arm, Arm::Gun(_)) { setup.far } else { FAR[0][1] };
        let eye = s.global(s.guns[0].pivot);
        let away = 200.;
        t.flight.pos = eye - Vec3::Z * away;
        s.join(Vessel::from(t));
        s.nav.name(TARGET);
        let hit = s.strike(s.local(eye), Vec3::NEG_Z, away * 40.).filter(|h| h.ship == TARGET);
        let near = hit.map_or(away, |h| h.range * 0.05);
        let still = {
            let o = s.others_mut().next().expect("the target");
            o.flight.pos.z += near - far;
            (o.flight.pos, o.flight.attitude)
        };
        let own = (s.flight.pos, s.flight.attitude);
        // Air and power come up on the first tick.
        s.tick();
        let mut r = Range {
            setup,
            rows: Vec::new(),
            row: 0,
            root,
            unsaved,
            dummies: Vec::new(),
            toll: Toll::default(),
            shots: 0,
            time: 0.,
            begun: false,
            held: false,
            ticks: 0,
            stats,
            mounts,
            still: [own, still],
            struck: None,
            stand: (Vec3::ZERO, Vec3::ZERO),
            aired: Vec::new(),
            firing: true,
        };
        r.set_rows();
        s.aboard(TARGET, |s| {
            r.toll.whole = s.hull.counts.iter().sum();
            r.dummies = s.stand_dummies();
            let aired = |c: &Vec3| s.around(*c, 0.).pressure > crate::body::BARE;
            r.aired = s.room_middles().into_iter().filter(aired).collect();
            r.stand = s.find_stand(&r);
        });
        s.range = Some(Box::new(r));
        s.fit_stats();
        s.aboard(TARGET, |s| s.look_over());
        s.go_shoot();
        s.notify(match s.range.as_ref().map(|r| r.setup.arm) {
            Some(Arm::Charge) => "4 SETS THE CHARGE ON THE WALL AHEAD",
            _ => "F3 TAKES YOU TO THE TARGET AND BACK",
        });
        s.remaining = 6.;
        Ok(s)
    }
    fn room_middles(&self) -> Vec<Vec3> {
        let rooms = self.ship.pods.iter().filter(|p| p.bounds.is_none());
        let rooms = rooms.map(|p| p.center + 0.5);
        rooms.filter(|c| self.indoors(*c) && !self.hull.solid_at(*c, RADIUS + 1.)).collect()
    }
    /// One person in every room of the ship in front, every other one in a suit.
    fn stand_dummies(&mut self) -> Vec<Dummy> {
        let rooms = self.room_middles();
        let mut out = Vec::new();
        for (k, at) in rooms.into_iter().take(CROWD).enumerate() {
            let mut p = self.stranger(crate::body::FOE + k);
            p.pos = at;
            p.head = Quat::from_rotation_y(k as f32 * 2.4);
            p.tool = Tool::Hands;
            p.belt = [None; 2];
            // Nobody else would last where there is no air.
            let airless = self.around(at, 0.).pressure <= crate::body::BARE;
            p.crew.suited = k % 2 == 1 || airless;
            out.push(Dummy {
                id: p.id,
                room: self.ship.tile_pod(at).map_or("", |i| self.ship.pods[i].spec.name),
                suited: p.crew.suited,
                left: 1.,
                limbs: 0,
                out: false,
                bleeds: false,
                dead: None,
            });
            let mut f = Foe::new(p, Mind::dummy());
            f.friend = true;
            self.foes.push(f);
        }
        out
    }
    /// Where to stand for a hand tool, and what to look at, in cells of the target.
    fn find_stand(&mut self, r: &Range) -> (Vec3, Vec3) {
        let people: Vec<Vec3> = self.foes.iter().map(|f| f.person.pos).collect();
        let people = if people.is_empty() { self.room_middles() } else { people };
        let first = people.first().copied().unwrap_or(self.flight.pivot);
        let want = r.setup.far * 20.;
        let free = |s: &Sim, p: Vec3| !s.hull.solid_at(p, RADIUS + 1.);
        match r.setup.arm {
            Arm::Gun(_) => (first, first),
            Arm::Hand(Tool::Saw) => {
                let gear = self.ship.pods.iter().filter(|p| p.bounds.is_some() && !p.inside);
                let mut spots = gear.map(|p| (p.center + p.normal.as_vec3() * 45., p.center));
                let spot = spots.find(|(at, _)| free(self, *at));
                spot.unwrap_or((first, first))
            }
            Arm::Hand(Tool::Laser) | Arm::Charge => {
                let mut best: Option<(f32, Vec3, Vec3)> = None;
                for c in &people {
                    for d in IVec3::AXES.into_iter().flat_map(|a| [a.as_vec3(), -a.as_vec3()]) {
                        // Beside the middle, where there may be a hatch.
                        let c = &(*c + d.any_orthonormal_vector() * 18.);
                        let from = *c + d * 400.;
                        let Some(at) = self.hull.pick_within(from, -d, 400.) else { continue };
                        let eye = at + d * 34.;
                        let deep = at.distance(*c);
                        if free(self, eye) && best.is_none_or(|b| deep < b.0) {
                            best = Some((deep, eye, at));
                        }
                    }
                }
                best.map_or((first, first), |b| (b.1, b.2))
            }
            // Something to mend, in an outer wall, seen from beside whoever is there.
            Arm::Hand(Tool::Weld | Tool::Foam) => {
                let sides = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
                let spots = self.room_middles().into_iter().flat_map(|c| sides.map(|d| (c + d.cross(Vec3::Y) * 14., d)));
                let mut spots = spots.filter_map(|(eye, d)| {
                    let w = self.hull.pick_within(eye, d, 45.)?;
                    let out = w + d * 24.;
                    let open = self.ship.tile_pod(out).is_none() && w.distance(eye) > 16.;
                    (open && free(self, eye) && self.indoors(eye)).then_some((eye, w, d))
                });
                let Some((eye, w, d)) = spots.next() else {
                    return (first, first);
                };
                drop(spots);
                self.hull.cut(w - d * 4., w + d * 24., 5.);
                self.crack();
                (eye, w)
            }
            Arm::Hand(t) => {
                // The longest clear line to somebody, up to the distance picked.
                let mut best = (0., first, first);
                for c in &people {
                    for k in 0..32 {
                        let d = Quat::from_rotation_y(k as f32 * std::f32::consts::TAU / 32.) * Vec3::Z;
                        let open = self.hull.pick_within(*c, d, want + 12.);
                        let mut far = open.map_or(want, |p| (p.distance(*c) - 12.).min(want));
                        while far > best.0 + 1. {
                            let p = c + d * far;
                            if free(self, p) && self.indoors(p) {
                                best = (far, p, *c);
                                break;
                            }
                            far -= 4.;
                        }
                    }
                }
                let (_, eye, at) = best;
                if t == Tool::Extinguisher {
                    self.ignite(at - Vec3::Y * 12., Vec3::NEG_Y);
                }
                (eye, at)
            }
        }
    }
    /// Stats that have been changed, on every module of that kind.
    fn fit_stats(&mut self) {
        let Some(r) = &self.range else { return };
        let Some(m) = r.module() else { return };
        let all = r.stats.clone();
        let fit = |s: &mut Sim| {
            for p in s.ship.pods.iter_mut().filter(|p| p.spec.name == m.name && p.system == m.system) {
                all.iter().for_each(|(k, v)| p.stats.set(*k, *v));
            }
        };
        fit(self);
        self.visit_all(fit);
    }
    fn stand_at(&mut self, at: Vec3, to: Vec3) {
        self.mode = Mode::Suit;
        self.pos = at;
        self.velocity = Vec3::ZERO;
        self.head = crate::camera::level((to - at).normalize_or(Vec3::NEG_Z));
        self.footing.reset();
    }
    /// To the weapon, ready to fire.
    fn go_shoot(&mut self) {
        let Some(r) = &mut self.range else { return };
        r.firing = true;
        let (arm, stand) = (r.setup.arm, r.stand);
        if let Arm::Gun(_) = arm {
            if self.slot != 0 {
                self.carry = None;
                self.board_ship(0);
            }
            self.velocity = Vec3::ZERO;
            self.belt = [None; 2];
            self.tool = Tool::Hands;
            return self.take_gun(0);
        }
        if self.slot != TARGET {
            self.board_ship(TARGET);
        }
        self.stand_at(stand.0, stand.1);
        self.equip();
    }
    fn equip(&mut self) {
        if let Some(Arm::Hand(t)) = self.range.as_ref().map(|r| r.setup.arm) {
            if !self.has(t) {
                self.arms.take_full(t);
            }
            self.belt = [Some(t), None];
            self.tool = t;
        }
    }
    /// Aboard the target, by the last hole in it.
    fn go_look(&mut self) {
        let Some(r) = &mut self.range else { return };
        r.firing = false;
        let struck = r.struck;
        if self.slot != TARGET {
            self.mode = Mode::Suit;
            self.board_ship(TARGET);
        }
        let to = struck.unwrap_or_else(|| {
            let near = self.foes.iter().map(|f| f.person.pos).next();
            near.unwrap_or(self.flight.pivot)
        });
        // The nearest room with a clear view of it, or else the nearest there is.
        let mut rooms = self.room_middles();
        rooms.sort_by(|a, b| a.distance(to).total_cmp(&b.distance(to)));
        let people: Vec<Vec3> = self.foes.iter().filter(|f| f.person.slot == TARGET).map(|f| f.person.pos).collect();
        let sides = [Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X, Vec3::ZERO];
        let spots = rooms.iter().take(6).flat_map(|c| sides.map(|d| *c + d * 18.));
        let spots: Vec<Vec3> = spots.filter(|p| !self.hull.solid_at(*p, RADIUS + 1.)).collect();
        let clear = |p: &&Vec3| {
            let way = to - **p;
            let far = way.length();
            let d = way.normalize_or_zero();
            // Nobody in the way either, bodies being below the eyes.
            let blocked = people.iter().any(|q| {
                let q = *q - Vec3::Y * 6. - **p;
                q.distance(d * q.dot(d).clamp(0., far)) < 11.
            });
            far > 20. && !blocked && self.hull.pick_within(**p, way, far - 1.).is_none()
        };
        let apart = |p: &Vec3| people.iter().map(|q| q.distance(*p)).fold(200., f32::min);
        let roomy = || spots.iter().take(5).max_by(|a, b| apart(a).total_cmp(&apart(b)));
        let at = spots.iter().find(clear).or_else(roomy).copied();
        self.stand_at(at.unwrap_or(to + Vec3::Y * 60.), to);
        self.equip();
    }
    /// Do what a key of the range is for. Gives back another game if everything
    /// starts afresh.
    pub fn range_key(&mut self, k: Key) -> Option<Sim> {
        let r = self.range.as_mut()?;
        let mut next = r.setup.clone();
        let mut say = String::new();
        match k {
            Key::Switch => {
                if r.firing {
                    self.go_look();
                } else {
                    self.go_shoot();
                }
                return None;
            }
            Key::Row(by) => {
                let n = r.rows.len().max(1) as i32;
                r.row = (r.row as i32 + by).rem_euclid(n) as usize;
                return None;
            }
            Key::Change(_) | Key::Undo => {
                let row = *r.rows.get(r.row)?;
                match (row, k) {
                    (Row::Num(n), Key::Change(by)) => n.nudge(by as f32),
                    (Row::Num(n), _) => n.set(n.built()),
                    (Row::Stat(s), _) => {
                        let was = r.module()?.stats(0).get(s);
                        let whole = s == Stat::Rounds;
                        let v = match k {
                            Key::Change(by) => tune::nudged(r.stat(s), was, whole, by as f32),
                            _ => was,
                        };
                        let v = v.clamp(if whole { 1. } else { was * 0.02 }, was * 20.);
                        r.stats.retain(|x| x.0 != s);
                        r.stats.push((s, v));
                    }
                }
                r.unsaved = true;
                self.fit_stats();
                return None;
            }
            Key::Save => {
                say = match r.save() {
                    Ok(()) => "SAVED   /   THE GAME HAS THESE FROM ITS NEXT BUILD ON".into(),
                    Err(why) => format!("NOT SAVED   /   {why}"),
                };
            }
            Key::Arm(by) => next.rearm(along(&Arm::all(), &next.arm, by)),
            Key::Target(by) => {
                let mut all = crate::quest::ships();
                all.retain(|s| crate::quest::ship(s).flatten().is_some());
                next.target = along(&all, &next.target, by);
            }
            Key::Far(by) => next.far = along(next.arm.distances(), &next.far, by),
            Key::Turn => next.turn = (next.turn + 1) % 4,
            Key::Guard => next.guard = !next.guard,
            Key::Reset => {}
        }
        if k == Key::Save {
            self.notify(say);
            self.remaining = 6.;
            return None;
        }
        // Stats belong to one module, and are lost along with it unless saved.
        let same = next.arm == r.setup.arm;
        let stats = if same { r.stats.clone() } else { Vec::new() };
        let row = if same { r.row } else { 0 };
        match Self::set_up(next, r.root.clone(), stats, r.unsaved) {
            Ok(mut s) => {
                s.range.as_mut().expect("the range").row = row;
                Some(s)
            }
            Err(why) => {
                self.notify(why.to_uppercase());
                None
            }
        }
    }
    /// Remember where the target was torn open, best on the inside.
    pub(crate) fn note_hole(&mut self, a: Vec3, b: Vec3) {
        if self.slot != TARGET {
            return;
        }
        let way = (b - a).normalize_or_zero() * 6.;
        let inner = [b + way, a - way].into_iter().find(|p| self.indoors(*p));
        if let Some(r) = &mut self.range {
            r.struck = inner.or(r.struck).or(Some(a));
        }
    }
    /// Something was fired.
    pub(crate) fn count_shot(&mut self) {
        if self.id >= crate::body::FOE {
            return;
        }
        if let Some(r) = &mut self.range {
            r.shots += 1;
            r.begun = true;
        }
    }
    /// One tick of the range, after everything else.
    pub(crate) fn step_range(&mut self) {
        let Some(mut r) = self.range.take() else { return };
        // Nothing moves the ships.
        let slot = self.slot;
        let own = (slot, &mut self.flight);
        let others = self.other.iter_mut().chain(&mut self.more).map(|o| (o.slot, &mut o.flight));
        for (n, f) in std::iter::once(own).chain(others) {
            (f.pos, f.attitude) = r.still[n];
            (f.velocity, f.omega) = (Vec3::ZERO, Vec3::ZERO);
        }
        // Whoever looks on comes to no harm, and never runs out.
        self.crew.lost = false;
        self.crew.health = Default::default();
        self.foam.left = crate::foam::FULL;
        self.weld.wire = crate::weld::SPOOL;
        if self.has(Tool::Weld) {
            self.back = Some(Pack::plate());
        }
        self.restock_arms();
        if self.has(Tool::Extinguisher) && self.arms.bottle <= 0. {
            self.arms.take_full(Tool::Extinguisher);
        }
        let work = self.input.trigger && r.firing;
        if work && !r.held {
            r.toll.last = r.toll.cells;
        }
        r.held = work;
        r.begun |= work && matches!(r.setup.arm, Arm::Hand(_));
        if r.begun {
            r.time += DT;
        }
        if r.setup.arm == Arm::Charge && self.charges.is_empty() {
            let kind = crate::modules::catalog().items.iter().position(|i| i.charge);
            self.back = kind.map(|kind| Pack { kind, left: 0 });
        }
        if slot == 0 {
            for g in &self.guns {
                let p = &mut self.ship.pods[g.pod];
                if p.rounds < 1. {
                    p.rounds = p.stats.get(Stat::Rounds).floor();
                }
            }
        }
        r.ticks += 1;
        let look = r.ticks % LOOK == 0;
        self.range = Some(r);
        if look {
            self.try_aboard(TARGET, |s| s.look_over());
        }
    }
    /// Take stock of the target, which has to be in front.
    fn look_over(&mut self) {
        let Some(mut r) = self.range.take() else { return };
        for d in &mut r.dummies {
            let Some(f) = self.foes.iter().find(|f| f.person.id == d.id) else { continue };
            let c = &f.person.crew;
            let h = &c.health;
            d.left = h.part(Part::Head).min(h.part(Part::Torso));
            let limb = |p: &&Part| !matches!(p, Part::Head | Part::Torso) && !h.works(**p);
            d.limbs = PARTS.iter().filter(limb).count();
            d.out = h.out();
            d.bleeds = h.bleed > 0.;
            if c.lost && d.dead.is_none() {
                d.dead = Some((h.cause, r.shots, r.time));
            }
        }
        let now: u32 = self.hull.counts.iter().sum();
        let t = &mut r.toll;
        t.whole = t.whole.max(now);
        t.cells = t.whole - now;
        t.fires = self.fires.len();
        t.rooms = r.aired.len();
        let gone = |c: &&Vec3| self.around(**c, 0.).pressure < crate::body::BARE;
        t.airless = r.aired.iter().filter(gone).count();
        let ruin = tune::HULL_RUIN.get();
        t.modules.clear();
        for p in &self.ship.pods {
            let hurt = if p.wrecked || p.bounds.is_some() && !p.terminal {
                1.
            } else {
                (p.scars / (p.built as f32 * ruin).max(1.)).min(0.99)
            };
            if hurt > 0.005 {
                t.modules.push((p.spec.name, hurt));
            }
        }
        t.modules.sort_by(|a, b| b.1.total_cmp(&a.1));
        self.range = Some(r);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_stat_changes_in_its_own_module_only() {
        let text = "[[module]]\nid = \"A\"\nstats = { mass = 1, rounds = 6 }\n\n[[module]]\nid = \"B\"\nstats = { mass = 2 } # heavy\n\n[[module]]\nid = \"C\"\nname = \"C\"\n";
        let b = restat(text, "B", "rounds", "9").unwrap();
        assert_eq!(b, text.replace("{ mass = 2 }", "{ mass = 2, rounds = 9 }"));
        let a = restat(text, "A", "rounds", "9").unwrap();
        assert_eq!(a, text.replace("rounds = 6", "rounds = 9"));
        let c = restat(text, "C", "rounds", "9").unwrap();
        assert!(c.contains("id = \"C\"\nstats = { rounds = 9 }"));
        assert_eq!(restat(text, "D", "rounds", "9"), None);
    }
}
