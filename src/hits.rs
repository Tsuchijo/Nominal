//! What became of the shots that the crew fired. Whoever fired hears it and sees a mark
//! where it happened, and nobody else does. Nothing in the game goes by this.
use crate::{
    encounter::Strike,
    sim::Sim,
};
use glam::Vec3;
use std::collections::VecDeque;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// It did some harm.
    Hit,
    /// Armor took it, or it bounced off.
    Armor,
    /// Shot down on its way.
    Lost,
}
impl Outcome {
    /// Seconds that the mark stays.
    pub fn stays(self) -> f32 {
        match self {
            Self::Lost => 1.4,
            _ => 0.45,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Score {
    pub what: Outcome,
    /// The crew member who fired.
    pub who: usize,
    /// In space, in metres, and how fast that place moves.
    pub at: Vec3,
    pub drift: Vec3,
    /// Sim::timer when it happened, and a number that only goes up.
    pub time: f32,
    pub number: u32,
}
/// The last few. The window has long seen those before.
const KEPT: usize = 128;
#[derive(Default)]
pub struct Scores {
    pub all: VecDeque<Score>,
    count: u32,
}
impl Sim {
    pub(crate) fn score(&mut self, who: usize, what: Outcome, at: Vec3, drift: Vec3) {
        // The enemy does not need to know.
        if who >= crate::body::FOE {
            return;
        }
        let time = self.timer;
        let all = &mut self.ordnance.scores;
        all.count = all.count.wrapping_add(1);
        if all.all.len() == KEPT {
            all.all.pop_front();
        }
        all.all.push_back(Score { what, who, at, drift, time, number: all.count });
    }
    /// The same for a hit on a ship. `held` is for what did not get through. To be called
    /// before it does its harm, as the armor may be gone after that.
    pub(crate) fn score_ship(&mut self, who: usize, hit: &Strike, held: bool) {
        if who >= crate::body::FOE || hit.body.is_some() || self.stony(hit.ship) || self.ours(hit.ship) {
            return;
        }
        let (at, drift, armor) = self.aboard(hit.ship, |s| {
            let at = s.global(hit.at);
            (at, s.drift(at), s.ship.armored(hit.at + hit.dir * 0.5))
        });
        let what = if held || armor { Outcome::Armor } else { Outcome::Hit };
        self.score(who, what, at, drift);
    }
    /// What the one at this computer is to see right now, and for how long already.
    pub fn scored(&self) -> impl Iterator<Item = (Score, f32)> + '_ {
        let all = self.ordnance.scores.all.iter().filter(|h| h.who == self.id);
        let all = all.map(|h| (*h, self.timer - h.time));
        all.filter(|(h, age)| (0. ..h.what.stays()).contains(age))
    }
}
