//! The job: a wreck to take apart, and what the salvage yard pays for the parts
//! that come home. Loose pieces remember which cells of the wreck they were, so
//! what is in them can be told however often they are cut.
use crate::{
    asteroid::{self, Metals, ORES},
    encounter::Vessel,
    flight::Flight,
    fracture::Body,
    grapple::Hook,
    parts::{Design, HULLS},
    ship::{Role, Ship},
    sim::{Mode, Sim, DT},
    station::{Dock, Place, Trip},
    systems::DENSITY,
    torpedo::noise,
    track::Target,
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
/// What is left of a wreck turns into one last loose piece below this many cells, and in a
/// hold below this many.
const HUSK: u32 = 220_000;
const SECTION: u32 = 660_000;
/// Pieces of ships that are not here any more are numbered from here.
const LOTS: usize = 64;
/// Wrecks in the order they come up, smallest first.
pub(crate) const WRECKS: [&str; 4] = [
    "SCOUT",
    "RAIDER",
    "FREIGHTER",
    "GUNSHIP",
];
/// A part of the wreck worth more than its weight.
#[derive(Clone, Debug)]
pub struct Find {
    /// The module.
    pub id: &'static str,
    pub name: &'static str,
    pub price: f32,
    lo: IVec3,
    hi: IVec3,
    /// Cells it had in working order.
    whole: u32,
    /// Matches the owner of the pieces of its wreck: the number of a ship that is
    /// here, or from LOTS on one that is not.
    pub(crate) lot: usize,
}
/// Something bolted to the wreck, inside or out, in its cells, and the way off.
#[derive(Clone, Debug)]
pub struct Fitting {
    /// Number of the ship.
    pub(crate) lot: usize,
    pub name: &'static str,
    pub lo: IVec3,
    pub hi: IVec3,
    pub out: IVec3,
}
/// All that is mounted on a ship.
pub(crate) fn fittings(b: &Sim) -> Vec<Fitting> {
    let gear = b.ship.pods.iter().filter_map(|p| {
        let (lo, hi) = p.bounds?;
        Some(Fitting {
            lot: b.slot,
            name: p.spec.name,
            lo,
            hi,
            out: p.normal,
        })
    });
    gear.collect()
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
    pub fn pure(metal: usize) -> Self {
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
    pub total: f32,
}
pub struct Job {
    /// Modules and items that somebody has cleared the crew for. See quarry.rs.
    pub unlocked: std::collections::BTreeSet<&'static str>,
    /// Working parts that the shipyard keeps for the crew, by module.
    pub spares: std::collections::BTreeMap<&'static str, u32>,
    /// The wreck, or the last one. Different numbers are different wrecks.
    pub number: u32,
    pub seed: u32,
    /// The kind of ship it was.
    pub name: &'static str,
    /// Of every wreck so far, since pieces of old ones may still be aboard.
    pub finds: Vec<Find>,
    /// Equipment on the ships here.
    pub mounts: Vec<Fitting>,
    /// What the wreck weighed when it was found.
    pub tonnes: f32,
    /// Tonnes of metal that were in it, for an asteroid.
    pub metals: Metals,
    /// Owners of pieces that came off asteroids.
    pub rocks: Vec<usize>,
    /// Asteroids that have been cut apart. What is left of them can be taken by hand.
    pub(crate) parted: Vec<usize>,
    /// Credits.
    pub bank: f32,
    /// The last sale.
    pub report: Option<Report>,
    pub place: Place,
    /// The board at the station.
    pub offers: Vec<crate::station::Post>,
    /// Wrecks left behind.
    pub round: u32,
    pub dock: Dock,
    /// The way from the station into the ship.
    pub bridge: crate::bridge::Bridge,
    /// Where the ship lies at the station.
    pub berth: (Vec3, Quat),
    /// Centers of mass of the station and the ship that this is for, in their cells.
    pub(crate) middles: (Vec3, Vec3),
    /// Middle of the ring that leads away from here.
    pub gate: Vec3,
    /// What that was put there for.
    pub(crate) ringed: Option<crate::story::Goal>,
    pub wormhole: crate::wormhole::Wormhole,
    pub(crate) trip: Option<Trip>,
    /// Seconds until a trip that was called off can start again.
    pub(crate) hush: f32,
    /// What lies about on the station while nobody is there.
    pub(crate) locker: Option<Vec<crate::items::Item>>,
    /// One for each ship here that is hostile, or was.
    pub fights: Vec<crate::bounty::Fight>,
    /// Ships so far that had pieces left behind.
    lots: usize,
    /// A delivery that is under way.
    pub haul: Option<crate::freight::Haul>,
    pub cart: crate::cart::Cart,
    /// Crates that were left at the last station.
    pub parcels: Vec<crate::items::Item>,
    /// Page of the price list in the station's shop.
    pub page: usize,
    /// Scenarios that are going on.
    pub story: crate::story::Story,
    /// The way through the galaxy.
    pub run: crate::journey::Run,
}
impl Job {
    pub(crate) fn new(seed: u32) -> Self {
        let run = crate::journey::Run::new(seed);
        Self {
            number: 0,
            seed,
            name: "",
            finds: Vec::new(),
            mounts: Vec::new(),
            tonnes: 0.,
            metals: Default::default(),
            rocks: Vec::new(),
            parted: Vec::new(),
            bank: crate::tune::RUN_START.get(),
            report: None,
            place: Place::Station,
            offers: Vec::new(),
            round: 0,
            dock: Dock::Away,
            bridge: Default::default(),
            berth: (Vec3::ZERO, Quat::IDENTITY),
            middles: (Vec3::ZERO, Vec3::ZERO),
            gate: Vec3::ZERO,
            ringed: None,
            wormhole: Default::default(),
            trip: None,
            hush: 0.,
            locker: None,
            fights: Vec::new(),
            lots: 0,
            haul: None,
            cart: Default::default(),
            parcels: Vec::new(),
            page: 0,
            story: Default::default(),
            run,
            unlocked: Default::default(),
            spares: Default::default(),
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
fn finds(ship: &Ship, hull: &Volume, lot: usize) -> Vec<Find> {
    let pods = ship.pods.iter().filter(|p| p.price > 0.);
    pods.filter_map(|p| {
        let (lo, hi) = p.core?;
        let whole = count(lo, hi, |c| hull.get(c) != 0);
        Some(Find {
            id: p.kind,
            name: p.spec.name,
            price: p.price,
            lo,
            hi,
            whole: whole.max(1),
            lot,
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
    let finds = finds(&s.ship, &s.hull, 1);
    s.name = "WRECK";
    s.mine = false;
    s.slot = 1;
    s.derelict = true;
    let roll = |k: u32| noise(seed.wrapping_mul(7919) ^ number.wrapping_mul(104_729) ^ k * 31);
    s.batter(roll);
    s.shut_down();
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
    /// Shoot a few holes through this ship.
    pub(crate) fn batter(&mut self, roll: impl Fn(u32) -> f32) {
        let pods = self.ship.pods.iter().skip(1).filter(|p| p.bounds.is_none());
        let rooms: Vec<Vec3> = pods.map(|p| p.center).collect();
        if rooms.is_empty() {
            return;
        }
        for k in 0..5 {
            let n = 10 * k + 1;
            let room = rooms[(roll(n) * rooms.len() as f32) as usize % rooms.len()];
            let way = Vec3::new(roll(n + 1) - 0.5, roll(n + 2) - 0.5, roll(n + 3) - 0.5);
            let way = way.normalize_or(Vec3::X) * 50.;
            let side = Vec3::new(roll(n + 4) - 0.5, roll(n + 5) - 0.5, roll(n + 6) - 0.5) * 40.;
            let size = 7. + 9. * roll(n + 7);
            self.hull.cut(room + side - way, room + side + way, size);
        }
        self.hull.discard_undo();
    }
    /// No fuel, no charge and nothing switched on.
    pub(crate) fn shut_down(&mut self) {
        for c in &mut self.ship.circuits {
            c.requested = false;
        }
        for p in &mut self.ship.pods {
            p.charge = 0.;
            p.fuel = 0.;
            p.rounds = 0.;
        }
        self.ship.tripped = true;
    }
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
    /// Swap whatever is nearby for empty space.
    pub(crate) fn find_nothing(&mut self) {
        for slot in self.slots_beside() {
            self.let_go(slot);
            self.nav.forget(slot);
        }
        self.nav.scan = None;
        let job = self.job.as_mut().expect("a job");
        job.mounts.clear();
        job.fights.clear();
        job.rocks.clear();
        (job.tonnes, job.metals) = (0., Default::default());
        (job.number, job.name, job.place) = (0, "", Place::Wreck);
        (job.gate, job.ringed) = (Self::way_home(), None);
    }
    /// Note down everything of value on the ship nearby.
    pub(crate) fn survey_wreck(&mut self, b: &Sim, number: u32, name: &'static str) {
        let job = self.job.as_mut().expect("a job");
        job.mounts.clear();
        job.fights.clear();
        job.tonnes = weight(&b.hull);
        job.metals = Default::default();
        job.number = number;
        job.name = name;
        job.place = Place::Wreck;
        (job.gate, job.ringed) = (Self::way_home(), None);
        self.list_goods(b);
    }
    /// The same for one more ship.
    pub(crate) fn list_goods(&mut self, b: &Sim) {
        let job = self.job.as_mut().expect("a job");
        job.finds.extend(finds(&b.ship, &b.hull, b.slot));
        job.mounts.extend(fittings(b));
    }
    /// Nothing on a ship is for the taking.
    pub(crate) fn spare_goods(&mut self, slot: usize) {
        let job = self.job.as_mut().expect("a job");
        job.finds.retain(|f| f.lot != slot);
        job.mounts.retain(|m| m.lot != slot);
    }
    /// The wreck is given up. Pieces of it that are aboard get a number of their
    /// own, so that they are not taken for pieces of the next one.
    pub(crate) fn leave_wreck(&mut self) {
        self.leave_racks();
        self.quit_site();
        // Passengers go where the ship goes.
        self.foes.retain(|f| f.rides && f.able());
        self.charges.clear();
        self.rifts.clear();
        if let Some(job) = &mut self.job {
            job.fights.clear();
                job.round += 1;
        }
        for slot in 1..crate::encounter::SHIPS {
            self.retire(slot);
        }
    }
    /// Pieces of a ship that is not here any more get a number of their own.
    pub(crate) fn retire(&mut self, slot: usize) {
        let Some(job) = &mut self.job else { return };
        job.parted.retain(|n| *n != slot);
        job.mounts.retain(|m| m.lot != slot);
        let any = job.finds.iter().any(|f| f.lot == slot) || job.rocks.contains(&slot);
        if !any && self.debris.bodies.iter().all(|b| b.owner != slot) {
            return;
        }
        let lot = LOTS + job.lots;
        job.lots += 1;
        for f in job.finds.iter_mut().filter(|f| f.lot == slot) {
            f.lot = lot;
        }
        for r in job.rocks.iter_mut().filter(|r| **r == slot) {
            *r = lot;
        }
        for b in self.debris.bodies.iter_mut().filter(|b| b.owner == slot) {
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
        let hull = match body {
            Some(b) if b.owner == 0 => return None,
            Some(_) => None,
            None if hit.ship == 0 => return None,
            None => Some(self.vessel(hit.ship).map_or(&self.hull, |o| &o.hull)),
        };
        let f = job
            .finds
            .iter()
            .filter(|f| f.lot == body.map_or(hit.ship, |b| b.owner))
            .find(|f| c.cmpge(f.lo).all() && c.cmple(f.hi).all())?;
        let left = count(f.lo, f.hi, |c| match (hull, body) {
            (Some(v), _) => v.get(c) != 0,
            (_, Some(b)) => self.debris.cell(b, c) != 0,
            _ => false,
        });
        Some((f, left as f32 >= f.whole as f32 * INTACT))
    }
    /// Everything that would come home now: compacted, clamped in a hold or in the
    /// grip of the arm. `stuck` is for what is in machines and does not come out.
    pub(crate) fn secured(&self, stuck: bool) -> Vec<Worth> {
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
            Some(o) => crate::press::stored(&o.press, &o.piles, &o.items, stuck),
            None => crate::press::stored(&self.press, &self.piles, &self.items, stuck),
        };
        all.extend(kept.filter_map(|b| b.worth.clone()));
        all.extend(self.carted(0).iter().filter_map(|i| i.worth.clone()));
        all
    }
    /// Tonnes and credits that would come home now.
    pub fn takings(&self) -> (f32, f32) {
        let all = self.secured(true);
        (
            // An empty sum is minus zero, which would show.
            all.iter().map(|w| w.tonnes).fold(0., |a, b| a + b),
            all.iter().map(|w| self.price(w)).fold(0., |a, b| a + b),
        )
    }
    /// Whether there is anything aboard that somebody could carry to the buyer.
    pub fn laden(&self) -> bool {
        self.secured(false).iter().any(|w| w.tonnes > 1e-5)
    }
    /// Tonnes of metal from asteroids that would come home now.
    pub fn metal_aboard(&self) -> f32 {
        let all = self.secured(true);
        all.iter().map(Worth::metal).fold(0., |a, b| a + b)
    }
    /// What a load would fetch.
    pub(crate) fn tally(&self, load: &[Worth]) -> Option<Report> {
        let job = self.job.as_ref()?;
        let mut r = Report::default();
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
        r.total = r.scrap + asteroid::value(&r.metals) + r.parts.iter().map(|p| p.2).sum::<f32>();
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
            }
        });
        self.crumble();
        self.step_fight();
        self.step_freight();
        self.step_story();
        self.step_run();
    }
    /// Somebody who died, back on the deck of their own ship.
    pub(crate) fn revive(&mut self) {
        self.lay_down();
        if !self.crew.suited {
            self.spend_suit();
        }
        self.crew = crate::locker::Crew {
            suited: true,
            ..Default::default()
        };
    }
    /// Onto the deck of the crew's own ship.
    pub(crate) fn lay_down(&mut self) {
        if self.slot != 0 {
            self.board_ship(0);
        }
        self.mode = Mode::Suit;
        self.grab = None;
        self.hook = None;
        self.carry = None;
        self.velocity = Vec3::ZERO;
        self.head = Quat::IDENTITY;
        let deck = self.ship.pods.iter().find(|p| p.spec.role == Role::Bridge);
        if let Some(p) = deck {
            self.pos = p.mount.spawn.unwrap_or(p.center + 0.5);
        }
        self.footing.reset();
    }
    /// Once little is left of a wreck it becomes a loose piece like the others. So does a large
    /// section of one, or an asteroid of any size, that is in a hold: magnets only take pieces,
    /// and nothing else comes along on a trip.
    fn crumble(&mut self) {
        let left = |v: &Volume, shell: &[IVec3]| -> u32 {
            shell.iter().map(|b| v.counts[crate::index(*b) / crate::CELLS]).sum()
        };
        let stowed = |slot: usize, left: u32, f: &Flight, girth: (Vec3, Vec3)| {
            let rock = self.job.as_ref().is_some_and(|j| j.rocks.contains(&slot));
            // A charge on it goes off first.
            (rock || left <= SECTION) && self.charges.iter().all(|c| c.slot != slot)
                && self.in_magnets(f.pos + f.attitude * (((girth.0 + girth.1) * 0.5 - f.pivot) * 0.05))
        };
        let own = self.derelict.then_some((self.slot, left(&self.hull, &self.shell), &self.flight, self.girth));
        let others = self.others().filter(|o| o.derelict);
        let all = own.into_iter().chain(others.map(|o| (o.slot, left(&o.hull, &o.shell), &o.flight, o.girth)));
        let all = all.map(|(n, left, f, girth)| (n, left <= HUSK, stowed(n, left, f, girth)));
        let all: Vec<_> = all.filter(|a| a.1 || a.2).collect();
        for (slot, _, stowed) in all {
            let rock = self.job.as_ref().is_some_and(|j| j.rocks.contains(&slot));
            if !self.loosen(slot) {
                continue;
            }
            self.each_crew(|s| {
                s.notify(match rock {
                    true if stowed => "ASTEROID IN THE HOLD",
                    false if stowed => "WRECKAGE IN THE HOLD",
                    true => "THE LAST OF THE ASTEROID IS ADRIFT",
                    false => "THE LAST OF THE WRECK IS ADRIFT",
                })
            });
        }
    }
    /// Turn what is left of a wreck or an asteroid into a loose piece. False if there is no
    /// room for one more.
    fn loosen(&mut self, slot: usize) -> bool {
        if !self.debris.has_room() {
            return false;
        }
        // Everyone off first.
        self.each_crew(|s| {
            if s.slot == slot {
                s.board();
            }
        });
        let (arms, lock) = (self.arms_on(slot), (self.lock, self.follow));
        let Some(mut o) = self.let_go(slot) else { return false };
        self.spill(&mut o);
        let last = self.newest();
        self.debris.swallow(&mut o.hull, &o.flight, slot);
        // Whatever had hold of it still has.
        let Some((id, middle)) = self.debris.bodies.last().filter(|b| b.id > last).map(|b| (b.id, b.middle())) else {
            return true;
        };
        self.regrip(arms, id, middle - o.flight.pivot);
        if lock.0 == Some(Target::Ship(slot)) {
            (self.lock, self.follow) = (Some(Target::Wreck(id)), lock.1);
        }
        self.each_crew(|s| match s.hook {
            Some(Hook::Hull(n, at)) if n == slot => s.hook = Some(Hook::Piece(id, at)),
            _ => {}
        });
        self.appraise();
        true
    }
    /// Somebody is about to take hold of what is left of an asteroid. False if they cannot.
    pub(crate) fn free_part(&mut self, slot: usize) -> bool {
        if self.charges.iter().any(|c| c.slot == slot) {
            self.notify("THERE IS A CHARGE ON IT   /   GET BACK");
            return false;
        }
        let free = self.loosen(slot);
        if !free {
            self.notify("TOO MANY LOOSE PIECES   /   STOW SOME");
        }
        free
    }
    /// Take a ship that nobody of the crew is on out of the world, and whoever is
    /// aboard with it.
    pub(crate) fn let_go(&mut self, slot: usize) -> Option<Box<Vessel>> {
        use crate::arm::Held;
        let o = self.dismiss(slot)?;
        // An arm may have had hold of it.
        let drop = |a: &mut Option<crate::arm::Arm>| {
            if let Some(a) = a {
                a.hold = a.hold.filter(|h| h.what != Held::Ship(slot));
            }
        };
        drop(&mut self.arm);
        self.others_mut().for_each(|v| drop(&mut v.arm));
        if self.lock == Some(Target::Ship(slot)) {
            self.lock = None;
            self.follow = false;
        }
        for b in &mut self.debris.bodies {
            b.rest = b.rest.filter(|r| r.0 != slot);
        }
        self.foes.retain(|f| f.person.slot != slot);
        self.charges.retain(|c| c.slot != slot);
        if let Some(j) = &mut self.job {
            j.parted.retain(|n| *n != slot);
            j.fights.retain(|f| f.slot != slot || f.won);
            for f in j.fights.iter_mut().filter(|f| f.slot == slot) {
                f.slot = 0;
            }
        }
        Some(o)
    }
    /// Cells of the wreck that still hang together, in tonnes.
    pub fn wreck_left(&self) -> f32 {
        let v = if self.derelict {
            Some(&self.hull)
        } else {
            let near = self.subject().filter(|o| o.derelict);
            let any = || self.others().find(|o| o.derelict);
            near.or_else(any).map(|o| &o.hull)
        };
        v.map_or(0., weight)
    }
}
