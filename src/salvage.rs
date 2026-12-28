//! The job: a wreck to take apart, and what the salvage yard pays for the parts
//! that come home. Loose pieces remember which cells of the wreck they were, so
//! what is in them can be told however often they are cut.
use crate::{
    asteroid::{self, Metals, ORES},
    encounter::Vessel,
    fracture::Body,
    parts::{Design, HULLS},
    ship::{Role, Ship},
    sim::{Mode, Sim, DT},
    station::{Contract, Dock, Place, Trip},
    systems::DENSITY,
    torpedo::noise,
    Volume,
};
use glam::{IVec3, Quat, Vec3};
/// Credits for a tonne of plain scrap.
pub const SCRAP: f32 = 300.;
/// Share of a part's cells that must be left for it to count as working.
const INTACT: f32 = 0.9;
/// A working part still buried in this many cells of wreck, and more for large
/// ones, has to be dug out by the yard. They pay this share of the price.
const BURIED: f32 = 12000.;
const DISCOUNT: f32 = 0.35;
/// Where the wreck floats, in metres from the ship.
const POST: Vec3 = Vec3::new(9., -6., -95.);
/// What is left of a wreck turns into one last loose piece below this many cells.
const HUSK: u32 = 220_000;
/// Seconds to get somebody back aboard who blacked out, and what that costs.
const RESCUE: f32 = 4.;
const FEE: f32 = 1500.;
/// Wrecks in the order they come up, smallest first.
pub(crate) const WRECKS: [&str; 6] = [
    "SCOUT",
    "RING RUNNER",
    "RAIDER",
    "COMPASS",
    "FREIGHTER",
    "GUNSHIP",
];
/// A part of the wreck worth more than its weight.
#[derive(Clone, Debug)]
pub struct Find {
    pub name: &'static str,
    pub price: f32,
    lo: IVec3,
    hi: IVec3,
    /// Cells it had in working order.
    whole: u32,
    /// Matches the owner of the pieces of its wreck. The wreck nearby is 1.
    lot: usize,
}
/// Something bolted to the outside of the wreck, in its cells, and the way off.
#[derive(Clone, Debug)]
pub struct Fitting {
    pub name: &'static str,
    pub lo: IVec3,
    pub hi: IVec3,
    pub out: IVec3,
}
/// What a piece would fetch.
#[derive(Clone, Default, Debug)]
pub struct Worth {
    pub tonnes: f32,
    /// Tonnes of that which are metal from an asteroid, and which are plain rock.
    pub metals: Metals,
    pub rock: f32,
    /// Working parts in it by number, and whether each is cut free.
    pub parts: Vec<(usize, bool)>,
}
impl Worth {
    /// A cube of one metal, as heavy as the compactor makes them.
    pub(crate) fn pure(metal: usize) -> Self {
        let mut w = Self {
            tonnes: asteroid::ORES[metal].load,
            ..Default::default()
        };
        w.metals[metal] = w.tonnes;
        w
    }
    pub fn finds(&self) -> bool {
        !self.parts.is_empty()
    }
    /// Whether it came off an asteroid.
    pub fn ore(&self) -> bool {
        self.metal() + self.rock > 0.
    }
    /// Tonnes that pay as scrap.
    pub fn scrap(&self) -> f32 {
        (self.tonnes - self.metal() - self.rock).max(0.)
    }
    /// Tonnes of every metal together.
    pub fn metal(&self) -> f32 {
        asteroid::tonnes(&self.metals)
    }
}
/// What was sold.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// All of it, and the metal and rock in it.
    pub tonnes: f32,
    pub metals: Metals,
    pub rock: f32,
    /// What the scrap fetched.
    pub scrap: f32,
    /// Name, how many, and what they fetched together.
    pub parts: Vec<(&'static str, u32, f32)>,
    pub buried: u32,
    pub fees: f32,
    pub total: f32,
}
pub struct Job {
    /// The wreck, or the last one. Different numbers are different wrecks.
    pub number: u32,
    pub seed: u32,
    /// The kind of ship it was.
    pub name: &'static str,
    /// Of every wreck so far, since pieces of old ones may still be aboard.
    pub finds: Vec<Find>,
    /// Equipment on the outside of the wreck.
    pub mounts: Vec<Fitting>,
    /// What the wreck weighed when it was found.
    pub tonnes: f32,
    /// Tonnes of metal that were in it, for an asteroid.
    pub metals: Metals,
    /// Owners of pieces that came off asteroids.
    pub rocks: Vec<usize>,
    /// Credits earned so far, and rescues still to be paid for.
    pub bank: f32,
    pub fees: f32,
    /// The last sale.
    pub report: Option<Report>,
    pub place: Place,
    /// The board at the station, and which one was taken.
    pub offers: Vec<Contract>,
    pub chosen: Option<usize>,
    /// Wrecks left behind.
    pub round: u32,
    pub dock: Dock,
    /// The way from the station into the ship.
    pub bridge: crate::bridge::Bridge,
    /// Where the ship lies at the station.
    pub berth: (Vec3, Quat),
    /// Middle of the ring that leads away from here.
    pub gate: Vec3,
    pub(crate) trip: Option<Trip>,
    /// Seconds until a trip that was called off can start again.
    pub(crate) hush: f32,
    /// What lies about on the station while nobody is there.
    pub(crate) locker: Option<Vec<crate::items::Item>>,
    /// The hull of a wreck that fell apart. The renderer needs to know what was
    /// in its place.
    pub husk: Option<Box<Volume>>,
    /// Set while the other ship is a hostile one, or was.
    pub fight: Option<crate::bounty::Fight>,
    /// A delivery that is under way.
    pub haul: Option<crate::freight::Haul>,
    pub cart: crate::cart::Cart,
    /// Page of the price list in the station's shop.
    pub page: usize,
}
impl Job {
    pub(crate) fn new(seed: u32) -> Self {
        Self {
            number: 0,
            seed,
            name: "",
            finds: Vec::new(),
            mounts: Vec::new(),
            tonnes: 0.,
            metals: Default::default(),
            rocks: Vec::new(),
            bank: 0.,
            fees: 0.,
            report: None,
            place: Place::Station,
            offers: Vec::new(),
            chosen: None,
            round: 0,
            dock: Dock::Away,
            bridge: Default::default(),
            berth: (Vec3::ZERO, Quat::IDENTITY),
            gate: Vec3::ZERO,
            trip: None,
            hush: 0.,
            locker: None,
            husk: None,
            fight: None,
            haul: None,
            cart: Default::default(),
            page: 0,
        }
    }
}
/// What metal there is, such as "120 KG GOLD, 2.1 T IRON".
fn list(m: &Metals) -> String {
    let one = |k: usize| match m[k] {
        t if t < 1. => format!("{:.0} KG {}", t * 1000., ORES[k].name),
        t => format!("{t:.1} T {}", ORES[k].name),
    };
    let all: Vec<_> = asteroid::present(m).into_iter().map(one).collect();
    all.join(", ")
}
/// Loose pieces that are no scrap, whoever cuts them up.
pub(crate) fn special(owner: usize) -> bool {
    matches!(owner, crate::freight::FREIGHT | crate::cart::CART)
}
fn weight(v: &Volume) -> f32 {
    v.counts.iter().sum::<u32>() as f32 / DENSITY
}
/// Everything aboard that a yard pays extra for.
fn finds(ship: &Ship, hull: &Volume) -> Vec<Find> {
    let pods = ship.pods.iter().filter(|p| p.price > 0.);
    pods.filter_map(|p| {
        let (lo, hi) = p.core?;
        let whole = count(lo, hi, |c| hull.get(c) != 0);
        Some(Find {
            name: p.spec.name,
            price: p.price,
            lo,
            hi,
            whole: whole.max(1),
            lot: 1,
        })
    })
    .collect()
}
fn count(lo: IVec3, hi: IVec3, solid: impl Fn(IVec3) -> bool) -> u32 {
    let mut n = 0;
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                n += solid(IVec3::new(x, y, z)) as u32;
            }
        }
    }
    n
}
/// A dead ship with holes in it. The same number and seed give the same wreck.
fn derelict(number: u32, seed: u32) -> (Sim, Vec<Find>, &'static str) {
    let kind = WRECKS[(number.max(1) as usize - 1) % WRECKS.len()];
    let text = HULLS.iter().find(|p| p.0 == kind).expect("a wreck").1;
    let mut s = Sim::from_design(&Design::from_text(text).expect("a wreck"));
    let finds = finds(&s.ship, &s.hull);
    s.name = "WRECK";
    s.mine = false;
    s.slot = 1;
    s.derelict = true;
    // Somebody has been running on the plugs in it.
    for i in 0..s.ship.pods.len() {
        for k in 0..s.ship.pods[i].sockets() {
            let n = 31 * number as usize + 7 * i + k;
            let left = 0.1 + 0.6 * crate::torpedo::noise(seed ^ n as u32);
            s.set_plug(i, k, Some(left * crate::plugs::FULL));
        }
    }
    let roll = |k: u32| noise(seed.wrapping_mul(7919) ^ number.wrapping_mul(104_729) ^ k * 31);
    let pods = s.ship.pods.iter().skip(1).filter(|p| p.bounds.is_none());
    let rooms: Vec<Vec3> = pods.map(|p| p.center).collect();
    for k in 0..5 {
        let n = 10 * k + 1;
        let room = rooms[(roll(n) * rooms.len() as f32) as usize % rooms.len()];
        let way = Vec3::new(roll(n + 1) - 0.5, roll(n + 2) - 0.5, roll(n + 3) - 0.5);
        let way = way.normalize_or(Vec3::X) * 50.;
        let side = Vec3::new(roll(n + 4) - 0.5, roll(n + 5) - 0.5, roll(n + 6) - 0.5) * 40.;
        s.hull
            .cut(room + side - way, room + side + way, 7. + 9. * roll(n + 7));
    }
    s.hull.discard_undo();
    for c in &mut s.ship.circuits {
        c.requested = false;
    }
    for p in &mut s.ship.pods {
        p.charge = 0.;
        p.fuel = 0.;
        p.rounds = 0.;
    }
    s.ship.tripped = true;
    // Some doors were left open when the crew went.
    for (k, h) in s.hatches.iter_mut().enumerate() {
        h.closing = roll(200 + k as u32) < 0.4;
    }
    s.flight.pos = POST;
    s.flight.attitude = (Quat::from_rotation_y(0.7 + 1.6 * roll(300))
        * Quat::from_rotation_z(0.5 * roll(301) - 0.25))
    .normalize();
    (s, finds, kind)
}
impl Sim {
    /// A ship with its crew. With `two` a second person is aboard. They are in
    /// front between ticks, first the one and then the other.
    pub(crate) fn with_crew(design: &Design, two: bool) -> Self {
        let mut a = Self::from_design(design);
        if two {
            let mut m = crate::encounter::Crew::from(&a);
            m.id = 1;
            // Side by side on the deck.
            m.pos += Vec3::X * 16.;
            if a.hull.solid_at(m.pos, crate::sim::RADIUS) {
                m.pos = a.pos;
            }
            a.mate = Some(Box::new(m));
        }
        a.autopilot = true;
        a
    }
    /// A ship and crew already beside a wreck.
    pub fn salvage(design: &Design, seed: u32, number: u32, two: bool) -> Self {
        let mut a = Self::with_crew(design, two);
        a.job = Some(Job::new(seed));
        a.find_wreck(number.max(1));
        a.message = "WRECK AHEAD   /   TAKE THE HELM AND BRING HER IN CLOSE".into();
        a.remaining = 9.;
        if let Some(m) = &mut a.mate {
            m.message = a.message.clone();
            m.remaining = 9.;
        }
        a
    }
    /// Swap whatever is nearby for a wreck.
    pub(crate) fn find_wreck(&mut self, number: u32) {
        let job = self.job.as_mut().expect("a job");
        let (b, finds, name) = derelict(number, job.seed);
        self.survey_wreck(&b, number, name);
        // The holes do not count against what was in working order.
        let all = &mut self.job.as_mut().unwrap().finds;
        all.truncate(all.len() - finds.len());
        all.extend(finds);
        self.meet(Vessel::from(b));
        // The holes may have left something hanging by nothing.
        self.visit(|s| s.fracture());
        self.appraise();
    }
    /// Note down everything of value on the ship nearby.
    pub(crate) fn survey_wreck(&mut self, b: &Sim, number: u32, name: &'static str) {
        let job = self.job.as_mut().expect("a job");
        let finds = finds(&b.ship, &b.hull);
        let gear = b.ship.pods.iter().filter(|p| !p.inside);
        job.mounts = gear
            .filter_map(|p| {
                let (lo, hi) = p.bounds?;
                Some(Fitting {
                    name: p.spec.name,
                    lo,
                    hi,
                    out: p.normal,
                })
            })
            .collect();
        job.finds.extend(finds);
        job.tonnes = weight(&b.hull);
        job.metals = Default::default();
        job.number = number;
        job.name = name;
        job.place = Place::Wreck;
        job.gate = Self::way_home();
        job.fight = None;
    }
    /// The wreck is given up. Pieces of it that are aboard get a number of their
    /// own, so that they are not taken for pieces of the next one.
    pub(crate) fn leave_wreck(&mut self) {
        self.foes.clear();
        self.charges.clear();
        let Some(job) = &mut self.job else { return };
        job.round += 1;
        job.fight = None;
        let lot = job.round as usize + 1;
        for f in job.finds.iter_mut().filter(|f| f.lot == 1) {
            f.lot = lot;
        }
        for r in job.rocks.iter_mut().filter(|r| **r == 1) {
            *r = lot;
        }
        for b in self.debris.bodies.iter_mut().filter(|b| b.owner == 1) {
            b.owner = lot;
        }
    }
    /// Work out what every changed piece is worth.
    pub(crate) fn appraise(&mut self) {
        let Some(job) = &self.job else { return };
        for i in 0..self.debris.bodies.len() {
            let b = &self.debris.bodies[i];
            if b.worth.is_some() {
                continue;
            }
            let mut w = Worth::default();
            // Nobody pays for bits of their own ship.
            if b.owner != 0 && !b.drone && !special(b.owner) {
                w.tonnes = b.mass();
                if self.is_rock(b) {
                    w.metals = asteroid::assay(self.debris.packing(b));
                    w.rock = (w.tonnes - w.metal()).max(0.);
                }
                let end = b.origin + b.size - 1;
                let mut inside = 0;
                let lot = job.finds.iter().enumerate();
                for (k, f) in lot.filter(|f| f.1.lot == b.owner) {
                    let (lo, hi) = (f.lo.max(b.origin), f.hi.min(end));
                    if lo.cmpgt(hi).any() {
                        continue;
                    }
                    let n = count(lo, hi, |c| self.debris.cell(b, c) != 0);
                    if n as f32 >= f.whole as f32 * INTACT {
                        inside += n;
                        w.parts.push((k, false));
                    }
                }
                let free = b.cells as f32 - inside as f32 <= BURIED + inside as f32 * 0.5;
                for p in &mut w.parts {
                    p.1 = free;
                }
            }
            self.debris.bodies[i].worth = Some(w);
        }
    }
    /// Credits for a piece as it is.
    pub fn price(&self, w: &Worth) -> f32 {
        let Some(job) = &self.job else { return 0. };
        let part = |p: &(usize, bool)| job.finds[p.0].price * if p.1 { 1. } else { DISCOUNT };
        let bulk = w.scrap() * SCRAP + asteroid::value(&w.metals);
        bulk + w.parts.iter().map(part).sum::<f32>()
    }
    /// What a piece is, how heavy, and what it is worth, in a few words.
    pub fn price_tag(&self, w: &Worth) -> String {
        let find = |p: &(usize, bool)| self.job.as_ref().map(|j| j.finds[p.0].name);
        if w.metal() > 0. && w.rock <= 0. && !w.finds() {
            return format!("{}   {:.0} CR", list(&w.metals), self.price(w));
        }
        let what = match w.parts.as_slice() {
            [] if w.metal() > 0. => format!("ROCK WITH {}", list(&w.metals)),
            [] if w.ore() => "ROCK".to_owned(),
            [] => "SCRAP".to_owned(),
            [p] if p.1 => find(p).unwrap_or("PART").to_owned(),
            [p] => format!("SCRAP WITH {}", find(p).unwrap_or("PART")),
            all => format!("SCRAP WITH {} PARTS", all.len()),
        };
        format!("{what}   {:.1} T   {:.0} CR", w.tonnes, self.price(w))
    }
    pub fn describe(&self, b: &Body) -> String {
        if b.drone {
            return self.drone_name(b.id);
        }
        if b.owner == crate::cart::CART {
            return self.cart_tag();
        }
        if b.owner == crate::freight::FREIGHT {
            return format!("CONTAINER   {:.1} T", b.mass());
        }
        match &b.worth {
            Some(w) if b.owner != 0 && self.job.is_some() => self.price_tag(w),
            _ => format!("LOOSE PIECE   {:.1} T", b.mass()),
        }
    }
    /// What is under the crosshair of the gunner or of somebody on foot, and which
    /// piece that is if it is one.
    pub(crate) fn in_sight(&self) -> Option<(crate::encounter::Strike, Option<usize>)> {
        let (o, d) = match self.mode {
            Mode::Console(Role::Weapons) => {
                let (eye, turn, _) = self.sight()?;
                let d = turn * Vec3::NEG_Z;
                (eye + d * 40., d)
            }
            Mode::Suit => (self.pos, self.basis()[0]),
            _ => return None,
        };
        let hit = self.reach(o, d, 700.)?;
        Some((hit, hit.body.and_then(|id| self.debris.find(id))))
    }
    /// Working part of the wreck under the crosshair, and whether it still works.
    pub fn aimed_find(&self) -> Option<(&Find, bool)> {
        let job = self.job.as_ref()?;
        let (hit, body) = self.in_sight()?;
        let c = hit.at.floor().as_ivec3();
        let body = body.map(|i| &self.debris.bodies[i]);
        let hull = match (hit.other, body) {
            (_, Some(b)) if b.owner == 0 => return None,
            (_, Some(_)) => None,
            (true, _) if self.mine => Some(&self.other.as_ref()?.hull),
            (false, _) if !self.mine => Some(&self.hull),
            _ => return None,
        };
        let f = job
            .finds
            .iter()
            .filter(|f| f.lot == body.map_or(1, |b| b.owner))
            .find(|f| c.cmpge(f.lo).all() && c.cmple(f.hi).all())?;
        let left = count(f.lo, f.hi, |c| match (hull, body) {
            (Some(v), _) => v.get(c) != 0,
            (_, Some(b)) => self.debris.cell(b, c) != 0,
            _ => false,
        });
        Some((f, left as f32 >= f.whole as f32 * INTACT))
    }
    /// Everything that would come home now: compacted, clamped in a hold or in the
    /// grip of the arm.
    fn secured(&self) -> Vec<Worth> {
        // Holds and cubes belong to the crew's ship, which is number 0.
        let own = self.other.as_deref().filter(|_| !self.mine);
        let arm = own.map_or(&self.arm, |o| &o.arm);
        let gripped = arm.as_ref().and_then(|a| match a.hold?.what {
            crate::arm::Held::Piece(id) => Some(id),
            _ => None,
        });
        let kept = self.debris.bodies.iter().filter(|b| {
            let at = b.rest.map(|r| r.0);
            at == Some(0) || at.is_none() && gripped == Some(b.id)
        });
        let mut all = match own {
            Some(o) => crate::press::stored(&o.press, &o.piles, &o.items),
            None => crate::press::stored(&self.press, &self.piles, &self.items),
        };
        all.extend(kept.filter_map(|b| b.worth.clone()));
        all.extend(self.carted(0).iter().filter_map(|i| i.worth.clone()));
        all
    }
    /// Tonnes and credits that would come home now.
    pub fn takings(&self) -> (f32, f32) {
        let all = self.secured();
        (
            // An empty sum is minus zero, which would show.
            all.iter().map(|w| w.tonnes).fold(0., |a, b| a + b),
            all.iter().map(|w| self.price(w)).fold(0., |a, b| a + b),
        )
    }
    /// Tonnes of metal from asteroids that would come home now.
    pub fn metal_aboard(&self) -> f32 {
        let all = self.secured();
        all.iter().map(Worth::metal).fold(0., |a, b| a + b)
    }
    /// What a load would fetch, less what is owed for rescues.
    pub(crate) fn tally(&self, load: &[Worth]) -> Option<Report> {
        let job = self.job.as_ref()?;
        let mut r = Report {
            fees: job.fees,
            ..Default::default()
        };
        for w in load {
            r.tonnes += w.tonnes;
            for (a, b) in r.metals.iter_mut().zip(w.metals) {
                *a += b;
            }
            r.rock += w.rock;
            r.scrap += w.scrap() * SCRAP;
            for &(k, free) in &w.parts {
                let f = &job.finds[k];
                let paid = f.price * if free { 1. } else { DISCOUNT };
                r.buried += !free as u32;
                match r.parts.iter_mut().find(|p| p.0 == f.name) {
                    Some(p) => {
                        p.1 += 1;
                        p.2 += paid;
                    }
                    None => r.parts.push((f.name, 1, paid)),
                }
            }
        }
        r.parts.sort_by(|a, b| b.2.total_cmp(&a.2));
        r.total = r.scrap + asteroid::value(&r.metals) + r.parts.iter().map(|p| p.2).sum::<f32>()
            - r.fees;
        Some(r)
    }
    /// One tick of the job itself. The first crew member has to be in front.
    pub(crate) fn step_job(&mut self) {
        if self.job.is_none() {
            return;
        }
        self.each_crew(|s| {
            if s.crew.lost {
                s.crew.out += DT;
                if s.crew.out >= RESCUE {
                    s.rescue();
                }
            }
        });
        self.crumble();
        self.step_fight();
        self.step_freight();
    }
    /// Bring somebody who blacked out back to the deck of their own ship.
    fn rescue(&mut self) {
        if !self.mine {
            self.board();
        }
        let cause = self.crew.health.cause;
        self.crew = crate::locker::Crew {
            suited: true,
            ..Default::default()
        };
        self.mode = Mode::Suit;
        self.grab = None;
        self.carry = None;
        self.velocity = Vec3::ZERO;
        self.head = Quat::IDENTITY;
        let deck = self.ship.pods.iter().find(|p| p.spec.role == Role::Bridge);
        if let Some(p) = deck {
            self.pos = p.mount.spawn.unwrap_or(p.center + 0.5);
        }
        self.footing.reset();
        if let Some(j) = &mut self.job {
            j.fees += FEE;
        }
        let what = if cause.is_empty() { "NO OXYGEN" } else { cause };
        self.notify(format!("{what}   /   REVIVED ABOARD FOR {FEE:.0} CR"));
        self.remaining = 6.;
    }
    /// Once little is left of the wreck it becomes a loose piece like the others.
    fn crumble(&mut self) {
        let left = |v: &Volume| v.counts.iter().sum::<u32>();
        let cells = if self.derelict {
            left(&self.hull)
        } else {
            match &self.other {
                Some(o) if o.derelict => left(&o.hull),
                _ => return,
            }
        };
        if cells > HUSK || !self.debris.has_room() {
            return;
        }
        // Everyone off first.
        self.each_crew(|s| {
            if s.derelict {
                s.board();
            }
        });
        let Some(mut o) = self.other.take() else {
            return;
        };
        // The arm may have had hold of it.
        let held = self
            .arm
            .as_ref()
            .and_then(|a| a.hold)
            .is_some_and(|h| h.what == crate::arm::Held::Ship);
        if held {
            self.arm.as_mut().unwrap().hold = None;
        }
        self.debris.swallow(&mut o.hull, &o.flight, 1);
        if self.lock == Some(crate::track::Target::Ship) {
            self.lock = None;
            self.follow = false;
        }
        if let Some(j) = &mut self.job {
            j.husk = Some(Box::new(std::mem::replace(&mut o.hull, Volume::empty())));
        }
        let rock = self.mining_here();
        self.each_crew(|s| {
            s.notify(match rock {
                true => "THE LAST OF THE ASTEROID IS ADRIFT",
                false => "THE LAST OF THE WRECK IS ADRIFT",
            })
        });
    }
    /// Cells of the wreck that still hang together, in tonnes.
    pub fn wreck_left(&self) -> f32 {
        let v = if self.derelict {
            Some(&self.hull)
        } else {
            self.other.as_ref().filter(|o| o.derelict).map(|o| &o.hull)
        };
        v.map_or(0., weight)
    }
}
