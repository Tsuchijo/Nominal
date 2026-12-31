//! People who go across from the ships of a scenario to that of the crew, and back.
//! They leave through one airlock and come in through the other, pumping the air
//! out and back like anybody else. Whoever gets stuck on the way is put where they
//! were going in the end, so that a scenario cannot hang on that.
use crate::{
    airlock::Phase,
    foe::Duty,
    ship::Role,
    sim::{Mode, Sim, DT, RADIUS},
};
use glam::Vec3;
/// How close the ships have to be before anyone sets out, in metres.
pub const LEAP: f32 = 130.;
/// Seconds that each part of the way may take.
const LIMIT: [f32; 6] = [45., 18., 100., 45., 14., 75.];
/// Cells in front of an outer door that they fly to first.
const STEP_OUT: f32 = 60.;
/// How close to something they have to be to take it.
const GRASP: f32 = 34.;
/// Clear space that they keep around them on the way, in cells.
const ROOM: f32 = 13.;
/// Stands for the task of a party that no scenario has sent, and how many go.
const STORM: u32 = u32::MAX;
const STORMERS: usize = 4;
/// What somebody has been told to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Go to a place in the ship they are on.
    Walk(Vec3),
    /// Fly past these places outside, in cells of the ship they are bound for.
    Fly(Vec<Vec3>),
    Stay,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Leg {
    /// To their own airlock.
    Muster,
    /// The air goes out of it.
    Cycle,
    Cross,
    /// Into the other airlock, which has to be empty first.
    Enter,
    /// It fills again.
    Fill,
    Work,
}
/// The people who are on their way.
#[derive(Clone, Debug)]
pub struct Party {
    uid: u32,
    members: Vec<usize>,
    /// How often they still go to take something. None for passengers.
    trips: Option<u32>,
    /// The ship they belong to, and the two ends of the way they are on.
    home: usize,
    from: usize,
    to: usize,
    pub leg: Leg,
    /// Seconds into it.
    t: f32,
    /// On the way home.
    back: bool,
}
impl Party {
    pub fn home(&self) -> usize {
        self.home
    }
    /// The ship whose lock they are in or need next.
    fn lock(&self) -> usize {
        match self.leg {
            Leg::Muster | Leg::Cycle => self.from,
            _ => self.to,
        }
    }
    pub(crate) fn digest(&self) -> [f32; 6] {
        [
            self.home as f32,
            self.members.len() as f32,
            self.leg as u8 as f32,
            self.t,
            self.back as u8 as f32,
            self.trips.map_or(-1., |t| t as f32),
        ]
    }
}
/// The airlock that a ship is entered by.
#[derive(Clone, Copy, Debug)]
struct Way {
    hatch: usize,
    pod: usize,
    /// Middle of the room, and a place in front of the door.
    inside: Vec3,
    outside: Vec3,
}
impl Sim {
    /// The airlock of the ship in front, if one is left.
    fn way_in(&self) -> Option<Way> {
        let side = self.own_side();
        side.doors().into_iter().find_map(|d| {
            let out = d.out.as_vec3();
            let pod = self.ship.tile_pod(d.at - out * 12.)?;
            let locks = self.cabin.as_ref().map(|c| c.locks[pod].is_some());
            let open = !self.hatches[d.hatch].sealed();
            (locks == Some(true) && open && !self.ship.pods[pod].wrecked).then(|| Way {
                hatch: d.hatch,
                pod,
                inside: d.at - out * 30.,
                outside: d.at + out * STEP_OUT,
            })
        })
    }
    /// Somebody goes over to the frame of another ship. They stay where they are in
    /// space.
    fn cross_over(&mut self, i: usize, to: usize) {
        let p = &self.foes[i].person;
        let (pos, velocity, head, slot) = (p.pos, p.velocity, p.head, p.slot);
        let moved = self.aboard(slot, |s| {
            let (l, o) = (s.link_to(to)?, s.vessel(to)?);
            let at = l.point(pos);
            let drift = velocity + s.flight.spin().cross(pos - s.flight.pivot);
            let lead = (s.flight.velocity - o.flight.velocity) * 20.;
            let v = o.flight.attitude.inverse() * lead + l.turn * drift
                - o.flight.spin().cross(at - o.flight.pivot);
            Some((at, v, (l.turn * head).normalize()))
        });
        let Some((pos, velocity, head)) = moved else {
            return;
        };
        // What they carry comes along.
        let held = self.foes[i].loot;
        if let Some(id) = held {
            let item = self.aboard(slot, |s| {
                let k = s.items.iter().position(|x| x.id == id)?;
                Some(s.remove_item(k))
            });
            if let Some(mut item) = item {
                item.pos = pos;
                self.aboard(to, |s| s.items.push(item));
            }
        }
        let p = &mut self.foes[i].person;
        (p.pos, p.velocity, p.head, p.slot) = (pos, velocity, head, to);
        p.footing.reset();
    }
    fn member(&self, id: usize) -> Option<usize> {
        let mut all = self.foes.iter();
        all.position(|f| f.person.id == id && f.able())
    }
    /// Send people across from a ship. With `trips` they take things and go home
    /// again.
    pub(crate) fn send_party(&mut self, home: usize, uid: u32, n: usize, trips: Option<u32>) {
        let busy = |p: &Party| p.home == home;
        if self.story().is_none_or(|s| s.parties.iter().any(busy)) {
            return;
        }
        let rank = |f: &crate::foe::Foe| match (f.cast.is_some(), f.mind.duty) {
            // Passengers with names come first, and thieves with names stay home.
            (true, _) if trips.is_none() => 0,
            (true, _) => 9,
            (_, Duty::Marine) => 1,
            (_, Duty::Engineer) => 2,
            (_, Duty::Gunner) => 3,
            (_, Duty::Pilot) if trips.is_none() => 4,
            _ => 8,
        };
        let mut all: Vec<(i32, usize)> = self
            .foes
            .iter()
            .filter(|f| f.home == home && f.person.slot == home && f.able())
            .map(|f| (rank(f), f.person.id))
            .collect();
        all.sort();
        let members: Vec<usize> = all.into_iter().take(n).map(|m| m.1).collect();
        let none = members.is_empty();
        if uid != STORM {
            self.outcome(home, |e| (e.boarded, e.returned, e.lost) = (false, false, none));
        }
        if none {
            return;
        }
        self.tale().parties.push(Party {
            uid,
            members: members.clone(),
            trips,
            home,
            from: home,
            to: 0,
            leg: Leg::Muster,
            t: 0.,
            back: false,
        });
        for id in members {
            let Some(i) = self.member(id) else { continue };
            let f = &mut self.foes[i];
            f.mind.leave_post();
            f.person.mode = Mode::Suit;
            f.person.crew.suited = true;
            f.person.guest = true;
            f.order = Some(Order::Stay);
        }
    }
    /// Whether anyone from a ship is on another one, or on the way there.
    pub(crate) fn boarders(&self, slot: usize) -> bool {
        let out = |p: &Party| p.home == slot && !matches!(p.leg, Leg::Muster | Leg::Cycle);
        self.foes.iter().any(|f| f.home == slot && f.person.slot != slot && f.able() && !f.friend)
            || self.story().is_some_and(|s| s.parties.iter().any(out))
    }
    /// Those who can no longer fight with their ship come over to fight on the crew's.
    /// False if they cannot get there.
    pub(crate) fn storm(&mut self, slot: usize) -> bool {
        let near = self.peek(slot).zip(self.peek(0)).is_some_and(|(a, b)| a.distance(b) < LEAP);
        if !near || !self.aboard(slot, |s| s.way_out_there()) || !self.aboard(0, |s| s.way_out_there()) {
            return false;
        }
        self.send_party(slot, STORM, STORMERS, Some(1));
        self.story().is_some_and(|s| s.parties.iter().any(|p| p.home == slot && p.uid == STORM))
    }
    fn outcome(&mut self, slot: usize, f: impl FnOnce(&mut crate::story::Errand)) {
        self.try_aboard(slot, |s| s.errand.as_mut().map(f));
    }
    /// A ship is at war now. Whoever is on the way over comes to fight, and whoever is
    /// still at home stays there.
    pub(crate) fn alarm_party(&mut self, slot: usize) {
        let all = &mut self.tale().parties;
        let Some(k) = all.iter().position(|p| p.home == slot) else {
            return;
        };
        let p = all.remove(k);
        let away = p.to == 0 && matches!(p.leg, Leg::Cross | Leg::Enter | Leg::Fill);
        if away {
            self.tale().parties.insert(k, p);
            return;
        }
        for id in p.members {
            if let Some(i) = self.member(id) {
                self.foes[i].order = None;
            }
        }
    }
    /// One tick of everyone who is on the way.
    pub(crate) fn step_parties(&mut self) {
        let all = std::mem::take(&mut self.tale().parties);
        let mut locks = Vec::new();
        for p in all {
            // Only one party can be in a lock. The next one waits its turn.
            let lock = (p.lock(), matches!(p.leg, Leg::Cycle | Leg::Enter | Leg::Fill));
            let wait = lock.1 && locks.contains(&lock.0);
            if lock.1 {
                locks.push(lock.0);
            }
            let left = match wait {
                true => Some(p),
                false => self.step_party(p),
            };
            self.tale().parties.extend(left);
        }
    }
    /// One tick of one party. None once they have nothing left to do.
    fn step_party(&mut self, mut p: Party) -> Option<Party> {
        p.members.retain(|id| self.member(*id).is_some());
        if p.members.is_empty() || self.peek(p.home).is_none() {
            if p.uid != STORM {
                self.outcome(p.home, |e| e.lost = true);
            }
            return None;
        }
        p.t += DT;
        let done = match p.leg {
            Leg::Muster => self.gather(&mut p),
            Leg::Cycle => self.work_lock(&mut p),
            Leg::Cross => self.cross(&mut p),
            Leg::Enter => self.enter(&mut p),
            Leg::Fill => self.fill(&p),
            Leg::Work => return self.work_aboard(p),
        };
        let late = p.t > LIMIT[p.leg as usize];
        if late && !done {
            self.catch_up(&p);
        }
        if done || late {
            p.leg = match p.leg {
                Leg::Muster => Leg::Cycle,
                Leg::Cycle => Leg::Cross,
                Leg::Cross => Leg::Enter,
                Leg::Enter => Leg::Fill,
                _ => Leg::Work,
            };
            p.t = 0.;
        }
        Some(p)
    }
    /// Where a ship is in space, if it is here.
    fn peek(&self, slot: usize) -> Option<Vec3> {
        match slot == self.slot {
            true => Some(self.flight.pos),
            false => self.vessel(slot).map(|o| o.flight.pos),
        }
    }
    fn order(&mut self, id: usize, order: Order) {
        if let Some(i) = self.member(id) {
            self.foes[i].order = Some(order);
        }
    }
    fn place_of(&self, id: usize) -> (usize, Vec3) {
        let i = self.member(id).expect("somebody able");
        (self.foes[i].person.slot, self.foes[i].person.pos)
    }
    /// Where each of them floats in a lock, so that they are not all in one place.
    fn spread(at: Vec3, k: usize) -> Vec3 {
        let off = [Vec3::ZERO, Vec3::Y * 9., Vec3::Y * -9., Vec3::X * 5.];
        at + off[k % off.len()]
    }
    /// Put those who got stuck where they were going.
    fn catch_up(&mut self, p: &Party) {
        for (k, id) in p.members.iter().enumerate() {
            let Some(i) = self.member(*id) else { continue };
            let slot = match p.leg {
                Leg::Muster | Leg::Cycle => p.from,
                _ => p.to,
            };
            if self.foes[i].person.slot != slot {
                self.cross_over(i, slot);
            }
            let outside = p.leg == Leg::Cross;
            let at = self.aboard(slot, |s| {
                let way = s.way_in();
                let deck = s.ship.pods[0].mount.spawn;
                let deck = deck.unwrap_or(s.ship.pods[0].center + 0.5);
                match way {
                    Some(w) if outside => w.outside,
                    Some(w) => w.inside,
                    None => deck,
                }
            });
            let person = &mut self.foes[i].person;
            let there = person.pos.distance(at) < 40.;
            if !there {
                person.pos = Self::spread(at, k);
                person.velocity = Vec3::ZERO;
            }
        }
    }
    /// To the airlock of the ship they are on.
    fn gather(&mut self, p: &mut Party) -> bool {
        let Some(w) = self.aboard(p.from, |s| s.way_in()) else {
            return p.t > 6.;
        };
        let mut all = true;
        for (k, id) in p.members.clone().into_iter().enumerate() {
            let (_, pos) = self.place_of(id);
            let at = Self::spread(w.inside, k);
            // Anywhere in the room will do.
            let there = pos.distance(at) < 14.
                || self.aboard(p.from, |s| {
                    s.ship.tile_pod(pos) == Some(w.pod) && pos.distance(w.inside) < 22.
                });
            all &= there;
            self.order(id, if there { Order::Stay } else { Order::Walk(w.inside) });
        }
        all
    }
    /// Shut the inner doors of the lock and get the air out of it.
    fn work_lock(&mut self, p: &mut Party) -> bool {
        let ends = self.peek(p.from).zip(self.peek(p.to));
        if ends.is_some_and(|(a, b)| a.distance(b) > LEAP) {
            // Not from here.
            p.t = 0.;
            return false;
        }
        let empty = self.aboard(p.from, |s| s.empty_lock());
        if !empty && p.t < LIMIT[Leg::Cycle as usize] {
            return false;
        }
        self.aboard(p.from, |s| {
            if let Some(w) = s.way_in() {
                s.hatches[w.hatch].closing = false;
            }
        });
        true
    }
    /// Whether the lock of the ship in front is shut inside and has no air in it.
    fn empty_lock(&mut self) -> bool {
        let Some(w) = self.way_in() else { return true };
        self.shut_inside(&w);
        let Some(c) = self.cabin.as_ref() else {
            return true;
        };
        if c.ajar(w.pod).0 {
            return false;
        }
        match c.phase(w.pod) {
            Some(Phase::Empty) | None => true,
            _ if c.air.pressure(w.pod) <= 0.01 => true,
            // Without power the air just rushes out.
            _ => !self.pump(w.pod, true),
        }
    }
    fn shut_inside(&mut self, w: &Way) {
        let near = self.cabin.as_ref().map_or(Vec::new(), |c| c.ways(w.pod));
        for (h, past, _) in near {
            if past.is_some() {
                self.hatches[h].closing = true;
            }
        }
    }
    /// Through open space to the other ship.
    fn cross(&mut self, p: &mut Party) -> bool {
        let home = self.aboard(p.from, |s| s.way_in());
        let goal = self.aboard(p.to, |s| s.way_in());
        let mut all = true;
        for id in p.members.clone() {
            let i = self.member(id).expect("somebody able");
            if self.foes[i].person.slot != p.to {
                let pos = self.foes[i].person.pos;
                let out = home.is_none_or(|w| pos.distance(w.outside) < 16.);
                if !out {
                    self.foes[i].order = Some(Order::Fly(vec![home.unwrap().outside]));
                    all = false;
                    continue;
                }
                self.cross_over(i, p.to);
                self.foes[i].order = None;
            }
            let Some(w) = goal else { continue };
            let pos = self.foes[i].person.pos;
            let there = pos.distance(w.outside) < 26.;
            all &= there;
            let flying = matches!(self.foes[i].order, Some(Order::Fly(_)));
            if there {
                self.foes[i].order = Some(Order::Fly(vec![w.outside]));
            } else if !flying || (p.t + id as f32 * 0.3) % 3. < DT {
                let path = self.aboard(p.to, |s| s.flight_path(pos, w.outside));
                self.foes[i].order = Some(Order::Fly(path));
            }
        }
        if let Some(w) = home {
            // The last one shuts the door.
            let near = p.members.iter().any(|id| {
                let (slot, pos) = self.place_of(*id);
                let at = self.aboard(p.from, |s| s.from_ship(slot, pos).unwrap_or(pos));
                at.distance(w.outside) < 45. || slot == p.from
            });
            if !near {
                self.aboard(p.from, |s| {
                    s.hatches[w.hatch].closing = true;
                    if s.hatches[w.hatch].shut_now() {
                        s.pump(w.pod, false);
                    }
                });
            }
        }
        all
    }
    /// In through the other airlock.
    fn enter(&mut self, p: &mut Party) -> bool {
        let to = p.to;
        let Some(w) = self.aboard(to, |s| s.way_in()) else {
            return false;
        };
        // Not while somebody without a suit is in there.
        let bare = |s: &mut Self| {
            let mut bare = false;
            s.each_crew(|s| {
                bare |= s.slot == to && !s.crew.suited && s.bay() == Some(w.pod);
            });
            bare
        };
        if bare(self) && p.t < 12. {
            return false;
        }
        let open = self.aboard(to, |s| {
            let h = &s.hatches[w.hatch];
            if !h.closing && h.travel == 0 {
                s.shut_inside(&w);
                return true;
            }
            if s.empty_lock() || p.t > 20. {
                s.hatches[w.hatch].closing = false;
            }
            false
        });
        let mut all = open;
        for (k, id) in p.members.clone().into_iter().enumerate() {
            let (_, pos) = self.place_of(id);
            let at = Self::spread(w.inside, k);
            let within = self.aboard(to, |s| s.ship.tile_pod(pos) == Some(w.pod));
            let there = within && pos.distance(w.inside) < 24.;
            all &= there;
            let next = if !open {
                w.outside
            } else if there || within {
                at
            } else {
                // Straight at the door first.
                w.inside
            };
            self.order(id, Order::Fly(vec![next]));
        }
        all
    }
    /// Shut the outer door behind them and let the air back in.
    fn fill(&mut self, p: &Party) -> bool {
        self.aboard(p.to, |s| {
            let Some(w) = s.way_in() else { return true };
            s.hatches[w.hatch].closing = true;
            if !s.hatches[w.hatch].shut_now() {
                return false;
            }
            s.pump(w.pod, false);
            let Some(c) = s.cabin.as_ref() else {
                return true;
            };
            !matches!(c.phase(w.pod), Some(Phase::Filling | Phase::Empty))
        })
    }
    /// They are in: take things, sit down, or put away what they have brought.
    fn work_aboard(&mut self, mut p: Party) -> Option<Party> {
        let peace = self.peace_of(p.home);
        if p.back {
            for id in &p.members {
                if let Some(i) = self.member(*id) {
                    let f = &mut self.foes[i];
                    (f.loot, f.order, f.person.guest) = (None, None, false);
                }
            }
            let more = p.trips.is_some_and(|t| t > 1) && peace && self.wares() > 0;
            if more {
                p.trips = p.trips.map(|t| t - 1);
                (p.from, p.to, p.back) = (p.home, 0, false);
                (p.leg, p.t) = (Leg::Muster, 0.);
                for id in &p.members {
                    if let Some(i) = self.member(*id) {
                        self.foes[i].person.guest = true;
                    }
                }
                return Some(p);
            }
            self.outcome(p.home, |e| e.returned = true);
            return None;
        }
        if p.uid != STORM {
            self.outcome(p.home, |e| e.boarded = true);
        }
        if !peace && p.trips.is_some() {
            // They have not come to steal.
            for id in &p.members {
                if let Some(i) = self.member(*id) {
                    self.foes[i].order = None;
                }
            }
            return None;
        }
        if p.trips.is_none() {
            for (k, id) in p.members.iter().enumerate() {
                let Some(i) = self.member(*id) else { continue };
                let at = self.aboard(0, |s| s.waiting_room(k));
                // This is their ship now.
                self.foes[i].home = 0;
                self.foes[i].rides = true;
                self.foes[i].friend = true;
                self.foes[i].uid = p.uid;
                self.foes[i].order = Some(Order::Walk(at));
            }
            return None;
        }
        let mut done = true;
        for id in p.members.clone() {
            let i = self.member(id).expect("somebody able");
            if self.foes[i].loot.is_some() {
                self.foes[i].order = Some(Order::Stay);
                continue;
            }
            let pos = self.foes[i].person.pos;
            let taken: Vec<u32> = self.foes.iter().filter_map(|f| f.loot.or(f.wants)).collect();
            let own = self.foes[i].wants;
            let at = self.aboard(0, |s| s.pick_ware(pos, own, &taken));
            let Some((item, at)) = at else {
                self.foes[i].wants = None;
                self.foes[i].order = Some(Order::Stay);
                continue;
            };
            done = false;
            if pos.distance(at) < GRASP {
                self.foes[i].wants = None;
                self.foes[i].loot = Some(item);
                self.aboard(0, |s| {
                    if let Some(x) = s.items.iter_mut().find(|x| x.id == item) {
                        x.slot = None;
                    }
                });
            } else {
                self.foes[i].wants = Some(item);
                self.foes[i].order = Some(Order::Walk(at));
            }
        }
        if done || p.t > LIMIT[Leg::Work as usize] {
            (p.from, p.to, p.back) = (0, p.home, true);
            (p.leg, p.t) = (Leg::Muster, 0.);
        }
        Some(p)
    }
    /// How many things there are to take on the crew's ship.
    fn wares(&mut self) -> usize {
        self.aboard(0, |s| {
            let held = s.crew_holds();
            let all = s.items.iter().filter(|x| !held.contains(&x.id));
            all.count() + s.piles.iter().flat_map(|p| p.cubes.iter().flatten()).count()
        })
    }
    /// What the crew has in hand on this ship.
    fn crew_holds(&mut self) -> Vec<u32> {
        let mut held = Vec::new();
        let slot = self.slot;
        self.each_crew(|s| {
            if s.slot == slot {
                held.extend(s.carry.map(|i| s.items[i].id));
            }
        });
        held
    }
    /// The best thing to take: what was picked before if it is still there, else
    /// whatever sells for most, else the nearest.
    fn pick_ware(&mut self, from: Vec3, own: Option<u32>, taken: &[u32]) -> Option<(u32, Vec3)> {
        if let Some(x) = self.items.iter().find(|x| Some(x.id) == own) {
            return Some((x.id, x.pos));
        }
        let held = self.crew_holds();
        // Cubes off a pile become loose items first.
        let top = self.piles.iter().enumerate().find_map(|(k, p)| {
            let i = (0..p.cubes.len()).rev().find(|i| {
                let c = p.cubes[*i].as_ref();
                c.is_some_and(|c| c.item.worth.is_some())
            })?;
            Some((k, i))
        });
        let loose = |x: &&crate::items::Item| !taken.contains(&x.id) && !held.contains(&x.id);
        let any = self.items.iter().filter(loose).any(|x| x.worth.is_some());
        if let Some((k, i)) = top.filter(|_| !any) {
            if let Some(mut item) = self.take_stored(k, i) {
                item.slot = None;
                self.items.push(item);
                self.survey();
            }
        }
        let price = |x: &crate::items::Item| x.worth.as_ref().map_or(0., |w| self.price(w));
        let all = self.items.iter().filter(loose);
        let best = all.min_by(|a, b| {
            let far = |x: &crate::items::Item| x.pos.distance_squared(from);
            (price(b).total_cmp(&price(a))).then(far(a).total_cmp(&far(b)))
        })?;
        Some((best.id, best.pos))
    }
    /// Where passengers wait: a room with chairs, or else anywhere but the lock.
    fn waiting_room(&self, k: usize) -> Vec3 {
        let lock = |i: usize| self.cabin.as_ref().is_some_and(|c| c.locks[i].is_some());
        let pods = self.ship.pods.iter();
        let mut rooms: Vec<_> = pods
            .enumerate()
            .filter(|(i, p)| p.bounds.is_none() && !p.wrecked && p.hold.is_none() && !lock(*i))
            .map(|p| p.1)
            .collect();
        rooms.sort_by_key(|p| (p.spec.role != Role::Passenger, p.spec.role == Role::Bridge));
        let at = rooms.first().map_or(self.ship.pods[0].center, |p| p.center) + 0.5;
        let off = [Vec3::ZERO, Vec3::X * 14., Vec3::X * -14., Vec3::Z * 14.][k % 4];
        if self.hull.solid_at(at + off, RADIUS) {
            at
        } else {
            at + off
        }
    }
    /// Whether somebody fits through between two places outside, in cells of this
    /// ship.
    fn passes(&self, a: Vec3, b: Vec3) -> bool {
        let to = b - a;
        let (way, far) = (to.normalize_or_zero(), to.length());
        if way == Vec3::ZERO {
            return true;
        }
        let side = way.any_orthonormal_vector();
        let up = way.cross(side);
        let rays = [
            Vec3::ZERO,
            side * ROOM,
            side * -ROOM,
            up * ROOM,
            up * -ROOM,
        ];
        rays.into_iter()
            .all(|r| self.strike(a + r, way, far).is_none())
    }
    /// Places to fly past on the way around every hull nearby, in cells of this ship.
    pub fn flight_path(&self, from: Vec3, to: Vec3) -> Vec<Vec3> {
        if self.passes(from, to) {
            return vec![to];
        }
        // Around the corners and sides of a box that is wider than each ship.
        let mut marks = Vec::new();
        let mut around = |shell: &[glam::IVec3], back: Option<crate::encounter::Link>| {
            let lo = shell.iter().fold(glam::IVec3::MAX, |a, b| a.min(*b));
            let hi = shell.iter().fold(glam::IVec3::MIN, |a, b| a.max(*b)) + 8;
            if shell.is_empty() {
                return;
            }
            let (mid, half) = ((lo + hi).as_vec3() * 0.5, (hi - lo).as_vec3() * 0.5 + 40.);
            for n in 0..27 {
                let d = Vec3::new((n % 3) as f32, (n / 3 % 3) as f32, (n / 9) as f32) - 1.;
                if d != Vec3::ZERO {
                    let at = mid + half * d;
                    marks.push(back.map_or(at, |l| l.back(at)));
                }
            }
        };
        around(&self.shell, None);
        for o in self.others() {
            // Not those that are nowhere near.
            let l = crate::encounter::Link::new(&self.flight, &o.flight);
            let mid = l.back(o.flight.pivot);
            let near = |p: Vec3| p.distance(mid) < from.distance(to) + 1000.;
            if near(from) || near(to) {
                around(&o.shell, Some(l));
            }
        }
        // The shortest way over those, from the end back.
        let n = marks.len();
        let mut cost = vec![f32::INFINITY; n];
        let mut next = vec![n; n];
        let mut open = vec![true; n];
        for k in 0..n {
            if self.passes(marks[k], to) {
                cost[k] = marks[k].distance(to);
            }
        }
        loop {
            let pick = (0..n).filter(|k| open[*k] && cost[*k].is_finite());
            let Some(k) = pick.min_by(|a, b| cost[*a].total_cmp(&cost[*b])) else {
                // No way at all. Straight on, and `catch_up` sees to the rest.
                return vec![to];
            };
            open[k] = false;
            if self.passes(from, marks[k]) {
                let mut path = vec![marks[k]];
                let mut at = k;
                while next[at] < n {
                    at = next[at];
                    path.push(marks[at]);
                }
                path.push(to);
                return path;
            }
            for j in 0..n {
                let far = cost[k] + marks[k].distance(marks[j]);
                if open[j] && far < cost[j] && self.passes(marks[j], marks[k]) {
                    (cost[j], next[j]) = (far, k);
                }
            }
        }
    }
}
impl Sim {
    /// Whether people can go from the ship in front to another one in their suits.
    pub fn way_out_there(&self) -> bool {
        self.way_in().is_some()
    }
}
