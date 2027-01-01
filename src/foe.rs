//! The crew of a hostile ship, and everybody else who is not a player. Each of them is a person like the players, with
//! the same body, suit and tools, and everything they do goes through the same
//! controls. This file only decides what they want. Whoever dies leaves their
//! station empty, and a ship without a crew is a wreck.
use crate::{
    boarding::Order,
    body::{Frame, Part, FOE},
    encounter::Crew,
    flight::{Input, Motion},
    locker::THIN,
    maths::{asin, atan2},
    modules::{Stat, System},
    ship::Role,
    sim::{Mode, Sim, Tool, DT, RADIUS},
    story::Errand,
    torpedo::noise,
    tune::{AUTO_SPEED, BURST_SPEED, CHAIN_SPEED, FRAG_LIFE, FRAG_SPEED, HEAVY_SPEED, PULSE_REACH, RAIL_SPEED},
};
use glam::{IVec3, Quat, Vec3};
use std::collections::{HashMap, VecDeque};
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Duty {
    Pilot,
    Gunner,
    /// Puts out fires, patches holes and loads the guns.
    Engineer,
    #[default]
    Marine,
}
impl Duty {
    pub fn name(self) -> &'static str {
        match self {
            Duty::Pilot => "PILOT",
            Duty::Gunner => "GUNNER",
            Duty::Engineer => "ENGINEER",
            Duty::Marine => "MARINE",
        }
    }
}
// Everything to adjust for gameplay balance.
/// How far away they see a repair bot, in cells.
const BOTS_SEEN: f32 = 180.;
/// Seconds to react to somebody who comes into view, and how far they see.
const REACT: f32 = 0.55;
const SIGHT: f32 = 420.;
/// How good a crew is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Skill {
    /// How far off gunners aim in metres.
    miss: f32,
    /// How far off they aim with a weapon in hand, in radians. It gets down to `STEADY`
    /// of that after `SETTLE` seconds with somebody in view.
    hand: f32,
    /// They begin this many times further off, and take these seconds to find the
    /// range.
    wild: f32,
    ranging: f32,
    /// Seconds between slugs and between torpedoes.
    patience: f32,
    tubes: f32,
    engineers: usize,
    /// In suits from the start, but for those at a console, and marines lend a hand with
    /// repairs.
    veteran: bool,
}
pub const REGULAR: Skill = Skill {
    miss: 9.,
    hand: 0.055,
    wild: 3.,
    ranging: 25.,
    patience: 3.,
    tubes: 22.,
    engineers: 2,
    veteran: false,
};
pub const VETERAN: Skill = Skill {
    miss: 7.,
    hand: 0.04,
    wild: 2.,
    ranging: 15.,
    patience: 2.4,
    tubes: 16.,
    engineers: 3,
    veteran: true,
};
impl Default for Skill {
    fn default() -> Self {
        REGULAR
    }
}
/// Medkits and spare bottles of oxygen that each of them carries, and the seconds
/// it takes to use a medkit.
const KITS: u32 = 2;
const BOTTLES: u32 = 2;
const TREAT: f32 = 2.5;
/// Seconds between looks at what is broken, and at who is missing from a station.
const SURVEY: f32 = 2.;
const MUSTER: f32 = 1.5;
/// Seconds between looks at which side to turn toward the target, and the steps in
/// which the pilot goes around the ship for that.
const TACK: f32 = 4.5;
const AROUND: (i32, i32) = (24, 12);
/// Pressure that a room needs before anyone takes their suit off to work in it. A full one
/// has 0.2.
const HOMELY: f32 = 0.15;
/// Share of the rooms without air at which a ship that cannot fly stops shooting.
const SPENT: f32 = 0.75;
/// Radians per second that they can turn, and how close to the mark counts.
const SWING: f32 = 2.6;
const BEAD: f32 = 0.05;
const STEADY: f32 = 0.5;
const SETTLE: f32 = 5.;
/// Seconds that they are behind somebody who moves, and that gunners are behind a ship
/// that changes course.
const LAG: f32 = 0.12;
const NOTICE: f32 = 1.2;
/// Seconds of shooting and of pause.
const BURST: (f32, f32) = (1.1, 0.8);
/// Seconds that they look for somebody who got out of sight.
const HUNT: f32 = 14.;
/// Range the pilot likes, in metres, and speed around the target in metres per
/// second.
const STANDOFF: f32 = 85.;
const CIRCLE: f32 = 9.;
/// How far off a ship stays that comes alongside, in metres.
const BESIDE: f32 = 48.;
/// How far ships that do not fight each other keep apart, in metres.
const APART: f32 = 70.;
/// Seconds between looks at which ship to go for.
const CHOOSE: f32 = 2.;
/// How fast a gunner swings a gun.
const TRAIN: f32 = 0.55;
/// Seconds after arriving before anyone opens fire.
pub const TRUCE: f32 = 8.;
/// Seconds before they look again for a way to where there was none.
const RETRY: f32 = 8.;
/// Seconds to load a gun by hand.
const LOADING: f32 = 6.;
/// Spacing of the places a route can go through, in cells.
const STEP: i32 = 8;
/// Somebody who is not a player. Not all of them are enemies.
pub struct Foe {
    /// The ship whose crew they are.
    pub home: usize,
    pub person: Crew,
    pub mind: Mind,
    /// Never fights, whatever happens.
    pub friend: bool,
    /// Rides along on the crew's ship.
    pub rides: bool,
    /// The task and scenario they belong to, and who of its people they are.
    pub uid: u32,
    pub quest: usize,
    pub cast: Option<usize>,
    /// What they have been told to do, which comes before their duty.
    pub(crate) order: Option<Order>,
    /// The item that they carry off, and the one that they are after.
    pub(crate) loot: Option<u32>,
    pub(crate) wants: Option<u32>,
}
/// What one of them is up to.
#[derive(Default)]
pub struct Mind {
    pub duty: Duty,
    /// Pod whose console they work.
    post: Option<usize>,
    path: Vec<Vec3>,
    /// Last place they passed on it.
    from: Option<Vec3>,
    /// Where the path leads, and seconds until they think again.
    goal: Option<Vec3>,
    think: f32,
    /// Seconds without getting anywhere.
    stuck: f32,
    /// Places there was no way to, and seconds until they try those again.
    cut_off: Vec<Vec3>,
    retry: f32,
    /// Where they last saw somebody, and how long ago.
    seen: Option<(Vec3, f32)>,
    /// Seconds with somebody in view, and into a burst.
    alert: f32,
    burst: f32,
    /// Seconds until the next slug, and until the next torpedo.
    wait: f32,
    tubes: f32,
    /// Error of the present burst, and seconds spent shooting at the target.
    miss: Vec3,
    ranging: f32,
    /// Error of the present burst with a weapon in hand, up to 1 each way, where they think
    /// the one they shoot at is, and how fast they think that the target ship goes.
    shake: Vec3,
    track: Option<Vec3>,
    course: Option<Vec3>,
    loading: f32,
    skill: Skill,
    /// Loads the guns before patching holes.
    loader: bool,
    kits: u32,
    bottles: u32,
    healing: f32,
    /// Something broken to see to, and seconds until they look for more.
    chore: Option<Vec3>,
    survey: f32,
    /// The side a pilot turns toward the target, in ship axes.
    bow: Option<Vec3>,
    /// Hardly anyone else is left, so boarders matter more than any station.
    last: bool,
    /// Orders, while it is their turn.
    told: Option<Order>,
    /// The people of their ship are at peace with the players.
    peace: bool,
    /// Only there to be shot at, on the range.
    dummy: bool,
}
/// How few have to be left for all of them to go after boarders.
const LAST: usize = 2;
impl Mind {
    pub(crate) fn dummy() -> Self {
        Self { dummy: true, ..Default::default() }
    }
    /// Nobody expects them back at their station for now.
    pub(crate) fn leave_post(&mut self) {
        self.post = None;
        self.duty = Duty::Marine;
        self.path.clear();
        self.goal = None;
    }
}
impl Foe {
    pub(crate) fn new(person: Crew, mind: Mind) -> Self {
        Self {
            home: person.slot,
            person,
            mind,
            friend: false,
            rides: false,
            uid: 0,
            quest: 0,
            cast: None,
            order: None,
            loot: None,
            wants: None,
        }
    }
    /// They put their weapons down and wait in their suits, since nobody looks after the
    /// air any more.
    pub(crate) fn surrender(&mut self) {
        self.friend = true;
        self.order = Some(Order::Stay);
        self.mind.leave_post();
        let p = &mut self.person;
        p.mode = Mode::Suit;
        p.crew.changing = None;
        p.crew.suited = true;
        p.belt = [None, None];
        p.tool = Tool::Hands;
    }
    /// Still in the fight.
    pub fn able(&self) -> bool {
        let c = &self.person.crew;
        !c.lost && !c.health.out() && c.health.hands() > 0
    }
}
/// Turn for looking along `way`.
fn facing(way: Vec3) -> Quat {
    crate::camera::level(way.normalize_or(Vec3::NEG_Z))
}
fn swing(from: Quat, to: Quat, most: f32) -> Quat {
    let angle = from.angle_between(to);
    if angle <= most {
        to
    } else {
        from.slerp(to, most / angle).normalize()
    }
}
impl Sim {
    /// Put a crew aboard the ship in front.
    pub(crate) fn man_ship(&mut self, hands: usize, skill: Skill) {
        let slot = self.slot;
        self.foes.retain(|f| f.person.slot != slot);
        let first = self.next_id();
        let pods = &self.ship.pods;
        let of = |r: Role| {
            let all = pods.iter().enumerate();
            all.filter(move |(_, p)| p.spec.role == r).map(|(i, _)| i)
        };
        let helm = of(Role::Bridge).next();
        let guns: Vec<usize> = of(Role::Weapons).collect();
        let mut jobs = vec![(Duty::Pilot, helm)];
        jobs.extend(guns.into_iter().map(|g| (Duty::Gunner, Some(g))));
        jobs.extend((0..skill.engineers).map(|_| (Duty::Engineer, None)));
        let loader = jobs.len() - skill.engineers;
        while jobs.len() < hands {
            jobs.push((Duty::Marine, None));
        }
        jobs.truncate(hands);
        let rooms: Vec<Vec3> = pods
            .iter()
            .filter(|p| p.bounds.is_none())
            .map(|p| p.center + 0.5)
            .filter(|c| !self.hull.solid_at(*c, RADIUS + 1.))
            .collect();
        for (k, (duty, post)) in jobs.into_iter().enumerate() {
            let mut person = self.stranger(first + k);
            let seat = post.map(|p| self.ship.pods[p].mount.seat);
            let spare = rooms.get(k * 3 % rooms.len().max(1)).copied();
            person.pos = seat.or(spare).unwrap_or(self.ship.pods[0].center);
            person.head = Quat::IDENTITY;
            if let Some(p) = post {
                person.station = p;
                person.mode = Mode::Console(self.ship.pods[p].spec.role);
                person.head = self.ship.pods[p].mount.facing;
            }
            let gun = match duty {
                Duty::Marine if k % 2 == 0 => Tool::Shotgun,
                _ => Tool::Pistol,
            };
            person.arms.take(gun, None);
            person.arms.take(Tool::Extinguisher, None);
            person.belt = [Some(gun), None];
            person.tool = gun;
            // Marines are ready to go outside.
            person.crew.suited = duty == Duty::Marine || skill.veteran && post.is_none();
            let mind = Mind {
                duty,
                post,
                think: 0.1 * k as f32,
                wait: k as f32,
                tubes: 6.,
                skill,
                loader: (loader..loader + skill.engineers.div_ceil(2)).contains(&k),
                kits: KITS,
                bottles: BOTTLES,
                ..Default::default()
            };
            self.foes.push(Foe::new(person, mind));
        }
    }
    /// A number for one more person.
    fn next_id(&self) -> usize {
        let last = self.foes.iter().map(|f| f.person.id + 1).max();
        last.unwrap_or(FOE).max(FOE)
    }
    /// Somebody new on the ship in front, with nothing in hand.
    pub(crate) fn stranger(&self, id: usize) -> Crew {
        let mut person = Crew::from(self);
        person.id = id;
        person.slot = self.slot;
        person.input = Input::default();
        person.velocity = Vec3::ZERO;
        person.crew = Default::default();
        person.assist = true;
        person.carry = None;
        person.grab = None;
        person.hook = None;
        person.back = None;
        person.pockets = Default::default();
        person.talk = None;
        person.guest = false;
        person.arms = Default::default();
        person.mode = Mode::Suit;
        person.message.clear();
        person
    }
    /// Give the crew aboard the ship in front the names of a scenario, and put
    /// those who have a room of their own there.
    pub(crate) fn cast_crew(&mut self, uid: u32, quest: usize, site: &str, friend: bool) {
        let slot = self.slot;
        for f in self.foes.iter_mut().filter(|f| f.person.slot == slot) {
            (f.uid, f.quest, f.friend) = (uid, quest, friend);
        }
        let q = &crate::quest::quests()[quest];
        let named: Vec<usize> = (0..q.people.len())
            .filter(|k| q.people[*k].at == site)
            .collect();
        let own: Vec<usize> = (0..self.foes.len())
            .filter(|i| self.foes[*i].person.slot == slot)
            .collect();
        // From the end, so that the stations stay manned as long as possible.
        for (k, i) in named.into_iter().zip(own.into_iter().rev()) {
            self.foes[i].cast = Some(k);
            let Some(at) = q.people[k].room.as_ref().and_then(|r| self.room_called(r, k)) else {
                continue;
            };
            let f = &mut self.foes[i];
            f.mind.leave_post();
            f.person.mode = Mode::Suit;
            f.person.pos = at;
            f.order = Some(Order::Stay);
        }
    }
    /// Whether the station has a room of a name.
    pub(crate) fn aboard_station(&self, name: &str) -> bool {
        let ship = if self.slot == 1 { Some(&self.ship) } else { self.vessel(1).map(|o| &o.ship) };
        ship.is_some_and(|s| s.pods.iter().any(|p| p.bounds.is_none() && p.spec.name.eq_ignore_ascii_case(name)))
    }
    /// A place in the room of a name, a little to one side.
    fn room_called(&self, name: &str, k: usize) -> Option<Vec3> {
        let mut pods = self.ship.pods.iter().filter(|p| p.bounds.is_none());
        let at = pods.find(|p| p.spec.name.eq_ignore_ascii_case(name))?.center + 0.5;
        let off = [
            Vec3::new(-12., 0., -8.),
            Vec3::new(12., 0., 8.),
            Vec3::new(12., 0., -8.),
            Vec3::new(-12., 0., 8.),
            Vec3::ZERO,
        ];
        let free = |o: Vec3| !self.hull.solid_at(at + o, RADIUS + 1.);
        let mut all = (0..off.len()).map(|n| off[(n + k) % off.len()]);
        Some(at + all.find(|o| free(*o)).unwrap_or(Vec3::ZERO))
    }
    /// One of a scenario's people takes their place on the ship in front.
    pub(crate) fn post_person(&mut self, uid: u32, quest: usize, k: usize) {
        let mut person = self.stranger(self.next_id());
        let p = &crate::quest::quests()[quest].people[k];
        let room = p.room.as_ref().and_then(|r| self.room_called(r, k));
        let hall = self.ship.pods[0].mount.spawn;
        let hall = hall.unwrap_or(self.ship.pods[0].center + 0.5);
        person.pos = room.unwrap_or(hall + Vec3::new(-16., 0., -20.));
        person.head = Quat::IDENTITY;
        person.tool = Tool::Hands;
        person.belt = [None, None];
        let mut f = Foe::new(person, Mind::default());
        (f.uid, f.quest, f.cast, f.friend) = (uid, quest, Some(k), true);
        f.order = Some(Order::Stay);
        self.foes.push(f);
    }
    /// Whether the people of a ship have nothing against the players.
    pub fn peace_of(&self, slot: usize) -> bool {
        match slot {
            0 => true,
            n if n == self.slot => self.peace,
            n => self.vessel(n).is_some_and(|o| o.peace),
        }
    }
    /// Enemies still able to fight.
    pub fn enemies(&self) -> usize {
        let foe = |f: &&Foe| f.able() && !f.friend && !self.peace_of(f.home);
        self.foes.iter().filter(foe).count()
    }
    /// The same for one ship's crew, wherever they are.
    pub fn enemies_of(&self, slot: usize) -> usize {
        let foe = |f: &&Foe| f.home == slot && f.able() && !f.friend;
        match self.peace_of(slot) {
            true => 0,
            false => self.foes.iter().filter(foe).count(),
        }
    }
    /// Which side a ship is on: the crew's, or against it. None for whoever keeps
    /// out of it.
    fn stand(slot: usize, derelict: bool, peace: bool, e: &Option<Errand>) -> Option<bool> {
        match e {
            _ if slot == 0 => Some(true),
            _ if derelict => None,
            _ if !peace => Some(false),
            Some(e) if e.ally() && !e.down => Some(true),
            _ => None,
        }
    }
    fn own_stand(&self) -> Option<bool> {
        Self::stand(self.slot, self.derelict, self.peace, &self.errand)
    }
    /// Whether another ship is on the same side as the one in front.
    pub(crate) fn sided_with(&self, slot: usize) -> bool {
        let there = self.vessel(slot);
        let there = there.and_then(|o| Self::stand(slot, o.derelict, o.peace, &o.errand));
        slot == self.slot || there.is_some() && there == self.own_stand()
    }
    /// The nearest ship that this one is at war with. Rather the one it has picked
    /// already.
    fn pick_prey(&self) -> Option<usize> {
        let own = self.own_stand()?;
        let far = |o: &crate::encounter::Vessel| {
            let far = o.flight.pos.distance(self.flight.pos);
            far * if self.prey == Some(o.slot) { 0.7 } else { 1. }
        };
        let all = self.others().filter(|o| {
            // Nothing gets through rock.
            let stand = Self::stand(o.slot, o.derelict, o.peace, &o.errand);
            !o.stone && stand == Some(!own)
        });
        let all = all.map(|o| (far(o), o.slot));
        all.min_by(|a, b| a.0.total_cmp(&b.0)).map(|o| o.1)
    }
    /// Whether the ship in front holds its fire for now.
    fn truce(&self) -> bool {
        self.truce > 0. || self.prey.is_none() || self.nav.dark || self.trip().is_some()
    }
    /// What the pilot of the ship in front does with it, if it is not the crew's and
    /// one is at the helm.
    pub(crate) fn enemy_helm(&mut self) -> Option<Input> {
        let slot = self.slot;
        if slot == 0 {
            return None;
        }
        let helm = Mode::Console(Role::Bridge);
        let there = |f: &&Foe| f.person.mode == helm && f.person.slot == slot && f.able();
        let at = self.foes.iter().find(there)?;
        let bow = at.mind.bow.unwrap_or(Vec3::NEG_Z);
        let still = Input {
            brake: true,
            ..Default::default()
        };
        if let Some(i) = self.escort() {
            return Some(i);
        }
        if self.truce() {
            return Some(still);
        }
        let Some(o) = self.prey.and_then(|n| self.vessel(n)) else {
            return Some(still);
        };
        let f = &self.flight;
        // They go by where they saw it last.
        let to = self.hunch().unwrap_or(o.flight.pos) - f.pos;
        let (range, way) = (to.length(), to.normalize_or(Vec3::Z));
        let here = f.attitude.inverse() * way;
        let goal = (f.attitude * Quat::from_rotation_arc(bow, here)).normalize();
        if self.peace {
            // Friends stay where they were told to, and turn their guns the right way.
            self.flight.goal = Some(goal);
            self.flight.free = false;
            return Some(still);
        }
        // Around the target rather than straight at it, and never quite evenly.
        let level = if way.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
        let side = way.cross(level).normalize_or(Vec3::X);
        let weave = crate::maths::sin(self.timer * 0.23);
        let round = side * CIRCLE + side.cross(way) * (weave * CIRCLE * 0.6);
        let near = ((range - STANDOFF) * 0.25).clamp(-14., 22.);
        let want = o.flight.velocity + way * near + round + self.elbow_room(o.slot);
        let push = f.attitude.inverse() * (want - f.velocity) * 0.5;
        self.flight.goal = Some(goal);
        self.flight.free = false;
        Some(Input {
            axes: push.clamp_length_max(1.),
            ..Default::default()
        })
    }
    /// Speed away from every ship that is too close, but for the one that this one
    /// flies around.
    fn elbow_room(&self, but: usize) -> Vec3 {
        let all = self.others().filter(|o| o.slot != but);
        all.fold(Vec3::ZERO, |sum, o| {
            let off = self.flight.pos - o.flight.pos;
            let close = (APART - off.length()).max(0.);
            sum + off.normalize_or(Vec3::Y) * close * 0.35
        })
    }
    /// How somebody who means no harm flies the ship in front.
    fn escort(&mut self) -> Option<Input> {
        use crate::story::Fly;
        let here = self.errand?;
        if here.fly == Fly::Away {
            return Some(Input::default());
        }
        if !self.peace {
            return None;
        }
        let o = self.vessel(0)?;
        let f = &self.flight;
        let to = o.flight.pos - f.pos;
        let (range, way) = (to.length(), to.normalize_or(Vec3::Z));
        let want = match here.fly {
            Fly::Near => {
                let near = way * ((range - BESIDE) * 0.2).clamp(-6., 26.);
                o.flight.velocity + near + self.elbow_room(0)
            }
            _ => return None,
        };
        let push = f.attitude.inverse() * (want - f.velocity) * 0.5;
        let goal = (f.attitude
            * Quat::from_rotation_arc(Vec3::NEG_Z, f.attitude.inverse() * way))
        .normalize();
        self.flight.goal = Some(goal);
        self.flight.free = false;
        Some(Input {
            axes: push.clamp_length_max(1.),
            ..Default::default()
        })
    }
    /// One tick of everyone aboard the ship in front who is not a player.
    pub(crate) fn step_foes(&mut self, motion: &Motion) {
        let slot = self.slot;
        if !self.foes.iter().any(|f| f.person.slot == slot) {
            return;
        }
        let home = slot != 0 && !self.at_station() && self.range.is_none();
        // Not all ships at once.
        let turn = self.timer + 0.37 * slot.saturating_sub(1) as f32;
        let there = self.prey.is_some_and(|n| self.vessel(n).is_some_and(|o| !o.derelict));
        if home && (!there || turn % CHOOSE < DT) {
            self.prey = self.pick_prey();
        }
        if home {
            self.look_out();
        }
        // Players they might see.
        let mut prey: Vec<(usize, Frame)> = self.folk();
        prey.retain(|(id, _)| *id < FOE);
        let mut up = Vec::new();
        for (id, f) in prey {
            if self.body_of(id).is_some_and(|c| !c.lost) {
                up.push(f);
            }
        }
        if home && turn % MUSTER < DT {
            self.fill_posts();
            self.shut_leaks();
            self.reset_power();
        }
        let pilot = |f: &Foe| f.mind.duty == Duty::Pilot && f.person.slot == slot;
        let pilot = self.foes.iter().position(pilot);
        if let Some(i) = pilot.filter(|_| home && self.prey.is_some()) {
            if self.foes[i].mind.bow.is_none() || turn % TACK < DT {
                let bow = self.best_side(self.foes[i].mind.bow);
                self.foes[i].mind.bow = Some(bow);
            }
        }
        for i in 0..self.foes.len() {
            if self.foes[i].person.slot != slot {
                continue;
            }
            let from = self.foes[i].home;
            // They do not shoot while they wait for an answer.
            let peace = self.peace_of(from) || self.offering(from);
            self.foes[i].mind.peace = peace;
            self.foes[i].mind.last = !peace && self.enemies_of(from) <= LAST;
            let order = self.foes[i].order.take();
            let calm = self.foes[i].friend || peace;
            let order = self.with_foe(i, |s, mind| {
                s.step_foe(mind, order, calm, &up, motion);
                std::mem::take(&mut mind.told)
            });
            self.foes[i].order = order;
            self.carry_loot(i);
        }
    }
    /// What somebody makes off with stays in their hands until they are dead, out
    /// cold, or somebody takes it from them.
    fn carry_loot(&mut self, i: usize) {
        let Some(id) = self.foes[i].loot else { return };
        let slot = self.slot;
        let Some(k) = self.items.iter().position(|x| x.id == id) else {
            self.foes[i].loot = None;
            return;
        };
        let held = self.carry == Some(k);
        let held = held || self.mate_aboard().is_some_and(|m| m.carry == Some(k));
        let f = &self.foes[i];
        if held || !f.able() || f.person.slot != slot {
            self.foes[i].loot = None;
            return;
        }
        let (at, head, v) = (f.person.pos, f.person.head, f.person.velocity);
        let x = &mut self.items[k];
        x.slot = None;
        x.pos = at + head * Vec3::new(0., -3., -(x.half() + 9.));
        x.rotation = head;
        x.velocity = v;
        x.spin = Vec3::ZERO;
    }
    /// Somebody at the panel sets a tripped breaker again, with less on it if that is
    /// what there is power for.
    fn reset_power(&mut self) {
        use crate::ship::Device;
        if !self.ship.tripped || self.prey.is_none() || noise(self.ordnance.roll()) < 0.6 {
            return;
        }
        for device in [
            Device::Floodlight,
            Device::Beam,
            Device::Pulse,
            Device::PointDefense,
        ] {
            for i in 0..self.ship.circuits.len() {
                let wanted = self.ship.circuits.iter().filter(|c| c.requested);
                let load: f32 = wanted.map(|c| c.mw).sum();
                let c = &mut self.ship.circuits[i];
                if load > self.ship.capacity && c.device == device {
                    c.requested = false;
                }
            }
        }
        self.ship.reset();
    }
    /// The side of the ship from which the most guns that still work have a clear
    /// shot, with some room for error around it.
    fn best_side(&self, now: Option<Vec3>) -> Vec3 {
        let (n, m) = AROUND;
        let step = std::f32::consts::TAU / n as f32;
        // Not the poles, where all of a row is one direction.
        let way = |y: i32, p: i32| {
            let (yaw, pitch) = (y as f32 * step, (p - m / 2) as f32 * step);
            let flat = crate::maths::cos(pitch);
            Vec3::new(
                -crate::maths::sin(yaw) * flat,
                crate::maths::sin(pitch),
                -crate::maths::cos(yaw) * flat,
            )
        };
        let guns: Vec<(usize, f32)> = self
            .armament()
            .filter(|k| {
                let g = &self.guns[*k];
                self.ship.live_at(g.device(), self.ship.pods[g.pod].spec.id)
            })
            .map(|k| {
                let light = self.guns[k].kind == System::Chaingun;
                (k, if light { 1. } else { 2. })
            })
            .collect();
        let mut score = vec![0f32; (n * (m + 1)) as usize];
        for p in 0..=m {
            for y in 0..n {
                let d = way(y, p);
                let sum = guns.iter().filter(|g| self.clear_shot(g.0, d)).map(|g| g.1);
                score[(p * n + y) as usize] = sum.sum();
            }
        }
        let at = |y: i32, p: i32| score[(p.clamp(0, m) * n + y.rem_euclid(n)) as usize];
        let mut best = (f32::NEG_INFINITY, Vec3::NEG_Z);
        for p in 1..m {
            for y in 0..n {
                let d = way(y, p);
                let near = at(y - 1, p) + at(y + 1, p) + at(y, p - 1) + at(y, p + 1);
                // Rather the side that is already there, and rather the nose.
                let kept = now.map_or(0., |b| b.dot(d));
                let sum = at(y, p) * 2. + near + kept * 0.8 - d.z * 0.3;
                if sum > best.0 {
                    best = (sum, d);
                }
            }
        }
        best.1
    }
    /// Send somebody to every station that nobody is left to work, the helm first.
    fn fill_posts(&mut self) {
        let pods = &self.ship.pods;
        let spent = self.spent();
        let whole = |i: usize| pods[i].terminal && !pods[i].wrecked && !spent;
        let works = |i: usize| whole(i) && self.airy(i, HOMELY);
        let of = |r: Role| {
            (0..pods.len())
                .filter(move |i| pods[*i].spec.role == r)
                .filter(|i| works(*i))
        };
        // A station that is gone needs nobody, and nor does one without air, since
        // nobody can work it in a suit. They see to repairs until it has some again.
        let slot = self.slot;
        let kept: Vec<bool> = (0..pods.len()).map(|i| whole(i) && self.airy(i, THIN)).collect();
        let helm: Vec<usize> = of(Role::Bridge).take(1).collect();
        let guns: Vec<usize> = of(Role::Weapons).collect();
        for f in self.foes.iter_mut().filter(|f| f.home == slot) {
            if f.mind.post.is_some_and(|p| !kept[p]) {
                f.mind.post = None;
                f.mind.duty = Duty::Engineer;
                f.person.mode = Mode::Suit;
            }
        }
        for (post, duty) in (helm.into_iter().map(|p| (p, Duty::Pilot)))
            .chain(guns.into_iter().map(|p| (p, Duty::Gunner)))
        {
            let manned = |f: &Foe| f.mind.post == Some(post) && f.able() && f.home == slot && f.person.slot == slot;
            if self.foes.iter().any(manned) {
                continue;
            }
            let engineers = self.foes.iter().filter(|f| f.home == slot);
            let engineers = engineers.filter(|f| f.able() && f.mind.duty == Duty::Engineer);
            let spare = engineers.count() > 1;
            let rank = |f: &Foe| match f.mind.duty {
                Duty::Marine => Some(0),
                Duty::Engineer if spare || duty == Duty::Pilot => Some(1),
                Duty::Gunner if duty == Duty::Pilot => Some(2),
                _ => None,
            };
            let here = |f: &&mut Foe| {
                f.able() && f.home == slot && f.person.slot == slot && f.order.is_none()
            };
            let able = self.foes.iter_mut().filter(here);
            let next = able.filter_map(|f| Some((rank(f)?, f)));
            if let Some((_, f)) = next.min_by_key(|x| x.0) {
                f.mind.post = Some(post);
                f.mind.duty = duty;
                f.mind.path.clear();
                f.mind.goal = None;
                f.person.mode = Mode::Suit;
            }
        }
    }
    /// Whether there is this much air in a room, or around a console that stands in one.
    fn airy(&self, pod: usize, least: f32) -> bool {
        let p = &self.ship.pods[pod];
        let room = p.bounds.and_then(|_| self.ship.tile_pod(p.mount.seat)).unwrap_or(pod);
        self.cabin.as_ref().is_none_or(|c| c.air.pressure(room) >= least)
    }
    /// Whether so little is left of the ship in front that its crew stops shooting: it
    /// cannot fly, and most of it has no air.
    fn spent(&self) -> bool {
        let pods = &self.ship.pods;
        let helm = |i: usize| {
            let p = &pods[i];
            p.spec.role == Role::Bridge && p.terminal && !p.wrecked && self.airy(i, THIN)
        };
        if self.stone || (0..pods.len()).any(helm) && self.ship.live(crate::ship::Device::Propulsion) {
            return false;
        }
        self.gutted()
    }
    /// Whether most rooms have no air, or are gone.
    fn gutted(&self) -> bool {
        let pods = &self.ship.pods;
        let rooms = (0..pods.len()).filter(|i| pods[*i].bounds.is_none());
        let (gone, left): (Vec<_>, Vec<_>) = rooms.partition(|i| pods[*i].wrecked || !self.airy(*i, THIN));
        gone.len() as f32 >= (gone.len() + left.len()) as f32 * SPENT
    }
    /// Whether a ship that cannot shoot is past saving: hardly any air, or no power.
    pub(crate) fn hopeless(&self) -> bool {
        self.gutted() || !self.ship.supply
    }
    /// Whether anyone aboard the ship in front can still shoot with it.
    pub(crate) fn armed(&self) -> bool {
        let pods = &self.ship.pods;
        let desk = |i: usize| {
            let p = &pods[i];
            let sits = |f: &Foe| f.mind.post == Some(i) && matches!(f.person.mode, Mode::Console(_)) && f.able();
            let least = if self.foes.iter().any(sits) { THIN } else { HOMELY };
            p.spec.role == Role::Weapons && p.terminal && !p.wrecked && self.airy(i, least)
        };
        let live = |k: usize| {
            let g = &self.guns[k];
            self.ship.live_at(g.device(), pods[g.pod].spec.id)
        };
        (0..pods.len()).any(desk) && self.armament().any(live) && !self.spent()
    }
    /// They shut the hatches to rooms that leak, once nobody is in the way.
    fn shut_leaks(&mut self) {
        let Some(c) = &self.cabin else { return };
        let mut shut = Vec::new();
        for h in &c.holes {
            if self.airy(h.pod, THIN) {
                continue;
            }
            for (k, past, _) in c.ways(h.pod) {
                let at = self.hatches[k].center.as_vec3() + 0.5;
                if past.is_some_and(|p| self.airy(p, THIN)) && self.crowd().all(|p| p.distance(at) > 40.) {
                    shut.push(k);
                }
            }
        }
        for k in shut {
            self.hatches[k].closing = true;
        }
    }
    /// They look after themselves: wounds, and an empty tank.
    fn keep_alive(&mut self, f: &mut Mind) {
        let crew = &mut self.crew;
        if crew.suited && crew.tank < 20. && f.bottles > 0 {
            f.bottles -= 1;
            crew.tank = crate::locker::TANK;
        }
        let h = &crew.health;
        let hurt =
            h.bleed > 0. || h.open.contains(&true) || h.sore_hand() || h.part(Part::Torso).min(h.part(Part::Head)) < 0.6;
        if !hurt || f.kits == 0 {
            f.healing = 0.;
            return;
        }
        f.healing += DT;
        if f.healing > TREAT {
            f.healing = 0.;
            f.kits -= 1;
            crew.health.treat();
        }
    }
    fn step_foe(
        &mut self,
        f: &mut Mind,
        order: Option<Order>,
        calm: bool,
        prey: &[Frame],
        motion: &Motion,
    ) {
        f.told = order;
        self.remaining = (self.remaining - DT).max(0.);
        self.beam = (self.beam - DT).max(0.);
        f.wait -= DT;
        f.tubes -= DT;
        f.retry -= DT;
        if f.retry <= 0. {
            f.cut_off.clear();
        }
        let limp = self.crew.lost || self.crew.health.out();
        self.input = if limp || self.trip().is_some() {
            f.alert = 0.;
            if limp {
                self.mode = Mode::Suit;
            }
            Input::default()
        } else if f.dummy {
            Input { brake: true, ..Default::default() }
        } else {
            self.keep_alive(f);
            match self.obey(f, calm, prey) {
                Some(i) => i,
                None => self.decide(f, calm, prey),
            }
        };
        // A console that is shot away throws them out.
        if let Mode::Console(_) = self.mode {
            let there = self.active().is_some_and(|p| self.ship.pods[p].terminal);
            if !there {
                self.mode = Mode::Suit;
            }
        }
        if self.input.trigger && self.mode == Mode::Suit && self.tool == Tool::Weld {
            self.back = Some(crate::pack::Pack::plate());
        }
        self.step_weld(self.input);
        self.step_arms(self.input);
        self.step_crew(motion);
        if self.mode == Mode::Suit {
            // They drift rather than walk in a spin.
            self.footing.reset();
            self.step_suit(self.input, motion);
        }
        self.settle_body();
    }
    /// Do what they have been told to, unless there is somebody to fight.
    fn obey(&mut self, f: &mut Mind, calm: bool, prey: &[Frame]) -> Option<Input> {
        let order = f.told.clone()?;
        let still = Input {
            brake: true,
            ..Default::default()
        };
        if self.crew.changing.is_some() {
            return Some(still);
        }
        if !calm {
            let eye = self.pos;
            let near = prey.iter().any(|p| {
                let to = p.eye - eye;
                let far = to.length();
                far < SIGHT * 0.6 && self.strike(eye, to.normalize_or_zero(), far).is_none()
            });
            if near {
                return None;
            }
        }
        self.mode = Mode::Suit;
        if calm {
            self.tool = Tool::Hands;
        }
        Some(match order {
            Order::Stay => {
                // They look at whoever comes close.
                let near = prey.iter().filter(|p| p.eye.distance(self.pos) < 160.);
                let far = |p: &&Frame| p.eye.distance_squared(self.pos);
                let who = near.min_by(|a, b| far(a).total_cmp(&far(b)));
                if let Some(p) = who {
                    self.look(p.eye);
                }
                still
            }
            Order::Walk(at) if self.pos.distance(at) < 10. => still,
            Order::Walk(at) => self.go(f, at),
            Order::Fly(mut path) => {
                while path.len() > 1 && path[0].distance(self.pos) < 30. {
                    path.remove(0);
                }
                let Some(&at) = path.first() else {
                    return Some(still);
                };
                let to = at - self.pos;
                let far = to.length();
                f.told = Some(Order::Fly(path));
                if far < 5. {
                    return Some(still);
                }
                self.look(at);
                let push = to / far * (far / 40.).clamp(0.12, 1.);
                Input {
                    axes: self.head.inverse() * push,
                    fast: far > 90.,
                    ..Default::default()
                }
            }
        })
    }
    fn decide(&mut self, f: &mut Mind, calm: bool, prey: &[Frame]) -> Input {
        // Those who mean no harm see nobody to fight.
        let prey = if calm { &[] } else { prey };
        let air = self.breathable();
        if self.crew.changing.is_some() {
            return Input {
                brake: true,
                ..Default::default()
            };
        }
        // Somebody in plain view comes first.
        let eye = self.pos;
        let seen = prey
            .iter()
            .filter(|p| p.eye.distance(eye) < SIGHT)
            .filter_map(|p| {
                let chest = p.eye + p.trunk * Vec3::NEG_Y * 6.;
                let clear = |at: Vec3| {
                    let to = at - eye;
                    self.strike(eye, to.normalize_or_zero(), to.length())
                        .is_none()
                };
                [chest, p.eye].into_iter().find(|at| clear(*at))
            })
            .min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)));
        if let Some(at) = seen {
            f.seen = Some((at, 0.));
        } else if let Some((at, t)) = f.seen {
            f.seen = (t < HUNT).then_some((at, t + DT));
        }
        // With nobody to fight they go for the repair bots. Only crews like ours have those.
        let bot = || {
            let out = self.bots.all.iter().filter(|b| !b.lost && b.task != crate::bots::Task::Docked);
            let near = out.map(|b| b.pos).filter(|p| p.distance(eye) < BOTS_SEEN);
            let clear = |at: &Vec3| self.strike(eye, (*at - eye).normalize_or_zero(), at.distance(eye) - 5.).is_none();
            near.filter(clear).min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)))
        };
        let seen = seen.or_else(|| if calm || f.seen.is_some() { None } else { bot() });
        // Whoever is not suited needs to be when the air goes.
        if !air && !self.crew.suited && seen.is_none_or(|at| at.distance(eye) > 120.) {
            self.mode = Mode::Suit;
            self.crew.changing = Some((0., self.pos));
            return Input::default();
        }
        if let Some(at) = seen.filter(|_| self.crew.health.hands() > 0) {
            self.mode = Mode::Suit;
            f.path.clear();
            return self.shoot_at(f, at);
        }
        f.alert = (f.alert - DT).max(0.);
        f.track = None;
        let aboard = |p: &&Frame| self.ship.tile_pod(p.eye).is_some();
        let boarder = prey.iter().find(aboard).map(|p| p.eye);
        if f.last && boarder.is_some() {
            self.mode = Mode::Suit;
        }
        if self.crew.suited && matches!(self.mode, Mode::Console(_)) {
            // Nobody can work a console in a suit.
            self.mode = Mode::Suit;
        }
        if let Mode::Console(r) = self.mode {
            if r == Role::Weapons {
                self.work_guns(f);
            }
            return Input::default();
        }
        // Everyone but those with a station goes after boarders.
        let free = f.post.is_none() || f.last;
        if let Some(at) = f.seen.map(|s| s.0).or(boarder.filter(|_| free)) {
            if f.duty != Duty::Engineer || f.seen.is_some() || f.last {
                self.arm_up();
                return self.go(f, at);
            }
        }
        if let Some(post) = f.post.filter(|p| self.ship.pods[*p].terminal) {
            let seat = self.ship.pods[post].mount.seat;
            if self.pos.distance(seat) < 14. {
                if self.crew.suited {
                    // The suit comes off first, if there is air.
                    if air {
                        self.crew.changing = Some((0., self.pos));
                    }
                    return Input {
                        brake: true,
                        ..Default::default()
                    };
                }
                self.pos = seat;
                self.velocity = Vec3::ZERO;
                self.station = post;
                self.head = self.ship.pods[post].mount.facing;
                self.mode = Mode::Console(self.ship.pods[post].spec.role);
                return Input::default();
            }
            return self.go(f, seat);
        }
        if f.duty == Duty::Marine && !f.skill.veteran {
            return self.wait_about(f);
        }
        self.tend(f)
    }
    fn arm_up(&mut self) {
        if self.weapon().is_none() {
            self.tool = self.belt[0].unwrap_or(Tool::Pistol);
        }
    }
    fn look(&mut self, at: Vec3) -> f32 {
        let goal = facing(at - self.pos);
        self.head = swing(self.head, goal, SWING * DT);
        self.basis()[0].angle_between(at - self.pos)
    }
    fn shoot_at(&mut self, f: &mut Mind, at: Vec3) -> Input {
        self.arm_up();
        let track = f.track.map_or(at, |t| t + (at - t) * (DT / LAG));
        f.track = Some(track);
        if f.burst == 0. || f.shake == Vec3::ZERO {
            let n = self.ordnance.roll();
            f.shake = Vec3::new(noise(n), noise(n ^ 0x1357), noise(n ^ 0xbeef0)) * 2. - 1.;
        }
        let far = at.distance(self.pos);
        let calm = 1. - (1. - STEADY) * (f.alert / SETTLE).min(1.);
        let off = self.look(track + f.shake * f.skill.hand * calm * far);
        f.alert += DT;
        f.burst += DT;
        if f.burst > BURST.0 + BURST.1 {
            f.burst = 0.;
        }
        let held = self.truce > 0. || f.peace || self.trip().is_some();
        let mark = BEAD.max(4. / far.max(1.));
        let fire = off < mark && f.alert > REACT && f.burst < BURST.0 && !held;
        // Closer with a shotgun, and never quite still.
        let near = if self.tool == Tool::Shotgun {
            55.
        } else {
            120.
        };
        let sway = crate::maths::sin(self.timer * 1.7 + self.id as f32 * 2.1);
        let ahead = if far > near * 1.3 {
            -1.
        } else if far < near * 0.5 {
            0.8
        } else {
            0.
        };
        // Nobody runs out, but everyone has to change magazines.
        if self.arms.rounds(self.tool).spare == 0 {
            let left = self.arms.rounds(self.tool).clip;
            self.arms.take(self.tool, None);
            if left == 0 {
                self.arms.empty(self.tool);
            }
        }
        Input {
            axes: Vec3::new(sway * 0.8, 0., ahead),
            trigger: fire,
            ..Default::default()
        }
    }
    /// Drift from room to room.
    fn wait_about(&mut self, f: &mut Mind) -> Input {
        self.arm_up();
        if f.goal.is_none() {
            f.think -= DT;
            if f.think > 0. {
                return Input {
                    brake: true,
                    ..Default::default()
                };
            }
            let rooms = self.ship.pods.iter().filter(|p| p.bounds.is_none());
            let rooms: Vec<Vec3> = rooms
                .filter(|p| !p.wrecked && p.hold.is_none())
                .map(|p| p.center + 0.5)
                .collect();
            let n = noise(self.ordnance.roll()) * rooms.len() as f32;
            // `go` has to find the way there, so leave the goal to it.
            let i = match rooms.get(n as usize) {
                Some(at) => self.go(f, *at),
                None => Input::default(),
            };
            if f.goal.is_none() {
                f.think = 1.;
            }
            return Input {
                axes: i.axes * 0.5,
                ..i
            };
        }
        let i = self.go(f, f.goal.unwrap());
        if f.goal.is_none() {
            // There. Stay for a while.
            f.think = 3. + 6. * noise(self.ordnance.roll());
        }
        Input {
            axes: i.axes * 0.5,
            ..i
        }
    }
    /// What an engineer sees to: fires, then holes, then what else is broken, and
    /// guns to load. One of them loads the guns first.
    fn tend(&mut self, f: &mut Mind) -> Input {
        let here = self.pos;
        let near = |at: &Vec3| at.distance_squared(here);
        // What they cannot get to is left for now.
        let cut_off = f.cut_off.clone();
        let way =
            |at: &Vec3| at.distance(here) < 60. || !cut_off.iter().any(|c| c.distance(*at) < 24.);
        let fire = self.fires.iter().map(|x| x.pos).filter(way);
        let fire = fire.min_by(|a, b| near(a).total_cmp(&near(b)));
        if let Some(at) = fire {
            self.tool = Tool::Extinguisher;
            self.arms.take(Tool::Extinguisher, None);
            if at.distance(self.pos) < 60. && self.in_reach(at) {
                let off = self.look(at);
                return Input {
                    trigger: off < 0.2,
                    brake: true,
                    ..Default::default()
                };
            }
            return self.go(f, at);
        }
        if f.loader {
            if let Some(i) = self.load_guns(f) {
                return i;
            }
        }
        let holes = self.cabin.iter().flat_map(|c| &c.holes);
        let holes = holes.filter(|h| h.radius > 0.);
        let hole = holes
            .map(|h| h.at)
            .filter(way)
            .min_by(|a, b| near(a).total_cmp(&near(b)));
        if let Some(at) = hole {
            self.tool = Tool::Weld;
            if at.distance(self.pos) < 34. && self.in_reach(at) {
                let off = self.look(at);
                return Input {
                    trigger: off < 0.1,
                    brake: true,
                    ..Default::default()
                };
            }
            return self.go(f, at);
        }
        f.survey -= DT;
        if f.survey <= 0. {
            f.survey = SURVEY;
            f.chore = self.broken_part(&f.cut_off);
        }
        if let Some(at) = f.chore {
            self.tool = Tool::Weld;
            if at.distance(self.pos) < 34. && self.in_reach(at) {
                let off = self.look(at);
                return Input {
                    trigger: off < 0.1,
                    brake: true,
                    ..Default::default()
                };
            }
            return self.go(f, at);
        }
        if let Some(i) = self.load_guns(f) {
            return i;
        }
        self.wait_about(f)
    }
    /// Whether nothing is in the way of working on something from here.
    fn in_reach(&self, at: Vec3) -> bool {
        let to = at - self.pos;
        let wall = self
            .hull
            .pick_within(self.pos, to.normalize_or_zero(), to.length() - 6.);
        wall.is_none()
    }
    /// The nearest wire, pipe or console aboard that is shot through.
    fn broken_part(&self, cut_off: &[Vec3]) -> Option<Vec3> {
        let mut pods: Vec<_> = self.ship.pods.iter().collect();
        pods.retain(|p| (p.bounds.is_none() || p.inside) && !p.wrecked && p.scars > 0.);
        let far = |c: Vec3| c.distance_squared(self.pos);
        pods.sort_by(|a, b| far(a.center).total_cmp(&far(b.center)));
        pods.into_iter().find_map(|p| {
            let lo = (p.center / 64.).floor().as_ivec3() * 64;
            let all = (0..64 * 64 * 64).map(|n| lo + IVec3::new(n % 64, n / 64 % 64, n / 4096));
            let bad = all.filter(|c| {
                let plan = crate::inside(*c).then(|| self.blueprint[crate::index(*c)]);
                let line = matches!(plan, Some(9 | 13 | 30 | 31));
                (line || !p.terminal) && self.broken(*c)
            });
            let bad = bad.map(|c| c.as_vec3() + 0.5);
            let bad = bad.filter(|c| cut_off.iter().all(|o| o.distance(*c) >= 24.));
            bad.min_by(|a, b| a.distance(p.center).total_cmp(&b.distance(p.center)))
        })
    }
    /// Load the nearest gun that is nearly empty, if there is one to get to.
    fn load_guns(&mut self, f: &mut Mind) -> Option<Input> {
        let empty = (0..self.ship.pods.len()).position(|g| {
            let p = &self.ship.pods[g];
            let at = self.breech(g);
            let way = p.host.is_some() && !p.mount.hoist && f.cut_off.iter().all(|c| c.distance(at) >= 24.);
            let low = p.stats.get(Stat::Rounds).floor() * 0.34;
            low > 0. && p.terminal && !p.wrecked && way && p.rounds < low.max(1.)
        });
        if let Some(g) = empty {
            let at = self.breech(g);
            if at.distance(self.pos) < 45. {
                self.look(at);
                f.loading += DT;
                if f.loading > LOADING {
                    f.loading = 0.;
                    let p = &mut self.ship.pods[g];
                    p.rounds = p.stats.get(Stat::Rounds).floor();
                }
                return Some(Input {
                    brake: true,
                    ..Default::default()
                });
            }
            return Some(self.go(f, at));
        }
        None
    }
    /// Head for a place aboard, through whatever hatches lie on the way.
    fn go(&mut self, f: &mut Mind, at: Vec3) -> Input {
        // Looking for a way is slow, so not every tick for a place without one.
        if f.cut_off.iter().any(|c| c.distance(at) < 24.) {
            f.goal = None;
            return Input {
                brake: true,
                ..Default::default()
            };
        }
        let moved = f.goal.is_none_or(|g| g.distance(at) > 24.);
        f.think -= DT;
        if moved || f.path.is_empty() && f.think <= 0. || f.stuck > 1.5 {
            f.stuck = 0.;
            f.think = 1.5;
            f.goal = Some(at);
            f.path = self.route(self.pos, at);
            f.from = None;
            if f.path.is_empty() {
                if f.cut_off.is_empty() {
                    f.retry = RETRY;
                }
                f.cut_off.push(at);
            }
        }
        while f.path.first().is_some_and(|p| p.distance(self.pos) < 5.) {
            f.from = Some(f.path.remove(0));
        }
        let Some(&next) = f.path.first() else {
            f.goal = None;
            return Input {
                brake: true,
                ..Default::default()
            };
        };
        self.open_ahead(next);
        self.look(next);
        let to = next - self.pos;
        if self.velocity.length() < 6. {
            f.stuck += DT;
        } else {
            f.stuck = (f.stuck - DT).max(0.);
        }
        let mut way = to.normalize_or_zero() * (to.length() / 24.).clamp(0.35, 1.);
        // Keep to the middle of the way, or they catch on whatever stands beside
        // it.
        if let Some(from) = f.from {
            let along = (next - from).normalize_or_zero();
            let off = (from - self.pos).reject_from(along) * 0.25;
            way = along * way.length() * (1. - off.length()).max(0.2) + off.clamp_length_max(1.);
        }
        Input {
            axes: self.head.inverse() * way,
            ..Default::default()
        }
    }
    fn open_ahead(&mut self, next: Vec3) {
        let (at, to) = (self.pos, next - self.pos);
        for i in 0..self.hatches.len() {
            let h = &self.hatches[i];
            if !h.closing || h.outer {
                continue;
            }
            let c = h.center.as_vec3() + 0.5;
            let near = c.distance(at) < 60. && (c - at).dot(to) > 0. && c.distance(next) < 45.;
            if near && !self.barred(i) {
                self.hatches[i].closing = false;
            }
        }
    }
    /// Places to pass on the way from one part of the ship to another. Empty if
    /// there is no way.
    pub fn route(&self, from: Vec3, to: Vec3) -> Vec<Vec3> {
        self.way(from, to, (RADIUS + 0.2, 2), |i| !self.hatches[i].outer && !self.barred(i), |_| true)
    }
    /// The same for something of another size, which looks this many steps around either
    /// end for a place to be, and gets through the doors that `opens` says and the rooms
    /// that `enters` does.
    pub(crate) fn way(&self, from: Vec3, to: Vec3, size: (f32, i32), opens: impl Fn(usize) -> bool, enters: impl Fn(usize) -> bool) -> Vec<Vec3> {
        self.way_past(from, to, size, |_| false, opens, enters)
    }
    /// The same, but not through any place that it `shuns`.
    pub(crate) fn way_past(&self, from: Vec3, to: Vec3, (girth, n): (f32, i32), shuns: impl Fn(Vec3) -> bool, opens: impl Fn(usize) -> bool, enters: impl Fn(usize) -> bool) -> Vec<Vec3> {
        let _t = crate::watch::time(crate::watch::Part::Routes);
        let spot = |c: IVec3| (c * STEP + STEP / 2).as_vec3();
        let node = |p: Vec3| (p / STEP as f32).floor().as_ivec3();
        // Those that do not open for them are walls.
        let doors: Vec<_> = (self.hatches.iter().enumerate())
            .filter(|(i, h)| !h.sealed() && opens(*i))
            .map(|(_, h)| h)
            .collect();
        let free = |p: Vec3| {
            if !self.ship.tile_pod(p).is_some_and(&enters) || shuns(p) {
                return false;
            }
            // They open hatches as they come to them.
            !self.hull.solid_at(p, girth)
                || doors.iter().any(|h| {
                    let d = (p - h.center.as_vec3() - 0.5).abs();
                    let off = d.max_element();
                    d[h.axis] < 9. && off < 12.
                })
        };
        let open = |c: IVec3| free(spot(c));
        let near = |p: Vec3| {
            // The closest free node to where somebody is.
            let c = node(p);
            let around = (-n..=n).flat_map(move |z| {
                (-n..=n).flat_map(move |y| (-n..=n).map(move |x| c + IVec3::new(x, y, z)))
            });
            around
                .filter(|c| open(*c))
                .min_by(|a, b| spot(*a).distance(p).total_cmp(&spot(*b).distance(p)))
        };
        let (Some(start), Some(end)) = (near(from), near(to)) else {
            return Vec::new();
        };
        let mut came: HashMap<IVec3, IVec3> = HashMap::from([(end, end)]);
        let mut queue = VecDeque::from([end]);
        while let Some(c) = queue.pop_front() {
            if c == start {
                break;
            }
            for d in IVec3::AXES.into_iter().flat_map(|a| [a, -a]) {
                let q = c + d;
                // The rim of a doorway is thin enough to lie between two of them.
                if !came.contains_key(&q) && open(q) && free((spot(c) + spot(q)) * 0.5) {
                    came.insert(q, c);
                    queue.push_back(q);
                }
            }
        }
        if !came.contains_key(&start) {
            return Vec::new();
        }
        let mut all = vec![start];
        let mut c = start;
        while c != end {
            c = came[&c];
            all.push(c);
        }
        // Only the turns matter.
        let mut out = Vec::new();
        for (k, c) in all.iter().enumerate() {
            let turn =
                k == 0 || k + 1 == all.len() || all[k + 1] - *c != *c - all[k - 1] || k % 6 == 0;
            if turn {
                out.push(spot(*c));
            }
        }
        out
    }
    /// Pick a gun that bears on the target, follow it and fire.
    fn work_guns(&mut self, f: &mut Mind) {
        let Some(o) = self.prey.and_then(|n| self.vessel(n)) else {
            return;
        };
        if self.truce() {
            return;
        }
        if !self.sure_enough() {
            return;
        }
        let (target, real) = (self.hunch().unwrap_or(o.flight.pos), o.flight.velocity);
        let speed = f.course.map_or(real, |v| v + (real - v) * (DT / NOTICE));
        f.course = Some(speed);
        if let Some(t) = self.guiding() {
            let to = t.aim.inverse() * (target - t.pos);
            let (x, y) = (atan2(to.x, -to.z), atan2(to.y, -to.z));
            self.steer([x * 0.1, -y * 0.1]);
            return;
        }
        f.burst += DT;
        f.ranging = (f.ranging + DT).min(f.skill.ranging);
        let turn = f.burst > 3.2;
        if turn || f.miss == Vec3::ZERO {
            f.burst = 0.;
            let wild = 1. + (f.skill.wild - 1.) * (1. - f.ranging / f.skill.ranging);
            let r = |n: u32| noise(n) - 0.5;
            let n = self.ordnance.roll();
            f.miss = Vec3::new(r(n), r(n ^ 0x1357), r(n ^ 0xbeef0)) * 2. * f.skill.miss * wild;
        }
        let aim = |s: &Sim, k: usize| {
            let g = &s.guns[k];
            let from = s.global(g.pivot);
            let fast = match g.kind {
                System::Chaingun => CHAIN_SPEED.get(),
                System::Autocannon => AUTO_SPEED.get(),
                System::Artillery => HEAVY_SPEED.get(),
                System::Fragcannon => FRAG_SPEED.get(),
                System::Burstrail => BURST_SPEED.get(),
                System::Torpedo | System::Beam | System::Pulse => 1e6,
                _ => RAIL_SPEED.get(),
            };
            let to = target + f.miss - from;
            let lead = to + (speed - s.drift(from)) * (to.length() / fast);
            let d = g.base.inverse() * (s.flight.attitude.inverse() * lead).normalize_or_zero();
            let (yaw, pitch) = (atan2(-d.x, -d.z), asin(d.y.clamp(-1., 1.)));
            let turns = g.arc.yaw.is_none_or(|most| yaw.abs() < most);
            let bears = turns && (g.arc.pitch.0..g.arc.pitch.1).contains(&pitch);
            (yaw, pitch, to.length(), bears)
        };
        let range = |s: &Sim, k: usize| match s.guns[k].kind {
            System::Chaingun => 260.,
            System::Autocannon => 320.,
            System::Artillery => 400.,
            System::Pulse => PULSE_REACH.get() * 0.05,
            // As far as the fragments fly, less some for a target that moves away.
            System::Fragcannon => FRAG_SPEED.get() * FRAG_LIFE.get() * 0.8,
            System::Beam => 27.,
            System::Torpedo => 420.,
            _ => 900.,
        };
        // Look over the guns now and then.
        let all: Vec<usize> = self.armament().collect();
        let useful = |s: &Sim, k: usize| {
            let g = &s.guns[k];
            let p = &s.ship.pods[g.pod];
            let (yaw, pitch, far, bears) = aim(s, k);
            let turn = Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch);
            let way = g.base * turn * Vec3::NEG_Z;
            let fed = g.kind.ammo().is_none() || p.rounds >= 1.;
            let ready = g.kind != System::Torpedo || f.tubes <= 0.;
            let up = s.ship.live_at(g.device(), p.spec.id);
            up && fed && ready && bears && far < range(s, k) && s.clear_shot(k, way)
        };
        let now = all.get(self.camera).copied();
        let others: Vec<usize> = self.taken_guns();
        if now.is_none_or(|k| others.contains(&k) || !useful(self, k)) {
            let free = |k: &usize| !others.contains(k) && useful(self, *k);
            let pick = all.iter().position(free);
            let Some(pick) = pick else { return };
            self.camera = pick;
        } else if let Some(k) = self.camera.checked_add(1).filter(|_| turn) {
            // One who has several guns to themselves uses all of them in turn.
            let free = |k: &usize| !others.contains(&all[*k]) && useful(self, all[*k]);
            let next = (0..all.len() - 1).map(|n| (k + n) % all.len()).find(free);
            self.camera = next.unwrap_or(self.camera);
        }
        // A torpedo goes out whenever one may.
        if self.gunner().is_some_and(|k| !self.guns[k].tube()) {
            let tube = |k: &usize| self.guns[*k].tube() && !others.contains(k) && useful(self, *k);
            if let Some(pick) = all.iter().position(tube) {
                self.camera = pick;
            }
        }
        // The stock layout has the gun in the room.
        let Some(k) = self.gunner() else { return };
        let (yaw, pitch, far, bears) = aim(self, k);
        let g = &mut self.guns[k];
        let most = TRAIN * DT;
        let off = [crate::maths::wrap(g.yaw - yaw), pitch - g.pitch];
        g.swing([off[0].clamp(-most, most), -off[1].clamp(-most, most)]);
        let kind = g.kind;
        let tight = (3. / far.max(1.)).max(0.012);
        if !bears || off[0].abs().max(off[1].abs()) > tight {
            return;
        }
        // Not through somebody else.
        if !self.more.is_empty() {
            let g = &self.guns[k];
            let hit = self.strike(g.pivot + g.ahead() * 60., g.ahead(), far * 20.);
            if hit.is_some_and(|h| h.ship != self.slot && Some(h.ship) != self.prey) {
                return;
            }
        }
        match kind {
            // In bursts.
            System::Chaingun | System::Beam | System::Autocannon | System::Pulse => {
                if f.burst < 1.4 {
                    self.fire();
                }
            }
            System::Torpedo => {
                if f.tubes <= 0. {
                    f.tubes = f.skill.tubes;
                    self.fire();
                }
            }
            _ => {
                if f.wait <= 0. {
                    f.wait = f.skill.patience;
                    self.fire();
                }
            }
        }
    }
    /// Guns that others in the crew are working.
    fn taken_guns(&self) -> Vec<usize> {
        let all: Vec<usize> = self.armament().collect();
        let gunner = Mode::Console(Role::Weapons);
        let at = |p: &Crew| p.mode == gunner && p.id >= FOE && p.slot == self.slot;
        let busy = self.foes.iter().map(|f| &f.person).filter(|p| at(p));
        busy.filter_map(|p| all.get(p.camera).copied()).collect()
    }
}
