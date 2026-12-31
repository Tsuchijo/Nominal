//! The flaps behind the docks of repair bots. Where a dock stands on an outside wall, each
//! bay has one at its back and one on the outside of the hull. A bot fills the way through
//! the wall like a cork, so no air gets lost, and no airlock is kept busy. The wall
//! between the two flaps stays as it is.
use crate::{bots::Task, hatch, index, sim::Sim};
use glam::{IVec3, Vec3};
/// Rows of a flap, the lowest first.
const TALL: i32 = 13;
/// Cells to each side of the middle, and rows below it.
const HALF: i32 = 4;
const LOW: i32 = 8;
/// The thickest wall that they go through.
const DEEP: i32 = 24;
struct Cell {
    at: IVec3,
    row: i32,
    design: u8,
    actual: u8,
}
#[derive(Default)]
struct Flap {
    cells: Vec<Cell>,
    /// How many rows are rolled up.
    open: i32,
    /// Seconds until it goes down, for what a bot drags behind it.
    hold: f32,
}
/// The way from a bay through the wall.
pub(crate) struct Chute {
    home: usize,
    bay: usize,
    /// Middle of the bay, and the way outside.
    pub at: Vec3,
    pub out: Vec3,
    /// How far it is to the surface of the hull.
    pub exit: f32,
    flaps: [Flap; 2],
}
impl Chute {
    /// Where a bot is once it is clear of the hull.
    pub fn mouth(&self) -> Vec3 {
        self.at + self.out * (self.exit + 6.)
    }
    /// In the room, in front of the bay.
    pub fn front(&self) -> Vec3 {
        self.at - self.out * 16.
    }
    /// How far through it a place is, if it is in line with it.
    pub fn along(&self, p: Vec3) -> Option<f32> {
        let d = (p - self.at).dot(self.out);
        let off = (p - self.at).reject_from(self.out).length();
        (off < 3. && d > -17. && d < self.exit + 7.).then_some(d)
    }
    /// Whether the flap at the back of the bay is up, and the one outside.
    pub fn up(&self) -> (bool, bool) {
        (self.flaps[0].open == TALL, self.flaps[1].open == TALL)
    }
}
impl Flap {
    fn step(&mut self, up: bool, sim: &mut Sim) {
        let goal = if up { TALL } else { 0 };
        if self.open == goal {
            return;
        }
        let row = if up { self.open } else { self.open - 1 };
        for c in self.cells.iter_mut().filter(|c| c.row == row) {
            if up {
                c.actual = sim.hull.get(c.at);
                sim.hull.set(c.at, 0);
                sim.blueprint[index(c.at)] = 0;
            } else {
                if sim.hull.get(c.at) == 0 {
                    sim.hull.set(c.at, c.actual);
                }
                sim.blueprint[index(c.at)] = c.design;
            }
        }
        self.open += (goal - self.open).signum();
    }
}
impl Sim {
    pub(crate) fn chute(&self, home: usize, bay: usize) -> Option<&Chute> {
        self.bots.chutes.iter().find(|c| c.home == home && c.bay == bay)
    }
    /// The same, if nothing is in the way outside.
    pub(crate) fn clear_chute(&self, home: usize, bay: usize) -> Option<&Chute> {
        self.chute(home, bay).filter(|c| !self.hull.solid_at(c.mouth(), 4.))
    }
    /// Look for the way through the wall behind a bay, and put flaps on it.
    pub(crate) fn fit_chute(&mut self, home: usize, bay: usize) {
        let Some((at, into)) = self.bot_bay(home, bay) else { return };
        let out = -into.round();
        if out.y != 0. || self.cabin.is_none() {
            return;
        }
        let side = out.cross(Vec3::Y);
        let cell = |x: i32, row: i32, d: i32| (at + side * x as f32 + Vec3::Y * (row - LOW) as f32 + out * d as f32).floor().as_ivec3();
        let solid = |c: IVec3| crate::inside(c) && self.hull.get(c) != 0;
        // The surface of the hull, over all of the flap and its frame.
        let mut faces = Vec::new();
        for row in -1..=TALL {
            for x in -HALF - 1..=HALF + 1 {
                let Some(face) = (5..DEEP + 10).rev().find(|d| solid(cell(x, row, *d))) else { return };
                faces.push((x, row, face));
            }
        }
        // All of it is as far out as the highest pipe there, in a housing of its own.
        let top = faces.iter().map(|f| f.2).max().unwrap();
        let exit = top + 1;
        // Nothing but space behind it, and no other room.
        let beyond = at + out * (exit as f32 + 8.);
        if exit > DEEP || self.ship.tile_pod(beyond).is_some() || self.hull.pick_within(beyond, out, 40.).is_some() {
            return;
        }
        // Wires stay where they are.
        let free = |c: IVec3| !matches!(self.hull.get(c), 0 | 9 | 13 | hatch::GLASS);
        let mut flaps = [Flap::default(), Flap::default()];
        let mut paint = Vec::new();
        for (x, row, face) in faces {
            let edge = x.abs() > HALF || row < 0 || row == TALL;
            let filler = (face + 1..top).map(|d| (cell(x, row, d), 3));
            let shell = cell(x, row, top);
            let bare = |c: IVec3| matches!(self.hull.get(c), 9 | 13);
            paint.extend(filler.filter(|f| !bare(f.0)));
            if edge {
                paint.extend((!bare(shell)).then_some((shell, 5)));
                continue;
            }
            let look = if row == TALL - 3 && x.abs() <= 2 { 5 } else { 3 };
            for d in [top, top - 1] {
                let c = cell(x, row, d);
                if !bare(c) {
                    let design = if d == top { look } else { 4 };
                    paint.push((c, design));
                    flaps[1].cells.push(Cell { at: c, row, design, actual: design });
                }
            }
            if let Some(c) = (3..9).map(|d| cell(x, row, d)).find(|c| solid(*c)).filter(|c| free(*c)) {
                let design = self.hull.get(c);
                flaps[0].cells.push(Cell { at: c, row, design, actual: design });
            }
        }
        for (c, m) in paint {
            // A ship may have lost some of it already.
            self.blueprint[index(c)] = m;
            self.hull.set(c, m);
        }
        self.bots.chutes.push(Chute { home, bay, at, out, exit: exit as f32, flaps });
    }
    /// They go up for a bot that is on its way through, and down behind it.
    pub(crate) fn step_flaps(&mut self) {
        let mut all = std::mem::take(&mut self.bots.chutes);
        for c in &mut all {
            let bot = self.bots.all.iter().find(|b| b.home == c.home && b.bay == c.bay);
            let d = bot.filter(|b| b.leaving() || b.task != Task::Docked).and_then(|b| c.along(b.pos).map(|d| (d, b.leaving())));
            let (inner, outer) = d.map_or((false, false), |(d, leaving)| {
                let inner = d > 0.3 && d < 12. || leaving && d > -2. && d < 12.;
                (inner, d > c.exit - 12. && d > 0.3)
            });
            for (f, up) in c.flaps.iter_mut().zip([inner, outer]) {
                f.hold = if up { 0.7 } else { f.hold - crate::sim::DT };
                f.step(f.hold > 0., self);
            }
        }
        self.bots.chutes = all;
    }
}
