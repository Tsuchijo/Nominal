//! Plays the scenarios of quest.rs. Each one that is going on is a task with a
//! stage, and its rules are looked at every tick. All of this runs the same on
//! both computers: nothing here may depend on a clock, on the order of a hash
//! table, or on the numbers that serial() gives out.
use crate::{
    boarding::Party,
    bounty::Fight,
    encounter::Vessel,
    foe::{REGULAR, VETERAN},
    items::Item,
    parts::Design,
    quest::{quests, Act, Cond, Kind, Quest, Site, Skill, Stage, Stance, State, STATION},
    salvage::Job,
    sim::{Mode, Sim, DT},
    station::{Dock, Place, Post},
    torpedo::noise,
};
use glam::{Quat, Vec3};
use std::collections::BTreeSet;
/// Places of scenarios are numbered from here, so as not to be taken for wrecks,
/// fights, asteroids or deliveries.
const FIRST: u32 = 1 << 23;
/// Seconds after a trip until a signal may come in.
const LISTEN: f32 = 10.;
/// Seconds that a line from a scenario stays up.
const READ: f32 = 7.;
/// Seconds that a ship takes to get away.
const AWAY: f32 = 14.;
/// Seconds before those who were attacked shoot back.
const DRAW: f32 = 1.2;
/// Metres toward the ring, and metres per second, that look like an escape.
const RAN: f32 = 50.;
const FLED: f32 = 8.;
/// A jump of so many AU has as much chance of an ambush as the file of it says. Shorter ones
/// have less.
const LONG: f32 = 6.;
/// The most scenarios at once that are on the board.
pub const MOST: usize = 5;
/// and the most that hang on the board of a station, next to its contracts.
const POSTS: usize = 2;
/// A scenario that is going on.
#[derive(Clone, Debug)]
pub struct Task {
    pub uid: u32,
    /// Number of its scenario.
    pub quest: usize,
    pub stage: usize,
    /// Seconds in this stage, not counting trips.
    pub time: f32,
    pub flags: BTreeSet<String>,
    /// What has been said, by number of the talk.
    pub(crate) heard: Vec<bool>,
    fired: Vec<bool>,
    /// Sites whose people have been beaten, and those whose ship has left, since the
    /// crew came here.
    beaten: BTreeSet<usize>,
    gone: BTreeSet<usize>,
    /// The site that the crew was at last.
    been: Option<usize>,
    /// The system and the place where the crew was when it began. Its sites are around there.
    pub(crate) from: (usize, usize),
}
impl Task {
    pub fn plan(&self) -> &'static Quest {
        &quests()[self.quest]
    }
    pub fn step(&self) -> &'static Stage {
        &self.plan().stages[self.stage]
    }
    /// Whether it is on the task board.
    pub fn listed(&self) -> bool {
        self.plan().start.kind != Kind::Always
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Fly {
    #[default]
    Hold,
    /// Close to the crew's ship.
    Near,
    Away,
}
/// The place of a scenario that the crew is at.
#[derive(Clone, Copy, Debug)]
pub struct Here {
    pub uid: u32,
    pub quest: usize,
    /// The first of the ships there, or the one that has taken its place.
    pub site: usize,
}
/// What a ship of a scenario is there for.
#[derive(Clone, Copy, Debug)]
pub struct Errand {
    pub uid: u32,
    pub quest: usize,
    pub site: usize,
    /// Somebody of the crew has hurt them while there was peace.
    pub provoked: bool,
    pub fly: Fly,
    /// Nobody aboard can do anything any more.
    pub down: bool,
    /// Seconds for which that has been so, and seconds on the way out of here.
    quiet: f32,
    gone: f32,
    /// What came of the last people who were sent across from it.
    pub(crate) boarded: bool,
    pub(crate) returned: bool,
    pub(crate) lost: bool,
}
impl Errand {
    fn new(uid: u32, quest: usize, site: usize) -> Self {
        Self {
            uid,
            quest,
            site,
            provoked: false,
            fly: Fly::Hold,
            down: false,
            quiet: 0.,
            gone: 0.,
            boarded: false,
            returned: false,
            lost: false,
        }
    }
    pub fn place(&self) -> &'static Site {
        &quests()[self.quest].sites[self.site]
    }
    pub fn ally(&self) -> bool {
        self.place().side == Stance::Friendly
    }
    pub(crate) fn digest(&self) -> [f32; 7] {
        [
            self.site as f32,
            self.provoked as u8 as f32,
            self.fly as u8 as f32,
            self.quiet,
            self.gone,
            self.down as u8 as f32,
            (self.boarded as u8 + 2 * self.returned as u8 + 4 * self.lost as u8) as f32,
        ]
    }
}
/// Where a trip can lead.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Goal {
    /// A place on the map.
    Stop(usize),
    /// Through the gate to another system.
    Warp(usize),
    /// On to where the freight goes.
    /// Place of a scenario: task and site.
    Site(u32, usize),
}
/// A talk over the radio.
#[derive(Clone, Copy, Debug)]
pub struct Call {
    pub uid: u32,
    pub talk: usize,
    /// Somebody has answered it.
    pub open: bool,
    /// Seconds that it has been ringing.
    pub age: f32,
    /// Seconds since they began to say this, or since it was answered.
    pub said: f32,
}
#[derive(Default)]
pub struct Story {
    pub tasks: Vec<Task>,
    pub here: Option<Here>,
    pub call: Option<Call>,
    /// Where the crew was going when they were stopped on the way.
    pub next: Option<Goal>,
    /// At most one from each ship.
    pub(crate) parties: Vec<Party>,
    /// Trips so far, the one when the last ambush was, and numbers given out.
    pub trips: u32,
    waylaid: u32,
    made: u32,
    visits: u32,
    /// How often each scenario has begun.
    begun: Vec<u32>,
    /// Seconds until the crew may hear a signal.
    listen: Option<f32>,
    leaving: bool,
    /// Keeps scenarios from beginning by themselves.
    pub quiet: bool,
    /// Scenarios that ended well, by number.
    won: BTreeSet<usize>,
    /// How some have ended, for everybody to read.
    pub(crate) words: Vec<crate::objectives::Word>,
}
impl Story {
    pub fn task(&self, uid: u32) -> Option<&Task> {
        self.tasks.iter().find(|t| t.uid == uid)
    }
    fn task_mut(&mut self, uid: u32) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.uid == uid)
    }
    /// The ones that people can choose between.
    pub fn listed(&self) -> impl Iterator<Item = &Task> {
        self.tasks.iter().filter(|t| t.listed())
    }
}
/// The ships of the bounties by name, and the files they are in.
const CARRIERS: [(&str, &str); 3] = [
    ("RAIDER", "armed_raider"),
    ("HEAVY RAIDER", "heavy_raider"),
    ("GUNSHIP", "pirate_gunship"),
];
impl Sim {
    pub fn story(&self) -> Option<&Story> {
        self.job.as_ref().map(|j| &j.story)
    }
    pub(crate) fn tale(&mut self) -> &mut Story {
        &mut self.job.as_mut().expect("a job").story
    }
    /// A ship and crew in the middle of a scenario, for whoever works on it. It
    /// begins at the stage of that name, or at the first.
    pub fn scenario(
        design: &Design,
        seed: u32,
        id: &str,
        stage: Option<&str>,
        two: bool,
    ) -> Result<Self, String> {
        let n = crate::quest::find(id).ok_or(format!("there is no scenario \"{id}\""))?;
        let q = &quests()[n];
        let at = match stage {
            Some(s) => q.stage(s).ok_or(format!("{id} has no stage \"{s}\""))?,
            None => 0,
        };
        let mut a = Self::station(design, seed, two);
        a.tale().quiet = true;
        if q.start.kind == Kind::Always {
            return Ok(a);
        }
        let uid = a.begin(n).ok_or("it could not begin")?;
        let story = a.tale();
        let t = story.task_mut(uid).expect("just begun");
        t.stage = at;
        // On their own ship, at the helm.
        a.each_crew(|s| s.board());
        let to = q.stages[at].go.as_ref();
        // Stopped on the way to the nearest station, as on a trip.
        if q.start.kind == Kind::Ambush {
            let on = a.run().and_then(|r| r.nearest(r.at));
            a.tale().next = on.map(Goal::Stop);
        }
        if let Some(site) = to.and_then(|g| q.site(g)) {
            // As on any trip, only what is aboard comes along.
            let load = a.pieces_aboard();
            a.debris.bodies.retain(|b| load.contains(&b.id));
            a.debris.dirty = true;
            a.quit_station();
            a.find_site(uid, site);
            let on = a.onward();
            a.place_ship(Vec3::ZERO, on);
        }
        let mut n = 0;
        a.each_crew(|s| {
            let m = s.ship.pods[0].mount;
            s.velocity = Vec3::ZERO;
            s.head = Quat::IDENTITY;
            s.pos = m.spawn.unwrap_or(m.seat) + Vec3::X * 14. * n as f32;
            s.footing.reset();
            s.notify(q.stages[at].task.as_str());
            s.remaining = 9.;
            n += 1;
        });
        a.autopilot = true;
        Ok(a)
    }
    /// Begin a scenario. None if it is going on already or there is no room.
    pub fn begin(&mut self, quest: usize) -> Option<u32> {
        let q = &quests()[quest];
        let story = self.tale();
        let full = story.listed().count() >= MOST && q.start.kind != Kind::Always;
        if full || story.tasks.iter().any(|t| t.quest == quest) {
            return None;
        }
        let run = &self.job.as_ref().expect("a job").run;
        let from = (run.here, run.at);
        let story = self.tale();
        story.made += 1;
        let uid = story.made;
        story.begun.resize(quests().len(), 0);
        story.begun[quest] += 1;
        story.tasks.push(Task {
            uid,
            quest,
            stage: 0,
            time: 0.,
            flags: BTreeSet::new(),
            heard: vec![false; q.talks.len()],
            fired: vec![false; q.rules.len()],
            beaten: BTreeSet::new(),
            gone: BTreeSet::new(),
            been: None,
            from,
        });
        Some(uid)
    }
    /// A number from 0 to 1 that is the same for everyone.
    fn chance(&self, salt: u32) -> f32 {
        let (seed, trips) = self
            .job
            .as_ref()
            .map_or((0, 0), |j| (j.seed, j.story.trips));
        noise(seed.wrapping_mul(7919) ^ trips.wrapping_mul(104_729) ^ salt.wrapping_mul(9_973))
    }
    /// One of the scenarios of a kind that are due now, if any is, with so much of the chance
    /// that they usually have.
    fn due(&self, kind: Kind, share: f32) -> Option<usize> {
        let story = self.story()?;
        if story.quiet || story.listed().count() >= MOST {
            return None;
        }
        let salt = kind as u32 * 64 + 1;
        let fits = |(n, q): &(usize, &Quest)| {
            let new = story.begun.get(*n).is_none_or(|b| *b == 0);
            q.start.kind == kind
                && story.trips > q.start.after
                && (new || q.start.repeat)
                && story.tasks.iter().all(|t| t.quest != *n)
                && self.chance(salt + *n as u32) < q.start.chance * share
        };
        let all: Vec<usize> = quests().iter().enumerate().filter(fits).map(|q| q.0).collect();
        let pick = (self.chance(salt + 63) * all.len() as f32) as usize;
        all.get(pick).copied()
    }
    /// Whether a scenario can be on the board of a station now. One that went wrong can be
    /// taken again, and one that ended well only if it repeats.
    fn posted(&self, n: usize) -> bool {
        let Some(story) = self.story() else { return false };
        let s = &quests()[n].start;
        let won = |id: &String| crate::quest::find(id).is_some_and(|k| story.won.contains(&k));
        s.kind == Kind::Board
            && story.trips >= s.after
            && (s.repeat || !story.won.contains(&n))
            && s.needs.as_ref().is_none_or(won)
    }
    /// Hang a few of them on the board, anywhere between the contracts.
    pub(crate) fn post_tasks(&mut self) {
        let salt = Kind::Board as u32 * 64 + 1;
        let luck = |n: &usize| self.chance(salt + *n as u32);
        let fits = |n: &usize| self.posted(*n) && luck(n) < quests()[*n].start.chance && self.task_of(*n).is_none();
        let mut all: Vec<usize> = (0..quests().len()).filter(fits).collect();
        all.sort_by(|a, b| luck(a).total_cmp(&luck(b)));
        all.truncate(POSTS);
        let spots: Vec<f32> = all.iter().map(|n| self.chance(salt + 64 + *n as u32)).collect();
        let board = &mut self.job.as_mut().expect("a job").offers;
        for (n, at) in all.into_iter().zip(spots) {
            board.insert((at * (board.len() + 1) as f32) as usize % (board.len() + 1), Post::Task(n));
        }
    }
    /// The task that a scenario is, while it goes on.
    pub fn task_of(&self, n: usize) -> Option<&Task> {
        self.story()?.tasks.iter().find(|t| t.quest == n)
    }
    /// Take one off the board of a station.
    pub(crate) fn take_task(&mut self, n: usize) {
        if self.task_of(n).is_none() {
            if !self.posted(n) {
                return self.notify("THAT ONE IS DONE");
            }
            if self.begin(n).is_none() {
                return self.notify("YOU HAVE ENOUGH TO DO   /   FINISH SOMETHING OR GIVE IT UP");
            }
        }
        let title = &quests()[n].title;
        self.each_crew(|s| s.notify(format!("CONTRACT TAKEN   /   {title}   /   MARKED ON YOUR MAP")));
    }
    // Where trips lead.
    /// Where the ring leads now. None with nothing chosen.
    pub fn goal(&self) -> Option<Goal> {
        let job = self.job.as_ref()?;
        let next = job.story.next.filter(|_| job.story.here.is_some());
        if next.is_some() {
            return next;
        }
        if let Some(to) = self.gate_ahead().filter(|_| job.run.warp) {
            return Some(Goal::Warp(to));
        }
        if let Some(hop) = job.run.dest {
            let task = job.run.stops[hop].task;
            return Some(task.map_or(Goal::Stop(hop), |t| Goal::Site(t.0, t.1)));
        }
        None
    }
    /// What a place is called on the way there.
    pub fn goal_name(&self, g: Goal) -> String {
        let job = self.job.as_ref().expect("a job");
        match g {
            Goal::Warp(n) => format!("THE {} SYSTEM", job.run.systems[n].name),
            Goal::Stop(k) => job.run.title(k),
            Goal::Site(uid, _) => {
                let t = job.story.task(uid);
                t.map_or("SOMEWHERE".into(), |t| t.mark().into())
            }
        }
    }
    /// Where a trip leads, as far as those aboard know.
    pub fn bound_for(&self) -> String {
        let Some(t) = self.trip() else {
            return String::new();
        };
        if t.arrived {
            let site = self.story().and_then(|s| s.here);
            if site.is_some_and(|h| !matches!(t.goal, Goal::Site(u, _) if u == h.uid)) {
                return "SOMETHING IN THE WAY".into();
            }
        }
        self.goal_name(t.goal)
    }
    /// The name on the ring.
    pub fn way_out(&self) -> &'static str {
        match self.goal() {
            _ if self.leaves_through() => "WORMHOLE",
            _ if self.at_station() => "EXIT",
            _ => "WAY ON",
        }
    }
    /// Every ship here that a scenario has sent, with its number.
    pub fn sent(&self) -> impl Iterator<Item = (usize, &Errand)> + '_ {
        let own = self.errand.as_ref().map(|e| (self.slot, e));
        let others = self.others().filter_map(|o| Some((o.slot, o.errand.as_ref()?)));
        own.into_iter().chain(others)
    }
    /// The numbers of a scenario's ships that are here, lowest first: the one from a
    /// site, or all of them.
    fn those(&self, uid: u32, who: &str) -> Vec<usize> {
        let own = |e: &Errand| e.uid == uid && (who.is_empty() || e.place().id == who);
        let all = self.sent().filter(|s| own(s.1));
        let mut all: Vec<usize> = all.map(|s| s.0).collect();
        all.sort_unstable();
        all
    }
    fn errand_mut(&mut self, slot: usize) -> Option<&mut Errand> {
        if slot == self.slot {
            return self.errand.as_mut();
        }
        let o = self.others_mut().find(|o| o.slot == slot)?;
        o.errand.as_mut()
    }
    /// Whether a ship is a wreck.
    fn is_wreck(&self, slot: usize) -> bool {
        self.vessel(slot).map_or(self.derelict, |o| o.derelict)
    }
    /// Whether the crew is where a site is.
    pub(crate) fn is_at(&self, uid: u32, site: usize) -> bool {
        let here = self.story().and_then(|s| s.here).filter(|h| h.uid == uid);
        let there = |e: &Errand| (e.uid, e.site) == (uid, site);
        here.is_some_and(|h| h.site == site || self.sent().any(|s| there(s.1)))
    }
    /// Whether those who are here stop people on their way.
    pub(crate) fn stopped(&self) -> bool {
        self.story().and_then(|s| s.here).is_some_and(|h| quests()[h.quest].start.kind == Kind::Ambush)
    }
    /// Whether the crew is at a place of a scenario.
    pub fn at_site(&self) -> bool {
        self.story().is_some_and(|s| s.here.is_some())
    }
    /// Whoever sent an unknown signal, and where they are. Often it is nobody.
    pub(crate) fn encounter(&mut self) -> Option<(u32, usize)> {
        if self.chance(977) > 0.5 {
            return None;
        }
        let fits = |(n, q): &(usize, &Quest)| {
            q.start.kind == Kind::Ambush && self.story().is_some_and(|s| s.tasks.iter().all(|t| t.quest != *n))
        };
        let all: Vec<usize> = quests().iter().enumerate().filter(fits).map(|q| q.0).collect();
        let n = *all.get((self.chance(978) * all.len() as f32) as usize)?;
        let q = &quests()[n];
        let site = q.stages[0].go.as_ref().and_then(|g| q.site(g))?;
        Some((self.begin(n)?, site))
    }
    /// Whoever lies in wait on a trip of so many AU, and where they do.
    pub(crate) fn waylaid(&mut self, far: f32) -> Option<Goal> {
        let story = self.tale();
        story.trips += 1;
        story.listen = Some(LISTEN);
        // Never twice in a row.
        if story.waylaid + 1 >= story.trips && story.waylaid > 0 {
            return None;
        }
        let n = self.due(Kind::Ambush, (far / LONG).min(1.))?;
        let q = &quests()[n];
        let site = q.stages[0].go.as_ref().and_then(|g| q.site(g))?;
        let uid = self.begin(n)?;
        let story = self.tale();
        story.waylaid = story.trips;
        Some(Goal::Site(uid, site))
    }
    /// The crew leaves wherever it is. A scenario that has nowhere else to go is
    /// over.
    pub(crate) fn quit_site(&mut self) {
        if self.job.is_none() {
            return;
        }
        self.tale().call = None;
        self.each_crew(|s| s.talk = None);
        self.tale().leaving = true;
        let made = self.tale().made;
        self.step_rules();
        let story = self.tale();
        story.leaving = false;
        story.parties.clear();
        story.here = None;
        // That was only about who was here, or about a call that nobody takes any more.
        story.tasks.retain(|t| !t.listed() || t.step().go.is_some() || t.uid > made);
    }
    /// The tasks that go on at a place in this system. There is no way back to it.
    pub fn bound_here(&self) -> impl Iterator<Item = &Task> {
        self.story().into_iter().flat_map(|s| s.listed()).filter(|t| t.site().is_some())
    }
    /// The crew goes to another system, without having done those.
    pub(crate) fn leave_tasks(&mut self) {
        let Some(run) = self.run() else { return };
        let text = format!("YOU LEFT IT BEHIND IN THE {} SYSTEM", run.systems[run.here].name);
        let all: Vec<(u32, &'static Quest)> = self.bound_here().map(|t| (t.uid, t.plan())).collect();
        for (uid, q) in all {
            // What led there is of no use anywhere else.
            let item = q.start.item.as_ref().filter(|_| q.start.kind == Kind::Item);
            if let Some(kind) = item.and_then(|i| crate::modules::item(i)) {
                self.hand_over(kind);
            }
            let word = crate::objectives::Word::new(self.tale().task(uid).expect("a task"), &text, None, false);
            self.tale().words.push(word);
            self.end_task(uid);
        }
    }
    /// Swap whatever is nearby for a place of a scenario, with every ship that is
    /// there.
    pub(crate) fn find_site(&mut self, uid: u32, site: usize) {
        let quest = self.tale().task(uid).expect("a task").quest;
        for slot in self.slots_beside() {
            self.let_go(slot);
        }
        self.job.as_mut().unwrap().fights.clear();
        self.settle_at(uid, quest, site);
        self.send_ship(uid, quest, site, 1, false);
        self.send_company(uid, quest, site, false);
        self.send_rocks(quest, site);
        self.truce = crate::foe::TRUCE;
    }
    /// This is where the crew is now. Whatever happened here before has not happened
    /// yet.
    fn settle_at(&mut self, uid: u32, quest: usize, site: usize) {
        let story = self.tale();
        story.here = Some(Here { uid, quest, site });
        if let Some(t) = story.task_mut(uid) {
            t.time = 0.;
            t.been = Some(site);
            t.beaten.clear();
            t.gone.clear();
            t.unfire();
        }
    }
    /// The ships that are in the same place as another one.
    fn send_company(&mut self, uid: u32, quest: usize, site: usize, late: bool) {
        let q = &quests()[quest];
        for k in q.sites[site].with.iter().filter_map(|id| q.site(id)) {
            if let Some(slot) = self.free_number().filter(|_| !self.is_there(uid, k)) {
                self.send_ship(uid, quest, k, slot, late);
            }
        }
    }
    /// The asteroids of the ships that are in one place.
    fn send_rocks(&mut self, quest: usize, site: usize) {
        let q = &quests()[quest];
        let all = std::iter::once(site).chain(q.sites[site].with.iter().filter_map(|id| q.site(id)));
        for s in all.map(|k| &q.sites[k]) {
            for (k, r) in s.rocks.iter().enumerate().skip(s.ship.is_empty() as usize) {
                let Some(slot) = self.free_number() else { return };
                let seed = self.job.as_ref().unwrap().seed ^ (site as u32 * 64 + k as u32 + 1).wrapping_mul(104_729);
                let mut b = crate::asteroid::lump(r, seed);
                b.slot = slot;
                b.flight.pos = self.onward() * Vec3::from(r.at.unwrap_or(s.at));
                self.retire(slot);
                self.job.as_mut().unwrap().rocks.push(slot);
                self.join(Vessel::from(b));
                self.aboard(slot, |s| s.fracture());
            }
        }
        self.appraise();
    }
    fn is_there(&self, uid: u32, site: usize) -> bool {
        self.sent().any(|s| (s.1.uid, s.1.site) == (uid, site))
    }
    /// Build the ship of a site and put it here under a number, with its crew. One
    /// that is `late` comes to where the crew is by now.
    fn send_ship(&mut self, uid: u32, quest: usize, site: usize, slot: usize, late: bool) {
        let place = &quests()[quest].sites[site];
        let lone = place.ship.is_empty();
        let story = self.tale();
        story.visits += 1;
        let number = FIRST + story.visits;
        let seed = self.job.as_ref().unwrap().seed ^ number.wrapping_mul(7919);
        let design = || crate::quest::ship(&place.ship).flatten().expect("the check has read it");
        let mut b = if lone {
            crate::asteroid::lump(&place.rocks[0], seed)
        } else if place.rock {
            crate::fortress::dig(&design(), seed, place.buried)
        } else {
            Sim::from_design(&design())
        };
        if place.dry {
            b.ship.pods.iter_mut().for_each(|p| p.fuel = 0.);
            // Whatever it lives on, it is not that.
            let rest = b.ship.pods.iter_mut().filter(|p| p.system != crate::modules::System::Engine);
            rest.for_each(|p| p.stats.set(crate::modules::Stat::Burn, 0.));
        }
        b.name = place.name.as_str();
        b.mine = false;
        b.slot = slot;
        b.autopilot = !place.rock && !lone;
        let on = self.onward();
        b.flight.pos = on * Vec3::from(place.at);
        b.flight.attitude = (on * Quat::from_rotation_y(crate::maths::wrap(place.turn.to_radians()))).normalize();
        b.peace = place.side != Stance::Hostile;
        b.errand = Some(Errand::new(uid, quest, site));
        if late {
            let own = self.vessel(0).map_or(&self.flight, |o| &o.flight);
            b.flight.pos += own.pos;
            b.flight.velocity = own.velocity;
            b.flight.pos = self.clear_spot(b.flight.pos);
        }
        match place.state {
            State::Running => {}
            State::Disabled => b.shut_down(),
            State::Wreck => {
                b.shut_down();
                b.batter(|k| noise(seed ^ (k * 31)));
                b.derelict = true;
            }
        }
        if place.side != Stance::Friendly && place.state != State::Wreck && !lone {
            b.lock_up(crate::auth::Side::Hostile);
        }
        b.hoard(place.gold);
        if place.side == Stance::Hostile && place.state == State::Running {
            b.lurk();
        }
        let mut kinds: Vec<usize> = place
            .items
            .iter()
            .filter_map(|i| crate::modules::item(i))
            .collect();
        kinds.extend(self.keepsakes(&place.ship));
        kinds.into_iter().for_each(|k| b.stash(k));
        // Pieces of whatever had this number before.
        self.retire(slot);
        if slot == 1 && !late {
            self.survey_wreck(&b, number, place.name.as_str());
        } else {
            self.list_goods(&b);
        }
        if lone {
            let job = self.job.as_mut().unwrap();
            job.rocks.push(slot);
            if slot == 1 {
                job.metals = crate::asteroid::metals_in(&b.hull);
            }
        }
        // There is nothing to take apart on a ship that somebody lives on.
        if place.side == Stance::Friendly || place.rock {
            self.spare_goods(slot);
        }
        if late {
            self.join(Vessel::from(b));
        } else if slot == 1 {
            self.meet(Vessel::from(b));
        } else {
            self.join(Vessel::from(b));
        }
        if place.state == State::Wreck || lone {
            self.aboard(slot, |s| s.fracture());
            self.appraise();
        }
        if place.crew > 0 {
            let skill = match place.skill {
                Skill::Regular => REGULAR,
                Skill::Veteran => VETERAN,
            };
            self.aboard(slot, |s| {
                s.man_ship(place.crew, skill);
                s.cast_crew(uid, quest, &place.id, place.side == Stance::Friendly);
                if place.state == State::Disabled {
                    // Nobody stays at a dead console.
                    for f in s.foes.iter_mut().filter(|f| f.person.slot == slot) {
                        f.person.mode = Mode::Suit;
                        f.person.crew.suited = true;
                    }
                }
            });
        }
        if place.side == Stance::Hostile {
            self.pick_fight(slot, place.bounty);
        }
    }
    /// The nearest place to one in space that no ship is close to.
    fn clear_spot(&self, at: Vec3) -> Vec3 {
        const CLEAR: f32 = 60.;
        let own = std::iter::once(self.flight.pos);
        let all: Vec<Vec3> = own.chain(self.others().map(|o| o.flight.pos)).collect();
        let free = |p: Vec3| all.iter().all(|q| q.distance(p) >= CLEAR);
        let mut spots = (0..8).flat_map(|k| {
            let r = k as f32 * 30.;
            glam::IVec3::AXES.into_iter().flat_map(move |a| [a, -a]).map(move |a| a.as_vec3() * r)
        });
        spots.find(|o| free(at + *o)).map_or(at, |o| at + o)
    }
    /// The crew of a ship here is an enemy from now on.
    fn pick_fight(&mut self, slot: usize, bounty: f32) {
        self.aboard(slot, |s| s.peace = false);
        let n = self.enemies_of(slot);
        let fights = &mut self.job.as_mut().unwrap().fights;
        fights.retain(|f| f.slot != slot);
        if n > 0 {
            fights.push(Fight::new(slot, bounty, n));
        }
    }
    fn turn_hostile(&mut self, slot: usize) {
        let Some(e) = self.errand_mut(slot).copied() else {
            return;
        };
        let place = e.place();
        if !self.peace_of(slot) || e.ally() || self.is_wreck(slot) {
            return;
        }
        // Those who are shooting already do not wait.
        if !self.fighting() {
            self.truce = DRAW;
        }
        self.pick_fight(slot, place.bounty);
        self.aboard(slot, |s| s.notice());
        self.errand_mut(slot).unwrap().fly = Fly::Hold;
        let story = self.tale();
        if story.call.is_some_and(|c| c.uid == e.uid) {
            story.call = None;
        }
        self.each_crew(|s| s.talk = None);
        self.alarm_party(slot);
        let team = |o: &Errand| !place.team.is_empty() && o.place().team == place.team;
        let mates = self.sent().filter(|s| s.1.uid == e.uid && team(s.1));
        let mates: Vec<usize> = mates.map(|s| s.0).collect();
        for n in mates {
            // Nothing happens for those that are at it already.
            self.turn_hostile(n);
        }
    }
    /// Something was done to the people of the ship in front, or to the ship.
    pub(crate) fn provoke(&mut self) {
        self.provoke_ship(self.slot);
    }
    /// The same for any ship. It only matters if one of the crew did it.
    pub(crate) fn provoke_ship(&mut self, slot: usize) {
        if slot == 0 || self.doer >= crate::body::FOE || !self.peace_of(slot) {
            return;
        }
        if let Some(e) = self.errand_mut(slot) {
            e.provoked = true;
        }
    }
    /// The people of a ship cannot fight any more, or do anything else.
    pub(crate) fn note_beaten(&mut self, e: &Errand) {
        if self.job.is_none() {
            return;
        }
        if let Some(t) = self.tale().task_mut(e.uid) {
            t.beaten.insert(e.site);
        }
    }
    /// Look after ships at peace that somebody else has shot to pieces.
    fn step_losses(&mut self) {
        let all: Vec<(usize, Errand)> = self.sent().map(|s| (s.0, *s.1)).collect();
        for (slot, mut e) in all {
            if e.down || e.place().crew == 0 || !self.peace_of(slot) {
                continue;
            }
            let own = || self.foes.iter().filter(|f| f.home == slot);
            let dead = own().any(|f| f.person.crew.lost) && !own().any(|f| f.able());
            e.quiet = if dead || self.crippled(slot) { e.quiet + DT } else { 0. };
            e.down = e.quiet > crate::bounty::QUIET;
            if e.down {
                self.note_beaten(&e);
                let name = e.place().name.as_str();
                self.inform(&format!("{name} IS LOST"));
            }
            *self.errand_mut(slot).unwrap() = e;
        }
    }
    /// Things aboard a ship that some scenario begins with.
    pub(crate) fn keepsakes(&self, ship: &str) -> Vec<usize> {
        let Some(story) = self.story().filter(|s| !s.quiet) else {
            return Vec::new();
        };
        let all = quests().iter().enumerate();
        all.filter(|(n, q)| {
            let new = story.begun.get(*n).is_none_or(|b| *b == 0);
            q.start.kind == Kind::Item
                && q.start.ships.iter().any(|s| s == ship)
                && (new || q.start.repeat)
                && story.tasks.iter().all(|t| t.quest != *n)
                && self.chance(500 + *n as u32) < q.start.chance
        })
        .filter_map(|(_, q)| crate::modules::item(q.start.item.as_ref()?))
        .collect()
    }
    /// The same for a ship from the bounty board.
    pub(crate) fn keepsakes_of(&self, name: &str) -> Vec<usize> {
        let file = CARRIERS.iter().find(|c| c.0 == name);
        file.map_or(Vec::new(), |f| self.keepsakes(f.1))
    }
    /// Put something in a free slot of this ship, or leave it by the helm.
    pub(crate) fn stash(&mut self, kind: usize) {
        let mut item = Item::new(kind, self.pos);
        let used: Vec<usize> = self.items.iter().filter_map(|i| i.slot).collect();
        let free = (0..self.slots.len()).find(|i| self.slots[*i].takes(kind) && !used.contains(i));
        match free {
            Some(i) => item.secure(i, &self.slots[i]),
            None => {
                let helm = self.ship.pods[0].mount.spawn;
                item.pos = helm.unwrap_or(self.ship.pods[0].center + 0.5);
            }
        }
        self.items.push(item);
    }
    /// Items here that some scenario begins with, once there is nobody left to
    /// mind that they are taken: name, and place in cells of this ship.
    pub fn beacons(&self) -> Vec<(&'static str, Vec3)> {
        let Some(story) = self.story() else {
            return Vec::new();
        };
        if self.fighting() || self.at_station() {
            return Vec::new();
        }
        let wanted = |kind: usize| {
            let spec = &crate::modules::catalog().items[kind];
            let all = quests().iter().enumerate();
            let mut all = all.filter(|(n, _)| story.tasks.iter().all(|t| t.quest != *n));
            all.any(|(_, q)| q.start.item.as_deref() == Some(&spec.id))
        };
        let mut out = Vec::new();
        let name = |i: &Item| i.spec().name.as_str();
        if self.slot != 0 && !self.peace {
            let found = self.items.iter().filter(|i| wanted(i.kind));
            out.extend(found.map(|i| (name(i), i.pos)));
        }
        for o in self.others().filter(|o| o.slot != 0 && !o.peace) {
            let link = crate::encounter::Link::new(&self.flight, &o.flight);
            let found = o.items.iter().filter(|i| wanted(i.kind));
            out.extend(found.map(|i| (name(i), link.back(i.pos))));
        }
        out
    }
    // What happens.
    /// One tick of every scenario. The first crew member has to be in front.
    pub(crate) fn step_story(&mut self) {
        if self.job.is_none() {
            return;
        }
        if self.under_way() {
            self.tale().call = None;
            self.each_crew(|s| s.talk = None);
            return;
        }
        let hurt = self.sent().filter(|s| s.1.provoked).map(|s| s.0);
        let hurt: Vec<usize> = hurt.collect();
        hurt.into_iter().for_each(|n| self.turn_hostile(n));
        self.step_words();
        self.step_losses();
        self.step_talk();
        self.step_parties();
        self.step_departure();
        self.step_finds();
        self.step_signals();
        for t in &mut self.tale().tasks {
            t.time += DT;
        }
        self.step_rules();
        self.cast_station();
    }
    /// Look for rules that hold now.
    fn step_rules(&mut self) {
        let uids: Vec<u32> = self.tale().tasks.iter().map(|t| t.uid).collect();
        for uid in uids {
            let Some(t) = self.tale().task(uid) else {
                continue;
            };
            let q = t.plan();
            for (k, r) in q.rules.iter().enumerate() {
                // Any of them may have changed the stage, or ended it.
                let Some(t) = self.story().and_then(|s| s.task(uid)) else {
                    break;
                };
                let id = &t.step().id;
                let now = r.stage.is_empty() || r.stage.contains(id);
                if !now || t.fired[k] || !r.when.iter().all(|c| self.holds(uid, c)) {
                    continue;
                }
                self.tale().task_mut(uid).unwrap().fired[k] = true;
                for a in &r.acts {
                    self.perform(uid, a);
                }
            }
        }
    }
    /// Whether something is the case for a task.
    pub(crate) fn holds(&self, uid: u32, c: &Cond) -> bool {
        let Some(job) = &self.job else { return false };
        let story = &job.story;
        let Some(t) = story.task(uid) else {
            return false;
        };
        let here = story.here.filter(|h| h.uid == uid);
        let arrived = job.trip.is_none();
        // The ships that it is about.
        let those = |who: &str| match here {
            Some(_) => self.those(uid, who),
            None => Vec::new(),
        };
        let flight = |n: usize| self.vessel(n).map_or(&self.flight, |o| &o.flight).pos;
        let range = |who: &str| {
            let all = those(who).into_iter();
            let all = all.map(|n| flight(n).distance(flight(0)));
            all.min_by(f32::total_cmp).filter(|_| arrived)
        };
        let any = |who: &str, is: &dyn Fn(usize, &Errand) -> bool| {
            let all = those(who);
            self.sent().any(|(n, e)| all.contains(&n) && is(n, e))
        };
        let site = |id: &str| t.plan().site(id).unwrap_or(usize::MAX);
        match c {
            Cond::At(id) => arrived && self.is_at(uid, site(id)),
            Cond::Docked => job.place == Place::Station && job.dock == Dock::Held && !self.at_pump(),
            Cond::Disarmed => self.vessel(0).map_or(&self.ship, |o| &o.ship).disarmed(),
            Cond::After(s) => t.time >= *s,
            // Toward the ring, and not just a little.
            Cond::Running => {
                let f = self.vessel(0).map_or(&self.flight, |o| &o.flight);
                let to = job.gate - f.pos;
                let come = job.gate.length() - to.length();
                arrived && job.ringed.is_some() && come > RAN && f.velocity.dot(to.normalize_or_zero()) > FLED
            }
            Cond::Near(r) => range(r.parts().0).is_some_and(|m| m <= r.parts().1),
            Cond::Far(r) => range(r.parts().0).is_some_and(|m| m >= r.parts().1),
            Cond::Flag(f) => t.flags.contains(f),
            Cond::Attacked(who) => any(who, &|_, e| e.provoked),
            Cond::Beaten(who) if who.is_empty() => {
                here.is_some() && !job.fights.is_empty() && !self.fighting()
            }
            Cond::Beaten(who) => here.is_some() && t.beaten.contains(&site(who)),
            Cond::Gone(who) => here.is_some() && t.gone.contains(&site(who)),
            Cond::Unanswered(s) => {
                let own = story.call.filter(|c| c.uid == uid && !c.open);
                own.is_some_and(|c| c.age >= *s)
            }
            Cond::Boarded(who) => any(who, &|_, e| e.boarded),
            Cond::Returned(who) => any(who, &|_, e| e.returned),
            Cond::Lost(who) => any(who, &|_, e| e.lost),
            Cond::Riding => {
                let own = |f: &crate::foe::Foe| f.rides && f.able();
                let own = |f: &crate::foe::Foe| own(f) && f.uid == uid;
                self.foes.iter().any(own)
            }
            Cond::Aboard(who) => any(who, &|n, _| {
                self.slot == n && self.bay().is_some()
                    || self.mate.as_ref().is_some_and(|m| m.slot == n)
            }),
            Cond::Holding(id) => crate::modules::item(id).is_some_and(|k| self.holding(k)),
            Cond::Dead(id) => {
                let who = t.plan().people.iter().position(|p| p.id == *id);
                let own = |f: &&crate::foe::Foe| f.uid == uid && f.cast == who;
                self.foes.iter().find(own).is_some_and(|f| f.person.crew.lost)
            }
            Cond::Heard(id) => t.plan().talk(id).is_some_and(|k| t.heard[k]),
            Cond::Leaving => story.leaving && here.is_some(),
            Cond::Ore(l) => l.of.ore().is_some_and(|k| self.ore_in_hand(k).0 >= l.t),
            Cond::Piece(l) => l.of.ore().is_some_and(|k| self.ore_in_hand(k).1 >= l.t),
            Cond::Fuel(f) => any(&f.ship, &|n, _| self.vessel(n).map_or(&self.ship, |o| &o.ship).fuel() >= f.t),
            Cond::Done(id) => crate::quest::find(id).is_some_and(|n| story.won.contains(&n)),
            Cond::Active(id) => crate::quest::find(id).is_some_and(|n| story.tasks.iter().any(|t| t.quest == n)),
            Cond::Unlocked(id) => self.unlocked(id),
            Cond::Not(c) => !self.holds(uid, c),
            Cond::Any(all) => all.iter().any(|c| self.holds(uid, c)),
        }
    }
    /// Whether somebody of the crew has an item of a kind in hand.
    fn holding(&self, kind: usize) -> bool {
        let own = self.carry.map(|i| self.items[i].kind);
        let mate = self.mate.as_ref().and_then(|m| {
            let items = self.vessel(m.slot).map_or(&self.items, |o| &o.items);
            Some(items.get(m.carry?)?.kind)
        });
        own == Some(kind) || mate == Some(kind)
    }
    /// Do something that a scenario asks for. Whoever caused it is in front.
    pub(crate) fn perform(&mut self, uid: u32, a: &Act) {
        let Some(t) = self.tale().task(uid) else {
            return;
        };
        let q = t.plan();
        let here = self.tale().here.filter(|h| h.uid == uid);
        let fly = |s: &mut Self, who: &str, fly: Fly| {
            for n in s.those(uid, who) {
                // A wreck stays, unless it is the one that was asked for.
                if who.is_empty() && s.is_wreck(n) {
                    continue;
                }
                s.errand_mut(n).unwrap().fly = fly;
            }
        };
        match a {
            Act::Stage(id) => {
                let n = q.stage(id).expect("checked");
                let t = self.tale().task_mut(uid).unwrap();
                t.stage = n;
                t.time = 0.;
                t.unfire();
                let (listed, on) = (t.listed(), t.under_way());
                if listed && (on || here.is_some()) {
                    self.inform(&q.stages[n].task);
                } else if listed {
                    self.tell_mark(uid);
                }
            }
            Act::Flag(f) => {
                self.tale().task_mut(uid).unwrap().flags.insert(f.clone());
            }
            Act::Unflag(f) => {
                self.tale().task_mut(uid).unwrap().flags.remove(f);
            }
            Act::Call(id) => self.ring(uid, q.talk(id).expect("checked")),
            Act::HangUp => {
                let story = self.tale();
                story.call = story.call.filter(|c| c.uid != uid);
            }
            Act::Notice(text) => self.inform(text),
            // Only where the ship it is about is.
            Act::Hostile(who) => {
                for n in self.those(uid, who) {
                    self.turn_hostile(n);
                }
            }
            Act::Calm(who) => {
                for n in self.those(uid, who) {
                    self.aboard(n, |s| s.peace = !s.derelict);
                    self.job.as_mut().unwrap().fights.retain(|f| f.slot != n || f.won);
                    self.errand_mut(n).unwrap().provoked = false;
                }
            }
            Act::Board(b) => {
                if let Some(n) = self.those(uid, &b.ship).first() {
                    self.send_party(*n, uid, b.crew, Some(b.trips));
                }
            }
            Act::Ride(r) => {
                if let Some(n) = self.those(uid, r.parts().0).first() {
                    self.send_party(*n, uid, r.parts().1, None);
                }
            }
            Act::Disembark => self.foes.retain(|f| !(f.rides && f.uid == uid)),
            Act::Approach(who) => fly(self, who, Fly::Near),
            Act::Hold(who) => fly(self, who, Fly::Hold),
            Act::Leave(who) => fly(self, who, Fly::Away),
            Act::Arrive(id) if here.is_some() => self.relieve_site(uid, q.site(id).unwrap()),
            Act::Join(id) if here.is_some() => self.join_site(uid, q.site(id).unwrap()),
            Act::Arrive(_) | Act::Join(_) => {}
            Act::Pay(n) => {
                self.job.as_mut().unwrap().bank += n;
                self.inform(&format!("PAID   /   {n:.0} CR"));
            }
            Act::Fine(n) => {
                let bank = &mut self.job.as_mut().unwrap().bank;
                *bank = (*bank - n).max(0.);
            }
            Act::Give(id) => {
                let kind = crate::modules::item(id).expect("checked");
                let ahead = self.basis()[0] * 20.;
                let free = !self.hull.solid_at(self.pos + ahead, 9.);
                let at = if free { self.pos + ahead } else { self.pos };
                self.items.push(Item::new(kind, at));
            }
            Act::Take(id) => self.hand_over(crate::modules::item(id).expect("checked")),
            Act::HandIn(l) => {
                if let Some(k) = l.of.ore() {
                    self.hand_in(k, l.t);
                }
            }
            Act::Unlock(id) => self.unlock(id),
            Act::Start(id) => {
                if let Some(n) = crate::quest::find(id) {
                    if let Some(new) = self.begin(n) {
                        self.tell_mark(new);
                    }
                }
            }
            Act::Win(text) | Act::Fail(text) => {
                let won = matches!(a, Act::Win(_));
                let t = self.story().and_then(|s| s.task(uid)).expect("a task");
                let had = self.measure(t).filter(|m| !won && !m.1).map(|m| m.0);
                let (word, n) = (crate::objectives::Word::new(t, text, had, won), t.quest);
                // To get away from somebody, or to turn them down, is no failure.
                let agreed = won || t.plan().start.kind == Kind::Board || t.step().fails.is_some();
                let story = self.tale();
                if won {
                    story.won.insert(n);
                }
                if agreed {
                    story.words.push(word);
                }
                self.end_task(uid);
                if !agreed {
                    self.inform(text);
                }
            }
        }
    }
    /// Tell everyone something that takes a moment to read.
    pub(crate) fn inform(&mut self, text: &str) {
        self.each_crew(|s| {
            s.notify(text);
            s.remaining = READ;
        });
    }
    /// Somewhere to go, if they like.
    fn tell_mark(&mut self, uid: u32) {
        let t = self.story().and_then(|s| s.task(uid)).filter(|t| t.listed());
        if let Some(t) = t.filter(|t| t.step().go.is_some()) {
            self.inform(&format!("MARKED ON YOUR MAP   /   {}", t.mark()));
        }
    }
    fn end_task(&mut self, uid: u32) {
        self.foes.retain(|f| !(f.rides && f.uid == uid));
        let story = self.tale();
        story.tasks.retain(|t| t.uid != uid);
        story.call = story.call.filter(|c| c.uid != uid);
    }
    /// Give a task up, or forget about a place on the map.
    pub fn drop_task(&mut self, uid: u32) {
        let Some(t) = self.story().and_then(|s| s.task(uid)) else {
            return;
        };
        let (mark, on) = (t.mark(), t.under_way());
        self.end_task(uid);
        self.inform(&format!("{}   /   {mark}", if on { "GIVEN UP" } else { "TAKEN OFF YOUR MAP" }));
    }
    /// Take an item out of somebody's hands, or else off the crew's ship.
    fn hand_over(&mut self, kind: usize) {
        let mut done = false;
        self.each_crew(|s| {
            let held = s.carry.filter(|i| s.items[*i].kind == kind);
            if let Some(i) = held.filter(|_| !done) {
                s.remove_item(i);
                done = true;
            }
        });
        if !done {
            self.aboard(0, |s| {
                if let Some(i) = s.items.iter().position(|i| i.kind == kind) {
                    s.remove_item(i);
                }
            });
        }
    }
    /// Another ship comes for the crew. The one that was here first falls dark, and
    /// drifts as a piece of wreckage.
    fn relieve_site(&mut self, uid: u32, site: usize) {
        self.each_crew(|s| {
            if s.slot == 1 {
                s.board();
            }
        });
        self.foes.retain(|f| f.rides || f.home != 1);
        if let Some(mut o) = self.let_go(1) {
            if self.debris.has_room() {
                self.debris.swallow(&mut o.hull, &o.flight, 1);
            }
            self.retire(1);
            self.appraise();
        }
        self.tale().parties.retain(|p| p.home() != 1);
        let quest = self.tale().here.unwrap().quest;
        let quiet = !self.fighting();
        self.settle_at(uid, quest, site);
        self.send_ship(uid, quest, site, 1, true);
        self.send_company(uid, quest, site, true);
        self.greet(quest, site, quiet);
    }
    /// One more ship comes, and the others stay. Nothing happens if there is no room
    /// or if it is here already.
    fn join_site(&mut self, uid: u32, site: usize) {
        let quest = self.tale().here.unwrap().quest;
        let quiet = !self.fighting();
        let Some(slot) = self.free_number().filter(|_| !self.is_there(uid, site)) else {
            return;
        };
        self.send_ship(uid, quest, site, slot, true);
        self.send_company(uid, quest, site, true);
        self.greet(quest, site, quiet);
    }
    fn greet(&mut self, quest: usize, site: usize, quiet: bool) {
        if quiet && self.fighting() {
            self.truce = crate::foe::TRUCE;
        }
        let name = &quests()[quest].sites[site].name;
        self.inform(&format!("NEW CONTACT   /   {name}"));
    }
    /// Ships that are on their way out of here.
    fn step_departure(&mut self) {
        let away = self.sent().filter(|s| s.1.fly == Fly::Away);
        let mut away: Vec<usize> = away.map(|s| s.0).collect();
        away.sort_unstable();
        for slot in away {
            if self.story().is_some_and(|s| s.parties.iter().any(|p| p.home() == slot)) {
                continue;
            }
            let guest = self.slot == slot || self.mate.as_ref().is_some_and(|m| m.slot == slot);
            if guest {
                if self.timer % 6. < DT {
                    self.inform("THEY ARE LEAVING   /   GET BACK TO YOUR OWN SHIP");
                }
                continue;
            }
            let e = self.errand_mut(slot).unwrap();
            e.gone += DT;
            let e = *e;
            // Even one without a drive is towed off in the end.
            let home = self.vessel(0).map_or(self.flight.pos, |o| o.flight.pos);
            let o = self.others_mut().find(|o| o.slot == slot).unwrap();
            let way = (o.flight.pos - home).normalize_or(Vec3::NEG_Z);
            o.flight.velocity += way * 9. * DT;
            if e.gone > AWAY {
                self.foes.retain(|f| f.rides || f.home != slot);
                self.let_go(slot);
                self.retire(slot);
                self.appraise();
                if let Some(t) = self.tale().task_mut(e.uid) {
                    t.gone.insert(e.site);
                }
            }
        }
    }
    /// Scenarios that begin with something in somebody's hands.
    fn step_finds(&mut self) {
        for (n, q) in quests().iter().enumerate() {
            let item = q.start.item.as_ref().filter(|_| q.start.kind == Kind::Item);
            let Some(kind) = item.and_then(|i| crate::modules::item(i)) else {
                continue;
            };
            let begun = self.story().and_then(|s| s.begun.get(n).copied());
            let again = q.start.repeat || begun.unwrap_or(0) == 0;
            if again && self.holding(kind) {
                if let Some(new) = self.begin(n) {
                    self.tell_mark(new);
                }
            }
        }
    }
    fn step_signals(&mut self) {
        // Somebody has to be there to hear it, in peace and away from any station.
        let home = self.slot == 0 || self.mate.as_ref().is_some_and(|m| m.slot == 0);
        let busy = self.at_site() || self.at_station() || self.fighting() || self.trip().is_some();
        let story = self.tale();
        let Some(left) = story.listen.filter(|_| home && !busy) else {
            return;
        };
        story.listen = (left > 0.).then_some(left - DT);
        if left - DT > 0. {
            return;
        }
        story.listen = None;
        if let Some(n) = self.due(Kind::Signal, 1.) {
            self.begin(n);
        }
    }
    /// Those that go on all the time.
    pub(crate) fn begin_always(&mut self) {
        for (n, q) in quests().iter().enumerate() {
            if q.start.kind == Kind::Always {
                self.begin(n);
            }
        }
    }
    /// See that everybody who should be on the station is, and nobody else.
    fn cast_station(&mut self) {
        if !self.at_station() || self.at_pump() {
            return;
        }
        let mut want = Vec::new();
        for t in &self.story().expect("a job").tasks {
            for (k, p) in t.plan().people.iter().enumerate() {
                let now = p.stages.is_empty() || p.stages.contains(&t.step().id);
                // Those who rent a unit are only where that is.
                let rents = p.room.as_ref().filter(|r| crate::lots::tenant(&r.to_uppercase()));
                let here = rents.is_none_or(|r| self.aboard_station(r));
                if p.at == STATION && now && here {
                    want.push((t.uid, t.quest, k));
                }
            }
        }
        let has = |f: &crate::foe::Foe, w: &(u32, usize, usize)| {
            (f.uid, f.quest, f.cast) == (w.0, w.1, Some(w.2))
        };
        self.foes
            .retain(|f| f.person.slot == 0 || want.iter().any(|w| has(f, w)));
        let missing: Vec<_> = want
            .into_iter()
            .filter(|w| !self.foes.iter().any(|f| f.person.slot == 1 && has(f, w)))
            .collect();
        if missing.is_empty() {
            return;
        }
        self.aboard(1, |s| {
            for (uid, quest, k) in missing {
                s.post_person(uid, quest, k);
            }
        });
    }
    /// The first thing to say after a trip.
    pub(crate) fn arrival(&self) -> Option<&'static str> {
        let story = self.story()?;
        Some(story.task(story.here?.uid)?.step().task.as_str())
    }
    pub(crate) fn story_digest(j: &Job, mut add: impl FnMut(&[f32])) {
        let s = &j.story;
        add(&[s.trips as f32, s.tasks.len() as f32, s.made as f32, s.won.len() as f32]);
        add(&[s.listen.unwrap_or(-1.), s.words.len() as f32]);
        for t in &s.tasks {
            add(&[t.quest as f32, t.stage as f32, t.time, t.flags.len() as f32]);
            add(&[t.beaten.len() as f32, t.gone.len() as f32, t.been.map_or(-1., |b| b as f32)]);
        }
        if let Some(c) = &s.call {
            add(&[c.talk as f32, c.age, c.open as u8 as f32]);
        }
        if let Some(h) = &s.here {
            add(&[h.site as f32]);
        }
        for p in &s.parties {
            add(&p.digest());
        }
    }
}
impl Task {
    /// What the map calls the place where it goes on.
    pub fn mark(&self) -> &'static str {
        self.plan().mark(self.stage)
    }
    /// The site where it goes on, if that is not at a station.
    pub fn site(&self) -> Option<usize> {
        self.plan().site(self.step().go.as_ref()?)
    }
    /// Whether the crew has begun with it, and it goes on somewhere else.
    pub fn under_way(&self) -> bool {
        let next = self.site();
        self.to_port() || self.been.is_some() && next.is_some() && next != self.been
    }
    /// Whether it goes on at a station, and any of them will do.
    pub fn to_port(&self) -> bool {
        self.step().go.as_deref() == Some(crate::quest::STATION)
    }
    /// The rules of a stage may happen again when it begins again.
    fn unfire(&mut self) {
        let q = self.plan();
        for (k, r) in q.rules.iter().enumerate() {
            if r.stage.contains(&q.stages[self.stage].id) {
                self.fired[k] = false;
            }
        }
    }
}
