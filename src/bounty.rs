//! The other kind of contract: a hostile ship with a crew aboard. It pays once
//! nobody over there can fight any more, and what is left is a wreck like any
//! other. Losing costs a tow home.
use crate::{
    asteroid::{GOLD, ORES},
    encounter::Vessel,
    foe::{Skill, REGULAR, VETERAN},
    parts::{Design, HULLS},
    salvage::{Job, Worth},
    ship::Role,
    sim::{Sim, DT},
    station::Contract,
};
use glam::{Quat, Vec3};
/// A hostile ship, how many are aboard, how good they are, what she pays, and how
/// many cubes of gold are in her storeroom.
type Quarry = (&'static str, usize, Skill, f32, usize);
/// Hostile ships in the order they come up.
const HUNTED: [Quarry; 2] = [
    ("RAIDER", 8, REGULAR, 12000., 4),
    ("GUNSHIP", 8, REGULAR, 16000., 0),
];
/// A harder one. Nobody sells these. Its point defense looks every way, several
/// turrets deep, so torpedoes only get through where some of it has been shot away.
const FEARED: Quarry = ("HEAVY RAIDER", 11, VETERAN, 30000., 8);
/// Their own ships, which are not what the yard sells by that name. Raiders have
/// chain guns and frag cannons, and the larger two add autocannons.
const OWN: [(&str, &str); 3] = [
    ("RAIDER", include_str!("../ships/armed_raider.txt")),
    ("GUNSHIP", include_str!("../ships/pirate_gunship.txt")),
    ("HEAVY RAIDER", include_str!("../ships/heavy_raider.txt")),
];
/// Contracts for a fight are numbered from here, so as not to be taken for
/// wrecks, and those for a hard one from further on.
const FIRST: u32 = 1 << 20;
pub(crate) const HARD: u32 = FIRST + (1 << 19);
/// Where it waits, in metres from the ship.
const POST: Vec3 = Vec3::new(60., 14., -300.);
/// Seconds that all of them have to be down for.
pub(crate) const QUIET: f32 = 3.;
/// Seconds between looks at whether a ship can still shoot.
const LOOK: f32 = 0.5;
/// Seconds that a crew tries to get its guns back before some of them come over to
/// board, and before those who are left offer to surrender.
const MEND: f32 = 40.;
const YIELD: f32 = 100.;
/// Seconds before they offer it when there is no hope for their ship, and until they ask
/// again after a no.
const DESPAIR: f32 = 8.;
const AGAIN: f32 = 90.;
/// Seconds without an answer that they take for a yes, so that a crew whose radio is gone
/// can still win.
const SILENCE: f32 = 120.;
/// A fight that is on.
#[derive(Clone, Copy, Debug)]
pub struct Fight {
    /// Number of the ship. 0 once there is nothing left of it.
    pub slot: usize,
    pub bounty: f32,
    /// How many there were.
    pub crew: usize,
    pub won: bool,
    /// Seconds since anyone over there could fight.
    quiet: f32,
    /// Whether the ship ever could shoot, and seconds since it last could, or since the
    /// crew would not let them surrender.
    armed: bool,
    helpless: f32,
    /// Whether they have tried to board since then, and whether they were told no.
    stormed: bool,
    refused: bool,
    /// What the crew has just said to their offer.
    pub(crate) answer: Option<bool>,
}
impl Fight {
    pub(crate) fn new(slot: usize, bounty: f32, crew: usize) -> Self {
        Self {
            slot,
            bounty,
            crew,
            won: false,
            quiet: 0.,
            armed: false,
            helpless: 0.,
            stormed: false,
            refused: false,
            answer: None,
        }
    }
}
fn plan(name: &str) -> Design {
    let mut all = OWN.iter().chain(&HULLS);
    let text = all.find(|p| p.0 == name).expect("a ship").1;
    Design::from_text(text).expect("a ship")
}
/// The ship behind a contract, its crew and what it pays.
fn quarry(number: u32) -> Quarry {
    if number >= HARD {
        FEARED
    } else {
        HUNTED[(number - FIRST) as usize % HUNTED.len()]
    }
}
/// A fight for the board, or a hard one.
pub(crate) fn offer(round: u32, hard: bool) -> Contract {
    let number = round + if hard { HARD } else { FIRST };
    let (name, _, _, bounty, gold) = quarry(number);
    let prices = plan(name).modules().map(|m| m.price).collect::<Vec<_>>();
    Contract {
        number,
        name,
        parts: prices.iter().filter(|p| **p > 0.).count(),
        value: prices.iter().sum(),
        bounty,
        loot: gold as f32 * ORES[GOLD].load * ORES[GOLD].pay,
        freight: 0,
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
    /// The same with the harder one.
    pub fn hunt_heavy(design: &Design, seed: u32, two: bool) -> Self {
        Self::hunt(design, seed, HARD - FIRST, two)
    }
    /// Swap whatever is nearby for a hostile ship.
    pub(crate) fn find_enemy(&mut self, number: u32) {
        let (name, crew, skill, bounty, gold) = quarry(number);
        let mut b = Sim::from_design(&plan(name));
        b.name = name;
        b.mine = false;
        b.slot = 1;
        b.autopilot = true;
        b.flight.pos = POST;
        b.flight.attitude = Quat::from_rotation_y(2.6);
        b.lock_up(crate::auth::Side::Hostile);
        b.hoard(gold);
        b.lurk();
        for kind in self.keepsakes_of(name) {
            b.stash(kind);
        }
        self.survey_wreck(&b, number, name);
        self.meet(Vessel::from(b));
        self.aboard(1, |s| s.man_ship(crew, skill));
        self.truce = crate::foe::TRUCE;
        let hands = self.enemies_of(1);
        let job = self.job.as_mut().expect("a job");
        job.fights = vec![Fight::new(1, bounty, hands)];
    }
    /// Clear shelves in the storeroom of this ship for cubes of gold.
    pub(crate) fn hoard(&mut self, cubes: usize) {
        let room = |s: &Self, p: Vec3| {
            let pod = s.ship.tile_pod(p).map(|i| &s.ship.pods[i]);
            pod.is_some_and(|p| p.spec.name == "MEDIUM STORAGE")
        };
        // Any other shelf will do if there are not enough in there.
        let large = |i: &usize| self.slots[*i].size >= crate::modules::Size::Medium;
        let own = (0..self.slots.len()).filter(|i| room(self, self.slots[*i].pos));
        let rest = (0..self.slots.len()).filter(|i| !room(self, self.slots[*i].pos));
        let shelves: Vec<usize> = own.chain(rest.filter(large)).take(cubes).collect();
        for i in shelves {
            if let Some(k) = self.items.iter().position(|o| o.slot == Some(i)) {
                self.remove_item(k);
            }
            let slot = self.slots[i];
            if let Some(mut cube) = crate::press::cube(Worth::pure(GOLD), slot.pos) {
                cube.secure(i, &slot);
                self.items.push(cube);
            }
        }
    }
    /// Every ship here that has fought the crew, or still does.
    pub fn fights(&self) -> impl Iterator<Item = &Fight> + '_ {
        self.job.iter().flat_map(|j| &j.fights)
    }
    /// Whether there is still somebody to fight.
    pub fn fighting(&self) -> bool {
        self.fights().any(|f| !f.won)
    }
    /// Whether the crew's ship can still take them home, or be made to.
    pub(crate) fn seaworthy(&self, slot: usize) -> bool {
        let Some(ship) = self.ship_in(slot) else {
            return false;
        };
        let any = |r: Role| {
            let mut pods = ship.pods.iter().filter(|p| p.spec.role == r).peekable();
            pods.peek().is_none() || pods.any(|p| !p.wrecked)
        };
        any(Role::Bridge) && any(Role::Engine) && any(Role::Distribution)
    }
    fn ship_in(&self, slot: usize) -> Option<&crate::ship::Ship> {
        if self.slot == slot {
            return Some(&self.ship);
        }
        self.vessel(slot).map(|o| &o.ship)
    }
    /// Whether a ship can neither get away nor shoot any more.
    pub(crate) fn crippled(&self, slot: usize) -> bool {
        let Some(ship) = self.ship_in(slot) else {
            return true;
        };
        // A place that never flew is not beaten by taking its engines.
        if self.stony(slot) {
            return false;
        }
        let works = |p: &crate::ship::Pod| p.terminal && !p.wrecked;
        let gun = ship.pods.iter().any(|p| p.system.weapon() && works(p));
        let desk = |p: &crate::ship::Pod| p.spec.role == Role::Weapons;
        let desk = ship.pods.iter().any(|p| desk(p) && works(p));
        !self.seaworthy(slot) && !(gun && desk)
    }
    /// One tick of every fight. The first crew member has to be in front.
    pub(crate) fn step_fight(&mut self) {
        let all = self.job.as_ref().map_or(0, |j| j.fights.len());
        if all == 0 || self.trip().is_some() {
            return;
        }
        for k in 0..all {
            let mut fight = self.job.as_ref().unwrap().fights[k];
            if fight.won {
                continue;
            }
            let mut yields = false;
            if self.timer % LOOK < DT {
                yields = self.last_resort(&mut fight);
            }
            // Whoever is only stunned may still get up.
            fight.quiet = if self.enemies_of(fight.slot) == 0 {
                fight.quiet + DT
            } else {
                0.
            };
            fight.won = yields || fight.quiet > QUIET;
            self.job.as_mut().unwrap().fights[k] = fight;
            if fight.won {
                self.win(fight, yields);
            }
        }
    }
    /// What a crew does once it cannot shoot any more: it repairs what it can, some of
    /// them board, and they offer to surrender. True once that is settled.
    fn last_resort(&mut self, fight: &mut Fight) -> bool {
        let slot = fight.slot;
        // Nobody storms out of a base in the rock.
        if self.ship_in(slot).is_none() || self.stony(slot) {
            return false;
        }
        let (armed, hopeless) = self.aboard(slot, |s| (s.armed() || s.nav.dark, s.hopeless()));
        let hopeless = hopeless || self.crippled(slot);
        if armed && !self.crippled(slot) {
            let quiet = fight.quiet;
            *fight = Fight { armed: true, quiet, ..Fight::new(slot, fight.bounty, fight.crew) };
            self.end_offer(slot);
            return false;
        }
        if !fight.armed && !hopeless {
            // It never had any guns, so that is not why they would give up.
            return false;
        }
        // Whoever has come over fights on.
        if self.boarders(slot) || self.enemies_of(slot) == 0 {
            self.end_offer(slot);
            return false;
        }
        match fight.answer.take() {
            Some(true) => {
                self.alarm_party(slot);
                return true;
            }
            Some(false) => (fight.refused, fight.stormed, fight.helpless) = (true, false, 0.),
            None => {}
        }
        fight.helpless += LOOK;
        if fight.refused && fight.helpless > AGAIN {
            fight.refused = false;
        }
        // Once they have asked they wait, unless they can shoot again.
        let begs = self.offering(slot) || fight.helpless > if hopeless { DESPAIR } else { YIELD };
        if begs && !fight.refused {
            // Those who have not left by now stay.
            self.alarm_party(slot);
            return self.offer_surrender(slot) > SILENCE;
        }
        let desperate = fight.refused || fight.helpless > MEND;
        if desperate && !fight.stormed && self.storm(slot) {
            fight.stormed = true;
            let name = self.vessel(slot).map_or(self.name, |o| o.name);
            self.each_crew(|s| {
                s.notify(format!("{name} CANNOT SHOOT   /   HER CREW IS COMING OVER TO BOARD"));
                s.remaining = 6.;
            });
        }
        false
    }
    /// `yields` if those who are left have surrendered.
    fn win(&mut self, fight: Fight, yields: bool) {
        let Fight { slot, bounty, .. } = fight;
        self.end_offer(slot);
        let own = |f: &&mut crate::foe::Foe| !f.friend && f.home == slot;
        for f in self.foes.iter_mut().filter(own) {
            match yields && f.able() {
                true => f.surrender(),
                false => f.person.crew.lost = true,
            }
        }
        // Nobody holds on to it any more, so it is free to take apart.
        let stone = self.stony(slot);
        let name = self.vessel(slot).map_or(self.name, |o| o.name);
        let errand = self.try_aboard(slot, |s| {
            if s.stone {
                // Its rooms stay as they are, and its doors open for anyone.
                s.keys = crate::auth::Side::Players;
                return s.errand;
            }
            s.derelict = true;
            s.autopilot = false;
            s.errand
        });
        if let Some(e) = errand.flatten() {
            self.note_beaten(&e);
        }
        let left = self.fights().filter(|f| !f.won).count();
        let beacon = self.beacons().first().map(|b| b.0);
        self.job.as_mut().unwrap().bank += bounty;
        self.each_crew(|s| {
            let paid = match bounty {
                b if b > 0. => format!("   /   BOUNTY {b:.0} CR"),
                _ => String::new(),
            };
            if left > 0 {
                let more = match left {
                    1 => "ONE MORE TO GO".into(),
                    n => format!("{n} MORE TO GO"),
                };
                s.notify(format!("{name} {}{paid}   /   {more}", if yields { "SURRENDERS" } else { "IS BEATEN" }));
                s.remaining = 6.;
                return;
            }
            let prize = match (beacon, stone) {
                (Some(b), _) => format!("A {b} IS STILL SENDING ABOARD HER"),
                (_, true) => "WHATEVER IS IN HERE IS YOURS".into(),
                _ => "THE SHIP IS YOURS TO SCRAP".into(),
            };
            s.notify(format!("THEIR CREW {}{paid}   /   {prize}", if yields { "SURRENDERS" } else { "IS BEATEN" }));
            s.remaining = 8.;
        });
    }
}
