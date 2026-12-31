//! Cameras on the hull, and the screens at the helm that show them. The bridge
//! has no windows, so this is all the pilot sees. The robot arm and the weapons
//! are worked the same way, from desks of their own.
use crate::{
    editor::LENS,
    modules::System,
    sensors::{Page, PAGES},
    ship::Role,
    sim::{Mode, Sim},
};
use glam::{Quat, Vec2, Vec3};
/// Screen cells that show a camera.
pub const MATERIAL: u8 = 29;
/// Most cameras a ship can have. Each has a small screen of its own.
pub const MOST: usize = 6;
/// The large screen, then the small ones down the left and the right.
pub const SCREENS: usize = MOST + 1;
/// One screen. `corner` is the top left as seen by the pilot, `size` in cells.
#[derive(Clone, Copy, Debug, Default)]
pub struct Monitor {
    pub corner: Vec3,
    pub across: Vec3,
    pub down: Vec3,
    pub size: Vec2,
}
/// Which way up a camera is, looking along `way`. Level with the deck if it can
/// be, or else with the bow at the top.
pub fn level(way: Vec3) -> Quat {
    let up = if way.y.abs() > 0.9 {
        Vec3::NEG_Z
    } else {
        Vec3::Y
    };
    let right = way.cross(up).normalize();
    let up = right.cross(way);
    Quat::from_mat3(&glam::Mat3::from_cols(right, up, -way)).normalize()
}
/// Something that sends a picture to the screens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Feed {
    /// A camera on the hull, by pod.
    Hull(usize),
    /// The one at the wrist of the robot arm.
    Wrist,
    /// The one on a weapon, by its place in `Sim::guns`. While a torpedo is
    /// being steered, its launcher shows the picture from that.
    Gun(usize),
    /// The one in the nose of a drone, by its place in the fleet.
    Drone(usize),
    /// A page of the sensor station.
    Page(Page),
    /// The camera in a room, by pod.
    Room(usize),
}
/// A desk with screens.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Desk {
    Helm,
    Arm,
    Guns,
    Drones,
    /// The walls of a viewing room.
    Viewing,
}
impl Sim {
    /// Pods of the cameras at the helm, in the order of their number keys. Those
    /// facing forward come first, and those inside a hangar last.
    pub fn cameras(&self) -> Vec<usize> {
        let mut all = self.all_cameras();
        all.truncate(MOST);
        all
    }
    fn all_cameras(&self) -> Vec<usize> {
        let pods = &self.ship.pods;
        let mut all: Vec<usize> = (0..pods.len())
            .filter(|&i| pods[i].system == System::Camera)
            .collect();
        all.sort_by_key(|&i| (pods[i].inside, pods[i].facing != glam::IVec3::NEG_Z));
        all
    }
    /// What the number keys show at a desk.
    pub fn feeds(&self, desk: Desk) -> Vec<Feed> {
        if desk == Desk::Guns {
            return self.armament().take(MOST).map(Feed::Gun).collect();
        }
        if desk == Desk::Drones {
            let n = self.fleet.all.len().min(MOST);
            return (0..n).map(Feed::Drone).collect();
        }
        if desk == Desk::Viewing {
            // Everything there is. Hull cameras come first, as at the helm.
            let hull = self.cameras().into_iter().map(Feed::Hull);
            let nav = self.ship.pods.iter().any(|p| p.mount.nav.is_some());
            let pages = PAGES.iter().filter(|_| nav).map(|p| Feed::Page(p.0));
            let rooms = self.ship.eyes.iter().map(|e| Feed::Room(e.pod));
            let all = hull.chain(pages).chain(self.first_feed());
            let all = all.chain(self.feeds(Desk::Guns));
            return all.chain(self.feeds(Desk::Drones)).chain(rooms).collect();
        }
        if desk == Desk::Helm {
            return self.cameras().into_iter().map(Feed::Hull).collect();
        }
        // Whoever works the arm wants to see where it puts things.
        let mut all = self.all_cameras();
        all.sort_by_key(|&i| !self.ship.pods[i].inside);
        let hull = all.into_iter().map(Feed::Hull);
        self.first_feed()
            .into_iter()
            .chain(hull)
            .take(MOST)
            .collect()
    }
    /// The room that somebody on foot is in, or the desk in it that they are closest to.
    fn desk(&self) -> Option<usize> {
        let room = self.bay()?;
        let far = |i: &usize| {
            let at = self.ship.pods[*i].mount.seat - self.pos;
            (at.length_squared() * 16.) as i64
        };
        let mut all: Vec<usize> = (0..self.ship.pods.len())
            .filter(|i| {
                let p = &self.ship.pods[*i];
                p.host == Some(room) && p.mount.monitors.is_some()
            })
            .collect();
        all.sort_by_key(far);
        all.first().copied().or(Some(room))
    }
    /// The room whose screens are lit up: the arm or weapons station for somebody
    /// in it, or else the helm.
    pub fn screen_room(&self) -> (Option<usize>, Desk) {
        let here = match self.mode {
            Mode::Suit => self.desk(),
            Mode::Console(Role::Arm | Role::Weapons | Role::Drone | Role::Passenger) => {
                self.active()
            }
            _ => None,
        };
        let system = here.map(|i| self.ship.pods[i].system);
        match (self.mode, system) {
            (_, Some(System::ArmStation)) => (here, Desk::Arm),
            (_, Some(System::DroneStation)) => (here, Desk::Drones),
            (_, Some(System::Viewing)) => (here, Desk::Viewing),
            (Mode::Console(Role::Weapons), _) | (_, Some(System::WeaponsStation)) => {
                (here, Desk::Guns)
            }
            _ => {
                let mut pods = self.ship.pods.iter();
                (pods.position(|p| p.system == System::Helm), Desk::Helm)
            }
        }
    }
    pub fn monitors(&self) -> Option<[Monitor; SCREENS]> {
        let (room, desk) = self.screen_room();
        if desk == Desk::Viewing {
            let all = self.wall_screens(room?);
            return Some(std::array::from_fn(|k| {
                all.get(k).map_or(Monitor::default(), |s| s.at)
            }));
        }
        self.ship.pods[room?].mount.monitors
    }
    /// Whether a camera sends a picture. It takes a working helm to show it.
    pub fn on_air(&self, camera: usize) -> bool {
        let p = &self.ship.pods[camera];
        let room = self.screen_room().0;
        p.terminal && p.connected && room.is_some_and(|h| self.ship.picture(h))
    }
    /// Where a picture is taken from and which way it looks. None when it is dark.
    pub fn sees(&self, f: Feed) -> Option<(Vec3, Quat)> {
        match f {
            Feed::Hull(i) => self.on_air(i).then(|| self.ship.pods[i].view),
            Feed::Wrist => {
                let room = self.screen_room().0;
                let lit = self.arm_live() && room.is_some_and(|h| self.ship.picture(h));
                self.wrist_view().filter(|_| lit)
            }
            Feed::Drone(k) => self.drone_view(k),
            Feed::Room(pod) => self.room_view(pod),
            Feed::Page(_) => None,
            Feed::Gun(k) => {
                let g = &self.guns[k];
                let room = self.screen_room().0;
                let lit = room.is_some_and(|h| self.ship.picture(h));
                let nose = self.nose().filter(|_| self.gunner() == Some(k));
                let p = &self.ship.pods[g.pod];
                nose.or((p.terminal && p.connected).then(|| g.view()))
                    .filter(|_| lit)
            }
        }
    }
    /// Whether a screen has something to show for it.
    pub fn lit(&self, f: Feed) -> bool {
        match f {
            Feed::Page(_) => self.screen_room().0.is_some_and(|r| self.ship.picture(r)),
            _ => self.sees(f).is_some(),
        }
    }
    /// Working by the screens rather than looking out over a console.
    pub fn on_screens(&self) -> bool {
        matches!(
            self.mode,
            Mode::Console(Role::Bridge | Role::Arm | Role::Weapons | Role::Drone)
        ) && self.monitors().is_some()
    }
    /// What each screen shows: the large one, and then the small ones.
    pub fn shown(&self, screen: usize) -> Option<(usize, Feed)> {
        let desk = self.screen_room().1;
        if desk == Desk::Viewing {
            return self.wall_feed(screen);
        }
        let n = if screen == 0 { self.camera } else { screen - 1 };
        self.feeds(desk).get(n).map(|f| (n, *f))
    }
    /// The hull camera on the large screen.
    pub fn watching(&self) -> Option<usize> {
        match self.shown(0)?.1 {
            Feed::Hull(i) => Some(i),
            _ => None,
        }
    }
    /// Which way the pilot is looking in ship axes: along the chosen camera.
    pub fn outlook(&self) -> Quat {
        let camera = self.watching().filter(|_| self.on_screens());
        camera.map_or(Quat::IDENTITY, |i| self.ship.pods[i].view.1)
    }
    /// Where the picture in front of the player is taken from, which way it
    /// faces, and half its height at unit distance. None when it is dark.
    pub fn sight(&self) -> Option<(Vec3, Quat, f32)> {
        if !self.on_screens() {
            return Some((self.pos, self.head, self.lens()));
        }
        let (eye, turn) = self.sees(self.shown(0)?.1)?;
        Some((eye, turn, LENS / self.power))
    }
    pub fn watch(&mut self, n: usize) {
        let all = self.feeds(self.screen_room().1);
        let Some(&f) = all.get(n) else {
            self.notify("NO SUCH CAMERA");
            return;
        };
        if matches!(f, Feed::Gun(k) if self.manned(k))
            || matches!(f, Feed::Drone(k) if self.flown(k))
        {
            self.notify("SOMEONE IS USING THAT ONE");
            return;
        }
        if n != self.camera {
            // The torpedo flies on by itself.
            self.cut_link();
        }
        self.camera = n;
        self.zoom = 1.;
        self.notify(self.feed_name(n, f));
    }
    pub(crate) fn next_camera(&mut self) {
        let n = self.feeds(self.screen_room().1).len();
        if n > 0 {
            self.watch((self.camera + 1) % n);
        }
    }
    /// Its key and the way it faces.
    pub fn feed_name(&self, n: usize, f: Feed) -> String {
        match f {
            Feed::Hull(i) => self.camera_name(n, i),
            Feed::Wrist => format!("{} ARM", n + 1),
            Feed::Gun(k) => format!("{} {}", n + 1, self.guns[k].nick()),
            Feed::Drone(_) => format!("{} DRONE", n + 1),
            Feed::Room(pod) => format!("{} {}", n + 1, self.room_name(pod)),
            Feed::Page(p) => {
                let name = PAGES.iter().find(|q| q.0 == p).map_or("", |q| q.1);
                format!("{} {name}", n + 1)
            }
        }
    }
    pub fn camera_name(&self, n: usize, pod: usize) -> String {
        let p = &self.ship.pods[pod];
        if p.inside {
            return format!("{} BAY", n + 1);
        }
        let way = p.facing;
        let side = crate::parts::SIDES.iter().find(|s| s.1 == way);
        format!("{} {}", n + 1, short(side.map_or("", |s| s.0)))
    }
}
/// Side names that fit a small screen.
pub(crate) fn short(side: &str) -> &'static str {
    match side {
        "fore" => "FORE",
        "aft" => "AFT",
        "port" => "PORT",
        "starboard" => "STBD",
        "up" => "UP",
        _ => "DOWN",
    }
}
