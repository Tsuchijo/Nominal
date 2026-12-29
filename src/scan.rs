//! What a scan finds out about the ship nearby. Any helm can tell its name and how
//! many people are aboard. A life sensor on the hull also shows where they are,
//! a system sensor what the ship is fitted with and what that would fetch, and a
//! defense sensor what its point defense covers.
use crate::{
    body::{Frame, FOE},
    encounter::{Link, Vessel},
    modules::System,
    salvage::SCRAP,
    sensors::{boxed, tiles_of, Model},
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
/// Text rows of the list on the glass: the first, and how many.
pub const ROWS: (usize, usize) = (14, 8);
/// Every sensor on the hull of the gunship, for tests and pictures.
pub const EXAMPLE: &str = "\n@LIFE_SENSOR 2 0 3 down 0 0 0\n@SYSTEM_SENSOR -1 0 3 up 0 0 0\n@DEFENSE_SENSOR 1 0 3 up 0 0 0\n";
/// Parts of one kind.
#[derive(Clone, Debug)]
pub struct Entry {
    pub name: &'static str,
    pub weapon: bool,
    pub count: usize,
    /// How many are in one piece, and what those fetch together.
    pub whole: usize,
    pub price: f32,
    /// Where they are, in cells of that ship.
    pub at: Vec<Vec3>,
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
    /// Its rooms, in tiles.
    pub fn other_rooms(&self) -> Vec<(Vec3, Vec3)> {
        if let Some(o) = self.subject().filter(|_| self.surveying_rock()) {
            // Close around it.
            let all = || o.shell.iter().copied();
            let ends = all().reduce(IVec3::min).zip(all().reduce(IVec3::max));
            let ends = ends.map(|(a, b)| (a.as_vec3() / 64., (b + 8).as_vec3() / 64.));
            return ends.into_iter().collect();
        }
        let tiles = self.other_tiles();
        let mut pods: Vec<usize> = tiles.iter().map(|t| t.1).collect();
        pods.sort_unstable();
        pods.dedup();
        pods.into_iter().filter_map(|p| boxed(&tiles, p)).collect()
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
        let subject = self.subject().map(|o| o.slot);
        if self.nav.subject != subject {
            (self.nav.look, self.nav.survey) = (0., None);
            self.nav.subject = subject;
        }
        if !read || !self.system_sensor() || !self.page_open(crate::sensors::Page::Scan) {
            (self.nav.look, self.nav.survey) = (0., None);
            return;
        }
        self.nav.look -= DT;
        if self.nav.look <= 0. {
            self.nav.look = LOOK;
            self.nav.survey = self.take_stock();
        }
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
                at: vec![at],
            };
            let entries = crate::asteroid::seams(&o.hull).into_iter().map(one);
            return Some(Survey {
                entries: entries.collect(),
                tonnes,
                ore: tonnes,
            });
        }
        let mut entries: Vec<Entry> = Vec::new();
        for p in &o.ship.pods {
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
            let whole = !p.wrecked
                && p.core.is_none_or(|(lo, hi)| {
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
                    left as f32 >= built as f32 * INTACT
                });
            let at = p.bounds.map_or(p.center, |(a, b)| (a + b).as_vec3() * 0.5);
            let k = entries.iter().position(|e| e.name == p.spec.name);
            let k = k.unwrap_or_else(|| {
                entries.push(Entry {
                    name: p.spec.name,
                    weapon,
                    count: 0,
                    whole: 0,
                    price: 0.,
                    at: Vec::new(),
                });
                entries.len() - 1
            });
            let e = &mut entries[k];
            e.count += 1;
            e.at.push(at);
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
    /// The line of the list that is picked, and the first one shown.
    pub fn listed_part(&self) -> (usize, usize) {
        let n = self.nav.survey.as_ref().map_or(0, |s| s.entries.len());
        let at = self.nav.pick.min(n.max(1) - 1);
        (at, (at + 1).saturating_sub(ROWS.1))
    }
}
