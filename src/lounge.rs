//! The viewing room: screens on every wall that has no door in it, and seats to
//! strap into while the ship maneuvers. Two screens side by side can be used as one.
use crate::{
    camera::{Desk, Feed, Monitor, SCREENS},
    modules::System,
    sensors::Page,
    ship::Role,
    sim::{Mode, Sim, Tool, RADIUS},
};
use glam::Vec3;
/// Chairs in a room.
pub const SEATS: usize = 6;
/// Half the width of a chair, in cells.
const CHAIR: f32 = 8.;
/// What the screens of a room are set to. Two to a wall, left to right for someone
/// facing it: the front wall, then starboard, aft and port.
#[derive(Clone, Copy, Debug)]
pub struct Walls {
    /// By place in `Sim::feeds`.
    pub feed: [u8; 8],
    /// Walls whose two screens show one picture, which is that of the left one.
    pub joined: [bool; 4],
}
impl Default for Walls {
    fn default() -> Self {
        Self {
            // The front wall is one screen, so its right half waits with the last.
            feed: [0, 7, 1, 2, 3, 4, 5, 6],
            joined: [true, false, false, false],
        }
    }
}
/// A screen as it is now: its wall, which half that starts at, and where it is.
#[derive(Clone, Copy, Debug)]
pub struct Screen {
    pub wall: usize,
    pub half: usize,
    pub joined: bool,
    pub at: Monitor,
}
impl Sim {
    /// Every screen in the viewing room `pod`, the ones in front first.
    pub fn wall_screens(&self, pod: usize) -> Vec<Screen> {
        let p = &self.ship.pods[pod];
        let mut out = Vec::new();
        for (wall, pair) in p.mount.walls.iter().enumerate() {
            if let ([Some(a), Some(b)], true) = (pair, p.walls.joined[wall]) {
                let mut at = *a;
                at.size.x = (b.corner - a.corner).dot(a.across) + b.size.x;
                out.push(Screen {
                    wall,
                    half: 0,
                    joined: true,
                    at,
                });
                continue;
            }
            for (half, at) in pair.iter().enumerate() {
                out.extend(at.map(|at| Screen {
                    wall,
                    half,
                    joined: false,
                    at,
                }));
            }
        }
        out.truncate(SCREENS);
        out
    }
    /// The viewing room someone is in, on foot or strapped in.
    pub fn viewing(&self) -> Option<usize> {
        match self.screen_room() {
            (Some(pod), Desk::Viewing) => Some(pod),
            _ => None,
        }
    }
    /// What screen `k` of the room shows, and its place in the list of pictures.
    pub(crate) fn wall_feed(&self, k: usize) -> Option<(usize, Feed)> {
        let pod = self.viewing()?;
        let s = *self.wall_screens(pod).get(k)?;
        let all = self.feeds(Desk::Viewing);
        let n = self.ship.pods[pod].walls.feed[2 * s.wall + s.half] as usize;
        let n = n.checked_rem(all.len())?;
        Some((n, all[n]))
    }
    /// Pages of the sensor station that are up in the room someone is in.
    pub fn wall_pages(&self) -> Vec<Page> {
        let Some(pod) = self.viewing() else {
            return Vec::new();
        };
        let all = (0..self.wall_screens(pod).len()).filter_map(|k| self.wall_feed(k));
        all.filter_map(|(_, f)| match f {
            Feed::Page(p) if self.lit(f) => Some(p),
            _ => None,
        })
        .collect()
    }
    /// Whether a page is on the glass of the station, or on any wall of the ship.
    pub(crate) fn page_open(&self, page: Page) -> bool {
        let rooms = self.ship.pods.iter().enumerate();
        let mut rooms = rooms.filter(|(_, p)| p.system == System::Viewing);
        self.nav.page == page || {
            let all = self.feeds(Desk::Viewing);
            rooms.any(|(i, p)| {
                self.wall_screens(i).iter().any(|s| {
                    let n = p.walls.feed[2 * s.wall + s.half] as usize;
                    let n = n.checked_rem(all.len());
                    n.is_some_and(|n| all[n] == Feed::Page(page))
                })
            })
        }
    }
    /// The screen in the middle of the view, by its number.
    pub fn aimed_screen(&self) -> Option<usize> {
        let pod = self.viewing()?;
        let d = self.basis()[0];
        let hit = self.hull.pick(self.pos, d)?;
        let far = self.pos.distance(hit);
        self.wall_screens(pod).iter().position(|s| {
            let m = &s.at;
            let n = m.across.cross(m.down);
            let t = (m.corner - self.pos).dot(n) / d.dot(n);
            let r = self.pos + d * t - m.corner;
            let (u, v) = (r.dot(m.across), r.dot(m.down));
            // Nothing in between, such as the back of a chair.
            let clear = t > 0. && (far - t).abs() < 2.5;
            clear && u >= 0. && u < m.size.x && v >= 0. && v < m.size.y
        })
    }
    /// The chair in reach in the middle of the view: its room, and its number.
    pub fn aimed_seat(&self) -> Option<(usize, usize)> {
        let hit = self.hull.pick(self.pos, self.basis()[0])?;
        if self.mode != Mode::Suit || self.pos.distance(hit) > 44. {
            return None;
        }
        let pod = self.ship.tile_pod(hit)?;
        let mount = &self.ship.pods[pod].mount;
        let k = mount.seats.iter().position(|s| {
            s.is_some_and(|s| {
                let d = mount.facing.inverse() * (hit - s);
                d.x.abs().max(d.z.abs()) < CHAIR + 1. && d.y < 6. && d.y > -34.
            })
        })?;
        Some((pod, k))
    }
    /// Whether enough of a chair is left to hold somebody.
    fn seat_whole(&self, pod: usize, seat: Vec3) -> bool {
        let under = seat - self.ship.pods[pod].mount.facing * Vec3::Y * 15.;
        self.hull.get(under.floor().as_ivec3()) != 0
    }
    /// Whether whoever is strapped in here still has a chair.
    pub(crate) fn strapped(&self) -> bool {
        self.seat_whole(self.station, self.pos)
    }
    pub(crate) fn strap_in(&mut self, pod: usize, k: usize) {
        let mount = self.ship.pods[pod].mount;
        let Some(seat) = mount.seats[k] else { return };
        let taken = |m: &mut crate::encounter::Crew| {
            m.mode == Mode::Console(Role::Passenger) && m.pos.distance(seat) < CHAIR
        };
        if self.mate_aboard().is_some_and(taken) {
            return self.notify("SOMEONE IS SITTING THERE");
        }
        if !self.seat_whole(pod, seat) {
            return self.notify("THIS SEAT IS BROKEN");
        }
        if self.hull.solid_at(seat, RADIUS) {
            return self.notify("SEAT BLOCKED");
        }
        self.pos = seat;
        self.head = mount.facing;
        self.glance = [0.; 2];
        self.velocity = Vec3::ZERO;
        self.carry = None;
        self.grab = None;
        self.tool = Tool::Hands;
        self.station = pod;
        self.mode = Mode::Console(Role::Passenger);
        self.notify("STRAPPED IN");
    }
    /// The screen in view, if it can be set. Says why not.
    fn screen_to_set(&mut self) -> Option<(usize, Screen)> {
        let pod = self.viewing()?;
        let k = self.aimed_screen()?;
        if !self.ship.picture(pod) {
            self.notify("THE SCREENS ARE DEAD");
            return None;
        }
        Some((pod, self.wall_screens(pod)[k]))
    }
    /// Show the picture `by` places further along the list on the screen in view.
    pub(crate) fn turn_channel(&mut self, by: i32) {
        let n = self.feeds(Desk::Viewing).len();
        let now = self.aimed_screen().and_then(|k| self.wall_feed(k));
        match now {
            Some((k, _)) => self.set_channel((k as i32 + by).rem_euclid(n as i32) as usize),
            None => self.notify("NO CAMERAS"),
        }
    }
    pub(crate) fn set_channel(&mut self, n: usize) {
        let Some((pod, s)) = self.screen_to_set() else {
            return;
        };
        let Some(&f) = self.feeds(Desk::Viewing).get(n) else {
            return self.notify("NO SUCH CAMERA");
        };
        self.ship.pods[pod].walls.feed[2 * s.wall + s.half] = n as u8;
        self.notify(self.feed_name(n, f));
    }
    /// Make one screen of the two on a wall, or two again.
    pub(crate) fn join_screens(&mut self) {
        let Some((pod, s)) = self.screen_to_set() else {
            return;
        };
        let p = &mut self.ship.pods[pod];
        if p.mount.walls[s.wall].iter().any(|m| m.is_none()) {
            return self.notify("THERE IS A DOOR BESIDE IT");
        }
        let w = &mut p.walls;
        w.joined[s.wall] = !s.joined;
        if !s.joined && s.half == 1 {
            // The one that was picked fills the wall.
            w.feed.swap(2 * s.wall, 2 * s.wall + 1);
        }
        self.notify(if s.joined {
            "TWO SCREENS"
        } else {
            "DOUBLE SCREEN"
        });
    }
}
