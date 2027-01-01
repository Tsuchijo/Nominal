//! What the miners' guild has for crews that have earned it: a turret and charges that crack
//! asteroids open, better bits for every drill aboard, and a collector that pulls in what
//! comes off. A module or item with `locked` in its file is not sold to anybody whom those
//! named there have not cleared for it, which a scenario does with `unlock`.
use crate::{
    arms::Charge,
    asteroid::{ore_of, GOLD, ICE, METAL, ROCK},
    haul::{pull, Load},
    modules::{Module, Stat},
    ship::Device,
    sim::{Sim, DT},
    tune::*,
};
use glam::Vec3;
/// The room of the guild on the station where a run begins.
pub const OFFICE: &str = "MINING GUILD";
/// How much harder rock and metal are to crack than ice.
const ROCKY: f32 = 1.5;
const HARD: f32 = 2.6;
/// The most pieces that a collector pulls at once, and the largest, in cells.
const HANDS: usize = 6;
const GRIT: i32 = crate::refine::INTAKE;
impl Sim {
    /// Whether the yard would sell the crew a module: anybody can have most of them.
    pub fn cleared(&self, m: Module) -> bool {
        m.locked.is_none() || self.unlocked(m.id)
    }
    pub fn unlocked(&self, id: &str) -> bool {
        self.job.as_ref().is_some_and(|j| j.unlocked.contains(id))
    }
    /// Clear the crew for a module or an item. Says so once.
    pub(crate) fn unlock(&mut self, id: &str) {
        let module = crate::modules::find(id).map(|m| (m.id, m.name, "SHIPYARD"));
        let item = || {
            let i = &crate::modules::catalog().items[crate::modules::item(id)?];
            Some((i.id.as_str(), i.name.as_str(), "SUPPLY SHOP"))
        };
        let Some((id, name, place)) = module.or_else(item) else { return };
        let new = self.job.as_mut().is_some_and(|j| j.unlocked.insert(id));
        if new {
            self.inform(&format!("{name}   /   NOW IN EVERY {place}"));
        }
    }
    /// How fast drills work with the bits that the crew's ship makes.
    pub(crate) fn keenness(&self) -> f32 {
        let ship = if self.slot == 0 { Some(&self.ship) } else { self.vessel(0).map(|o| &o.ship) };
        let all = ship.into_iter().flat_map(|s| &s.pods).filter(|p| p.connected && !p.wrecked);
        1. + all.map(|p| p.stats.get(Stat::Bits)).fold(0., f32::max) * 0.01
    }
    /// What an asteroid is made of at a place, or right behind it, in cells of this ship or of
    /// a piece. None if it is something else.
    pub(crate) fn stone_at(&self, piece: Option<u32>, at: Vec3, dir: Vec3) -> Option<u8> {
        let body = piece.and_then(|id| self.debris.find(id)).map(|i| &self.debris.bodies[i]);
        let cell = |p: Vec3| {
            let c = p.floor().as_ivec3();
            match body {
                Some(b) => self.debris.cell(b, c),
                None if crate::inside(c) => self.hull.get(c),
                None => 0,
            }
        };
        let found = (0..12).map(|k| cell(at + dir * k as f32)).find(|m| *m != 0)?;
        (found == ROCK || ore_of(found).is_some()).then_some(found)
    }
    /// Crack that from a place on. Rock and metal take more than ice.
    pub(crate) fn break_up(&mut self, piece: Option<u32>, at: Vec3, dir: Vec3, power: f32, of: u8) {
        let hard = match ore_of(of) {
            None => ROCKY,
            Some(ICE) => 1.,
            Some(_) => HARD,
        };
        self.cleave(piece, at, dir, power / hard, of);
    }
    /// A breaker turret holds its beam on a place, and drives cracks into it blow by blow.
    pub(crate) fn bore(&mut self, k: usize, muzzle: Vec3) {
        let g = &mut self.guns[k];
        let (dir, fresh, pod) = (g.ahead(), g.pulse <= 0., g.pod);
        let clear = if g.outside { 2. } else { 55. };
        g.pulse = 0.1;
        if fresh {
            g.cooldown = BREAKER_BEAT.get();
            self.count_shot();
        }
        let p = &self.ship.pods[pod];
        let (id, name, draw, crack) = (p.spec.id, p.spec.name, p.stats.get(Stat::Shot), p.stats.get(Stat::Crack));
        self.ship.set_load(Device::Beam, id, draw);
        let hit = self.reach(muzzle, dir, BREAKER_REACH.get()).filter(|h| h.ship != self.slot || h.body.is_some());
        let far = hit.map_or(BREAKER_REACH.get(), |h| h.range);
        self.scorch((muzzle, dir), far, BEAM_SCORCH.get() * 0.4 * DT);
        let (start, end) = (self.global(muzzle + dir * (far * 0.5).min(clear)), self.global(muzzle + dir * far));
        let by = self.gun_id(k);
        self.flash(by, start, end, 0.016, 0.07);
        let Some(hit) = hit else {
            return self.notify(format!("{name}   /   NOTHING WITHIN {:.0} M", BREAKER_REACH.get() * 0.05));
        };
        self.burst("cut", by, end, -(self.flight.attitude * dir), Vec3::ZERO, 1.);
        if self.guns[k].cooldown > 0. {
            return;
        }
        self.guns[k].cooldown = BREAKER_BEAT.get();
        let power = BREAKER_POWER.get() * crack;
        let bite = |s: &mut Self| {
            let of = s.stone_at(hit.body, hit.at, hit.dir);
            match of {
                Some(of) => s.break_up(hit.body, hit.at, hit.dir, power, of),
                None if hit.body.is_some() => {}
                // Not made for hulls, but nobody wants to be hit by it.
                None => {
                    s.gouge(hit.at, hit.at + hit.dir * 3., 2.);
                    s.crack();
                }
            }
            of.is_some()
        };
        let broke = match hit.body {
            Some(_) => bite(self),
            None => self.aboard(hit.ship, bite),
        };
        self.notify(format!("{name}   /   {}", if broke { "CRACKING IT" } else { "MADE FOR ASTEROIDS" }));
    }
    /// A charge for asteroids goes off against this one, or against the wall of a ship.
    pub(crate) fn blast_rock(&mut self, c: Charge) {
        let round = BLAST_HOLE.get();
        let of = self.stone_at(None, c.at, c.dir);
        let end = c.at + c.dir * round * 0.5;
        self.gouge(c.at, end, if of.is_some() { round } else { round * 0.6 });
        self.crack();
        // The cracks begin around the hole.
        if let Some(of) = of {
            self.break_up(None, end, c.dir, BLAST_POWER.get(), of);
        }
        let at = self.global(c.at);
        let dir = self.flight.attitude * -c.dir;
        self.burst("blast", "CHARGE", at, dir, self.drift(at), 1.4);
        self.concuss(c.at - c.dir * 4., CHARGE_SHOCK_REACH.get() * 1.6, CHARGE_SHOCK.get(), "A BLASTING CHARGE");
        self.blow(at, BLAST_PUSH.get(), 40.);
    }
    /// Pull loose ore toward every collector, and pass what gets there on to the compactor
    /// or the refinery.
    pub(crate) fn step_collect(&mut self) {
        let works = |p: &&crate::ship::Pod| p.connected && !p.wrecked && p.stats.get(Stat::Pull) > 0.;
        let mouths: Vec<(Vec3, Vec3, f32)> = match self.derelict || self.at_station() {
            true => Vec::new(),
            false => self.ship.pods.iter().filter(works).map(|p| (p.center, p.normal.as_vec3(), p.stats.get(Stat::Pull))).collect(),
        };
        if mouths.is_empty() {
            return;
        }
        let busy = self.pieces_held();
        for (cell, out, reach) in mouths {
            let mouth = self.global(cell + out * 14.);
            let out = self.flight.attitude * out;
            let (pressed, bin) = self.hoppers();
            let (iced, icebox) = self.icebox();
            // Where a piece would go: 1 for the refinery and 0 for the compactor.
            let goes = |b: &crate::fracture::Body| {
                let w = b.worth.as_ref()?;
                if b.size.max_element() > GRIT || w.metals[GOLD] > 0. || w.metals[ICE] + w.metals[METAL] <= 0. || w.finds() {
                    return None;
                }
                match w.metals[ICE] > 0. && iced + w.metals[ICE] <= icebox {
                    true => Some(1),
                    false => (pressed + w.tonnes <= bin).then_some(0),
                }
            };
            let all = self.debris.bodies.iter().filter(|b| b.rest.is_none() && !b.drone && !busy.contains(&b.id));
            let mut near: Vec<(f32, u32, usize)> = all
                .filter_map(|b| {
                    let off = b.pos - mouth;
                    let far = off.length();
                    (far < reach && off.dot(out) > far * 0.15 - 0.5).then_some((far, b.id, goes(b)?))
                })
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            near.truncate(HANDS);
            let mut took = false;
            for (far, id, to) in near {
                let i = self.debris.find(id).expect("one of them");
                let b = &self.debris.bodies[i];
                // One at a time, or there could be too much of it.
                if far < 0.7 + b.radius() && !took {
                    took = true;
                    let (at, drift) = (b.pos, b.velocity);
                    let w = self.debris.remove(i).worth.unwrap_or_default();
                    self.burst("crack", if to == 1 { "ICE" } else { "ROCK" }, at, out, drift, 1.);
                    self.din_at("press", at, 1.);
                    match to {
                        1 => self.press.ice += w.metals[ICE],
                        _ => self.crush(w),
                    }
                    continue;
                }
                let lead = (self.drift(b.pos), self.flight.omega);
                let (kick, twist) = pull(&Load::from(b), (mouth, b.rotation), lead, (COLLECT_FORCE.get(), 0.5));
                self.debris.bodies[i].push(kick, twist);
            }
        }
    }
}
