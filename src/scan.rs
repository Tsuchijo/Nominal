//! What a scan finds out about the ship that is looked at. Any helm can tell its name,
//! how many people are aboard and what the hull looks like. A life sensor on the hull
//! also shows where they are, a system sensor what the ship is fitted with and what that
//! would fetch, and a defense sensor what its point defense covers.
use crate::{
    body::{Frame, FOE},
    encounter::{Link, Vessel},
    modules::System,
    salvage::SCRAP,
    sensors::{boxed, tiles_of, Key, Model},
    ship::{Device, Pod},
    sim::{Sim, DT},
    station::Place,
    systems::DENSITY,
    torpedo::{open, COVER},
    track::Target,
    tune::GUARD_RANGE,
};
use glam::{IVec3, Vec3};
/// Share of a part's cells that must be left for it to be worth its price.
const INTACT: f32 = 0.9;
/// Seconds between looks at what still works over there.
const LOOK: f32 = 1.;
/// Text rows at the right of the glass: the layers, two to a row, then the list, and how
/// many lines of that fit. Then the first column.
pub const LAYERS_AT: usize = 1;
pub const ROWS: (usize, usize) = (6, 9);
pub const RIGHT: f32 = 21.;
/// Seconds that it takes to scan a ship close by, and one far away.
const NEAR: f32 = 3.;
const FAR: f32 = 7.;
/// How near a click has to be to something on the model, in pixels.
const TOUCH: f32 = 7.;
/// What the model of another ship shows.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Layer {
    #[default]
    All,
    Crew,
    Weapons,
    Power,
    Doors,
    Value,
}
pub const LAYERS: [(Layer, &str); 6] = [
    (Layer::All, "ALL"),
    (Layer::Crew, "CREW"),
    (Layer::Weapons, "WEAPONS"),
    (Layer::Power, "SYSTEMS"),
    (Layer::Doors, "DOORS"),
    (Layer::Value, "VALUE"),
];
/// Something on that ship: a part or a room by its pod, a door, or a seam in a rock.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick {
    Part(usize),
    Room(usize),
    Door(usize),
    Seam(usize),
}
impl Pick {
    pub(crate) fn number(self) -> f32 {
        let (k, n) = match self {
            Pick::Part(n) => (0, n),
            Pick::Room(n) => (1, n),
            Pick::Door(n) => (2, n),
            Pick::Seam(n) => (3, n),
        };
        (k * 10000 + n) as f32
    }
}
/// One of the parts of a kind.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub pick: Pick,
    /// The middle of it, in cells of that ship.
    pub at: Vec3,
    /// Share of it that is left.
    pub left: f32,
    pub price: f32,
}
/// A line in the list beside the model.
#[derive(Clone, Debug)]
pub struct Line {
    pub name: String,
    pub note: String,
    pub hot: bool,
    /// What it stands for.
    pub picks: Vec<Pick>,
}
/// Parts of one kind.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: &'static str,
    pub weapon: bool,
    pub count: usize,
    /// How many are in one piece, and what those fetch together.
    pub whole: usize,
    pub price: f32,
    pub parts: Vec<Part>,
}
#[derive(Clone, Debug, Default)]
pub struct Survey {
    pub entries: Vec<Entry>,
    /// Of the hull, with everything in it.
    pub tonnes: f32,
    /// How much of that is rock or ore, and pays nothing as scrap.
    pub ore: f32,
}
impl Survey {
    pub fn total(&self) -> f32 {
        (self.tonnes - self.ore) * SCRAP + self.entries.iter().map(|e| e.price).sum::<f32>()
    }
}
impl Sim {
    /// Whether this ship has a sensor of a kind that works.
    fn fitted(&self, system: System) -> bool {
        let on = self.sensing() && self.ship.supply && !self.ship.tripped;
        let mut pods = self.ship.pods.iter();
        on && pods.any(|p| p.system == system && p.terminal && p.connected)
    }
    pub fn life_sensor(&self) -> bool {
        self.fitted(System::LifeSensor)
    }
    pub fn system_sensor(&self) -> bool {
        self.fitted(System::SystemSensor)
    }
    pub fn defense_sensor(&self) -> bool {
        self.fitted(System::DefenseSensor)
    }
    /// Point defense on the ship nearby that is switched on and loaded. Takes a
    /// defense sensor.
    pub fn guards(&self) -> Vec<&Pod> {
        let Some(o) = self
            .subject()
            .filter(|_| self.defense_sensor() && self.read())
        else {
            return Vec::new();
        };
        let all = o.ship.pods.iter().filter(|p| {
            p.system == System::PointDefense
                && p.rounds >= 1.
                && o.ship.live_at(Device::PointDefense, p.spec.id)
        });
        all.collect()
    }
    /// How many of those a torpedo has to get past if it comes from a place given
    /// in cells of this ship.
    pub fn guarded_from(&self, p: Vec3) -> usize {
        let (Some(o), Some(link)) = (self.subject(), self.subject_link()) else {
            return 0;
        };
        let at = link.point(p);
        let facing = |g: &&Pod| {
            let to = at - g.muzzle();
            let (far, way) = (to.length().min(GUARD_RANGE.get() * 20.), to.normalize_or_zero());
            way.dot(g.normal.as_vec3()) > COVER && open(&o.hull, g.muzzle(), way) >= far
        };
        self.guards().iter().filter(|g| facing(g)).count()
    }
    /// The ship that the sensors look at: the one they are locked onto, or else the
    /// nearest.
    pub fn subject(&self) -> Option<&Vessel> {
        if let Some(Target::Ship(n)) = self.lock {
            if let Some(o) = self.vessel(n) {
                return Some(o);
            }
        }
        let far = |o: &&Vessel| o.flight.pos.distance_squared(self.flight.pos);
        self.others().min_by(|a, b| far(a).total_cmp(&far(b)))
    }
    pub fn subject_link(&self) -> Option<Link> {
        Some(Link::new(&self.flight, &self.subject()?.flight))
    }
    /// Whether a scan has reached the ship nearby.
    pub fn read(&self) -> bool {
        let far = self.subject();
        let far = far.map(|o| o.flight.pos.distance(self.flight.pos));
        far.zip(self.scanned()).is_some_and(|(far, r)| far <= r)
    }
    /// What the sensors call the ship nearby.
    pub fn other_name(&self) -> &'static str {
        self.subject().map_or("", |o| self.name_for(o))
    }
    /// What they call any of the others.
    pub fn name_for(&self, o: &Vessel) -> &'static str {
        let docked = self.job.as_ref().is_some_and(|j| j.place == Place::Station);
        let known = o.mine || o.derelict || self.nav.knows(o.slot) || self.friendly(o.slot);
        if known || docked || self.at_depot() {
            o.name
        } else if self.more.is_empty() {
            "UNKNOWN SHIP"
        } else {
            // By their numbers, so that they can be told apart.
            const ALL: [&str; crate::encounter::SHIPS] = [
                "UNKNOWN SHIP",
                "UNKNOWN 1",
                "UNKNOWN 2",
                "UNKNOWN 3",
                "UNKNOWN 4",
                "UNKNOWN 5",
                "UNKNOWN 6",
                "UNKNOWN 7",
            ];
            ALL[o.slot]
        }
    }
    /// Whether a ship tells everybody that it is a friend. It takes power to do so.
    pub fn friendly(&self, slot: usize) -> bool {
        let running = crate::quest::State::Running;
        let friend = |e: &crate::story::Errand| e.ally() && e.place().state == running;
        self.sent().any(|s| s.0 == slot && friend(s.1))
    }
    /// How many are alive aboard it.
    pub fn head_count(&self) -> Option<usize> {
        let own = Target::Ship(self.subject()?.slot);
        let all = self.contacts();
        all.iter().find(|b| b.target == own)?.life
    }
    /// Where they are, in cells of that ship, and whether they are hostile. Takes a
    /// life sensor.
    pub fn located(&self) -> Vec<(Vec3, bool)> {
        let (Some(o), Some(link)) = (self.subject(), self.subject_link()) else {
            return Vec::new();
        };
        if !self.life_sensor() || !self.read() {
            return Vec::new();
        }
        let all = self.living().into_iter();
        let all = all.map(|(id, p)| (link.point(p), id >= FOE));
        all.filter(|p| o.ship.tile_pod(p.0).is_some()).collect()
    }
    /// The bodies that the life sensor shows through walls, in cells of this ship,
    /// and whether they are hostile. People on this ship are only of interest to
    /// the cameras `inside`.
    pub fn outlined(&self, inside: bool) -> Vec<(Frame, bool)> {
        let Some(reach) = self.scanned().filter(|_| self.life_sensor()) else {
            return Vec::new();
        };
        let alive: Vec<usize> = self.living().iter().map(|p| p.0).collect();
        let all = self.folk().into_iter();
        all.filter(|(id, f)| {
            let near = self.global(f.eye).distance(self.flight.pos) <= reach;
            let own = self.ship.tile_pod(f.eye).is_some();
            *id != self.id && near && alive.contains(id) && (inside || !own)
        })
        .map(|(id, f)| (f, id >= FOE))
        .collect()
    }
    /// The model of the ship nearby.
    pub fn other_model(&self) -> Option<Model> {
        Some(self.portrait(&self.other_tiles()))
    }
    /// Tiles with a room in them, or with anything in them for an asteroid.
    fn other_tiles(&self) -> Vec<(IVec3, usize)> {
        let Some(o) = self.subject() else {
            return Vec::new();
        };
        if !self.surveying_rock() {
            return tiles_of(&o.ship);
        }
        let all = o.shell.iter().map(|b| (*b / crate::parts::TILE, 0));
        all.collect()
    }
    /// What the system sensor found.
    pub fn survey_of_other(&self) -> Option<&Survey> {
        let same = self.subject().map(|o| o.slot) == self.nav.subject;
        let ready = same && self.system_sensor() && self.read();
        self.nav.survey.as_ref().filter(|_| ready)
    }
    /// One tick of the sensors, after the scan itself.
    pub(crate) fn step_scan(&mut self) {
        let reach = self.scanned().unwrap_or(-1.);
        let near = |o: &&Vessel| o.flight.pos.distance(self.flight.pos) <= reach;
        let near: Vec<usize> = self.others().filter(near).map(|o| o.slot).collect();
        near.into_iter().for_each(|n| self.nav.name(n));
        let read = self.read();
        let subject = self.subject().map(|o| (o.slot, o.flight.pos.distance(self.flight.pos)));
        if self.nav.subject != subject.map(|s| s.0) {
            (self.nav.look, self.nav.survey, self.nav.pick) = (0., None, None);
            self.nav.subject = subject.map(|s| s.0);
        }
        // Whatever the ship is locked onto gets a closer look, from bow to stern.
        if let Some((slot, far)) = subject {
            let aimed = self.lock == Some(Target::Ship(slot));
            let time = NEAR + (FAR - NEAR) * (far / crate::track::RANGE).min(1.);
            let depth = &mut self.nav.depth[slot];
            *depth = match read {
                true if aimed => (*depth + DT / time).min(1.),
                true => *depth,
                false => 0.,
            };
        }
        let shown = self.nav.close && self.page_open(crate::sensors::Page::Radar);
        if !read || !self.system_sensor() || !shown {
            (self.nav.look, self.nav.survey) = (0., None);
            return;
        }
        self.nav.look -= DT;
        if self.nav.look <= 0. {
            self.nav.look = LOOK;
            self.nav.survey = self.take_stock();
        }
    }
    /// How much of the ship that is looked at has been scanned, 0 to 1.
    pub fn depth(&self) -> f32 {
        let slot = self.subject().filter(|_| self.read()).map(|o| o.slot);
        slot.map_or(0., |s| self.nav.depth[s])
    }
    /// How far along that ship the scan has got, in its cells.
    pub fn swept(&self) -> f32 {
        let depth = self.depth();
        if depth >= 1. {
            return f32::INFINITY;
        }
        // Equipment sticks out past the rooms.
        let ends = self.other_tiles().into_iter().map(|t| t.0.z);
        let (lo, hi) = ends.fold((i32::MAX, i32::MIN), |(a, b), z| (a.min(z), b.max(z)));
        if lo > hi {
            return 0.;
        }
        let (lo, hi) = (lo as f32 * 64. - 64., hi as f32 * 64. + 128.);
        lo + (hi - lo) * depth
    }
    /// The room of that ship that a place is in, or right beside.
    fn other_room(&self, p: Vec3) -> Option<usize> {
        let ship = &self.subject()?.ship;
        ship.tile_pod(p)
    }
    /// The rooms on either side of a door over there.
    pub fn other_sides(&self, door: usize) -> [Option<usize>; 2] {
        let Some(h) = self.subject().and_then(|o| o.hatches.get(door)) else {
            return [None; 2];
        };
        let out = [Vec3::X, Vec3::Y, Vec3::Z][h.axis] * 20.;
        let c = h.center.as_vec3() + 0.5;
        [-1., 1.].map(|k| self.other_room(c + out * k))
    }
    pub fn other_room_name(&self, pod: usize) -> &'static str {
        self.subject().map_or("", |o| o.ship.pods[pod].spec.name)
    }
    /// Lowest and highest corner of one of its rooms, in tiles.
    pub fn other_box(&self, pod: usize) -> Option<(Vec3, Vec3)> {
        boxed(&self.other_tiles(), pod)
    }
    /// Kinds of parts that the layer shows, as far as the scan has got.
    pub fn shown_entries(&self) -> Vec<&Entry> {
        let Some(v) = self.survey_of_other() else { return Vec::new() };
        let (layer, end) = (self.nav.layer, self.swept());
        let wanted = |e: &&Entry| match layer {
            _ if self.surveying_rock() => true,
            Layer::All | Layer::Value => true,
            Layer::Weapons => e.weapon,
            Layer::Power => !e.weapon,
            Layer::Crew | Layer::Doors => false,
        };
        let there = |e: &&Entry| e.parts.iter().any(|p| p.at.z < end);
        v.entries.iter().filter(wanted).filter(there).collect()
    }
    /// The list beside the model.
    pub fn scan_lines(&self) -> Vec<Line> {
        let (Some(o), end) = (self.subject(), self.swept()) else {
            return Vec::new();
        };
        match self.nav.layer {
            Layer::Crew if !self.surveying_rock() => {
                let mut rooms: Vec<(usize, usize, bool)> = Vec::new();
                for (p, hostile) in self.located().into_iter().filter(|p| p.0.z < end) {
                    let Some(pod) = self.other_room(p) else { continue };
                    match rooms.iter_mut().find(|r| r.0 == pod) {
                        Some(r) => (r.1, r.2) = (r.1 + 1, r.2 | hostile),
                        None => rooms.push((pod, 1, hostile)),
                    }
                }
                rooms.sort_unstable();
                let line = |(pod, n, hot): (usize, usize, bool)| Line {
                    name: o.ship.pods[pod].spec.name.into(),
                    note: n.to_string(),
                    hot,
                    picks: vec![Pick::Room(pod)],
                };
                rooms.into_iter().map(line).collect()
            }
            Layer::Doors if !self.surveying_rock() => {
                if !self.system_sensor() {
                    return Vec::new();
                }
                let all = o.hatches.iter().enumerate();
                let all = all.filter(|(_, h)| (h.center.z as f32) < end);
                let line = |(i, h): (usize, &crate::hatch::Hatch)| {
                    let name = match (h.outer, self.other_sides(i)) {
                        (true, _) => "WAY IN",
                        (_, [Some(p), _] | [_, Some(p)]) => o.ship.pods[p].spec.name,
                        _ => "DOOR",
                    };
                    let note = match (h.dead, h.locked, h.closing) {
                        (true, ..) => "BROKEN",
                        (_, true, _) => "LOCKED",
                        (.., true) => "SHUT",
                        _ => "OPEN",
                    };
                    Line {
                        name: name.into(),
                        note: note.into(),
                        hot: h.locked || h.dead,
                        picks: vec![Pick::Door(i)],
                    }
                };
                let mut all: Vec<Line> = all.map(line).collect();
                // The ways in are what boarders look for.
                all.sort_by_key(|l| l.name != "WAY IN");
                all
            }
            layer => {
                let money = layer == Layer::Value || self.surveying_rock();
                let line = |e: &Entry| Line {
                    name: e.name.into(),
                    note: match money {
                        true => format!("{:.0}", e.price),
                        false => format!("{}/{}", e.whole, e.count),
                    },
                    hot: e.weapon,
                    picks: e.parts.iter().filter(|p| p.at.z < end).map(|p| p.pick).collect(),
                };
                self.shown_entries().into_iter().map(line).collect()
            }
        }
    }
    /// The line of what is picked, and the first one shown.
    pub fn listed_line(&self, all: &[Line]) -> (Option<usize>, usize) {
        let pick = self.nav.pick;
        let at = pick.and_then(|p| all.iter().position(|l| l.picks.contains(&p)));
        (at, at.map_or(0, |k| (k + 1).saturating_sub(ROWS.1)))
    }
    /// Pick a line, or the next thing that it stands for.
    pub(crate) fn pick_line(&mut self, n: usize) {
        let all = self.scan_lines();
        let Some(l) = all.get(n) else { return };
        let at = l.picks.iter().position(|p| Some(*p) == self.nav.pick);
        let next = at.map_or(0, |k| (k + 1) % l.picks.len());
        self.nav.pick = l.picks.get(next).copied();
    }
    /// To the first of the next line.
    pub(crate) fn next_line(&mut self, by: i32) {
        let all = self.scan_lines();
        if all.is_empty() {
            return;
        }
        let at = self.listed_line(&all).0;
        let at = at.map_or(if by < 0 { -1 } else { 0 }, |k| k as i32 + by);
        let at = at.rem_euclid(all.len() as i32) as usize;
        self.nav.pick = all[at].picks.first().copied();
    }
    /// The part that is picked, with what it is.
    pub fn picked_part(&self) -> Option<(&Entry, &Part)> {
        let pick = self.nav.pick?;
        let all = &self.survey_of_other()?.entries;
        all.iter().find_map(|e| Some((e, e.parts.iter().find(|p| p.pick == pick)?)))
    }
    /// Where something on that ship is, in its tiles.
    pub fn spot_of(&self, pick: Pick) -> Option<Vec3> {
        match pick {
            Pick::Room(pod) => self.other_box(pod).map(|(a, b)| (a + b) * 0.5),
            Pick::Door(i) => {
                let h = self.subject()?.hatches.get(i)?;
                Some((h.center.as_vec3() + 0.5) / 64.)
            }
            _ => {
                let all = self.survey_of_other()?.entries.iter().flat_map(|e| &e.parts);
                all.into_iter().find(|p| p.pick == pick).map(|p| p.at / 64.)
            }
        }
    }
    pub(crate) fn picked_at(&self) -> Option<Vec3> {
        self.spot_of(self.nav.pick?)
    }
    /// What is under a place on the glass while it shows another ship, in columns and
    /// rows.
    pub(crate) fn scan_key(&self, u: f32, v: f32) -> Option<Key> {
        let row = v as usize;
        if u < crate::track::LEFT {
            return match row {
                _ if row >= crate::track::LIST.0 + crate::track::FEW => Some(Key::Close(false)),
                _ => self.radar_pick(u, v).map(Key::Contact),
            };
        }
        if u >= RIGHT {
            if let Some(k) = row.checked_sub(LAYERS_AT).filter(|k| *k < 3) {
                let right = u >= (RIGHT + 32.) * 0.5;
                return Some(Key::Layer(LAYERS[k * 2 + right as usize].0));
            }
            let all = self.scan_lines();
            let at = row.checked_sub(ROWS.0).filter(|k| *k < ROWS.1)?;
            let at = at + self.listed_line(&all).1;
            return (at < all.len()).then_some(Key::Entry(at));
        }
        let (m, end) = (self.other_model()?, self.swept());
        let p = glam::Vec2::new(u, v) * 8.;
        let mut picks: Vec<Pick> = self.scan_lines().into_iter().flat_map(|l| l.picks).collect();
        picks.retain(|k| !matches!(k, Pick::Room(_)));
        let near = picks.into_iter().filter_map(|k| {
            let off = m.place(self.spot_of(k)?).0.distance(p);
            (off < TOUCH).then_some((off, k))
        });
        if let Some(b) = near.min_by(|a, b| a.0.total_cmp(&b.0)) {
            return Some(Key::Part(b.1));
        }
        if self.surveying_rock() {
            return None;
        }
        // Or else the room there, the one nearest to the viewer.
        let tiles = self.other_tiles().into_iter().filter_map(|(t, pod)| {
            let mid = t.as_vec3() + 0.5;
            let (at, near) = m.place(mid);
            let hit = at.distance(p) < m.size * 0.6 && mid.z * 64. < end;
            hit.then_some((near, pod))
        });
        let best = tiles.max_by(|a, b| a.0.total_cmp(&b.0))?;
        Some(Key::Part(Pick::Room(best.1)))
    }
    /// Whether the thing nearby is an asteroid.
    pub fn surveying_rock(&self) -> bool {
        self.mining_here() && self.subject().is_some_and(|o| o.derelict && o.slot <= 1)
    }
    fn take_stock(&self) -> Option<Survey> {
        let o = self.subject()?;
        let tonnes = o.hull.counts.iter().sum::<u32>() as f32 / DENSITY;
        if self.surveying_rock() {
            let one = |(k, at, t): (usize, Vec3, f32)| Entry {
                name: crate::asteroid::ORES[k].seam,
                weapon: false,
                count: 1,
                whole: 1,
                price: t * crate::asteroid::ORES[k].pay,
                parts: vec![Part {
                    pick: Pick::Seam(k),
                    at,
                    left: 1.,
                    price: t * crate::asteroid::ORES[k].pay,
                }],
            };
            let entries = crate::asteroid::seams(&o.hull).into_iter().map(one);
            return Some(Survey {
                entries: entries.collect(),
                tonnes,
                ore: tonnes,
            });
        }
        let mut entries: Vec<Entry> = Vec::new();
        for (pod, p) in o.ship.pods.iter().enumerate() {
            let weapon = p.system.weapon() || p.system == System::PointDefense;
            let plain = matches!(
                p.system,
                System::None
                    | System::Camera
                    | System::Floodlight
                    | System::Socket
                    | System::Bracket
                    | System::Crafter
                    | System::RepairStation
            );
            if plain && p.price <= 0. {
                continue;
            }
            // As much of it as was built has to be left.
            let left = p.core.map_or(1., |(lo, hi)| {
                let (mut built, mut left) = (0, 0);
                for z in lo.z..=hi.z {
                    for y in lo.y..=hi.y {
                        for x in lo.x..=hi.x {
                            let c = IVec3::new(x, y, z);
                            if crate::inside(c) && o.blueprint[crate::index(c)] != 0 {
                                built += 1;
                                left += (o.hull.get(c) != 0) as u32;
                            }
                        }
                    }
                }
                left as f32 / (built as f32).max(1.)
            });
            let left = if p.wrecked { 0. } else { left };
            let whole = !p.wrecked && (p.core.is_none() || left >= INTACT);
            let at = p.bounds.map_or(p.center, |(a, b)| (a + b).as_vec3() * 0.5);
            let k = entries.iter().position(|e| e.name == p.spec.name);
            let k = k.unwrap_or_else(|| {
                entries.push(Entry {
                    name: p.spec.name,
                    weapon,
                    count: 0,
                    whole: 0,
                    price: 0.,
                    parts: Vec::new(),
                });
                entries.len() - 1
            });
            let e = &mut entries[k];
            e.count += 1;
            let price = if whole { p.price } else { 0. };
            e.parts.push(Part { pick: Pick::Part(pod), at, left, price });
            if whole {
                e.whole += 1;
                e.price += p.price;
            }
        }
        // Weapons first, and then whatever is worth the most.
        entries.sort_by(|a, b| {
            let first = b.weapon.cmp(&a.weapon);
            first.then(b.price.total_cmp(&a.price))
        });
        Some(Survey {
            entries,
            tonnes,
            ore: 0.,
        })
    }
}
