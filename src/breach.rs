//! Finds holes between cabins and space, and moves air and people through them.
//! Yard-built ships only. The rules and numbers are in pressure.rs.
//!
//! Every pod remembers which cells were open air inside it when it was built.
//! After the hull changes, missing wall cells are grouped into holes, and a hole
//! counts when it joins remembered air to the outside. Its size is that of its
//! narrowest part, so a wide crater with a pinhole is a pinhole, and so is a hole
//! that is nearly foamed shut.
use crate::suit::grips;
use crate::{
    airlock::Phase,
    cladding::share,
    index,
    modules::Class,
    parts::{middle, Design, GRID, TILE},
    pressure::{Air, Breach, Settings},
    sim::{Mode, Sim, DT},
    Volume, CELLS,
};
use glam::{IVec3, Vec3};
const SIDES: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];
/// Seconds between measuring holes that are being repaired.
const REST: f32 = 0.2;
/// Measuring takes longer the more is missing, so a wreck is measured less often:
/// this many missing cells for each second between, up to a limit.
const PACE: f32 = 40_000.;
const LONGEST: f32 = 2.;
fn slot(tile: IVec3) -> Option<usize> {
    (tile.cmpge(IVec3::ZERO).all() && tile.cmplt(GRID).all())
        .then(|| (tile.x + GRID.x * (tile.y + GRID.y * tile.z)) as usize)
}
fn tile(slot: usize) -> IVec3 {
    let t = slot as i32;
    IVec3::new(t % GRID.x, t / GRID.x % GRID.y, t / (GRID.x * GRID.y))
}
/// Lowest cell of each brick in a tile.
fn bricks(slot: usize) -> impl Iterator<Item = IVec3> {
    let base = tile(slot) * TILE;
    (0..512).map(move |b| base + IVec3::new(b % 8, b / 8 % 8, b / 64) * 8)
}
/// A set of cells that takes memory only for the tiles it touches.
pub(crate) struct Cells(Vec<Option<Box<[u64; 4096]>>>);
impl Cells {
    pub(crate) fn new() -> Self {
        Self(vec![None; GRID.element_product() as usize])
    }
    fn split(p: IVec3) -> Option<(usize, usize, u64)> {
        let q = p & (TILE - 1);
        let i = (q.x + TILE * (q.y + TILE * q.z)) as usize;
        slot(p >> 6).map(|t| (t, i / 64, 1 << (i % 64)))
    }
    pub(crate) fn has(&self, p: IVec3) -> bool {
        Self::split(p)
            .is_some_and(|(t, i, bit)| self.0[t].as_ref().is_some_and(|b| b[i] & bit != 0))
    }
    /// True when `p` is inside the grid and was not in the set yet.
    pub(crate) fn add(&mut self, p: IVec3) -> bool {
        let Some((t, i, bit)) = Self::split(p) else {
            return false;
        };
        let word = &mut self.0[t].get_or_insert_with(|| Box::new([0; 4096]))[i];
        let new = *word & bit == 0;
        *word |= bit;
        new
    }
    /// The lowest and the highest cell in a tile. The other way around in an empty one.
    fn extent(&self, tile: IVec3) -> (IVec3, IVec3) {
        let (mut lo, mut hi) = (IVec3::MAX, IVec3::MIN);
        let rows = slot(tile).and_then(|t| self.0[t].as_ref());
        // Each number is a row along x.
        for (i, row) in rows.iter().flat_map(|b| b.iter()).enumerate().filter(|r| *r.1 != 0) {
            let (y, z) = (i as i32 % TILE, i as i32 / TILE);
            lo = lo.min(IVec3::new(row.trailing_zeros() as i32, y, z));
            hi = hi.max(IVec3::new(63 - row.leading_zeros() as i32, y, z));
        }
        match lo.cmple(hi).all() {
            true => (lo + tile * TILE, hi + tile * TILE),
            false => (lo, hi),
        }
    }
    /// Take these out again, but keep the memory for the next search.
    fn forget(&mut self, cells: &[IVec3]) {
        for p in cells {
            if let Some((t, i, bit)) = Self::split(*p) {
                if let Some(b) = &mut self.0[t] {
                    b[i] &= !bit;
                }
            }
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Hole {
    pub pod: usize,
    /// Open area in cells.
    pub area: u32,
    pub at: Vec3,
    /// Radius of a circle as big as the opening on the cabin side. Zero for a
    /// section that is gone entirely.
    pub radius: f32,
    /// Direction the air leaves in.
    pub out: Vec3,
}
/// Air on its way out into space, as it is seen.
#[derive(Clone, Copy, Debug)]
pub struct Jet {
    pub at: Vec3,
    pub out: Vec3,
    /// Of a circle as large as the opening.
    pub radius: f32,
    /// Share of full pressure behind it.
    pub force: f32,
}
/// A hole as the visor marks it.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub at: Vec3,
    pub radius: f32,
    pub size: Breach,
    /// False when something solid is in the way.
    pub clear: bool,
}
/// What a hatch separates. `outer` is None for one that opens to space.
struct Door {
    hatch: usize,
    inner: usize,
    outer: Option<usize>,
    class: Class,
    travel: i32,
    area: u32,
    at: Vec3,
    /// Points from `inner` to `outer`.
    out: Vec3,
}
/// How far a jet of air reaches from a door, in cells.
const JET: f32 = 160.;
impl Door {
    /// How much of it is open enough to matter: none until a third is, since
    /// nobody fits through before that.
    fn gap(&self) -> f32 {
        let whole = match self.class {
            Class::Crew => 1141.,
            Class::Cargo => 1500.,
        };
        ((self.area as f32 / whole - 0.35) / 0.65).clamp(0., 1.)
    }
}
/// Seconds that haze takes to clear, and how much of it all the air in a room makes on
/// its way in or out.
const CLEARS: f32 = 0.3;
const FOGS: f32 = 4.;
/// Share of full pressure that a room has to lose in a second to count as leaking, and
/// how thick the haze is when it starts to.
const LEAKS: f32 = 0.001;
const LEAKING: f32 = 0.45;
/// Seconds that this haze takes to go once the pressure holds.
const SEALED: f32 = 2.;
/// Seconds that a jet of air takes to fade.
const FADES: f32 = 0.35;
pub struct Cabin {
    pub air: Air,
    pub holes: Vec<Hole>,
    doors: Vec<Door>,
    /// Pod that owns each tile.
    owner: Vec<Option<usize>>,
    /// Open air inside each airtight pod, as built.
    inside: Cells,
    /// Where the hatches slide shut. Solid as built, but part of the room when open.
    doorways: Cells,
    /// Solid cells each tile was built with, and whether most of them are gone.
    built: Vec<u32>,
    gone: Vec<bool>,
    /// Largest breach already announced for each pod.
    told: Vec<Option<Breach>>,
    /// Pods that every plant is still piped to. Empty for the rest.
    pub(crate) piped: Vec<Vec<bool>>,
    /// Pods whose oxygen station is still piped to a plant.
    pub(crate) hosed: Vec<bool>,
    /// How thick the haze in each pod is, from 0 to 1, and the pressure before. Only
    /// for show: water in the air fogs while the pressure changes.
    haze: Vec<f32>,
    before: Vec<f32>,
    /// Whether it goes down, from 0 to 1.
    leaking: Vec<f32>,
    /// The same for air that blows out.
    pub jets: Vec<Jet>,
    /// The air space of each pod in a few boxes, for the haze.
    boxes: Vec<Vec<(IVec3, IVec3)>>,
    /// Pressure switch of each pod that has one.
    pub(crate) locks: Vec<Option<crate::airlock::Lock>>,
    /// Life support valve of each pod, true when open.
    pub valves: Vec<bool>,
    /// Pods with a whole pipe to a working plant.
    pub(crate) fed: Vec<bool>,
    /// Pods that the pipes reach, but that are more than the plants can keep up.
    pub(crate) short: Vec<bool>,
    /// Pods that emergency life support looks after.
    pub(crate) backup: Vec<bool>,
    /// Why life support is down.
    pub(crate) alarm: Option<&'static str>,
    /// The hatch that leads into the airbridge for now, and the pressure there.
    pub(crate) bridge: Option<(usize, f32)>,
    /// Pods being vented into space, or kept empty that way.
    pub(crate) dump: Vec<bool>,
    /// Repairs that the holes have not been measured for. A welder lays a few cells
    /// at a time, and measuring a wreck takes milliseconds.
    mended: bool,
    /// Seconds since they were measured, and how long that should last.
    since: f32,
    rest: f32,
    /// Times the holes have been measured.
    pub(crate) scans: u32,
    /// Page of the valve panel.
    pub(crate) page: usize,
}
impl Cabin {
    /// `plan` is the undamaged hull, with airlocks shut.
    fn new(design: &Design, plan: &[u8], pods: usize, hatches: &[crate::hatch::Hatch]) -> Self {
        let shift = design.offset();
        let mut owner = vec![None; GRID.element_product() as usize];
        for (i, p) in design.parts.iter().enumerate() {
            for t in p.tiles() {
                if let Some(s) = slot(t + shift) {
                    owner[s] = Some(i);
                }
            }
        }
        let mut joined = std::collections::HashSet::new();
        for j in design.joints().iter().filter(|j| j.open) {
            joined.insert((j.tile + shift, j.dir));
            joined.insert((j.tile + shift + j.dir, -j.dir));
        }
        let mut inside = Cells::new();
        let mut holds = vec![false; pods];
        // Rooms have no tiles in common, so each can be filled on its own.
        let filled = share(&design.parts, |p| {
            if !p.module.walkable {
                return None;
            }
            let rooms: Vec<IVec3> = p
                .tiles()
                .take(p.module.enclosed().len())
                .map(|t| t + shift)
                .collect();
            let mut air = Cells::new();
            flood(plan, &rooms, &joined, &mut air).then_some(air)
        });
        for (i, air) in filled.into_iter().enumerate() {
            let Some(air) = air else { continue };
            holds[i] = true;
            for (all, own) in inside.0.iter_mut().zip(air.0) {
                if own.is_some() {
                    *all = own;
                }
            }
        }
        let tiles: Vec<usize> = (0..owner.len()).collect();
        let built = share(&tiles, |&t| {
            if inside.0[t].is_none() {
                return 0;
            }
            let solid = |b: IVec3| {
                let i = index(b);
                plan[i..i + CELLS].iter().filter(|m| **m != 0).count() as u32
            };
            bricks(t).map(solid).sum()
        });
        let doors = hatches
            .iter()
            .enumerate()
            .filter_map(|(hatch, h)| {
                let at = |p: IVec3| owner[slot(p >> 6)?];
                // Joints sit exactly on the line between two tiles.
                let axis = IVec3::AXES[h.axis].as_vec3();
                let (inner, outer, out) = if h.center[h.axis] % TILE == 0 {
                    let inner = at(h.center - IVec3::AXES[h.axis])?;
                    (inner, Some(at(h.center)?), axis)
                } else {
                    let side = (h.center - middle(h.center >> 6))[h.axis].signum();
                    (at(h.center)?, None, axis * side as f32)
                };
                // A hangar never holds air, so its door may as well lead outside.
                let (inner, outer, out) = match outer {
                    Some(q) if !holds[q] => (inner, None, out),
                    Some(q) if !holds[inner] => (q, None, -out),
                    _ => (inner, outer, out),
                };
                Some(Door {
                    hatch,
                    inner,
                    outer,
                    class: h.class(),
                    travel: -1,
                    area: 0,
                    at: h.center.as_vec3(),
                    out,
                })
            })
            .collect();
        let mut air = Air::new(Settings::default(), &holds);
        air.volumes.fill(0.);
        for (t, cells) in inside.0.iter().enumerate() {
            if let (Some(pod), Some(cells)) = (owner[t], cells) {
                let n: u32 = cells.iter().map(|w| w.count_ones()).sum();
                air.volumes[pod] += n as f32 * 0.05f32.powi(3);
            }
        }
        let mut doorways = Cells::new();
        for h in hatches {
            for p in h.plane(h.class()) {
                doorways.add(p);
            }
        }
        let mut locks = vec![None; pods];
        for (i, p) in design.parts.iter().enumerate() {
            if holds[i] && p.module.airlock() {
                locks[i] = Some(Default::default());
            }
        }
        Self {
            haze: vec![0.; pods],
            before: Vec::new(),
            leaking: vec![0.; pods],
            jets: Vec::new(),
            boxes: (0..pods).map(|i| boxes(i, &owner, &inside)).collect(),
            air,
            locks,
            holes: Vec::new(),
            doors,
            owner,
            inside,
            doorways,
            built,
            gone: vec![false; GRID.element_product() as usize],
            told: vec![None; pods],
            piped: Vec::new(),
            hosed: Vec::new(),
            valves: vec![true; pods],
            fed: vec![false; pods],
            short: vec![false; pods],
            backup: vec![false; pods],
            dump: vec![false; pods],
            bridge: None,
            alarm: None,
            mended: false,
            since: 0.,
            rest: 0.,
            scans: 0,
            page: 0,
        }
    }
    /// Whether nothing is going on in here: no air, no haze, no door on the move and no
    /// airlock at work.
    pub(crate) fn still(&self, hatches: &[crate::hatch::Hatch]) -> bool {
        let idle = |i: usize| matches!(self.phase(i), None | Some(Phase::Normal | Phase::Empty));
        let shut = |d: &Door| {
            let h = &hatches[d.hatch];
            d.travel == if h.sealed() { -2 } else { h.travel }
        };
        self.bridge.is_none()
            && self.jets.is_empty()
            && self.haze.iter().all(|h| *h < 0.01)
            && (0..self.haze.len()).all(|i| self.air.pressure(i) <= 0.)
            && (0..self.locks.len()).all(idle)
            && self.doors.iter().all(shut)
    }
    /// Fog up where the pressure changes quickly or air blows out, and clear up again. While a room leaks
    /// it stays, and thins out along with the air.
    fn fog(&mut self) {
        let now: Vec<f32> = (0..self.haze.len()).map(|i| self.air.pressure(i)).collect();
        for j in &mut self.jets {
            j.force *= 1. - DT / FADES;
        }
        self.jets.retain(|j| j.force > 0.02);
        for pod in 0..self.before.len() {
            // What was in there a moment ago, since a lock is empty at once.
            let force = self.before[pod] / self.air.settings.full;
            if force < 0.03 {
                continue;
            }
            for (at, out, area) in self.exits(pod) {
                let radius = (area as f32 / std::f32::consts::PI).sqrt();
                // A hole that grows moves a little.
                let old = self.jets.iter_mut().find(|j| j.at.distance_squared(at) < 36. && j.out.dot(out) > 0.);
                match old {
                    Some(j) => *j = Jet { at, out, radius, force: j.force.max(force) },
                    None => self.jets.push(Jet { at, out, radius, force }),
                }
            }
        }
        // On the first tick nothing has changed yet.
        if self.before.len() == now.len() {
            let full = self.air.settings.full;
            let pods = self.haze.iter_mut().zip(&mut self.leaking);
            for (((haze, leaking), now), before) in pods.zip(&now).zip(&self.before) {
                let change = (now - before) / full;
                // A door that opens next to it makes the pressure go up for a moment.
                let leaks = if change < -LEAKS * DT { DT / CLEARS } else { -DT / SEALED };
                *leaking = (*leaking + leaks).clamp(0., 1.);
                let rest = LEAKING * *leaking * now / full;
                let left = rest + (*haze - rest) * (1. - DT / CLEARS);
                *haze = (left + change.abs() * FOGS).min(1.);
            }
        }
        self.before = now;
    }
    /// A fire uses up air. That is no leak, so it makes no haze.
    pub(crate) fn burn(&mut self, pod: usize, much: f32) {
        let change = self.air.add(pod, -much);
        if let Some(b) = self.before.get_mut(pod) {
            *b += change;
        }
    }
    pub fn haze(&self, pod: usize) -> f32 {
        self.haze[pod]
    }
    /// Lowest and highest cells of the boxes that the haze of a pod is in.
    pub fn boxes(&self, pod: usize) -> &[(IVec3, IVec3)] {
        &self.boxes[pod]
    }
    fn pod(&self, p: IVec3) -> Option<usize> {
        self.owner[slot(p >> 6)?]
    }
    /// Pod whose cabin air surrounds `p`. None out in the open, even close by.
    pub fn at(&self, p: Vec3) -> Option<usize> {
        let p = p.floor().as_ivec3();
        self.pod(p)
            .filter(|_| self.inside.has(p) || self.doorways.has(p))
    }
    /// Measure every hole again.
    fn scan(&mut self, hull: &Volume, plan: &[u8]) {
        let mut seen = Cells::new();
        let mut space = Space {
            outside: Cells::new(),
            pocket: Cells::new(),
            room: Cells::new(),
            cut_off: Cells::new(),
            seen: Cells::new(),
        };
        let mut holes = Vec::new();
        let mut missing = 0;
        // A section that tore away needs no tracing. All of it is a hole.
        for t in 0..self.owner.len() {
            let left: u32 = if self.built[t] == 0 {
                0
            } else {
                bricks(t).map(|b| hull.counts[index(b) / CELLS]).sum()
            };
            self.gone[t] = left * 2 < self.built[t];
        }
        for t in 0..self.owner.len() {
            if let Some(pod) = self.owner[t].filter(|_| self.gone[t]) {
                holes.push(Hole {
                    pod,
                    area: self.air.settings.wall.area,
                    at: middle(tile(t)).as_vec3(),
                    radius: 0.,
                    out: self.away(hull, t),
                });
            }
        }
        for t in 0..self.owner.len() {
            // Only tiles with cabin air in them can have a wall worth checking.
            if self.inside.0[t].is_none() || self.gone[t] {
                continue;
            }
            for corner in bricks(t) {
                let i = index(corner);
                if hull.cells[i..i + CELLS] == plan[i..i + CELLS] {
                    continue;
                }
                for c in 0..CELLS as i32 {
                    if hull.cells[i + c as usize] != 0 || plan[i + c as usize] == 0 {
                        continue;
                    }
                    let p = corner + IVec3::new(c % 8, c / 8 % 8, c / 64);
                    if self.missing(hull, plan, p) && seen.add(p) {
                        missing += self.trace(hull, plan, p, &mut seen, &mut space, &mut holes);
                    }
                }
            }
        }
        self.holes = holes;
        self.rest = (missing as f32 / PACE).clamp(REST, LONGEST);
    }
    /// Direction from what is left of the ship out through a missing tile.
    fn away(&self, hull: &Volume, t: usize) -> Vec3 {
        let here = |d: &&IVec3| {
            slot(tile(t) + **d).is_some_and(|n| {
                // A torn-off neighbor leaves its tile empty too.
                !self.gone[n] && bricks(n).any(|b| hull.counts[index(b) / CELLS] > 0)
            })
        };
        let left: IVec3 = SIDES.iter().filter(here).sum();
        -left.as_vec3().normalize_or_zero()
    }
    pub(crate) fn lost(&self, p: IVec3) -> bool {
        slot(p >> 6).is_some_and(|t| self.gone[t])
    }
    fn missing(&self, hull: &Volume, plan: &[u8], p: IVec3) -> bool {
        crate::inside(p) && plan[index(p)] != 0 && hull.get(p) == 0 && !self.inside.has(p)
    }
    /// Follow one group of missing cells and note where it leads. Returns how many
    /// there are.
    fn trace(
        &self,
        hull: &Volume,
        plan: &[u8],
        start: IVec3,
        seen: &mut Cells,
        space: &mut Space,
        holes: &mut Vec<Hole>,
    ) -> usize {
        let mut group = vec![start];
        let mut next = 0;
        let mut outer = Cells::new();
        let mut mouths = 0;
        // Pod, its side of the opening, and which way the air goes in.
        let mut inner: Vec<(usize, Vec<IVec3>, IVec3)> = Vec::new();
        while next < group.len() {
            let p = group[next];
            next += 1;
            let mut out = false;
            let mut room = None;
            let mut flow = IVec3::ZERO;
            for d in SIDES {
                let q = p + d;
                if self.inside.has(q) {
                    if hull.get(q) == 0 && space.roomy(self, hull, q) {
                        room = room.or(self.pod(q));
                        flow -= d;
                    }
                } else if self.lost(q) {
                    out = true;
                } else if self.missing(hull, plan, q) {
                    if seen.add(q) {
                        group.push(q);
                    }
                } else if hull.get(q) == 0 {
                    out |= space.open(self, hull, plan, q);
                }
            }
            if out {
                outer.add(p);
                mouths += 1;
            }
            if let Some(pod) = room {
                match inner.iter_mut().find(|n| n.0 == pod) {
                    Some(n) => {
                        n.1.push(p);
                        n.2 += flow;
                    }
                    None => inner.push((pod, vec![p], flow)),
                }
            }
        }
        if mouths == 0 {
            return group.len();
        }
        for (pod, mouth, flow) in inner {
            let out = flow.as_vec3().normalize_or_zero();
            let sum: Vec3 = mouth.iter().map(|p| p.as_vec3() + 0.5).sum();
            let mid = sum / mouth.len() as f32;
            let radius = (mouth.len() as f32 / std::f32::consts::PI).sqrt();
            // A patch can leave gaps all around it, so point at a real one.
            let far = |p: &&IVec3| (p.as_vec3() + 0.5).distance_squared(mid);
            let at = mouth
                .iter()
                .min_by(|a, b| far(a).total_cmp(&far(b)))
                .map_or(mid, |p| p.as_vec3() + 0.5);
            // Spread out from the inner mouth a step at a time. The smallest
            // step on the way to space is the narrowest part.
            let mut area = mouths;
            let mut passed = Cells::new();
            for p in &mouth {
                passed.add(*p);
            }
            let mut layer = mouth;
            while !layer.is_empty() {
                area = area.min(layer.len() as u32);
                if layer.iter().any(|p| outer.has(*p)) {
                    holes.push(Hole {
                        pod,
                        area,
                        at,
                        radius,
                        out,
                    });
                    break;
                }
                let mut deeper = Vec::new();
                for p in &layer {
                    for d in SIDES {
                        let q = *p + d;
                        if self.missing(hull, plan, q) && passed.add(q) {
                            deeper.push(q);
                        }
                    }
                }
                layer = deeper;
            }
        }
        group.len()
    }
    /// Open area of every hatch that moved, or all of them after damage.
    fn check_doors(
        &mut self,
        hull: &Volume,
        plan: &[u8],
        hatches: &[crate::hatch::Hatch],
        all: bool,
    ) {
        for d in &mut self.doors {
            let h = &hatches[d.hatch];
            let travel = if h.sealed() { -2 } else { h.travel };
            if !all && travel == d.travel {
                continue;
            }
            d.travel = travel;
            d.area = h
                .plane(d.class)
                // A cut through a shut airlock is found as an ordinary hole.
                .filter(|&p| hull.get(p) == 0 && (d.outer.is_some() || plan[index(p)] == 0))
                .count() as u32;
        }
    }
    /// Everything that pulls on something floating at `p`, in cells/s².
    fn pull(&self, hatches: &[crate::hatch::Hatch], p: Vec3) -> Vec3 {
        let room = self.at(p);
        let jet = self.blast(p, room);
        let Some(pod) = room else {
            return jet;
        };
        let s = &self.air.settings;
        let here = self.air.pressure(pod);
        if here <= 0. {
            return jet;
        }
        let holes = self.holes.iter().filter(|h| h.pod == pod);
        let mut sum = jet + holes.map(|h| s.pull(h.area, here, h.at - p)).sum::<Vec3>();
        for d in &self.doors {
            if self.blows(d) {
                continue;
            }
            let next = match d.outer {
                None if d.inner == pod => match self.bridge {
                    Some((h, air)) if h == d.hatch => air,
                    _ => 0.,
                },
                Some(q) if d.inner == pod => self.air.pressure(q),
                Some(q) if q == pod => self.air.pressure(d.inner),
                _ => continue,
            };
            let to = hatches[d.hatch].center.as_vec3() + 0.5 - p;
            let lock = |i: usize| self.locks[i].is_some();
            let slam = lock(d.inner) || d.outer.is_some_and(lock);
            let more = if slam { s.slam } else { 1. };
            sum += s.pull(d.area, (here - next).max(0.), to) * more;
        }
        sum
    }
    /// Whether a door has nothing but space behind it.
    fn exit(&self, d: &Door) -> bool {
        d.outer.is_none() && self.bridge.is_none_or(|b| b.0 != d.hatch)
    }
    /// The room behind a hatch that leads outside.
    pub(crate) fn behind(&self, hatch: usize) -> Option<usize> {
        let mut doors = self.doors.iter();
        doors.find(|d| d.hatch == hatch).map(|d| d.inner)
    }
    /// The same, if the hatch is open.
    pub(crate) fn gap(&self, hatch: usize) -> Option<usize> {
        let mut doors = self.doors.iter().filter(|d| d.area > 0);
        doors.find(|d| d.hatch == hatch).map(|d| d.inner)
    }
    fn step(&mut self) -> Vec<crate::pressure::Burst> {
        let mut areas = vec![0; self.told.len()];
        for h in &self.holes {
            areas[h.pod] += h.area;
        }
        let mut links = Vec::new();
        for d in self.doors.iter().filter(|d| d.area > 0) {
            match d.outer {
                Some(q) => links.push((d.inner, q, d.area)),
                None if self.exit(d) => areas[d.inner] += d.area,
                None => {}
            }
        }
        let bursts = self.air.step(DT, &areas, &links);
        // An airlock is empty at once.
        for k in 0..self.doors.len() {
            let d = &self.doors[k];
            let (pod, gap) = (d.inner, d.gap());
            if gap <= 0. || !self.blows(d) {
                continue;
            }
            let had = self.air.pressure(pod);
            let part = 1. - crate::maths::exp(-self.air.settings.rush * gap * DT);
            let lost = -self.air.add(pod, -had * part);
            self.air.vented[pod] += lost * self.air.volumes[pod];
        }
        bursts
    }
    /// Whether a door leads from a lock straight out into space, with the ship shut
    /// off from it.
    fn blows(&self, d: &Door) -> bool {
        self.locks[d.inner].is_some() && self.exit(d) && !self.ajar(d.inner).0
    }
    /// Whether a lock with a good deal of air in it is behind a door that leads out.
    pub(crate) fn loaded(&self, hatch: usize) -> bool {
        let full = self.air.settings.full;
        let mut doors = self.doors.iter().filter(|d| d.hatch == hatch);
        doors.any(|d| self.blows(d) && self.air.pressure(d.inner) > full * 0.02)
    }
    /// The jet out of a lock that is thrown open, on something in it or in front
    /// of its door.
    fn blast(&self, p: Vec3, room: Option<usize>) -> Vec3 {
        let s = &self.air.settings;
        let mut sum = Vec3::ZERO;
        for d in self.doors.iter().filter(|d| d.gap() > 0. && self.blows(d)) {
            let held = self.air.pressure(d.inner) / s.full;
            let to = p - d.at;
            let far = to.dot(d.out);
            let aside = (to - d.out * far).length();
            let way = if room == Some(d.inner) {
                // Through the middle of the door.
                (d.out * 24. - to).normalize_or(d.out)
            } else if (-4. ..JET).contains(&far) && aside < 26. + far * 0.4 {
                (d.out * 40. + to).normalize_or(d.out) * (1. - far.max(0.) / JET)
            } else {
                continue;
            };
            sum += way * s.blast * s.rush * d.gap() * held;
        }
        sum
    }
    /// Whether any hatch of a pod is open to another pod, and to space.
    pub(crate) fn ajar(&self, pod: usize) -> (bool, bool) {
        let mut open = (false, false);
        for d in self.doors.iter().filter(|d| d.area > 0) {
            match d.outer {
                None => open.1 |= d.inner == pod && self.exit(d),
                Some(q) => open.0 |= d.inner == pod || q == pod,
            }
        }
        open
    }
    /// Hatches of a pod, what is past each, and which way that is.
    pub(crate) fn ways(&self, pod: usize) -> Vec<(usize, Option<usize>, Vec3)> {
        let ways = self.doors.iter().filter_map(|d| match d.outer {
            to if d.inner == pod => Some((d.hatch, to, d.out)),
            Some(q) if q == pod => Some((d.hatch, Some(d.inner), -d.out)),
            _ => None,
        });
        ways.collect()
    }
    /// Pods that share air with this one through open doors, itself included. Those
    /// that are open to space or pumped out are left out, and so is what lies beyond.
    pub(crate) fn reach(&self, pod: usize) -> Vec<usize> {
        let tight =
            |i: usize| self.air.holds(i) && !self.open(i) && !self.held(i) && !self.ajar(i).1;
        let mut found: Vec<usize> = Some(pod).filter(|i| tight(*i)).into_iter().collect();
        let mut n = 0;
        while let Some(&i) = found.get(n) {
            n += 1;
            for d in self.doors.iter().filter(|d| d.area > 0) {
                let next = match d.outer {
                    Some(q) if d.inner == i => q,
                    Some(q) if q == i => d.inner,
                    _ => continue,
                };
                if !found.contains(&next) && tight(next) {
                    found.push(next);
                }
            }
        }
        found
    }
    /// Whether a pod has lost so much wall that it cannot hold any air.
    pub(crate) fn open(&self, pod: usize) -> bool {
        let holes = self.holes.iter().filter(|h| h.pod == pod);
        let area = holes.map(|h| h.area).sum();
        self.air.settings.classify(area) == Some(Breach::Wall)
    }
    /// The same without the holes in the leaf of a hatch.
    pub(crate) fn torn(&self, pod: usize, h: &crate::hatch::Hatch) -> bool {
        let holes = self.holes.iter().filter(|q| q.pod == pod && !h.covers(q.at.floor().as_ivec3(), 3));
        self.air.settings.classify(holes.map(|h| h.area).sum()) == Some(Breach::Wall)
    }
    /// Whether a room is no place for the ship's own machines: it never has any air, a
    /// door out of it is open, or somebody empties it on purpose.
    pub(crate) fn shunned(&self, pod: usize) -> bool {
        // A lock without air that has no leak was used a moment ago.
        let whole = || self.holes.iter().all(|h| h.pod != pod);
        let dry = self.locks[pod].is_some() && self.air.pressure(pod) < crate::life::LOW && whole();
        !self.air.holds(pod) || self.held(pod) || self.ajar(pod).1 || dry
    }
    /// Kicks on the ship from the air that left in the last step: where, in cells,
    /// and how hard, in tonne metres per second.
    /// Where the air of a pod gets out into space: place, direction and area.
    fn exits(&self, pod: usize) -> Vec<(Vec3, Vec3, u32)> {
        let holes = self.holes.iter().filter(|h| h.pod == pod);
        let mut exits: Vec<_> = holes.map(|h| (h.at, h.out, h.area)).collect();
        for d in self.doors.iter().filter(|d| d.area > 0) {
            match d.outer {
                None if d.inner == pod && self.exit(d) => exits.push((d.at, d.out, d.area)),
                // Out through what used to be the next room.
                Some(q) if d.inner == pod && self.open(q) => exits.push((d.at, d.out, d.area)),
                Some(q) if q == pod && self.open(d.inner) => exits.push((d.at, -d.out, d.area)),
                _ => {}
            }
        }
        exits
    }
    fn recoil(&self) -> Vec<(Vec3, Vec3)> {
        let mut kicks = Vec::new();
        for (pod, &air) in self.air.vented.iter().enumerate() {
            if air <= 0. {
                continue;
            }
            let exits = self.exits(pod);
            let total: u32 = exits.iter().map(|e| e.2).sum();
            let push = self.air.settings.recoil(air);
            for (at, out, area) in exits {
                kicks.push((at, out * -push * area as f32 / total as f32));
            }
        }
        kicks
    }
}
/// Tells space from sealed pockets inside walls and furniture.
struct Space {
    outside: Cells,
    pocket: Cells,
    room: Cells,
    cut_off: Cells,
    /// What the search under way has seen. Empty between searches.
    seen: Cells,
}
impl Space {
    /// Whether cabin air at `start` is part of the room, rather than a bubble
    /// trapped under a patch.
    fn roomy(&mut self, c: &Cabin, hull: &Volume, start: IVec3) -> bool {
        if self.room.has(start) {
            return true;
        }
        if self.cut_off.has(start) {
            return false;
        }
        let mut found = vec![start];
        self.seen.add(start);
        let mut next = 0;
        let mut big = false;
        while next < found.len() && !big {
            let p = found[next];
            next += 1;
            for d in SIDES {
                let q = p + d;
                if c.inside.has(q) && hull.get(q) == 0 && self.seen.add(q) {
                    found.push(q);
                    // Next to what is known to be the room is the room.
                    big |= self.room.has(q);
                }
            }
            big |= found.len() >= 1500;
        }
        self.seen.forget(&found);
        let set = if big {
            &mut self.room
        } else {
            &mut self.cut_off
        };
        for p in found {
            set.add(p);
        }
        big
    }
    fn open(&mut self, c: &Cabin, hull: &Volume, plan: &[u8], start: IVec3) -> bool {
        if !crate::inside(start) || self.outside.has(start) {
            return true;
        }
        if self.pocket.has(start) {
            return false;
        }
        let mut found = vec![start];
        self.seen.add(start);
        let mut next = 0;
        let mut out = false;
        while next < found.len() && !out {
            let p = found[next];
            next += 1;
            for d in SIDES {
                let q = p + d;
                // Hulls stop short of the tile edge, so pockets never reach it.
                if !crate::inside(q) || c.pod(q) != c.pod(p) || self.outside.has(q) {
                    out = true;
                    break;
                }
                if plan[index(q)] == 0 && hull.get(q) == 0 && !c.inside.has(q) && self.seen.add(q) {
                    found.push(q);
                }
            }
        }
        self.seen.forget(&found);
        let set = if out {
            &mut self.outside
        } else {
            &mut self.pocket
        };
        for p in found {
            set.add(p);
        }
        out
    }
}
/// The air space of a pod in a few boxes that do not overlap.
fn boxes(pod: usize, owner: &[Option<usize>], inside: &Cells) -> Vec<(IVec3, IVec3)> {
    let own = (0..owner.len()).filter(|t| owner[*t] == Some(pod) && inside.0[*t].is_some());
    let mut left: Vec<IVec3> = own.map(tile).collect();
    let mut out = Vec::new();
    while let Some(&lo) = left.first() {
        let mut hi = lo;
        // As far as whole rows of the room go along, one axis after another.
        for step in [IVec3::X, IVec3::Y, IVec3::Z] {
            loop {
                let next = |t: &&IVec3| {
                    let back = **t - step;
                    t.dot(step) == hi.dot(step) + 1 && back.cmpge(lo).all() && back.cmple(hi).all()
                };
                let size = hi - lo + 1;
                if left.iter().filter(next).count() as i32 != size.element_product() / size.dot(step) {
                    break;
                }
                hi += step;
            }
        }
        let (mut a, mut b) = (IVec3::MAX, IVec3::MIN);
        left.retain(|t| {
            let here = t.cmpge(lo).all() && t.cmple(hi).all();
            if here {
                let (c, d) = inside.extent(*t);
                (a, b) = (a.min(c), b.max(d));
            }
            !here
        });
        if a.cmple(b).all() {
            out.push((a, b));
        }
    }
    out
}
/// Fill a pod with air from the middle of each tile. False if it gets out other
/// than through a docked doorway.
fn flood(
    plan: &[u8],
    rooms: &[IVec3],
    joined: &std::collections::HashSet<(IVec3, IVec3)>,
    air: &mut Cells,
) -> bool {
    let empty = |p: IVec3| crate::inside(p) && plan[index(p)] == 0;
    let mut stack = Vec::new();
    for &t in rooms {
        let c = middle(t);
        // Furniture may stand in the middle.
        let near = (0..16).find_map(|r| SIDES.map(|d| c + d * r).into_iter().find(|p| empty(*p)));
        if let Some(p) = near.filter(|p| air.add(*p)) {
            stack.push(p);
        }
    }
    if stack.is_empty() {
        return false;
    }
    while let Some(p) = stack.pop() {
        for d in SIDES {
            let q = p + d;
            if !empty(q) {
                if !crate::inside(q) {
                    return false;
                }
                continue;
            }
            let (from, to) = (p >> 6, q >> 6);
            if from != to && !rooms.contains(&to) {
                if !joined.contains(&(from, d)) {
                    return false;
                }
                continue;
            }
            if air.add(q) {
                stack.push(q);
            }
        }
    }
    true
}
impl Sim {
    /// Some of a hole was filled. The holes are measured again soon.
    pub(crate) fn patched(&mut self) {
        match &mut self.cabin {
            Some(c) => c.mended = true,
            None => self.damaged = true,
        }
    }
    /// How often the holes have been measured.
    pub fn scans(&self) -> u32 {
        self.cabin.as_ref().map_or(0, |c| c.scans)
    }
    /// Cabin pressure where the crew member is, in atmospheres. None on ships
    /// without air.
    pub fn pressure(&self) -> Option<f32> {
        let c = self.cabin.as_ref()?;
        Some(self.pressure_at(c, self.pos))
    }
    /// Holes for the visor to point out, nearest first. Missing sections are left
    /// out, since they are plain to see and have no edge to patch.
    pub fn leaks(&self) -> Vec<Mark> {
        let Some(c) = &self.cabin else {
            return Vec::new();
        };
        let mut marks: Vec<Mark> = c
            .holes
            .iter()
            .filter(|h| h.radius > 0.)
            .filter_map(|h| {
                let to = h.at - self.pos;
                let hit = self.hull.pick(self.pos, to);
                Some(Mark {
                    at: h.at,
                    radius: h.radius,
                    size: c.air.settings.classify(h.area)?,
                    clear: hit.is_none_or(|p| p.distance(self.pos) + 1. > to.length()),
                })
            })
            .collect();
        let far = |m: &Mark| m.at.distance_squared(self.pos);
        marks.sort_by(|a, b| far(a).total_cmp(&far(b)));
        marks
    }
    fn new_cabin(&self, design: &Design) -> Cabin {
        let _t = crate::watch::time(crate::watch::Part::Rooms);
        Cabin::new(design, &self.blueprint, self.ship.pods.len(), &self.hatches)
    }
    /// Work out the rooms now, and not in the first tick.
    pub(crate) fn plan_rooms(&mut self) {
        self.cabin = self.design.as_ref().map(|d| self.new_cabin(d));
    }
    /// One tick of leaks, with the pull on whatever is not held down and the push
    /// on the ship.
    pub(crate) fn breathe(&mut self) {
        // An asteroid has no rooms.
        let Some(design) = self.design.as_ref().filter(|d| !d.parts.is_empty()) else {
            return;
        };
        let (plan, hatches) = (&self.blueprint, &self.hatches);
        let mut cabin = self.cabin.take().unwrap_or_else(|| self.new_cabin(design));
        let first = cabin.scans == 0;
        if first && self.derelict {
            // It leaked out long ago.
            for i in 0..self.ship.pods.len() {
                cabin.air.add(i, -1e6);
            }
        }
        cabin.since += DT;
        // New damage counts at once, except on what is mostly holes already.
        let hurt = self.damaged && cabin.since >= cabin.rest - REST;
        let mended = cabin.mended && cabin.since >= cabin.rest;
        let damaged = first || hurt || mended;
        if damaged {
            self.damaged = false;
            cabin.mended = false;
            cabin.since = 0.;
            cabin.scans += 1;
            let _t = crate::watch::time(crate::watch::Part::Leaks);
            cabin.scan(&self.hull, plan);
            cabin.check_pipes(&self.hull, &self.ship);
        }
        cabin.check_doors(&self.hull, plan, hatches, damaged);
        let bursts = cabin.step();
        let f = &mut self.flight;
        for (at, kick) in cabin.recoil() {
            let twist = ((at - f.pivot) * 0.05).cross(kick);
            f.velocity += f.attitude * kick / self.mass.max(1.);
            f.omega += f.attitude * (f.inertia.inverse() * twist);
        }
        let suit = self.mode == Mode::Suit && !self.gripping();
        let push = |at: Vec3, v: &mut Vec3| {
            *v += cabin.pull(hatches, at) * DT;
            let Some(b) = cabin
                .at(at)
                .and_then(|i| bursts.iter().find(|b| b.pod == i))
            else {
                return;
            };
            let holes = cabin.holes.iter().filter(|h| h.pod == b.pod);
            if let Some(h) = holes.max_by_key(|h| h.area) {
                *v += cabin.air.settings.gust(b.pressure, h.at - at);
            }
        };
        if suit {
            push(self.pos, &mut self.velocity);
        }
        let slot = self.slot;
        if let Some(m) = self.mate.as_mut().filter(|m| m.slot == slot) {
            if m.mode == Mode::Suit && !grips(&self.hull, &m.input, m.pos, &m.footing) {
                push(m.pos, &mut m.velocity);
            }
        }
        for m in self.foes.iter_mut().map(|f| &mut f.person) {
            let grips = grips(&self.hull, &m.input, m.pos, &m.footing);
            if m.slot == slot && m.mode == Mode::Suit && !grips {
                push(m.pos, &mut m.velocity);
            }
        }
        for (i, item) in self.items.iter_mut().enumerate() {
            if item.slot.is_none() && self.carry != Some(i) {
                push(item.pos, &mut item.velocity);
            }
        }
        for g in self.foam.globs.iter_mut().filter(|g| !g.missed) {
            push(g.pos, &mut g.velocity);
        }
        self.step_locks(&mut cabin);
        self.step_lamps(&cabin);
        if let Some(pod) = cabin.step_dumps() {
            let name = self.room_name(pod);
            self.announce(format!("{name}   /   PIPE CUT, VENTING STOPPED"));
        }
        self.replenish(&mut cabin);
        cabin.fog();
        if damaged {
            if let Some(text) = cabin.news(&self.ship) {
                self.announce(text);
            }
        }
        self.cabin = Some(cabin);
    }
}
impl Sim {
    /// How hard air rushes by somebody.
    pub fn draft(&self) -> f32 {
        self.cabin.as_ref().map_or(0., |c| c.pull(&self.hatches, self.pos).length())
    }
}
impl Cabin {
    /// Announce the worst pod that just started leaking faster, or one that
    /// has stopped.
    fn news(&mut self, ship: &crate::ship::Ship) -> Option<String> {
        let mut worst = None;
        let mut sealed = None;
        for pod in 0..self.told.len() {
            let area = self
                .holes
                .iter()
                .filter(|h| h.pod == pod)
                .map(|h| h.area)
                .sum();
            let size = self.air.settings.classify(area);
            if size > self.told[pod] && size > worst.map(|w: (Breach, usize)| w.0) {
                worst = size.map(|s| (s, pod));
            }
            if size.is_none() && self.told[pod].is_some() {
                sealed = Some(format!("SEALED   /   {}", ship.pods[pod].spec.name));
            }
            self.told[pod] = size;
        }
        worst
            .map(|(size, pod)| {
                let how = match size {
                    Breach::Small => "SMALL LEAK",
                    Breach::Medium => "LEAK",
                    Breach::Large => "LARGE BREACH",
                    Breach::Wall => "OPEN TO SPACE",
                };
                format!("{how}   /   {}", ship.pods[pod].spec.name)
            })
            .or(sealed)
    }
}
