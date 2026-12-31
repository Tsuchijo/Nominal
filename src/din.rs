//! What there is to hear where something breaks, bumps or gives way. As with burst.rs,
//! the rules only say what it was, where, and how hard. sounds.toml says what that sounds
//! like, and the window plays it, so nothing here changes anything in the game.
//!
//! What goes on for a while, such as an engine or a leak, is not in here. The window looks
//! at the ship for that.
use crate::{
    breach::Cabin,
    sim::{Mode, Sim, Tool},
};
use glam::Vec3;
use std::collections::VecDeque;
#[derive(Clone, Copy, Debug)]
pub struct Din {
    pub what: &'static str,
    /// The ship that it happened to, by number.
    pub slot: usize,
    /// In space, in metres.
    pub at: Vec3,
    /// Cells that went, metres per second or tonne metres per second: whatever measures
    /// this sort of thing.
    pub size: f32,
    /// A number that only goes up.
    pub number: u32,
}
/// The last few. The window has long heard those before.
const KEPT: usize = 256;
#[derive(Default)]
pub struct Dins {
    pub all: VecDeque<Din>,
    count: u32,
}
/// How air gets from one room to another, for whoever listens there.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    /// Metres through open doors, and the last of those doors, in cells.
    pub far: f32,
    pub door: Option<Vec3>,
}
impl Sim {
    /// Something to hear at a cell of this ship.
    pub(crate) fn din(&mut self, what: &'static str, cell: Vec3, size: f32) {
        let at = self.global(cell);
        self.din_at(what, at, size);
    }
    /// The same at a place in space.
    pub(crate) fn din_at(&mut self, what: &'static str, at: Vec3, size: f32) {
        let slot = self.slot;
        let d = &mut self.ordnance.dins;
        d.count = d.count.wrapping_add(1);
        if d.all.len() == KEPT {
            d.all.pop_front();
        }
        d.all.push_back(Din { what, slot, at, size, number: d.count });
    }
    /// How much air there is at a place in the ship in front, as a share of what is usual
    /// aboard. Anything within `reach` cells counts, since most sounds come from a wall.
    pub fn air_near(&self, p: Vec3, reach: f32) -> f32 {
        let Some(c) = &self.cabin else {
            // The stock ship has no air model. Indoors is good enough.
            let inside = |p| crate::sim::bay(&self.ship, self.design.is_some(), p).is_some();
            return (self.design.is_none() && inside(p)) as u8 as f32;
        };
        let full = c.air.settings.full;
        let around = glam::IVec3::AXES.into_iter().flat_map(|a| [a.as_vec3(), -a.as_vec3()]);
        std::iter::once(Vec3::ZERO)
            .chain(around.filter(|_| reach > 0.))
            .map(|d| self.pressure_at(c, p + d * reach) / full)
            .fold(0., f32::max)
            .min(1.2)
    }
    /// The way that sound takes through the air from the room of somebody at `p` to every
    /// other. None for those behind a shut door.
    pub fn air_ways(&self, p: Vec3) -> Vec<Option<Way>> {
        let n = self.ship.pods.len();
        let mut ways = vec![None; n];
        let Some(c) = &self.cabin else {
            return vec![Some(Way { far: 0., door: None }); n];
        };
        let Some(home) = c.at(p) else { return ways };
        ways[home] = Some(Way { far: 0., door: None });
        // Where the sound of each room comes from, on the way back to the listener.
        let mut from = vec![p; n];
        let mut open = vec![home];
        while let Some(k) = (0..open.len()).min_by(|a, b| {
            let far = |k: &usize| ways[open[*k]].map_or(f32::MAX, |w| w.far);
            far(a).total_cmp(&far(b))
        }) {
            let i = open.swap_remove(k);
            let here = ways[i].expect("been there");
            for (h, to, _) in c.ways(i) {
                let hatch = &self.hatches[h];
                let Some(to) = to.filter(|_| !hatch.shut_now()) else { continue };
                let at = hatch.center.as_vec3() + 0.5;
                let far = here.far + from[i].distance(at) * 0.05;
                if ways[to].is_none_or(|w| w.far > far + 1e-3) {
                    ways[to] = Some(Way { far, door: Some(at) });
                    from[to] = at;
                    open.push(to);
                }
            }
        }
        ways
    }
    /// Ships that touch the one in front, or are clamped to it, so that a knock on one is
    /// felt in the other.
    pub fn joined(&self) -> Vec<usize> {
        let mut all: Vec<usize> = self
            .touch
            .iter()
            .filter_map(|(p, ..)| match *p {
                (a, b) if a == self.slot => Some(b),
                (a, b) if b == self.slot => Some(a),
                _ => None,
            })
            .collect();
        if self.at_station() && self.slot < 2 && self.job.as_ref().is_some_and(|j| j.dock == crate::station::Dock::Held) {
            all.push(1 - self.slot);
        }
        all.sort();
        all.dedup();
        all
    }
    /// Whether whoever looks has hold of the ship, so that it shakes them as well: in a
    /// seat, on their feet, or with a hand on a wall.
    pub fn in_touch(&self) -> bool {
        let busy = self.crew.changing.is_some() || self.crew.sealing.is_some();
        self.mode != Mode::Suit || self.footing.grounded || self.gripping() || busy
    }
    /// The tool that is in use right now.
    pub fn at_work(&self) -> Option<Tool> {
        (self.mode == Mode::Suit && self.input.trigger && self.tool != Tool::Hands).then_some(self.tool)
    }
    /// Whether they push themselves along without a floor underfoot, or without a hold.
    pub fn drifting(&self) -> bool {
        let i = &self.input;
        self.mode == Mode::Suit && !self.footing.grounded && !i.brake && (i.axes != Vec3::ZERO || i.roll != 0.)
    }
    /// What the pressure switch of each room does, by pod.
    pub fn pumps(&self) -> Vec<(usize, crate::airlock::Phase)> {
        let Some(c) = &self.cabin else { return Vec::new() };
        (0..self.ship.pods.len()).filter_map(|i| Some((i, c.phase(i)?))).collect()
    }
}
impl Cabin {
    /// Whether life support blows air into a room.
    pub fn aired(&self, pod: usize) -> bool {
        self.fed.get(pod) == Some(&true) && self.valves.get(pod) == Some(&true) && !self.held(pod)
    }
    /// Whether a room has a whole pipe to a plant.
    pub fn fed_from(&self, pod: usize) -> bool {
        self.piped.iter().any(|p| p.get(pod) == Some(&true))
    }
    /// Rooms that are being emptied into space on purpose.
    pub fn vented(&self) -> impl Iterator<Item = usize> + '_ {
        let left = |i: &usize| self.dump[*i] && self.air.pressure(*i) > 1e-3;
        (0..self.dump.len()).filter(left)
    }
}
