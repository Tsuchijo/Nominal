//! Emergency life support: a box that is worn on the back and fitted to a power
//! port. It keeps up the air of its room, and of others through open doors, from a
//! tank of its own. The tank can be swapped. Once fitted it is made of hull cells,
//! so it can be shot to pieces like anything else. The fire suppression unit is another
//! such box, which sprays foam on every fire that it can get at.
use crate::{
    breach::Cabin,
    items::Item,
    pack::Pack,
    sim::{Mode, Sim, DT},
};
use glam::{IVec3, Vec3};
/// Seconds that a full tank lasts for one room. Several rooms share it.
pub const TANK: f32 = 600.;
/// Seconds of spraying on one fire that the other kind holds, and how much of a full
/// fire it puts out in each.
pub const FOAM: f32 = 60.;
const QUENCH: f32 = 0.6;
/// How far that sprays, in cells: a dome over the wall that it is on.
const SPRAY: f32 = 200.;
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
    /// Which item it is.
    pub kind: usize,
    /// Pod of the power port it is on.
    pub port: usize,
    /// Seconds for one room left in the tank.
    pub left: f32,
    /// Rooms it was filling in the last tick, or fires that it was spraying.
    pub rooms: usize,
    /// Whether there is power, and something in the tank.
    pub ready: bool,
}
impl Unit {
    fn spec(&self) -> &'static crate::modules::ItemSpec {
        &crate::modules::catalog().items[self.kind]
    }
    /// Whether it makes air. The others put out fires.
    pub fn breather(&self) -> bool {
        self.spec().breather
    }
    pub fn full(&self) -> f32 {
        crate::pack::full(self.spec()).unwrap_or(0) as f32
    }
    /// Whether an item refills it.
    pub(crate) fn takes(&self, i: &crate::modules::ItemSpec) -> bool {
        if self.breather() { i.tank } else { i.foam && self.left < self.full() - 1. }
    }
}
/// Across, up and away from the wall. Seen from the front.
fn look(x: i32, y: i32, z: i32, ready: bool, kind: usize) -> u8 {
    let (a, b) = (x.abs(), y.abs());
    if crate::modules::catalog().items[kind].quencher {
        return quencher(x, y, z, ready, crate::press::PAINT + kind as u8);
    }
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
/// A red tank across the bottom, a panel with a lamp, and a nozzle on a dome on top of that.
fn quencher(x: i32, y: i32, z: i32, ready: bool, red: u8) -> u8 {
    let (a, b) = (x.abs(), y.abs());
    let edge = a == 5 || b == 6;
    match z {
        0..=1 => if edge { 3 } else { 1 },
        // The tank, with rounded edges and two straps.
        2..=5 if (-5..=0).contains(&y) => match () {
            _ if z == 5 && (y == -5 || y == 0) => 0,
            _ if a == 5 && (z == 5 || y == -5 || y == 0) => 0,
            _ if a == 3 => 4,
            _ if y == -2 || y == -3 => if a < 3 && z == 5 { 1 } else { red },
            _ => red,
        },
        2 if edge => 3,
        2 if y > 0 => if (-4..=-3).contains(&x) && (3..=4).contains(&y) { if ready { 11 } else { crate::beacon::LAMP } } else { 4 },
        // The nozzle.
        3 if (x - 1).abs() <= 2 && (2..=5).contains(&y) => 3,
        4..=5 if (0..=1).contains(&x) && (3..=4).contains(&y) => if z == 5 { 5 } else { 3 },
        _ => 0,
    }
}
impl Sim {
    /// Where it sprays from.
    pub fn nozzle(&self, u: &Unit) -> Vec3 {
        let p = &self.ship.pods[u.port];
        p.center + p.normal.as_vec3() * (DEPTH as f32 + 2.)
    }
    /// Whether the spray gets to a place. Without weight it flies straight on, as strong
    /// far away as close by, but only in front of the wall and past nothing that is solid.
    /// So the port has to be in a good spot.
    fn dome(&self, port: usize, at: Vec3) -> bool {
        let p = &self.ship.pods[port];
        let out = p.normal.as_vec3();
        let from = p.center + out * (DEPTH as f32 + 2.);
        let to = at - from;
        let far = to.length();
        if far > SPRAY || to.dot(out) < -(DEPTH as f32 + 2.) {
            return false;
        }
        // Flames lick at a surface, so the last bit does not count.
        let solid = |n: &i32| self.hull.get((from + to * (*n as f32 / far)).floor().as_ivec3()) != 0;
        (0..(far - 5.) as i32).filter(solid).count() <= 1
    }
    /// The fires that one is spraying.
    pub fn sprayed(&self, u: &Unit) -> Vec<Vec3> {
        if u.breather() || u.rooms == 0 {
            return Vec::new();
        }
        self.fires.iter().map(|f| f.pos).filter(|at| self.dome(u.port, *at)).collect()
    }
    /// How much of its room a fire suppression unit on this port gets at, from 0 to 1.
    pub fn coverage(&self, port: usize) -> f32 {
        const STEP: i32 = 9;
        let (Some(host), Some(cabin)) = (self.ship.pods[port].host, &self.cabin) else {
            return 0.;
        };
        let mid = self.ship.pods[host].center;
        let n = 126 / STEP;
        let (mut all, mut wet) = (0, 0);
        for k in 0..(2 * n + 1).pow(3) {
            let w = 2 * n + 1;
            let at = mid + (IVec3::new(k % w, k / w % w, k / w / w) - n).as_vec3() * STEP as f32;
            if cabin.at(at) == Some(host) && self.hull.get(at.floor().as_ivec3()) == 0 {
                all += 1;
                wet += self.dome(port, at) as i32;
            }
        }
        wet as f32 / all.max(1) as f32
    }
    /// Cells of a unit on this port, and what they are made of.
    fn unit_cells(&self, port: usize, ready: bool, kind: usize) -> Vec<(IVec3, u8)> {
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
                    let m = look(x, y, z, ready, kind);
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
        let on = |u: &Unit| self.unit_cells(u.port, true, u.kind).iter().any(|p| p.0 == c);
        self.units.iter().position(on)
    }
    /// Port ahead that a unit could go on.
    pub fn free_socket(&self) -> Option<usize> {
        let port = self.aimed_socket()?;
        self.units.iter().all(|u| u.port != port).then_some(port)
    }
    /// The corners of the space that a unit on a port takes up, if that is free.
    pub(crate) fn unit_space(&self, port: usize) -> Option<(Vec3, Vec3)> {
        // They are all of the same size.
        let kind = crate::modules::catalog().items.iter().position(|i| i.breather)?;
        let cells = self.unit_cells(port, true, kind);
        if cells.iter().any(|(c, _)| self.hull.get(*c) != 0) {
            return None;
        }
        let lo = cells.iter().map(|c| c.0).reduce(IVec3::min)?;
        let hi = cells.iter().map(|c| c.0).reduce(IVec3::max)?;
        Some((lo.as_vec3(), (hi + 1).as_vec3()))
    }
    /// Hang a unit on a port. False if something is in the way.
    pub fn fit_unit(&mut self, port: usize, kind: usize, left: f32) -> bool {
        let ready = left > 0. && self.socket_live(port);
        let cells = self.unit_cells(port, ready, kind);
        // What hangs next to it only counts as wide as it looks.
        let taken = |c: IVec3| {
            let p = c.as_vec3() + 0.5;
            let thing = |i: &Item| (p - i.pos).abs().max_element() < if i.slot.is_some() { i.girth().min(i.half()) } else { i.half() + 0.5 };
            self.crowd().any(|b| p.distance(b) < crate::sim::RADIUS + 1.) || self.items.iter().any(thing)
        };
        if cells.is_empty() || cells.iter().any(|(c, _)| self.hull.get(*c) != 0 || taken(*c)) {
            self.notify("NOT ENOUGH ROOM AROUND THE PORT");
            return false;
        }
        for (c, m) in cells {
            self.hull.set(c, m);
        }
        self.units.push(Unit {
            kind,
            port,
            left,
            rooms: 0,
            ready,
        });
        self.survey();
        let name = &crate::modules::catalog().items[kind].name;
        self.notify(match () {
            _ if ready => format!("{name} RUNNING"),
            _ if left > 0. => format!("{name} FITTED   /   NO POWER HERE"),
            _ => format!("{name} FITTED   /   THE TANK IS EMPTY"),
        });
        true
    }
    /// Take one off the wall, onto the back or into the hands.
    pub(crate) fn take_unit(&mut self, u: usize) {
        let unit = self.units.remove(u);
        let kind = unit.kind;
        for (c, _) in self.unit_cells(unit.port, true, kind) {
            self.hull.set(c, 0);
        }
        self.survey();
        let left = unit.left.max(0.) as u32;
        if self.back.is_none() {
            self.back = Some(Pack { kind, left });
            self.notify(format!("{} ON YOUR BACK", unit.spec().name));
        } else {
            let mut item = Item::new(kind, self.pos + self.basis()[0] * 18.);
            item.fill = Some(left);
            self.items.push(item);
            self.carry = Some(self.items.len() - 1);
        }
    }
    /// Swap the tank of a unit for the one in hand, item `i`.
    pub(crate) fn swap_tank(&mut self, u: usize, i: usize) {
        if !self.units[u].breather() {
            let item = self.remove_item(i);
            let part = item.fill.map_or(1., |n| n as f32 / crate::foam::FULL as f32);
            let unit = &mut self.units[u];
            unit.left = (unit.left + part * unit.full()).min(unit.full());
            return self.notify("REFILLED WITH FOAM");
        }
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
            let cells = self.unit_cells(u.port, u.ready, u.kind);
            let whole = cells
                .iter()
                .filter(|(c, m)| self.hull.get(*c) == *m)
                .count();
            if (whole as f32) < cells.len() as f32 * SOUND {
                self.announce(format!("{} DESTROYED", u.spec().name));
                return false;
            }
            let ready = u.left > 0. && self.socket_live(u.port);
            if ready != u.ready {
                // Its lamp shows it.
                let next = self.unit_cells(u.port, ready, u.kind);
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
            if !u.breather() {
                self.quench(u);
                return true;
            }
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
    /// Spray the fires that it gets at.
    fn quench(&mut self, u: &mut Unit) {
        let before = self.fires.len();
        for k in 0..before {
            if self.dome(u.port, self.fires[k].pos) {
                self.fires[k].size -= QUENCH * DT;
                u.rooms += 1;
            }
        }
        if u.rooms == 0 {
            return;
        }
        self.fires.retain(|f| f.size > 0.);
        if before > 0 && self.fires.is_empty() {
            self.announce("THE FIRE IS OUT");
        }
        u.left = (u.left - DT * u.rooms as f32).max(0.);
        if u.left <= 0. {
            self.announce("FIRE SUPPRESSION   /   OUT OF FOAM");
        }
    }
}
