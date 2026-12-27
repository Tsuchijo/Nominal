//! The job: a wreck to take apart, and what the salvage yard pays for the parts
//! that come home. Loose pieces remember which cells of the wreck they were, so
//! what is in them can be told however often they are cut.
use crate::{
    encounter::Vessel,
    fracture::Body,
    parts::{Design, PRESETS},
    ship::{Role, Ship},
    sim::{Mode, Sim, DT},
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
/// Seconds to confirm leaving, and to get somebody back aboard who blacked out,
/// and what that costs.
const SURE: f32 = 5.;
const RESCUE: f32 = 4.;
const FEE: f32 = 1500.;
/// Wrecks in the order they come up, smallest first.
const WRECKS: [&str; 6] = [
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
    /// Working parts in it by number, and whether each is cut free.
    pub parts: Vec<(usize, bool)>,
}
impl Worth {
    pub fn finds(&self) -> bool {
        !self.parts.is_empty()
    }
}
/// How a job went.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub tonnes: f32,
    /// Part of the wreck that was brought home, 0 to 1.
    pub share: f32,
    pub scrap: f32,
    /// Name, how many, and what they fetched together.
    pub parts: Vec<(&'static str, u32, f32)>,
    pub buried: u32,
    pub fees: f32,
    pub total: f32,
}
pub struct Job {
    /// Counts up from 1.
    pub number: u32,
    pub seed: u32,
    /// The kind of ship it was.
    pub name: &'static str,
    pub finds: Vec<Find>,
    /// Equipment on the outside of the wreck.
    pub mounts: Vec<Fitting>,
    /// What the wreck weighed when it was found.
    pub tonnes: f32,
    /// Credits earned on earlier jobs.
    pub bank: f32,
    pub fees: f32,
    pub report: Option<Report>,
    /// Seconds left to confirm leaving.
    sure: f32,
    /// On to the next wreck at the end of this tick.
    leaving: bool,
    /// The hull of a wreck that fell apart. The renderer needs to know what was
    /// in its place.
    pub husk: Option<Box<Volume>>,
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
    let text = PRESETS.iter().find(|p| p.0 == kind).expect("a wreck").1;
    let mut s = Sim::from_design(&Design::from_text(text).expect("a wreck"));
    let finds = finds(&s.ship, &s.hull);
    s.name = "WRECK";
    s.mine = false;
    s.slot = 1;
    s.derelict = true;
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
    /// A ship and crew beside a wreck. With `two` a second person is aboard. They
    /// are in front between ticks, first the one and then the other.
    pub fn salvage(design: &Design, seed: u32, number: u32, two: bool) -> Self {
        let mut a = Self::from_design(design);
        let (b, finds, name) = derelict(number, seed);
        let tonnes = weight(&b.hull);
        let gear = b.ship.pods.iter().filter(|p| !p.inside);
        let mounts = gear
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
        a.other = Some(Box::new(Vessel::from(b)));
        // The holes may have left something hanging by nothing.
        a.visit(|s| s.fracture());
        a.job = Some(Job {
            number: number.max(1),
            seed,
            name,
            finds,
            mounts,
            tonnes,
            bank: 0.,
            fees: 0.,
            report: None,
            sure: 0.,
            leaving: false,
            husk: None,
        });
        a.appraise();
        a.message = "WRECK AHEAD   /   TAKE THE HELM AND BRING HER IN CLOSE".into();
        a.remaining = 9.;
        if let Some(m) = &mut a.mate {
            m.message = a.message.clone();
            m.remaining = 9.;
        }
        a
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
            if b.owner == 1 {
                w.tonnes = b.mass();
                let end = b.origin + b.size - 1;
                let mut inside = 0;
                for (k, f) in job.finds.iter().enumerate() {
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
        w.tonnes * SCRAP + w.parts.iter().map(part).sum::<f32>()
    }
    /// What a piece is, how heavy, and what it is worth, in a few words.
    pub fn price_tag(&self, w: &Worth) -> String {
        let find = |p: &(usize, bool)| self.job.as_ref().map(|j| j.finds[p.0].name);
        let what = match w.parts.as_slice() {
            [] => "SCRAP".to_owned(),
            [p] if p.1 => find(p).unwrap_or("PART").to_owned(),
            [p] => format!("SCRAP WITH {}", find(p).unwrap_or("PART")),
            all => format!("SCRAP WITH {} PARTS", all.len()),
        };
        format!("{what}   {:.1} T   {:.0} CR", w.tonnes, self.price(w))
    }
    pub fn describe(&self, b: &Body) -> String {
        match &b.worth {
            Some(w) if b.owner == 1 && self.job.is_some() => self.price_tag(w),
            _ => format!("LOOSE PIECE   {:.1} T", b.mass()),
        }
    }
    /// Working part of the wreck under the crosshair, and whether it still works.
    pub fn aimed_find(&self) -> Option<(&Find, bool)> {
        let job = self.job.as_ref()?;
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
        let c = hit.at.floor().as_ivec3();
        let body = hit.body.and_then(|id| self.debris.find(id));
        let body = body.map(|i| &self.debris.bodies[i]);
        let hull = match (hit.other, body) {
            (_, Some(b)) if b.owner != 1 => return None,
            (_, Some(_)) => None,
            (true, _) if self.mine => Some(&self.other.as_ref()?.hull),
            (false, _) if !self.mine => Some(&self.hull),
            _ => return None,
        };
        let f = job
            .finds
            .iter()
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
    fn settle_up(&self) -> Option<Report> {
        let job = self.job.as_ref()?;
        let mut r = Report {
            fees: job.fees,
            ..Default::default()
        };
        for w in &self.secured() {
            r.tonnes += w.tonnes;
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
        r.scrap = r.tonnes * SCRAP;
        r.share = (r.tonnes / job.tonnes.max(0.1)).min(1.);
        r.total = r.scrap + r.parts.iter().map(|p| p.2).sum::<f32>() - r.fees;
        Some(r)
    }
    /// Take the load home, or go on to the next wreck after that.
    pub(crate) fn jump(&mut self) {
        let Some(job) = &self.job else { return };
        if self.mode != Mode::Console(Role::Bridge) || !self.mine {
            self.notify("JUMP HOME FROM THE HELM");
            return;
        }
        if job.report.is_some() {
            self.job.as_mut().unwrap().leaving = true;
            return;
        }
        let slot = self.slot;
        let aboard = self.mate.as_ref().is_none_or(|m| {
            m.slot == slot && crate::sim::bay(&self.ship, self.design.is_some(), m.pos).is_some()
        });
        if !aboard {
            self.notify("YOUR FRIEND IS STILL OUTSIDE");
            return;
        }
        if job.sure <= 0. {
            let (t, cr) = self.takings();
            self.job.as_mut().unwrap().sure = SURE;
            self.notify(format!(
                "SELL {t:.1} T FOR {cr:.0} CR AND LEAVE THE REST?   /   J AGAIN"
            ));
            self.remaining = SURE;
            return;
        }
        let r = self.settle_up();
        let job = self.job.as_mut().unwrap();
        job.bank += r.as_ref().map_or(0., |r| r.total);
        job.report = r;
        self.each_crew(|s| s.remaining = 0.);
    }
    /// One tick of the job itself. The first crew member has to be in front.
    pub(crate) fn step_job(&mut self) {
        let Some(job) = &mut self.job else { return };
        job.sure = (job.sure - DT).max(0.);
        if job.leaving {
            self.next_wreck();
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
    }
    /// Bring somebody who blacked out back to the deck of their own ship.
    fn rescue(&mut self) {
        if !self.mine {
            self.board();
        }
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
        self.notify(format!("PULLED BACK ABOARD   /   {FEE:.0} CR RESCUE FEE"));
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
        self.each_crew(|s| s.notify("THE LAST OF THE WRECK IS ADRIFT"));
    }
    fn next_wreck(&mut self) {
        let job = self.job.take().expect("a job");
        let Some(design) = self.home().0.cloned() else {
            return;
        };
        let two = self.mate.is_some();
        let mut next = Self::salvage(&design, job.seed, job.number + 1, two);
        next.job.as_mut().unwrap().bank = job.bank;
        next.help = self.help;
        next.paused = self.paused;
        // The renderer only sends what differs from the hulls before.
        let olds = [
            Some((self.slot, &self.hull)),
            self.other.as_ref().map(|o| (o.slot, &o.hull)),
            job.husk.as_ref().map(|h| (1, &**h)),
        ];
        let renew = |slot: usize, v: &mut Volume| match olds.iter().flatten().find(|o| o.0 == slot)
        {
            Some((_, old)) => v.succeed(old),
            None => v.refresh(),
        };
        renew(next.slot, &mut next.hull);
        if let Some(o) = &mut next.other {
            renew(o.slot, &mut o.hull);
        }
        *self = next;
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
