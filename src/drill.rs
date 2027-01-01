//! The hand drill, for asteroids. It cracks the rock, metal or ice around a place into
//! clean chunks, and leaves whatever else is in there whole. Metal takes longer and ice
//! gives way at once. Scrap it hardly gets into.
use crate::{
    asteroid::{ore_of, ICE, METAL, ORES, ROCK},
    flight::Input,
    fracture::Body,
    sim::{Mode, Sim, Tool, DT},
    tune::*,
    Volume,
};
use glam::{IVec3, Vec3};
/// Steps in which cracks spread over the surface before the stone gives way.
const STEPS: f32 = 6.;
/// Radius of the hole it leaves in scrap, in cells.
const HOLE: f32 = 1.6;
/// Where the drill is held, in cells of the ship or of the one the piece is from, and
/// for how many seconds.
#[derive(Clone, Copy)]
pub struct Bite {
    ship: usize,
    body: Option<u32>,
    at: Vec3,
    /// What it is held on, and whether that can be cracked.
    of: u8,
    stone: bool,
    time: f32,
}
impl Bite {
    /// Seconds until that gives way.
    fn needs(&self) -> f32 {
        DRILL_TIME.get()
            * match ore_of(self.of) {
                Some(METAL) => DRILL_METAL.get(),
                Some(ICE) => DRILL_ICE.get(),
                _ => 1.,
            }
    }
}
/// What the drill calls it.
pub fn named(of: u8) -> &'static str {
    ore_of(of).map_or("ROCK", |k| ORES[k].name)
}
/// The middle of the chunk that belongs to a box of the grid. Every rock has the same
/// ones, so cracks meet wherever somebody drills next to an older place.
fn seed(g: IVec3, wide: f32) -> Vec3 {
    let mut h = (g.x as u32).wrapping_mul(0x8da6_b343)
        ^ (g.y as u32).wrapping_mul(0xd816_3841)
        ^ (g.z as u32).wrapping_mul(0xcb1a_b31f);
    let mut roll = || {
        h = (h ^ h >> 15).wrapping_mul(0x2c1b_3c6d);
        h ^= h >> 12;
        (h & 0xffff) as f32 / 65536.
    };
    (g.as_vec3() + Vec3::new(roll(), roll(), roll()) * 0.7 + 0.15) * wide
}
/// The cells of one material between chunks around a place, and between it and others. On
/// the surface only, those from one distance to another, or otherwise all of them.
fn cracks(get: impl Fn(IVec3) -> u8, of: u8, at: Vec3, ring: Option<(f32, f32)>) -> Vec<IVec3> {
    let (radius, wide) = (DRILL_RADIUS.get(), DRILL_CHUNK.get());
    let far = radius + wide;
    let (lo, hi) = ((at - far).floor().as_ivec3(), (at + far).ceil().as_ivec3());
    // The middles of all chunks there, and which one each cell belongs to.
    let first = (lo.as_vec3() / wide).floor().as_ivec3() - 1;
    let n = (hi.as_vec3() / wide).floor().as_ivec3() + 2 - first + 1;
    let spot = |g: IVec3| (g.x + n.x * (g.y + n.y * g.z)) as usize;
    let seeds: Vec<Vec3> = (0..n.element_product())
        .map(|k| seed(first + IVec3::new(k % n.x, k / n.x % n.y, k / n.x / n.y), wide))
        .collect();
    // Worked out once for each cell that matters.
    let size = hi - lo + 2;
    let mut known = vec![u16::MAX; size.element_product() as usize];
    let mut owner = |c: IVec3| {
        let a = c - lo;
        let slot = &mut known[(a.x + size.x * (a.y + size.y * a.z)) as usize];
        if *slot != u16::MAX {
            return *slot as usize;
        }
        let p = c.as_vec3() + 0.5;
        let g = (p / wide).floor().as_ivec3() - first;
        let around = (0..27).map(|k| spot(g + IVec3::new(k % 3, k / 3 % 3, k / 9) - 1));
        let mut best = (f32::INFINITY, 0);
        for k in around {
            let d = seeds[k].distance_squared(p);
            if d < best.0 {
                best = (d, k);
            }
        }
        *slot = best.1 as u16;
        best.1
    };
    let within = |k: usize| seeds[k].distance(at) < radius;
    let sides = IVec3::AXES.into_iter().flat_map(|a| [a, -a]);
    let mut out = Vec::new();
    for z in lo.z..=hi.z {
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let c = IVec3::new(x, y, z);
                let off = (c.as_vec3() + 0.5).distance(at);
                if off > far || ring.is_some_and(|(a, b)| off <= a || off > b) || get(c) != of {
                    continue;
                }
                if ring.is_some() && sides.clone().all(|d| get(c + d) != 0) {
                    continue;
                }
                // One layer of cells on one side of the border closes it everywhere.
                let own = owner(c);
                let next = |k: usize| k != own && (within(own) || within(k));
                let parted = || sides.clone().any(|d| !matches!(get(c + d), 0) && get(c + d) != of);
                if IVec3::AXES.into_iter().any(|d| next(owner(c + d))) || within(own) && parted() {
                    out.push(c);
                }
            }
        }
    }
    out
}
fn inside(b: &Body, c: IVec3) -> bool {
    let a = c - b.origin;
    a.cmpge(IVec3::ZERO).all() && a.cmplt(b.size).all()
}
fn cell(v: &Volume, c: IVec3) -> u8 {
    if crate::inside(c) { v.get(c) } else { 0 }
}
impl Sim {
    /// Share of the work done, the seconds left, and what is about to crack. Nothing for
    /// scrap.
    pub fn drilled(&self) -> Option<(f32, f32, Option<&'static str>)> {
        self.bite.map(|b| (b.time / b.needs(), b.needs() - b.time, b.stone.then(|| named(b.of))))
    }
    /// What the drill is held against, if it reaches anything: the hit, and the material
    /// if that is part of an asteroid.
    pub fn aimed_stone(&self) -> Option<(crate::encounter::Strike, Option<u8>)> {
        // Scrap, or the rock that somebody has built into. Nothing else gets through that.
        let dug = |h: &crate::encounter::Strike| h.body.is_none() && self.stony(h.ship) && {
            let (v, c) = (self.vessel(h.ship).map_or(&self.hull, |o| &o.hull), h.at.floor().as_ivec3());
            cell(v, c) == ROCK
        };
        let rock = || self.reach(self.pos, self.basis()[0], DRILL_REACH.get()).filter(dug);
        let hit = self.scrap_ahead(DRILL_REACH.get()).or_else(rock)?;
        let c = hit.at.floor().as_ivec3();
        let m = match hit.body.map(|id| self.debris.find(id)) {
            Some(Some(i)) => {
                let b = &self.debris.bodies[i];
                if inside(b, c) { self.debris.cell(b, c) } else { 0 }
            }
            Some(None) => 0,
            None if hit.ship == self.slot => cell(&self.hull, c),
            None => self.vessel(hit.ship).map_or(0, |o| cell(&o.hull, c)),
        };
        Some((hit, (m == ROCK || ore_of(m).is_some()).then_some(m)))
    }
    /// Hold the drill on stone until it cracks.
    pub(crate) fn step_drill(&mut self, i: Input) {
        let last = self.bite.take();
        if !i.trigger || self.mode != Mode::Suit || self.tool != Tool::Drill {
            return;
        }
        let Some((hit, of)) = self.aimed_stone() else {
            if self.remaining <= 0. {
                self.notify(format!("GET CLOSER TO THE ASTEROID   /   THE DRILL REACHES {:.1} M", DRILL_REACH.get() * 0.05));
            }
            return;
        };
        let same = |b: &Bite| {
            (b.ship, b.body, b.of) == (hit.ship, hit.body, of.unwrap_or(0)) && b.at.distance(hit.at) < DRILL_RADIUS.get() * 0.5
        };
        let new = Bite { ship: hit.ship, body: hit.body, at: hit.at, of: of.unwrap_or(0), stone: of.is_some(), time: 0. };
        let mut b = last.filter(same).unwrap_or(new);
        let needs = b.needs();
        let step = |t: f32| (t / needs * STEPS).floor() / STEPS;
        let from = step(b.time);
        // Better bits for everybody, if the ship makes them.
        b.time += DT * self.keenness();
        let to = step(b.time);
        let [d, right, up] = self.basis();
        let (s, c) = (crate::maths::sin(b.time * 40.), crate::maths::cos(b.time * 40.));
        self.sparkle(self.pos + d * (hit.range - 0.6) + (right * c + up * s) * 1.2, 0.05);
        let done = b.time >= needs;
        if !done {
            self.bite = Some(b);
        }
        if !b.stone {
            if done {
                self.chip(&hit);
                self.notify("THE DRILL IS MADE FOR ASTEROIDS   /   USE A LASER ON SCRAP");
            }
            return;
        }
        if !done && from == to {
            return;
        }
        // Ice does the rest by itself. The cracks go on for as long as the drill is held.
        if ore_of(b.of) == Some(ICE) {
            match b.body {
                Some(_) => self.jar(b.body, b.at, hit.dir, ICE_DRILL.get()),
                None => self.aboard(b.ship, |s| s.jar(None, b.at, hit.dir, ICE_DRILL.get())),
            }
            return;
        }
        let ring = (!done).then(|| (from * DRILL_RADIUS.get(), to * DRILL_RADIUS.get()));
        let n = if let Some(id) = b.body {
            let Some(k) = self.debris.find(id) else { return };
            let body = &self.debris.bodies[k];
            let get = |c: IVec3| if inside(body, c) { self.debris.cell(body, c) } else { 0 };
            let all = cracks(get, b.of, b.at, ring);
            self.debris.clear(k, &all);
            all.len()
        } else {
            self.aboard(b.ship, |s| {
                let all = cracks(|c| cell(&s.hull, c), b.of, b.at, ring);
                for c in &all {
                    s.hull.set(*c, 0);
                }
                if done && !all.is_empty() {
                    s.crack();
                }
                all.len()
            })
        };
        if n > 0 {
            self.din("crack", self.pos + d * hit.range, n as f32);
        }
        if done && n == 0 {
            self.notify("NOTHING LEFT TO CRACK HERE   /   TAKE THE PIECES");
        }
    }
    /// A small hole in scrap.
    fn chip(&mut self, hit: &crate::encounter::Strike) {
        let (a, b) = (hit.at, hit.at + hit.dir * HOLE);
        if let Some(i) = hit.body.and_then(|id| self.debris.find(id)) {
            self.debris.cut(i, a, b, HOLE);
        } else {
            self.aboard(hit.ship, |s| {
                if s.hull.cut(a, b, HOLE) > 0 {
                    s.crack();
                }
            });
        }
    }
}
