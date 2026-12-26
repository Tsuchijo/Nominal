//! A radial power network assembled from pod definitions. No rendering dependencies.
use crate::{scene, Volume};

use glam::{IVec3, Vec3};
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Bridge,
    Distribution,
    Engine,
    Storage,
    Weapons,
}
#[derive(Clone, Copy, Debug)]
pub struct PodSpec {
    pub id: u16,
    pub name: &'static str,
    pub role: Role,
    pub start: i32,
    pub end: i32,
    pub socket: i32,
    pub capacity: f32,
    pub discharge: f32,
}
pub const MANIFEST: [PodSpec; 3] = [
    PodSpec {
        id: 11,
        name: "BRIDGE",
        role: Role::Bridge,
        start: 0,
        end: 102,
        socket: 56,
        capacity: 72.,
        discharge: 4.,
    },
    PodSpec {
        id: 21,
        name: "POWER",
        role: Role::Distribution,
        start: 102,
        end: 198,
        socket: 150,
        capacity: 48.,
        discharge: 3.,
    },
    PodSpec {
        id: 31,
        name: "DRIVE",
        role: Role::Engine,
        start: 198,
        end: 320,
        socket: 249,
        capacity: 90.,
        discharge: 8.,
    },
];
/// Alternative fit using the same pressure envelope. An extra collar
/// trades open floor area and lighting load for 180 MJ of burst capacity.
pub const BUFFERED: [PodSpec; 4] = [
    MANIFEST[0],
    PodSpec {
        end: 179,
        ..MANIFEST[1]
    },
    PodSpec {
        id: 41,
        name: "BUFFER",
        role: Role::Storage,
        start: 179,
        end: 228,
        socket: 204,
        capacity: 180.,
        discharge: 6.,
    },
    PodSpec {
        start: 228,
        ..MANIFEST[2]
    },
];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Device {
    Light(u16),
    Guidance,
    Propulsion,
    Boost,
    Rail,
}
pub struct Circuit {
    pub device: Device,
    pub pod: u16,
    pub label: &'static str,
    pub mw: f32,
    pub requested: bool,
    pub live: bool,
}
#[derive(Debug)]
pub struct Pod {
    pub spec: PodSpec,
    pub charge: f32,
    pub connected: bool,
    pub pack: bool,
    pub terminal: bool,
    pub net: f32,
}
pub struct Ship {
    pub pods: Vec<Pod>,
    pub circuits: Vec<Circuit>,
    pub capacity: f32,
    pub load: f32,
    pub supply: bool,
    pub tripped: bool,
    pub overload: f32,
}
pub const BUS_X: i32 = 67;
pub const BUS_Y: i32 = 49;
impl PodSpec {
    pub fn battery(self) -> IVec3 {
        match self.role {
            Role::Weapons => IVec3::new(204, 55, 176),
            Role::Distribution => IVec3::new(125, 62, 121),
            _ => IVec3::new(124, 62, self.socket),
        }
    }
    pub fn console(self) -> IVec3 {
        match self.role {
            Role::Bridge => IVec3::new(96, 54, 33),
            Role::Storage => self.battery(),
            Role::Weapons => IVec3::new(232, 51, 150),
            Role::Distribution => IVec3::new(72, 64, self.socket),
            Role::Engine => IVec3::new(96, 64, 282),
        }
    }
    pub fn panel_contains(self, p: Vec3) -> bool {
        if self.role == Role::Storage {
            return false;
        }
        let d = (p - self.console().as_vec3()).abs();
        (if matches!(self.role, Role::Distribution | Role::Weapons) {
            d.x <= 16. && d.z <= 24.
        } else {
            d.x <= 21. && d.z <= 14.
        }) && d.y <= 13.
    }
}
impl Ship {
    pub fn assemble(specs: &[PodSpec]) -> (Self, Volume) {
        assert!(
            specs.len() <= 4
                && specs.first().map(|s| s.start) == Some(0)
                && specs.last().map(|s| s.end) == Some(crate::DIM.z)
        );
        for r in [Role::Bridge, Role::Distribution, Role::Engine] {
            assert_eq!(specs.iter().filter(|s| s.role == r).count(), 1);
        }
        let mut v = scene::build();
        let mut pods = Vec::new();
        let mut circuits = Vec::new();
        let mut add = |device, pod, label, mw, requested| {
            circuits.push(Circuit {
                device,
                pod,
                label,
                mw,
                requested,
                live: false,
            })
        };
        for (i, &spec) in specs.iter().enumerate() {
            assert!(spec.start < spec.end && spec.socket >= spec.start && spec.socket < spec.end);
            assert!(specs[..i]
                .iter()
                .all(|s| s.id != spec.id && s.end <= spec.start));
            pods.push(Pod {
                spec,
                charge: spec.capacity,
                connected: true,
                pack: true,
                terminal: true,
                net: 0.,
            });
            add(
                Device::Light(spec.id),
                spec.id,
                spec.name,
                1.,
                spec.role != Role::Storage,
            );
            match spec.role {
                Role::Bridge => add(Device::Guidance, spec.id, "GUIDANCE", 2., true),
                Role::Engine => {
                    add(Device::Propulsion, spec.id, "MAIN DRIVE", 5., true);
                    add(Device::Boost, spec.id, "OVERDRIVE", 3., false)
                }
                Role::Distribution | Role::Storage => {}
                Role::Weapons => unreachable!("branch mounted"),
            }
            outfit(&mut v, spec);
            if i != 0 {
                collar(&mut v, spec.start);
            }
        }
        // The conductor is modeled explicitly. Each axial cross-section needs at least one surviving strand.
        v.rect([66, 48, 38], [68, 50, 270], 9);
        v.rect([BUS_X, BUS_Y, 38], [BUS_X, BUS_Y, 270], 13);
        let spec = PodSpec {
            id: 51,
            name: "RAIL",
            role: Role::Weapons,
            start: 120,
            end: 181,
            socket: 150,
            capacity: 42.,
            discharge: 4.,
        };
        pods.push(Pod {
            spec,
            charge: 42.,
            connected: true,
            pack: true,
            terminal: true,
            net: 0.,
        });
        add(Device::Rail, 51, "RAILGUN", 0., true);
        branch(&mut v);
        let mut ship = Self {
            pods,
            circuits,
            capacity: 10.,
            load: 0.,
            supply: true,
            tripped: false,
            overload: 0.,
        };
        ship.inspect(&v);
        ship.solve(0.);
        (ship, v)
    }
    pub fn pod(&self, role: Role) -> &Pod {
        self.pods
            .iter()
            .find(|p| p.spec.role == role)
            .expect("missing required role")
    }
    pub fn live(&self, dev: Device) -> bool {
        self.circuits.iter().any(|c| c.device == dev && c.live)
    }
    pub fn inspect(&mut self, v: &Volume) {
        let source = self.pod(Role::Distribution).spec.socket;
        self.supply = v.get(IVec3::new(70, 64, source)) == 3;
        for pod in &mut self.pods {
            let s = pod.spec;
            let z = s.socket;
            pod.connected = (z.min(source)..=z.max(source)).all(|k| {
                (66..=68).any(|x| (48..=50).any(|y| matches!(v.get(IVec3::new(x, y, k)), 9 | 13)))
            });
            if s.role == Role::Weapons {
                pod.connected &= (69..=205).all(|x| v.get(IVec3::new(x, 40, 150)) == 9)
                    && (40..=47).all(|y| v.get(IVec3::new(67, y, 150)) == 9);
            }
            pod.pack = !matches!(v.get(s.battery()), 0 | 14);
            if !pod.pack {
                pod.charge = 0.;
            }
            pod.terminal = !matches!(v.get(s.console()), 0 | 14);
        }
    }
    pub fn reset(&mut self) {
        self.tripped = false;
        self.overload = 0.;
    }
    pub fn solve(&mut self, dt: f32) {
        let wants = |c: &Circuit| {
            c.requested
                && (!matches!(c.device, Device::Propulsion | Device::Boost)
                    || self.pod(Role::Engine).terminal)
                && (c.device != Device::Boost
                    || self
                        .circuits
                        .iter()
                        .any(|p| p.device == Device::Propulsion && p.requested))
        };
        self.load = self
            .pods
            .iter()
            .filter(|p| p.connected)
            .map(|p| {
                self.circuits
                    .iter()
                    .filter(|c| c.pod == p.spec.id && wants(c))
                    .map(|c| c.mw)
                    .sum::<f32>()
            })
            .sum();
        let available = if self.supply && !self.tripped {
            self.capacity
        } else {
            0.
        };
        let mut deficit = (self.load - available).max(0.);
        let mut spare = (available - self.load).max(0.);

        for p in &mut self.pods {
            p.net = 0.;
            if !p.connected || available == 0. || !p.pack {
                continue;
            }
            if deficit > 0. {
                let out = deficit
                    .min(p.spec.discharge)
                    .min(p.charge / dt.max(crate::sim::DT));
                p.net = -out;
                deficit -= out;
            } else if spare > 0. {
                let fill = spare
                    .min(1.)
                    .min((p.spec.capacity - p.charge).max(0.) / dt.max(crate::sim::DT));
                p.net = fill;
                spare -= fill;
            }
        }
        if available > 0. && deficit > 0.001 {
            self.overload += dt;
            if self.overload >= 0.35 {
                self.tripped = true;
            }
        } else {
            self.overload = 0.;
        }
        let grid = self.supply && !self.tripped;

        for p in &mut self.pods {
            let local = !grid || !p.connected;
            let mut budget = if local {
                if p.pack {
                    p.spec.discharge.min(p.charge / dt.max(crate::sim::DT))
                } else {
                    0.
                }
            } else {
                f32::INFINITY
            };
            if local {
                p.net = 0.;
            }
            let mut drive_live = false;
            for c in self.circuits.iter_mut().filter(|c| c.pod == p.spec.id) {
                let allowed = match c.device {
                    Device::Propulsion => p.terminal,
                    Device::Rail => p.terminal && !local,
                    Device::Boost => p.terminal && drive_live,
                    _ => true,
                };
                // A tripped main breaker isolates high-draw drive loads until a manual reset.
                c.live = c.requested
                    && allowed
                    && budget >= c.mw
                    && !(self.tripped && matches!(c.device, Device::Propulsion | Device::Boost));
                if c.device == Device::Propulsion {
                    drive_live = c.live;
                }
                if local && c.live {
                    budget -= c.mw;
                    p.net -= c.mw;
                }
            }
            p.charge = (p.charge + p.net * dt).clamp(0., p.spec.capacity);
        }
    }
}
fn collar(v: &mut Volume, z: i32) {
    for x in 58..135 {
        for y in 34..95 {
            let a = (x - 96i32).abs();
            let b = (y - 64i32).abs();
            let edge = a.max(b).max((a + b) * 7 / 10);
            if edge >= 20 && a + b <= 55 {
                v.rect(
                    [x, y, z - 2],
                    [x, y, z + 2],
                    match edge {
                        20 => 11,
                        21..=23 => 5,
                        24..=25 => 4,
                        _ => 2,
                    },
                );
            }
        }
    }
}
fn outfit(v: &mut Volume, s: PodSpec) {
    let z = s.battery().z;
    // Starboard removable battery casing and luminous identification stripe.
    v.rect([122, 53, z - 9], [132, 71, z + 9], 4);
    v.rect([121, 55, z - 8], [124, 69, z + 8], 5);
    for k in -2..3 {
        v.rect([120, 58, z + k * 3], [121, 66, z + k * 3 + 1], 11);
    }
    let z = s.socket;
    match s.role {
        Role::Weapons => unreachable!(),
        Role::Storage => {
            v.rect([117, 43, z - 17], [130, 80, z + 17], 3);
            for y in [48, 56, 64, 72] {
                v.rect([114, y, z - 14], [116, y + 4, z + 14], 5);
            }
        }
        Role::Bridge => {
            // Forward viewport is a layer of solid, optically clear cells.
            v.rect([84, 41, 19], [108, 42, 22], 3);
            v.rect([66, 43, 16], [126, 86, 31], 0);
            v.rect([66, 43, 24], [126, 86, 24], 10);
            for x in [66, 78, 114, 126] {
                v.rect([x, 43, 23], [x + 1, 86, 26], 4)
            }
            v.rect([73, 36, 27], [119, 55, 35], 3);
            v.rect([76, 46, 35], [116, 55, 36], 4);
            v.rect([80, 46, 37], [111, 55, 37], 15);
            lever(v, Role::Bridge, false);
        }
        Role::Distribution => {
            v.rect([61, 50, z - 23], [73, 78, z + 23], 3);
            v.rect([74, 51, 128], [74, 77, 172], 4);
            v.rect([75, 52, 130], [75, 75, 161], 16);
            lever(v, Role::Distribution, true);
        }
        Role::Engine => {
            v.rect([73, 37, 281], [119, 86, 294], 3);
            v.rect([74, 53, 280], [118, 76, 281], 4);
            v.rect([80, 55, 279], [111, 74, 279], 17);
            for j in 0..6 {
                v.rect([76 + 7 * j, 40, 279], [79 + 7 * j, 51, 281], 9);
            }
        }
    }
}
/// Starboard T adapter and a separate, glazed gun blister. Clear the old skin last.
fn branch(v: &mut Volume) {
    v.rect([128, 41, 127], [190, 87, 173], 3);
    v.rect([178, 31, 114], [244, 97, 186], 1);
    v.rect([183, 36, 119], [239, 92, 181], 0);
    for x in [144, 151, 173, 181] {
        v.rect([x, 40, 126], [x + 2, 88, 174], if x == 151 { 5 } else { 4 });
    }
    v.rect([119, 46, 132], [189, 82, 168], 0);
    v.rect([120, 44, 149], [188, 45, 151], 11);
    v.rect([189, 90, 136], [223, 92, 139], 7);
    v.rect([189, 90, 161], [223, 92, 164], 7);
    v.rect([199, 45, 174], [209, 68, 181], 5);
    v.rect([201, 50, 173], [207, 64, 173], 11);
    v.rect([238, 47, 122], [245, 88, 178], 0);
    v.rect([241, 47, 122], [241, 88, 178], 10);
    v.rect([228, 36, 128], [240, 55, 172], 3);
    v.rect([227, 46, 134], [227, 55, 165], 18);
    lever(v, Role::Weapons, false);
    v.rect([67, 40, 150], [205, 40, 150], 9);
    v.rect([67, 40, 150], [67, 47, 150], 9);
}
/// Sweep the grip in the free space just in front of each panel.
pub fn lever(v: &mut Volume, r: Role, up: bool) {
    let (base, out, right, m) = match r {
        Role::Bridge => (IVec3::new(115, 51, 37), IVec3::Z, IVec3::X, 19),
        Role::Distribution => (IVec3::new(75, 64, 167), IVec3::X, IVec3::Z, 20),
        Role::Weapons => (IVec3::new(227, 51, 130), -IVec3::X, IVec3::Z, 21),
        _ => return,
    };
    if v.get(base - out) != 3 && v.get(base - out) != 4 {
        return;
    }
    for t in 0..7 {
        let width = if t >= 5 { 3 } else { 1 };
        for x in -width..=width {
            for y in -1..=1 {
                let p = base + out * t + right * x + IVec3::Y * y;
                let prev = p + IVec3::Y * (if up { -t } else { t });
                if v.get(prev) == m {
                    v.set(prev, 0)
                }
                let q = p + IVec3::Y * (if up { t } else { -t });
                if v.get(q) == 0 {
                    v.set(q, m)
                }
            }
        }
    }
}
