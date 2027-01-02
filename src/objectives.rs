//! What the crew has agreed to do: how far along it is, how long it has, and what would
//! spoil it. The visor and the map of the sensor station show the same.
use crate::{
    asteroid::ORES,
    journey::Kind,
    quest::{Act, Cond, Rule},
    sim::Sim,
    station::Place,
    story::{Goal, Task},
};
/// Contracts are numbered from here, after the tasks.
const JOBS: u32 = 1 << 24;
/// Seconds at which the time that is left becomes a warning.
pub const SHORT: f32 = 60.;
pub struct Objective {
    /// The same for as long as it goes on.
    pub id: u32,
    pub title: String,
    /// Who it is for. Empty for nobody in particular.
    pub who: String,
    pub pays: f32,
    /// What it is about, and what to do now.
    pub about: String,
    pub step: String,
    /// How much there is of what it takes, and whether that is enough.
    pub goal: Option<(String, bool)>,
    /// Seconds.
    pub left: Option<f32>,
    pub fails: Option<String>,
}
/// Minutes and seconds.
pub fn clock(t: f32) -> String {
    let t = t.max(0.).ceil() as u32;
    format!("{}:{:02}", t / 60, t % 60)
}
/// How it ended, from whoever it was for.
#[derive(Clone, Debug)]
pub struct Word {
    pub who: &'static str,
    pub title: &'static str,
    pub text: String,
    /// What there was of what it took.
    pub had: Option<String>,
    pub won: bool,
    /// Seconds for which it stays up, not counting trips.
    pub(crate) left: f32,
}
impl Word {
    pub(crate) fn new(t: &Task, text: &str, had: Option<String>, won: bool) -> Self {
        let q = t.plan();
        let who = if q.start.faction.is_empty() { q.title.as_str() } else { q.start.faction.as_str() };
        Self { who, title: &q.title, text: text.into(), had, won, left: (5. + text.len() as f32 / 14.).min(20.) }
    }
    pub fn head(&self) -> String {
        let end = if self.won { "DONE" } else { "FAILED" };
        match self.who == self.title {
            true => format!("{}   /   {end}", self.title),
            false => format!("{}   /   {} {end}", self.who, self.title),
        }
    }
}
impl Task {
    /// The most that it can still pay.
    fn pays(&self) -> f32 {
        let (q, id) = (self.plan(), &self.step().id);
        let acts = q.rules.iter().filter(|r| r.stage.contains(id)).flat_map(|r| &r.acts);
        let now = acts.map(|a| if let Act::Pay(n) = a { *n } else { 0. }).fold(0., f32::max);
        if now > 0. { now } else { q.pays() }
    }
    /// Seconds until it is too late.
    pub fn left(&self) -> Option<f32> {
        self.step().limit.map(|l| (l - self.time).max(0.))
    }
}
impl Sim {
    /// How much the crew has of what a task takes, and whether that is enough.
    pub fn measure(&self, t: &Task) -> Option<(String, bool)> {
        let (what, have, need) = match t.step().need.as_ref()? {
            Cond::Ore(l) => {
                let k = l.of.ore()?;
                (format!("{} ABOARD", ORES[k].name), self.ore_in_hand(k).0, l.t)
            }
            Cond::Piece(l) => {
                let k = l.of.ore()?;
                (format!("{} IN ONE PIECE ABOARD", ORES[k].name), self.ore_in_hand(k).1, l.t)
            }
            Cond::Fuel(f) => {
                let k = t.plan().site(&f.ship)?;
                let slot = self.sent().find(|s| (s.1.uid, s.1.site) == (t.uid, k))?.0;
                let fuel = self.vessel(slot).map_or(&self.ship, |o| &o.ship).fuel();
                (format!("FUEL IN THE {}", t.plan().sites[k].name), fuel, f.t)
            }
            _ => return None,
        };
        // Not rounded up to what it is short of.
        let shown = (have * 10. + 0.001).floor() * 0.1;
        Some((format!("{what}   {shown:.1} OF {need:.1} T"), have >= need))
    }
    /// The task that the visor is about.
    fn foremost(&self) -> Option<&Task> {
        let story = self.story()?;
        let own = story.here.and_then(|h| story.task(h.uid));
        // At a station there is enough else to do.
        let other = || story.listed().filter(|t| t.under_way() && !self.at_station()).last();
        own.or_else(other).filter(|t| t.listed())
    }
    /// What to do about whatever goes on right here, or else about what the crew has in hand
    /// and has to finish somewhere else. A place that is only marked on the map is no task.
    pub fn current_task(&self) -> Option<&'static str> {
        Some(self.foremost()?.step().task.as_str())
    }
    /// The ore that it is about, if it takes an amount of one.
    pub fn counted(&self) -> Option<usize> {
        match self.foremost()?.step().need.as_ref()? {
            Cond::Ore(l) | Cond::Piece(l) => l.of.ore(),
            _ => None,
        }
    }
    /// What goes under that in the visor: how urgent, from 0 to 2, and the line.
    pub fn task_notes(&self) -> Vec<(u32, String)> {
        let Some(story) = self.story().filter(|_| self.trip().is_none()) else { return Vec::new() };
        let first = self.foremost();
        let mut out = Vec::new();
        let time = |left: f32| (if left < SHORT { 2 } else { 1 }, format!("{} LEFT", clock(left)));
        if let Some(t) = first {
            out.extend(self.measure(t).map(|(text, enough)| (enough as u32, text)));
            out.extend(t.left().map(time));
            out.extend(t.step().fails.as_ref().map(|f| (0, format!("FAILS IF {f}"))));
        }
        // The clock runs for the others as well.
        for t in story.listed().filter(|t| first.is_none_or(|f| f.uid != t.uid)) {
            out.extend(t.left().map(time).map(|(n, text)| (n, format!("{}   {text}", t.plan().title))));
        }
        out
    }
    /// The task that fails if the crew leaves now.
    pub fn spoils(&self) -> Option<&'static str> {
        if matches!(self.goal(), Some(Goal::Warp(_))) {
            return self.bound_here().next().map(|t| t.plan().title.as_str());
        }
        let story = self.story()?;
        let t = story.task(story.here?.uid).filter(|t| t.step().fails.is_some())?;
        let goes = |r: &&Rule| r.stage.is_empty() || r.stage.contains(&t.step().id);
        for r in t.plan().rules.iter().filter(goes) {
            if r.when.contains(&Cond::Leaving) && r.when.iter().all(|c| *c == Cond::Leaving || self.holds(t.uid, c)) {
                let ends = r.acts.iter().any(|a| matches!(a, Act::Fail(_)));
                return ends.then_some(t.plan().title.as_str());
            }
        }
        None
    }
    /// The first of the messages about how something ended.
    pub fn word(&self) -> Option<&Word> {
        self.story()?.words.first()
    }
    pub(crate) fn step_words(&mut self) {
        // Something else is up in its place.
        if self.trip().is_some() || self.caller().is_some() && self.heard().is_some() {
            return;
        }
        if let Some(w) = self.tale().words.first_mut() {
            w.left -= crate::sim::DT;
            if w.left <= 0. {
                self.tale().words.remove(0);
            }
        }
    }
    /// All that the crew has agreed to do, in the order that it did.
    pub fn objectives(&self) -> Vec<Objective> {
        let Some(job) = &self.job else { return Vec::new() };
        let mut out: Vec<Objective> = job
            .story
            .listed()
            .map(|t| {
                let (q, step) = (t.plan(), t.step());
                Objective {
                    id: t.uid,
                    title: q.title.clone(),
                    who: q.start.faction.clone(),
                    // The others have not promised anything.
                    pays: if q.start.kind == crate::quest::Kind::Board { t.pays() } else { 0. },
                    about: q.summary.clone(),
                    step: step.task.clone(),
                    goal: self.measure(t),
                    left: t.left(),
                    fails: step.fails.clone(),
                }
            })
            .collect();
        let out_there = job.place == Place::Wreck && job.trip.is_none();
        let aboard = self.carrying();
        let mut moving = false;
        for (k, s) in job.run.stops.iter().enumerate() {
            let Some(c) = s.offer else { continue };
            let here = k == job.run.at && out_there;
            let loading = self.haul().filter(|h| here && h.here && !h.unloading);
            let (about, step, goal) = match s.kind {
                Kind::Bounty if !s.seen || here && self.fighting() => (
                    format!("SOMEBODY PAYS FOR THE END OF A {}", c.name),
                    "BEAT HER CREW: SHOOT THEM OUT, OR BOARD THEM".to_owned(),
                    None,
                ),
                Kind::Freight if !s.seen => (
                    format!("{} CONTAINERS TO TAKE FROM A DEPOT TO AN OUTPOST", c.freight),
                    "FLY TO THE DEPOT AND LOAD THEM, WITH AN ARM OR A DRONE".to_owned(),
                    None,
                ),
                Kind::Freight if loading.is_some() || aboard > 0 && !moving => {
                    moving = true;
                    let all = loading.map_or(c.freight, |h| h.crates.len());
                    (
                        "CONTAINERS TO TAKE FROM A DEPOT TO AN OUTPOST. WHAT YOU LEAVE BEHIND IS LOST".to_owned(),
                        match loading {
                            Some(_) => "LOAD THEM INTO YOUR BAY".to_owned(),
                            None => "PUT THEM ON THE RACKS OF THE OUTPOST ON YOUR MAP".to_owned(),
                        },
                        Some((format!("CONTAINERS ABOARD   {aboard} OF {all}"), aboard >= all)),
                    )
                }
                _ => continue,
            };
            let pays = if c.bounty > 0. { c.bounty } else { c.value };
            out.push(Objective { id: JOBS + k as u32, title: c.title(), who: String::new(), pays, about, step, goal, left: None, fails: None });
        }
        // Loaded in another system.
        if aboard > 0 && !moving {
            out.push(Objective {
                id: JOBS - 1,
                title: "DELIVERY".into(),
                who: String::new(),
                pays: 0.,
                about: "CONTAINERS FOR AN OUTPOST. ANY OF THEM TAKES THEM".into(),
                step: "PUT THEM ON THE RACKS OF AN OUTPOST".into(),
                goal: Some((format!("CONTAINERS ABOARD   {aboard}"), true)),
                left: None,
                fails: None,
            });
        }
        out
    }
}
