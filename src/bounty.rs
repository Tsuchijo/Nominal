//! The other kind of contract: a hostile ship with a crew aboard. It pays once
//! nobody over there can fight any more, and what is left is a wreck like any
//! other. Losing costs a tow home.
use crate::{
    encounter::Vessel,
    parts::{Design, PRESETS},
    salvage::Job,
    ship::Role,
    sim::{Mode, Sim, DT},
    station::{Contract, Dock, Place},
};
use glam::{Quat, Vec3};
/// Hostile ships in the order they come up, their crews and what they pay.
const HUNTED: [(&str, usize, f32); 2] = [("RAIDER", 5, 9000.), ("GUNSHIP", 7, 16000.)];
/// Contracts for a fight are numbered from here, so as not to be taken for
/// wrecks.
const FIRST: u32 = 1 << 20;
/// Where it waits, in metres from the ship.
const POST: Vec3 = Vec3::new(60., 14., -300.);
/// What a tow costs, and the seconds until it comes.
const TOW: f32 = 4000.;
const WAIT: f32 = 6.;
/// Seconds that all of them have to be down for.
const QUIET: f32 = 3.;
/// A fight that is on.
#[derive(Clone, Copy, Debug)]
pub struct Fight {
    pub bounty: f32,
    /// How many there were.
    pub crew: usize,
    pub won: bool,
    /// Seconds since the ship was beyond help.
    adrift: f32,
    /// Seconds since anyone over there could fight.
    quiet: f32,
}
fn plan(name: &str) -> Design {
    let text = PRESETS.iter().find(|p| p.0 == name).expect("a ship").1;
    Design::from_text(text).expect("a ship")
}
/// A fight for the board.
pub(crate) fn offer(round: u32) -> Contract {
    let (name, _, bounty) = HUNTED[round as usize % HUNTED.len()];
    let prices = plan(name).modules().map(|m| m.price).collect::<Vec<_>>();
    Contract {
        number: FIRST + round,
        name,
        parts: prices.iter().filter(|p| **p > 0.).count(),
        value: prices.iter().sum(),
        bounty,
        metals: Default::default(),
    }
}
pub(crate) fn hunted(number: u32) -> bool {
    (FIRST..2 * FIRST).contains(&number)
}
impl Sim {
    /// A ship and crew already within sight of a hostile one.
    pub fn hunt(design: &Design, seed: u32, round: u32, two: bool) -> Self {
        let mut a = Self::with_crew(design, two);
        a.job = Some(Job::new(seed));
        a.find_enemy(FIRST + round);
        a.each_crew(|s| {
            s.notify("HOSTILE SHIP AHEAD   /   MAN THE HELM AND THE GUNS");
            s.remaining = 9.;
        });
        a
    }
    /// Swap whatever is nearby for a hostile ship.
    pub(crate) fn find_enemy(&mut self, number: u32) {
        let (name, crew, bounty) = HUNTED[(number - FIRST) as usize % HUNTED.len()];
        let mut b = Sim::from_design(&plan(name));
        b.name = name;
        b.mine = false;
        b.slot = 1;
        b.autopilot = true;
        b.flight.pos = POST;
        b.flight.attitude = Quat::from_rotation_y(2.6);
        b.lock_up(crate::auth::Side::Hostile);
        self.survey_wreck(&b, number, name);
        self.meet(Vessel::from(b));
        self.visit(|s| s.man_ship(crew));
        self.truce = crate::foe::TRUCE;
        let job = self.job.as_mut().expect("a job");
        job.fight = Some(Fight {
            bounty,
            crew: self.foes.len(),
            won: false,
            adrift: 0.,
            quiet: 0.,
        });
    }
    /// Whether there is still somebody to fight.
    pub fn fighting(&self) -> bool {
        let fight = self.job.as_ref().and_then(|j| j.fight);
        fight.is_some_and(|f| !f.won)
    }
    /// Whether the crew's ship can still take them home, or be made to.
    fn seaworthy(&self) -> bool {
        let ship = match &self.other {
            Some(o) if self.slot != 0 => &o.ship,
            _ => &self.ship,
        };
        let any = |r: Role| {
            let mut pods = ship.pods.iter().filter(|p| p.spec.role == r).peekable();
            pods.peek().is_none() || pods.any(|p| !p.wrecked)
        };
        any(Role::Bridge) && any(Role::Engine) && any(Role::Distribution)
    }
    /// One tick of a fight. The first crew member has to be in front.
    pub(crate) fn step_fight(&mut self) {
        let Some(mut fight) = self.job.as_ref().and_then(|j| j.fight) else {
            return;
        };
        if self.trip().is_some() {
            return;
        }
        // Whoever is only stunned may still get up.
        fight.quiet = if self.enemies() == 0 {
            fight.quiet + DT
        } else {
            0.
        };
        if !fight.won && fight.quiet > QUIET {
            fight.won = true;
            self.win(fight.bounty);
        }
        let lost = !self.seaworthy();
        fight.adrift = if lost { fight.adrift + DT } else { 0. };
        if lost && fight.adrift <= DT * 1.5 {
            self.each_crew(|s| {
                s.notify("YOUR SHIP IS LOST   /   A TUG IS ON ITS WAY");
                s.remaining = WAIT;
            });
        }
        self.job.as_mut().unwrap().fight = Some(fight);
        if fight.adrift > WAIT {
            self.tow();
        }
    }
    fn win(&mut self, bounty: f32) {
        // Those who are left give up.
        for f in &mut self.foes {
            f.person.crew.lost = true;
        }
        // Nobody holds on to it any more, so it is free to take apart.
        let far = self.slot == 0;
        self.aboard(far, |s| {
            s.derelict = true;
            s.autopilot = false;
        });
        self.job.as_mut().unwrap().bank += bounty;
        self.each_crew(|s| {
            s.notify(format!(
                "THEIR CREW IS BEATEN   /   BOUNTY {bounty:.0} CR   /   THE SHIP IS YOURS TO SCRAP"
            ));
            s.remaining = 8.;
        });
    }
    /// Back to the station with a ship like the one that was lost.
    fn tow(&mut self) {
        self.each_crew(|s| {
            s.mode = Mode::Suit;
            s.carry = None;
            s.grab = None;
            if s.slot != 0 {
                s.board();
            }
            s.crew = Default::default();
            s.velocity = Vec3::ZERO;
        });
        self.leave_wreck();
        self.debris.bodies.clear();
        self.debris.dirty = true;
        self.debris.packed.truncate(crate::fracture::models());
        self.ordnance.clear();
        self.lock = None;
        let design = self.design.clone().expect("a ship from the yard");
        self.replace_ship(&design);
        self.moor();
        let job = self.job.as_mut().unwrap();
        job.dock = Dock::Held;
        job.fees += TOW;
        debug_assert!(job.place == Place::Station);
        self.exchange();
        let hall = self.ship.pods[0].mount.spawn.unwrap_or(self.pos);
        let slot = self.slot;
        if let Some(m) = &mut self.mate {
            m.slot = slot;
        }
        self.each_crew(|s| {
            s.pos = hall + Vec3::X * 16. * s.id as f32;
            s.velocity = Vec3::ZERO;
            s.head = Quat::IDENTITY;
            s.footing.reset();
            s.notify(format!(
                "TOWED HOME   /   A NEW SHIP IS IN YOUR BERTH   /   {TOW:.0} CR"
            ));
            s.remaining = 9.;
        });
    }
}
