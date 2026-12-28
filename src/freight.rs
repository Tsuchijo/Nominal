//! Deliveries. Containers wait on the racks of a depot. The crew loads them,
//! flies on to an outpost and puts them on the racks there, which pays for each.
use crate::{
    encounter::Vessel,
    parts::Design,
    salvage::Job,
    sim::Sim,
    station::{Contract, Leg, Place},
};
use glam::{IVec3, Quat, Vec3};
/// Owner of the containers. They are no scrap, so nobody else pays for them.
pub const FREIGHT: usize = usize::MAX - 1;
/// How large they are, in cells.
pub const BOX: IVec3 = IVec3::new(44, 44, 50);
/// Contracts for deliveries are numbered from here.
const FIRST: u32 = 1 << 22;
/// Added for the second place, which lies under other stars.
const ONWARD: u32 = 1 << 19;
/// What is in the containers, how many there are, and what each one pays.
const LOADS: [(&str, usize, f32); 3] = [
    ("MACHINE PARTS", 4, 3500.),
    ("WATER", 6, 2200.),
    ("REACTOR CORES", 3, 5500.),
];
/// Where either place floats, in metres from where the ship arrives.
const POST: Vec3 = Vec3::new(0., -4., -75.);
/// A delivery that is under way.
#[derive(Clone, Debug)]
pub struct Haul {
    pub crates: Vec<u32>,
    /// The ones that have been handed over.
    pub paid: Vec<u32>,
    /// For each of them, if it arrives whole.
    pub pay: f32,
    pub earned: f32,
    /// At the second place, where they go.
    pub unloading: bool,
}
/// A delivery for the board.
pub(crate) fn offer(round: u32) -> Contract {
    let (name, count, pay) = LOADS[round as usize % LOADS.len()];
    Contract {
        number: FIRST + round,
        name,
        parts: 0,
        value: pay * count as f32,
        bounty: 0.,
        loot: 0.,
        freight: count,
        metals: Default::default(),
    }
}
pub(crate) fn booked(number: u32) -> bool {
    number >= FIRST
}
/// A steel box with ribs and orange ends, full of something heavy.
fn container() -> Vec<(IVec3, u8)> {
    let mut out = Vec::new();
    for z in 0..BOX.z {
        for y in 0..BOX.y {
            for x in 0..BOX.x {
                let p = IVec3::new(x, y, z);
                let edge = p.min(BOX - 1 - p);
                let near = edge.min_element();
                let rims = (0..3).filter(|k| edge[*k] < 3).count();
                let m = match near {
                    _ if rims > 1 => 4,
                    0 if edge.z == 0 => 5,
                    // Every other rib stands out.
                    0 if z % 6 < 3 => continue,
                    0 | 1 => 1,
                    2 => 3,
                    8.. => 2,
                    _ => continue,
                };
                out.push((p, m));
            }
        }
    }
    out
}
impl Sim {
    /// A ship and crew already at a depot, with a delivery to make.
    pub fn deliver(design: &Design, seed: u32, round: u32, two: bool) -> Self {
        let mut a = Self::with_crew(design, two);
        a.job = Some(Job::new(seed));
        a.find_depot(FIRST + round);
        a.each_crew(|s| {
            s.notify("FREIGHT DEPOT AHEAD   /   LOAD THE CONTAINERS WITH THE ARM");
            s.remaining = 9.;
        });
        a
    }
    pub fn haul(&self) -> Option<&Haul> {
        self.job.as_ref()?.haul.as_ref()
    }
    /// Whether the crew is at one of the two places of a delivery.
    pub fn at_depot(&self) -> bool {
        self.haul().is_some() && self.job.as_ref().is_some_and(|j| j.place == Place::Wreck)
    }
    /// Containers on the crew's ship.
    pub fn stowed(&self) -> usize {
        let Some(h) = self.haul() else { return 0 };
        let all = self.pieces_aboard();
        h.crates.iter().filter(|c| all.contains(c)).count()
    }
    /// Whether the ring leads on to where the freight goes, and not home.
    pub fn onward(&self) -> bool {
        self.haul().is_some_and(|h| !h.unloading) && self.stowed() > 0
    }
    /// Where a trip leads, if that is one of the places of a delivery.
    pub fn freight_stop(&self) -> Option<&'static str> {
        let job = self.job.as_ref()?;
        let arrived = job.trip.as_ref()?.arrived;
        if job.place == Place::Station {
            let pick = job.offers.get(job.chosen?)?;
            return (!arrived && booked(pick.number)).then_some("THE FREIGHT DEPOT");
        }
        match self.haul()? {
            _ if !arrived => self.onward().then_some("THE OUTPOST"),
            h if h.unloading => Some("THE OUTPOST"),
            _ => Some("THE FREIGHT DEPOT"),
        }
    }
    /// Swap whatever is nearby for a place with racks.
    fn find_racks(&mut self, text: &str, name: &'static str, number: u32) {
        let mut b = crate::station::installation(text, name);
        b.flight.pos = POST;
        // With the racks toward the ship.
        b.flight.attitude = Quat::from_rotation_y(std::f32::consts::PI);
        let known = self.job.as_ref().map_or(0, |j| j.finds.len());
        self.survey_wreck(&b, number, name);
        // Nothing on it is for sale.
        let job = self.job.as_mut().expect("a job");
        job.finds.truncate(known);
        job.mounts.clear();
        self.meet(Vessel::from(b));
    }
    pub(crate) fn find_depot(&mut self, number: u32) {
        let (_, count, pay) = LOADS[(number - FIRST) as usize % LOADS.len()];
        self.find_racks(include_str!("../ships/depot.txt"), "FREIGHT DEPOT", number);
        let o = self.other.as_ref().expect("the depot");
        let racks = o.ship.pods.iter().filter_map(|p| Some((p.hold?, p.normal)));
        let places: Vec<_> = racks
            .take(count)
            .map(|((lo, hi), up)| {
                // Down on the magnets.
                let high = ((hi - lo + 1) * up).element_sum().abs() as f32;
                let up = up.as_vec3();
                let middle = (lo + hi + 1).as_vec3() * 0.5;
                let at = middle - up * (high - BOX.y as f32) * 0.5;
                (at, Quat::from_rotation_arc(Vec3::Y, up))
            })
            .map(|(at, turn)| {
                let f = &o.flight;
                let pos = f.pos + f.attitude * ((at - f.pivot) * 0.05);
                ((pos, (f.attitude * turn).normalize()), (1, at, turn))
            })
            .collect();
        let cells = container();
        let mut crates = Vec::new();
        for (space, rest) in places {
            let Some(id) = self.debris.build(&cells, BOX, space, rest) else {
                break;
            };
            let b = self.debris.bodies.last_mut().expect("a container");
            b.drone = false;
            b.owner = FREIGHT;
            crates.push(id);
        }
        self.job.as_mut().expect("a job").haul = Some(Haul {
            crates,
            paid: Vec::new(),
            pay,
            earned: 0.,
            unloading: false,
        });
    }
    /// On to the second place, with whatever has been loaded.
    pub(crate) fn find_outpost(&mut self) {
        let aboard = self.pieces_aboard();
        let job = self.job.as_mut().expect("a job");
        let number = job.number + ONWARD;
        if let Some(h) = &mut job.haul {
            h.crates.retain(|c| aboard.contains(c));
            h.unloading = true;
        }
        self.find_racks(include_str!("../ships/outpost.txt"), "OUTPOST", number);
    }
    /// The contract is over, and containers nobody delivered go back.
    pub(crate) fn drop_freight(&mut self) {
        self.job.as_mut().expect("a job").haul = None;
        while let Some(b) = self.debris.bodies.iter().find(|b| b.owner == FREIGHT) {
            let id = b.id;
            self.free_piece(id);
            let i = self.debris.find(id).expect("just found");
            self.debris.remove(i);
        }
    }
    /// Pay for whatever has been put on the racks where it belongs.
    pub(crate) fn step_freight(&mut self) {
        let under_way = self.trip().is_some_and(|t| t.leg != Leg::Spool);
        let Some(h) = self.haul().filter(|h| h.unloading && !under_way) else {
            return;
        };
        let there = |id: &u32| {
            let b = &self.debris.bodies[self.debris.find(*id)?];
            let on = b.rest.is_some_and(|r| r.0 == 1) && !h.paid.contains(id);
            on.then_some((*id, b.cells))
        };
        let Some((id, cells)) = h.crates.iter().find_map(there) else {
            return;
        };
        let whole = container().len();
        let job = self.job.as_mut().unwrap();
        let h = job.haul.as_mut().unwrap();
        let pay = h.pay * (cells as f32 / whole as f32).min(1.);
        h.paid.push(id);
        h.earned += pay;
        job.bank += pay;
        let left = h.crates.len() - h.paid.len();
        let text = match left {
            0 => format!("ALL DELIVERED   /   {pay:.0} CR   /   THE RING LEADS HOME"),
            _ => format!("DELIVERED   /   {pay:.0} CR   /   {left} TO GO"),
        };
        self.each_crew(|s| {
            s.notify(text.clone());
            s.remaining = 6.;
        });
    }
}
