//! Runs without winit, Bevy, or a GPU. Simulation time advances only via step().
use super::{
    flight::{Flight, Input},
    modules::System,
    ship::{Device, Role, Ship, MANIFEST},
    Volume,
};
use glam::{IVec3, Quat, Vec3};
pub const DT: f32 = 1. / 60.;
pub const MID: Vec3 = Vec3::new(96., 64., 160.);
pub(crate) const RADIUS: f32 = 5.2;
/// Strongest zoom, and the one a single key gives.
const ZOOM: f32 = 10.;
const QUICK: f32 = 4.;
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
    Weld,
}
pub struct Sim {
    /// Which crew member this is. The second one is in `mate`.
    pub id: usize,
    pub mate: Option<Box<crate::encounter::Crew>>,
    /// Set while two people fight it out.
    pub duel: Option<crate::duel::Duel>,
    /// This tick's controls.
    pub(crate) input: Input,
    /// The trigger is still down from the click that took a gun.
    pub(crate) latched: bool,
    pub tool: Tool,
    /// Tools on the belt: laser, foam, saw and welder.
    pub kit: [bool; 4],
    /// What the ship is locked onto, and whether its nose follows that.
    pub lock: Option<crate::track::Target>,
    pub follow: bool,
    /// How far a seated crew member has turned to look, left and up.
    pub glance: [f32; 2],
    /// Magnification asked for, and what the view has eased to.
    pub zoom: f32,
    pub power: f32,
    /// Where the crew was looking from. Going elsewhere resets the zoom.
    pub(crate) outlook: (Mode, bool),
    pub guns: Vec<crate::gunnery::Turret>,
    pub name: &'static str,
    /// The ship the crew came on.
    pub mine: bool,
    /// Which of the two hulls on the GPU this is.
    pub slot: usize,
    /// Holds still by itself. Ends when someone takes the helm.
    pub autopilot: bool,
    /// Bricks of the hull that are not empty.
    pub shell: Vec<IVec3>,
    /// Seconds until damaged parts are checked for loose pieces.
    pub(crate) cracked: f32,
    /// The ship the crew is not on.
    pub other: Option<Box<crate::encounter::Vessel>>,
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
    pub crew: crate::locker::Crew,
    pub beam: f32,
    pub(crate) breaker_up: bool,
    pub buffered: bool,
    pub hatches: Vec<crate::hatch::Hatch>,
    pub hull: Volume,
    pub(crate) blueprint: Vec<u8>,
    pub ship: Ship,
    pub flight: Flight,
    pub pos: Vec3,
    pub velocity: Vec3,
    pub head: Quat,
    pub mode: Mode,
    pub assist: bool,
    pub footing: crate::suit::Footing,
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
        s
    }
    pub fn from_design(design: &crate::parts::Design) -> Self {
        let b = crate::yard::assemble(design);
        let mut s = Self::assemble(b.ship, b.hull, b.hatches);
        s.flight.pivot = b.center;
        s.pos = b.spawn;
        s.items = b.items;
        s.slots = b.slots;
        s.design = Some(design.clone());
        s.message = "CLICK HELM GRIP TO FLY   /   F2 RETURNS TO THE SHIPYARD".into();
        s.ship.generate(s.sun());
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
            .filter(|(_, p)| p.spec.role == Role::Weapons)
            .map(|(i, p)| {
                let kind = match p.system {
                    // The stock ship does not name its systems.
                    System::None => System::Railgun,
                    s => s,
                };
                crate::gunnery::Turret::new(i, p.mount.seat, p.mount.facing, kind)
            })
            .collect();
        Self {
            id: 0,
            mate: None,
            duel: None,
            input: Input::default(),
            latched: false,
            guns,
            name: "YOUR SHIP",
            mine: true,
            slot: 0,
            autopilot: false,
            shell: crate::encounter::shell(&hull),
            cracked: 0.,
            other: None,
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
            slots: Vec::new(),
            carry: None,
            cabin: None,
            damaged: false,
            tool: Tool::Hands,
            kit: [true; 4],
            lock: None,
            follow: false,
            glance: [0.; 2],
            zoom: 1.,
            power: 1.,
            outlook: (Mode::Suit, false),
            debris: Default::default(),
            foam: Default::default(),
            weld: Default::default(),
            crew: Default::default(),
            beam: 0.,
            breaker_up: true,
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
        self.guns.iter().position(|g| g.pod == pod)
    }
    /// Recheck wiring and mass after the hull changes.
    pub fn survey(&mut self) {
        self.damaged = true;
        self.shell = crate::encounter::shell(&self.hull);
        self.ship.inspect(&self.hull);
        if self.design.is_some() {
            self.ship.generate(self.sun());
        }
        self.ship.solve(0.);
        if self.design.is_some() {
            self.weigh();
        }
    }
    fn grab(&mut self, pod: usize, engaged: bool) {
        if let Some(l) = self.ship.pods[pod].mount.lever {
            crate::ship::lever(&mut self.hull, l, engaged);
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
            Some(n) if role == Role::Nav => !matches!(self.hull.get(n.console), 0 | 14),
            _ => p.terminal,
        }
    }
    pub fn use_station(&mut self) {
        if let Mode::Console(r) = self.mode {
            if matches!(r, Role::Bridge | Role::Weapons) {
                if let Some(i) = self.active() {
                    self.grab(i, false);
                }
            }
            self.mode = Mode::Suit;
            self.glance = [0.; 2];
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
        if matches!(r, Role::Bridge | Role::Weapons | Role::Nav) {
            if self.hull.solid_at(seat, RADIUS) {
                self.notify("SEAT BLOCKED");
                return;
            }
            self.pos = seat;
            self.head = self
                .guns
                .iter()
                .find(|g| g.pod == i)
                .filter(|_| nav.is_none())
                .map_or(nav.map_or(Quat::IDENTITY, |n| n.facing), |g| {
                    g.orientation()
                });
            self.glance = [0.; 2];
            if nav.is_none() {
                self.grab(i, true);
            }
            if r == Role::Bridge && self.autopilot {
                self.autopilot = false;
            }
        }
        self.carry = None;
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
        if !crate::ship::screen(m) {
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
            .flat_map(|p| [p.mount.panel, p.mount.nav.map(|n| n.panel)])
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
                self.touch_radar();
                return;
            }
            // Getting up from the helm takes F, so a stray click is harmless.
            Mode::Console(Role::Bridge) => return,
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
            self.notify("SEAM CUT   /   HOLD FOAM ON IT TO TACK");
            return;
        }
        match self.tool {
            Tool::Hands => {}
            // These run for as long as the trigger is held.
            Tool::Foam | Tool::Weld => return,
            _ => return self.edit(),
        }
        if self.handle() {
            return;
        }
        if let Some(at) = self.aimed_locker() {
            self.crew.changing = match self.crew.changing {
                Some(_) => None,
                None => Some((0., at)),
            };
            return;
        }
        if let Some(pod) = self.aimed_switch() {
            return self.touch_switch(pod);
        }
        let Some((m, p)) = self.point() else { return };
        if (crate::ship::screen(m) || (19..=21).contains(&m)) && self.clumsy() {
            return;
        }
        match m {
            15 | 18 | 19 | 21 => self.use_station(),
            // Contacts can be picked from the glass without sitting down.
            26 => {
                if !self.touch_radar() {
                    self.use_station()
                }
            }
            20 => {
                if self.ship.tripped {
                    self.ship.reset()
                } else {
                    self.ship.tripped = true
                }
                self.ship.solve(0.);
                self.sync_breaker();
            }
            27 => {
                let row = self.panel_at(m, p).and_then(|q| q.locate(p));
                let whole = self.facing().is_some_and(|i| self.ship.pods[i].terminal);
                if let Some((_, v)) = row.filter(|_| whole) {
                    self.touch_valve(v.max(0.) as usize);
                }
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
            _ if matches!(self.focus(), Some(Role::Bridge | Role::Nav)) => self.use_station(),
            _ => {}
        }
    }
    /// Contact on the radar screen under the crosshair.
    pub fn radar_aim(&self) -> Option<crate::track::Target> {
        let (m, p) = self.point().filter(|p| p.0 == 26)?;
        let (u, v) = self.panel_at(m, p)?.locate(p)?;
        self.radar_pick(u, v)
    }
    fn touch_radar(&mut self) -> bool {
        let target = self.radar_aim().filter(|_| self.sensing());
        if target.is_some() {
            self.set_lock(target);
        }
        target.is_some()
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
            .split(&mut self.hull, &self.flight, self.ship.anchor, self.slot);
        self.survey();
    }
    /// Cut with the laser.
    pub fn edit(&mut self) {
        if self.mode != Mode::Suit {
            return;
        }
        let d = self.basis()[0];
        self.beam = 0.16;
        // Across a gap the cutter reaches the other ship.
        if self.strike(self.pos, d, 108.).is_some_and(|h| h.other) {
            self.visit(|s| s.edit());
            self.notify(format!(
                "CUTTING   /   {}",
                self.other.as_ref().unwrap().name
            ));
            return;
        }
        let Some(hit) = self.hull.pick(self.pos, d) else {
            return;
        };
        if self.pos.distance(hit) > 108. {
            self.notify("CUTTER RANGE 5.4 M");
            return;
        }
        let tough = self.ship.toughness(hit);
        let n = self
            .hull
            .cut(hit, hit + d * (17. / tough), self.radius / tough.sqrt());
        if n > 0 {
            self.fracture();
        }
        self.hull.discard_undo();
        self.survey();
        self.notify(format!("CUT  /  {n} CELLS"));
    }
    pub fn step(&mut self, i: Input) {
        if self.paused || self.help {
            return;
        }
        self.input = i;
        self.tick();
    }
    /// One tick of both ships and of everyone aboard, with controls already set.
    pub(crate) fn tick(&mut self) {
        self.timer += DT;
        self.debris.step(DT);
        self.each_crew(|s| {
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
        self.step_ordnance();
        self.step_crewed();
        if self.mate.is_some() && self.mate_aboard().is_none() {
            self.swap_crew();
            self.step_crewed();
            self.swap_crew();
        } else {
            self.visit(|s| {
                s.step_vessel();
            });
            self.report();
        }
        self.collide();
    }
    /// One tick of a ship with people on it.
    fn step_crewed(&mut self) {
        self.all_aboard(|s| s.look_about(s.input));
        let motion = self.step_vessel();
        self.all_aboard(|s| {
            s.step_weld(s.input);
            s.step_crew();
            s.sense();
            if s.mode == Mode::Suit {
                s.step_suit(s.input, &motion);
            }
        });
        self.report();
    }
    /// Half the height of the view at unit distance.
    pub fn lens(&self) -> f32 {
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
    fn focus_view(&mut self) {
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
    fn look_about(&mut self, i: Input) {
        let (base, free) = match self.mode {
            Mode::Console(Role::Bridge) => (Quat::IDENTITY, i.look),
            Mode::Console(Role::Nav) => {
                let nav = self.active().and_then(|p| self.ship.pods[p].mount.nav);
                (nav.map_or(Quat::IDENTITY, |n| n.facing), true)
            }
            _ => return,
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
        self.head = (base * Quat::from_rotation_y(*x) * Quat::from_rotation_x(*y)).normalize();
    }
    /// One tick of the ship itself and of everything aboard but the crew.
    pub(crate) fn step_vessel(&mut self) -> crate::flight::Motion {
        self.settle();
        let mut jam = false;
        let crowd: Vec<Vec3> = self.crowd().collect();
        for h in &mut self.hatches {
            jam |= h.advance(&mut self.hull, &mut self.blueprint, &crowd);
        }
        if jam {
            self.announce("HATCH OBSTRUCTED / REVERSING")
        }
        for g in &mut self.guns {
            g.cooldown = (g.cooldown - DT).max(0.);
            if g.pulse > 0. {
                g.pulse = (g.pulse - DT).max(0.);
                if g.pulse == 0. && g.kind != System::Chaingun {
                    let id = self.ship.pods[g.pod].spec.id;
                    self.ship.set_load(g.device(), id, 0.);
                }
            }
        }
        let custom = self.design.is_some();
        if custom {
            self.ship.generate(self.sun());
        }
        let trip = self.ship.tripped;
        self.ship.solve(DT);
        if !trip && self.ship.tripped {
            self.announce("TRIPPED  /  RESET AT POWER")
        }
        self.sync_breaker();
        self.all_aboard(|s| s.work_station(s.input));
        let mut stick = None;
        self.all_aboard(|s| {
            if s.mode == Mode::Console(Role::Bridge) {
                stick = Some((s.input, s.power));
            }
        });
        self.flight.man(stick.is_some());
        self.flight.finesse = stick.map_or(1., |s| s.1);
        self.keep_lock();
        let flight_input = if let Some((mut i, _)) = stick {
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
                brake: self.autopilot && moving,
                ..Default::default()
            }
        };
        if custom {
            self.muster();
        }
        let f = &self.flight;
        let before = (f.attitude, f.velocity, f.omega);
        if custom {
            self.flight.drive(flight_input, &mut self.rig, DT);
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
        self.breathe();
        let motion = self.flight.since(before.0, before.1, before.2);
        self.step_items(&motion);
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
                        g.yaw = (g.yaw - i.turn[0]).clamp(-0.70, 0.70);
                        g.pitch = (g.pitch - i.turn[1]).clamp(-0.51, 0.60);
                        self.head = g.orientation();
                    }
                    if i.trigger {
                        self.hold();
                    }
                }
            }
        }
    }
}
