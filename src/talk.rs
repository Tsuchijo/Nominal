//! Talking to people, over the radio or face to face. Everyone on the ship shares
//! one radio, at the sensor station. A talk in person belongs to whoever began it.
use crate::{
    foe::Foe,
    quest::{Reply, Talk},
    sim::{Mode, Sim, DT},
    story::Call,
};
use glam::Vec3;
/// How far off somebody can be spoken to, in cells, and when they are left alone.
const EARSHOT: f32 = 70.;
const PARTING: f32 = 130.;
/// Radians off the middle of the view.
const LOOK: f32 = 0.22;
/// Stands for the scenario of a call from a crew that wants to surrender. The talk is
/// then the number of their ship.
const OFFER: u32 = u32::MAX;
const PLEA: &str = "Cease fire! Our guns are dead and we are done. Let us live and the ship is yours.";
const TERMS: [&str; 2] = ["WE ACCEPT YOUR SURRENDER", "NO. FIGHT ON"];
/// Letters a second that come up of what is said on the radio.
const CRAWL: f32 = 75.;
/// Somebody that a crew member is talking to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Chat {
    /// Number of the person, and of the talk of their scenario.
    pub who: usize,
    pub talk: usize,
}
/// What can be said now: each answer and its number in the file. One that only
/// ends the talk has none.
pub type Answers = Vec<(&'static str, Option<usize>)>;
impl Sim {
    /// What is being said, and what can be said to it.
    fn choices(&self, uid: u32, talk: usize) -> Option<(&'static Talk, Answers)> {
        let t = self.story()?.task(uid)?;
        let talk = &t.plan().talks[talk];
        let open = |o: &&'static Reply| o.given.iter().all(|c| self.holds(uid, c));
        let all = talk.options.iter().enumerate();
        let mut all: Answers = all
            .filter(|(_, o)| open(o))
            .map(|(k, o)| (o.text.as_str(), Some(k)))
            .collect();
        all.truncate(crate::quest::ANSWERS);
        if all.is_empty() {
            all.push(("GOODBYE", None));
        }
        Some((talk, all))
    }
    /// The task board and the radio are aboard the crew's own ship.
    pub fn call(&self) -> Option<Call> {
        self.story()?.call
    }
    /// Who is on the radio.
    pub fn caller(&self) -> Option<&'static str> {
        let c = self.call()?;
        if c.uid == OFFER {
            return self.vessel(c.talk).map(|o| o.name).or(Some(self.name));
        }
        let q = self.story()?.task(c.uid)?.plan();
        Some(q.speaker(&q.talks[c.talk].who))
    }
    /// What they say, once somebody has answered.
    pub fn heard(&self) -> Option<(&'static str, Answers)> {
        let c = self.call().filter(|c| c.open)?;
        if c.uid == OFFER {
            return Some((PLEA, TERMS.iter().map(|t| (*t, None)).collect()));
        }
        let (t, all) = self.choices(c.uid, c.talk)?;
        Some((t.text.as_str(), all))
    }
    /// Whoever this crew member is talking to: name, text and answers.
    pub fn chatting(&self) -> Option<(&'static str, &'static str, Answers)> {
        let c = self.talk?;
        let f = self.foes.iter().find(|f| f.person.id == c.who)?;
        let (t, all) = self.choices(f.uid, c.talk)?;
        let q = self.story()?.task(f.uid)?.plan();
        Some((q.speaker(&t.who), t.text.as_str(), all))
    }
    /// Whether the crew of a ship has asked to surrender and waits for an answer.
    pub(crate) fn offering(&self, slot: usize) -> bool {
        self.call().is_some_and(|c| c.uid == OFFER && c.talk == slot)
    }
    /// How many letters of that are there so far.
    pub fn crawled(&self) -> usize {
        self.call().filter(|c| c.open).map_or(0, |c| (c.said * CRAWL) as usize)
    }
    /// Whether more of them are still to come.
    pub fn crawling(&self) -> bool {
        self.heard().is_some_and(|(text, _)| self.crawled() < text.len())
    }
    /// Whether it is a crew that wants to surrender.
    pub fn pleading(&self) -> bool {
        self.call().is_some_and(|c| c.uid == OFFER)
    }
    /// They ask, unless somebody else is on the radio. Returns for how many seconds they
    /// have waited.
    pub(crate) fn offer_surrender(&mut self, slot: usize) -> f32 {
        if let Some(c) = self.call() {
            return if self.offering(slot) { c.age } else { 0. };
        }
        self.tale().call = Some(Call { uid: OFFER, talk: slot, open: false, age: 0., said: 0. });
        let who = self.caller().unwrap_or("THE ENEMY");
        self.each_crew(|s| {
            s.notify(format!("{who} WANTS TO SURRENDER   /   ANSWER AT THE SENSOR STATION"));
            s.remaining = 8.;
        });
        0.
    }
    /// They take it back, or it is settled.
    pub(crate) fn end_offer(&mut self, slot: usize) {
        if self.offering(slot) {
            self.tale().call = None;
        }
    }
    /// Begin to ring, or go on with a talk that is under way.
    pub(crate) fn ring(&mut self, uid: u32, talk: usize) {
        let story = self.tale();
        let open = story.call.is_some_and(|c| c.uid == uid && c.open);
        story.call = Some(Call {
            uid,
            talk,
            open,
            age: 0.,
            said: 0.,
        });
        if open {
            self.say(uid, talk);
            return;
        }
        let who = self.caller().unwrap_or("SOMEBODY");
        self.each_crew(|s| {
            s.notify(format!(
                "INCOMING CALL   /   {who}   /   ANSWER AT THE SENSOR STATION"
            ));
            s.remaining = 8.;
        });
    }
    /// Something has been said. Whatever comes of that happens now.
    fn say(&mut self, uid: u32, talk: usize) {
        let story = self.tale();
        let Some(t) = story.tasks.iter_mut().find(|t| t.uid == uid) else {
            return;
        };
        t.heard[talk] = true;
        let acts = &t.plan().talks[talk].acts;
        for a in acts {
            self.perform(uid, a);
        }
    }
    /// Give one of the answers on the radio. The first one takes the call.
    pub fn answer_call(&mut self, n: usize) {
        let Some(c) = self.call() else { return };
        if !c.open {
            if n > 0 {
                return;
            }
            let call = self.tale().call.as_mut().unwrap();
            (call.open, call.said) = (true, 0.);
            if c.uid == OFFER {
                return;
            }
            return self.say(c.uid, c.talk);
        }
        if c.uid == OFFER {
            if n < TERMS.len() {
                let fights = self.job.iter_mut().flat_map(|j| &mut j.fights);
                fights.filter(|f| f.slot == c.talk).for_each(|f| f.answer = Some(n == 0));
                self.tale().call = None;
            }
            return;
        }
        let Some((_, all)) = self.choices(c.uid, c.talk) else {
            return;
        };
        let Some(&(_, pick)) = all.get(n) else { return };
        let next = self.reply(c.uid, c.talk, pick);
        // What came of it may have begun another talk already.
        let now = self.call();
        if now.is_none_or(|x| (x.uid, x.talk, x.open) != (c.uid, c.talk, true)) {
            return;
        }
        match next {
            Some(talk) => {
                let call = self.tale().call.as_mut().unwrap();
                (call.talk, call.age, call.said) = (talk, 0., 0.);
                self.say(c.uid, talk);
            }
            None => self.tale().call = None,
        }
    }
    /// What an answer leads to: first what it does, then what they say to it.
    fn reply(&mut self, uid: u32, talk: usize, pick: Option<usize>) -> Option<usize> {
        let q = self.story()?.task(uid)?.plan();
        let o = &q.talks[talk].options[pick?];
        for a in &o.acts {
            self.perform(uid, a);
        }
        // It may be over now.
        self.story()?.task(uid)?;
        q.talk(o.to.as_ref()?)
    }
    /// The first thing that somebody has to say now.
    fn opening(&self, f: &Foe) -> Option<usize> {
        let q = self.story()?.task(f.uid)?.plan();
        let mut lines = q.people[f.cast?].talk.iter().filter_map(|t| q.talk(t));
        lines.find(|t| {
            let given = &q.talks[*t].given;
            given.iter().all(|c| self.holds(f.uid, c))
        })
    }
    /// Somebody in view and close by who has something to say: their number and
    /// name.
    pub fn aimed_person(&self) -> Option<(usize, &'static str)> {
        if self.mode != Mode::Suit || self.talk.is_some() {
            return None;
        }
        let ahead = self.basis()[0];
        let near = self.foes.iter().filter(|f| {
            let p = &f.person;
            let to = p.pos - Vec3::Y * 4. - self.pos;
            let calm = f.friend || self.peace_of(f.home);
            p.slot == self.slot && calm && f.able() && to.length() < EARSHOT
        });
        let off = |f: &Foe| {
            let to = f.person.pos - self.pos;
            // Any part of them will do.
            let low = to - f.person.head * Vec3::Y * 10.;
            to.angle_between(ahead).min(low.angle_between(ahead))
        };
        let clear = |f: &&Foe| {
            let to = f.person.pos - self.pos;
            let wall = self
                .hull
                .pick_within(self.pos, to.normalize_or_zero(), to.length() - 6.);
            wall.is_none()
        };
        let best = near
            .map(|f| (off(f), f))
            .filter(|f| f.0 < LOOK && clear(&f.1))
            .min_by(|a, b| a.0.total_cmp(&b.0))?
            .1;
        self.opening(best)?;
        Some((best.person.id, self.name_of(best)?))
    }
    /// What somebody with a name is called.
    pub fn name_of(&self, f: &Foe) -> Option<&'static str> {
        let q = self.story()?.task(f.uid)?.plan();
        Some(&q.people[f.cast?].name)
    }
    /// Speak to whoever is in view. False if there is nobody.
    pub(crate) fn speak(&mut self) -> bool {
        let Some((who, _)) = self.aimed_person() else {
            return false;
        };
        let f = self.foes.iter().find(|f| f.person.id == who).unwrap();
        let (uid, Some(talk)) = (f.uid, self.opening(f)) else {
            return false;
        };
        self.talk = Some(Chat { who, talk });
        self.say(uid, talk);
        true
    }
    /// Give one of the answers to whoever this crew member is talking to.
    pub fn answer(&mut self, n: usize) {
        let Some(c) = self.talk else { return };
        let Some(f) = self.foes.iter().find(|f| f.person.id == c.who) else {
            self.talk = None;
            return;
        };
        let uid = f.uid;
        let Some((_, all)) = self.choices(uid, c.talk) else {
            self.talk = None;
            return;
        };
        let Some(&(_, pick)) = all.get(n) else { return };
        let next = self.reply(uid, c.talk, pick);
        if self.talk != Some(c) {
            return;
        }
        self.talk = next.map(|talk| Chat { who: c.who, talk });
        if let Some(talk) = next {
            self.say(uid, talk);
        }
    }
    /// One tick of every talk. People stop when they are left standing.
    pub(crate) fn step_talk(&mut self) {
        if let Some(c) = &mut self.tale().call {
            c.age += DT;
            c.said += DT;
        }
        let gone = self.call().is_some_and(|c| match c.uid {
            OFFER => self.vessel(c.talk).is_none() && self.slot != c.talk,
            _ => self.choices(c.uid, c.talk).is_none(),
        });
        if gone {
            self.tale().call = None;
        }
        self.each_crew(|s| {
            let Some(c) = s.talk else { return };
            let own = |f: &&Foe| f.person.id == c.who && f.person.slot == s.slot;
            let f = s.foes.iter().find(own);
            let stays = f.is_some_and(|f| {
                f.able()
                    && (f.friend || s.peace_of(f.home))
                    && f.person.pos.distance(s.pos) < PARTING
                    && s.choices(f.uid, c.talk).is_some()
            });
            if !stays || s.senseless() || s.mode != Mode::Suit {
                s.talk = None;
            }
        });
    }
}
