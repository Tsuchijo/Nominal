//! Runs without winit, Bevy, or a GPU. Simulation time advances only via step().
use super::{
    flight::{Flight, Input},
    index,
    ship::{Device, Role, Ship, MANIFEST},
    Volume,
};
use glam::{IVec3, Quat, Vec3};
pub const DT: f32 = 1. / 60.;
pub const MID: Vec3 = Vec3::new(96., 64., 160.);
const RADIUS: f32 = 5.2;
#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Mode {
    Suit,
    Console(Role),
}
#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Tool {
    Hands,
    Laser,
    Foam,
    Saw,
}
pub struct Sim {
    pub tool: Tool,
    pub guns: Vec<crate::gunnery::Turret>,
    /// Range targets destroyed, one bit each.
    pub hits: u32,
    /// Pod whose console is in use, while in Mode::Console.
    pub station: usize,
    /// Set for ships assembled in the yard.
    pub design: Option<crate::parts::Design>,
    /// Mass and moment of the intact ship, for scaling flight response.
    pub mass: f32,
    pub debris: crate::fracture::Debris,
    pub foam: Vec<(f32, Vec<IVec3>)>,
    pub beam: f32,
    breaker_up: bool,
    pub buffered: bool,
    pub hatches: Vec<crate::hatch::Hatch>,
    pub hull: Volume,
    blueprint: Vec<u8>,
    pub ship: Ship,
    pub flight: Flight,
    pub pos: Vec3,
    pub velocity: Vec3,
    pub head: Quat,
    pub mode: Mode,
    pub assist: bool,
    pub radius: f32,
    pub message: String,
    pub remaining: f32,
    pub timer: f32,
    pub flash: bool,
    pub help: bool,
    pub paused: bool,
}
impl Default for Sim {
    fn default() -> Self {
        Self::build(false)
    }
}
impl Sim {
    pub fn build(buffered: bool) -> Self {
        let (ship, hull) = Ship::assemble(if buffered {
            &crate::ship::BUFFERED
        } else {
            &MANIFEST
        });
        let hatches = ship
            .pods
            .iter()
            .skip(1)
            .filter(|p| p.spec.role != Role::Weapons)
            .map(|p| crate::hatch::Hatch::new(IVec3::new(96, 64, p.spec.start), 2))
            .collect();
        let mut s = Self::assemble(ship, hull, hatches);
        s.buffered = buffered;
        s
    }
    pub fn from_design(design: &crate::parts::Design) -> Self {
        let b = crate::yard::assemble(design);
        let mut s = Self::assemble(b.ship, b.hull, b.hatches);
        s.flight.pivot = b.center;
        s.pos = b.spawn;
        s.design = Some(design.clone());
        s.message = "CLICK HELM GRIP TO FLY   /   F2 RETURNS TO THE SHIPYARD".into();
        s.trim();
        s
    }
    /// A fresh copy of the current ship.
    pub fn rebuild(&self) -> Self {
        match &self.design {
            Some(d) => Self::from_design(d),
            None => Self::build(self.buffered),
        }
    }
    fn assemble(ship: Ship, mut hull: Volume, hatches: Vec<crate::hatch::Hatch>) -> Self {
        hull.dirty.clear();
        let guns = ship
            .pods
            .iter()
            .enumerate()
            .filter(|(_, p)| p.spec.role == Role::Weapons)
            .map(|(i, p)| crate::gunnery::Turret::new(i, p.mount.seat, p.mount.yaw))
            .collect();
        Self {
            guns,
            hits: 0,
            station: 0,
            design: None,
            mass: 0.,
            tool: Tool::Hands,
            debris: Default::default(),
            foam: Vec::new(),
            beam: 0.,
            breaker_up: true,
            buffered: false,
            hatches,
            blueprint: hull.cells.clone(),
            hull,
            ship,
            flight: Flight::default(),
            pos: Vec3::new(96., 66., 89.),
            velocity: Vec3::ZERO,
            head: Quat::IDENTITY,
            mode: Mode::Suit,
            assist: true,
            radius: 9.,
            message: "CLICK HELM GRIP   /   BACK UP AND TURN RIGHT FOR RAIL".into(),
            remaining: 7.,
            timer: 0.,
            flash: false,
            help: false,
            paused: false,
        }
    }
}
impl Sim {
    pub fn near_hatch(&self) -> Option<usize> {
        if self.mode != Mode::Suit {
            return None;
        }
        if self.design.is_some() {
            // Junctions have several hatches in reach. Prefer the one in view.
            let ahead = self.basis()[0];
            return (0..self.hatches.len())
                .filter_map(|i| {
                    let to = self.hatches[i].center.as_vec3() + 0.5 - self.pos;
                    (to.length() < 44.)
                        .then(|| (i, to.length() - 20. * to.normalize_or_zero().dot(ahead)))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i);
        }
        if self.bay().is_none() || self.pos.x > 136. {
            return None;
        }
        self.hatches
            .iter()
            .position(|h| (self.pos.z - h.center.z as f32).abs() < 33.)
    }
    pub fn hatch(&mut self) {
        if let Some(i) = self.near_hatch() {
            let h = &mut self.hatches[i];
            h.closing = !h.closing;
        }
    }
    pub fn basis(&self) -> [Vec3; 3] {
        [
            self.head * Vec3::NEG_Z,
            self.head * Vec3::X,
            self.head * Vec3::Y,
        ]
    }
    pub fn notify(&mut self, t: impl Into<String>) {
        self.message = t.into();
        self.remaining = 3.;
    }
    pub fn bay(&self) -> Option<usize> {
        if self.design.is_some() {
            return self.ship.tile_pod(self.pos);
        }
        if (134.0..241.).contains(&self.pos.x)
            && (119.0..182.).contains(&self.pos.z)
            && (36.0..93.).contains(&self.pos.y)
        {
            return Some(self.ship.pods.len() - 1);
        }
        if (self.pos.x - 96.).abs() > 44.
            || (self.pos.y - 64.).abs() > 38.
            || self.pos.z < 21.
            || self.pos.z >= 298.
        {
            return None;
        }
        self.ship
            .pods
            .iter()
            .position(|p| self.pos.z >= p.spec.start as f32 && self.pos.z < p.spec.end as f32)
    }
    /// Pod whose console is in use. Falls back to the first with the right role.
    pub fn active(&self) -> Option<usize> {
        let Mode::Console(role) = self.mode else {
            return None;
        };
        let pods = &self.ship.pods;
        if pods.get(self.station).is_some_and(|p| p.spec.role == role) {
            return Some(self.station);
        }
        pods.iter().position(|p| p.spec.role == role)
    }
    /// Turret under the player's control.
    pub fn gunner(&self) -> Option<usize> {
        let pod = self.active()?;
        self.guns.iter().position(|g| g.pod == pod)
    }
    /// Refit flight response to the hull that is left. Stock handling is fixed.
    fn trim(&mut self) {
        if self.design.is_none() {
            return;
        }
        // Calibrated so a compact one-engine ship handles like the stock one.
        const MOMENT: f32 = 4.0e9;
        let (mass, moment) = crate::yard::weigh(&self.hull, self.flight.pivot);
        self.mass = mass;
        self.flight.agility = (MOMENT / moment.max(1.)).sqrt().clamp(0.3, 1.8);
        self.throttle();
    }
    fn throttle(&mut self) {
        const MASS: f32 = 480_000.;
        let mut force = 0.;
        let mut boost = false;
        for c in self.ship.circuits.iter().filter(|c| c.live) {
            match c.device {
                Device::Propulsion => force += 3.6,
                Device::Boost => {
                    force += 5.4;
                    boost = true;
                }
                _ => {}
            }
        }
        let nominal = if boost { 9. } else { 3.6 };
        self.flight.thrust = (force / nominal * MASS / self.mass.max(1.)).clamp(0.1, 5.);
    }
    /// Recheck wiring and mass after the hull changes.
    fn survey(&mut self) {
        self.ship.inspect(&self.hull);
        self.ship.solve(0.);
        self.trim();
    }
    fn grab(&mut self, pod: usize, engaged: bool) {
        if let Some(l) = self.ship.pods[pod].mount.lever {
            crate::ship::lever(&mut self.hull, l, engaged);
        }
    }
    pub fn focus(&self) -> Option<Role> {
        self.facing().map(|i| self.ship.pods[i].spec.role)
    }
    fn facing(&self) -> Option<usize> {
        let hit = self.hull.pick(self.pos, self.basis()[0])?;
        if self.pos.distance(hit) > 44. {
            return None;
        }
        self.ship.pods.iter().position(|p| p.faces(hit))
    }
    pub fn use_station(&mut self) {
        if let Mode::Console(r) = self.mode {
            if matches!(r, Role::Bridge | Role::Weapons) {
                if let Some(i) = self.active() {
                    self.grab(i, false);
                }
            }
            self.mode = Mode::Suit;
            self.notify("RELEASED   /   SHIP COASTING");
            return;
        }
        let Some(i) = self.facing() else {
            self.notify("LOOK AT A PANEL WITHIN 2.2 M");
            return;
        };
        let pod = &self.ship.pods[i];
        let (r, seat) = (pod.spec.role, pod.mount.seat);
        if !pod.terminal {
            self.notify("CONSOLE DESTROYED");
            return;
        }
        if matches!(r, Role::Bridge | Role::Weapons) {
            if self.hull.solid_at(seat, RADIUS) {
                self.notify("SEAT BLOCKED");
                return;
            }
            self.pos = seat;
            self.head = self
                .guns
                .iter()
                .find(|g| g.pod == i)
                .map_or(Quat::IDENTITY, |g| g.orientation());
            self.grab(i, true);
        }
        self.station = i;
        self.velocity = Vec3::ZERO;
        self.mode = Mode::Console(r);
        self.remaining = 0.;
    }
    pub fn toggle(&mut self, n: usize) {
        match self.mode {
            Mode::Console(Role::Distribution) => self.ship.switch(n),
            Mode::Console(Role::Engine) => {
                let rows = self.ship.rows();
                let Some((row, _)) = rows.iter().enumerate().filter(|r| r.1.drive).nth(n) else {
                    return;
                };
                self.ship.switch(row);
            }
            _ => return,
        }
        self.ship.solve(0.);
    }
    // Material IDs 15..18 are display glass, 19..21 mechanical grips.
    // Evaluate the exact intersection, rather than the center of the struck voxel.
    pub fn point(&self) -> Option<(u8, Vec3)> {
        let d = self.basis()[0];
        let hit = self.hull.pick(self.pos, d)?;
        if self.pos.distance(hit) > 44. {
            return None;
        }
        let m = self.hull.get(hit.floor().as_ivec3());
        if !(15..=18).contains(&m) {
            return Some((m, hit));
        }
        let panel = self.panel_at(m, hit)?;
        let n = panel.normal();
        let t = (panel.corner - self.pos).dot(n) / d.dot(n);
        let p = self.pos + d * t;
        if t < 0. || !p.is_finite() || (p - hit).abs().max_element() > 0.501 {
            return None;
        }
        Some((m, p))
    }
    fn panel_at(&self, material: u8, p: Vec3) -> Option<crate::ship::Panel> {
        self.ship
            .pods
            .iter()
            .filter_map(|p| p.mount.panel)
            .find(|q| q.material == material && q.locate(p).is_some())
    }
    pub fn click(&mut self) {
        match self.mode {
            Mode::Console(Role::Weapons) => {
                self.fire();
                return;
            }
            Mode::Console(_) => {
                self.use_station();
                return;
            }
            _ => {}
        }
        if self.tool == Tool::Saw {
            let Some((_, p)) = self.point() else {
                self.notify("AIM AT ORANGE T COLLAR");
                return;
            };
            let Some(seam) = self
                .ship
                .seams
                .iter()
                .find(|s| p.cmpge(s.aim.0).all() && p.cmple(s.aim.1).all())
            else {
                self.notify("AIM AT ORANGE COLLAR");
                return;
            };
            self.hull.rect(seam.cut.0.into(), seam.cut.1.into(), 0);
            self.fracture();
            self.notify("SEAM CUT   /   FOAM NOW TO TACK");
            return;
        }
        if self.tool != Tool::Hands {
            self.edit(self.tool == Tool::Foam);
            return;
        }
        let Some((m, p)) = self.point() else { return };
        match m {
            15 | 18 | 19 | 21 => self.use_station(),
            20 => {
                if self.ship.tripped {
                    self.ship.reset()
                } else {
                    self.ship.tripped = true
                }
                self.ship.solve(0.);
                self.sync_breaker();
            }
            16 | 17 => {
                let role = if m == 16 {
                    Role::Distribution
                } else {
                    Role::Engine
                };
                let Some((_, v)) = self.panel_at(m, p).and_then(|q| q.locate(p)) else {
                    return;
                };
                let Some(pod) = self.facing().filter(|&i| self.ship.pods[i].terminal) else {
                    return;
                };
                let row = ((v - 4.) / self.ship.pitch() as f32).floor();
                let rows = self.ship.rows();
                let count = rows.iter().filter(|r| m == 16 || r.drive).count();
                if row >= 0. && row < (count as f32) {
                    self.mode = Mode::Console(role);
                    self.station = pod;
                    self.toggle(row as usize);
                    self.mode = Mode::Suit;
                }
            }
            _ => {}
        }
    }
    fn sync_breaker(&mut self) {
        if self.breaker_up == self.ship.tripped {
            self.breaker_up = !self.ship.tripped;
            for i in 0..self.ship.pods.len() {
                if self.ship.pods[i].spec.role == Role::Distribution {
                    self.grab(i, self.breaker_up);
                }
            }
        }
    }
    pub fn fracture(&mut self) {
        self.debris
            .split(&mut self.hull, &self.flight, self.ship.anchor);
        self.survey();
    }
    pub fn edit(&mut self, restore: bool) {
        if self.mode != Mode::Suit {
            return;
        }
        let d = self.basis()[0];
        self.beam = 0.16;
        let n = if restore {
            // Pick the first missing blueprint cell, even if the hole now faces vacuum.
            let mut origin = None;
            for i in 0..240 {
                let p = self.pos + d * (i as f32 * 0.45);
                let c = p.floor().as_ivec3();
                if !super::inside(c) {
                    continue;
                }
                if self.hull.get(c) != 0 {
                    origin = Some(p - d * 2.);
                    break;
                }
                if self.blueprint[index(c)] != 0 {
                    origin = Some(p);
                    break;
                }
            }
            let Some(p) = origin else {
                self.notify("AIM THROUGH A CUT AT THE MISSING SURFACE");
                return;
            };
            self.patch(p, d)
        } else {
            let Some(hit) = self.hull.pick(self.pos, d) else {
                return;
            };
            if self.pos.distance(hit) > 108. {
                self.notify("CUTTER RANGE 5.4 M");
                return;
            }
            self.hull.cut(hit, hit + d * 17., self.radius)
        };
        if !restore && n > 0 {
            self.fracture();
            for (_, cells) in &mut self.foam {
                cells.retain(|p| self.hull.get(*p) == 14);
            }
        }
        self.hull.discard_undo();
        self.survey();
        self.notify(format!(
            "{}  /  {} CELLS",
            if restore { "FOAM 45 SEC" } else { "CUT" },
            n
        ));
    }
    fn patch(&mut self, o: Vec3, d: Vec3) -> usize {
        let r = self.radius + 1.;
        let end = o + 4. * d;
        let min = (o.min(end) - r).floor().as_ivec3().max(IVec3::ZERO);
        let max = (o.max(end) + r).ceil().as_ivec3().min(super::DIM - 1);
        let mut placed = Vec::new();
        for z in min.z..=max.z {
            for y in min.y..=max.y {
                for x in min.x..=max.x {
                    let c = IVec3::new(x, y, z);
                    let q = c.as_vec3() + 0.5;
                    if self.hull.get(c) != 0 || q.distance(self.pos) < RADIUS + 1. {
                        continue;
                    }
                    if (q - o - d * (q - o).dot(d).clamp(0., 4.)).length_squared() <= r * r {
                        self.hull.set(c, 14);
                        placed.push(c);
                    }
                }
            }
        }
        let n = placed.len();
        if n > 0 {
            self.debris.tack(&mut self.hull, &self.flight, &placed);
            for (_, older) in &mut self.foam {
                older.retain(|p| self.hull.get(*p) == 14);
            }
            self.foam.push((self.timer + 45., placed));
        }
        n
    }
    pub fn step(&mut self, i: Input) {
        if self.paused || self.help {
            return;
        }
        let mut jam = false;
        for h in &mut self.hatches {
            jam |= h.advance(&mut self.hull, &mut self.blueprint, self.pos);
        }
        if jam {
            self.notify("HATCH OBSTRUCTED / REVERSING")
        }
        self.timer += DT;
        self.remaining -= DT;
        self.beam = (self.beam - DT).max(0.);
        for g in &mut self.guns {
            g.cooldown = (g.cooldown - DT).max(0.);
            if g.pulse > 0. {
                g.pulse = (g.pulse - DT).max(0.);
                if g.pulse == 0. {
                    let id = self.ship.pods[g.pod].spec.id;
                    self.ship.set_load(Device::Rail, id, 0.);
                }
            }
        }
        if self.foam.first().is_some_and(|p| p.0 <= self.timer) {
            let (_, cells) = self.foam.remove(0);
            for p in cells {
                if self.hull.get(p) == 14 {
                    self.hull.set(p, 0)
                }
            }
            self.fracture();
            self.notify("SEAL EXPIRED");
        }
        let trip = self.ship.tripped;
        self.ship.solve(DT);
        if !trip && self.ship.tripped {
            self.notify("TRIPPED  /  RESET AT POWER")
        }
        self.sync_breaker();
        if let Mode::Console(r) = self.mode {
            let working = self.active().is_some_and(|i| self.ship.pods[i].terminal);
            if !working {
                self.mode = Mode::Suit;
            } else if r == Role::Weapons {
                if let Some(k) = self.gunner() {
                    let g = &mut self.guns[k];
                    if self
                        .ship
                        .live_at(Device::Rail, self.ship.pods[g.pod].spec.id)
                    {
                        g.yaw = (g.yaw - i.turn[0]).clamp(-0.70, 0.70);
                        g.pitch = (g.pitch - i.turn[1]).clamp(-0.51, 0.60);
                        self.head = g.orientation();
                    }
                }
            }
        }
        self.debris.step(DT);
        let pilot = self.mode == Mode::Console(Role::Bridge);
        if self.design.is_some() {
            self.throttle();
        }
        let flight_input = if pilot { i } else { Input::default() };
        if self.flight.advance(
            flight_input,
            self.ship.live(Device::Propulsion),
            self.ship.live(Device::Boost),
            DT,
        ) {
            self.notify("BEACON CLEARED")
        }
        if self.mode != Mode::Suit {
            return;
        }
        self.head = (self.head
            * Quat::from_rotation_y(-i.turn[0])
            * Quat::from_rotation_x(-i.turn[1])
            * Quat::from_rotation_z(i.roll * DT * 1.75))
        .normalize();
        let v = self.head * i.axes.clamp_length_max(1.);
        let speed = if i.fast { 98. } else { 48. };
        if i.brake {
            self.velocity *= 0.70;
        } else if self.assist {
            self.velocity = self.velocity.lerp(v * speed, 0.18);
        } else {
            self.velocity = (self.velocity + v * DT * 115.).clamp_length_max(speed);
        }
        if self.velocity.length_squared() < 0.0001 {
            self.velocity = Vec3::ZERO
        }
        // Conservative per-axis substeps plus sliding. The full displacement never tunnels a thin wall.
        let count = (self.velocity.length() * DT / 0.75).ceil().max(1.) as i32;
        for _ in 0..count {
            for axis in 0..3 {
                if self.velocity[axis] == 0. {
                    continue;
                }
                let mut q = self.pos;
                q[axis] += self.velocity[axis] * DT / count as f32;
                if self.hull.solid_at(q, RADIUS)
                    || self.debris.blocks(&self.flight, q, RADIUS)
                    || q.distance(self.flight.pivot) > 650.
                {
                    self.velocity[axis] = 0.
                } else {
                    self.pos = q;
                }
            }
        }
    }
}
