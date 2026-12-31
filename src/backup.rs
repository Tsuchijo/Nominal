//! Emergency life support: a box that is worn on the back and fitted to a power
//! port. It keeps up the air of its room, and of others through open doors, from a
//! tank of its own. The tank can be swapped. Once fitted it is made of hull cells,
//! so it can be shot to pieces like anything else.
use crate::{
    breach::Cabin,
    items::Item,
    pack::Pack,
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Vec3};
/// Seconds that a full tank lasts for one room. Several rooms share it.
pub const TANK: f32 = 600.;
/// Its output compared with a life support plant.
const OUTPUT: f32 = 0.5;
/// Half its width and height, and its depth, in cells.
const HALF: (i32, i32) = (5, 6);
const DEPTH: i32 = 6;
/// Share of its cells it takes to run.
const SOUND: f32 = 0.7;
const REACH: f32 = 60.;
/// One that hangs on a wall.
#[derive(Clone, Debug)]
pub struct Unit {
    /// Pod of the power port it is on.
    pub port: usize,
    /// Seconds for one room left in the tank.
    pub left: f32,
    /// Rooms it was filling in the last tick.
    pub rooms: usize,
    /// Whether there is power, and something in the tank.
    pub ready: bool,
}
/// Across, up and away from the wall. Seen from the front.
fn look(x: i32, y: i32, z: i32, ready: bool) -> u8 {
    let (a, b) = (x.abs(), y.abs());
    if (1..=4).contains(&x) && z >= 2 {
        // The tank, with rounded edges.
        let round = (x == 1 || x == 4) && z == DEPTH - 1;
        return match b {
            _ if round => 0,
            6 => 4,
            5 => 3,
            1 => 1,
            _ => 5,
        };
    }
    match z {
        0..=2 => match (a, b) {
            (5, _) | (_, 6) => 3,
            _ => 1,
        },
        3 if (-4..=-1).contains(&x) && b < 6 => match y {
            3..=4 if ready => 11,
            3..=4 => crate::beacon::LAMP,
            -4..=1 if y % 2 == 0 => 4,
            _ => 2,
        },
        _ => 0,
    }
}
impl Sim {
    /// Cells of a unit on this port, and what they are made of.
    fn unit_cells(&self, port: usize, ready: bool) -> Vec<(IVec3, u8)> {
        let p = &self.ship.pods[port];
        let Some((lo, hi)) = p.bounds else {
            return Vec::new();
        };
        let out = p.normal;
        let up = if out.y == 0 { IVec3::Y } else { IVec3::NEG_Z };
        let side = up.cross(out);
        let foot = (lo + hi) / 2 + out * ((hi - lo).dot(out.abs()) / 2 + 1);
        let mut cells = Vec::new();
        for z in 0..DEPTH {
            for y in -HALF.1..=HALF.1 {
                for x in -HALF.0..=HALF.0 {
                    let m = look(x, y, z, ready);
                    if m != 0 {
                        cells.push((foot + side * x + up * y + out * z, m));
                    }
                }
            }
        }
        cells
    }
    /// Unit under the crosshair, within reach.
    pub fn aimed_unit(&self) -> Option<usize> {
        if self.units.is_empty() || self.mode != Mode::Suit {
            return None;
        }
        let d = self.basis()[0];
        let hit = self.hull.pick(self.pos, d)?;
        if self.pos.distance(hit) > REACH {
            return None;
        }
        let c = (hit + d * 0.05).floor().as_ivec3();
        let on = |u: &Unit| self.unit_cells(u.port, true).iter().any(|p| p.0 == c);
        self.units.iter().position(on)
    }
    /// Port ahead that a unit could go on.
    pub fn free_socket(&self) -> Option<usize> {
        let port = self.aimed_socket()?;
        self.units.iter().all(|u| u.port != port).then_some(port)
    }
    /// The corners of the space that a unit on a port takes up, if that is free.
    pub(crate) fn unit_space(&self, port: usize) -> Option<(Vec3, Vec3)> {
        let cells = self.unit_cells(port, true);
        if cells.iter().any(|(c, _)| self.hull.get(*c) != 0) {
            return None;
        }
        let lo = cells.iter().map(|c| c.0).reduce(IVec3::min)?;
        let hi = cells.iter().map(|c| c.0).reduce(IVec3::max)?;
        Some((lo.as_vec3(), (hi + 1).as_vec3()))
    }
    /// Hang a unit on a port. False if something is in the way.
    pub fn fit_unit(&mut self, port: usize, left: f32) -> bool {
        let ready = left > 0. && self.socket_live(port);
        let cells = self.unit_cells(port, ready);
        if cells.is_empty()
            || cells
                .iter()
                .any(|(c, _)| self.hull.get(*c) != 0 || self.occupied(*c))
        {
            self.notify("NOT ENOUGH ROOM AROUND THE PORT");
            return false;
        }
        for (c, m) in cells {
            self.hull.set(c, m);
        }
        self.units.push(Unit {
            port,
            left,
            rooms: 0,
            ready,
        });
        self.survey();
        self.notify(if ready {
            "EMERGENCY LIFE SUPPORT RUNNING"
        } else if left > 0. {
            "EMERGENCY LIFE SUPPORT FITTED   /   NO POWER HERE"
        } else {
            "EMERGENCY LIFE SUPPORT FITTED   /   THE TANK IS EMPTY"
        });
        true
    }
    /// Take one off the wall, onto the back or into the hands.
    pub(crate) fn take_unit(&mut self, u: usize) {
        let Some(kind) = crate::modules::catalog()
            .items
            .iter()
            .position(|i| i.breather)
        else {
            return;
        };
        let unit = self.units.remove(u);
        for (c, _) in self.unit_cells(unit.port, true) {
            self.hull.set(c, 0);
        }
        self.survey();
        let left = unit.left.max(0.) as u32;
        if self.back.is_none() {
            self.back = Some(Pack { kind, left });
            self.notify("EMERGENCY LIFE SUPPORT ON YOUR BACK");
        } else {
            let mut item = Item::new(kind, self.pos + self.basis()[0] * 18.);
            item.fill = Some(left);
            self.items.push(item);
            self.carry = Some(self.items.len() - 1);
        }
    }
    /// Swap the tank of a unit for the one in hand, item `i`.
    pub(crate) fn swap_tank(&mut self, u: usize, i: usize) {
        let full = TANK as u32;
        let old = self.units[u].left.max(0.) as u32;
        self.units[u].left = self.items[i].fill.unwrap_or(full) as f32;
        if old == 0 {
            self.remove_item(i);
        } else {
            self.items[i].fill = Some(old);
            self.carry = Some(i);
        }
        self.notify("TANK REPLACED");
    }
    /// One tick of every unit aboard, after the plants have had their turn.
    pub(crate) fn step_units(&mut self, cabin: &mut Cabin) {
        cabin.backup.fill(false);
        let mut units = std::mem::take(&mut self.units);
        units.retain_mut(|u| {
            let cells = self.unit_cells(u.port, u.ready);
            let whole = cells
                .iter()
                .filter(|(c, m)| self.hull.get(*c) == *m)
                .count();
            if (whole as f32) < cells.len() as f32 * SOUND {
                self.announce("EMERGENCY LIFE SUPPORT DESTROYED");
                return false;
            }
            let ready = u.left > 0. && self.socket_live(u.port);
            if ready != u.ready {
                // Its lamp shows it.
                let next = self.unit_cells(u.port, ready);
                for ((c, old), (_, new)) in cells.into_iter().zip(next) {
                    if old != new && self.hull.get(c) == old {
                        self.hull.set(c, new);
                    }
                }
                u.ready = ready;
            }
            u.rooms = 0;
            let Some(room) = self.ship.pods[u.port].host.filter(|_| ready) else {
                return true;
            };
            let full = cabin.air.settings.full;
            // Rooms that a plant looks after do not need it.
            let alone = |i: &usize| !(cabin.fed[*i] && cabin.valves[*i]);
            let rooms: Vec<usize> = cabin.reach(room).into_iter().filter(alone).collect();
            for &i in &rooms {
                cabin.backup[i] = true;
            }
            let short = |i: &usize| cabin.air.pressure(*i) < full * 0.9995;
            let short: Vec<usize> = rooms.into_iter().filter(short).collect();
            cabin
                .air
                .fill(DT * OUTPUT, &short, &vec![false; short.len()]);
            u.rooms = short.len();
            u.left = (u.left - DT * u.rooms as f32).max(0.);
            if u.left <= 0. {
                self.announce("EMERGENCY LIFE SUPPORT   /   TANK EMPTY");
            }
            true
        });
        self.units = units;
    }
}
