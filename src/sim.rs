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
    pub gun: crate::gunnery::Turret,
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
        let (ship, mut hull) = Ship::assemble(if buffered {
            &crate::ship::BUFFERED
        } else {
            &MANIFEST
        });
        hull.dirty.clear();
        let hatches = ship
            .pods
            .iter()
            .skip(1)
            .filter(|p| p.spec.role != Role::Weapons)
            .map(|p| crate::hatch::Hatch::new(p.spec.start))
            .collect();
        Self {
            tool: Tool::Hands,
            gun: Default::default(),
            debris: Default::default(),
            foam: Vec::new(),
            beam: 0.,
            breaker_up: true,
            buffered,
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
        if self.mode != Mode::Suit || self.bay().is_none() || self.pos.x > 136. {
            return None;
        }
        self.hatches
            .iter()
            .position(|h| (self.pos.z - h.z as f32).abs() < 33.)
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
    pub fn focus(&self) -> Option<Role> {
        let hit = self.hull.pick(self.pos, self.basis()[0])?;
        if self.pos.distance(hit) > 44. {
            return None;
        }
        self.ship
            .pods
            .iter()
            .find(|p| p.spec.panel_contains(hit))
            .map(|p| p.spec.role)
    }
    pub fn use_station(&mut self) {
        if let Mode::Console(r) = self.mode {
            if matches!(r, Role::Bridge | Role::Weapons) {
                crate::ship::lever(&mut self.hull, r, false);
            }
            self.mode = Mode::Suit;
            self.notify("RELEASED   /   SHIP COASTING");
            return;
        }
        let Some(r) = self.focus() else {
            self.notify("LOOK AT A PANEL WITHIN 2.2 M");
            return;
        };
        if !self.ship.pod(r).terminal {
            self.notify("CONSOLE DESTROYED");
            return;
        }
        if r == Role::Bridge {
            let seat = Vec3::new(96., 66., 54.);
            if self.hull.solid_at(seat, RADIUS) {
                self.notify("SEAT BLOCKED");
                return;
            }
            self.pos = seat;
            self.head = Quat::IDENTITY;
        }
        if r == Role::Weapons {
            if self.hull.solid_at(crate::gunnery::SEAT, RADIUS) {
                self.notify("SEAT BLOCKED");
                return;
            }
            self.pos = crate::gunnery::SEAT;
            self.head = self.gun.orientation();
        }
        if matches!(r, Role::Bridge | Role::Weapons) {
            crate::ship::lever(&mut self.hull, r, true);
        }
        self.velocity = Vec3::ZERO;
        self.mode = Mode::Console(r);
        self.remaining = 0.;
    }
    pub fn toggle(&mut self, n: usize) {
        match self.mode {
            Mode::Console(Role::Distribution) => {
                if let Some(c) = self.ship.circuits.get_mut(n) {
                    c.requested = !c.requested;
                }
            }
            Mode::Console(Role::Engine) => {
                let dev = if n == 0 {
                    Device::Propulsion
                } else if n == 1 {
                    Device::Boost
                } else {
                    return;
                };
                if let Some(c) = self.ship.circuits.iter_mut().find(|c| c.device == dev) {
                    c.requested = !c.requested;
                }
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
        let t = match m {
            15 => (38. - self.pos.z) / d.z,
            16 => (76. - self.pos.x) / d.x,
            17 => (279. - self.pos.z) / d.z,
            18 => (227. - self.pos.x) / d.x,
            _ => return Some((m, hit)),
        };
        let p = self.pos + d * t;
        if t < 0. || !p.is_finite() || (p - hit).abs().max_element() > 0.501 {
            return None;
        }
        Some((m, p))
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
            if (p.x - 152.).abs() <= 4. && (p.z - 150.).abs() < 25. {
                self.hull.rect([150, 0, 0], [154, 127, 319], 0);
            } else if let Some(h) = self
                .hatches
                .iter()
                .find(|h| (p.z - h.z as f32).abs() < 4. && p.x < 140.)
            {
                let z = h.z + 3;
                self.hull.rect([0, 0, z], [147, 127, z + 3], 0);
            } else {
                self.notify("AIM AT ORANGE COLLAR");
                return;
            }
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
                if !self.ship.pod(role).terminal {
                    return;
                }
                let y = if m == 16 { 76. - p.y } else { 75. - p.y };
                let row = ((y - 4.) / 2.).floor();
                let count = if m == 16 { self.ship.circuits.len() } else { 2 };
                if row >= 0. && row < (count as f32) {
                    self.mode = Mode::Console(role);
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
            crate::ship::lever(&mut self.hull, Role::Distribution, self.breaker_up);
        }
    }
    pub fn fracture(&mut self) {
        self.debris.split(&mut self.hull, &self.flight);
        self.ship.inspect(&self.hull);
        self.ship.solve(0.);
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
        self.ship.inspect(&self.hull);
        self.ship.solve(0.);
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
        self.gun.cooldown = (self.gun.cooldown - DT).max(0.);
        if self.gun.pulse > 0. {
            self.gun.pulse = (self.gun.pulse - DT).max(0.);
            if self.gun.pulse == 0. {
                self.ship
                    .circuits
                    .iter_mut()
                    .find(|c| c.device == Device::Rail)
                    .unwrap()
                    .mw = 0.;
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
            if !self.ship.pod(r).terminal {
                self.mode = Mode::Suit;
            }
        }
        if self.mode == Mode::Console(Role::Weapons) && self.ship.live(Device::Rail) {
            self.gun.yaw = (self.gun.yaw - i.turn[0]).clamp(-0.70, 0.70);
            self.gun.pitch = (self.gun.pitch - i.turn[1]).clamp(-0.51, 0.60);
            self.head = self.gun.orientation();
        }
        self.debris.step(DT);
        let pilot = self.mode == Mode::Console(Role::Bridge);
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
                    || q.distance(MID) > 650.
                {
                    self.velocity[axis] = 0.
                } else {
                    self.pos = q;
                }
            }
        }
    }
}
