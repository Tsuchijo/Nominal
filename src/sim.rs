//! Runs without winit, Bevy, or a GPU. Simulation time advances only via step().
use super::{
    flight::{Flight, Input},
    modules::System,
    ship::{Device, Role, Ship, MANIFEST},
    tune::*,
    Volume,
};
use glam::{IVec3, Quat, Vec3};
pub const DT: f32 = 1. / 60.;
/// An asteroid counts as cut apart once this share of it comes off in one piece: one in ten.
const PART: u32 = 10;
pub const MID: Vec3 = Vec3::new(96., 64., 160.);
pub(crate) const RADIUS: f32 = 5.2;
/// Strongest zoom, and the one a single key gives.
const ZOOM: f32 = 10.;
const QUICK: f32 = 4.;
use crate::airlock::FLING;
use crate::drone::FOCUS;
/// Most lines it burns in a tick to keep up with a sweep.
const LINES: i32 = 32;
/// A line the laser burned: into which piece or ship, and from where and which
/// way in the axes of that.
#[derive(Clone, Copy)]
pub struct Burn {
    body: Option<u32>,
    ship: usize,
    eye: Vec3,
    dir: Vec3,
    range: f32,
}
#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Mode {
    Suit,
    Console(Role),
}
#[derive(PartialEq, Eq, Clone, Copy, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tool {
    Hands,
    Laser,
    Foam,
    Saw,
    Drill,
    Weld,
    Pistol,
    Shotgun,
    Extinguisher,
}
pub struct Sim {
    /// Which crew member this is. The second one is in `mate`.
    pub id: usize,
    pub mate: Option<Box<crate::encounter::Crew>>,
    /// The wreck being taken apart, and what it pays.
    pub job: Option<crate::salvage::Job>,
    /// The gun range, if this is there.
    pub range: Option<Box<crate::range::Range>>,
    /// The piece this crew member has hold of.
    pub grab: Option<crate::haul::Grab>,
    pub hook: Option<crate::grapple::Hook>,
    /// Seconds the saw has been held on one spot.
    pub(crate) sawing: f32,
    /// What the drill is at work on.
    pub(crate) bite: Option<crate::drill::Bite>,
    /// Set while a drone's tools are used in place of the crew's own.
    pub(crate) remote: bool,
    /// The robot arm, if the ship has one.
    pub arm: Option<crate::arm::Arm>,
    /// The compactor, and the stacks of cubes.
    pub press: crate::press::Press,
    pub piles: Vec<crate::press::Pile>,
    /// A wreck: no power, no air, and nobody's.
    pub derelict: bool,
    /// What burns aboard.
    pub fires: Vec<crate::fire::Fire>,
    /// What fires have left behind, and how far the thrust bends flames, up to 1.
    pub soot: Vec<crate::fire::Soot>,
    pub tilt: Vec3,
    /// The crew of a hostile ship, and the seconds until they open fire.
    pub foes: Vec<crate::foe::Foe>,
    pub truce: f32,
    /// Whose doing whatever happens just now is, by number. Not all harm is reason to
    /// be angry with the players.
    pub(crate) doer: usize,
    /// Whether the people of this ship have nothing against the crew.
    pub peace: bool,
    /// The ship that its guns are for, by slot.
    pub(crate) prey: Option<usize>,
    /// What it is there for, if a scenario has sent it.
    pub errand: Option<crate::story::Errand>,
    /// Whoever this crew member is talking to.
    pub talk: Option<crate::talk::Chat>,
    /// What this crew member looks like, and whether they are looking at it.
    pub look: Option<crate::wardrobe::Look>,
    pub mirror: Option<crate::wardrobe::Mirror>,
    /// The view from behind. Only for show, and not the same on both computers.
    pub onlook: Option<crate::onlook::Onlook>,
    pub(crate) guest: bool,
    /// Built into rock that no weapon gets through.
    pub stone: bool,
    /// Breaching charges that are about to go off.
    pub charges: Vec<crate::arms::Charge>,
    /// Cracks that run through ice.
    pub(crate) rifts: Vec<crate::rift::Rift>,
    /// Cells that were just welded on, and for how long.
    pub seams: Vec<(IVec3, f32)>,
    /// This tick's controls.
    pub(crate) input: Input,
    /// The trigger is still down from the click that took a gun.
    pub(crate) latched: bool,
    pub tool: Tool,
    /// The two loops of the belt. Everything else stays in storage.
    pub belt: [Option<Tool>; 2],
    /// What they wear besides. See gear.rs.
    pub gear: crate::gear::Worn,
    /// What the ship is locked onto, and whether its nose follows that.
    pub lock: Option<crate::track::Target>,
    pub follow: bool,
    /// The flight path is shown at the helm.
    pub path: bool,
    /// How far a seated crew member has turned to look, left and up.
    pub glance: [f32; 2],
    /// Which camera is on the large screen at the helm.
    pub camera: usize,
    /// Magnification asked for, and what the view has eased to.
    pub zoom: f32,
    pub power: f32,
    /// Where the crew was looking from. Going elsewhere resets the zoom.
    pub(crate) outlook: (Mode, bool),
    /// Set when this crew member asks for the shipyard's plans. The window takes
    /// it from there, and nothing here depends on it.
    pub desk: bool,
    pub(crate) order: Vec<u8>,
    pub guns: Vec<crate::gunnery::Turret>,
    pub name: &'static str,
    /// The ship the crew came on.
    pub mine: bool,
    /// Its number among the ships that are here. 0 is the crew's.
    pub slot: usize,
    /// Holds still by itself. Ends when someone takes the helm.
    pub autopilot: bool,
    /// Bricks of the hull that are not empty.
    pub shell: Vec<IVec3>,
    pub girth: (Vec3, Vec3),
    /// Seconds until damaged parts are checked for loose pieces.
    pub(crate) cracked: f32,
    pub(crate) falling: Vec<&'static str>,
    pub(crate) reeling: f32,
    pub(crate) whole: f32,
    /// Contacts between hulls: which two, the time left, the way it pushes the ship with
    /// the lower number, and whether they have torn into each other.
    pub(crate) touch: Vec<((usize, usize), f32, Vec3, bool)>,
    /// Shells each spot of the hull has taken since the last chip.
    pub(crate) wear: std::collections::BTreeMap<usize, f32>,
    /// The first of the ships that are not in front, by number: the crew's own from
    /// anywhere else, and from there the one that the place is about.
    pub other: Option<Box<crate::encounter::Vessel>>,
    /// The rest of them, in order.
    pub more: Vec<Box<crate::encounter::Vessel>>,
    pub ordnance: crate::torpedo::Ordnance,
    /// Damage report waiting to be shown.
    pub(crate) news: Option<(usize, String)>,
    /// Pod whose console is in use, while in Mode::Console.
    pub station: usize,
    /// Set for ships assembled in the yard.
    pub design: Option<crate::parts::Design>,
    /// Tonnes, all in. Yard-built ships only.
    pub mass: f32,
    /// What `mass` is made of before fuel and freight.
    pub bulk: crate::systems::Bulk,
    /// Everything that pushes the ship.
    pub rig: crate::thrust::Rig,
    /// Temperature of the shared coolant loop, and the heat leaving it in MW.
    pub coolant: f32,
    pub rejecting: f32,
    pub items: Vec<crate::items::Item>,
    /// Arms and legs that came off somebody.
    pub limbs: Vec<crate::limbs::Limb>,
    /// Whom the surgeons in the walls are at work on.
    pub care: Vec<crate::medbay::Care>,
    /// Emergency life support on the walls.
    pub units: Vec<crate::backup::Unit>,
    /// What the sensor station is showing.
    pub nav: crate::sensors::Station,
    /// Whose crew the doors know.
    pub keys: crate::auth::Side,
    /// The drones, if the ship has a bay for them.
    pub fleet: crate::drone::Fleet,
    pub bots: crate::bots::Bots,
    pub depot: crate::depot::Depot,
    pub slots: Vec<crate::items::Slot>,
    /// Item in the player's hands.
    pub carry: Option<usize>,
    /// Air aboard. Made on the first step of a yard-built ship.
    pub cabin: Option<crate::breach::Cabin>,
    /// The hull changed since the last look for leaks.
    pub(crate) damaged: bool,
    pub debris: crate::fracture::Debris,
    pub foam: crate::foam::Foam,
    pub weld: crate::weld::Weld,
    /// A hull plate or a breaching charge.
    pub back: Option<crate::pack::Pack>,
    /// Small things, one in each.
    pub pockets: [Option<crate::items::Item>; crate::carry::POCKETS],
    /// The loop of the belt that was used last.
    pub grip: usize,
    pub crew: crate::locker::Crew,
    pub beam: f32,
    /// Seconds until the torch bites again.
    /// Where the laser cut in the last tick.
    pub(crate) burn: Option<Burn>,
    pub buffered: bool,
    pub hatches: Vec<crate::hatch::Hatch>,
    pub hull: Volume,
    pub blueprint: Vec<u8>,
    pub ship: Ship,
    pub flight: Flight,
    pub pos: Vec3,
    pub velocity: Vec3,
    pub head: Quat,
    pub mode: Mode,
    pub assist: bool,
    pub footing: crate::suit::Footing,
    /// Hand weapons and what is left in them.
    pub arms: crate::arms::Arms,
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
        let (mut ship, hull) = Ship::assemble(if buffered {
            &crate::ship::BUFFERED
        } else {
            &MANIFEST
        });
        for p in &mut ship.pods {
            if p.spec.role == Role::Weapons {
                p.rounds = 24.;
            }
        }
        let hatches = ship
            .pods
            .iter()
            .skip(1)
            .filter(|p| p.spec.role != Role::Weapons)
            .map(|p| crate::hatch::Hatch::new(IVec3::new(96, 64, p.spec.start), 2))
            .collect();
        let mut s = Self::assemble(ship, hull, hatches);
        s.buffered = buffered;
        // It has no storage to take them from.
        s.belt = [Some(Tool::Laser), Some(Tool::Foam)];
        s
    }
    pub fn from_design(design: &crate::parts::Design) -> Self {
        Self::furnish(design, true)
    }
    /// With or without the tools and supplies that a ship leaves port with. A place
    /// that stays where it is has no use for them.
    pub(crate) fn furnish(design: &crate::parts::Design, kit: bool) -> Self {
        let b = crate::yard::assemble(design);
        let mut s = Self::assemble(b.ship, b.hull, b.hatches);
        s.flight.pivot = b.center;
        s.pos = b.spawn;
        s.items = b.items;
        s.slots = b.slots;
        s.piles = b.piles;
        if kit {
            s.outfit();
        }
        s.fit_labels();
        s.design = Some(design.clone());
        s.message = "CLICK HELM GRIP TO FLY".into();
        s.tally_cells();
        // Its engines are running when it leaves the yard.
        s.ship.step_drives(|_| 0.);
        s.ship.generate(s.sun());
        s.ship.solve(0.);
        s.survey();
        s.fit_arm();
        s
    }
    /// Something with nothing aboard, not even rooms.
    pub(crate) fn adrift(hull: Volume) -> Self {
        let ship = Ship::wire(Vec::new(), Vec::new(), Vec::new(), IVec3::ZERO);
        let mut s = Self::assemble(ship, hull, Vec::new());
        s.design = Some(crate::parts::Design {
            parts: Vec::new(),
            gear: Vec::new(),
            style: 0,
            works: 0,
        });
        s.flight.pivot = crate::yard::center_of_mass(&s.hull);
        s.survey();
        s
    }
    /// A fresh copy of the ship the crew came on.
    pub fn rebuild(&self) -> Self {
        match self.home() {
            (Some(d), _) => Self::from_design(d),
            (None, buffered) => Self::build(buffered),
        }
    }
    fn assemble(ship: Ship, mut hull: Volume, hatches: Vec<crate::hatch::Hatch>) -> Self {
        hull.dirty.clear();
        let guns = ship
            .pods
            .iter()
            .enumerate()
            .filter(|(_, p)| match p.system {
                System::None => p.spec.role == Role::Weapons,
                s => s.weapon(),
            })
            .map(|(i, p)| {
                let kind = match p.system {
                    // The stock ship does not name its systems.
                    System::None => System::Railgun,
                    s => s,
                };
                let (at, facing) = (p.mount.seat, p.mount.facing);
                if p.bounds.is_some() {
                    crate::gunnery::Turret::mounted(i, at, facing, kind, p.normal)
                } else {
                    crate::gunnery::Turret::new(i, at, facing, kind)
                }
            })
            .collect();
        Self {
            id: 0,
            mate: None,
            job: None,
            range: None,
            grab: None,
            hook: None,
            sawing: 0.,
            bite: None,
            remote: false,
            arm: None,
            press: Default::default(),
            piles: Vec::new(),
            derelict: false,
            fires: Vec::new(),
            soot: Vec::new(),
            tilt: Vec3::ZERO,
            foes: Vec::new(),
            truce: 0.,
            doer: 0,
            peace: false,
            prey: None,
            errand: None,
            talk: None,
            look: None,
            mirror: None,
            onlook: None,
            guest: false,
            stone: false,
            charges: Vec::new(),
            rifts: Vec::new(),
            seams: Vec::new(),
            input: Input::default(),
            latched: false,
            guns,
            name: "YOUR SHIP",
            mine: true,
            slot: 0,
            autopilot: false,
            girth: crate::encounter::girth(&crate::encounter::shell(&hull)),
            shell: crate::encounter::shell(&hull),
            cracked: 0.,
            falling: Vec::new(),
            reeling: 0.,
            whole: 0.,
            touch: Vec::new(),
            wear: Default::default(),
            other: None,
            more: Vec::new(),
            ordnance: Default::default(),
            news: None,
            station: 0,
            design: None,
            mass: 0.,
            bulk: Default::default(),
            rig: Default::default(),
            coolant: 20.,
            rejecting: 0.,
            items: Vec::new(),
            limbs: Vec::new(),
            care: Vec::new(),
            units: Vec::new(),
            nav: Default::default(),
            keys: Default::default(),
            fleet: Default::default(),
            bots: Default::default(),
            depot: Default::default(),
            slots: Vec::new(),
            carry: None,
            cabin: None,
            damaged: false,
            tool: Tool::Hands,
            belt: [None; 2],
            gear: crate::gear::issue(),
            pockets: Default::default(),
            grip: 0,
            back: None,
            lock: None,
            follow: false,
            path: false,
            glance: [0.; 2],
            camera: 0,
            zoom: 1.,
            power: 1.,
            outlook: (Mode::Suit, false),
            desk: false,
            order: Vec::new(),
            debris: Default::default(),
            foam: Default::default(),
            weld: Default::default(),
            crew: Default::default(),
            beam: 0.,
            burn: None,
            buffered: false,
            hatches,
            blueprint: hull.snapshot(),
            hull,
            ship,
            flight: Flight::default(),
            pos: Vec3::new(96., 66., 89.),
            velocity: Vec3::ZERO,
            head: Quat::IDENTITY,
            mode: Mode::Suit,
            assist: true,
            footing: Default::default(),
            arms: Default::default(),
            radius: 1.5,
            message: "CLICK HELM GRIP   /   BACK UP AND TURN RIGHT FOR RAIL".into(),
            remaining: 7.,
            timer: 0.,
            flash: false,
            help: false,
            paused: false,
        }
    }
}
/// Room of a ship that contains `p`.
pub(crate) fn bay(ship: &Ship, tiled: bool, p: Vec3) -> Option<usize> {
    if tiled {
        return ship.tile_pod(p);
    }
    if (134.0..241.).contains(&p.x) && (119.0..182.).contains(&p.z) && (36.0..93.).contains(&p.y) {
        return Some(ship.pods.len() - 1);
    }
    if (p.x - 96.).abs() > 44. || (p.y - 64.).abs() > 38. || p.z < 21. || p.z >= 298. {
        return None;
    }
    ship.pods
        .iter()
        .position(|q| p.z >= q.spec.start as f32 && p.z < q.spec.end as f32)
}
/// What can be touched on the screen of a reactor or an engine.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GridKey {
    /// The graph, or the panel with this number, from 1.
    Page(usize),
    /// Counted among all of the ship, or among those of the engines on their screens.
    Circuit(usize),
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
            if self.hatches[i].sealed() {
                return self.unseal(i);
            }
            if self.hatches[i].dead {
                return self.notify("DOOR LOST   /   A DOOR SEAL CLOSES IT");
            }
            if self.barred(i) {
                self.notify("LOCKED   /   BREAK IT, CUT ITS POWER OR TAKE THE SENSOR STATION");
                return;
            }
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
    /// The way that whatever they touch is in.
    pub fn aim(&self) -> Vec3 {
        self.head * Vec3::NEG_Z
    }
    pub fn notify(&mut self, t: impl Into<String>) {
        self.message = t.into();
        self.remaining = 3.;
    }
    pub fn bay(&self) -> Option<usize> {
        bay(&self.ship, self.design.is_some(), self.pos)
    }
    /// Pod whose console is in use. Falls back to the first with the right role.
    pub fn active(&self) -> Option<usize> {
        let Mode::Console(role) = self.mode else {
            return None;
        };
        let pods = &self.ship.pods;
        if role == Role::Nav {
            return pods.iter().position(|p| p.mount.nav.is_some());
        }
        if pods.get(self.station).is_some_and(|p| p.spec.role == role) {
            return Some(self.station);
        }
        pods.iter().position(|p| p.spec.role == role)
    }
    /// Turret under the player's control.
    pub fn gunner(&self) -> Option<usize> {
        let pod = self.active()?;
        if self.ship.pods[pod].system == System::WeaponsStation {
            return self.armament().nth(self.camera);
        }
        self.guns.iter().position(|g| g.pod == pod)
    }
    /// In a room that works the weapons outside.
    pub fn on_station(&self) -> bool {
        self.screen_room().1 == crate::camera::Desk::Guns
    }
    /// Weapons on the hull, in the order of their keys at a weapons station.
    pub fn armament(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.guns.len()).filter(|&k| self.guns[k].outside)
    }
    /// Put the crew at the controls of a gun, wherever those are.
    pub fn take_gun(&mut self, gun: usize) {
        let g = &self.guns[gun];
        let desk = |p: &crate::ship::Pod| p.system == System::WeaponsStation;
        let room = self.ship.pods.iter().position(desk);
        let room = room.filter(|_| g.outside).unwrap_or(g.pod);
        self.station = room;
        self.pos = self.ship.pods[room].mount.seat;
        self.head = if g.outside {
            self.ship.pods[room].mount.facing
        } else {
            g.orientation()
        };
        let key = self.armament().position(|k| k == gun);
        self.camera = key.unwrap_or(0);
        self.mode = Mode::Console(Role::Weapons);
    }
    /// Whether the other crew member is working this gun.
    pub fn manned(&self, gun: usize) -> bool {
        let mate = self.mate.as_ref().filter(|m| m.slot == self.slot);
        mate.is_some_and(|m| {
            m.mode == Mode::Console(Role::Weapons)
                && self.ship.pods[m.station].system == System::WeaponsStation
                && self.armament().nth(m.camera) == Some(gun)
        })
    }
    /// Recheck wiring and mass after the hull changes.
    pub fn survey(&mut self) {
        self.damaged = true;
        self.count_cubes();
        self.shell = crate::encounter::shell(&self.hull);
        self.girth = crate::encounter::girth(&self.shell);
        self.ship.inspect(&self.hull);
        if self.design.is_some() {
            self.ship.generate(self.sun());
        }
        self.ship.solve(0.);
        if self.design.is_some() {
            self.weigh();
        }
    }
    pub fn focus(&self) -> Option<Role> {
        self.station_ahead().map(|(_, r)| r)
    }
    fn facing(&self) -> Option<usize> {
        self.station_ahead().map(|(i, _)| i)
    }
    /// Station in view and within reach, chair included.
    fn station_ahead(&self) -> Option<(usize, Role)> {
        if let Some(i) = self.aimed_stick() {
            return Some((i, self.ship.pods[i].spec.role));
        }
        let hit = self.hull.pick(self.pos, self.basis()[0])?;
        if self.pos.distance(hit) > 44. {
            return None;
        }
        let pods = || self.ship.pods.iter().enumerate();
        let at_nav = |p: &crate::ship::Pod| {
            let nav = p.mount.nav;
            nav.is_some_and(|n| hit.cmpge(n.area.0).all() && hit.cmple(n.area.1).all())
        };
        pods()
            .find(|(_, p)| at_nav(p))
            .map(|(i, _)| (i, Role::Nav))
            .or_else(|| {
                pods()
                    .find(|(_, p)| p.faces(hit))
                    .map(|(i, p)| (i, p.spec.role))
            })
    }
    /// Whether the console of a station still works.
    fn working(&self, pod: usize, role: Role) -> bool {
        let p = &self.ship.pods[pod];
        match p.mount.nav {
            _ if role == Role::Passenger => self.strapped(),
            Some(n) if role == Role::Nav => !n.panel.harm(&self.hull).dead(),
            _ => p.terminal,
        }
    }
    pub fn use_station(&mut self) {
        if let Mode::Console(r) = self.mode {
            self.mode = Mode::Suit;
            self.glance = [0.; 2];
            if matches!(r, Role::Arm | Role::Weapons | Role::Drone) {
                self.camera = 0;
            }
            // On the job the ship keeps its place beside the lock while nobody
            // is at the helm.
            if r == Role::Bridge && self.job.is_some() && !self.flight.free && !self.follow {
                self.flight.goal = None;
                self.autopilot = true;
                self.notify("RELEASED   /   HOLDING POSITION");
                return;
            }
            let f = &self.flight;
            self.notify(match r {
                Role::Bridge if f.free => "RELEASED   /   SHIP COASTING",
                Role::Bridge if self.follow => "RELEASED   /   NOSE FOLLOWS TARGET",
                Role::Bridge if f.goal.is_some() => "RELEASED   /   HOLDING HEADING",
                _ => "RELEASED",
            });
            return;
        }
        let Some((i, r)) = self.station_ahead() else {
            self.notify("LOOK AT A PANEL WITHIN 2.2 M");
            return;
        };
        if self.clumsy() {
            return;
        }
        if self.maimed() {
            return;
        }
        let mount = self.ship.pods[i].mount;
        let nav = mount.nav.filter(|_| r == Role::Nav);
        let seat = nav.map_or(mount.seat, |n| n.seat);
        if !self.working(i, r) {
            self.notify("CONSOLE DESTROYED");
            return;
        }
        let taken = |m: &mut crate::encounter::Crew| m.mode == Mode::Console(r) && m.station == i;
        if self.mate_aboard().is_some_and(taken) {
            self.notify("SOMEONE IS SITTING THERE");
            return;
        }
        if matches!(
            r,
            Role::Bridge | Role::Weapons | Role::Nav | Role::Arm | Role::Drone
        ) {
            if self.hull.solid_at(seat, RADIUS) {
                self.notify("SEAT BLOCKED");
                return;
            }
            self.clear_seat(seat);
            self.pos = seat;
            self.head = self
                .guns
                .iter()
                .find(|g| g.pod == i)
                .filter(|_| nav.is_none())
                .map_or(nav.map_or(mount.facing, |n| n.view()), |g| g.orientation());
            self.glance = [0.; 2];
            if r == Role::Arm {
                self.camera = 0;
            }
            if r == Role::Drone {
                let free = (0..self.fleet.all.len()).find(|k| !self.flown(*k));
                self.camera = free.unwrap_or(0);
            }
            if r == Role::Weapons {
                let free = self.armament().position(|k| !self.manned(k));
                self.camera = free.unwrap_or(0);
            }
            if r == Role::Bridge && self.autopilot {
                self.autopilot = false;
            }
        }
        self.carry = None;
        self.grab = None;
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
    /// Where the own view is from, and so what one aims from.
    pub fn viewpoint(&self) -> Vec3 {
        let nav = match self.mode {
            Mode::Console(Role::Nav) => self.ship.pods.get(self.station).and_then(|p| p.mount.nav),
            _ => None,
        };
        // Whoever looks around does so from the head, or they would see where their arms end.
        let [x, y] = self.glance;
        let back = (1. - x.hypot(y) / 0.4).clamp(0., 1.);
        self.pos + nav.map_or(Vec3::ZERO, |n| n.facing * crate::ship::Nav::BACK * back)
    }
    // Material IDs 15..18 are display glass.
    // Evaluate the exact intersection, rather than the center of the struck voxel.
    pub fn point(&self) -> Option<(u8, Vec3)> {
        let (d, eye) = (self.aim(), self.viewpoint());
        let hit = self.hull.pick(eye, d)?;
        if eye.distance(hit) > 44. {
            return None;
        }
        let m = self.hull.get(hit.floor().as_ivec3());
        if !crate::ship::screen(m) {
            return Some((m, hit));
        }
        let panel = self.panel_at(m, hit)?;
        let n = panel.normal();
        let t = (panel.corner - eye).dot(n) / d.dot(n);
        let p = eye + d * t;
        if t < 0. || !p.is_finite() || (p - hit).abs().max_element() > 0.501 {
            return None;
        }
        Some((m, panel.touched(p, d)))
    }
    pub fn panel_at(&self, material: u8, p: Vec3) -> Option<crate::ship::Panel> {
        self.ship
            .pods
            .iter()
            .flat_map(|p| [p.mount.panel, p.mount.display, p.mount.nav.map(|n| n.panel)])
            .flatten()
            .find(|q| q.material == material && q.locate(p).is_some())
    }
    pub fn click(&mut self) {
        match self.mode {
            Mode::Console(Role::Weapons) => {
                self.fire();
                return;
            }
            Mode::Console(Role::Nav) => {
                if let Some(w) = self.aimed_handle() {
                    self.throw(w);
                }
                return;
            }
            Mode::Console(Role::Drone) => {
                self.click_drone();
                return;
            }
            Mode::Console(Role::Passenger) => {
                if self.aimed_screen().is_some() {
                    self.turn_channel(1);
                }
                return;
            }
            Mode::Console(Role::Arm) => {
                self.work_grip();
                return;
            }
            // Getting up from the helm takes F, so a stray click is harmless.
            Mode::Console(Role::Bridge) => {
                if self.looking() {
                    self.touch_helm();
                } else if self.on_screens() {
                    self.next_camera();
                }
                return;
            }
            Mode::Console(_) => {
                self.use_station();
                return;
            }
            _ => {}
        }
        match self.tool {
            Tool::Hands => {}
            // These run for as long as the trigger is held.
            _ => return,
        }
        if self.grab.is_some() && self.work_piece() || self.handle() {
            return;
        }
        if self.aimed_part().is_some_and(|n| !self.free_part(n)) || self.work_piece() {
            return;
        }
        if self.use_rack() {
            return;
        }
        if self.aimed_bunk() {
            return self.open_mirror();
        }
        if let Some(w) = self.aimed_handle() {
            return self.throw(w);
        }
        if let Some((pod, k)) = self.aimed_seat() {
            return self.strap_in(pod, k);
        }
        if self.aimed_screen().is_some() {
            return self.turn_channel(1);
        }
        if self.aimed_stick().is_some() {
            if !self.clumsy() {
                self.use_station();
            }
            return;
        }
        let Some((m, p)) = self.point() else { return };
        // Large buttons, made for gloves.
        if self.on_station_deck() && crate::ship::screen(m) {
            return self.touch_station(m, p);
        }
        if crate::ship::screen(m) && self.clumsy() {
            return;
        }
        if self.panel_at(m, p).is_some_and(|q| q.wide < 32.) {
            // Those on arms are only for looking at.
            return;
        }
        match m {
            15 | 18 | 26 => self.use_station(),
            27 => {
                let row = self.panel_at(m, p).and_then(|q| q.locate(p));
                let whole = self.facing().is_some_and(|i| self.ship.pods[i].terminal);
                if let Some((pod, at)) = self.depot_panel(p) {
                    if self.ship.pods[pod].terminal {
                        self.touch_depot(at);
                    }
                } else if let Some(pod) = self.bot_panel(p) {
                    let v = self.ship.pods[pod].mount.panel.and_then(|q| q.locate(p));
                    if let Some((_, v)) = v.filter(|_| self.ship.pods[pod].terminal) {
                        self.touch_bots(v.max(0.) as usize);
                    }
                } else if let Some((_, v)) = row.filter(|_| whole) {
                    self.touch_valve(v.max(0.) as usize);
                }
            }
            16 | 17 => {
                let Some(pod) = self.facing().filter(|&i| self.ship.pods[i].terminal) else {
                    return;
                };
                match self.grid_key(m, p) {
                    Some(GridKey::Page(n)) => self.ship.meter.page = n,
                    Some(GridKey::Circuit(row)) => {
                        self.mode = Mode::Console(if m == 16 { Role::Distribution } else { Role::Engine });
                        self.station = pod;
                        self.toggle(row);
                        self.mode = Mode::Suit;
                    }
                    None => {}
                }
            }
            _ if matches!(
                self.focus(),
                Some(Role::Bridge | Role::Nav | Role::Arm | Role::Weapons | Role::Drone)
            ) =>
            {
                self.use_station()
            }
            _ => {}
        }
    }
    /// The panel whose circuits the screens of the reactors list, counted from 0. In the
    /// classic look the switches are on the glass, so each shows its own.
    pub fn listed(&self) -> Option<usize> {
        let all = self.ship.panels();
        if crate::crt::on() {
            let page = self.ship.meter.page.checked_sub(1)?;
            return Some(page.min(all.len().checked_sub(1)?));
        }
        let far = |k: &usize| {
            let panel = self.ship.pods[all[*k].pod].mount.panel;
            panel.map_or(f32::MAX, |p| p.corner.distance_squared(self.pos))
        };
        (0..all.len()).min_by(|a, b| far(a).total_cmp(&far(b)))
    }
    /// What a place on the screen of a reactor or an engine does.
    pub fn grid_key(&self, material: u8, p: Vec3) -> Option<GridKey> {
        let (u, v) = self.panel_at(material, p)?.locate(p)?;
        let main = material == 16;
        if main && v >= crate::ship::FOOT as f32 {
            // The classic look has switches where the graph goes.
            let n = crate::meter::tabs(self.ship.panels().len()).iter().rposition(|t| u >= t.start as f32);
            return n.filter(|_| crate::crt::on()).map(GridKey::Page);
        }
        if main && self.ship.graphed() {
            return None;
        }
        let row = ((v - 4.) / self.ship.pitch() as f32).floor();
        let rows = match main {
            true => self.ship.panels().swap_remove(self.listed()?).rows,
            false => 0..self.ship.rows().iter().filter(|r| r.drive).count(),
        };
        (row >= 0. && row < rows.len() as f32).then_some(GridKey::Circuit(rows.start + row as usize))
    }
    pub fn fracture(&mut self) {
        let _t = crate::watch::time(crate::watch::Part::Breaks);
        // Delicate equipment comes off its mount before it is all shot away.
        for p in &self.ship.pods {
            if let Some((a, b)) = p.torn_off(&self.hull) {
                self.hull.rect(a.into(), b.into(), 0);
            }
        }
        let last = self.newest();
        let before: u32 = self.hull.counts.iter().map(|n| *n as u32).sum();
        self.debris.split(
            &mut self.hull,
            &self.flight,
            // The biggest part of a wreck stays the wreck.
            if self.derelict {
                IVec3::MIN
            } else {
                self.ship.anchor
            },
            self.slot,
            self.derelict,
        );
        let after: u32 = self.hull.counts.iter().map(|n| *n as u32).sum();
        if after < before {
            let fresh = self.debris.bodies.iter().filter(|b| b.id > last);
            let most = fresh.max_by_key(|b| b.cells);
            let at = most.map_or(self.flight.pos, |b| b.pos);
            let halved = self.derelict && most.is_some_and(|b| b.cells as u32 * PART >= after);
            if let Some(j) = self.job.as_mut().filter(|j| halved && j.rocks.contains(&self.slot)) {
                if !j.parted.contains(&self.slot) {
                    j.parted.push(self.slot);
                }
            }
            self.din_at("split", at, (before - after) as f32);
        }
        self.survey();
        self.recoil(last);
    }
    /// How far the laser cutter in use reaches, in cells.
    pub fn torch(&self) -> f32 {
        if self.remote {
            LASER_REACH.get() * FOCUS
        } else {
            LASER_REACH.get()
        }
    }
    /// Hold the laser on scrap. It burns deep at once, and joins this tick's line
    /// to the last, so that a sweep leaves one clean cut.
    pub(crate) fn step_torch(&mut self, i: Input) {
        let last = self.burn.take();
        if !i.trigger || self.mode != Mode::Suit || self.tool != Tool::Laser {
            return;
        }
        let Some(hit) = self.scrap_ahead(self.torch()) else {
            if self.remaining <= 0. {
                let near = self.reach(self.pos, self.basis()[0], self.torch());
                self.notify(if near.is_some() {
                    "THE LASER ONLY CUTS SCRAP".to_owned()
                } else if self.remote {
                    format!("GET CLOSER   /   THIS LASER REACHES {:.0} M", self.torch() * 0.05)
                } else {
                    format!("GET CLOSER   /   THE LASER REACHES {:.0} M", self.torch() * 0.05)
                });
            }
            return;
        };
        let now = Burn {
            body: hit.body,
            ship: hit.ship,
            eye: hit.at - hit.dir * hit.range,
            dir: hit.dir,
            range: hit.range,
        };
        let from = last
            .filter(|l| (l.body, l.ship) == (now.body, now.ship))
            .unwrap_or(now);
        let radius = self.radius;
        let depth = if self.remote { LASER_DEPTH.get() * FOCUS } else { LASER_DEPTH.get() };
        let along = from.dir.distance(now.dir) * (now.range + depth);
        let moved = from.eye.distance(now.eye) + along;
        let n = (moved / radius).ceil().clamp(1., LINES as f32) as i32;
        let lines = (1..=n).map(|k| {
            let t = k as f32 / n as f32;
            let eye = from.eye.lerp(now.eye, t);
            let dir = from.dir.lerp(now.dir, t).normalize_or(now.dir);
            let near = from.range.min(now.range) - radius;
            let far = from.range + (now.range - from.range) * t + depth;
            (eye + dir * near, eye + dir * far)
        });
        if let Some(i) = hit.body.and_then(|id| self.debris.find(id)) {
            for (a, b) in lines {
                self.debris.cut(i, a, b, radius);
            }
        } else {
            self.aboard(hit.ship, |s| {
                let n: usize = lines.map(|(a, b)| s.hull.cut(a, b, radius)).sum();
                if n > 0 {
                    s.crack();
                }
            });
        }
        self.burn = Some(now);
        self.sparkle(self.pos + self.basis()[0] * (hit.range - 1.), 0.1);
    }
    /// A tool at work on something.
    pub(crate) fn sparkle(&mut self, at: Vec3, size: f32) {
        self.beam = 0.1;
        let at = self.global(at);
        let dir = (self.global(self.pos) - at).normalize_or(Vec3::Y);
        self.burst("cut", "TOOL", at, dir, self.drift(at), size * 10.);
    }
    /// Scrap in view within reach: a loose piece, or the wreck itself. Nothing
    /// that belongs to the crew's ship counts.
    pub fn scrap_ahead(&self, far: f32) -> Option<crate::encounter::Strike> {
        let hit = self.reach(self.pos, self.basis()[0], far)?;
        let wreck = self.vessel(hit.ship).map_or(self.derelict, |o| o.derelict);
        let own = |id: u32| self.fleet.all.iter().any(|d| d.id == id);
        let owner = |id: u32| self.debris.find(id).map(|i| self.debris.bodies[i].owner);
        let goods = |id: u32| owner(id).is_some_and(crate::salvage::special);
        let piece = hit.body.is_some_and(|id| !own(id) && !goods(id));
        // At the range it cuts what there is.
        let range = self.range.is_some() && hit.ship == crate::range::TARGET;
        (piece || wreck || range).then_some(hit)
    }
    /// Equipment of the ships here that may be taken off.
    pub fn mounts(&self) -> &[crate::salvage::Fitting] {
        match (&self.range, &self.job) {
            (Some(r), _) => &r.mounts,
            (_, Some(j)) => &j.mounts,
            _ => &[],
        }
    }
    /// Equipment of the wreck, inside or out, or of a piece of it, that the saw
    /// would free: what was hit and which mount.
    pub fn aimed_mount(&self) -> Option<(crate::encounter::Strike, usize)> {
        let hit = self.scrap_ahead(SAW_REACH.get())?;
        let c = hit.at.floor().as_ivec3();
        let mounts = self.mounts();
        // The ship itself, or the one that the piece is from.
        let piece = hit.body.and_then(|id| self.debris.find(id));
        let lot = piece.map_or(hit.ship, |i| self.debris.bodies[i].owner);
        let k = mounts
            .iter()
            .position(|m| m.lot == lot && c.cmpge(m.lo).all() && c.cmple(m.hi).all())?;
        if let Some(id) = hit.body {
            let b = &self.debris.bodies[self.debris.find(id)?];
            let (lo, hi) = (mounts[k].lo, mounts[k].hi);
            let own = b.origin.cmpge(lo).all() && (b.origin + b.size - 1).cmple(hi).all();
            // Not free already.
            if own {
                return None;
            }
        }
        Some((hit, k))
    }
    /// Share of the work done on what the saw is held against.
    pub fn sawn(&self) -> f32 {
        self.sawing / SAW_TIME.get()
    }
    /// Hold the saw on something that is mounted to take it off in one piece.
    pub(crate) fn step_saw(&mut self, i: Input) {
        let ready = i.trigger && self.mode == Mode::Suit && self.tool == Tool::Saw;
        let Some((hit, k)) = ready.then(|| self.aimed_mount()).flatten() else {
            self.sawing = 0.;
            if ready && self.remaining <= 0. {
                self.notify("AIM AT EQUIPMENT OF A WRECK, INSIDE OR OUT");
            }
            return;
        };
        self.sawing += DT;
        let [d, right, up] = self.basis();
        let a = self.sawing * 25.;
        let (s, c) = (crate::maths::sin(a), crate::maths::cos(a));
        self.sparkle(
            self.pos + d * (hit.range - 1.) + (right * c + up * s) * 4.,
            0.06,
        );
        if self.sawing < SAW_TIME.get() {
            return;
        }
        self.sawing = 0.;
        let m = &self.mounts()[k];
        let (name, lo, hi, out) = (m.name, m.lo, m.hi, m.out);
        let free = match hit.body {
            Some(id) => self.debris.free_from_piece(id, (lo, hi), out),
            None => self.aboard(hit.ship, |s| {
                let ok = s
                    .debris
                    .free_from_hull(&mut s.hull, &s.flight, s.slot, (lo, hi), out);
                if ok {
                    s.crack();
                }
                ok
            }),
        };
        self.notify(if free {
            format!("{name} IS FREE")
        } else {
            "TOO MANY LOOSE PIECES ABOUT".to_owned()
        });
    }
    /// Dead, or out cold for now.
    pub fn senseless(&self) -> bool {
        self.crew.lost || self.crew.health.out()
    }
    /// Refuse what takes a working arm.
    pub(crate) fn maimed(&mut self) -> bool {
        let none = self.crew.health.hands() == 0;
        if none {
            self.notify("YOU CANNOT USE YOUR ARMS   /   FIND A MEDKIT");
        }
        none
    }
    pub fn step(&mut self, i: Input) {
        if self.paused || self.help {
            return;
        }
        // Nobody does anything after blacking out.
        let i = if self.senseless() {
            Input::default()
        } else {
            i
        };
        self.input = i;
        self.tick();
    }
    /// One tick of every ship and of everyone aboard, with controls already set.
    pub(crate) fn tick(&mut self) {
        self.timer += DT;
        self.debris.step(DT);
        self.flight.due = true;
        self.others_mut().for_each(|o| o.flight.due = true);
        let moving = self.trip().is_some();
        self.each_crew(|s| {
            if moving {
                // All there is to do is look around.
                s.input = Input {
                    turn: s.input.turn,
                    look: true,
                    ..Default::default()
                };
            }
            // Those keys go through the list of looks.
            if s.mirror.is_some() {
                s.input = Input { turn: s.input.turn, ..Default::default() };
            }
            // The dead leave their station to others.
            if s.crew.lost && s.mode != Mode::Suit {
                s.use_station();
            }
            s.focus_view();
            s.remaining -= DT;
            s.beam = (s.beam - DT).max(0.);
            // The press that takes a gun does not also fire it.
            s.latched &= s.input.trigger;
            s.input.trigger &= !s.latched;
            if s.mode == Mode::Suit {
                s.choose_ship();
            }
            if s.mode != Mode::Console(Role::Weapons) {
                s.cut_link();
            }
        });
        if !self.at_station() {
            self.truce = (self.truce - DT).max(0.);
        }
        self.step_ordnance();
        self.step_crewed();
        // Everybody else, and the ships that no player is on.
        let mate = self.mate.as_ref().map(|m| m.slot);
        if mate.is_some_and(|m| m != self.slot) {
            self.swap_crew();
            self.step_crewed();
            self.swap_crew();
        }
        for slot in self.slots_beside() {
            if Some(slot) == mate {
                continue;
            }
            self.aboard(slot, |s| {
                let motion = s.step_vessel(false);
                s.step_foes(&motion);
            });
            self.report();
        }
        self.collide();
        self.step_rifts();
        self.step_haul();
        self.step_job();
        self.step_voyage();
        self.step_range();
    }
    /// One tick of a ship with people on it.
    fn step_crewed(&mut self) {
        self.all_aboard(|s| s.look_about(s.input));
        let motion = self.step_vessel(true);
        self.all_aboard(|s| {
            let i = s.weld_drone(s.input);
            s.step_weld(i);
            s.step_torch(s.input);
            s.step_saw(s.input);
            s.step_drill(s.input);
            s.step_arms(s.input);
            s.work_drone();
            s.step_crew(&motion);
            s.step_mirror();
            s.sense();
            s.step_hook();
            if s.mode == Mode::Suit {
                s.step_suit(s.input, &motion);
            }
            s.settle_body();
        });
        self.step_medbay();
        self.idle_drones();
        self.step_foes(&motion);
        self.report();
    }
    /// Half the height of the view at unit distance.
    pub fn lens(&self) -> f32 {
        if let Some(l) = self.free_lens() {
            return l;
        }
        // At the helm it is the camera that zooms.
        if self.on_screens() {
            return crate::editor::LENS;
        }
        crate::editor::LENS / self.power
    }
    /// The radar is read up close. Everywhere else has something to look at.
    pub fn can_zoom(&self) -> bool {
        self.mode != Mode::Console(Role::Nav)
    }
    /// Zoom in by a share of the present power, or out when negative.
    pub fn magnify(&mut self, by: f32) {
        if self.can_zoom() {
            self.zoom = (self.zoom * crate::maths::exp(by)).clamp(1., ZOOM);
            if self.zoom < 1.03 {
                self.zoom = 1.
            }
        }
    }
    /// Straight to a useful power, or back.
    pub fn snap_zoom(&mut self) {
        self.zoom = if self.zoom > 1. || !self.can_zoom() {
            1.
        } else {
            QUICK
        };
    }
    /// Ease the view toward the zoom. Turning slows by the same amount, so a
    /// hand movement covers as much of the picture as before.
    pub(crate) fn focus_view(&mut self) {
        let mut i = self.input;
        let now = (self.mode, self.guiding().is_some());
        if now != self.outlook {
            self.outlook = now;
            self.zoom = 1.;
        }
        // Shift hurries on foot, but at a console it is free.
        let held = i.fast && self.mode != Mode::Suit && self.can_zoom();
        let goal = if held {
            self.zoom.max(QUICK)
        } else {
            self.zoom
        };
        self.power *= crate::maths::powf(goal / self.power, 0.25);
        if (self.power / goal - 1.).abs() < 0.002 {
            self.power = goal;
        }
        i.turn = i.turn.map(|t| t / self.power);
        self.input = i;
    }
    /// Turn the head of someone who is seated.
    pub(crate) fn look_about(&mut self, i: Input) {
        if self.mode == Mode::Console(Role::Nav) && !i.look {
            // The hand on the ball goes along with the view. See chart.rs.
            for (b, t) in self.nav.ball.iter_mut().zip([i.turn[0], -i.turn[1]]) {
                *b = crate::maths::wrap(*b + t);
            }
        }
        let (base, free) = match self.mode {
            Mode::Console(Role::Bridge) => (Quat::IDENTITY, i.look),
            Mode::Console(Role::Nav) => {
                let nav = self.active().and_then(|p| self.ship.pods[p].mount.nav);
                (nav.map_or(Quat::IDENTITY, |n| n.facing), i.look)
            }
            Mode::Console(Role::Passenger) => {
                let room = self.active().map(|p| self.ship.pods[p].mount.facing);
                (room.unwrap_or(Quat::IDENTITY), true)
            }
            _ => return,
        };
        // The eyes rest lower at the sensor station, with the body still upright.
        let rest = match self.mode {
            Mode::Console(Role::Nav) => -crate::ship::Nav::DOWN,
            _ => 0.,
        };
        let [x, y] = &mut self.glance;
        if free {
            *x = (*x - i.turn[0]).clamp(-1.9, 1.9);
            *y = (*y - i.turn[1]).clamp(-1.1, 1.1);
        } else if *x != 0. || *y != 0. {
            // Eyes front again.
            *x *= 0.85;
            *y *= 0.85;
            if x.abs().max(y.abs()) < 1e-3 {
                (*x, *y) = (0., 0.);
            }
        } else {
            return;
        }
        self.head = (base * Quat::from_rotation_y(*x) * Quat::from_rotation_x(*y + rest)).normalize();
    }
    /// One tick of the ship itself and of everything aboard but the crew.
    /// One tick of the ship in front. `crewed` says whether a player is on it.
    pub(crate) fn step_vessel(&mut self, crewed: bool) -> crate::flight::Motion {
        self.settle();
        self.step_station();
        let mut jam = false;
        let crowd: Vec<Vec3> = self.crowd().collect();
        self.step_doors(&crowd);
        // Doors wait for bots as well.
        let around = [crowd, self.bots.places()].concat();
        for i in 0..self.hatches.len() {
            // Pressure throws a door open.
            let n = if self.blown(i) { FLING } else { 1 };
            for _ in 0..n {
                let h = &mut self.hatches[i];
                jam |= h.advance(&mut self.hull, &mut self.blueprint, &around);
            }
        }
        if jam {
            let near = |h: &&crate::hatch::Hatch| h.center.as_vec3();
            let who = around.iter().copied();
            let at = self.hatches.iter().map(|h| near(&h)).min_by(|a, b| {
                let far = |p: &Vec3| who.clone().map(|w| w.distance(*p)).fold(f32::MAX, f32::min);
                far(a).total_cmp(&far(b))
            });
            self.din("jam", at.unwrap_or(self.pos), 1.);
            self.announce("HATCH OBSTRUCTED / REVERSING")
        }
        if !crewed && self.lifeless() {
            return self.drift_on();
        }
        for g in &mut self.guns {
            g.cooldown = (g.cooldown - DT).max(0.);
            if g.pulse > 0. {
                g.pulse = (g.pulse - DT).max(0.);
                if g.pulse == 0. && g.pulsed() {
                    let id = self.ship.pods[g.pod].spec.id;
                    self.ship.set_load(g.device(), id, 0.);
                }
            }
        }
        self.step_volleys();
        let custom = self.design.is_some();
        if custom {
            let rig = &self.rig;
            self.ship.step_drives(|i| rig.work(i));
            self.ship.generate(self.sun());
        }
        let trip = self.ship.tripped;
        self.ship.solve(DT);
        self.ship.step_lights();
        self.ship.step_meter();
        if !trip && self.ship.tripped {
            self.announce("TRIPPED  /  RESET AT POWER")
        }
        self.all_aboard(|s| s.work_station(s.input));
        let mut stick = None;
        self.all_aboard(|s| {
            if s.mode == Mode::Console(Role::Bridge) {
                stick = Some((s.input, s.power, s.outlook()));
            }
        });
        // Full stop, until somebody moves the controls.
        if let Some((i, ..)) = stick.as_mut().filter(|_| self.autopilot) {
            let steers = !i.look && i.turn != [0.; 2];
            if steers || i.axes != Vec3::ZERO || i.roll != 0. {
                self.autopilot = false;
            } else {
                i.brake |= self.slip().length() > 0.03 || self.flight.omega.length() > 0.004;
            }
        }
        // Blown apart, it drifts and turns like its pieces do. A player at the helm can
        // still save it.
        self.reeling = (self.reeling - DT).max(0.);
        let reels = self.reeling > 0. && self.slot != 0 && stick.is_none();
        if reels {
            self.flight.goal = None;
        } else if let Some(i) = self.enemy_helm() {
            stick = Some((i, 1., Quat::IDENTITY));
        }
        self.flight.man(stick.is_some());
        self.flight.finesse = stick.map_or(1., |s| s.1);
        self.keep_lock();
        self.flight.view = stick.map_or(Quat::IDENTITY, |s| s.2);
        let flight_input = if let Some((mut i, _, view)) = stick {
            // Everything is relative to the picture the pilot is flying by.
            if view != Quat::IDENTITY {
                i.axes = (view * i.axes).round();
            }
            if i.look {
                i.turn = [0.; 2];
            }
            if i.turn != [0.; 2] {
                // Taking the stick ends any automatic turn.
                self.follow = false;
            }
            i
        } else {
            let f = &self.flight;
            let moving = f.velocity.length() > 0.03 || f.omega.length() > 0.004;
            Input {
                brake: self.autopilot && moving && !reels,
                ..Default::default()
            }
        };
        if custom {
            self.muster();
        }
        let f = &self.flight;
        let before = (f.attitude, f.velocity, f.omega);
        // The autopilot would push against the clamps to get back on its heading.
        let fixed = self.fixed();
        let flight_input = if fixed {
            self.flight.goal = None;
            Input::default()
        } else {
            flight_input
        };
        if custom {
            if reels {
                self.rig.idle();
            } else {
                self.flight.drive(flight_input, &mut self.rig, DT);
            }
            self.run_systems();
            self.defend();
            self.supply();
            self.flight.coast(DT);
        } else {
            self.flight.advance(
                flight_input,
                self.ship.live(Device::Propulsion),
                self.ship.live(Device::Boost),
                DT,
            );
        }
        // Leaks push the ship too, so this comes before measuring its motion.
        self.cool_seams();
        self.breathe();
        self.step_fires();
        if fixed {
            (self.flight.velocity, self.flight.omega) = (before.1, before.2);
        }
        self.carry_pieces();
        self.step_drones();
        self.step_bots();
        self.step_arm();
        let motion = self.flight.since(before.0, before.1, before.2);
        self.sway(motion.push());
        self.step_items(&motion);
        self.step_limbs(&motion);
        self.step_foam(&motion);
        motion
    }
    /// Whether this ship is only a hull that drifts, with nothing aboard that could
    /// still do anything and nobody there to see it.
    fn lifeless(&self) -> bool {
        let here = |slot: usize| slot == self.slot;
        let empty = match &self.cabin {
            Some(c) => c.still(&self.hatches),
            // The rooms have to be worked out once. An asteroid has none.
            None => self.design.as_ref().is_some_and(|d| d.parts.is_empty()),
        };
        empty
            && !self.foes.iter().any(|f| here(f.person.slot))
            && !self.fixed()
            && self.fires.is_empty()
            && self.fleet.all.is_empty()
            && self.arm.is_none()
            && (self.derelict || self.ship.pods.iter().all(|p| p.wrecked))
    }
    /// One tick of a ship like that. Holes are not measured until somebody comes aboard.
    fn drift_on(&mut self) -> crate::flight::Motion {
        let f = &mut self.flight;
        let before = (f.attitude, f.velocity, f.omega);
        f.man(false);
        f.coast(DT);
        self.cool_seams();
        self.carry_pieces();
        let motion = self.flight.since(before.0, before.1, before.2);
        self.step_items(&motion);
        self.step_limbs(&motion);
        self.step_foam(&motion);
        motion
    }
    /// Someone at a console: whether it still works, and aiming a gun.
    fn work_station(&mut self, i: Input) {
        if let Mode::Console(r) = self.mode {
            let working = self.active().is_some_and(|i| self.working(i, r));
            if !working {
                self.mode = Mode::Suit;
            } else if r == Role::Weapons {
                if let Some(k) = self.gunner() {
                    if self.guiding().is_some() {
                        self.steer(i.turn);
                    }
                    let still = self.guiding().is_some();
                    let g = &mut self.guns[k];
                    if !still && self.ship.live_at(g.device(), self.ship.pods[g.pod].spec.id) {
                        g.swing(i.turn);
                        if !g.outside {
                            self.head = g.orientation();
                        }
                    }
                    if i.trigger {
                        self.hold();
                    }
                }
            }
        }
    }
}
/// Half the height of what the sensor station shows, at a distance of one: 38 degrees in all.
pub const SCOPE: f32 = 0.344_33;
