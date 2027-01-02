use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use glam::Vec3;
use nominal::{
    telly::Show,
    editor::{self, Editor},
    encounter::Link,
    figure::{self, Act, Clasp, Livery},
    items::Place,
    modules::System,
    ship::{Device, Role},
    sim::{Mode, Sim},
};
use std::sync::Arc;
use winit::window::Window;
mod chart;
mod desktop;
mod ears;
mod fx;
mod diagnostics;
mod graffiti;
mod heavens;
mod hud;
mod mic;
mod mixer;
mod placeholder;
mod portrait;
mod outline;
mod pace;
mod paint;
mod quads;
mod radar;
mod record;
mod renderer;
mod replay;
mod shower;
mod snapshot;
mod soundpage;
mod sounds;
mod styles;
mod tree;
mod workshop;
use renderer::Gpu;
#[derive(Resource)]
struct Game {
    sim: Sim,
    /// The sky on the other side of the wormhole, and where that is.
    beyond: std::sync::Mutex<Option<((usize, usize), heavens::Around)>>,
    overlay: bool,
    /// Whether the visor points out leaks.
    leak_vision: bool,
    /// How far the mouth of the friend is open, while they talk to this player.
    spoken: Option<f32>,
    /// Who of the crew talks right now, and over what.
    voices: Vec<(u32, String)>,
    /// Present while the shipyard is open. `sim` then holds the preview.
    yard: Option<Editor>,
    /// The next preview, while another thread is at work on it.
    build: Option<std::thread::JoinHandle<Sim>>,
    /// How far each switch nearby is thrown, by ship, pod and number. Only for show.
    thrown: std::collections::HashMap<(usize, usize, usize), f32>,
    /// The same for the hand controllers.
    leaning: std::collections::HashMap<(usize, usize, bool), [f32; 4]>,
    /// Trackballs: how far they had been rolled, and how they lie now.
    balls: std::collections::HashMap<(usize, usize), ([f32; 2], glam::Quat)>,
    /// How bright the inside of the own helmet is, and how much of the sun falls on it.
    glint: Option<(f32, [f32; 2])>,
    /// Sparks from welding.
    shower: shower::Shower,
    /// Sparks, smoke and blasts, and the streaks of this picture.
    fx: fx::Fx,
    streaks: Vec<[f32; 4]>,
    /// How everybody moves along, by their number.
    gaits: std::collections::HashMap<usize, Gait>,
    /// Where the tools of the surgeons are.
    tools: std::collections::HashMap<(usize, usize), Vec3>,
    /// What everybody that was seen wears, for arms and legs that came off them.
    coats: std::collections::HashMap<usize, (Livery, u32, u8)>,
    /// Stand-ins for the people who are there, in test pictures.
    lineup: Vec<Posed>,
    /// The style of each piece of wreckage, by its number, from the ship it was part of.
    styles: std::collections::HashMap<u32, u8>,
    /// Lines about the game on the network: a color and the text.
    notes: Vec<(u32, String)>,
    /// What the key that is held down will do, and how far that is.
    held: Option<(nominal::coop::Action, f32)>,
    /// The sensor station, for the one who sits there, and where it looks out from: the
    /// eye, and how far off its picture begins.
    nav: chart::Nav,
    scope: Option<((Vec3, glam::Quat), f32)>,
}
/// Rows of the View uniform: the other ships, the frame, the gun, the sight, then
/// everything that moves by itself.
const FLEET: usize = 13;
const FRAME: usize = FLEET + 1;
const GUN: usize = FRAME + 1;
const SIGHT: usize = GUN + 1;
const PARTS_AT: usize = SIGHT + 1;
/// Wreckage, torpedoes from several ships, weapons in hand, the robot arm, hull plates in
/// three parts each, and the airbridge.
const PIECES: usize = nominal::fracture::LIMIT
        + 2 * nominal::torpedo::SALVO
        + PEOPLE
        + nominal::bridge::MOST
        + 4
        + 3 * (PLATES + 1)
        + BOTS;
const BODIES: usize = PARTS_AT;
/// Rows of the tree of all that moves, two to a node.
/// Where the number of guns is, and the first of the loose things.
const GUNS_AT: usize = BODIES + 2;
const ITEMS_AT: usize = SYSTEMS + 1;
const NODE_ROWS: usize = 4 * (PIECES + GUNS + ITEMS + FOLK + HANDLES);
/// Most people to draw besides the one looking, and from how far, in cells.
const PEOPLE: usize = 9;
/// Switches drawn at once, the rows of their buffer, and how far off they show.
const HANDLES: usize = 48;
const FOLK_AT: usize = 1 + 6 * HANDLES;
/// People and empty suits together. More would not fit into the 16 KiB of a uniform.
const FOLK: usize = 14;
const HANDLE_ROWS: usize = FOLK_AT + FOLK * FOLK_ROWS;
/// Rows for each of the people, who come after the switches.
const FOLK_ROWS: usize = 7 + 3 * figure::COUNT;
/// How far somebody in a seat turns their head at most, in radians.
const NECK: f32 = 1.4;
/// Lost arms and legs that are drawn at once.
const STRAYS: usize = 4;
const SEEN: f32 = 220.;
/// Seconds that a switch takes to go over.
const THROW: f32 = 0.16;
/// The same for a heavy lever.
const HEAVE: f32 = 0.34;
/// Where a heavy lever is, part of the way up or down.
fn heave(now: f32, up: bool) -> f32 {
    let t = if up { now } else { 1. - now };
    let far = match t {
        t if t < 0.7 => (t / 0.7).powi(3),
        t => 1. - 0.09 * (std::f32::consts::PI * (t - 0.7) / 0.3).sin(),
    };
    if up {
        far
    } else {
        1. - far
    }
}
/// Hull plates on other people's backs that are drawn at once. The whole uniform has
/// to stay within 16 KiB.
const PLATES: usize = 4;
/// Repair bots and what is left of the plates that they carry, and the outlines on empty
/// suit racks, all together.
const BOTS: usize = 18;
const NEAR: f32 = 1200.;
const PANELS: usize = 16;
/// Guns drawn at once, on all ships together.
const GUNS: usize = 48;
/// Ships besides the one that the eye is on, rows for each, and rows of their buffer.
const REST: usize = nominal::encounter::SHIPS - 1;
const SHIP_ROWS: usize = 14;
const FLEET_ROWS: usize = REST * SHIP_ROWS + 3 * GUNS + 2 * HAZE;
/// Jets of air drawn at once.
const JETS: usize = 8;
/// Boxes of haze drawn at once.
const HAZE: usize = 8;
const SPARKS: usize = 64;
/// Rows of the View uniform in trace.wgsl.
const ROWS: usize = HOLE + 6 + heavens::ROWS + 5;
/// The wormhole, and what the sky is like on the other side.
const HOLE: usize = SPACE + heavens::ROWS + 2;
/// What the system looks like, where in it this is, and the light of its star.
const SPACE: usize = BEACONS + 7;
/// The same wherever the eye is. The sun and the lamps are balanced in the shader, so
/// nothing changes on the way through a hatch or out of a hangar.
const EXPOSURE: f32 = 1.;
/// Emergency lights that are lit.
const BEACONS: usize = MONITORS + 5 * (SCOPE + 1);
/// The glass of the sensor station while it looks outside is one more of them.
const SCOPE: usize = nominal::camera::SCREENS;
/// Screens at the helm: corner and state, two sides, camera, and its turn. The
/// last is the picture on the sensor station.
const MONITORS: usize = FEEDS + 7;
/// Which tiles have working screens.
const FEEDS: usize = EFFECTS + 1 + 2 * SPARKS;
/// Sparks.
const EFFECTS: usize = SYSTEMS + 1 + 3 * ITEMS + 2 * LAMPS;
/// Rows after the ones above: cfg, mid, num, seven of lights and two of frame.
const FIXED: usize = 12;
const SYSTEMS: usize = BODIES + FIXED + 3 * PANELS;
const ITEMS: usize = 56;
/// Cells on their way into a hull that can be drawn at once.
const CHIPS: usize = 28;
const LAMPS: usize = 4;
/// Leaks the visor can mark at once, and rows of the buffer that lists them.
const LEAKS: usize = 8;
const LEAK_ROWS: usize = OUTLINES + outline::ROWS;
/// What welding looks like, then the people that the life sensor shows.
const ARC: usize = MARKS_AT + 1 + MARKS;
const OUTLINES: usize = ARC + shower::ROWS;
/// Flight marks on the window share that buffer, since they move every frame too.
const MARKS_AT: usize = 1 + 2 * LEAKS;
const MARKS: usize = 8;
/// How a ship looks, as a number for the shader.
fn style(d: &Option<nominal::parts::Design>) -> f32 {
    d.as_ref().map_or(0., |d| d.style as f32)
}
/// 1 for a station with large blocks around it. If it has a ring, 2 and how far that has
/// turned.
fn works(d: &Option<nominal::parts::Design>, timer: f32) -> f32 {
    let has = |d: &nominal::parts::Design| match nominal::works::KINDS.get((d.works as usize).wrapping_sub(1)) {
        None => 0.,
        Some((_, _, None)) => 1.,
        Some(_) => 2. + nominal::works::turned(timer),
    };
    d.as_ref().map_or(0., has)
}
/// Radiator glow. In steps of a few percent, so slow warming does not restart
/// the image.
fn glow(coolant: f32) -> f32 {
    let g = ((coolant - 35.) / 85.).clamp(0., 1.2);
    (g * g * 40.).round() / 40.
}
/// Sixteen tiles to a float, which holds that many bits exactly.
fn mark(ship: &nominal::ship::Ship, a: &mut [[f32; 4]], on: impl Fn(u16) -> bool) {
    for (i, &pod) in ship.tiles.iter().enumerate() {
        if pod != u16::MAX && on(pod) {
            a[i / 64][i / 16 % 4] += (1 << (i % 16)) as f32;
        }
    }
}
fn lights(ship: &nominal::ship::Ship, a: &mut [[f32; 4]]) {
    mark(ship, a, |pod| ship.live(Device::Light(pod)));
}
/// Where the sun is, among the stars.
fn sun() -> Vec3 {
    Vec3::new(1., 0.95, 0.35).normalize()
}
/// What is kept of somebody from one picture to the next.
#[derive(Clone, Copy, Default)]
struct Gait {
    /// The ship they are on, and how they hold themselves and look there.
    slot: usize,
    posture: nominal::body::Posture,
    sight: glam::Quat,
    speed: Vec3,
    stride: f32,
    /// Whether they push what they hold, 1, or pull it along, -1.
    haul: f32,
    /// The floor they were on last, how far they have left it, and their slow kick.
    floor: Option<f32>,
    lift: f32,
    kick: f32,
    time: f32,
    mood: f32,
    open: f32,
    /// Seconds that a robot still beams, and how long nothing has happened to it.
    joy: f32,
    still: f32,
    bank: f32,
    /// What they are saying, and for how long they have.
    says: Option<nominal::talk::Chat>,
    since: f32,
    /// The fastest they fell since they left the floor, then how far they go down on
    /// landing, and for how long they have been back.
    fall: f32,
    sink: f32,
    landed: f32,
    /// The way their feet point, and how much they step to turn those.
    feet: Vec3,
    turning: bool,
    shuffle: f32,
    /// Places on a wall that each hand holds or goes for, where the hand is, both in
    /// cells of their ship, and how much of the arm follows.
    wall: [Option<Vec3>; 2],
    palm: [Vec3; 2],
    grasp: [f32; 2],
    /// How many things on their desk they have looked at, for how much longer they look
    /// at this one, and how far eyes and head have turned to it, right and up.
    glances: u32,
    watch: f32,
    eyes: glam::Vec2,
    neck: glam::Vec2,
    focus: f32,
    /// The hand on the trackball: how far that was rolled, how far the hand went along
    /// with it, how high it is lifted, where it goes to take hold again, and for how long
    /// the ball lay still.
    rolled: Option<[f32; 2]>,
    stroke: glam::Vec2,
    raised: f32,
    again: Option<glam::Vec2>,
    rest: f32,
}
impl Gait {
    /// Move the hand along with the ball. Once that has gone as far as a wrist does, the
    /// hand lifts, goes back and takes hold again.
    fn stroke_ball(&mut self, now: Option<[f32; 2]>, dt: Option<f32>) {
        use glam::Vec2;
        const REACH: f32 = 0.6;
        let was = std::mem::replace(&mut self.rolled, now);
        let Some(now) = now else {
            (self.stroke, self.raised, self.again) = (Vec2::ZERO, 0., None);
            return;
        };
        let Some(dt) = dt else {
            self.stroke = Vec2::from(now).clamp_length_max(REACH);
            return;
        };
        let was = was.unwrap_or(now);
        let by = [0, 1].map(|k| {
            let by = now[k] - was[k];
            by - (by / std::f32::consts::TAU).round() * std::f32::consts::TAU
        });
        let by = Vec2::from(by);
        self.rest = if by == Vec2::ZERO { self.rest + dt } else { 0. };
        if let Some(to) = self.again {
            self.stroke += (to - self.stroke).clamp_length_max(8. * dt);
            if self.stroke.distance(to) < 0.01 {
                self.again = None;
            }
        } else {
            self.stroke = (self.stroke + by).clamp_length_max(REACH);
            if self.stroke.length() > REACH - 0.01 && by != Vec2::ZERO {
                self.again = Some(-self.stroke * 0.7);
            } else if self.rest > 0.6 && self.stroke != Vec2::ZERO {
                self.again = Some(Vec2::ZERO);
            }
        }
        let up = self.again.is_some() as u8 as f32;
        self.raised += (up - self.raised).clamp(-9. * dt, 9. * dt);
    }
}
/// Somebody as they are drawn: their body, head, what they do, clothes and voxels.
#[derive(Clone, Copy)]
struct Posed {
    /// Nothing but the arms, for the one who looks out from between them.
    arms: bool,
    frame: nominal::body::Frame,
    head: glam::Quat,
    act: Act,
    livery: Livery,
    grain: i32,
    fur: u32,
    eyes: u32,
    /// The metal of the skull of a synth.
    skull: u32,
    /// On their tag, if they have one.
    name: &'static str,
    /// Nothing but this arm or leg, with its middle here.
    stray: Option<(nominal::body::Part, Vec3, glam::Quat)>,
}
/// A tool in somebody's hand: the middle of its model, its size and where it begins, and
/// what each hand has hold of.
type Wielded = (Vec3, glam::IVec3, usize, [Option<(Vec3, Clasp)>; 2]);
/// Whoever looks past it themselves has it farther out, where they can see it.
fn wield(eye: Vec3, head: glam::Quat, trunk: glam::Quat, tool: nominal::sim::Tool, own: bool) -> Option<Wielded> {
    let (size, at, middle) = nominal::arms::prop(tool)?;
    let under = nominal::arms::under(tool);
    let spot = match (own, under.is_some()) {
        (true, false) => Vec3::new(4.8, -4.5, -9.),
        (true, true) => Vec3::new(3.4, -4.8, -6.8),
        (_, false) => Vec3::new(2.6, -6.6, -7.),
        (_, true) => Vec3::new(0.6, -7., -3.6),
    };
    let mut spot = eye + head * spot;
    if !own {
        // Never out of reach, wherever they look.
        let from = eye + trunk * figure::SHOULDER;
        spot = from + (spot - from).clamp_length(3.6, figure::SPAN - 1.2);
    }
    let mid = spot + head * middle;
    let up = head * Vec3::Y;
    let left = under.map(|u| (spot + head * u, Clasp::Flat(up)));
    Some((mid, size, at, [Some((spot, Clasp::Round(up))), left]))
}
impl Game {
    /// Lines of grapples, dust and the ring to another place. A count, then two rows each.
    fn sparks(&self, a: &mut [[f32; 4]]) {
        let s = &self.sim;
        let mut n = 0;
        // Lines of grapples, from the hand to the hook. They are solid.
        let mut lines = Vec::new();
        let near = s.mate.iter().filter(|m| m.slot == s.slot).map(|m| (m.hook, nominal::body::Frame::new(m.pos, m.head, m.crew.posture)));
        let own = nominal::body::Frame::new(s.pos, s.head, s.crew.posture);
        let own = match s.onlooking() {
            true => own,
            false => nominal::body::Frame { eye: s.pos + s.head * Vec3::new(0., 0., -2.), trunk: s.head, ..own },
        };
        let own = std::iter::once((s.hook, own));
        for (h, frame) in own.chain(near) {
            let Some(to) = h.and_then(|h| s.hook_at(h)) else { continue };
            let from = figure::line(&frame, to);
            let way = (to - from).normalize_or_zero();
            lines.push((s.global(from - way * 1.5), s.global(to), 0.011, -60.));
            lines.push((s.global(to - way * 2.6), s.global(to), 0.045, -70.));
        }
        let mut add = |from: Vec3, to: Vec3, radius: f32, strength: f32| {
            if n < SPARKS {
                a[1 + 2 * n] = s.local(from).extend(radius * 20.).into();
                a[2 + 2 * n] = s.local(to).extend(strength).into();
                n += 1;
            }
        };
        for (from, to, wide, kind) in lines {
            add(from, to, wide, kind);
        }
        // Dust going by, in a tube around the ship. Slower than it would be, so
        // that it does not flicker.
        let speed = s.trip_speed();
        if speed > 4. {
            let way = s.trip_way();
            let (side, up) = way.any_orthonormal_pair();
            let roll = |k: u32| nominal::torpedo::noise(k.wrapping_mul(7919) + 13);
            let long = speed * 0.12;
            for k in 0..44 {
                let turn = roll(3 * k) * std::f32::consts::TAU;
                let out = 16. + 40. * roll(3 * k + 1);
                let far = 180.;
                let along = far * roll(3 * k + 2) - s.timer * speed.min(120.) * 1.7;
                let along = along.rem_euclid(far) - far * 0.5;
                let at = s.global(s.pos) + way * along;
                let at = at + (side * turn.cos() + up * turn.sin()) * out;
                add(at, at + way * long, 0.05, -1.4 * (speed / 120.).min(1.));
            }
        }
        a[0][0] = n as f32;
    }
    /// The nearest switches for trace.wgsl. Each eases over to where it was thrown in
    /// `dt` seconds, or is there at once without.
    /// Everybody but the one looking, as rows after the switches.
    fn folk(&mut self, dt: Option<f32>, rows: &mut [[u32; 4]]) {
        nominal::attire::tidy();
        let mut all = match self.lineup.is_empty() {
            true => self.gather(dt),
            false => self.lineup.clone(),
        };
        let eye = self.sim.eye().0;
        let far = |p: &Posed| p.frame.eye.distance_squared(eye);
        // The nearest, if there are too many of them.
        all.sort_by(|a, b| far(a).total_cmp(&far(b)));
        all.truncate(PEOPLE);
        if self.lineup.is_empty() {
            all.extend(self.strays());
            let mut suits = self.hung();
            suits.sort_by(|a, b| far(a).total_cmp(&far(b)));
            suits.truncate(FOLK - 1 - all.len().min(FOLK - 1));
            all.extend(suits);
            all.truncate(FOLK - 1);
        }
        rows[0][1] = (all.len() as f32).to_bits();
        // The last place is for a suit that only has a line around it, see contour() in
        // trace.wgsl.
        let traced = self.rack_ahead().map(|(rack, suit)| Self::empty(None, &rack, &suit));
        let places = (0..).zip(&all).chain(traced.iter().map(|p| (FOLK - 1, p)));
        for (at, p) in places {
            let a = &mut rows[FOLK_AT + at * FOLK_ROWS..][..FOLK_ROWS];
            let mut put = |i: usize, v: glam::Vec4| a[i] = v.to_array().map(f32::to_bits);
            let parts = figure::pose(&p.frame, p.head, &p.act, p.grain);
            // Arms are the last four. One that has nothing to do is not in view.
            let skip = if p.arms { parts.len() - 4 } else { 0 };
            let busy = |k: usize| !p.arms || p.act.sit.is_some() || p.act.grip[k % 2].is_some();
            let there = |k: usize| busy(k) && !figure::missing(k + skip, &p.act);
            let hurt = |k: usize| match p.act.wounds[figure::wounded(k)] {
                // There is no blood in what is a machine, either.
                _ if k > 2 && p.act.dress.made[figure::wounded(k) - 2] != Default::default() => 0.,
                w if w >= 1. && k > 2 => 15.,
                w if w < 0.08 => 0.,
                w => (w * 13.).round(),
            };
            let whole = parts[skip..].iter().enumerate().filter(|(k, _)| there(*k)).map(|(k, p)| (*p, hurt(k + skip)));
            let parts: Vec<_> = match p.stray {
                Some((part, at, turn)) => {
                    use nominal::body::Part::{LeftArm, LeftLeg, RightArm};
                    let (arm, left) = (matches!(part, LeftArm | RightArm), matches!(part, LeftArm | LeftLeg));
                    let made = p.act.dress.made[0];
                    let all = figure::stray(arm, left, at, turn, p.act.suited, p.grain, p.act.hair / figure::CAT, p.act.dress);
                    all.into_iter().enumerate().map(|(k, p)| (p, if k == 0 { 14. } else { 3. } * (made == Default::default()) as u8 as f32)).collect()
                }
                None => whole.collect(),
            };
            let smooth = p.grain == figure::SMOOTH;
            let fine = if smooth { figure::FINE } else { p.grain } as f32;
            let middle = p.stray.map_or(p.frame.eye + p.frame.trunk * Vec3::NEG_Y * 10., |s| s.1);
            let mut round: f32 = 0.;
            for (k, &((at, turn, size, offset, grain), hurt)) in parts.iter().enumerate() {
                let half = size.as_vec3().length() * 0.5 / if smooth { fine } else { grain as f32 };
                round = round.max(at.distance(middle) + half);
                put(7 + 3 * k, at.extend((figure::begins(offset, p.grain) / 4) as f32));
                put(8 + 3 * k, turn.into());
                // 1 is for smooth ones, and more for voxels of another size.
                let kind = if smooth { 1. } else if grain != p.grain { grain as f32 } else { 0. };
                put(9 + 3 * k, size.as_vec3().extend(kind + 100. * hurt));
            }
            // All the way is for somebody who is out, which a screen shows.
            let out = p.act.limp && p.act.shut >= 1.;
            // A robot has no tail, so what its screen shows goes there.
            let telly = p.act.hair / figure::CAT == figure::TELLY / figure::CAT;
            if telly && !p.arms && p.stray.is_none() && !figure::missing(0, &p.act) {
                let Act { show, time, shut, mood, gaze, open, .. } = p.act;
                let mug = nominal::telly::Mug { show, time, shut, mood, gaze, open, out };
                for (k, row) in mug.screen().rows().into_iter().enumerate() {
                    put(7 + 3 * 2 + k, row.into());
                }
            }
            // The part after the point is how far the mouth is open.
            let headless = !p.arms && p.stray.is_none() && figure::missing(0, &p.act);
            let suited = p.act.suited && !p.arms && p.stray.is_none();
            let visor = suited as u8 as f32 + 0.4 * p.act.open.clamp(0., 1.);
            put(0, middle.extend(round));
            // Eyes are closed by the part after the point.
            let count = parts.len() as f32 + 0.9 * p.act.shut + if out { 0.09 } else { 0. };
            let kin = p.act.hair / figure::CAT;
            put(1, glam::Vec4::new(count, (p.livery.code() + 16 * p.fur + 512 * p.eyes + 4096 * (kin as u32 % 4) + 16384 * p.skull + 131072 * (kin as u32 / 4)) as f32, visor, fine));
            let (ball, _, glass) = figure::BALL;
            // Without a head there is no glass or face either.
            let far = Vec3::Y * if headless { 1e4 } else { 0. };
            put(2, (p.frame.eye + p.head * ball + far).extend(glass));
            let ahead = p.head * Vec3::new(0., -figure::TIP, -1.).normalize();
            put(3, ahead.extend(p.act.mood));
            // No face or badge goes with arms alone, so those are put out of sight.
            let face = p.frame.eye + Vec3::Y * if p.arms || headless || p.stray.is_some() { 1e4 } else { 0. };
            put(4, face.extend(p.name.len().min(16) as f32));
            put(6, p.act.gaze.extend((p.act.hair % figure::CAT == figure::EMPTY) as u8 as f32));
            for (k, b) in p.name.bytes().take(16).enumerate() {
                a[5][k / 4] |= (b.to_ascii_uppercase() as u32) << (8 * (k % 4));
            }
        }
    }
    /// The nearest arms and legs that came off somebody.
    fn strays(&self) -> Vec<Posed> {
        let s = &self.sim;
        let links = s.links();
        let far = s.others().filter_map(|o| Some((links.iter().find(|l| l.0 == o.slot).map(|l| l.1)?, &o.limbs)));
        let far = far.flat_map(|(l, all)| all.iter().map(move |b| (b, l.back(b.pos), (l.turn.inverse() * b.rotation).normalize())));
        let mut all: Vec<_> = s.limbs.iter().map(|b| (b, b.pos, b.rotation)).chain(far).collect();
        let eye = s.eye().0;
        all.retain(|b| b.1.distance(eye) < 500.);
        all.sort_by(|a, b| a.1.distance(eye).total_cmp(&b.1.distance(eye)));
        all.truncate(STRAYS);
        let one = |(b, at, turn): (&nominal::limbs::Limb, Vec3, glam::Quat)| {
            let (livery, fur, hair) = *self.coats.get(&b.who)?;
            let dress = nominal::attire::Dress { made: [b.made; 4], ..Default::default() };
            let act = Act { suited: b.suited, limp: true, hair, dress, ..Default::default() };
            let frame = nominal::body::Frame { eye: at, trunk: turn, legs: turn };
            Some(Posed { arms: false, frame, head: turn, act, livery, grain: figure::grain(), fur, eyes: 0, skull: 0, name: "", stray: Some((b.part, at, turn)) })
        };
        all.into_iter().filter_map(one).collect()
    }
    /// A suit on a rack, which may be on another ship.
    fn empty(link: Option<Link>, rack: &nominal::locker::Rack, suit: &nominal::locker::Suit) -> Posed {
        let own = nominal::body::Frame::new(rack.eye, rack.turn, Default::default());
        let own = nominal::body::Frame { trunk: rack.turn, legs: rack.turn, ..own };
        let frame = link.map_or(own, |l| own.moved(l, true));
        let hair = figure::EMPTY + figure::CAT * suit.shape;
        let act = Act { suited: true, limp: true, hair, floor: Some(25.4), ..Default::default() };
        let livery = Livery::Crew(suit.color);
        Posed { arms: false, frame, head: frame.trunk, act, livery, grain: figure::grain(), fur: 0, eyes: 0, skull: 0, name: "", stray: None }
    }
    /// The rack that a click would use, and the suit on it or the one that would go there.
    fn rack_ahead(&self) -> Option<(nominal::locker::Rack, nominal::locker::Suit)> {
        let s = &self.sim;
        let free = s.mode == Mode::Suit && s.crew.changing.is_none() && !s.flying_free() && self.yard.is_none() && self.lineup.is_empty();
        let (pod, k, rack) = s.aimed_rack().filter(|_| free)?;
        let suit = s.ship.pods[pod].suits[k];
        let shape = s.look.filter(|l| l.machine()).map_or(0, |l| l.kind);
        Some((rack, suit.unwrap_or(nominal::locker::Suit { shape, ..Default::default() })))
    }
    /// Suits that nobody wears, on their racks nearby.
    fn hung(&self) -> Vec<Posed> {
        let s = &self.sim;
        let mut out = Vec::new();
        let ships = std::iter::once((None, &s.ship, &s.hull));
        let links = s.links();
        let others = s.others().filter_map(|o| {
            let link = links.iter().find(|l| l.0 == o.slot)?.1;
            Some((Some(link), &o.ship, &o.hull))
        });
        for (link, ship, hull) in ships.chain(others) {
            for p in &ship.pods {
                for (rack, suit) in p.mount.racks.iter().zip(&p.suits) {
                    let (Some(rack), Some(suit)) = (rack, suit) else { continue };
                    if matches!(hull.get(rack.root), 0 | 14) {
                        continue;
                    }
                    out.push(Self::empty(link, rack, suit));
                }
            }
        }
        let eye = s.eye().0;
        let far = self.scope.map_or(eye, |s| s.0 .0);
        out.retain(|p| p.frame.eye.distance(eye) < 400. || p.frame.eye.distance(far) < 2000.);
        out
    }
    /// Where everybody is and what they are doing.
    fn gather(&mut self, dt: Option<f32>) -> Vec<Posed> {
        let s = &self.sim;
        let links = s.links();
        let mut gaits = std::collections::HashMap::new();
        let mut coats = std::mem::take(&mut self.coats);
        let mut out = Vec::new();
        // Whoever looks at themselves.
        let own = s.posing().map(|head| {
            let mut m = nominal::encounter::Crew::from(s);
            (m.head, m.crew.posture) = (head, Default::default());
            m.crew.suited |= s.mirror.is_some_and(|m| m.suit);
            m
        });
        // Or sees themselves from behind.
        let own = own.or_else(|| (s.onlooking() && self.yard.is_none()).then(|| nominal::encounter::Crew::from(s)));
        let shy = own.is_some() && s.onlook_close();
        let (eye, turn) = s.eye();
        // One sees the own hands at a desk, and with something in them.
        let seat = matches!(s.mode, Mode::Console(_));
        let full = s.tool != nominal::sim::Tool::Hands || s.carry.is_some() || s.grab.is_some() || s.hook.is_some();
        let bare = own.is_none() && self.yard.is_none() && (seat || full);
        let own = own.or_else(|| bare.then(|| nominal::encounter::Crew::from(s)));
        let mates = s.mate.as_deref().into_iter().chain(&own).map(|m| {
            let suit = m.look.map_or(m.id as u8 % 2, |l| l.suit);
            (Livery::Crew(suit), m, None)
        });
        let foes = s.foes.iter().map(|f| {
            let livery = if f.friend { Livery::Staff } else { Livery::Raider };
            (livery, &f.person, Some(f))
        });
        let seed = s.job.as_ref().map_or(0, |j| j.seed);
        for (livery, m, f) in mates.chain(foes) {
            let link = links.iter().find(|l| l.0 == m.slot).map(|l| l.1);
            if m.slot != s.slot && link.is_none() || m.crew.health.destroyed() {
                continue;
            }
            let ship = if link.is_none() { Some(&s.ship) } else { s.vessel(m.slot).map(|o| &o.ship) };
            // Not everybody took their seat by walking up to it.
            let radar = m.mode == Mode::Console(Role::Nav);
            let fits = |p: &nominal::ship::Pod| match radar {
                true => p.mount.nav.is_some(),
                false => m.mode == Mode::Console(p.spec.role),
            };
            let post = ship.and_then(|s| {
                let here = s.pods.get(m.station).filter(|p| fits(p)).map(|_| m.station);
                Some((here.or_else(|| s.pods.iter().position(fits))?, s))
            });
            // Only the head turns away from a desk. The rest is strapped to the seat,
            // whichever way anything pulls.
            let ahead = post.map_or(m.head, |(at, s)| {
                let mount = &s.pods[at].mount;
                mount.nav.filter(|_| radar).map_or(mount.facing, |n| n.facing)
            });
            let posture = match post {
                Some(_) => nominal::body::Posture { spine: ahead * Vec3::NEG_Y, tuck: 1. },
                None => m.crew.posture,
            };
            // Where there is little space a body folds up and stretches again within moments.
            // It takes that long to show, so that nobody shakes.
            let before = self.gaits.get(&m.id).filter(|b| b.slot == m.slot && post.is_none());
            let soon = |rate: f32| dt.map_or(1., |t| 1. - (-rate * t.clamp(0., 0.1)).exp());
            let posture = before.map_or(posture, |b| nominal::body::Posture {
                spine: b.posture.spine.lerp(posture.spine, soon(9.)).normalize_or(posture.spine),
                tuck: b.posture.tuck + (posture.tuck - b.posture.tuck) * soon(7.),
            });
            // The same for where they look, unless somebody looks there with a mouse.
            let sight = match before.filter(|_| f.is_some()) {
                Some(b) => b.sight.slerp(m.head, soon(16.)).normalize(),
                None => m.head,
            };
            let ahead = if post.is_none() { sight } else { ahead };
            let mut own = nominal::body::Frame::new(m.pos, ahead, posture);
            let arms = bare && m.slot == s.slot && m.id == s.id;
            if shy && m.slot == s.slot && m.id == s.id {
                continue;
            }
            let loose = arms && !seat;
            if loose {
                // The own arms go where one looks, and come from a little farther ahead.
                let long = nominal::arms::under(m.tool).is_some() && m.carry.is_none();
                let ahead = if long { Vec3::new(1.5, 0., -4.) } else { Vec3::new(0., 0., -2.) };
                own = nominal::body::Frame { eye: m.pos + m.head * ahead, trunk: m.head, legs: m.head, ..own };
            }
            // A gunner turns with the gun, but looks at the screen.
            let screens = post.is_some_and(|(at, s)| s.pods[at].mount.monitors.is_some());
            let gazes = match m.mode {
                Mode::Console(Role::Weapons) if screens => ahead,
                _ if post.is_none() => sight,
                _ => m.head,
            };
            // Nobody's neck goes all the way around.
            let turned = gazes.angle_between(ahead);
            let gazes = match post {
                Some(_) if turned > NECK => ahead.slerp(gazes, NECK / turned),
                _ => gazes,
            };
            let mut frame = link.map_or(own, |l| own.moved(l, true));
            let back = link.map_or(glam::Quat::IDENTITY, |l| l.turn.inverse());
            let mut head = (back * gazes).normalize();
            let near = |p: Vec3| frame.eye.distance(p) < NEAR;
            let far = self.scope.map_or(eye, |s| s.0 .0);
            if !near(eye) && far.distance(frame.eye) > 2000. {
                continue;
            }
            let mood = match livery {
                _ if m.crew.health.pain > 0.35 => -1.,
                Livery::Raider => 1.,
                _ => 0.,
            };
            let says = [s.talk, s.mate.as_ref().and_then(|m| m.talk)];
            let says = says.into_iter().flatten().find(|c| c.who == m.id);
            let fresh = Gait {
                slot: m.slot,
                posture,
                sight,
                mood,
                open: 0.,
                joy: 0.,
                still: 0.,
                bank: s.job.as_ref().map_or(0., |j| j.bank),
                says,
                since: 0.,
                fall: 0.,
                sink: 0.,
                landed: 9.,
                feet: Vec3::ZERO,
                turning: false,
                shuffle: 0.,
                wall: [None; 2],
                palm: [Vec3::ZERO; 2],
                grasp: [0.; 2],
                glances: 0,
                watch: 0.,
                eyes: glam::Vec2::ZERO,
                neck: glam::Vec2::ZERO,
                focus: 0.,
                rolled: None,
                stroke: glam::Vec2::ZERO,
                raised: 0.,
                again: None,
                rest: 0.,
                speed: m.velocity,
                stride: 0.,
                haul: 0.,
                floor: None,
                lift: 1.,
                kick: m.id as f32 * 2.1,
                // Nobody sways or blinks along with anybody else.
                time: m.id as f32 * 7.3 + 1.,
            };
            let mut g = self.gaits.get(&m.id).copied().unwrap_or(fresh);
            (g.slot, g.posture, g.sight) = (m.slot, posture, sight);
            let limp = m.crew.lost || m.crew.health.out();
            let seated = m.mode != Mode::Suit;
            let step = dt.unwrap_or(0.).clamp(0., 0.1);
            g.speed += (m.velocity - g.speed) * (1. - (-9. * step).exp());
            g.since = if says == g.says { g.since + step } else { 0. };
            g.says = says;
            let open = match () {
                _ if limp => 0.12,
                _ if f.is_none() && s.mate.as_ref().is_some_and(|f| f.id == m.id) && self.spoken.is_some() => self.spoken.unwrap_or(0.),
                _ if says.is_some() && g.since < 3.5 => figure::speak(g.time),
                _ if mood < 0. => 0.7,
                _ if mood > 0. => 0.25,
                _ => 0.,
            };
            g.open += (open - g.open) * if dt.is_none() { 1. } else { 1. - (-22. * step).exp() };
            if (open - g.open).abs() < 0.01 {
                g.open = open;
            }
            g.mood += (mood - g.mood) * (1. - (-10. * step).exp());
            if (mood - g.mood).abs() < 0.02 {
                g.mood = mood;
            }
            if g.speed.length() < 0.5 {
                g.speed = Vec3::ZERO;
            }
            // Somebody out of sight holds still, so that the picture can settle.
            let to = frame.eye - eye;
            let seen = to.dot(turn * Vec3::NEG_Z) > -30. || !near(eye);
            if seen && !limp {
                g.time += step;
                g.kick = (g.kick + figure::kicking(g.speed.length()) * step) % std::f32::consts::TAU;
            }
            let across = g.speed.reject_from_normalized(own.trunk * Vec3::Y);
            let pace = figure::pace(across.length());
            if pace > 0. && m.footing.grounded {
                // One turn takes both feet forward and back once.
                g.stride = (g.stride + across.length() * step / (4. * pace).max(6.)).fract();
            }
            let hull = match link {
                None => &s.hull,
                Some(_) => match s.vessel(m.slot) {
                    Some(o) => &o.hull,
                    None => continue,
                },
            };
            let down = own.trunk * Vec3::NEG_Y;
            let floor = (m.footing.grounded && !seated && !limp)
                .then(|| hull.pick_within(m.pos, down, 32.))
                .flatten()
                .map(|p| (p - m.pos).dot(down) - 0.5);
            // Feet take a moment to leave the floor and to find it again.
            let ease = if dt.is_none() { 1. } else { step / if floor.is_some() { 0.12 } else { 0.2 } };
            g.lift = match floor {
                Some(_) => (g.lift - ease).max(0.),
                None => (g.lift + ease).min(1.),
            };
            g.floor = floor.or(g.floor).filter(|_| g.lift < 1. && !seated && !limp);
            if g.floor.is_none() {
                g.lift = 1.;
            }
            // Knees give way for a moment after a fall.
            let sinking = m.velocity.dot(down);
            if floor.is_none() {
                g.fall = g.fall.max(sinking);
            } else if g.fall > 0. {
                (g.sink, g.landed) = ((g.fall / 22.).clamp(0., 3.4), 0.);
                g.fall = 0.;
            }
            g.landed = (g.landed + step).min(9.);
            let bent = g.landed / 0.09;
            let mut dip = g.sink * bent * (1. - bent).exp();
            // Whoever has a bad leg goes down on it with every step.
            let bad = |p: nominal::body::Part| {
                let least = nominal::tune::PEOPLE_CRIPPLED.get();
                ((least + 0.25 - m.crew.health.part(p)) / 0.35).clamp(0., 1.)
            };
            use nominal::body::Part::{LeftArm, LeftLeg, RightArm, RightLeg};
            let hurt = [RightArm, LeftArm, RightLeg, LeftLeg].map(bad);
            use nominal::body::Part::{Head, Torso};
            let mut wounds = [Head, Torso, RightArm, LeftArm, RightLeg, LeftLeg].map(|p| 1. - m.crew.health.part(p));
            if m.crew.health.gone(Head) {
                wounds[0] = 2.;
            }
            let gone = [wounds[2] >= 1., wounds[3] >= 1.];
            for k in 0..2 {
                let down = -((g.stride + 0.5 * k as f32) * std::f32::consts::TAU).sin();
                dip += 1.4 * hurt[2 + k] * down.max(0.) * (pace / 3.).min(1.);
            }
            if g.floor.is_none() || arms {
                dip = 0.;
            }
            frame.eye += frame.trunk * Vec3::NEG_Y * dip;
            // They lean into what they push, and back to pull.
            let laden = m.carry.is_some() || m.grab.is_some();
            let way = if laden && !seated && !limp { -m.input.axes.z.clamp(-1., 1.) } else { 0. };
            g.haul += (way - g.haul) * if dt.is_none() { 1. } else { 1. - (-6. * step).exp() };
            if (way - g.haul).abs() < 0.01 {
                g.haul = way;
            }
            if !arms {
                frame.trunk *= glam::Quat::from_rotation_x(-0.28 * g.haul);
            }
            // Feet stay where they are until the body has turned too far.
            let up = -down;
            let front = own.trunk * Vec3::NEG_Z;
            let feet = g.feet.reject_from_normalized(up).normalize_or(front);
            let mut twist = up.dot(front.cross(feet)).atan2(front.dot(feet)).clamp(-1.1, 1.1);
            let walking = across.length() > 3. || floor.is_none() || dt.is_none();
            g.turning = !walking && (twist.abs() > 0.6 || g.turning && twist != 0.);
            if walking {
                twist *= if dt.is_none() { 0. } else { (-12. * step).exp() };
            } else if g.turning {
                twist -= twist.clamp(-5. * step, 5. * step);
                g.stride = (g.stride + 1.7 * step).fract();
            }
            g.shuffle += (g.turning as u8 as f32 - g.shuffle).clamp(-8. * step, 8. * step);
            g.feet = glam::Quat::from_axis_angle(up, twist) * front;
            // With a pull on them they jump and fall. Without any they float.
            let pulled = m.footing.down.is_some() && m.assist && !seated && !limp;
            let climbing = m.input.brake && !seated && !limp && floor.is_none();
            let rise = (pulled && !climbing).then(|| -g.speed.dot(down));
            let sit = seated.then(|| {
                let way = |turns| {
                    let at = self.leaning.iter().find(|(k, _)| **k == (m.slot, m.station, turns));
                    at.map_or([0.; 4], |a| *a.1)
                };
                let (push, turn) = (way(false), way(true));
                [push[0], push[1], turn[0], turn[1]]
            });
            let desk = ship.and_then(|s| s.pods.get(m.station));
            let desk = !radar && desk.is_some_and(|p| p.mount.sticks[0].is_some());
            let armed = !seated && !limp;
            let tool = wield(m.pos, m.head, own.trunk, m.tool, arms).filter(|_| armed);
            let hold = tool.map_or([None; 2], |t| t.3);
            let known = f.and_then(|f| s.name_of(f));
            let look = match f {
                Some(f) => Some(nominal::wardrobe::Look::npc(known, seed ^ f.uid.wrapping_mul(7919), m.id as u32)),
                None => m.look,
            };
            let hair = look.map_or(0, |l| l.style());
            // Nobody else has any equipment to show.
            let gear = nominal::gear::what(m.gear).filter(|_| f.is_none());
            let dress = look.map(|l| l.dress()).unwrap_or_default().with(&m.crew.health, gear);
            // At a desk the eyes go from one thing to the next and the head comes after,
            // unless they really turn it.
            let works = post.is_some() && !limp && m.mode != Mode::Console(Role::Passenger);
            let away = gazes.angle_between(ahead);
            let ease = |rate: f32| if dt.is_none() { 1. } else { 1. - (-rate * step).exp() };
            let mut to = glam::Vec2::ZERO;
            if works && !arms && away < 0.1 {
                if seen {
                    g.watch -= step;
                }
                if g.watch < 0. {
                    g.glances = g.glances.wrapping_add(1);
                    g.watch = figure::glance(m.id as u32, g.glances).1;
                }
                to = figure::glance(m.id as u32, g.glances).0;
            }
            if seen {
                g.neck += (to * 0.6 - g.neck) * ease(7.);
                g.eyes += (to - g.eyes) * ease(28.);
                // Whoever works on something with a tool looks closely as well.
                let hard = if works { 1. } else if m.input.trigger && armed { 0.8 } else { 0. };
                g.focus += (hard - g.focus) * ease(6.);
            }
            if g.focus < 0.01 && !works {
                g.focus = 0.;
            }
            head *= glam::Quat::from_rotation_y(-g.neck.x) * glam::Quat::from_rotation_x(g.neck.y);
            let pupils = ((g.eyes - g.neck) * 0.9).clamp_length_max(0.3);
            let mut clasp = [Clasp::Loose; 2];
            let there = |p: Vec3| link.map_or(p, |l| l.back(p));
            let round = |c: Clasp| match c {
                Clasp::Round(v) => Clasp::Round(back * v),
                Clasp::Flat(v) => Clasp::Flat(back * v),
                c => c,
            };
            let mut grip = [None; 2];
            // The left hand has to do for both.
            let hold = if gone[0] { [None, hold[0]] } else { hold };
            for (k, (at, c)) in hold.into_iter().enumerate().filter_map(|(k, h)| Some((k, h?))) {
                (grip[k], clasp[k]) = (Some((there(at), 1.)), round(c));
            }
            // Hands on the controllers, as long as those are within reach.
            if let Some((at, ship)) = post.filter(|_| seated && !limp && !radar) {
                for (k, turns) in [(0, true), (1, false)] {
                    let way = self.leaning.iter().find(|(k, _)| **k == (m.slot, at, turns));
                    let way = way.map_or([0.; 4], |w| *w.1);
                    let plate = ship.pods[at].mount.sticks[turns as usize].filter(|p| p.held(hull));
                    let to = plate.map(|p| nominal::switches::grip(&p, way));
                    let stem = plate.zip(to).map(|(p, to)| back * (to - p.at).normalize());
                    // Below the top of it, so that some of it shows.
                    let to = to.zip(stem).map(|(p, s)| there(p) - s * 0.7);
                    let from = figure::shoulder(&frame, 1. - 2. * k as f32);
                    grip[k] = to.filter(|p| p.distance(from) < figure::SPAN + 1.).map(|p| (p, 1.));
                    clasp[k] = stem.map_or(Clasp::Loose, Clasp::Round);
                }
            }
            // Or on the trackball and the keys beside it.
            let nav = post.filter(|_| seated && !limp && radar).map(|(at, ship)| ship.pods[at].mount);
            let balls = nav.map(|_| match link {
                None => s.balls(),
                Some(_) => s.vessel(m.slot).map_or(Vec::new(), |o| s.far_balls(o)),
            });
            let ball = balls.and_then(|b| Some(b.first()?.rolled));
            g.stroke_ball(ball, dt.map(|_| step));
            if let Some(m) = nav {
                let keys = m.keypad.map(|b| (b.top.at - b.top.up * (b.tall + 1.6), b.top.out(), 1.3));
                // The palm stays on the same spot of the ball while that rolls.
                let ball = m.ball.map(|p| {
                    let round = glam::Quat::from_scaled_axis(p.up * g.stroke.x - p.right * g.stroke.y);
                    let out = round * p.out();
                    (p.at - round * p.up * 1.4 + p.out() * 0.9 * g.raised, out, 2.7)
                });
                for (k, on) in [ball, keys].into_iter().enumerate() {
                    let Some((at, out, over)) = on else { continue };
                    let from = figure::shoulder(&frame, 1. - 2. * k as f32);
                    let to = there(at + out * over);
                    grip[k] = Some((from + (to - from).clamp_length_max(figure::SPAN + 0.6), 1.));
                    clasp[k] = Clasp::Flat(back * -out);
                }
            }
            // Or on what they carry.
            let load = m.carry.filter(|_| armed && link.is_none()).and_then(|i| s.items.get(i));
            if let Some(i) = load {
                let hands = figure::cargo(&frame, i.girth(), arms, g.haul).1;
                (grip, clasp) = (hands.map(|h| Some((h.0, 1.))), hands.map(|h| h.1));
            }
            // Or on a loose piece.
            if let Some(held) = m.grab.filter(|_| armed && link.is_none() && m.tool == nominal::sim::Tool::Hands) {
                let ahead = m.head * Vec3::NEG_Z;
                for (k, at) in s.palms(&held, frame.eye, frame.trunk).into_iter().enumerate() {
                    let side = 1. - 2. * k as f32;
                    let from = figure::shoulder(&frame, side);
                    let Some(at) = at else { continue };
                    // Not farther than arms go.
                    let at = from + (at - from).clamp_length_max(figure::SPAN + 1.2);
                    let inward = m.head * Vec3::X * -side;
                    grip[k] = Some((at, 1.));
                    clasp[k] = Clasp::Flat(if held.lean > 0.3 { ahead } else { (ahead * 0.6 + inward * 0.8).normalize() });
                }
            }
            // The left hand has the line of the grapple.
            if let Some(to) = m.hook.filter(|_| armed && link.is_none()).and_then(|h| s.hook_at(h)) {
                let from = figure::shoulder(&frame, -1.);
                // A fist around it, which points along the line.
                let way = (to - from).normalize_or(m.head * Vec3::NEG_Z);
                let thumb = (frame.trunk * Vec3::Y).reject_from_normalized(way).normalize_or(way.any_orthonormal_vector());
                (grip[1], clasp[1]) = (Some((figure::line(&frame, to), 1.)), Clasp::Round(thumb));
            }
            // Or on a wall, one after the other.
            for k in 0..2 {
                let free = climbing && hold[k].is_none() && grip[k].is_none();
                let side = 1. - 2. * k as f32;
                let from = figure::shoulder(&own, side);
                let far = |p: Vec3| p.distance(from) > figure::SPAN + 0.6 || p.distance(from) < 2.5;
                if !free {
                    g.wall[k] = None;
                } else if g.wall[k].is_none_or(far) && (g.wall[1 - k].is_none() || g.grasp[1 - k] > 0.95) {
                    // Whatever is closest, a little ahead of where they are going.
                    let ways = [
                        [0., 0., -1.], [0.3, 0.7, -1.], [0.4, -0.7, -1.], [1., 0.2, -0.6], [1., 0., 0.2],
                        [0.4, 1., 0.], [0.6, -1., -0.3], [-0.4, 0., -1.],
                    ];
                    let from = from + g.speed * 0.1;
                    let hits = ways.iter().filter_map(|w| {
                        let way = own.trunk * Vec3::new(w[0] * side, w[1], w[2]);
                        hull.pick_within(from, way, figure::SPAN)
                    });
                    let hits = hits.filter(|p| !far(*p));
                    let next = hits.min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)));
                    if g.grasp[k] <= 0. {
                        g.palm[k] = next.unwrap_or(from);
                    }
                    g.wall[k] = next;
                }
                let goal = g.wall[k].is_some() as u8 as f32;
                let ease = if dt.is_none() { 1. } else { 6. * step };
                g.grasp[k] += (goal - g.grasp[k]).clamp(-ease, ease);
                if let Some(to) = g.wall[k] {
                    let most = if dt.is_none() { f32::MAX } else { 70. * step };
                    g.palm[k] += (to - g.palm[k]).clamp_length_max(most);
                }
                if g.grasp[k] > 0. && grip[k].is_none() && hold[k].is_none() {
                    let at = link.map_or(g.palm[k], |l| l.back(g.palm[k]));
                    grip[k] = Some((at, g.grasp[k]));
                }
            }
            for k in 0..2 {
                if gone[k] {
                    grip[k] = None;
                }
            }
            // What a robot has to show.
            let bank = s.job.as_ref().map_or(0., |j| j.bank);
            g.joy = if bank > g.bank + 0.5 { 5. } else { (g.joy - step).max(0.) };
            g.bank = bank;
            let busy = seated || says.is_some() || g.speed != Vec3::ZERO || g.turning || laden || m.input.trigger || g.open > 0.;
            g.still = if busy { 0. } else { g.still + step };
            let bad = link.is_none() && s.ship.tile_pod(m.pos).is_some_and(|i| s.burning(i) || s.dumping(i));
            let own = f.is_none() && look.is_some_and(|l| l.machine());
            let show = match () {
                _ if m.crew.lost => Show::Off,
                _ if own && m.crew.charge <= nominal::locker::RESERVE => Show::Battery,
                _ if bad => Show::Alarm,
                _ if g.joy > 0. && livery != Livery::Raider => Show::Joy,
                _ if g.still > 45. && g.time.rem_euclid(60.) < 20. => Show::Saver,
                _ => Show::Face,
            };
            gaits.insert(m.id, g);
            let act = Act {
                show,
                wounds,
                gaze: pupils.extend(g.focus),
                grip,
                clasp,
                twist,
                shuffle: g.shuffle,
                hurt,
                hair,
                dress,
                time: g.time,
                stride: g.stride,
                speed: back * g.speed,
                floor: g.floor.map(|f| f - dip),
                lift: g.lift,
                rise,
                kick: g.kick,
                sit,
                shut: if limp { 1. } else { figure::blink(g.time) },
                mood: g.mood,
                open: g.open,
                idle: !desk,
                hold: [None; 2],
                limp,
                suited: m.crew.suited,
            };
            let id = m.id as u32;
            let fur = look.map_or_else(|| figure::fur_of_player(seed, id), |l| l.coat());
            coats.insert(m.id, (livery, fur, hair));
            let eyes = look.map_or(0, |l| l.eyes as u32);
            let skull = look.map_or(0, |l| l.skull as u32);
            let name = match livery {
                Livery::Staff => known.map_or_else(|| figure::stand_in(seed, id), figure::tag),
                _ => "",
            };
            if arms && grip == [None; 2] {
                continue;
            }
            // Nor does a picture with nothing else in it have to begin again for a blink.
            let act = if arms { Act { shut: 0., open: 0., gaze: Vec3::ZERO, ..act } } else { act };
            out.push(Posed { arms, frame, head, act, livery, grain: figure::grain(), fur, eyes, skull, name, stray: None });
        }
        self.gaits = gaits;
        self.coats = coats;
        out
    }
    fn handles(&mut self, dt: Option<f32>) -> Vec<[u32; 4]> {
        let s = &self.sim;
        let eye = s.eye().0;
        let mut near: Vec<_> = s.switches().into_iter().map(|w| (s.slot, w)).collect();
        for o in s.others() {
            let l = Link::new(&s.flight, &o.flight);
            // Not of ships that are far off.
            if l.back(o.flight.pivot).distance(eye) > SEEN + 450. {
                continue;
            }
            near.extend(s.far_switches(o).into_iter().map(|mut w| {
                let p = &mut w.plate;
                let back = l.turn.inverse();
                (p.at, p.right, p.up) = (l.back(p.at), back * p.right, back * p.up);
                (o.slot, w)
            }));
        }
        let far = |w: &nominal::switches::Switch| w.plate.at.distance(eye);
        near.retain(|(_, w)| far(w) < SEEN);
        near.sort_by(|a, b| far(&a.1).total_cmp(&far(&b.1)));
        let mut sticks: Vec<_> = s.sticks().into_iter().map(|w| (s.slot, w)).collect();
        for o in s.others() {
            let l = Link::new(&s.flight, &o.flight);
            if l.back(o.flight.pivot).distance(eye) > SEEN + 450. {
                continue;
            }
            sticks.extend(s.far_sticks(o).into_iter().map(|mut w| {
                let p = &mut w.plate;
                let back = l.turn.inverse();
                (p.at, p.right, p.up) = (l.back(p.at), back * p.right, back * p.up);
                (o.slot, w)
            }));
        }
        sticks.retain(|(_, w)| w.plate.at.distance(eye) < SEEN);
        sticks.sort_by(|a, b| a.1.plate.at.distance(eye).total_cmp(&b.1.plate.at.distance(eye)));
        sticks.truncate(6);
        let mut balls: Vec<_> = s.balls().into_iter().map(|b| (s.slot, b)).collect();
        for o in s.others() {
            let l = Link::new(&s.flight, &o.flight);
            if l.back(o.flight.pivot).distance(eye) > SEEN + 450. {
                continue;
            }
            balls.extend(s.far_balls(o).into_iter().map(|mut b| {
                let p = &mut b.plate;
                let back = l.turn.inverse();
                (p.at, p.right, p.up) = (l.back(p.at), back * p.right, back * p.up);
                (o.slot, b)
            }));
        }
        balls.retain(|(_, b)| b.plate.at.distance(eye) < SEEN);
        balls.truncate(2);
        let mut arms = s.surgeon_arms();
        arms.retain(|a| a.root.at.distance(eye) < SEEN);
        arms.truncate(4);
        let fixed = sticks.len() + balls.len() + arms.len();
        let mut tags = s.tags();
        // What is in view has the first places, and then whatever is nearest. Things out of
        // view still show in pictures of cameras.
        let (_, head) = s.eye();
        let rank = |p: &nominal::switches::Plate| {
            let to = head.inverse() * (p.at - eye);
            let ahead = (-to.z).max(0.) + 4.;
            let shown = to.z < 4. && to.x.abs() < 2.2 * ahead && to.y.abs() < 1.1 * ahead;
            p.at.distance(eye) + if shown { 0. } else { 1e4 }
        };
        near.sort_by(|a, b| rank(&a.1.plate).total_cmp(&rank(&b.1.plate)));
        tags.sort_by(|a, b| rank(&a.plate).total_cmp(&rank(&b.plate)));
        while near.len() + tags.len() > HANDLES - fixed {
            let last = [near.last().map(|w| rank(&w.1.plate)), tags.last().map(|t| rank(&t.plate))];
            if last[0] > last[1] {
                near.pop();
            } else {
                tags.pop();
            }
        }
        let mut rows = vec![[0; 4]; HANDLE_ROWS];
        rows[0][0] = ((near.len() + fixed + tags.len()) as f32).to_bits();
        Self::papers(&tags, &mut rows[1 + 6 * (near.len() + fixed)..]);
        let mut lie = std::collections::HashMap::new();
        for (i, (slot, b)) in balls.iter().enumerate() {
            let key = (*slot, b.pod);
            let (was, turn) = self.balls.get(&key).copied().unwrap_or_default();
            let by = [0, 1].map(|k| {
                let by = b.rolled[k] - was[k];
                by - (by / std::f32::consts::TAU).round() * std::f32::consts::TAU
            });
            // To the right is about the axis that points away, and away about the other.
            let by = glam::Quat::from_scaled_axis(Vec3::new(-by[1], by[0], 0.));
            let turn = (by * turn).normalize();
            lie.insert(key, (b.rolled, turn));
            let (a, p) = (&mut rows[1 + 6 * (near.len() + sticks.len() + i)..], &b.plate);
            a[0] = p.at.extend(5.).to_array().map(f32::to_bits);
            a[1] = p.right.extend(0.).to_array().map(f32::to_bits);
            a[2] = p.up.extend(0.).to_array().map(f32::to_bits);
            a[3] = turn.to_array().map(f32::to_bits);
        }
        self.balls = lie;
        let mut tools = std::collections::HashMap::new();
        for (i, a) in arms.iter().enumerate() {
            let was = self.tools.get(&(a.pod, a.side)).copied().unwrap_or(a.tip);
            let share = dt.map_or(1., |dt| 1. - (-5. * dt).exp());
            let mut tip = was + (a.tip - was) * share;
            if tip.distance(a.tip) < 0.02 {
                tip = a.tip;
            }
            tools.insert((a.pod, a.side), tip);
            // The tool points at what it is for, and hangs down at rest.
            let (out, up) = (a.root.out(), a.root.up);
            let way = if a.busy { out } else { (out * 0.3 - up).normalize() };
            let wrist = tip - way * 3.2;
            let reach = nominal::medbay::REACH;
            let to = wrist - a.root.at;
            let wrist = a.root.at + to.clamp_length_max(2. * reach - 0.5);
            let to = wrist - a.root.at;
            let half = to.length() * 0.5;
            // Elbows go up and to the sides.
            let bend = up + a.root.right * (a.side as f32 * 2. - 1.) * 0.8 + out * 0.5;
            let bend = bend.reject_from(to.normalize_or(out)).normalize_or(up);
            let elbow = a.root.at + to * 0.5 + bend * (reach * reach - half * half).max(0.).sqrt();
            let row = &mut rows[1 + 6 * (near.len() + sticks.len() + balls.len() + i)..];
            row[0] = a.root.at.extend(7.).to_array().map(f32::to_bits);
            row[1] = elbow.extend(a.busy as u8 as f32).to_array().map(f32::to_bits);
            row[2] = wrist.extend(0.).to_array().map(f32::to_bits);
            row[3] = (wrist + way * 3.2).extend(0.).to_array().map(f32::to_bits);
        }
        self.tools = tools;
        let mut leaning = std::collections::HashMap::new();
        for (i, (slot, w)) in sticks.iter().enumerate() {
            let key = (*slot, w.pod, w.turns);
            let mut now = self.leaning.get(&key).copied().unwrap_or(w.way);
            // Hands follow within a tenth of a second or so, and springs do the rest.
            let share = dt.map_or(1., |dt| 1. - (-14. * dt).exp());
            for (a, b) in now.iter_mut().zip(w.way) {
                *a += (b - *a) * share;
                // At rest nothing is drawn again.
                if (b - *a).abs() < 0.01 {
                    *a = b;
                }
            }
            leaning.insert(key, now);
            let a = &mut rows[1 + 6 * (near.len() + i)..];
            let p = &w.plate;
            a[0] = p.at.extend(3.).to_array().map(f32::to_bits);
            a[1] = p.right.extend(w.turns as u8 as f32).to_array().map(f32::to_bits);
            a[2] = p.up.extend(0.).to_array().map(f32::to_bits);
            a[3] = now.map(f32::to_bits);
        }
        self.leaning = leaning;
        let mut thrown = std::collections::HashMap::new();
        for (i, (slot, w)) in near.iter().enumerate() {
            let key = (*slot, w.pod, w.number);
            let goal = w.on as u8 as f32;
            let was = self.thrown.get(&key).copied().unwrap_or(goal);
            use nominal::switches::Work;
            let lever = matches!(w.work, Work::Breaker | Work::Airlock);
            let time = match w.work {
                Work::Sensor(_) => 0.06,
                _ if lever => HEAVE,
                _ => THROW,
            };
            let now = match dt {
                Some(dt) => was + (goal - was).clamp(-dt / time, dt / time),
                None => goal,
            };
            thrown.insert(key, now);
            let kind = match w.work {
                Work::Circuit(_) | Work::Helm(_) | Work::Spare => 0.,
                Work::Breaker => 1.,
                Work::Airlock => 2.,
                Work::Sensor(_) => 6.,
            };
            let text = |t: &str, most: usize, first: usize, row: &mut [u32; 4]| {
                for (k, c) in t.bytes().take(most).enumerate() {
                    row[(first + k) / 4] |= (c as u32) << (8 * ((first + k) % 4));
                }
            };
            let a = &mut rows[1 + 6 * i..7 + 6 * i];
            let p = &w.plate;
            // A toggle is slow at both ends. A lever is hard to get going, then slams
            // over and bounces off the stop.
            let eased = if lever {
                heave(now, w.on)
            } else {
                now * now * (3. - 2. * now)
            };
            let label = w.label.len().min(16);
            a[0] = p.at.extend(kind).to_array().map(f32::to_bits);
            a[1] = p.right.extend(eased).to_array().map(f32::to_bits);
            a[2] =
                p.up.extend(w.lamp as u8 as f32)
                    .to_array()
                    .map(f32::to_bits);
            a[3] = [w.half.x, w.half.y, label as f32, w.board as u8 as f32 + (w.work == Work::Spare) as u8 as f32].map(f32::to_bits);
            text(w.label, 16, 0, &mut a[4]);
            let [on, off] = w.words();
            text(on, 8, 0, &mut a[5]);
            text(off, 8, 8, &mut a[5]);
        }
        self.thrown = thrown;
        self.folk(dt, &mut rows);
        rows
    }
    /// The tags of shelves: a name, and a padlock that is shut or open.
    fn papers(tags: &[nominal::labels::Tag], rows: &mut [[u32; 4]]) {
        for (t, a) in tags.iter().zip(rows.chunks_mut(6)) {
            let p = &t.plate;
            let lock = match t.locked {
                _ if t.name.is_empty() => 0.,
                true => 1.,
                false => 2.,
            };
            a[0] = p.at.extend(4.).to_array().map(f32::to_bits);
            a[1] = p.right.extend(0.).to_array().map(f32::to_bits);
            a[2] = p.up.extend(lock).to_array().map(f32::to_bits);
            a[3] = [t.half.x, t.half.y, t.name.len() as f32, t.deep].map(f32::to_bits);
            for (k, c) in t.name.bytes().take(nominal::labels::WIDE).enumerate() {
                a[4][k / 4] |= (c as u32) << (8 * (k % 4));
            }
        }
    }
    /// How far the ride throws people about, in cells.
    fn shake(&self) -> Vec3 {
        use nominal::station::Leg;
        let s = &self.sim;
        let hard = match s.trip() {
            Some(t) if t.pass.is_some() => 0.12 * (s.trip_speed() / 60.).min(1.),
            Some(t) if t.leg == Leg::Burn => 0.35,
            Some(t) if t.leg == Leg::Brake => 0.35 * (s.trip_speed() / 200.).min(1.),
            _ => return Vec3::ZERO,
        };
        let t = s.timer;
        Vec3::new((t * 71.).sin(), (t * 97.).sin(), (t * 53.).sin()) * hard
    }
    /// Swap ships, queueing only the bricks that differ for upload.
    fn replace(&mut self, mut next: Sim) -> Sim {
        // Each hull takes over from the ship with its number.
        let old = &self.sim;
        let renew = |slot: usize, hull: &mut nominal::Volume| {
            let was = match slot == old.slot {
                true => Some(&old.hull),
                false => old.vessel(slot).map(|o| &o.hull),
            };
            if let Some(was) = was {
                hull.succeed(was);
            }
        };
        renew(next.slot, &mut next.hull);
        for o in next.other.iter_mut().chain(&mut next.more) {
            renew(o.slot, &mut o.hull);
        }
        // Its loose pieces are not there either.
        next.debris.dirty = true;
        std::mem::replace(&mut self.sim, next)
    }
    /// Bring the preview and camera up to date with the editor. A hull takes longer
    /// than a frame, so unless told to `wait` this shows the last one until another
    /// thread is done, and skips whatever changed back in the meantime.
    fn show_yard(&mut self, wait: bool) {
        let Some(e) = &mut self.yard else {
            self.build = None;
            return;
        };
        e.glide();
        let mut next = None;
        if self.build.as_ref().is_some_and(|b| wait || b.is_finished()) {
            next = self.build.take().and_then(|b| b.join().ok());
        }
        if self.build.is_none() {
            if let Some(draft) = e.changed() {
                let build = move || {
                    // Made ahead of time, off the main thread.
                    nominal::works::of(&draft);
                    Sim::from_design(&draft)
                };
                if wait {
                    next = Some(build());
                } else {
                    self.build = Some(std::thread::spawn(build));
                }
            }
        }
        if let Some(d) = next.as_ref().and_then(|n| n.design.as_ref()) {
            e.shown = Some(d.offset());
        }
        let (pos, head) = e.pose();
        if let Some(next) = next {
            let old = self.replace(next);
            // Even letting go of a ship takes a while.
            std::thread::spawn(move || drop(old));
        }
        let s = &mut self.sim;
        s.pos = pos;
        s.head = head;
        s.remaining = 0.;
        // Park well away from the course markers.
        s.flight.pos = Vec3::new(0., 5000., 0.);
    }
    /// Leaks for resolve.wgsl. Kept out of the View uniform because a change there
    /// restarts the image, and this one moves every frame.
    /// Light on the visor of whoever looks through it, for display.wgsl.
    fn visor_light(&mut self, time: f32) -> f32 {
        let s = &self.sim;
        if self.yard.is_some() || s.visor() == 0. {
            self.glint = None;
            return 0.;
        }
        let eye = s.eye().0;
        let way = s.flight.attitude.inverse() * sun();
        let links = s.links();
        let free = links.iter().zip(s.others()).all(|((_, l), o)| {
            o.hull.pick_within(l.point(eye), l.turn * way, 900.).is_none()
        });
        let bright = (free && shower::clear(s, eye, eye + way * 900.)) as u8 as f32;
        let room = match s.ship.tile_pod(eye) {
            Some(p) if s.ship.live(Device::Light(s.ship.pods[p].spec.id)) => s.ship.brightness(s.timer).min(1.),
            Some(_) => 0.05,
            None => 0.2 + 0.7 * bright,
        };
        let (last, was) = self.glint.unwrap_or((time - 9., [room, bright]));
        let ease = 1. - (-9. * (time - last).max(0.)).exp();
        let now = [room, bright].map(|v| v.clamp(0., 0.99));
        let now = [0, 1].map(|k| was[k] + (now[k] - was[k]) * ease);
        self.glint = Some((time, now));
        (now[0] * 100.).floor() + now[1].min(0.99)
    }
    fn leak_params(&self, time: f32) -> [[f32; 4]; LEAK_ROWS] {
        let mut a = [[0.; 4]; LEAK_ROWS];
        let s = &self.sim;
        a[0][1] = time;
        let h = &s.crew.health;
        let out = if s.crew.lost { 1. } else { 0. };
        let gasp = s.crew.gasping / nominal::locker::BREATH;
        a[0][3] = gasp.max(h.strain.min(1.)).max(h.daze * 0.8).max(out);
        let hurt = h.pain.max(if h.burning || h.bare { 0.6 } else { 0. });
        a[MARKS_AT][1] = hurt.max((0.5 - h.part(nominal::body::Part::Torso)) * 1.2);
        if self.yard.is_none() {
            a[ARC..OUTLINES].copy_from_slice(&self.shower.rows(s));
        }
        if self.overlay && self.yard.is_none() && !s.help && !s.paused && !s.flying_free() {
            if let Some(rows) = outline::rows(s) {
                a[OUTLINES..].copy_from_slice(&rows);
            }
            let marks = radar::marks(s);
            a[MARKS_AT][0] = marks.len().min(MARKS) as f32;
            // The nose is in the middle of the picture, wherever that is in the view.
            if let Some(p) = radar::frame(s).and_then(|(place, _)| place(glam::Vec2::ZERO)) {
                a[MARKS_AT][2..].copy_from_slice(&p.to_array());
            }
            for (i, (p, kind, size)) in marks.into_iter().take(MARKS).enumerate() {
                a[MARKS_AT + 1 + i] = [p.x, p.y, kind as u8 as f32, size];
            }
        }
        let aiming = s.mode == Mode::Console(Role::Weapons);
        if !self.leak_vision || !self.overlay || self.yard.is_some() || s.help || s.paused || aiming || s.flying_free() {
            return a;
        }
        let marks = s.leaks();
        a[0][0] = marks.len().min(LEAKS) as f32;
        for (i, m) in marks.iter().take(LEAKS).enumerate() {
            a[1 + 2 * i] = m.at.extend(m.radius).into();
            a[2 + 2 * i] = [m.size as u8 as f32 / 3., m.clear as u8 as f32, 0., 0.];
        }
        a
    }
    /// Rails of the guns on all ships, in cells of this one. The nearest, if there are
    /// too many.
    fn rails(&self) -> Vec<(Vec3, glam::Quat, f32, [f32; 4])> {
        let s = &self.sim;
        // 0 for a broken one, and otherwise 1 and the style of its ship.
        let rails = |guns: &[nominal::gunnery::Turret], ship: &nominal::ship::Ship, look: f32| {
            guns.iter()
                // Tubes in a torpedo room are part of the hull.
                .filter(|g| g.outside || !g.tube())
                .map(move |g| {
                    let intact = if ship.pods[g.pod].terminal { 1. + look } else { 0. };
                    (g.pivot, g.orientation(), intact, g.barrel())
                })
                .collect::<Vec<_>>()
        };
        let mut guns = rails(&s.guns, &s.ship, style(&s.design));
        for o in s.others() {
            let link = Link::new(&o.flight, &s.flight);
            let theirs = rails(&o.guns, &o.ship, style(&o.design)).into_iter();
            guns.extend(theirs.map(|(p, q, i, r)| (link.point(p), link.turn * q, i, r)));
        }
        if guns.len() > GUNS {
            let eye = s.eye().0;
            let far = |g: &(Vec3, _, _, _)| g.0.distance_squared(eye);
            guns.sort_by(|a, b| far(a).total_cmp(&far(b)));
            guns.truncate(GUNS);
        }
        guns
    }
    /// Remember which ship each piece is from, in case that is gone later.
    fn look_back(&mut self) {
        let s = &self.sim;
        let looks: Vec<_> = std::iter::once((s.slot, style(&s.design)))
            .chain(s.others().map(|o| (o.slot, style(&o.design))))
            .collect();
        for b in &s.debris.bodies {
            if let Some((_, k)) = looks.iter().find(|l| l.0 == b.owner) {
                self.styles.entry(b.id).or_insert(*k as u8);
            }
        }
        if self.styles.len() > 4096 {
            let there: std::collections::HashSet<u32> = s.debris.bodies.iter().map(|b| b.id).collect();
            self.styles.retain(|id, _| there.contains(id));
        }
    }
    /// The wormhole and the sky behind it for trace.wgsl.
    fn hole(&self, a: &mut [[f32; 4]]) {
        use nominal::wormhole as w;
        let s = &self.sim;
        if !s.has_wormhole() {
            return;
        }
        let (mid, [side, up, out]) = w::frame();
        let open = s.wormhole().map_or(0., |w| w.open);
        // It shoots open and then settles.
        let open = open * open * (3. - 2. * open);
        let within = s.in_wormhole();
        let (l, n) = within.unwrap_or((0., out));
        a[0] = mid.extend(open).into();
        a[1] = side.extend(w::block()).into();
        a[2] = up.extend(s.timer % 600.).into();
        a[3] = out.extend(within.is_some() as u8 as f32).into();
        a[4] = n.extend(l * 20.).into();
        let (throat, edge, long) = w::sizes();
        a[5] = [throat * 20., edge * 20., long * 20., 0.];
        let Some((hole, run)) = s.wormhole().zip(s.run()) else { return };
        let mut known = self.beyond.lock().unwrap();
        if known.as_ref().is_none_or(|k| k.0 != hole.to) {
            *known = Some((hole.to, heavens::elsewhere(run, hole.to)));
        }
        let far = &known.as_ref().unwrap().1;
        const SKY: usize = 6 + heavens::ROWS;
        a[6..SKY].copy_from_slice(&far.rows);
        for (row, axis) in a[SKY..].iter_mut().zip([Vec3::X, Vec3::Y, Vec3::Z]) {
            *row = (far.turn * s.flight.attitude * axis).extend(0.).into();
        }
        a[SKY + 3] = far.at.extend(0.).into();
        let shine = if styles::styled() { far.shine } else { Vec3::ONE };
        a[SKY + 4] = shine.extend(0.).into();
    }
    /// The other ships and all guns for trace.wgsl. `boxes` are the cells that each
    /// slot has something in.
    fn fleet(&self, boxes: &[(Vec3, Vec3)]) -> Vec<[f32; 4]> {
        let s = &self.sim;
        let mut a = vec![[0.; 4]; FLEET_ROWS];
        let sun = s.flight.attitude.inverse() * sun();
        // There is room for those of one.
        let mut works = Some(works(&s.design, s.timer)).filter(|w| *w > 0.);
        for (o, a) in s.others().zip(a.chunks_mut(SHIP_ROWS)) {
            let more = if works.is_none() { self::works(&o.design, s.timer) } else { 0. };
            works = works.or(Some(more).filter(|w| *w > 0.));
            let link = Link::new(&s.flight, &o.flight);
            let live = |d| o.ship.live(d) as u8 as f32;
            a[0] = link.point(s.flight.pivot).extend(o.slot as f32).into();
            a[1] = link.turn.into();
            a[2] = (link.turn * sun).extend(0.).into();
            let tiled = (o.design.is_some() as u8 + o.ship.station() as u8) as f32;
            a[3] = [tiled, 1., live(Device::Propulsion), style(&o.design)];
            let lamps = live(Device::Floodlight);
            a[4] = [glow(o.coolant), 0., lamps, o.ship.brightness(s.timer)];
            a[5] = boxes[o.slot].0.extend(more).into();
            a[6] = boxes[o.slot].1.extend(0.).into();
            lights(&o.ship, &mut a[7..]);
        }
        for (i, (pivot, aim, intact, barrel)) in self.rails().into_iter().enumerate() {
            let j = REST * SHIP_ROWS + 3 * i;
            a[j] = pivot.extend(intact).into();
            a[j + 1] = aim.into();
            a[j + 2] = barrel;
        }
        for (i, (lo, hi)) in self.haze().into_iter().enumerate() {
            let j = REST * SHIP_ROWS + 3 * GUNS + 2 * i;
            (a[j], a[j + 1]) = (lo, hi);
        }
        a
    }
    /// Air that blows out of any ship, in the cells of this one: from where and how hard,
    /// which way and how wide the hole is, and then how far it goes and the time. The
    /// nearest, if there are too many.
    fn jets(&self) -> Vec<[[f32; 4]; 3]> {
        let s = &self.sim;
        let mut all: Vec<_> = s.cabin.iter().flat_map(|c| c.jets.iter().copied()).collect();
        for o in s.others() {
            let link = Link::new(&o.flight, &s.flight);
            let theirs = o.cabin.iter().flat_map(|c| &c.jets);
            all.extend(theirs.map(|j| nominal::breach::Jet { at: link.point(j.at), out: link.turn * j.out, ..*j }));
        }
        let eye = s.eye().0;
        all.sort_by(|a, b| a.at.distance_squared(eye).total_cmp(&b.at.distance_squared(eye)));
        all.iter()
            .take(JETS)
            .map(|j| {
                let wide = j.radius.clamp(1., 20.);
                let far = (30. + 12. * wide).min(240.);
                [j.at.extend(j.force).into(), j.out.normalize_or(Vec3::Y).extend(wide).into(), [far, s.timer % 600., 0., 0.]]
            })
            .collect()
    }
    /// Boxes of haze in rooms where the pressure changes, on any ship: a corner and how
    /// thick it is, the other corner and which ship. The nearest, if there are too many.
    fn haze(&self) -> Vec<([f32; 4], [f32; 4])> {
        let s = &self.sim;
        let own = std::iter::once((s.ship.pods.len(), s.cabin.as_ref(), s.eye().0));
        let others = s.others().map(|o| {
            let link = Link::new(&s.flight, &o.flight);
            (o.ship.pods.len(), o.cabin.as_ref(), link.point(s.eye().0))
        });
        let mut all = Vec::new();
        for (deck, (pods, cabin, eye)) in own.chain(others).enumerate() {
            let Some(cabin) = cabin else { continue };
            for pod in 0..pods {
                // In steps, so that the last of it does not keep restarting the image.
                let thick = (cabin.haze(pod) * 64.).round() / 64.;
                if thick < 0.03 {
                    continue;
                }
                for (lo, hi) in cabin.boxes(pod) {
                    let (lo, hi) = (lo.as_vec3(), (*hi + 1).as_vec3());
                    let far = eye.distance((lo + hi) * 0.5);
                    all.push((far, lo.extend(thick).into(), hi.extend(deck as f32).into()));
                }
            }
        }
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().take(HAZE).map(|a| (a.1, a.2)).collect()
    }
    fn yard_params(&self, a: &mut [[f32; 4]]) {
        let s = &self.sim;
        let view = s.eye().0;
        let live = s.ship.live(Device::Propulsion) as u8 as f32;
        let edit = self.yard.as_ref();
        a[0] = [
            (s.design.is_some() as u8 + s.ship.station() as u8) as f32,
            if edit.is_some() { 2. } else { 1. },
            live,
            edit.and_then(Editor::clip).unwrap_or(0.),
        ];
        a[1] = s.flight.pivot.extend(0.).into();
        let picked = s.item_box().filter(|_| edit.is_none() && s.offer().is_none());
        let place = if edit.is_none() && picked.is_none() { s.place_ahead() } else { None };
        let rack = if picked.is_none() && place.is_none() { self.rack_ahead() } else { None };
        let frame = match edit {
            Some(e) => e.frame(),
            // What a click or R would take, or else where what they hold would go.
            None => match (&picked, &place) {
                (Some((lo, hi, _)), _) | (_, Some(Place::Space(lo, hi))) => Some((*lo, *hi, true)),
                (_, Some(Place::Slot(item))) => {
                    let (lo, hi) = item.space(&s.slots);
                    Some((lo, hi, true))
                }
                _ => rack.as_ref().map(|(r, _)| {
                    let (mid, half) = (r.eye - Vec3::Y * 9., Vec3::new(9., 18., 9.));
                    (mid - half, mid + half, true)
                }),
            },
        };
        let radar = s.ship.pods.iter().filter_map(|p| p.mount.nav);
        let panels = radar.map(|n| n.panel);
        // Those with a page of their own say where that starts.
        let own = |p: &nominal::ship::Pod| match p.system {
            System::RepairStation => hud::BOTS,
            System::Depot => hud::DEPOT,
            _ => 0,
        };
        let mut panels: Vec<_> = panels
            .map(|p| (p, 0))
            .chain(s.ship.pods.iter().filter_map(|p| Some((p.mount.panel?, own(p)))))
            .chain(s.ship.pods.iter().filter_map(|p| {
                let page = match p.system {
                    System::Refinery => hud::REFINE,
                    _ if p.mount.hopper.is_some() => hud::PRESS,
                    _ => hud::CRAFT,
                };
                Some((p.mount.display?, page))
            }))
            .collect();
        if panels.len() > PANELS {
            // The nearest ones.
            let eye = s.eye().0;
            panels.sort_by(|a, b| a.0.corner.distance(eye).total_cmp(&b.0.corner.distance(eye)));
        }
        a[2] = [
            panels.len().min(PANELS) as f32,
            self.rails().len() as f32,
            frame.map_or(0., |f| if f.2 { 1. } else { 2. }),
            (s.guiding().is_some() && !s.on_screens() && !s.flying_free()) as u8 as f32,
        ];
        lights(&s.ship, &mut a[3..10]);
        if let Some((lo, hi, _)) = frame {
            a[10] = lo.extend(0.).into();
            a[11] = hi.extend(0.).into();
        }
        for (i, (p, page)) in panels.iter().take(PANELS).enumerate() {
            a[FIXED + 3 * i] = p.corner.extend(p.material as f32 + p.harm(&s.hull).packed()).into();
            a[FIXED + 1 + 3 * i] = p.across.extend(*page as f32).into();
            a[FIXED + 2 + 3 * i] = p.down.extend(p.tall + 100. * (32. - p.wide)).into();
        }
        let (fixed, a) = a.split_at_mut(SYSTEMS - BODIES);
        let mut near: Vec<_> = s
            .items
            .iter()
            .map(|i| (i.seen(&s.slots), i.rotation, i.spec(), i.half(), i.boxed(&s.slots)))
            .collect();
        for o in s.others() {
            let link = Link::new(&o.flight, &s.flight);
            near.extend(o.items.iter().map(|i| {
                (
                    link.point(i.seen(&o.slots)),
                    link.turn * i.rotation,
                    i.spec(),
                    i.half(),
                    i.boxed(&o.slots),
                )
            }));
        }
        // Friends hold what they carry in both hands, and not out in front of their eyes.
        for m in s.mate.iter().filter(|m| m.slot == s.slot) {
            let Some(i) = m.carry.and_then(|i| s.items.get(i)) else { continue };
            let frame = nominal::body::Frame::new(m.pos, m.head, m.crew.posture);
            let haul = self.gaits.get(&m.id).map_or(0., |g| g.haul);
            let frame = nominal::body::Frame { trunk: frame.trunk * glam::Quat::from_rotation_x(-0.28 * haul), ..frame };
            let (at, _) = figure::cargo(&frame, i.girth(), false, haul);
            if let Some(n) = near.iter_mut().find(|n| n.0 == i.pos) {
                (n.0, n.1) = (at, frame.trunk);
            }
        }
        // One's own is between the own hands.
        if let Some(i) = s.carry.and_then(|i| s.items.get(i)).filter(|_| s.mode == Mode::Suit && self.yard.is_none()) {
            let eye = s.pos + s.head * Vec3::new(0., 0., -2.);
            let haul = self.gaits.get(&s.id).map_or(0., |g| g.haul);
            let own = nominal::body::Frame::new(s.pos, s.head, s.crew.posture);
            // Or as for a friend, seen from behind.
            let (own, turn, first) = match s.onlooking() {
                true => {
                    let trunk = own.trunk * glam::Quat::from_rotation_x(-0.28 * haul);
                    (nominal::body::Frame { trunk, ..own }, trunk, false)
                }
                false => (nominal::body::Frame { eye, trunk: s.head, ..own }, s.head, true),
            };
            if let Some(n) = near.iter_mut().find(|n| n.0 == i.pos) {
                (n.0, n.1) = (figure::cargo(&own, i.girth(), first, haul).0, turn);
            }
        }
        let links = s.links();
        // From another ship to this one.
        let link = |slot: usize| links.iter().find(|l| l.0 == slot).map(|l| l.1);
        // Charges, blinking faster as they burn down.
        let all = &nominal::modules::catalog().items;
        if let Some(spec) = all.iter().find(|i| i.charge) {
            for c in &s.charges {
                let at = match link(c.slot) {
                    Some(l) => l.back(c.at),
                    None => c.at,
                };
                near.push((at, glam::Quat::IDENTITY, spec, 2.5, false));
            }
        }
        // Charges and the like on people's backs.
        for m in s.mate.iter().map(|m| &**m) {
            let Some(p) = m.back.filter(|p| !p.spec().plate) else {
                continue;
            };
            let frame = nominal::body::Frame::new(m.pos, m.head, m.crew.posture);
            let frame = match link(m.slot) {
                Some(l) => frame.moved(l, true),
                None => frame,
            };
            let at = frame.eye + frame.trunk * Vec3::new(0., -9., 8.5);
            near.push((at, frame.trunk, p.spec(), 3.5, false));
        }
        // Cells on their way into a hull, from a plate or the repair tool.
        let mut chips = Vec::new();
        let others = s.mate.iter().map(|m| &**m);
        let others = others.chain(s.foes.iter().map(|f| &f.person));
        let works = std::iter::once((s.slot, &s.weld)).chain(others.map(|m| (m.slot, &m.weld)));
        for (slot, w) in works {
            for c in &w.chips {
                let (at, turn) = match link(slot) {
                    Some(l) => (l.back(c.pos()), l.turn.inverse()),
                    None => (c.pos(), glam::Quat::IDENTITY),
                };
                // Bare metal takes on the look of the ship on its way.
                let bare = c.along() < 0.6 && !c.copper();
                let look = if bare { 2 } else { c.material };
                chips.push((at, turn, look));
            }
        }
        let own = s.bots.all.iter().filter(|b| !b.lost).map(|b| (s.slot, b));
        for (slot, b) in own.chain(s.others().flat_map(|o| o.bots.all.iter().filter(|b| !b.lost).map(|b| (o.slot, b)))) {
            for c in &b.chips {
                let (at, turn) = match link(slot) {
                    Some(l) => (l.back(c.pos()), l.turn.inverse()),
                    None => (c.pos(), glam::Quat::IDENTITY),
                };
                let bare = c.along() < 0.6 && !c.copper();
                chips.push((at, turn, if bare { 2 } else { c.material }));
            }
            // A canister hangs where a plate would.
            let docked = b.task == nominal::bots::Task::Docked;
            if let Some(l) = b.load.filter(|l| !l.spec().plate && !docked) {
                let (at, turn) = b.slung();
                let (at, turn) = match link(slot) {
                    Some(l) => (l.back(at), l.turn.inverse() * turn),
                    None => (at, turn),
                };
                near.push((at, turn, l.spec(), l.spec().width as f32 * 0.5, false));
            }
        }
        chips.truncate(CHIPS);
        near.sort_by(|a, b| {
            let d = |p: Vec3| p.distance_squared(view);
            d(a.0).total_cmp(&d(b.0))
        });
        // Foam in flight borrows places from the farthest items.
        let globs = s.foam.globs.len().min(ITEMS / 2 - 8);
        // One row is for something that is not there, only a line around where it would be.
        let ghost = place.as_ref().and_then(|p| match p {
            Place::Slot(i) => Some((i.seen(&s.slots), i.rotation, i.spec(), i.half(), i.boxed(&s.slots))),
            Place::Space(..) => None,
        });
        let room = ITEMS - globs - chips.len() - ghost.is_some() as usize;
        // What a click would take has a line around its own shape instead of a box.
        if let Some((.., i)) = picked {
            fixed[10][3] = match i {
                None => -1.,
                Some(i) => {
                    let at = s.items[i].seen(&s.slots);
                    near.iter().take(room).position(|n| n.0 == at).map_or(0., |n| n as f32 + 1.)
                }
            };
        }
        // It comes after everything that is drawn.
        let count = near.len().min(room) + globs + chips.len();
        match &place {
            Some(Place::Slot(_)) => fixed[10][3] = count as f32 + 1.,
            Some(Place::Space(..)) => fixed[10][3] = -1.,
            None if rack.is_some() => fixed[10][3] = 1000.,
            None => {}
        }
        let lit = s.ship.live(Device::Floodlight) as u8 as f32;
        // A room cut off from the trunk runs its lights off its own battery. One
        // value serves the whole ship, so go by the room this person is in.
        let own = s.ship.tile_pod(view);
        let cut = own.is_some_and(|p| !s.ship.pods[p].connected);
        let bright = match self.yard.is_some() || cut {
            true => 1.,
            false => s.ship.brightness(s.timer),
        };
        a[0] = [
            glow(s.coolant),
            count as f32,
            lit,
            bright,
        ];
        let props = nominal::torpedo::model().len() + nominal::arm::boom().len() + nominal::arm::hand().len();
        let drawn = near.iter().take(room).enumerate();
        for (i, item) in drawn.chain(ghost.iter().map(|g| (count, g))) {
            let (pos, rotation, spec, half, boxed) = item;
            a[1 + 3 * i] = pos.extend(*half).into();
            a[2 + 3 * i] = (*rotation).into();
            // Tools and canisters have models, which come after those of the arm.
            if let Some((size, at, fine)) = nominal::arms::model(spec, *boxed) {
                let far = size.as_vec3().length() * 0.5 / fine / 3f32.sqrt();
                a[1 + 3 * i][3] = far;
                let packed = size.x + 128 * (size.y + 128 * size.z);
                a[3 + 3 * i] = [packed as f32, ((props + at) / 4) as f32, fine, -1.];
                continue;
            }
            a[3 + 3 * i] = Vec3::from(spec.color).extend(0.).into();
        }
        for (i, g) in s.foam.globs.iter().rev().take(globs).enumerate() {
            let j = 1 + 3 * (near.len().min(room) + i);
            a[j] = g.pos.extend(g.half()).into();
            a[j + 1] = glam::Quat::IDENTITY.into();
            // One in the last place means no crate markings.
            a[j + 2] = [0.06, 0.62, 0.45, 1.];
        }
        for (i, (at, turn, look)) in chips.into_iter().enumerate() {
            let j = 1 + 3 * (near.len().min(room) + globs + i);
            a[j] = at.extend(0.48).into();
            a[j + 1] = turn.into();
            // From two up it is a material of the hull.
            a[j + 2] = [0., 0., 0., 2. + look as f32];
        }
        // Those of all ships, the nearest first, whichever one the eye is on.
        let shine = |ship: &nominal::ship::Ship| -> Vec<(Vec3, Vec3)> {
            let on = |p: &&nominal::ship::Pod| {
                p.system == System::Floodlight && ship.live_at(Device::Floodlight, p.spec.id)
            };
            let lamp = |p: &nominal::ship::Pod| {
                let (lo, hi) = p.bounds.unwrap_or_default();
                let (f, n) = (p.facing.as_vec3(), p.normal.as_vec3());
                // Along the hull outside, and into the room in a hangar.
                let tilt = if p.inside { 0.8 } else { -0.35 };
                let reach = (hi - lo + 1).as_vec3().dot(f.abs()) * 0.5 + 1.;
                (p.center + f * reach + n * 3., (f + n * tilt).normalize())
            };
            ship.pods.iter().filter(on).map(lamp).collect()
        };
        let mut lamps = shine(&s.ship);
        for o in s.others() {
            let l = Link::new(&s.flight, &o.flight);
            let far = shine(&o.ship).into_iter();
            lamps.extend(far.map(|(at, way)| (l.back(at), l.turn.inverse() * way)));
        }
        lamps.sort_by(|a, b| {
            let d = |p: Vec3| p.distance_squared(view);
            d(a.0).total_cmp(&d(b.0))
        });
        for (i, (at, way)) in lamps.into_iter().take(LAMPS).enumerate() {
            let j = 1 + 3 * ITEMS + 2 * i;
            a[j] = at.extend(1.).into();
            a[j + 1] = way.extend(0.).into();
        }
    }
    /// The View uniform, and five rows for each of the pieces.
    fn params(&self, width: u32, height: u32) -> ([[f32; 4]; ROWS], Vec<[f32; 4]>) {
        let s = &self.sim;
        let (eye, head) = s.eye();
        let eye = eye + self.shake();
        let [d, r, u] = [Vec3::NEG_Z, Vec3::X, Vec3::Y].map(|v| head * v);
        let q = s.flight.attitude;
        let mut a = [[0.; 4]; ROWS];
        a[0] = eye.extend(0.).into();
        a[1] = d.extend(s.lens()).into();
        a[2] = r.extend(0.).into();
        a[3] = u.extend(if self.yard.is_some() { 0. } else { s.visor() }).into();
        a[4] = (q.inverse() * sun()).extend(EXPOSURE).into();
        // To the axes that the stars and planets are in.
        let sky = heavens::around(s);
        for (row, axis) in a[5..].iter_mut().zip([Vec3::X, Vec3::Y, Vec3::Z]) {
            *row = (sky.turn * q * axis).extend(0.).into();
        }
        a[8] = s.flight.pos.extend(0.).into();
        a[SPACE..SPACE + heavens::ROWS].copy_from_slice(&sky.rows);
        a[SPACE + heavens::ROWS] = sky.at.extend(self.scope.map_or(0., |s| s.1)).into();
        let shine = if styles::styled() { sky.shine } else { Vec3::ONE };
        a[SPACE + heavens::ROWS + 1] = shine.extend(0.).into();
        self.hole(&mut a[HOLE..]);
        // Only the stock ship is lit by zones. It may be any of them.
        let stock = match s.design.is_none() {
            true => Some(&s.ship),
            false => s.others().find(|o| o.design.is_none()).map(|o| &o.ship),
        };
        for (i, (ship, p)) in stock
            .iter()
            .flat_map(|ship| ship.pods.iter().map(move |p| (ship, p)))
            .filter(|(_, p)| p.spec.role != Role::Weapons)
            .enumerate()
        {
            a[9 + i] = [
                p.spec.end as f32,
                ship.live(Device::Light(p.spec.id)) as u8 as f32,
                0.,
                0.,
            ];
        }
        a[FLEET] = [s.others().count() as f32, s.slot as f32, style(&s.design), works(&s.design, s.timer)];
        self.sparks(&mut a[EFFECTS..]);
        for (k, m) in s.monitors().into_iter().flatten().enumerate() {
            if m.size.x < 1. {
                continue;
            }
            let row = &mut a[MONITORS + 5 * k..];
            row[1] = m.across.extend(m.size.x).into();
            row[2] = m.down.extend(m.size.y).into();
            // Dark, unless there is a camera and it works.
            let large = if s.viewing().is_some() { 4. } else { 0. };
            row[0] = m.corner.extend(1. + large).into();
            let feed = s.shown(k).map(|f| f.1);
            if let Some(nominal::camera::Feed::Page(p)) = feed.filter(|f| s.lit(*f)) {
                // Text and lines, drawn in hud.rs.
                row[0][3] = 2. + large + 8. * (1 + p as u8) as f32;
            }
            if let Some((eye, turn)) = feed.and_then(|f| s.sees(f)) {
                let zoom = if k == 0 && s.on_screens() {
                    s.power
                } else {
                    1.
                };
                row[0][3] = row[0][3].max(2. + large);
                row[3] = eye.extend(nominal::editor::LENS / zoom).into();
                row[4] = turn.into();
            }
            row[0][3] += nominal::crt::Harm::of(&s.hull, &m, nominal::camera::MATERIAL).packed();
        }
        let desk = s.ship.pods.get(s.station).and_then(|p| p.mount.nav);
        if let (Some(((eye, turn), _)), Some(nav)) = (self.scope, desk) {
            let (row, p) = (&mut a[MONITORS + 5 * SCOPE..], nav.panel);
            row[0] = p.corner.extend(2. + p.harm(&s.hull).packed()).into();
            row[1] = p.across.extend(p.size().x).into();
            row[2] = p.down.extend(p.size().y).into();
            row[3] = eye.extend(nominal::sim::SCOPE).into();
            row[4] = turn.into();
        }
        if s.design.is_some() {
            mark(&s.ship, &mut a[FEEDS..], |pod| s.ship.picture(pod as usize));
        } else {
            // The stock ship has two, for the helm and the gun.
            for (role, bit) in [(Role::Bridge, 1.), (Role::Weapons, 2.)] {
                let pod = s.ship.pods.iter().position(|p| p.spec.role == role);
                a[FEEDS][0] += pod.map_or(0., |i| s.ship.picture(i) as u8 as f32 * bit);
            }
        }
        if self.yard.is_none() {
            for i in s.flashing() {
                a[BEACONS + i / 64][i / 16 % 4] += (1 << (i % 16)) as f32;
            }
        }
        let (behind, view) = (s.onlooking(), s.eye().0);
        if s.flash {
            // The lamp is on the head, wherever the picture is taken from.
            let (at, way) = match behind {
                true => (s.pos + s.head * Vec3::new(0., 1., -7.), s.head * Vec3::NEG_Z),
                false => (eye, d),
            };
            for k in 0..3 {
                a[5 + k][3] = at[k];
                a[[0, 2, 8][k]][3] = way[k];
            }
        }
        a[FRAME] = [width as f32, height as f32, 0., s.flash as u8 as f32];
        let gun = s.gunner().map(|k| &s.guns[k]);
        a[GUN] = [0., 0., gun.map_or(0., |g| g.pulse), 0.];
        a[SIGHT] = [
            s.beam,
            0.,
            (s.mode == Mode::Console(Role::Weapons) && !s.on_screens() && !behind) as u8 as f32,
            gun.is_some_and(|g| s.ship.pods[g.pod].terminal) as u8 as f32,
        ];
        let shown = &s.debris.bodies;
        let bodies = shown.iter().map(|b| {
            let (center, rot) = b.relative(&s.flight);
            (center, rot, b.size, b.offset)
        });
        // The model sits at the start of the atlas. Nobody sees the one they ride.
        let unseen = |t: &&nominal::torpedo::Torpedo| !s.riding(t);
        let flying = s.ordnance.torpedoes.iter().filter(unseen).map(|t| {
            let rot = s.flight.attitude.inverse() * t.rotation;
            (s.local(t.pos), rot, nominal::torpedo::SIZE, 0)
        });
        let model = nominal::torpedo::model().len();
        let links = s.links();
        let link = |slot: usize| links.iter().find(|l| l.0 == slot).map(|l| l.1);
        // The arms of all ships. Their models come after the torpedo.
        let own = s.arm.as_ref().map(nominal::arm::Arm::limbs);
        let theirs = s.others().filter_map(|o| {
            let link = Link::new(&o.flight, &s.flight);
            let limbs = o.arm.as_ref()?.limbs();
            Some(limbs.map(|(p, q)| (link.point(p), link.turn * q)))
        });
        let limbs = own.into_iter().chain(theirs);
        let boom = model;
        let hand = boom + nominal::arm::boom().len();
        let limbs = limbs.flat_map(|l| {
            use nominal::arm::{HAND, TUBE};
            let sorts = [(TUBE, boom), (TUBE, boom), (HAND, hand)];
            l.into_iter()
                .zip(sorts)
                .map(|((p, q), (size, offset))| (p, q, size, offset))
        });
        // Weapons in hand, which come last.
        let first = hand + nominal::arm::hand().len();
        let grip = move |eye: Vec3, head: glam::Quat, posture, tool, own| {
            let trunk = nominal::body::Frame::new(eye, head, posture).trunk;
            wield(eye, head, trunk, tool, own).map(|(mid, size, at, _)| (mid, head, size, first + at))
        };
        let own = (s.mode == Mode::Suit).then(|| grip(s.pos, s.head, s.crew.posture, s.tool, !behind));
        let folk = s.mate.iter().map(|m| &**m);
        let folk = folk.chain(s.foes.iter().map(|f| &f.person));
        let grips = folk.filter(|m| m.mode == Mode::Suit).filter_map(|m| {
            let l = if m.slot == s.slot { None } else { Some(link(m.slot)?) };
            let (mid, turn, size, at) = grip(m.pos, m.head, m.crew.posture, m.tool, false)?;
            let (mid, turn) = l.map_or((mid, turn), |l| (l.back(mid), l.turn.inverse() * turn));
            (mid.distance(view) < NEAR).then_some((mid, turn, size, at))
        });
        let grips = own.flatten().into_iter().chain(grips.take(PEOPLE));
        // Hull plates on backs, or out beside the work. Nobody sees their own back.
        let slab = first + nominal::arms::bytes();
        let show = move |eye: Vec3,
                         head,
                         trunk,
                         w: &nominal::weld::Weld,
                         back: Option<nominal::pack::Pack>| {
            let left = back.filter(|p| p.spec().plate).map_or(0, |p| p.left);
            let (mid, turn) = nominal::pack::place(eye, head, trunk, w.out, w.near);
            nominal::pack::boxes(left)
                .map(move |(size, at, off)| (mid + turn * off, turn, size, slab + at))
        };
        let frame = nominal::body::Frame::new(s.pos, s.head, s.crew.posture);
        let own = s.back.filter(|_| s.weld.out > 0. || behind);
        let own = show(s.pos, s.head, frame.trunk, &s.weld, own);
        let folk = s.mate.iter().map(|m| &**m);
        let folk = folk.chain(s.foes.iter().map(|f| &f.person));
        let plates = folk.filter(|m| m.back.is_some()).filter_map(|m| {
            let frame = nominal::body::Frame::new(m.pos, m.head, m.crew.posture);
            let (frame, head) = if m.slot == s.slot {
                (frame, m.head)
            } else {
                let l = link(m.slot)?;
                (frame.moved(l, true), l.turn.inverse() * m.head)
            };
            let near = frame.eye.distance(view) < NEAR;
            near.then(|| show(frame.eye, head, frame.trunk, &m.weld, m.back))
        });
        let plates = own.chain(plates.take(PLATES).flatten());
        // Last, so that it is what goes if there is no room.
        let all = bodies.chain(flying).chain(limbs);
        let tube = slab + nominal::pack::model().len();
        let bridge = s.bridge_parts().into_iter().take(nominal::bridge::MOST);
        let bridge = bridge.map(move |(p, q, size, at)| (p, q, size, tube + at));
        // Bots, each with its plate.
        let model = tube + nominal::bridge::BYTES;
        let own = s.bots.all.iter().filter(|b| !b.lost).map(|b| (None, b));
        let theirs = s.others().flat_map(|o| o.bots.all.iter().filter(|b| !b.lost).map(|b| (Some(o.slot), b)));
        let mut bots: Vec<_> = Vec::new();
        for (slot, b) in own.chain(theirs) {
            let l = slot.and_then(link);
            let see = |(p, q): (Vec3, glam::Quat)| match l {
                Some(l) => (l.back(p), (l.turn.inverse() * q).normalize()),
                None => (p, q),
            };
            let (at, turn) = see((b.pos, b.turn));
            let far = at.distance(view);
            if far > NEAR {
                continue;
            }
            bots.push((far, (at, turn, nominal::bots::SIZE, model)));
            // In its bay there is no room to show it.
            let docked = b.task == nominal::bots::Task::Docked;
            let left = b.load.filter(|l| l.spec().plate && !docked).map_or(0, |l| l.left);
            let (mid, turn) = see(b.slung());
            bots.extend(nominal::pack::boxes(left).map(|(size, at, off)| (far, (mid + turn * off, turn, size, slab + at))));
        }
        bots.sort_by(|a, b| a.0.total_cmp(&b.0));
        let bots = bots.into_iter().take(BOTS).map(|b| b.1);
        let tools = first..first + nominal::arms::bytes();
        let all = all.chain(grips).chain(plates).chain(bots).chain(bridge);
        let mut parts = Vec::new();
        for (i, (center, rot, size, offset)) in all.take(PIECES).enumerate() {
            a[GUN][3] = (i + 1) as f32;
            let j = 5 * i;
            parts.resize(j + 5, [0.; 4]);
            let a = &mut parts;
            a[j] = center.extend((offset / 4) as f32).into();
            let inside = (tube..tube + nominal::bridge::BYTES).contains(&offset);
            // Below 0 is a style.
            let style = shown.get(i).and_then(|b| self.styles.get(&b.id)).map_or(0., |s| -(*s as f32));
            a[j + 1] = size.as_vec3().extend(if inside { 1. } else { style }).into();
            for (k, axis) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
                a[j + 2 + k] = (rot * axis).extend(0.).into()
            }
            // Pieces keep the texture that they had as part of a ship.
            if let Some(b) = shown.get(i) {
                let o = b.origin.max(glam::IVec3::ZERO);
                a[j + 3][3] = (o.x + 512 * o.y) as f32;
                a[j + 4][3] = o.z as f32;
                // They get the same smooth steps and worn edges, too.
                a[j + 2][3] = 1.;
            }
            // Tools have finer voxels.
            if tools.contains(&offset) {
                a[j + 2][3] = nominal::arms::FINE as f32;
            }
        }
        self.yard_params(&mut a[BODIES..]);
        (a, parts)
    }
}
/// `width` is that of the world, and `sheet` that of the picture if there is no window.
/// A window without a width gets what is smooth, up to every pixel of its screen.
fn setup(win: Option<Arc<Window>>, width: Option<u32>, sheet: u32, sim: Sim) -> App {
    let fixed = width.is_some();
    let width = width.unwrap_or_else(|| {
        let screen = win.as_ref().and_then(|w| w.current_monitor()).map(|m| m.size());
        let wide = screen.map_or(1600, |s| s.width.min(s.height * 16 / 9));
        wide.next_multiple_of(16).clamp(1280, 3840)
    });
    let gpu = pollster::block_on(Gpu::new(win, width, width * 9 / 16, sheet, fixed));
    diagnostics::note("Starting simulation");
    let mut app = App::new();
    app.insert_resource(Game {
        sim,
        overlay: true,
        leak_vision: true,
        spoken: None,
        voices: Vec::new(),
        beyond: Default::default(),
        yard: None,
        build: None,
        thrown: Default::default(),
        leaning: Default::default(),
        balls: Default::default(),
        glint: None,
        shower: Default::default(),
        fx: Default::default(),
        streaks: Vec::new(),
        gaits: Default::default(),
        coats: Default::default(),
        tools: Default::default(),
        lineup: Vec::new(),
        styles: Default::default(),
        notes: Vec::new(),
        held: None,
        nav: Default::default(),
        scope: None,
    })
    .insert_resource(gpu)
    .add_systems(Update, renderer::draw);
    app
}
/// The viewing room: from a seat, the walls around it, and the seats themselves.
fn viewing_view(s: &mut Sim, view: &str) {
    for _ in 0..5 {
        s.step(nominal::flight::Input::default());
    }
    let mut pods = s.ship.pods.iter();
    let room = pods.position(|p| p.mount.seats[0].is_some());
    let room = room.expect("a viewing room");
    let mount = s.ship.pods[room].mount;
    let c = s.ship.pods[room].center;
    s.pos = mount.seats[4].unwrap();
    s.head = mount.facing;
    s.station = room;
    s.mode = Mode::Console(Role::Passenger);
    let from = |s: &mut Sim, a: Vec3, b: Vec3| {
        s.mode = Mode::Suit;
        s.pos = c + mount.facing * a;
        s.head = nominal::camera::level((c + mount.facing * b - s.pos).normalize());
    };
    match view {
        "viewing-split" => {
            s.ship.pods[room].walls.joined[0] = false;
            s.pos -= mount.facing * Vec3::NEG_Z * -4.;
        }
        // Pages of the sensor station: one on the double screen, and two side by side.
        "viewing-radar" | "viewing-pages" => {
            use nominal::{camera::Feed, sensors::Page};
            let list = s.feeds(nominal::camera::Desk::Viewing);
            let find = |p| list.iter().position(|f| *f == Feed::Page(p));
            let pair = match view {
                "viewing-radar" => [Page::Tactical, Page::Life],
                _ => [Page::System, Page::Life],
            };
            let walls = &mut s.ship.pods[room].walls;
            walls.joined[0] = view == "viewing-radar";
            for (k, p) in pair.into_iter().enumerate() {
                walls.feed[k] = find(p).expect("a sensor station") as u8;
            }
            from(s, Vec3::new(0., 8., -20.), Vec3::new(0., 2., -55.));
        }
        "viewing-side" => from(s, Vec3::new(-38., 12., 20.), Vec3::new(50., 0., -22.)),
        "viewing-aft" => from(s, Vec3::new(20., 14., -44.), Vec3::new(-12., -2., 50.)),
        "viewing-seats" => from(s, Vec3::new(-42., 16., 42.), Vec3::new(14., -10., -30.)),
        _ => {}
    }
}
/// The carrier's drones, as each of the `drone` views shows them.
fn drone_view(s: &mut Sim, view: &str) {
    use nominal::{coop::Action, pack::Pack, sim::Tool};
    let text = nominal::parts::HULLS.iter().find(|p| p.0 == "DRONE SHIP");
    let design = nominal::parts::Design::from_text(text.unwrap().1).expect("a carrier");
    *s = Sim::from_design(&design);
    let step = |s: &mut Sim, n: usize, axes: Vec3, trigger: bool| {
        for _ in 0..n {
            s.step(nominal::flight::Input {
                axes,
                trigger,
                ..Default::default()
            });
        }
    };
    let look = |s: &mut Sim, at: Vec3, to: Vec3| {
        s.mode = Mode::Suit;
        s.pos = at;
        s.velocity = Vec3::ZERO;
        s.head = nominal::camera::level((to - at).normalize());
    };
    let still = Vec3::ZERO;
    step(s, 3, still, false);
    let home = s.cradles()[0].1;
    // Left and right mounts of the first one, by hand.
    let mount = |s: &mut Sim, side: f32, tool: Tool| {
        let to = home + Vec3::new(8.5 * side, -2.5, -15.5);
        look(s, home + Vec3::new(10. * side, 18., -16.), to);
        s.belt[0] = Some(tool);
        s.arms.take_full(tool);
        s.tool = tool;
        s.act(Action::Spin);
    };
    mount(s, 1., Tool::Pistol);
    if view == "drone-out" {
        s.back = Some(Pack {
            kind: nominal::modules::item("CHARGE").unwrap(),
            left: 0,
        });
        s.act(Action::Spin);
    } else {
        mount(s, -1., Tool::Foam);
    }
    let sit = |s: &mut Sim| {
        let desk = s.ship.pods.iter().position(|p| p.spec.role == Role::Drone);
        s.station = desk.expect("a desk");
        s.pos = s.ship.pods[s.station].mount.seat;
        s.head = s.ship.pods[s.station].mount.facing;
        s.mode = Mode::Console(Role::Drone);
        s.camera = 0;
    };
    let from = home + Vec3::new(-15., 25., 17.);
    match view {
        "drone-desk" => {
            sit(s);
            let seat = s.pos;
            look(s, seat + Vec3::new(8., 6., 16.), seat - Vec3::Z * 30.);
            step(s, 2, still, false);
            return;
        }
        "drone-tools" => {
            let to = home + Vec3::new(8.5, -2.5, -15.5);
            look(s, home + Vec3::new(-3., 22., -17.), to);
            s.belt[0] = None;
        }
        "drone-repair" => {
            let i = s.debris.find(s.fleet.all[0].id).unwrap();
            for (a, r) in [
                (Vec3::new(27., 7., 30.), 6.),
                (Vec3::new(24., 9., 16.), 4.),
                (Vec3::new(15., 11., 27.), 3.5),
            ] {
                s.debris.cut(i, a - Vec3::Z * 5., a + Vec3::Z * 4., r);
            }
            step(s, 20, still, false);
            s.belt[0] = Some(Tool::Weld);
            s.tool = Tool::Weld;
            s.back = Some(Pack::plate());
            let to = home + Vec3::new(11., 1., 10.);
            for _ in 0..60 {
                look(s, home + Vec3::new(3., 26., 2.), to);
                step(s, 1, still, true);
            }
            return;
        }
        "drone-bay" => {
            s.back = None;
            look(s, from, home + Vec3::new(3., 2., -12.));
        }
        _ => {
            sit(s);
            step(s, 1, still, false);
            s.act(Action::Spin);
            step(s, 60 * 16, still, false);
            if view == "drone-open" {
                s.crew.suited = true;
                look(s, from, home + Vec3::new(3., 2., -12.));
                step(s, 1, still, false);
                return;
            }
            s.act(Action::Hatch);
            step(s, 60 * 5, Vec3::NEG_Z, false);
            if view == "drone-out" {
                s.crew.suited = true;
                step(s, 60, still, false);
                let b = s.drone_body(0).unwrap();
                let at = b.relative(&s.flight).0;
                look(s, at + Vec3::new(-46., 26., -58.), at + Vec3::Z * 8.);
                step(s, 1, still, false);
                return;
            }
            // Around to look back at the ship.
            for _ in 0..60 {
                s.step(nominal::flight::Input {
                    axes: Vec3::new(-1., 0.4, 0.),
                    ..Default::default()
                });
            }
            for n in 0..150 {
                let turn = [if n < 130 { -0.0205 } else { 0. }, 0.];
                s.step(nominal::flight::Input {
                    turn,
                    ..Default::default()
                });
            }
        }
    }
    step(s, 1, still, false);
}
/// An asteroid: whole, cut open, from the helm, as a scan shows it, and a piece
/// and cubes of it in the hangar. And a comet with its tail, from where a ship arrives.
fn asteroid_view(s: &mut Sim, own: &nominal::parts::Design, view: &str) {
    use nominal::{
        parts::{Design, HULLS},
        sensors::Key,
    };
    let scan = view == "asteroid-scan";
    let name = if scan { "GUNSHIP" } else { "SALVAGE TUG" };
    let text = HULLS.iter().find(|p| p.0 == name).expect("a ship").1;
    let design = if view == "refinery" { own.clone() } else { Design::from_text(text).expect("a ship") };
    // Which asteroid: one with metal if nothing else is asked for.
    let (view, round) = match view {
        "asteroid-ice" => ("asteroid", 1),
        "asteroid-rock" => ("asteroid", 3),
        "comet" | "comet-near" | "comet-drill" | "comet-slug" | "comet-torpedo" => (view, 1),
        _ => (view, 0),
    };
    *s = Sim::mining(&design, 7, round, false);
    let look = |s: &mut Sim, at: Vec3, to: Vec3| {
        s.mode = Mode::Suit;
        s.crew.suited = true;
        s.crew.tank = 100.;
        s.pos = at;
        let d = (to - at).normalize();
        s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
            * glam::Quat::from_rotation_x(d.y.asin());
    };
    let step = |s: &mut Sim, n: usize| {
        for _ in 0..n {
            s.step(Default::default());
        }
    };
    let o = s.other.as_mut().unwrap();
    let (c, far) = (o.flight.pivot, o.flight.pos);
    match view {
        "asteroid" | "asteroid-cut" => {
            // A little to one side of the sun, for shadows.
            let sun = Vec3::new(1., 0.35, 0.8).normalize();
            let o = s.other.as_mut().unwrap();
            if view == "asteroid-cut" {
                // Half of it out of the way, on the side that is in view.
                let way = o.flight.attitude.inverse() * sun;
                for z in 0..512 {
                    for y in 0..448 {
                        for x in 0..448 {
                            let p = glam::IVec3::new(x, y, z);
                            if (p.as_vec3() - c).dot(way) > 12. && o.hull.get(p) != 0 {
                                o.hull.set(p, 0);
                            }
                        }
                    }
                }
            }
            let to = s.local(far);
            let at = s.local(far + sun * 11.5);
            look(s, at, to);
        }
        "comet" | "comet-near" => {
            let to = far + Vec3::new(-16., -14., -5.);
            let at = far + if view == "comet" { Vec3::new(6., 12., 75.) } else { Vec3::new(-3., 8., 22.) };
            let (at, to) = (s.local(at), s.local(to));
            look(s, at, to);
        }
        // Cracks in the ice, some way into it.
        "comet-drill" | "comet-slug" | "comet-torpedo" => {
            let sun = Vec3::new(1., 0.35, 0.8).normalize();
            let arg = |n: usize, or: f32| std::env::var(["BLOWS", "WAIT"][n]).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
            let slot = s.other.as_ref().unwrap().slot;
            for _ in 0..arg(0, 1.) as usize {
                let (at, to) = (s.local(far + sun * 13.), s.local(far));
                look(s, at, to);
                s.try_aboard(slot, |s| {
                    let (o, d) = (s.pos, s.basis()[0]);
                    let hit = s.hull.pick(o, d).unwrap_or(o + d * 40.);
                    match view {
                        "comet-slug" => drop(s.gouge(hit, hit + d * 90., 2.2)),
                        "comet-torpedo" => drop(s.gouge(hit, hit + d * 14., 16.)),
                        _ => drop(s.gouge(hit, hit + d * 3., 4.)),
                    }
                });
                let t = std::time::Instant::now();
                let mut most = 0.;
                for _ in 0..60 {
                    let t = std::time::Instant::now();
                    step(s, 1);
                    most = f32::max(most, t.elapsed().as_secs_f32() * 1000.);
                }
                let left = s.try_aboard(slot, |s| s.hull.counts.iter().sum::<u32>());
                let mut all: Vec<usize> = s.debris.bodies.iter().map(|b| b.cells).collect();
                all.sort();
                eprintln!("{:?} for a second, worst {most:.1} ms, hull {left:?}, pieces {all:?}", t.elapsed());
            }
            step(s, (arg(1, 0.) * 60.) as usize);
            let (at, to) = (s.local(far + sun * 13.), s.local(far));
            look(s, at, to);
        }
        "asteroid-helm" => {
            s.pos = s.ship.pods[0].mount.seat;
            s.mode = Mode::Console(Role::Bridge);
            s.flight.pos = far + Vec3::new(0., 1., 30.);
            step(s, 2);
        }
        "asteroid-scan" => {
            let nav = s.ship.pods[0].mount.nav.expect("a radar");
            (s.pos, s.head) = (nav.seat, nav.view());
            s.mode = Mode::Console(Role::Nav);
            let o = s.other.as_ref().unwrap().slot;
            s.press(Key::Page(nominal::sensors::Page::Tactical));
            s.press(Key::Scan(Some(o)));
            step(s, 2);
            step(s, 500);
        }
        _ => {
            for k in 0..s.piles.len() {
                for i in 0..s.piles[k].cubes.len() {
                    let room = if s.piles[k].outlet() { 4 } else { 22 };
                    if i >= room || s.piles[k].next(i) != Some(i) {
                        continue;
                    }
                    if !matches!(
                        s.piles[k].tray,
                        nominal::press::Tray::Pen | nominal::press::Tray::Cubes
                    ) {
                        continue;
                    }
                    // One column after another of each metal.
                    let ore = (i % 3 + i / 3 * 2 + k) % nominal::asteroid::KINDS;
                    let mut w = nominal::salvage::Worth::default();
                    w.tonnes = nominal::asteroid::ORES[ore].load;
                    w.metals[ore] = w.tonnes;
                    let c = nominal::press::cube(w, Vec3::ZERO).expect("a cube");
                    s.place_item(k, i, c);
                }
            }
            let bay = s.ship.pods.iter().find_map(|p| p.hold).expect("a hangar");
            let middle = (bay.0 + bay.1).as_vec3() * 0.5;
            let floor = bay.0.y as f32;
            if view == "refinery" {
                s.ship.pods.iter_mut().for_each(|p| p.fuel *= 0.5);
                s.press.ice = 4.2;
                let p = s.ship.pods.iter().find(|p| p.system == System::Refinery).expect("a refinery");
                let (c, out) = (p.center, p.normal.as_vec3());
                step(s, 90);
                s.debris.bodies.clear();
                look(s, c + out * 58. + Vec3::new(-10., 14., -12.), c);
                step(s, 1);
                return;
            }
            if view.starts_with("crafter") {
                let k = match view {
                    "crafter-foam" => 6,
                    "crafter-plates" => 0,
                    _ => 1,
                };
                let r = &nominal::craft::RECIPES[k];
                let mut pods = s.ship.pods.iter();
                let p = pods
                    .find(|p| p.system == System::Crafter)
                    .expect("a crafter");
                let (c, out) = (p.center, p.normal.as_vec3());
                s.press.product = k;
                s.press.stock[r.ore] = r.need * 3.;
                step(s, (60. * r.time * 1.3) as usize);
                s.debris.bodies.clear();
                look(s, c + out * 52. + Vec3::new(-14., 10., 0.), c);
                step(s, 1);
                return;
            }
            let at = Vec3::new(middle.x + 4., floor + 78., bay.0.z as f32 + 26.);
            look(s, at, Vec3::new(middle.x, floor + 24., bay.1.z as f32));
        }
    }
}
/// Offscreen poses on a salvage job: the start, a friend on the deck, the arm at
/// work with its desk, the hangar empty and in use, a piece in hand, and the ship
/// from outside.
fn job_view(s: &mut Sim, design: &nominal::parts::Design, view: &str) {
    *s = Sim::salvage(
        design,
        7,
        1,
        view.starts_with("mate-hold-") || matches!(view, "mate" | "mate-seat" | "mate-desk" | "seat-up" | "seat-down" | "seat-aside" | "seat-push" | "seat-pull" | "seat-nav" | "mate-eva" | "mate-sun" | "mate-carry" | "mate-foam" | "mate-climb" | "mate-hurt" | "backs" | "backs-charge")
            || view.starts_with("mate-jump-"),
    );
    let look = |s: &mut Sim, at: Vec3, to: Vec3| {
        s.mode = Mode::Suit;
        s.pos = at;
        let d = (to - at).normalize();
        s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
            * glam::Quat::from_rotation_x(d.y.asin());
    };
    let step = |s: &mut Sim, n: usize| {
        for _ in 0..n {
            s.step(Default::default());
        }
    };
    if view.starts_with("cage") {
        let c = s.ship.pods.iter().find(|p| p.spec.name == "SALVAGE CAGE");
        let (c, up) = c.map(|p| (p.hold.unwrap(), p.normal)).expect("a cage");
        let c = (c.0 + c.1).as_vec3() * 0.5;
        if view == "cage-full" {
            // A bit of the wreck, sawn out of it.
            let o = s.other.as_mut().unwrap();
            let room = o.ship.pods.iter().filter(|p| p.bounds.is_some()).nth(1);
            let p = room.unwrap().center.as_ivec3() + glam::IVec3::Y * 24;
            for d in [-24, 24] {
                for a in 0..3 {
                    let (mut lo, mut hi) = (p - 26, p + 26);
                    (lo[a], hi[a]) = (p[a] + d - 1, p[a] + d + 1);
                    o.hull.rect(lo.to_array(), hi.to_array(), 0);
                }
            }
            s.visit(|s| s.fracture());
            step(s, 1);
            let b = s
                .debris
                .bodies
                .iter()
                .filter(|b| !b.drone && b.size.max_element() < 54);
            let id = b.max_by_key(|b| b.cells).expect("a piece").id;
            let (pos, turn) = (s.global(c), s.flight.attitude);
            let i = s.debris.find(id).unwrap();
            let b = &mut s.debris.bodies[i];
            (b.pos, b.rotation) = (pos, turn);
            (b.velocity, b.spin) = (s.flight.velocity, Vec3::ZERO);
            step(s, 90);
        }
        let side = (c.x - s.ship.pods[0].center.x).signum();
        let out = Vec3::new(side * 95., 0., -75.) + up.as_vec3() * 55.;
        look(s, c + out, c);
        return;
    }
    let bay = s.ship.pods.iter().find_map(|p| p.hold).expect("a hangar");
    let floor = bay.0.y as f32;
    let middle = (bay.0 + bay.1).as_vec3() * 0.5;
    if matches!(view, "arm" | "bay-work" | "grab") {
        // The engines come off, and one of them is parked in the bay.
        let o = s.other.as_mut().unwrap();
        o.hull.rect([0, 0, 440], [447, 447, 442], 0);
        s.visit(|s| s.fracture());
        // The heaviest one goes last, where the views below look for it.
        s.debris.bodies.sort_by_key(|b| b.cells);
        let last = s.debris.bodies.len() - 1;
        let half = s.debris.bodies[last].size.y as f32 * 0.5;
        let at = Vec3::new(middle.x, floor + half.min(100.) + 1., middle.z - 20.);
        let pos = s.global(at);
        let b = &mut s.debris.bodies[last];
        b.pos = pos;
        b.rotation = glam::Quat::IDENTITY;
        b.velocity = Vec3::ZERO;
        step(s, 60);
    }
    match view {
        "job" => {
            s.pos = s.ship.pods[0].mount.seat;
            s.mode = Mode::Console(Role::Bridge);
        }
        "mate" => {
            let deck = s.ship.pods[0].center;
            s.pos = deck + Vec3::new(-14., 6., 28.);
            let m = s.mate.as_mut().unwrap();
            m.pos = deck + Vec3::new(4., 6., -4.);
            m.head = glam::Quat::from_rotation_y(2.6);
        }
        // A friend at the helm, and one outside.
        "mate-seat" | "mate-desk" => {
            let mount = s.ship.pods[0].mount;
            let m = s.mate.as_mut().unwrap();
            (m.pos, m.head, m.station) = (mount.seat, mount.facing, 0);
            m.mode = Mode::Console(Role::Bridge);
            m.crew.posture.tuck = 1.;
            let side = mount.facing * Vec3::X;
            let from = match view {
                "mate-desk" => mount.facing * Vec3::new(15., 5., -17.),
                _ => side * 24. + Vec3::new(0., 5., -3.),
            };
            look(s, mount.seat + from, mount.seat - Vec3::Y * if view == "mate-desk" { 3. } else { 7. });
        }
        // The same without any weight, looking up, down and aside, with the controllers
        // all the way over, and somebody at the radar.
        "seat-up" | "seat-down" | "seat-aside" | "seat-push" | "seat-pull" | "seat-nav" => {
            use glam::Quat;
            let mount = s.ship.pods[0].mount;
            let m = s.mate.as_mut().unwrap();
            let (mut seat, mut facing) = (mount.seat, mount.facing);
            m.mode = Mode::Console(Role::Bridge);
            if view == "seat-nav" {
                let nav = mount.nav.expect("a radar");
                (seat, facing) = (nav.seat, nav.facing);
                m.mode = Mode::Console(Role::Nav);
            }
            let turn = match view {
                "seat-up" => Quat::from_rotation_x(0.9),
                "seat-down" => Quat::from_rotation_x(-0.9),
                "seat-aside" | "seat-nav" => Quat::from_rotation_y(-0.9) * Quat::from_rotation_x(-0.3),
                _ => Quat::IDENTITY,
            };
            (m.pos, m.head, m.station) = (seat, facing * turn, 0);
            m.crew.posture = nominal::body::Posture { spine: m.head * Vec3::NEG_Y, tuck: 1. };
            let over = match view {
                "seat-push" => 1.,
                "seat-pull" => -1.,
                _ => 0.,
            };
            m.input.axes = Vec3::new(over, over, -over);
            m.input.turn = [over, -over];
            look(s, seat + facing * Vec3::new(19., 6., -13.), seat - Vec3::Y * 5.);
        }
        "mate-eva" | "mate-sun" => {
            let c = s.ship.pods[0].center + Vec3::new(0., 120., 0.);
            let m = s.mate.as_mut().unwrap();
            (m.pos, m.crew.suited) = (c, true);
            m.head = glam::Quat::from_rotation_y(2.2) * glam::Quat::from_rotation_z(0.3);
            m.crew.posture.spine = m.head * Vec3::NEG_Y;
            s.crew.suited = true;
            // From the side that the sun is on.
            if view == "mate-sun" {
                let sun = s.sun();
                let m = s.mate.as_mut().unwrap();
                m.head = glam::Quat::from_rotation_arc(Vec3::NEG_Z, sun);
                m.crew.posture.spine = m.head * Vec3::NEG_Y;
                let side = sun.any_orthonormal_vector();
                look(s, c + (sun + side * 0.5) * 26., c - Vec3::Y * 4.);
                return;
            }
            look(s, c + Vec3::new(-14., 9., 26.), c - Vec3::Y * 8.);
        }
        // A friend in a spinning ship, so many ticks after a jump.
        _ if view.starts_with("mate-jump-") => {
            use nominal::{coop::Frame, flight::Input};
            let ticks: usize = view[10..].parse().expect("ticks");
            let c = s.ship.pods[0].center + 0.5;
            let arm = (c - s.flight.pivot).z.abs() * 0.05;
            let spin = Vec3::X * (9.81 * 0.5 / arm).sqrt();
            (s.pos, s.velocity) = (c + Vec3::X * 9., Vec3::ZERO);
            let m = s.mate.as_mut().unwrap();
            (m.pos, m.velocity) = (c - Vec3::X * 9., Vec3::ZERO);
            let hop = Input { axes: Vec3::Y, ..Default::default() };
            for n in 0..240 + ticks {
                // Whatever steadies the ship is not to.
                s.flight.omega = spin;
                let input = if n == 240 { hop } else { Input::default() };
                let theirs = Frame { input, ..Default::default() };
                s.step_both([&Frame::default(), &theirs]);
            }
            let m = s.mate.as_ref().unwrap();
            let down = m.footing.down.expect("a pull");
            eprintln!("{ticks}: grounded {} rise {:.0}", m.footing.grounded, -m.velocity.dot(down));
            let to = m.pos + down * 10. - (s.pos + down * 4.);
            s.pos += down * 4.;
            let (z, y) = (-to.normalize(), -down);
            let x = y.cross(z).normalize();
            s.head = glam::Quat::from_mat3(&glam::Mat3::from_cols(x, z.cross(x), z));
        }
        // A friend with a crate, one who holds on to a wall, and one who got hurt.
        "mate-carry" | "mate-foam" | "mate-climb" | "mate-hurt" => {
            let deck = s.ship.pods[0].center;
            let wall = s.hull.pick(deck + Vec3::Y * 6., Vec3::X).expect("a wall");
            let crate_ = s.items.iter().position(|i| i.half() > 3. && (view != "mate-foam" || i.spec().foam)).expect("a crate");
            let m = s.mate.as_mut().unwrap();
            m.pos = deck + Vec3::new(4., 6., -4.);
            m.head = glam::Quat::from_rotation_y(2.4);
            match view {
                "mate-carry" | "mate-foam" => m.carry = Some(crate_),
                "mate-climb" => {
                    m.pos = wall - Vec3::X * 9.;
                    m.head = glam::Quat::from_rotation_y(-1.2);
                    m.input.brake = true;
                }
                _ => {
                    let h = &mut m.crew.health.parts;
                    h[nominal::body::Part::LeftArm as usize] = 0.2;
                    h[nominal::body::Part::RightLeg as usize] = 0.2;
                }
            }
            let to = m.pos - Vec3::Y * 7.;
            if matches!(view, "mate-carry" | "mate-foam") {
                let i = &mut s.items[crate_];
                (i.slot, i.pos) = (None, to);
            }
            look(s, to + Vec3::new(-14., 7., 22.), to);
        }
        // The brackets for fire extinguishers, one after the other.
        _ if view.starts_with("extinguisher") => {
            let n = view.trim_start_matches("extinguisher").trim_start_matches('-').parse().unwrap_or(0);
            let all = s.ship.pods.iter().filter(|p| p.system == System::Bracket);
            let p = all.skip(n).next().expect("no bracket there");
            let (to, out) = (p.center, p.normal.as_vec3());
            s.crew.suited = true;
            // From whichever side there is room.
                let side = [12., -12.].map(|k| to + out * 28. + Vec3::Y.cross(out) * k + Vec3::Y * 5.);
                let from = side.into_iter().find(|p| s.hull.pick_within(*p, (to - *p).normalize(), 24.).is_none());
                look(s, from.unwrap_or(side[0]), to);
        }
        // A crafter in a room, with a bot that fetches what it made.
        "bots-metal" => {
            use nominal::bots::Task;
            // One of them in the hangar with a cube from the pen.
            s.items.retain(|i| !i.spec().plate && !i.spec().foam);
            for (n, ore) in [0, 0, nominal::asteroid::ICE, 0].into_iter().enumerate() {
                let cube = nominal::press::cube(nominal::salvage::Worth::pure(ore), Vec3::ZERO);
                s.place_item(0, n, cube.expect("a cube"));
            }
            s.crew.suited = true;
            for _ in 0..6000 {
                s.step(Default::default());
                if s.bots.all.iter().any(|b| b.cube.is_some() && matches!(b.task, Task::Feed(_))) {
                    break;
                }
            }
            for _ in 0..40 {
                s.step(Default::default());
            }
            let at = s.bots.all.iter().find(|b| b.cube.is_some()).expect("a bot with a cube").pos;
            let around = (0..24).flat_map(|k| [10., 20., 0.].map(|y| (k as f32 * 0.262, y)));
            let spots = around.map(|(a, y)| at + Vec3::new(a.sin() * 40., y, a.cos() * 40.));
            let clear = |p: &Vec3| !s.hull.solid_at(*p, 6.) && s.hull.pick_within(*p, (at - *p).normalize(), 38.).is_none();
            let from = spots.into_iter().find(clear).unwrap_or(at + Vec3::Z * 30.);
            look(s, from, at - Vec3::Y * 4.);
        }
        "crafter-room" => {
            use nominal::bots::Task;
            s.items.retain(|i| !i.spec().plate && !i.spec().foam);
            s.press.stock = [3.; nominal::asteroid::ORES.len()];
            s.pos = s.ship.pods[0].center + 0.5;
            s.crew.suited = true;
            let p = s.ship.pods.iter().find(|p| p.system == System::Crafter && p.inside).expect("a crafter");
            let (c, out) = (p.center, p.normal.as_vec3());
            for _ in 0..6000 {
                s.step(Default::default());
                if s.bots.all.iter().any(|b| matches!(b.task, Task::Take(..)) && b.pos.distance(c) < 34.) {
                    break;
                }
            }
            look(s, c + out * 24. + Vec3::new(-16., 13., 0.), c + Vec3::new(0., -2., 0.));
        }
        // Every tool in one's own hands or a friend's, with a suit after "eva-".
        _ if view.starts_with("hold-") || view.starts_with("mate-hold-") => {
            use nominal::sim::Tool::*;
            let name = view.rsplit('-').next().unwrap();
            let all = [Laser, Foam, Saw, Drill, Weld, Pistol, Shotgun, Extinguisher];
            let names = ["laser", "foam", "saw", "drill", "weld", "pistol", "shotgun", "extinguisher"];
            let tool = all[names.iter().position(|n| *n == name).expect("a tool")];
            let deck = s.ship.pods[0].center;
            let suited = view.contains("eva");
            if view.starts_with("hold-") {
                (s.tool, s.crew.suited) = (tool, suited);
                look(s, deck + Vec3::new(8., 5., 10.), deck + Vec3::new(-8., 2., -20.));
                return;
            }
            let m = s.mate.as_mut().unwrap();
            m.pos = deck + Vec3::new(4., 6., -4.);
            m.head = glam::Quat::from_rotation_y(2.4);
            (m.tool, m.crew.suited) = (tool, suited);
            let to = m.pos - Vec3::Y * 5.;
            look(s, to + Vec3::new(-4., 6., 19.), to);
        }
        // A friend with a hull plate on their back, or a charge.
        "backs" | "backs-charge" => {
            let deck = s.ship.pods[0].center;
            s.pos = deck + Vec3::new(-14., 6., 28.);
            let mut pack = nominal::pack::Pack::plate();
            if view == "backs-charge" {
                pack.kind = nominal::modules::item("CHARGE").unwrap();
            }
            let m = s.mate.as_mut().unwrap();
            m.pos = deck + Vec3::new(4., 6., -4.);
            m.head = glam::Quat::from_rotation_y(-0.1);
            m.back = Some(pack);
        }
        "arm" | "arm-desk" => {
            let desk = s.ship.pods.iter().position(|p| p.spec.role == Role::Arm);
            let desk = desk.expect("an arm station");
            let seat = s.ship.pods[desk].mount.seat;
            if view == "arm" {
                s.station = desk;
                s.pos = seat;
                s.mode = Mode::Console(Role::Arm);
            } else {
                look(s, seat + Vec3::new(8., 6., 16.), seat - Vec3::Z * 30.);
            }
        }
        // Either side of the front of the hangar, looking at the same thing.
        "mouth" | "mouth-in" => {
            let bay = s.ship.pods.iter().find_map(|p| p.hold).expect("a hangar");
            let c = (bay.0 + bay.1).as_vec3() * 0.5;
            let front = (bay.0.z as f32 / 64.).floor() * 64.;
            let z = front + if view == "mouth" { -2. } else { 2. };
            look(
                s,
                Vec3::new(c.x, c.y, z),
                Vec3::new(c.x + 40., c.y - 20., z + 90.),
            );
        }
        "bay" | "bay-work" => {
            let at = Vec3::new(middle.x - 50., floor + 60., bay.1.z as f32 - 30.);
            s.crew.suited = true;
            look(s, at, middle + Vec3::new(10., -30., -160.));
        }
        "grab" => {
            s.crew.suited = true;
            let b = s.debris.bodies.last().unwrap();
            let c = s.local(b.pos);
            let at = Vec3::new(c.x + 10., floor + 40., c.z + b.size.z as f32 * 0.5 + 34.);
            look(s, at, c.with_y(floor + 24.));
            s.click();
        }
        // The lockers of the command deck from either cabin, with a gun on each hook.
        "lockers-port" | "lockers-starboard" => {
            for (k, slot) in s.slots.iter().enumerate() {
                if let Some((kind, _)) = slot.only.filter(|_| !s.items.iter().any(|i| i.slot == Some(k))) {
                    let mut i = nominal::items::Item::new(kind, slot.pos);
                    i.secure(k, slot);
                    s.items.push(i);
                }
            }
            let guns: Vec<Vec3> = s.slots.iter().filter(|p| p.only.is_some() && p.up.x == if view == "lockers-port" { -1 } else { 1 }).map(|p| p.pos).collect();
            let to = guns[0];
            let out = if view == "lockers-port" { -Vec3::X } else { Vec3::X };
            look(s, to + out * 24. - Vec3::Z * 3. + Vec3::Y * 2., to + Vec3::Z * 9. - Vec3::Y * 3.);
        }
        // Moving a piece of a wreck and a large box by hand, and a friend who does.
        _ if view.starts_with("haul-") => {
            s.crew.suited = true;
            let axes = match view {
                "haul-push" | "haul-mate" => Vec3::NEG_Z,
                "haul-pull" | "haul-mate-pull" => Vec3::Z,
                _ => Vec3::ZERO,
            };
            if view == "haul-box" {
                let kind = nominal::modules::catalog().items.iter().position(|i| i.width == 14).expect("a large box");
                s.items.push(nominal::items::Item::new(kind, s.pos));
                s.carry = Some(s.items.len() - 1);
                return;
            }
            // A piece of a wall, out in the open.
            let o = s.other.as_mut().unwrap();
            let rooms: Vec<glam::IVec3> = o.ship.pods.iter().map(|p| p.center.as_ivec3()).collect();
            for p in rooms.into_iter().flat_map(|c| [glam::IVec3::X, glam::IVec3::NEG_Y, glam::IVec3::Z].map(|a| c + a * 28)) {
                for d in [-13, 13] {
                    for a in 0..3 {
                        let (mut lo, mut hi) = (p - 14, p + 14);
                        (lo[a], hi[a]) = (p[a] + d - 1, p[a] + d + 1);
                        o.hull.rect(lo.to_array(), hi.to_array(), 0);
                    }
                }
            }
            s.visit(|s| s.fracture());
            for _ in 0..3 {
                s.step(Default::default());
            }
            let all = s.debris.bodies.iter().filter(|b| !b.drone && b.rest.is_none() && b.size.max_element() < 34);
            let id = all.max_by_key(|b| b.cells).expect("a piece").id;
            let c = s.ship.pods[0].center + 0.5;
            let c = (100..900).map(|k| c + Vec3::X * k as f32).find(|p| !s.hull.solid_at(*p, 60.) && s.hull.pick_within(*p, Vec3::X, 500.).is_none()).expect("open space");
            let (pos, turn) = (s.global(c), s.flight.attitude);
            let i = s.debris.find(id).unwrap();
            let b = &mut s.debris.bodies[i];
            (b.pos, b.rotation) = (pos, turn);
            (b.velocity, b.spin) = (s.flight.velocity, Vec3::ZERO);
            for k in 0..200 {
                let way = glam::Quat::from_rotation_y(0.8 + k as f32 * 0.03) * Vec3::new(0., 0.2, 1.).normalize();
                look(s, c + way * 42., c);
                if s.aimed_piece() == Some(i) {
                    break;
                }
            }
            s.click();
            assert!(s.grab.is_some(), "{}", s.message);
            let input = nominal::flight::Input { axes, ..Default::default() };
            for _ in 0..60 {
                s.step(nominal::flight::Input { axes: axes * 0.02, ..Default::default() });
            }
            for _ in 0..40 {
                s.step(input);
            }
            if view.starts_with("haul-mate") {
                let mut m = nominal::encounter::Crew::from(&*s);
                m.id = 1;
                (s.grab, s.velocity) = (None, Vec3::ZERO);
                let to = m.pos + m.head * Vec3::new(0., -6., -8.);
                let from = m.pos + m.head * Vec3::new(34., 6., 6.);
                s.mate = Some(Box::new(m));
                look(s, from, to);
            }
        }
        // Reeling oneself in from outside, and a friend who does.
        "grapple" | "grapple-mate" => {
            s.crew.suited = true;
            let c = s.ship.pods[0].center + 0.5;
            let from = (100..900).map(|k| c + Vec3::X * k as f32).find(|p| !s.hull.solid_at(*p, 20.) && s.hull.pick_within(*p, Vec3::X, 500.).is_none());
            look(s, from.expect("open space") + Vec3::new(120., 40., 60.), c);
            s.act(nominal::coop::Action::Follow);
            for _ in 0..35 {
                s.step(Default::default());
            }
            eprintln!("hook {:?} {}", s.hook, s.message);
            if view == "grapple-mate" {
                let mut m = nominal::encounter::Crew::from(&*s);
                m.id = 1;
                (s.hook, s.velocity) = (None, Vec3::ZERO);
                let to = m.pos + m.head * Vec3::new(0., -5., -12.);
                let from = m.pos + m.head * Vec3::new(-36., 8., 10.);
                s.mate = Some(Box::new(m));
                look(s, from, to);
            }
        }
        "paused" => s.paused = true,
        // The small screens on arms, by number.
        _ if view.starts_with("display-") => {
            use nominal::asteroid::{ICE, METAL};
            let n: usize = view[8..].parse().expect("a number");
            let q = s.ship.pods.iter().filter_map(|p| p.mount.display).nth(n).expect("no such screen");
            (s.press.stock[METAL], s.press.stock[ICE], s.press.scrap, s.press.metals[METAL]) = (2.4, 0.7, 14.3, 3.2);
            s.crew.suited = true;
            step(s, 200);
            let at = q.corner + q.across * q.wide * 0.5 + q.down * q.tall * 0.5;
            look(s, at + q.normal() * 27. + q.across * 8. - q.down * 4., at + q.down * 4.);
        }
        // The router on top of the bots' station.
        "labels-router" => {
            let p = s.ship.pods.iter().find(|p| p.mount.router.is_some()).expect("a router");
            let (a, b) = p.mount.router.unwrap();
            let q = p.mount.panel.expect("a panel");
            let at = (a + b).as_vec3() * 0.5 + 0.5;
            look(s, at + q.normal() * 24. - Vec3::Y * 7. + q.across * 6., at - Vec3::Y * 4.);
        }
        // The tags of the lockers: as they are, with something in hand, and close by.
        "labels" | "labels-offer" | "labels-close" | "labels-pick" => {
            let foam = nominal::modules::item("FOAM");
            let all: Vec<usize> = (0..s.slots.len()).filter(|k| s.label(*k).is_some()).collect();
            let one = *all.iter().find(|k| s.label(**k) == foam).expect("a label");
            let front = s.depot.fronts[one].as_vec3();
            if view != "labels-pick" {
                s.items.retain(|i| i.slot != Some(one));
            }
            let far = if view == "labels-pick" { 22. } else { 34. };
            let mut to = s.slots[one].pos;
            if view == "labels-offer" {
                let kind = nominal::modules::item("MEDKIT").unwrap();
                s.items.push(nominal::items::Item::new(kind, to + front * 13. - Vec3::Y * 9.));
                s.carry = Some(s.items.len() - 1);
            }
            if view == "labels" {
                to += Vec3::Z * 8.;
            }
            look(s, to + front * far + Vec3::Y * 2. + Vec3::Z * 3., to - Vec3::Y);
        }
        // One of each tool and some foam on a shelf, whatever way that hangs.
        _ if view.starts_with("shelf-") => {
            let n: usize = view[6..].parse().expect("a number");
            // Slots close to each other are one shelf.
            let mut firsts: Vec<nominal::items::Slot> = Vec::new();
            for p in s.slots.iter().filter(|p| p.only.is_none()) {
                if firsts.iter().all(|f| f.up != p.up || f.pos.distance(p.pos) > 40.) {
                    firsts.push(*p);
                }
            }
            let first = *firsts.get(n).expect("no shelf");
            let near = move |q: Vec3| q.distance(first.pos) < 40.;
            let mine: Vec<Vec3> = s.slots.iter().filter(|p| p.up == first.up && near(p.pos)).map(|p| p.pos).collect();
            let to = mine.iter().sum::<Vec3>() / mine.len() as f32;
            let side = (first.pose * Vec3::X).with_y(0.);
            let out = if side == Vec3::ZERO { Vec3::new(0.5, 0.8, 0.2) } else { side };
            s.items.retain(|i| !near(i.pos));
            let kinds = ["CUTTER", "FOAM", "SAW", "SPRAYER", "PISTOL", "WELDER", "EXTINGUISHER", "FOAM"];
            let slots = s.slots.iter().enumerate().filter(|(_, p)| near(p.pos) && p.only.is_none());
            for ((k, slot), id) in slots.zip(kinds) {
                let mut i = nominal::items::Item::new(nominal::modules::item(id).unwrap(), slot.pos);
                i.secure(k, slot);
                s.items.push(i);
            }
            for (k, slot) in s.slots.iter().enumerate().filter(|(_, p)| near(p.pos)) {
                if let Some((kind, _)) = slot.only {
                    let mut i = nominal::items::Item::new(kind, slot.pos);
                    i.secure(k, slot);
                    s.items.push(i);
                }
            }
            look(s, to + out * 30. + Vec3::Y * 5. + Vec3::Y.cross(out) * 6., to);
        }
        // At the rack in the bay with a torch out, and the bay from the arm's desk.
        "tools" => {
            s.crew.suited = true;
            let rack = s
                .ship
                .pods
                .iter()
                .find(|p| p.inside && p.system == System::None);
            let rack = rack.expect("a rack inside").center;
            look(s, rack + Vec3::new(-34., 8., -12.), rack);
            s.belt[0] = Some(nominal::sim::Tool::Laser);
            s.act(nominal::coop::Action::Draw(2));
        }
        // Pens with some cubes, the compactor, and the oxygen station.
        "cubes" => {
            for k in 0..s.piles.len() {
                for i in 0..s.piles[k].cubes.len() {
                    let room = if s.piles[k].outlet() { 4 } else { 40 - 24 * k };
                    let made = !matches!(
                        s.piles[k].tray,
                        nominal::press::Tray::Pen | nominal::press::Tray::Cubes
                    );
                    if made || i >= room || s.piles[k].next(i) != Some(i) {
                        continue;
                    }
                    let w = nominal::salvage::Worth {
                        tonnes: 1.,
                        parts: (i % 7 == 3).then_some((0, true)).into_iter().collect(),
                        ..Default::default()
                    };
                    // Not only scrap.
                    let kind = nominal::modules::item(["AMMO", "PLATES", "TORPEDO"][i % 3]);
                    let mut c = nominal::press::cube(w, Vec3::ZERO).expect("a cube");
                    if i % 5 == 4 && !s.piles[k].outlet() {
                        c = nominal::items::Item::new(kind.expect("an item"), Vec3::ZERO);
                    }
                    s.place_item(k, i, c);
                }
            }
            s.crew.suited = true;
            s.crew.tank = 100.;
            let at = Vec3::new(middle.x + 4., floor + 78., bay.0.z as f32 + 26.);
            look(s, at, Vec3::new(middle.x, floor + 24., bay.1.z as f32));
        }
        // The outside of a lock with a button.
        "button" => {
            s.crew.suited = true;
            let locks = s.ship.pods.iter().filter(|p| p.spec.name == "BAY LOCK");
            let b = locks.flat_map(|p| p.mount.buttons.into_iter().flatten());
            let b = b.last().expect("a button");
            let (to, out) = (b.at, b.out());
            look(s, to + out * 30. + Vec3::new(-9., 4., 0.), to);
        }
        "bay-camera" => {
            let desk = s.ship.pods.iter().position(|p| p.spec.role == Role::Arm);
            s.station = desk.expect("an arm station");
            s.pos = s.ship.pods[s.station].mount.seat;
            s.mode = Mode::Console(Role::Arm);
            s.act(nominal::coop::Action::Draw(2));
        }
        _ => {
            let c = s.flight.pivot;
            look(
                s,
                c + Vec3::new(330., 60., -380.),
                c + Vec3::new(0., -30., -20.),
            );
        }
    }
    step(s, 2);
}
/// Offscreen poses on a delivery: the depot from the deck and from close by, the
/// outpost, and the ship itself with a container in its bay.
fn freight_view(s: &mut Sim, design: &nominal::parts::Design, view: &str) {
    *s = Sim::deliver(design, 7, 0, false);
    let look = |s: &mut Sim, at: Vec3, to: Vec3| {
        s.pos = s.local(at);
        s.velocity = Vec3::ZERO;
        s.head = nominal::camera::level((s.local(to) - s.pos).normalize());
    };
    s.crew.suited = true;
    let hold = s.ship.pods.iter().find_map(|p| p.hold);
    if let (Some((lo, hi)), "freighter" | "outpost") = (hold, view) {
        let middle = (lo + hi).as_vec3() * 0.5;
        for k in 0..2 {
            let at = middle.with_y(lo.y as f32 + 24.) + Vec3::X * (56. * k as f32 - 28.);
            let pos = s.global(at);
            let b = &mut s.debris.bodies[k];
            (b.rest, b.pos) = (Some((0, at, glam::Quat::IDENTITY)), pos);
        }
    }
    let away = s.other.as_ref().unwrap().flight.pos;
    match view {
        "depot" => look(s, Vec3::new(14., 9., -12.), away),
        "depot-near" => look(s, away + Vec3::new(9., 6., 16.), away + Vec3::X * 2.),
        "outpost" => {
            s.pos = s.ship.pods[0].mount.seat;
            s.mode = Mode::Console(Role::Bridge);
            s.flight.pos = s.job.as_ref().unwrap().gate;
            for _ in 0..60 * 18 {
                s.step(Default::default());
            }
            s.mode = Mode::Suit;
            let away = s.other.as_ref().unwrap().flight.pos;
            look(s, away + Vec3::new(9., 6., 24.), away);
        }
        _ => {
            s.step(Default::default());
            let (lo, hi) = hold.expect("a bay");
            let middle = s.global((lo + hi).as_vec3() * 0.5);
            look(s, middle + Vec3::new(6., 3., -19.), middle);
        }
    }
}
/// A line-up of what people look like, in the main hall of the station.
fn figures_view(game: &mut Game, view: &str) {
    use glam::Quat;
    use nominal::body::{Frame, Posture};
    let s = &mut game.sim;
    let mut pods = s.ship.pods.iter();
    let hall = pods.find(|p| p.spec.name == "CONCOURSE").expect("a hall").center + 0.5;
    let floor = s.hull.pick(hall + Vec3::Z * 60., Vec3::NEG_Y).expect("a floor").y + 0.5;
    let stand = |x: f32, z: f32, turn: f32, act: Act, livery, grain| {
        let head = Quat::from_rotation_y(turn);
        let eye = Vec3::new(hall.x + x - 20., floor + 26., hall.z + z);
        let act = Act { floor: act.sit.is_none().then_some(26.), ..act };
        let frame = Frame::new(eye, head, Posture::default());
        let name = if livery == Livery::Staff { "OYELARAN" } else { "" };
        Posed { arms: false, frame, head, act, livery, grain, fur: figure::TAWNY, eyes: 0, skull: 0, name, stray: None }
    };
    let plain = Act { time: 1., ..Default::default() };
    let suited = Act { suited: true, ..plain };
    // Nobody looks quite away from the eye, which is on the +Z side.
    let (front, back) = (std::f32::consts::PI, 0.35);
    let mut out = Vec::new();
    let (mut at, mut to) = (Vec3::new(32., 2., 98.), Vec3::new(32., -11., 48.));
    match view {
        // Fine voxels, whole cells and smooth, from the front and from behind.
        "figures" | "figures-suit" => {
            let act = if view == "figures" { plain } else { suited };
            for (g, grain) in [2, 1, figure::SMOOTH].into_iter().enumerate() {
                for (k, turn) in [front - 0.35, back].into_iter().enumerate() {
                    let x = 2. + 22. * g as f32 + 10. * k as f32;
                    out.push(stand(x, 48., turn, act, Livery::Crew(0), grain));
                }
            }
        }
        // The same up close.
        // One kind of body at rest, speaking, knocked out, angry and hurt. Then
        // the same from the side.
        _ if view.starts_with("figures-moods") => {
            let grain = match view {
                _ if view.contains("fine") => figure::HALF,
                _ if view.contains("smooth") => figure::SMOOTH,
                _ => figure::GRAIN,
            };
            let moods = [(0., 0., 0.), (0., 0., 0.6), (1., 0., 0.12), (0., 1., 0.3), (0., -1., 0.7)];
            for (k, (shut, mood, open)) in moods.into_iter().enumerate() {
                let act = Act { shut, mood, open, ..plain };
                let x = 6. + 13. * k as f32;
                let turn = if view.ends_with("side") { 2. } else { front };
                let turn = turn - ((x - 32.) / 31.).atan();
                out.push(stand(x, 48., turn, act, Livery::Crew(0), grain));
            }
            (at, to) = (Vec3::new(32., 1., 79.), Vec3::new(32., 0., 48.));
        }
        // Hands, and legs from the side.
        "figures-legs" => {
            for (g, grain) in [2, 1, figure::SMOOTH].into_iter().enumerate() {
                for (k, act) in [plain, suited].into_iter().enumerate() {
                    let x = 7. + 25. * g as f32 + 5. * k as f32;
                    out.push(stand(x, 50. - 26. * k as f32, 2.1, act, Livery::Crew(0), grain));
                }
            }
            (at, to) = (Vec3::new(34., -9., 80.), Vec3::new(34., -15., 48.));
        }
        "figures-hands" => {
            let up = |x: f32, turn: f32, grain: i32| {
                let mut p = stand(x, 48., turn, plain, Livery::Crew(0), grain);
                let hand = |v: Vec3| Some(p.frame.eye + p.head * v);
                p.act.hold = [hand(Vec3::new(5.5, -3.5, -4.)), hand(Vec3::new(-5., -8., -6.))];
                p
            };
            out.extend([up(20., front, figure::SMOOTH), up(44., front - 0.6, figure::SMOOTH)]);
            (at, to) = (Vec3::new(32., -3., 70.), Vec3::new(32., -6., 48.));
        }
        "figures-face" | "figures-side" | "figures-helmet" => {
            let turn = if view == "figures-side" { 1.75 } else { front - 0.3 };
            let act = if view == "figures-helmet" { suited } else { plain };
            for (g, grain) in [2, 1, figure::SMOOTH].into_iter().enumerate() {
                let x = 15. + 17. * g as f32;
                let turn = turn - ((x - 32.) / 25.).atan();
                // Raiders have glass of another color.
                let livery = if act.suited && g == 1 { Livery::Raider } else { Livery::Crew(0) };
                out.push(stand(x, 48., turn, act, livery, grain));
            }
            (at, to) = (Vec3::new(32., 2., 73.), Vec3::new(32., -1., 48.));
        }
        // Every color of fur, or its shades.
        "figures-furs" | "figures-shades" | "figures-eyes" | "figures-suits" => {
            let n = if view == "figures-eyes" || view == "figures-suits" { 8 } else { 6 };
            for k in 0..n {
                let x = 32. + 12. * (k as f32 - 0.5 * (n - 1) as f32);
                let act = if view == "figures-suits" && k % 2 == 0 { suited } else { plain };
                let livery = Livery::Crew(if n == 8 { k as u8 } else { 0 });
                let mut p = stand(x, 48., front - ((x - 32.) / 36.).atan(), act, livery, figure::GRAIN);
                p.fur = match view {
                    "figures-shades" => 2 * (k % 3) + 6 * (k / 3),
                    _ => 3 * (k % 6) + 1,
                };
                p.eyes = if n == 8 { k } else { 0 };
                out.push(p);
            }
            (at, to) = (Vec3::new(32., 1., 84.), Vec3::new(32., -2., 48.));
        }
        // Badges and tags.
        "figures-badges" | "figures-badges-fine" | "figures-badges-smooth" => {
            let grain = match view {
                "figures-badges-fine" => figure::HALF,
                "figures-badges-smooth" => figure::SMOOTH,
                _ => figure::GRAIN,
            };
            for (k, (livery, act)) in [
                (Livery::Staff, plain),
                (Livery::Crew(0), plain),
                (Livery::Staff, suited),
                (Livery::Crew(1), suited),
                (Livery::Raider, suited),
            ]
            .into_iter()
            .enumerate()
            {
                let mut p = stand(8. + 12. * k as f32, 48., front, act, livery, grain);
                p.fur = [16, 4, 1, 10, 13][k];
                out.push(p);
            }
            (at, to) = (Vec3::new(32., -4., 74.), Vec3::new(32., -5., 48.));
        }
        // Every hairstyle, from the front, from behind and in a helmet.
        "figures-hair" | "figures-hair-back" | "figures-hair-side" | "figures-hair-suit" => {
            for k in 0..8 {
                let turn = match view {
                    "figures-hair-back" => 0.5,
                    "figures-hair-side" => 1.5,
                    _ => 2.75,
                };
                let act = Act { hair: k as u8, suited: view == "figures-hair-suit", ..plain };
                let (x, z) = (14. + 12. * (k % 4) as f32, 48. + 14. * (k / 4) as f32);
                let mut p = stand(x, z, turn, act, Livery::Crew(k as u8), figure::grain());
                p.frame.eye.y -= 13. * (k / 4) as f32;
                p.fur = [4, 10, 1, 7, 16, 5, 13, 8][k];
                out.push(p);
            }
            (at, to) = (Vec3::new(32., -4., 88.), Vec3::new(32., -7.5, 48.));
        }
        // Clothes, what goes on heads, limbs that are machines, and equipment.
        _ if view.starts_with("figures-wear") => {
            use nominal::{attire::Dress, body::Make, gear::Gear};
            let back = view.ends_with("-back");
            let close = view.contains("heads") || view.contains("scars");
            for k in 0..8 {
                let mut act = Act { hair: [7, 0, 16 + 7, 48 + 2, 1, 16 + 5, 3, 48 + 7][k], ..plain };
                let n = k as u8;
                act.dress = match () {
                    _ if view.contains("clothes") => Dress { outfit: n % 7, neck: [0, 0, 0, 0, 2, 1, 0, 3][k], ..Default::default() },
                    _ if view.contains("kinds") => {
                        act.hair = [32, 64, 33, 65, 34, 66, 48, 16][k];
                        Dress { outfit: [1, 1, 2, 2, 3, 4, 2, 1][k], ..Default::default() }
                    }
                    _ if view.contains("heads") => Dress { face: [1, 2, 3, 4, 5, 0, 1, 3][k], hat: [0, 1, 2, 3, 0, 4, 5, 1][k], ..Default::default() },
                    _ if view.contains("scars") => Dress { scars: [true; 5], ..Default::default() },
                    _ if view.contains("limbs") => {
                        act.hair = [0, 0, 0, 23, 23, 32, 64, 48][k];
                        let (robot, claw, temp, own) = (Make::Robot, Make::Claw, Make::Temp, Make::Own);
                        let made = [[robot, own, own, robot], [claw, own, own, claw], [temp, own, temp, own], [robot; 4], [claw; 4], [claw, own, own, robot], [robot, claw, claw, robot], [own, claw, robot, temp]][k];
                        act.suited = k == 7;
                        Dress { made, outfit: [0, 0, 0, 1, 4, 0, 0, 0][k], ..Default::default() }
                    }
                    _ => {
                        act.suited = k > 1 && k != 3;
                        Dress { gear: [Some(Gear::Grapple), Some(Gear::Exo), Some(Gear::Grapple), Some(Gear::Exo), Some(Gear::Exo), Some(Gear::Jets), None, Some(Gear::Jets)][k], ..Default::default() }
                    }
                };
                // Four at a time.
                if (k > 3) != view.contains("-more") {
                    continue;
                }
                let (x, z) = (14. + 12. * (k % 4) as f32, 48.);
                let turn = if back { 0.5 } else { 2.75 + 0.15 * (k % 4) as f32 };
                let mut p = stand(x, z, turn, act, Livery::Crew([0, 1, 2, 4, 5, 3, 6, 7][k]), figure::grain());
                p.fur = [4, 10, 1, 7, 16, 5, 13, 8][k];
                p.eyes = k as u32;
                out.push(p);
            }
            (at, to) = match close {
                true => (Vec3::new(32., 2., 72.), Vec3::new(32., 0., 48.)),
                false => (Vec3::new(32., -4., 84.), Vec3::new(32., -11., 48.)),
            };
        }
        // Cats of several colors from all sides, and one in a suit.
        "figures-cat" | "figures-cat-face" | "figures-cat-moods" => {
            for k in 0..5 {
                let x = 8. + 12. * k as f32;
                let toward = front - ((x - 32.) / 36.).atan();
                let turn = match view {
                    "figures-cat" => [toward, toward - 0.7, 1.6, 0.5, toward + 0.3][k],
                    _ => toward + 0.25,
                };
                let act = Act { hair: figure::CAT + [7, 0, 7, 7, 3][k], suited: view == "figures-cat" && k == 4, ..plain };
                let act = match (view, k) {
                    ("figures-cat-moods", 1) => Act { open: 0.6, ..act },
                    ("figures-cat-moods", 2) => Act { shut: 1., ..act },
                    ("figures-cat-moods", 3) => Act { mood: 1., open: 0.3, ..act },
                    ("figures-cat-moods", 4) => Act { mood: -1., open: 0.7, ..act },
                    _ => act,
                };
                let mut p = stand(x, 48., turn, act, Livery::Crew(k as u8), figure::grain());
                p.fur = [4, 10, 7, 16, 13][k];
                p.eyes = [2, 0, 3, 3, 1][k];
                out.push(p);
            }
            (at, to) = match view {
                "figures-cat" => (Vec3::new(32., -4., 84.), Vec3::new(32., -9., 48.)),
                _ => (Vec3::new(32., 1., 77.), Vec3::new(32., 0., 48.)),
            };
        }
        // Robots with every aerial from all sides, one in a suit, and what their screens show.
        "figures-tv" | "figures-tv-face" | "figures-tv-more" => {
            for k in 0..5 {
                let x = 8. + 12. * k as f32;
                let toward = front - ((x - 32.) / 36.).atan();
                let turn = match view {
                    "figures-tv" => [toward, toward - 0.7, 1.6, 0.5, toward + 0.3][k],
                    _ => toward + 0.15,
                };
                let whole = view == "figures-tv";
                let act = Act { hair: figure::TELLY + [0, 1, 2, 0, 3][k], suited: whole && k == 4, ..plain };
                let act = match (view, k) {
                    ("figures-tv-face", 1) => Act { open: 0.5, ..act },
                    ("figures-tv-face", 2) => Act { show: Show::Joy, ..act },
                    ("figures-tv-face", 3) => Act { mood: 1., ..act },
                    ("figures-tv-face", 4) => Act { mood: -0.6, ..act },
                    ("figures-tv-more", 0) => Act { mood: -1., open: 0.3, ..act },
                    ("figures-tv-more", 1) => Act { show: Show::Alarm, ..act },
                    ("figures-tv-more", 2) => Act { show: Show::Battery, ..act },
                    ("figures-tv-more", 3) => Act { show: Show::Saver, time: 3., ..act },
                    ("figures-tv-more", _) => Act { shut: 1., limp: true, ..act },
                    _ => act,
                };
                let mut p = stand(x, 48., turn, act, Livery::Crew(k as u8), figure::grain());
                p.fur = [4, 10, 16, 1, 19][k];
                p.eyes = [3, 2, 0, 5, 1][k];
                p.skull = [1, 4, 2, 5, 7][k];
                out.push(p);
            }
            (at, to) = match view {
                "figures-tv" => (Vec3::new(32., -4., 84.), Vec3::new(32., -7., 48.)),
                _ => (Vec3::new(32., 2., 77.), Vec3::new(32., 1., 48.)),
            };
        }
        // A jump from start to end, and somebody afloat, still and at speed.
        "figures-jump" => {
            let off = |lift: f32, rise: f32| Act { lift, rise: Some(rise), ..plain };
            let fast = Act { lift: 1., speed: Vec3::NEG_X * 60., ..plain };
            let all = [
                (0., plain),
                (3., off(0.5, 45.)),
                (9., off(1., 25.)),
                (9., off(1., -25.)),
                (3., off(0.6, -40.)),
                (6., Act { lift: 1., ..plain }),
                (6., fast),
            ];
            for (k, (y, act)) in all.into_iter().enumerate() {
                let mut p = stand(-7. + 13. * k as f32, 48., 1.75, act, Livery::Crew(0), figure::GRAIN);
                p.frame.eye.y += y;
                out.push(p);
            }
            (at, to) = (Vec3::new(32., -4., 88.), Vec3::new(32., -7., 48.));
        }
        // At rest, concentrating, and looking around with that.
        "figures-focus" => {
            for (k, gaze) in [[0., 0., 0.], [0., 0., 1.], [0.28, 0.05, 1.], [-0.28, 0., 1.], [0., -0.26, 1.]].into_iter().enumerate() {
                let act = Act { gaze: gaze.into(), ..plain };
                let mut p = stand(8. + 12. * k as f32, 48., front, act, Livery::Crew(k as u8), figure::grain());
                p.fur = [4, 10, 1, 7, 16][k];
                out.push(p);
            }
            (at, to) = (Vec3::new(32., 0., 74.), Vec3::new(32., -2., 48.));
        }
        // Turning on the spot, a landing, and bad legs, standing and walking.
        "figures-steps" => {
            let hurt = [0., 0., 1., 0.];
            let walk = Act { speed: Vec3::NEG_X * 30., stride: 0.6, ..plain };
            let all = [
                (0., Act { twist: 0.6, ..plain }),
                (0., Act { twist: 0.4, shuffle: 1., stride: 0.25, ..plain }),
                (3.4, plain),
                (0., Act { hurt, ..plain }),
                (1., Act { hurt, ..walk }),
                (0., Act { hurt: [1., 0., 0., 0.], ..walk }),
            ];
            for (k, (dip, act)) in all.into_iter().enumerate() {
                let turn = if k < 2 { 2.75 } else { 1.9 };
                let mut p = stand(-3. + 14. * k as f32, 48., turn, act, Livery::Crew(k as u8), figure::GRAIN);
                p.frame.eye.y -= dip;
                p.act.floor = Some(26. - dip);
                out.push(p);
            }
            (at, to) = (Vec3::new(32., -6., 88.), Vec3::new(32., -10., 48.));
        }
        // Everybody's clothes, walking, afloat and seated.
        _ => {
            let grain = if view == "figures-smooth" { figure::SMOOTH } else { figure::GRAIN };
            let walk = |stride: f32, speed: f32, turn: f32| Act {
                stride,
                speed: Quat::from_rotation_y(turn) * Vec3::NEG_Z * speed,
                ..plain
            };
            out.push(stand(-2., 44., 2.2, walk(0.05, 45., 2.2), Livery::Staff, grain));
            out.push(stand(12., 44., 2.6, Act { suited: true, ..walk(0.3, 45., 2.6) }, Livery::Crew(1), grain));
            let mut gun = Act { suited: true, mood: 1., open: 0.25, ..plain };
            let raider = stand(25., 44., 2.7, gun, Livery::Raider, grain);
            let hand = |p: Vec3| Some(raider.frame.eye + raider.head * p);
            gun.hold = [hand(Vec3::new(1.8, -7., -4.6)), hand(Vec3::new(0.8, -6.6, -7.6))];
            out.push(Posed { act: gun, ..raider });
            for (x, y, turn, act, livery) in [
                (39., 2., 2.4, plain, Livery::Crew(0)),
                (53., 4., 1.8, Act { time: 3., ..suited }, Livery::Crew(0)),
            ] {
                let mut p = stand(x, 46., turn, act, livery, grain);
                p.frame.eye.y += y;
                p.act.floor = None;
                out.push(p);
            }
            let sit = Act { sit: Some([0.3, 0.2, 0., 0.]), ..plain };
            out.push(stand(67., 46., 2.2, sit, Livery::Crew(1), grain));
            for (p, fur) in out.iter_mut().zip([4, 16, 1, 10, 13, 8]) {
                p.fur = fur;
            }
        }
    }
    let base = Vec3::new(hall.x - 20., floor + 26., hall.z);
    s.pos = base + at;
    s.velocity = Vec3::ZERO;
    s.head = nominal::camera::level((to - at).normalize());
    s.zoom = 1.5;
    game.lineup = out;
}
/// Offscreen poses in a fight: the hostile ship from the helm, its crew at work, a
/// fight aboard, a fire on deck, and a module that blew apart.
/// range:WEAPON:WHAT:SECONDS, where WHAT is gun or inside, and the trigger is held for
/// that long.
fn range_view(s: &mut Sim, view: &str) {
    use nominal::range::{Arm, Key, Setup};
    workshop::work();
    let w: Vec<&str> = view.split(':').collect();
    let arm = Arm::find(w[1]).expect("a weapon");
    *s = Sim::begin_range(Setup::new(arm, "armed_raider"), None).expect("a range").0;
    let seconds: f32 = w.get(3).map_or(2., |n| n.parse().expect("seconds"));
    for n in 0..(seconds * 60.) as usize {
        if n % 20 == 0 && s.mode != Mode::Suit {
            s.act(nominal::coop::Action::Primary);
        }
        if n == 2 && arm == Arm::Charge {
            s.act(nominal::coop::Action::Draw(4));
        }
        s.step(nominal::flight::Input { trigger: true, ..Default::default() });
    }
    if w.get(2) == Some(&"inside") {
        s.range_key(Key::Switch);
        for _ in 0..30 {
            s.step(Default::default());
        }
    }
}
fn scenario_view(s: &mut Sim, design: &nominal::parts::Design, view: &str) {
    use nominal::sensors::Page;
    // scenario:NAME@STAGE:WHAT:SECONDS
    workshop::work();
    let w: Vec<&str> = view.split(':').collect();
    let (id, stage) = w[1].split_once('@').map_or((w[1], None), |x| (x.0, Some(x.1)));
    *s = Sim::scenario(design, 7, id, stage, false).expect("a scenario");
    let seconds: f32 = w.get(3).map_or(6., |n| n.parse().expect("seconds"));
    let what = w.get(2).copied().unwrap_or("out");
    for n in 0..(seconds * 60.) as usize {
        // Every answer is the first.
        if what != "ring" && n % 120 == 100 && s.call().is_some_and(|c| !c.open) {
            s.answer_call(0);
        }
        s.step(Default::default());
    }
    let look = |s: &mut Sim, at: Vec3, to: Vec3| {
        s.pos = at;
        s.velocity = Vec3::ZERO;
        s.head = nominal::camera::level((to - at).normalize());
    };
    let pod = |s: &Sim| s.ship.pods.iter().position(|p| p.spec.role == Role::Bridge);
    match what {
        // Straight ahead of the crew's ship.
        "ahead" => {
            let to = s.other.as_ref().expect("somebody").flight.pos;
            let at = to + (s.flight.pos - to).normalize() * 24.;
            s.crew.suited = true;
            let (at, to) = (s.local(at), s.local(to));
            look(s, at, to);
        }
        // Between the two ships, or at some distance from the other one.
        "out" | "far" => {
            let to = s.other.as_ref().expect("somebody").flight.pos;
            let back = if what == "far" { 45. } else { 20. };
            let way = (s.flight.pos - to).normalize();
            let at = to + way * back + Vec3::Y * back * 0.3 + way.cross(Vec3::Y) * back * 0.6;
            s.crew.suited = true;
            let (at, to) = (s.local(at), s.local(to));
            look(s, at, to);
        }
        // All of them, from behind the crew's ship.
        "all" => {
            let own = s.flight.pos;
            let n = s.others().count() as f32;
            let mid = s.others().map(|o| o.flight.pos).sum::<Vec3>() / n;
            let at = own + (own - mid).normalize() * 30. + Vec3::Y * 40.;
            s.crew.suited = true;
            let (at, to) = (s.local(at), s.local(mid));
            look(s, at, to);
        }
        // Up close with somebody, talking.
        "talk" => {
            let f = s.foes.iter().find(|f| f.cast.is_some() && f.person.slot == s.slot);
            let at = f.expect("somebody").person.pos;
            let sides = [Vec3::Z, Vec3::NEG_Z, Vec3::X, Vec3::NEG_X].map(|d| at + d * 24.);
            let from = sides.into_iter().find(|p| !s.hull.solid_at(*p, 5.));
            look(s, from.expect("room"), at);
            s.act(nominal::coop::Action::Interact);
            s.step(Default::default());
        }
        // The glass of the sensor station.
        "glass" | "ring" => {
            s.nav.page = Page::Tactical;
            let i = pod(s).expect("a bridge");
            let p = s.ship.pods[i].mount.nav.expect("a sensor station").panel;
            let to = p.corner + p.across * 16. + p.down * 12.;
            let at = to + p.normal() * 21.;
            look(s, at, to);
        }
        _ => {}
    }
}
fn fight_view(s: &mut Sim, design: &nominal::parts::Design, view: &str) {
    *s = match view {
        "heavy" => Sim::hunt_heavy(design, 7, false),
        _ => Sim::hunt(design, 7, 0, false),
    };
    let look = |s: &mut Sim, at: Vec3, to: Vec3| {
        s.pos = at;
        s.velocity = Vec3::ZERO;
        s.head = nominal::camera::level((to - at).normalize());
    };
    let step = |s: &mut Sim, n: usize| {
        for _ in 0..n {
            s.step(Default::default());
        }
    };
    match view {
        "heavy" => {
            let o = s.other.as_mut().unwrap();
            o.flight.pos = Vec3::new(0., -4., -42.);
            s.crew.suited = true;
            s.pos = s.local(Vec3::new(0., 6., -18.));
            s.head = nominal::camera::level(Vec3::new(0., -0.4, -1.));
        }
        "enemy" => {
            s.pos = s.ship.pods[0].mount.seat;
            s.mode = Mode::Console(Role::Bridge);
            s.other.as_mut().unwrap().flight.pos = Vec3::new(8., 4., -70.);
            step(s, 4);
        }
        "crew" | "boarding" => {
            s.crew.suited = true;
            s.board();
            let c = s.ship.pods[0].center + 0.5;
            let seat = s.ship.pods[0].mount.seat;
            look(
                s,
                c + Vec3::new(20., 8., 52.),
                seat + Vec3::new(0., -6., 0.),
            );
            // Two of them have left their posts.
            for (k, at) in [(3, Vec3::new(2., 4., 0.)), (4, Vec3::new(26., 0., 8.))] {
                let p = &mut s.foes[k].person;
                p.pos = c + at;
                p.head = nominal::camera::level(s.pos - p.pos);
            }
            if view == "boarding" {
                s.belt[0] = Some(nominal::sim::Tool::Shotgun);
                s.tool = nominal::sim::Tool::Shotgun;
                s.arms.shotgun = nominal::arms::Rounds { clip: 5, spare: 24 };
                step(s, 50);
            }
            step(s, 1);
        }
        "fire" => {
            let c = s.ship.pods[0].center + 0.5;
            step(s, 1);
            for d in [Vec3::X, Vec3::NEG_Y, Vec3::new(0.7, 0.2, 0.7)] {
                if let Some(hit) = s.hull.pick(c, d) {
                    s.ignite(hit - d * 3., d);
                }
            }
            step(s, 500);
            look(
                s,
                c + Vec3::new(-14., 5., 16.),
                c + Vec3::new(16., -8., -2.),
            );
            s.arms.spraying = true;
        }
        // effect-blast.TORPEDO-0.2 is that effect on the side of a ship after 0.2 seconds,
        // effect-spall-0.1 a hit from inside a room, and effect-all a bit of everything.
        _ if view.starts_with("effect-") => effect_view(s, view),
        _ => {
            let o = s.other.as_mut().unwrap();
            o.flight.pos = Vec3::new(0., 0., -40.);
            let k = o.ship.pods.iter().position(|p| p.system == System::Reactor);
            o.ship.pods[k.expect("a reactor")].doomed = true;
            s.visit(|s| {
                s.fracture_now();
            });
            step(s, 45);
            let to = s.local(s.other.as_ref().unwrap().flight.pos);
            look(s, to + Vec3::new(-260., 190., 420.), to);
        }
    }
}
/// Something from effects.toml, up close.
fn effect_view(s: &mut Sim, view: &str) {
    use nominal::burst::Burst;
    let mut words = view.split('-').skip(1);
    let name = words.next().unwrap_or("all");
    let ago: f32 = words.next().and_then(|w| w.parse().ok()).unwrap_or(0.1);
    s.other.as_mut().unwrap().flight.pos = Vec3::new(6., 0., -46.);
    s.step(Default::default());
    let show = |s: &mut Sim, name: &str, at: Vec3, dir: Vec3, ago: f32| {
        let (what, by) = name.split_once('.').unwrap_or((name, ""));
        let [what, by]: [&'static str; 2] = [what, by].map(|w| &*w.to_owned().leak());
        let number = s.ordnance.bursts.all.back().map_or(1, |b| b.number + 1);
        let time = s.timer - ago;
        s.ordnance.bursts.all.push_back(Burst { what, by, at, dir, drift: Vec3::ZERO, size: 1., time, number });
    };
    if name.starts_with("spall") {
        let c = s.ship.pods[0].center + 0.5;
        let at = s.hull.pick(c, Vec3::new(0.8, 0.1, -0.5).normalize()).unwrap_or(c);
        s.pos = c + Vec3::new(-6., 2., 14.);
        s.head = nominal::camera::level((at - s.pos).normalize());
        let (at, dir) = (s.global(at), s.flight.attitude * (c - at).normalize());
        show(s, name, at, dir, ago);
        return;
    }
    s.crew.suited = true;
    let eye = Vec3::new(-7., 5., -25.);
    let to = s.other.as_ref().unwrap().flight.pos;
    let on = |s: &mut Sim, to: Vec3| {
        let mut found = None;
        s.visit(|s| {
            let (a, b) = (s.local(eye), s.local(to));
            found = s.hull.pick(a, (b - a).normalize()).map(|p| s.global(p));
        });
        found
    };
    let first = on(s, to).unwrap_or(to);
    s.pos = s.local(eye);
    s.head = nominal::camera::level((first - eye).normalize());
    if name != "all" {
        let dir = if name.starts_with("muzzle") { Vec3::X } else { (eye - first).normalize() };
        show(s, name, first, dir, ago);
        return;
    }
    let names = ["blast.TORPEDO", "hit.RAIL_TURRET", "blast.SHELL", "hit.PULSE_TURRET", "hit.CHAIN_TURRET", "blast.ROOM", "hit.CHAIN_TURRET", "hit"];
    for (k, name) in names.into_iter().enumerate() {
        let k = k as f32;
        let at = to + Vec3::new((k * 2.4).sin() * 9., (k * 1.7).cos() * 4., (k * 3.1).sin() * 6.);
        let Some(at) = on(s, at) else { continue };
        show(s, name, at, (eye - at).normalize(), 0.03 + ago * (k * 0.61).fract());
    }
}
/// Offscreen poses at the station and on the way: the hall, the rooms, the bay of
/// the buyer, both from outside, and each part of a trip.
fn station_view(s: &mut Sim, design: &nominal::parts::Design, view: &str) {
    use nominal::{coop::Action, station::Leg};
    *s = Sim::station(design, 7, false);
    let room = |s: &Sim, name: &str| {
        let mut pods = s.ship.pods.iter();
        pods.find(|p| p.spec.name == name).expect("a room").center + 0.5
    };
    let look = |s: &mut Sim, at: Vec3, to: Vec3| {
        s.pos = at;
        let d = (to - at).normalize();
        s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
            * glam::Quat::from_rotation_x(d.y.asin());
    };
    let step = |s: &mut Sim, n: usize| {
        for _ in 0..n {
            s.step(Default::default());
        }
    };
    match view {
        "hall" => {}
        // Along the hall from two places, and the whole station from two sides.
        "hall-up" | "hall-gallery" | "station" | "station-aft" | "station-far" | "station-berth" => {
            let c = room(s, "CONCOURSE");
            let (at, to) = match view {
                "hall-up" => (Vec3::new(10., 3., 86.), Vec3::new(0., 82., -40.)),
                "hall-gallery" => (Vec3::new(-76., 56., 78.), Vec3::new(30., 20., -40.)),
                "station-far" => (Vec3::new(900., 120., -1900.), Vec3::new(-150., 100., 0.)),
                "station-berth" => (Vec3::new(700., 60., -260.), Vec3::new(-100., 230., 500.)),
                "station" => (Vec3::new(-430., 260., 260.), Vec3::new(0., 70., 0.)),
                _ => (Vec3::new(-260., 200., 470.), Vec3::new(0., 70., 0.)),
            };
            s.crew.suited = view.starts_with("station");
            look(s, c + at, c + to);
        }
        "map-board" | "map-end" => {
            *s = Sim::station(&nominal::parts::starter(0), 5, false);
            s.choose(1);
            if view == "map-board" {
                let c = room(s, "CONTRACTS");
                look(s, c + Vec3::new(14., 3., 4.), c + Vec3::new(-20., 1., 0.));
            } else {
                s.crew.lost = true;
                for _ in 0..300 {
                    s.step(Default::default());
                }
            }
        }
        "board" => {
            let c = room(s, "CONTRACTS");
            look(s, c + Vec3::new(14., 3., 4.), c + Vec3::new(-20., 1., 0.));
            s.choose(1);
        }
        // Crates with what was bought, on the pens and in hand.
        "parcels" | "parcels-hand" => {
            s.job.as_mut().unwrap().bank = 50000.;
            for k in [3, 5, 5, 7, 0, 0, 17, 1, 13, 18] {
                s.buy(k);
            }
            s.crew.suited = true;
            let all = s.piles.iter().enumerate();
            let crates = all.flat_map(|(k, p)| (0..p.cubes.len()).map(move |i| (k, i)).filter(|(_, i)| p.top(*i) == Some(*i)));
            let full = |(k, i): &(usize, usize)| s.piles[*k].cubes[*i].as_ref().map_or(0, |c| c.item.pack.len());
            let (k, i) = crates.max_by_key(full).expect("a crate");
            let (lo, hi) = s.piles[k].place(i);
            let c = (lo + hi + 1).as_vec3() * 0.5;
            let bay = s.ship.pods.iter().find(|p| p.hold.is_some()).expect("a bay");
            let way = (bay.center - c).with_y(0.).normalize();
            look(s, c + way * 34. + Vec3::Y * 16., c);
            if view == "parcels-hand" {
                s.act(nominal::coop::Action::Primary);
            }
        }
        "shop" => {
            let c = room(s, "SUPPLY SHOP");
            s.job.as_mut().unwrap().bank = 2000.;
            for k in [0, 1, 3, 4] {
                s.buy(k);
            }
            look(s, c + Vec3::new(2., 4., 12.), c + Vec3::new(-50., -2., 0.));
        }
        // Into a unit from its door, by its name.
        _ if view.starts_with("unit-") => {
            // The first station that has such a tenant.
            let has = |s: &Sim| s.ship.pods.iter().any(|p| p.spec.name == &view[5..]);
            for seed in 8..60 {
                if has(s) {
                    break;
                }
                *s = Sim::station(design, seed, false);
            }
            s.crew.suited = true;
            step(s, 30);
            let mut pods = s.ship.pods.iter();
            let p = pods.find(|p| p.spec.name == &view[5..]).expect("a unit of that name");
            let (c, hall) = (p.center + 0.5, room(s, "CONCOURSE"));
            let d = hall - c;
            // A door in the floor is far from the corners.
            let (door, to) = match d.x.abs() < 100. {
                true => (Vec3::new(76., 74., 76.), Vec3::new(-60., 20., -60.)),
                false => (Vec3::X * d.x.signum() * 44., Vec3::new(-d.x.signum() * 30., 0., 8.)),
            };
            look(s, c + door, c + to);
        }
        "desk" => {
            let c = room(s, "SHIPYARD");
            look(s, c + Vec3::new(-6., 4., 2.), c + Vec3::new(20., 0., 0.));
        }
        "buyer" | "buyer-desk" => {
            s.crew.suited = true;
            for i in 0..13 {
                let w = nominal::salvage::Worth {
                    tonnes: 1.,
                    ..Default::default()
                };
                if s.piles[0].next(i) == Some(i) {
                    let c = nominal::press::cube(w, Vec3::ZERO).expect("a cube");
                    s.place_item(0, i, c);
                }
            }
            let c = room(s, "SCRAP BUYER");
            if view == "buyer" {
                look(s, c + Vec3::new(110., 40., 30.), c);
            } else {
                look(
                    s,
                    c + Vec3::new(-6., -28., 0.),
                    c + Vec3::new(-50., -32., 0.),
                );
            }
        }
        "berth" | "berth-aft" => {
            s.crew.suited = true;
            let c = s.flight.pivot;
            let from = match view {
                "berth" => Vec3::new(420., 260., -700.),
                _ => Vec3::new(560., 160., 640.),
            };
            look(s, c + from, c + Vec3::new(170., -20., 0.));
        }
        "bridge" | "bridge-inside" | "bridge-door" | "bridge-out" => {
            step(s, if view == "bridge-out" { 50 } else { 400 });
            let c = room(s, "AIRLOCK");
            match view {
                "bridge-inside" => look(s, c + Vec3::new(38., 2., 0.), c + Vec3::X * 300.),
                "bridge-door" => look(s, c + Vec3::new(-20., 6., 4.), c + Vec3::X * 300.),
                _ => {
                    s.crew.suited = true;
                    look(s, c + Vec3::new(70., 90., 170.), c + Vec3::new(60., 0., 0.));
                }
            }
        }
        "outside" => {
            s.crew.suited = true;
            let c = room(s, "AIRLOCK");
            look(s, c + Vec3::new(44., 2., 0.), c + Vec3::new(100., 0., -60.));
        }
        _ => {
            s.board();
            let kind = if view == "pump" { nominal::journey::Kind::Fuel } else { nominal::journey::Kind::Wreck };
            let to = s.run().unwrap().stops.iter().position(|t| t.kind == kind);
            let to = to.expect("somewhere to go");
            s.job.as_mut().unwrap().run.stops[to].known = true;
            s.chart(to);
            s.pos = s.ship.pods[0].mount.seat;
            s.head = glam::Quat::IDENTITY;
            s.mode = Mode::Console(Role::Bridge);
            if view == "exit" {
                s.flight.pos += Vec3::new(0., 0., -70.);
                s.job.as_mut().unwrap().dock = nominal::station::Dock::Away;
                // With FAR that many metres from it, and locked on if that is below 0.
                let (gate, far) = (s.job.as_ref().unwrap().gate, std::env::var("FAR").ok().and_then(|f| f.parse().ok()).unwrap_or(120f32));
                let way = (gate - s.flight.pos).normalize();
                s.flight.pos = gate - way * far.abs();
                s.flight.attitude = glam::Quat::from_rotation_arc(Vec3::NEG_Z, way) * glam::Quat::from_rotation_y(0.16);
                if far < 0. {
                    s.act(Action::Exit);
                }
                step(s, 2);
                return;
            }
            let gate = s.job.as_ref().unwrap().gate;
            s.job.as_mut().unwrap().dock = nominal::station::Dock::Away;
            s.flight.pos = gate + Vec3::Z * 8.;
            let (leg, t) = match view {
                "spool" => (Leg::Spool, 2.),
                "burn" => (Leg::Burn, 2.),
                "transit" => (Leg::Transit, 1.),
                _ => (Leg::Brake, 2.),
            };
            while s.trip().is_none_or(|n| n.leg != leg || n.t < t) {
                step(s, 1);
                assert!(s.timer < 60., "{}", s.message);
            }
            if view == "pump" {
                // In the berth of a fuel depot, as seen from outside.
                while s.trip().is_some() {
                    step(s, 1);
                }
                let berth = s.job.as_ref().unwrap().berth.0;
                (s.flight.pos, s.flight.velocity) = (berth + Vec3::X * 14., Vec3::ZERO);
                while s.job.as_ref().unwrap().dock != nominal::station::Dock::Held {
                    step(s, 1);
                }
                (s.crew.suited, s.mode) = (true, Mode::Suit);
                let depot = s.link_to(1).expect("the depot").back(s.vessel(1).unwrap().flight.pivot);
                let way = (s.flight.pivot - depot).with_y(0.).normalize();
                let side = way.cross(Vec3::Y);
                look(s, depot + way * 420. - side * 520. + Vec3::Y * 170., depot + way * 150.);
                step(s, 2);
            }
            return;
        }
    }
    step(s, 2);
}
/// Offscreen poses for ships built in the yard.
/// The pages of the sensor station. --part takes the number of a place or of a system.
fn nav_view(game: &mut Game, design: &nominal::parts::Design, view: &str, part: Option<&str>) {
    use nominal::sensors::{Key, Page};
    let n: Option<usize> = part.and_then(|n| n.parse().ok());
    let s = &mut game.sim;
    let fight = matches!(view, "nav-tactical" | "nav-ship" | "nav-hull" | "nav-cut" | "nav-life" | "nav-room" | "nav-own" | "nav-glass-tactical");
    *s = match fight {
        true => Sim::hunt(design, 7, 0, false),
        false => Sim::station(design, 5, false),
    };
    s.truce = 1e9;
    if s.slot != 0 {
        s.board();
    }
    let call = matches!(view, "nav-call" | "nav-talk");
    if call {
        workshop::work();
        *s = Sim::scenario(design, 7, part.unwrap_or("real_distress"), None, false).expect("a scenario");
    }
    if view == "nav-goals" {
        *s = Sim::scenario(design, 7, "guild_trapped", None, false).expect("a scenario");
        for id in ["guild_core", "convoy"] {
            s.begin(nominal::quest::find(id).expect("a scenario"));
        }
    }
    let hold = |s: &mut Sim, n: usize| {
        for _ in 0..n {
            if let Some(o) = s.other.as_mut().filter(|_| fight) {
                o.flight.pos = s.flight.pos + s.flight.attitude * Vec3::new(-20., 25., -110.);
                o.flight.velocity = Vec3::ZERO;
            }
            s.step(Default::default());
        }
    };
    if view == "nav-own" {
        s.board();
        s.slot = 1;
    }
    let desk = s.ship.pods.iter().position(|p| p.mount.nav.is_some());
    let nav = desk.and_then(|i| s.ship.pods[i].mount.nav).expect("a sensor station");
    s.station = desk.unwrap();
    (s.pos, s.head, s.mode) = (nav.seat, nav.view(), Mode::Console(Role::Nav));
    // Any system, and any place in it.
    if let Some(n) = n.filter(|_| matches!(view, "nav-kind" | "nav-sky")) {
        let run = &mut s.job.as_mut().unwrap().run;
        run.here = n / 10;
        let chart = run.survey(n / 10);
        (run.stops, run.planets) = (chart.stops, chart.planets);
        run.stops.iter_mut().for_each(|t| t.known = true);
        run.at = n % 10 % run.stops.len();
    }
    if matches!(view, "nav-sector" | "nav-star" | "nav-glass-sector") {
        // Some way along.
        let run = &mut s.job.as_mut().unwrap().run;
        for _ in 0..3 {
            run.here = run.systems[run.here].next[0];
            run.systems[run.here].seen = true;
        }
    }
    hold(s, if call || view == "nav-goals" { 700 } else { 5 });
    if view == "nav-talk" {
        s.answer_call(0);
        hold(s, 80);
    }
    let page = match view {
        "nav-sector" | "nav-star" | "nav-course-sector" | "nav-glass-sector" => Page::Sector,
        "nav-life" | "nav-room" => Page::Life,
        _ if fight => Page::Tactical,
        _ => Page::System,
    };
    s.press(Key::Page(page));
    if matches!(view, "nav-next" | "nav-glass" | "nav-sector" | "nav-glass-sector") {
        let to = (0..s.run().unwrap().stops.len()).find(|k| s.reaches(*k) && s.run().unwrap().open(*k));
        to.into_iter().for_each(|k| s.press(Key::Next(k)));
    }
    if matches!(view, "nav-hull" | "nav-cut") {
        let o = s.other.as_ref().unwrap().slot;
        s.press(Key::Scan(Some(o)));
        hold(s, 700);
    }
    if matches!(view, "nav-life" | "nav-room") {
        let c = s.ship.pods[*s.rooms().last().unwrap()].center + Vec3::new(0.5, -4., 0.5);
        if let Some(at) = s.hull.pick_within(c, Vec3::new(0.4, -1., 0.3), 60.) {
            s.ignite(at - Vec3::new(0.4, -1., 0.3), Vec3::NEG_Y);
        }
        hold(s, 200);
    }
    if view.starts_with("nav-course") {
        // A wreck, a station and then through a gate, with everything on the map.
        s.job.as_mut().unwrap().run.stops.iter_mut().for_each(|t| t.known = true);
        let r = s.run().unwrap();
        let find = |f: &dyn Fn(&nominal::journey::Stop) -> bool| (1..r.stops.len()).filter(|k| r.open(*k) && f(&r.stops[*k])).collect::<Vec<_>>();
        let near = find(&|t| !t.kind.port()).first().copied();
        let ports = find(&|t| t.kind == nominal::journey::Kind::Station);
        let gate = find(&|t| t.on.is_some())[0];
        for k in near.into_iter().chain(ports.get(1).copied()).chain([gate]) {
            s.add_stop(k);
        }
    }
    if view == "nav-around" {
        // On the far side of the star.
        s.job.as_mut().unwrap().run.stops.iter_mut().for_each(|t| t.known = true);
        let r = s.run().unwrap();
        let to = (1..r.stops.len()).filter(|k| r.too_hot(r.at, *k)).min_by(|a, b| r.far(r.at, *a).total_cmp(&r.far(r.at, *b)));
        to.into_iter().for_each(|k| s.chart(k));
    }
    if view == "nav-way" {
        // At the first station after the one where they began, by way of every place between.
        use nominal::{atlas::flat, journey::{BEACONS, SENSORS}};
        let run = &mut s.job.as_mut().unwrap().run;
        let to = run.stops.iter().position(|t| t.kind == nominal::journey::Kind::Station).unwrap();
        for k in run.path(run.at, to).unwrap() {
            let far = if k == to { BEACONS } else { SENSORS };
            let at = run.stops[k].pos;
            (run.at, run.stops[k].seen, run.stops[k].view) = (k, true, far);
            run.stops.iter_mut().filter(|t| flat(t.pos, at) <= far).for_each(|t| t.known = true);
        }
    }
    if view == "nav-sky" {
        // Outside, with the planets ahead.
        let sky = heavens::around(s);
        let balls = s.run().unwrap().planets.iter().filter(|p| !p.moon);
        let to = balls.map(|p| p.pos - sky.at).min_by(|a, b| a.length().total_cmp(&b.length()));
        let way = sky.turn.inverse() * to.unwrap_or(Vec3::X).normalize();
        s.crew.suited = true;
        let way = s.flight.attitude.inverse() * way;
        s.pos = s.flight.pivot + way * 700. + Vec3::Y * 40.;
        s.head = nominal::camera::level(way);
        s.mode = Mode::Suit;
        return;
    }
    if view.starts_with("nav-glass") {
        let to = nav.panel.corner + nav.panel.across * 16. + nav.panel.down * 12.;
        s.pos = to + nav.panel.normal() * 24.;
        s.head = nominal::camera::level((to - s.pos).normalize());
        s.mode = Mode::Suit;
        return;
    }
    let Game { nav, sim, .. } = game;
    let what = view.trim_start_matches("nav-");
    nav.pose(sim, what);
    if what == "cut" {
        nav.pose(sim, "part");
    }
    if let Some(n) = part.filter(|_| view == "nav-view" || view == "nav-near") {
        nav.pose(sim, &format!("{what}{n}"));
    }
    nav.mouse = [0.62, 0.7];
}
fn custom_view(
    game: &mut Game,
    design: nominal::parts::Design,
    view: &str,
    part: Option<&str>,
    near: &dyn Fn(&mut Sim, Role),
) {
    if view.starts_with("nav-") && !matches!(view, "nav-keys" | "nav-tray") {
        return nav_view(game, &design, view, part);
    }
    let s = &mut game.sim;
    match view {
        // The ship with names on it, and a close look into one of the rooms.
        "inspect" | "inspect-room" => {
            let mut e = Editor::new(design);
            if view == "inspect-room" {
                let name = part.unwrap_or("HUB");
                let is = |e: &Editor| {
                    let on = e.hover.map(|h| (h.gear, e.design.parts[h.part].module.id));
                    on == Some((None, name))
                };
                for n in 0..6400 {
                    let (x, y) = (n % 80 - 40, n / 80 - 40);
                    e.aim(Some([x as f32 / 40., y as f32 / 40.]));
                    if is(&e) {
                        break;
                    }
                }
                e.place();
            }
            while e.glide() {}
            game.yard = Some(e);
            game.show_yard(true);
        }
        // The main menu, with an optional number of a ship, and with a crew to be.
        "start" | "start-host" => {
            let mut e = Editor::start();
            if view == "start-host" {
                game.notes = vec![
                    (3, "WAITING FOR A FRIEND TO JOIN".into()),
                    (3, "ONLINE CODE  K7QM-2XPD-9RTA    C COPIES IT".into()),
                    (4, "SAME NETWORK: PRESS J, OR TYPE 192.168.1.20".into()),
                ];
            }
            e.browse(part.and_then(|p| p.parse().ok()).unwrap_or(0));
            while e.glide() {}
            game.yard = Some(e);
            game.show_yard(true);
        }
        "yard" | "cutaway" | "workshop" => {
            let mut e = Editor::new(design);
            if view == "cutaway" {
                e.act(editor::Act::Cut);
            }
            if view == "workshop" {
                // A station of its own, in another style, seen from afar.
                e.workshop = true;
                e.act(editor::Act::Style);
                e.act(editor::Act::Works);
                e.zoom(-40.);
                e.unfold(nominal::modules::catalog().groups.iter().position(|g| *g == nominal::modules::STATION).unwrap());
                game.yard = Some(e);
                game.show_yard(true);
                return;
            }
            // Offer the first part that fits near the middle of the view.
            'find: for pick in part
                .into_iter()
                .chain(["RADIATOR", "HALLWAY", "HUB", "HOLD"])
            {
                e.show(pick);
                if part == Some(pick) && e.barred(e.module()).is_some() {
                    break;
                }
                for n in 0..1600 {
                    let (x, y) = (n % 40 - 20, n / 40 - 20);
                    e.aim(Some([x as f32 / 20., y as f32 / 20.]));
                    if matches!(e.ghost, Some(Ok(_))) {
                        break 'find;
                    }
                }
            }
            game.yard = Some(e);
            game.show_yard(true);
        }
        "helm" => {
            s.pos = s.ship.pods[0].mount.seat;
            s.mode = Mode::Console(Role::Bridge);
        }
        // Looking up at the switches, or at a ship on the screen.
        "switches" | "pick" | "path" | "path-still" | "path-lock" | "path-turn" | "path-port" => {
            let mut next = Sim::from_design(&design).with_raider();
            std::mem::swap(s, &mut next);
            s.other.as_mut().unwrap().flight.pos = Vec3::new(6., 3., -60.);
            s.pos = s.ship.pods[0].mount.seat;
            s.mode = Mode::Console(Role::Bridge);
            let turn = match view {
                "pick" => [0.075, 0.],
                "switches" => [-0.03, -0.5],
                _ => [0.; 2],
            };
            s.path = view.starts_with("path");
            if view == "path-lock" {
                s.lock = Some(nominal::track::Target::Ship(1));
                s.flight.damp = true;
                s.follow = true;
            }
            if view != "path-still" && s.path {
                s.flight.velocity = s.flight.attitude
                    * match view {
                        "path-turn" => Vec3::new(-1.8, 0.5, -4.7),
                        "path-port" => Vec3::new(-5., 0.3, -0.5),
                        _ => Vec3::new(0.7, 0.25, -5.),
                    };
                s.camera = (view == "path-port") as usize;
            }
            s.step(nominal::flight::Input {
                look: turn != [0.; 2],
                turn,
                ..Default::default()
            });
        }
        // Pushed ahead and to starboard, with the nose going up and around.
        "stick" => {
            s.pos = s.ship.pods[0].mount.seat;
            s.mode = Mode::Console(Role::Bridge);
            s.step(nominal::flight::Input {
                axes: Vec3::new(1., 0., -1.),
                turn: [0.03, -0.03],
                ..Default::default()
            });
        }
        // The trackball and the keypad, from the seat and from behind it.
        "nav-keys" | "nav-tray" => {
            use nominal::switches::Button;
            let nav = s.ship.pods[0].mount.nav.expect("a radar");
            (s.pos, s.head, s.mode) = (nav.seat, nav.view(), Mode::Console(Role::Nav));
            for _ in 0..30 {
                s.step(nominal::flight::Input { axes: Vec3::new(0.7, 0., 0.4), look: view == "nav-keys", ..Default::default() });
            }
            let find = |s: &Sim| s.switches().into_iter().find(|w| w.work == nominal::switches::Work::Sensor(Button::Step(1)));
            let to = find(s).expect("a keypad").plate;
            if view == "nav-tray" {
                s.mode = Mode::Suit;
                s.pos = nav.seat + nav.facing * Vec3::new(9., 7., 2.);
            }
            let ball = s.balls()[0].plate.at;
            let at = if view == "nav-tray" { (to.at + ball) * 0.5 } else { to.at.lerp(ball, 0.45) };
            s.head = nominal::camera::level((at - s.pos).normalize());
        }
        "nav" => {
            let nav = s.ship.pods[0].mount.nav.expect("a radar");
            s.pos = nav.seat;
            s.head = nav.view();
            s.mode = Mode::Console(Role::Nav);
        }
        // At a locked door of a hostile ship.
        "locked" => {
            *s = Sim::hunt(&design, 7, 0, false);
            s.truce = 1e9;
            s.crew.suited = true;
            s.board();
            for f in &mut s.foes {
                f.person.crew.lost = true;
            }
            let h = s.hatches.iter().find(|h| h.axis == 2 && !h.outer);
            let c = h.expect("a door").center.as_vec3() + 0.5;
            s.pos = c + Vec3::Z * 34.;
            s.velocity = Vec3::ZERO;
            s.head = nominal::camera::level(Vec3::NEG_Z);
            for _ in 0..30 {
                s.step(Default::default());
            }
        }
        // A gunner looking at a hostile ship with a life sensor aboard, and what the
        // scan itself shows with every sensor.
        "cover" | "cover-inside" | "cover-firing" | "outlines" | "outlines-helm"
        => {
            let text = nominal::parts::HULLS.iter().find(|p| p.0 == "GUNSHIP");
            let design = nominal::parts::Design::from_text(text.unwrap().1).expect("a ship");
            *s = Sim::hunt(&design, 7, 0, false);
            s.truce = 1e9;
            let nav = s.ship.pods[0].mount.nav.expect("a radar");
            s.pos = nav.seat;
            s.head = nav.view();
            s.mode = Mode::Console(Role::Nav);
            s.press(nominal::sensors::Key::Scan(Some(s.other.as_ref().unwrap().slot)));
            let hold = |s: &mut Sim, n: usize| {
                for _ in 0..n {
                    let far = match view {
                        "cover" | "cover-firing" => 230.,
                        _ => 45.,
                    };
                    let way = s.flight.attitude * Vec3::new(-0.1, 0.25, -1.) * far;
                    let at = s.flight.pos + way;
                    let o = s.other.as_mut().unwrap();
                    if view.starts_with("cover") {
                        // Leaning over, to see the cone from the side and above.
                        let lean = glam::Quat::from_rotation_z(-0.5);
                        o.flight.attitude = s.flight.attitude * lean;
                    }
                    o.flight.pos = at;
                    o.flight.velocity = Vec3::ZERO;
                    s.step(Default::default());
                }
            };
            hold(s, 600);
            let desk = |s: &mut Sim, role| {
                let pod = s.ship.pods.iter().position(|p| p.spec.role == role);
                s.station = pod.expect("a desk");
                s.pos = s.ship.pods[s.station].mount.seat;
                s.head = s.ship.pods[s.station].mount.facing;
                s.mode = Mode::Console(role);
                s.zoom = 1.;
            };
            if view == "outlines" || view.starts_with("cover") {
                desk(s, Role::Weapons);
                hold(s, 2);
                if view == "outlines" {
                    s.zoom = 5.;
                } else {
                    s.watch(3);
                }
                hold(s, 90);
                let to = s.other.as_ref().unwrap().flight.pos;
                for k in 0..s.guns.len() {
                    let way = s.local(to) - s.guns[k].pivot;
                    let d = s.guns[k].base.inverse() * way.normalize();
                    s.guns[k].yaw = (-d.x).atan2(-d.z);
                    s.guns[k].pitch = d.y.asin();
                }
                if view == "cover-firing" {
                    let o = s.other.as_ref().unwrap();
                    let up = o.flight.attitude * Vec3::Y;
                    s.ordnance.torpedoes.push(nominal::torpedo::Torpedo {
                        id: 9999,
                        pos: o.flight.pos + up * 60.,
                        velocity: Vec3::ZERO,
                        rotation: glam::Quat::IDENTITY,
                        aim: glam::Quat::IDENTITY,
                        age: 0.,
                        guided: false,
                        operator: 0,
                        owner: 0,
                        base: Vec3::ZERO,
                        shell: false,
                    });
                    let locked =
                        |s: &Sim| s.guards().iter().any(|g| g.mark.is_some() && g.lock <= 0.);
                    for _ in 0..300 {
                        if locked(s) {
                            break;
                        }
                        let at = s.other.as_ref().unwrap().flight.pos + up * 60.;
                        s.ordnance.torpedoes[0].pos = at;
                        hold(s, 1);
                    }
                }
                hold(s, 1);
            } else if view == "outlines-helm" {
                desk(s, Role::Bridge);
                hold(s, 30);
            }
        }
        // The deck from behind the chairs, the bunks, and the way in from aft.
        "deck" | "bunks" | "lockers" | "quarters" => {
            let o = s.ship.pods[0].center - Vec3::new(32., 0., 64.);
            let (at, to) = match view {
                "deck" => ((12., 8., 92.), (44., -6., 0.)),
                "bunks" => ((14., 4., 92.), (-6., -2., 134.)),
                "lockers" => ((2., 12., 116.), (26., 9., 122.)),
                _ => ((64., 8., 148.), (20., -4., 40.)),
            };
            s.pos = o + Vec3::from(at);
            let d = (o + Vec3::from(to) - s.pos).normalize();
            s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
                * glam::Quat::from_rotation_x(d.y.asin());
        }
        // Somebody at their bunk who picks other colors.
        "wardrobe" | "wardrobe-face" | "wardrobe-suit" | "wardrobe-aim" => {
            let o = s.ship.pods[0].center - Vec3::new(32., 0., 64.);
            s.pos = o + Vec3::new(5., 2., 126.);
            s.head = glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
            s.act(nominal::coop::Action::Wear(nominal::wardrobe::Look { fur: 4, eyes: 2, suit: 1, neck: 1, hat: 2, ..Default::default() }.bytes()));
            if view != "wardrobe-aim" {
                s.act(nominal::coop::Action::Interact);
                assert!(s.mirror.is_some(), "a bunk");
                let row = ["wardrobe", "wardrobe-face", "wardrobe-suit"].iter().position(|v| *v == view).unwrap();
                s.act(nominal::coop::Action::Draw([8, 6, 10][row]));
                // It takes a moment to get closer to a face.
                for _ in 0..40 {
                    s.step(Default::default());
                }
            }
        }
        // Drones: the bay, the desk, one at work outside, and one in for repairs.
        "viewing" | "viewing-split" | "viewing-side" | "viewing-aft" | "viewing-seats"
        | "viewing-radar" | "viewing-pages" => viewing_view(s, view),
        "drone-bay" | "drone-open" | "drone-desk" | "drone-tools" | "drone-repair"
        | "drone-out" | "drone-fly" => drone_view(s, view),
        // On the job. See the function for what each shows.
        "crafter-room" | "bots-metal" => job_view(s, &design, view),
        _ if view.starts_with("extinguisher") || view.starts_with("shelf-") || view.starts_with("lockers-") || view.starts_with("labels") || view.starts_with("display-") || view == "paused" || view.starts_with("haul-") || view.starts_with("grapple") => job_view(s, &design, view),
        _ if view.starts_with("hold-") || view.starts_with("mate-hold-") => job_view(s, &design, view),
        "job" | "mate" | "mate-seat" | "mate-desk" | "seat-up" | "seat-down" | "seat-aside" | "seat-push" | "seat-pull" | "seat-nav" | "mate-eva" | "mate-sun" | "mate-carry" | "mate-foam" | "mate-climb" | "mate-hurt" | "mate-jump-0" | "mate-jump-4" | "mate-jump-12" | "mate-jump-30" | "mate-jump-120" | "backs" | "backs-charge" | "arm" | "arm-desk" | "bay" | "mouth"
        | "mouth-in" | "bay-work" | "grab" | "wreck-tug" | "tools" | "bay-camera" | "cubes"
        | "button" | "cage" | "cage-full" => job_view(s, &design, view),
        // Small asteroids on the way to a hostile ship.
        "strays" => {
            let seed = (0..50).find(|n| {
                let mut a = Sim::hunt(&design, *n, 0, false);
                a.strew();
                let mut all = a.debris.bodies.iter();
                all.len() > 2 && all.all(|b| b.worth.as_ref().is_some_and(|w| w.metal() > 0.))
            });
            *s = Sim::hunt(&design, seed.expect("rocks"), 0, false);
            s.strew();
            let all = s.debris.bodies.iter();
            let near = all.min_by(|a, b| a.pos.length().total_cmp(&b.pos.length()));
            let b = near.unwrap();
            let sun = Vec3::new(1., 0.35, 0.8).normalize();
            let (to, at) = (s.local(b.pos), s.local(b.pos + sun * 6.));
            s.mode = Mode::Suit;
            s.crew.suited = true;
            s.pos = at;
            let d = (to - at).normalize();
            s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
                * glam::Quat::from_rotation_x(d.y.asin());
        }
        "asteroid" | "asteroid-cut" | "asteroid-helm" | "asteroid-scan" | "ore"
        | "refinery" | "asteroid-ice" | "asteroid-rock" | "comet" | "comet-near" | "comet-drill" | "comet-slug" | "comet-torpedo" | "crafter" | "crafter-plates" | "crafter-foam" => {
            asteroid_view(s, &design, view)
        }
        "depot" | "depot-near" | "outpost" | "freighter" => freight_view(s, &design, view),
        _ if view.starts_with("figures") => {
            station_view(s, &design, "hall");
            figures_view(game, view);
        }
        "hall" | "hall-up" | "hall-gallery" | "station" | "station-aft" | "station-far" | "station-berth" | "map-board" | "map-end" | "board" | "shop" | "parcels" | "parcels-hand" | "desk" | "buyer" | "buyer-desk" | "berth" | "berth-aft"
        | "outside" | "bridge" | "bridge-inside" | "bridge-door" | "bridge-out" | "exit"
        | "spool" | "burn" | "transit" | "brake" | "pump" => station_view(s, &design, view),
        _ if view.starts_with("unit-") => station_view(s, &design, view),
        // What a job takes, the warning before it is given up, and what comes of that.
        "task" | "task-call" | "task-leave" | "task-failed" => {
            use nominal::station::{Dock, Leg};
            *s = Sim::scenario(&design, 5, part.unwrap_or("guild_piece"), None, false).expect("a scenario");
            s.pos = s.ship.pods[0].mount.seat;
            s.mode = Mode::Console(Role::Bridge);
            (0..250).for_each(|_| s.step(Default::default()));
            if view == "task-call" {
                // What somebody says on the radio, all of it and with their picture.
                s.crew.suited = true;
                s.answer_call(0);
                (0..240).for_each(|_| s.step(Default::default()));
            }
            if matches!(view, "task" | "task-call") {
                return;
            }
            let run = s.run().unwrap();
            let to = (0..run.stops.len()).find(|k| run.open(*k) && run.stops[*k].task.is_none());
            s.chart(to.expect("somewhere else"));
            let job = s.job.as_mut().unwrap();
            job.dock = Dock::Away;
            s.flight.pos = job.gate + Vec3::X;
            let mut left = false;
            while !left || s.trip().is_some_and(|t| view == "task-failed" || t.leg != Leg::Spool || t.t < 2.) {
                s.step(Default::default());
                left |= s.trip().is_some();
            }
            (0..60).for_each(|_| s.step(Default::default()));
        }
        // scenario-NAME or scenario-NAME@STAGE, seen from EYE toward TO in metres.
        _ if view.starts_with("scenario-") => {
            let (id, stage) = view[9..].split_once('@').map_or((&view[9..], None), |(a, b)| (a, Some(b)));
            *s = Sim::scenario(&design, 5, id, stage, false).expect("a scenario");
            for _ in 0..240 {
                s.step(Default::default());
            }
            let spot = |name: &str| {
                let text = std::env::var(name).ok()?;
                Some(Vec3::from_slice(&text.split(',').map(|n| n.parse().expect("a number")).collect::<Vec<f32>>()))
            };
            let first = s.other.as_ref().map_or(Vec3::NEG_Z, |o| o.flight.pos);
            let (at, to) = (spot("EYE").unwrap_or(first + Vec3::new(18., 9., 24.)), spot("TO").unwrap_or(first));
            s.crew.suited = true;
            s.mode = Mode::Suit;
            s.pos = s.local(at);
            s.head = nominal::camera::level((s.local(to) - s.pos).normalize());
            s.step(Default::default());
        }
        // The whole of a ship file from outside, from one of a few sides.
        _ if view.starts_with("portrait") => {
            *s = Sim::from_design(&design);
            let side = match &view[8..] {
                "-aft" => Vec3::new(0.75, 0.35, 0.9),
                "-port" => Vec3::new(-0.6, -0.25, 0.9),
                "-near" => Vec3::new(0.9, 0.3, -0.5),
                "-works" => Vec3::new(0.75, 0.12, -1.),
                "-ring" => Vec3::new(0.95, 0.4, 0.35),
                "-front" => Vec3::new(0.35, 0.25, -1.),
                "-behind" => Vec3::new(-0.5, 0.35, 1.),
                _ => Vec3::new(0.95, 0.5, -0.8),
            };
            let (lo, hi) = s.design.as_ref().unwrap().core();
            let size = ((hi - lo + 1) * nominal::parts::TILE).as_vec3().length();
            let far = match &view[8..] {
                "-near" => 0.55,
                "-works" => 6.,
                "-ring" | "-front" | "-behind" => 3.6,
                _ => 0.95,
            };
            let to = s.flight.pivot;
            s.crew.suited = true;
            s.pos = to + side.normalize() * size * far;
            s.head = nominal::camera::level((to - s.pos).normalize());
        }
        _ if view.starts_with("range:") => range_view(s, view),
        _ if view.starts_with("scenario:") => scenario_view(s, &design, view),
        "enemy" | "heavy" | "crew" | "boarding" | "fire" | "ruin" => fight_view(s, &design, view),
        _ if view.starts_with("effect-") => fight_view(s, &design, view),
        // The shipyard while a friend is connected.
        "lobby" => {
            game.notes = vec![
                (3, "WAITING FOR A FRIEND TO JOIN".into()),
                (3, "ONLINE CODE  K7QM-2XPD-9RTA    C COPIES IT".into()),
                (4, "SAME NETWORK: PRESS J, OR TYPE 192.168.1.20".into()),
            ];
            game.yard = Some(Editor::new(design));
            game.show_yard(true);
        }
        // Drifting past the raider with a lock on it.
        "lock" | "lock-nav" | "lock-edge" => {
            let mut next = Sim::from_design(&design).with_raider();
            std::mem::swap(s, &mut next);
            s.pos = s.ship.pods[0].mount.seat;
            s.mode = Mode::Console(Role::Bridge);
            s.set_lock(Some(nominal::track::Target::Ship(1)));
            s.flight.velocity = Vec3::new(6., 1., -9.);
            for t in 0..40 {
                let turn = match (t, view) {
                    (20.., "lock-edge") => [-0.06, 0.],
                    (20.., _) => [0.014, 0.],
                    _ => [0.; 2],
                };
                s.step(nominal::flight::Input {
                    turn,
                    ..Default::default()
                });
            }
            if view == "lock-nav" {
                let seam = s.ship.seams.last().unwrap().cut;
                s.hull.rect(seam.0.into(), seam.1.into(), 0);
                s.fracture();
                for _ in 0..200 {
                    s.step(Default::default());
                }
                let nav = s.ship.pods[0].mount.nav.unwrap();
                s.pos = nav.seat;
                s.head = nav.view();
                s.mode = Mode::Console(Role::Nav);
            }
        }
        // The raider through the railgun sight, and from the helm.
        "zoom" | "zoom-helm" => {
            let mut next = Sim::from_design(&design).with_raider();
            std::mem::swap(s, &mut next);
            let o = s.other.as_mut().unwrap();
            if view == "zoom" {
                let g = &s.guns[0];
                o.flight.pos = s.flight.attitude * (g.base * Vec3::NEG_Z) * 150.;
                s.take_gun(0);
            } else {
                o.flight.pos = Vec3::new(6., 3., -150.);
                s.pos = s.ship.pods[0].mount.seat;
                s.mode = Mode::Console(Role::Bridge);
            }
            s.set_lock(Some(nominal::track::Target::Ship(1)));
            s.step(Default::default());
            s.zoom = if view == "zoom" { 8. } else { 4. };
            for _ in 0..60 {
                s.step(Default::default());
            }
        }
        // The desk seen from behind, the guns from outside, and a loading port.
        "guns" => {
            let is = |p: &nominal::ship::Pod| p.system == System::WeaponsStation;
            let i = s.ship.pods.iter().position(is).expect("a station");
            let m = s.ship.pods[i].mount;
            s.pos = m.seat + m.facing * Vec3::new(9., 5., 22.);
            s.head = m.facing * glam::Quat::from_rotation_y(0.25);
        }
        "turrets" | "port" => {
            let wide = view == "turrets";
            let g = s
                .guns
                .iter()
                .position(|g| g.outside && (wide || !g.automatic()));
            let g = &s.guns[g.expect("a weapon outside")];
            let p = &s.ship.pods[g.pod];
            let to = if wide {
                s.pos = g.pivot + Vec3::new(50., 45., -95.);
                g.pivot
            } else {
                let (a, b) = p.mount.port.expect("a port");
                let at = (a + b + 1).as_vec3() * 0.5;
                s.pos = at - p.normal.as_vec3() * 30. + Vec3::new(6., 0., 9.);
                at
            };
            let way = (to - s.pos).normalize();
            s.head = nominal::camera::level(way);
        }
        // Equipment inside rooms, from across the room.
        // Somebody in a bad way, for the figure at the top left.
        "hurt" => {
            use nominal::body::Part;
            let h = &mut s.crew.health;
            h.parts[Part::Head as usize] = 0.8;
            h.parts[Part::Torso as usize] = 0.55;
            h.parts[Part::LeftArm as usize] = 0.2;
            h.parts[Part::RightLeg as usize] = 0.;
            h.bleed = 0.01;
        }
        "in-reactor" | "in-life" | "in-guns" | "in-drones" | "in-arm"
        | "in-tank" | "in-lockers" => {
            let kind = match view {
                "in-reactor" => System::Reactor,
                "in-life" => System::LifeSupport,
                "in-guns" => System::WeaponsStation,
                "in-drones" => System::DroneStation,
                "in-arm" => System::ArmStation,
                "in-tank" => System::Tank,
                _ => System::None,
            };
            let fits = |p: &&nominal::ship::Pod| {
                let locker = kind != System::None || p.mount.racks[0].is_some();
                p.system == kind && p.inside && locker
            };
            let p = s.ship.pods.iter().find(fits).expect("equipment like that");
            let c = s.ship.pods[p.host.unwrap()].center + 0.5;
            let to = p.center;
            s.pos = c + (c - to).with_y(0.).normalize_or(Vec3::X) * 15. + Vec3::Y * 5.;
            s.velocity = Vec3::ZERO;
            s.head = nominal::camera::level((to - s.pos).normalize());
            for _ in 0..30 {
                s.step(Default::default());
            }
        }
        "power" => near(s, Role::Distribution),
        // With thrusters shot off and the main breaker open.
        "power-hurt" => {
            near(s, Role::Distribution);
            for p in s.ship.pods.iter_mut().filter(|p| p.system == System::Rcs) {
                p.wrecked = true;
                p.terminal = false;
            }
            s.ship.tripped = true;
            for _ in 0..3 {
                s.step(Default::default());
            }
        }
        "engine" => near(s, Role::Engine),
        "rail" => {
            s.take_gun(0);
        }
        // Looking at the raider from the bridge or from just outside its airlock,
        // or halfway through a torpedo run.
        "raider" | "raider-door" | "tv" | "blast" | "wreck" | "torpedo" => {
            let mut next = Sim::from_design(&design).with_raider();
            std::mem::swap(s, &mut next);
            let o = s.other.as_ref().unwrap().flight.pos;
            if matches!(view, "raider" | "raider-door") {
                if view == "raider-door" {
                    s.flight.pos = o + Vec3::new(-6., 14., 32.);
                    s.pos = s.flight.pivot + Vec3::new(0., -100., -320.);
                } else {
                    s.pos = s.ship.pods[0].mount.seat;
                    s.mode = Mode::Console(Role::Bridge);
                }
                let to = s.local(o) - s.pos;
                s.head = glam::Quat::from_rotation_arc(Vec3::NEG_Z, to.normalize());
            } else {
                let tube = s.guns.iter().position(|g| g.tube()).expect("a tube");
                if matches!(view, "blast" | "wreck") {
                    // Let this one through.
                    let o = s.other.as_mut().unwrap();
                    for c in &mut o.ship.circuits {
                        c.requested &= c.device != Device::PointDefense;
                    }
                }
                s.take_gun(tube);
                s.fire();
                let steps = match view {
                    "tv" => 100,
                    "torpedo" => 40,
                    _ => 600,
                };
                for _ in 0..steps {
                    let turn = match s.guiding() {
                        Some(t) => {
                            let to = t.aim.inverse() * (o - t.pos);
                            [to.x.atan2(-to.z) * 0.1, -to.y.atan2(-to.z) * 0.1]
                        }
                        None => [0.; 2],
                    };
                    s.step(nominal::flight::Input {
                        turn,
                        ..Default::default()
                    });
                    if view == "blast" && s.ordnance.frags.len() > 20 {
                        break;
                    }
                }
                if view == "torpedo" {
                    s.cut_link();
                }
                diagnostics::note(&format!(
                    "{}, {} fragments",
                    s.message,
                    s.ordnance.frags.len()
                ));
                if view != "tv" {
                    let from = o + if view == "wreck" {
                        Vec3::new(-6., 4., 12.)
                    } else {
                        Vec3::new(-22., 12., 26.)
                    };
                    let at = if view == "torpedo" {
                        s.global(s.pos) + Vec3::new(-6., 3., -8.)
                    } else {
                        from
                    };
                    let to = if view == "torpedo" {
                        s.ordnance.torpedoes[0].pos
                    } else {
                        s.other.as_ref().unwrap().flight.pos
                    };
                    s.mode = Mode::Suit;
                    s.pos = s.local(at);
                    let d = (s.local(to) - s.pos).normalize();
                    s.head = glam::Quat::from_rotation_arc(Vec3::NEG_Z, d);
                }
            }
        }
        // Each gun at work on the raider, and point defense against a torpedo.
        "slug" | "chain" | "beam" | "guard" | "auto" | "artillery" | "pulse" | "burst" | "frag" => {
            let mut next = Sim::from_design(&design).with_raider();
            std::mem::swap(s, &mut next);
            let kind = match view {
                "slug" => System::Railgun,
                "chain" => System::Chaingun,
                "beam" => System::Beam,
                "auto" => System::Autocannon,
                "artillery" => System::Artillery,
                "pulse" => System::Pulse,
                "burst" => System::Burstrail,
                "frag" => System::Fragcannon,
                _ => System::Torpedo,
            };
            let k = s
                .guns
                .iter()
                .position(|g| g.kind == kind)
                .expect("that gun");
            let out = s.guns[k].base * Vec3::NEG_Z;
            let o = &mut s.other.as_mut().unwrap();
            let far = if view == "guard" { 80. } else { 24. };
            let there = out * far - Vec3::Y * if view == "guard" { 12. } else { 0. };
            o.flight.pos = there;
            s.take_gun(k);
            if !s.guns[k].automatic() {
                s.fire();
            }
            let ticks = match view {
                "slug" => 1,
                "burst" | "frag" => 6,
                "artillery" => 12,
                _ => 90,
            };
            for _ in 0..ticks {
                s.step(nominal::flight::Input {
                    trigger: true,
                    ..Default::default()
                });
                if view == "guard" && s.ordnance.shots.len() > 3 {
                    s.cut_link();
                    s.mode = Mode::Suit;
                    let t = s.ordnance.torpedoes[0].pos;
                    s.pos = s.local(there + Vec3::new(-9., 5., 14.));
                    let to = s.local(t.lerp(there, 0.6)) - s.pos;
                    s.head = glam::Quat::from_rotation_arc(Vec3::NEG_Z, to.normalize());
                    break;
                }
            }
        }
        // Standing in the first room of a ship spinning end over end.
        "spin" => {
            s.pos = s.ship.pods[0].center + 0.5;
            let arm = s.pos.distance(s.flight.pivot) * 0.05;
            s.flight.omega = Vec3::X * (9.81 * 0.8 / arm).sqrt();
            for n in 0..150 {
                let turn = [0., if n >= 90 { -1.3 / 60. } else { 0. }];
                s.step(nominal::flight::Input {
                    turn,
                    ..Default::default()
                });
            }
        }
        // Reaching into the first store with something in hand.
        "carry" => {
            let i = s.items.iter().position(|i| i.slot.is_some()).unwrap();
            let slot = s.slots[s.items[i].slot.take().unwrap()];
            let room = s.ship.tile_pod(slot.pos).expect("indoor storage");
            s.pos = s.ship.pods[room].center + Vec3::new(0.5, 4., 0.5);
            s.head = glam::Quat::from_rotation_arc(Vec3::NEG_Z, (slot.pos - s.pos).normalize());
            s.carry = Some(i);
            for _ in 0..60 {
                s.step(Default::default());
            }
        }
        // Air on its way out through the roof, from outside and from the room below, and
        // out of an airlock that was thrown open.
        "jet" | "jet-in" | "jet-lock" => {
            s.crew.suited = true;
            for h in &mut s.hatches {
                h.closing = true;
            }
            for _ in 0..100 {
                s.step(Default::default());
            }
            let c = s.ship.pods[0].center + 0.5;
            let door = s.hatches.iter().position(|h| h.outer).filter(|_| view == "jet-lock");
            let (at, out) = match door {
                Some(k) => {
                    s.hatches[k].closing = false;
                    let at = s.hatches[k].center.as_vec3() + 0.5;
                    let far = |p: &&nominal::ship::Pod| p.center.distance_squared(at);
                    let room = s.ship.pods.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
                    (at, (at - room.expect("a room").center).normalize())
                }
                None => {
                    let at = c + Vec3::new(9., 20., 9.);
                    s.hull.cut(at, at + Vec3::Y * 30., 6.);
                    s.fracture();
                    (at + Vec3::Y * 4., Vec3::Y)
                }
            };
            let side = out.any_orthonormal_vector();
            let (eye, to) = match view {
                "jet-in" => (c + Vec3::new(0., -8., -12.), at),
                _ => (at + side * 130. + out * 45., at + out * 25.),
            };
            for _ in 0..if door.is_some() { 14 } else { 120 } {
                s.pos = eye;
                s.velocity = Vec3::ZERO;
                s.step(Default::default());
            }
            s.pos = eye;
            s.head = nominal::camera::level((to - eye).normalize());
        }
        // Three leaks beside the helm, and one of them again from the next room.
        "leak" | "leak-behind" => {
            let c = s.ship.pods[0].center + 0.5;
            for (y, z, r) in [(2., 8., 7.), (8., -9., 3.), (-9., -12., 1.5)] {
                let from = c + Vec3::new(10., y, z);
                s.hull.cut(from, from + Vec3::X * 24., r);
            }
            s.fracture();
            s.step(Default::default());
            s.pos = c + Vec3::new(-14., 4., 6.);
            if view == "leak-behind" {
                s.pos = s.ship.pods[1].center + 0.5;
            }
            let to = (c + Vec3::new(26., 0., 0.) - s.pos).normalize();
            s.head = glam::Quat::from_rotation_y((-to.x).atan2(-to.z))
                * glam::Quat::from_rotation_x(to.y.asin());
        }
        "locker-room" => {
            let pods = &s.ship.pods;
            let p = pods.iter().find(|p| p.mount.racks[1].is_some());
            let p = p.expect("no locker room");
            let (a, b) = (p.mount.racks[0].unwrap().middle(), p.mount.racks[1].unwrap().middle());
            let along = (b - a).normalize();
            s.pos = p.center + 0.5 - along * 26. + (p.center - a).with_y(0.).normalize() * 4.;
            let d = (b - along * 6. - s.pos).normalize();
            s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z));
        }
        // In front of the nth rack of the ship. The last ones show somebody else's suit
        // there, and none.
        _ if view.starts_with("rack-") => {
            let n: usize = view.split('-').nth(1).and_then(|n| n.parse().ok()).expect("a number");
            let (pod, k, rack) = s.racks().nth(n).expect("a rack");
            s.pos = rack.eye + rack.turn * Vec3::new(5., 0., -25.);
            s.head = nominal::camera::level((rack.middle() - s.pos).normalize());
            if view.ends_with("bare") {
                s.ship.pods[pod].suits[k] = None;
                s.crew.suited = true;
            }
            if view.ends_with("pair") {
                // It and the next one, from the front.
                let next = s.racks().nth(n + 1).expect("another rack").2;
                let to = (rack.eye + next.eye) * 0.5 - Vec3::Y * 5.;
                s.pos = to + rack.turn * Vec3::new(0., 6., -30.);
                s.head = nominal::camera::level((to - s.pos).normalize());
            }
            if view.ends_with("own") {
                s.act(nominal::coop::Action::Wear(nominal::wardrobe::Look { fur: 4, eyes: 2, suit: 1, neck: 1, hat: 2, ..Default::default() }.bytes()));
                s.ship.pods[pod].suits[k] = Some(nominal::locker::Suit { color: 1, tank: 100., shape: 0 });
            }
            if view.ends_with("use") {
                let log = |s: &Sim, what| eprintln!("{what}: suited {} rack {:?} message {}", s.crew.suited, s.ship.pods[pod].suits[k], s.message);
                let click = |s: &mut Sim| {
                    s.act(nominal::coop::Action::Primary);
                    for _ in 0..330 {
                        let at = s.pos;
                        s.step(nominal::flight::Input { brake: true, ..Default::default() });
                        (s.pos, s.velocity) = (at, Vec3::ZERO);
                    }
                };
                s.act(nominal::coop::Action::Wear(nominal::wardrobe::Look { fur: 4, eyes: 2, suit: 2, ..Default::default() }.bytes()));
                click(s);
                log(s, "on");
                click(s);
                log(s, "off");
                click(s);
                log(s, "on again");
                let (other, n, _) = s.racks().find(|r| (r.0, r.1) != (pod, k)).unwrap();
                s.ship.pods[pod].suits[k] = Some(Default::default());
                s.ship.pods[other].suits[n] = None;
                click(s);
                log(s, "full, another free");
                for p in &mut s.ship.pods {
                    p.suits = p.mount.racks.map(|r| r.map(|_| Default::default()));
                }
                click(s);
                log(s, "full, none free");
                s.ship.pods[pod].suits[k] = None;
                click(s);
                log(s, "empty, nothing on");
            }
        }
        // Facing the suit locker on a bridge that has lost its air.
        "locker" => {
            for h in &mut s.hatches {
                h.closing = true;
            }
            let c = s.ship.pods[0].center + 0.5;
            s.hull.cut(c + Vec3::X * 10., c + Vec3::X * 34., 5.);
            s.fracture();
            let to = s.ship.pods[0].mount.racks[0].unwrap().middle();
            for _ in 0..1500 {
                s.pos = to + Vec3::new(24., 2., -6.);
                s.velocity = Vec3::ZERO;
                s.step(Default::default());
            }
            let d = (to - s.pos).normalize();
            s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z));
        }
        // At the pressure switch, half way through pumping out.
        "airlock" | "airlock-air" => {
            for h in &mut s.hatches {
                h.closing = true;
            }
            let pods = &s.ship.pods;
            let p = pods.iter().find(|p| p.mount.switch.is_some());
            let p = p.expect("no airlock");
            let (c, to) = (p.center + 0.5, p.mount.switch.unwrap().at);
            let d = to - c;
            let aim = |s: &mut Sim| {
                s.pos = c;
                s.velocity = Vec3::ZERO;
                let flat = glam::Quat::from_rotation_y((-d.x).atan2(-d.z));
                let rise = (d.y / d.x.hypot(d.z)).atan();
                s.head = flat * glam::Quat::from_rotation_x(rise);
            };
            s.crew.suited = true;
            for n in 0..240 {
                aim(s);
                if n == 60 && view == "airlock" {
                    s.click();
                }
                s.step(Default::default());
            }
            aim(s);
        }
        // In front of the valve panel, with trouble next door.
        "life" => {
            let k = s
                .ship
                .pods
                .iter()
                .position(|p| p.system == System::LifeSupport || p.plant().is_some());
            let k = k.expect("no life support");
            let p = s.ship.pods[k].mount.panel.unwrap();
            let to = p.corner + p.across * 16. + p.down * 12.;
            for h in &mut s.hatches {
                h.closing = true;
            }
            let c = s.ship.pods[0].center + 0.5;
            s.hull.cut(c + Vec3::X * 10., c + Vec3::X * 34., 5.);
            s.fracture();
            for _ in 0..500 {
                s.pos = to + p.normal() * 24.;
                s.velocity = Vec3::ZERO;
                s.step(Default::default());
            }
            let d = (to - s.pos).normalize();
            s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z));
        }
        // Air pipes of the second room from below, with the hatches open. The
        // other one has a break in it.
        "pipes" | "pipes-cut" => {
            for h in s.hatches.iter_mut().filter(|h| !h.outer) {
                h.closing = false;
            }
            for _ in 0..90 {
                s.step(Default::default());
            }
            let pod = &s.ship.pods[1];
            let c = pod.center + 0.5;
            if view == "pipes-cut" {
                let at = c + Vec3::new(10., 23., 0.);
                s.hull.cut(at, at + Vec3::Z, 4.);
                s.fracture();
            }
            s.pos = c + Vec3::new(8., -6., 20.);
            let d = (c + Vec3::new(0., 20., -20.) - s.pos).normalize();
            s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
                * glam::Quat::from_rotation_x(d.y.asin());
        }
        // A power port, copper being mended, and a room with the breaker tripped.
        "outlet" => {
            let mut pods = s.ship.pods.iter();
            let port = pods.find(|p| p.system == System::Socket);
            let port = port.expect("no power port");
            let to = port.center;
            s.pos = to + port.normal.as_vec3() * 36. + Vec3::new(0., 8., 12.);
            let to = to - Vec3::Y * 6.;
            let d = (to - s.pos).normalize();
            s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
                * glam::Quat::from_rotation_x(d.y.asin());
        }
        "wire" | "wire-cut" => {
            let c = s.ship.pods[1].center.floor() + 0.5;
            let at = c + Vec3::new(14., -22., 0.);
            s.hull.cut(at - Vec3::X * 5., at + Vec3::X * 5., 4.);
            s.fracture();
            s.tool = nominal::sim::Tool::Weld;
            s.belt[0] = Some(s.tool);
            s.back = Some(nominal::pack::Pack::plate());
            let place = c + Vec3::new(4., -2., 10.);
            let d = (at - place).normalize();
            let head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
                * glam::Quat::from_rotation_x(d.y.asin());
            for k in 0..150 {
                (s.pos, s.head, s.velocity) = (place, head, Vec3::ZERO);
                s.step(nominal::flight::Input {
                    trigger: view == "wire" && k > 0,
                    brake: true,
                    ..Default::default()
                });
            }
        }
        // Holding on to a wall, about to push off across the room.
        "push" => {
            let c = s.ship.pods[1].center + 0.5;
            s.pos = c - Vec3::X * 17.;
            s.head = glam::Quat::from_rotation_y(-1.9) * glam::Quat::from_rotation_x(-0.1);
            for _ in 0..20 {
                s.step(nominal::flight::Input {
                    brake: true,
                    ..Default::default()
                });
            }
            s.remaining = 0.;
        }
        // Emergency life support on a port, in a room with a leak and no plant.
        // A doorway to a room that is gone, before and after it is boarded up, and from outside.
        "seal-open" | "seal-half" | "seal" | "seal-out" => {
            s.step(nominal::flight::Input::default());
            let rooms = (0..s.hatches.len()).find_map(|h| {
                let b = s.beside(h);
                let holds = |p: &usize| s.cabin.as_ref().is_some_and(|c| c.air.holds(*p));
                (!s.hatches[h].outer && b.len() == 2 && b.iter().all(holds)).then_some((h, b))
            });
            let (h, b) = rooms.expect("no door between rooms");
            let lost = if b[0] == 0 { b[1] } else { b[0] };
            s.ship.pods[lost].doomed = true;
            s.fracture_now();
            s.fires.clear();
            s.debris.bodies.clear();
            s.items.retain(|i| i.slot.is_some());
            let at = s.hatches[h].center.as_vec3() + 0.5;
            let mut way = Vec3::ZERO;
            let axis = s.hatches[h].axis;
            way[axis] = (s.ship.pods[lost].center - at)[axis].signum();
            let aside = if axis == 1 { Vec3::X } else { Vec3::Y.cross(way) };
            let look = |from: Vec3| {
                let d = (at - from).normalize();
                glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
                    * glam::Quat::from_rotation_x(d.y.asin())
            };
            s.crew.suited = true;
            s.crew.health = Default::default();
            // Beside the frame, with a hand on it.
            let mut spots = (14..40).flat_map(|k| (8..30).map(move |j| (k as f32, j as f32)));
            let near = |(k, j): (f32, f32)| {
                let p = at - way * k + aside * j;
                (s.hull.solid_at(p, 13.) && !s.hull.solid_at(p, 8.)).then_some(p)
            };
            s.pos = spots.find_map(near).expect("something to hold on to");
            s.velocity = Vec3::ZERO;
            s.head = look(s.pos);
            let kind = nominal::modules::item("DOOR_SEAL").unwrap();
            s.back = Some(nominal::pack::Pack { kind, left: 0 });
            if view != "seal-open" {
                s.act(nominal::coop::Action::Draw(4));
            }
            let ticks = if view == "seal-half" { 65 } else { 150 };
            for _ in 0..ticks {
                s.step(nominal::flight::Input { brake: true, ..Default::default() });
            }
            s.items.retain(|i| i.slot.is_some());
            s.pos = at - way * 46. + aside * 8.;
            s.head = look(s.pos);
            if view == "seal-out" {
                s.pos = at + way * 75. + aside * 25. + Vec3::Y * 15.;
                s.head = look(s.pos);
            }
        }
        // The depot and its pages, with something of everything about.
        "stores" | "stores-ammo" | "stores-tools" | "stores-metals" => {
            use nominal::depot::Page;
            s.step(Default::default());
            s.depot.page = match view {
                "stores-ammo" => Page::Ammo,
                "stores-tools" => Page::Tools,
                "stores-metals" => Page::Metals,
                _ => Page::Supplies,
            };
            for (n, metal) in [0, 0, 2, 1].into_iter().enumerate() {
                let worth = nominal::salvage::Worth::pure(metal);
                let Some(cube) = nominal::press::cube(worth, Vec3::ZERO) else { continue };
                let pen = s.piles.iter().position(|p| !p.outlet());
                if let Some((k, i)) = pen.and_then(|k| Some((k, s.piles[k].next(n)?))) {
                    s.place_item(k, i, cube);
                }
            }
            let mut pods = s.ship.pods.iter();
            let q = pods.find(|p| p.system == System::Depot).expect("no depot").mount.panel.expect("a panel");
            let at = q.corner + q.across * 16.5 + q.down * 15.;
            s.pos = at + q.normal() * 27. + q.across * 3. - q.down;
            s.head = nominal::camera::level((at - s.pos).normalize());
            s.velocity = Vec3::ZERO;
        }
        // The same spot with a helmet and without.
        "visor" | "visor-off" => {
            s.crew.suited = view == "visor";
            s.pos = s.ship.pods[0].center + Vec3::new(0.5, 2.5, 14.5);
        }
        // Things on the belt, in the pockets and in hand, and what lies about.
        "carry-pockets" | "carry-swap" | "carry-drop" => {
            use nominal::{coop::Action, sim::Tool};
            let kind = |id: &str| nominal::modules::item(id).expect("an item");
            let c = s.ship.pods[0].center + 0.5;
            s.pos = c + Vec3::new(0., 2., 14.);
            s.belt = [Some(Tool::Weld), Some(Tool::Pistol)];
            s.arms.take_full(Tool::Pistol);
            s.back = Some(nominal::pack::Pack::plate());
            s.pockets[0] = Some(nominal::items::Item::new(kind("MEDKIT"), c));
            let ahead = s.basis()[0];
            let put = |s: &mut Sim, id: &str| {
                s.items.push(nominal::items::Item::new(kind(id), s.pos + ahead * 30.));
                s.items.len() - 1
            };
            match view {
                "carry-pockets" => s.carry = Some(put(s, "ROUNDS")),
                "carry-swap" => {
                    put(s, "CUTTER");
                }
                _ => {
                    s.tool = Tool::Pistol;
                    s.act(Action::Spin);
                    s.act(Action::Draw(2));
                    s.act(Action::Spin);
                    s.act(Action::Spin);
                }
            }
            for _ in 0..40 {
                s.step(nominal::flight::Input { brake: true, ..Default::default() });
            }
        }
        // The station of the repair bots, and those at work on a holed room.
        "bots" | "bots-haul" | "bots-foam" | "bots-weld" => {
            use nominal::bots::Task;
            s.step(Default::default());
            let home = s.bots.all.first().expect("no repair station").home;
            let look = |from: Vec3, to: Vec3| nominal::camera::level((to - from).normalize());
            s.crew.suited = true;
            if view == "bots" {
                let q = s.ship.pods[home].mount.panel.expect("a panel");
                let at = q.corner + q.across * 16.5 + q.down * 20.;
                s.pos = at + q.normal() * 27. + q.across * 7. - q.down * 2.;
                s.head = look(s.pos, at);
            } else {
                let holds = |p: &usize| s.cabin.as_ref().is_some_and(|c| c.air.holds(*p));
                let room = (1..s.ship.pods.len()).filter(holds).nth(1).expect("a room");
                let c = s.ship.pods[room].center;
                let from = c + Vec3::new(0.5, 8., 12.);
                for d in [Vec3::X, Vec3::NEG_X, Vec3::Y] {
                    s.hull.cut(from, from + d * 40., 3.);
                }
                s.fracture();
                let ready = |b: &nominal::bots::Bot| match view {
                    "bots-haul" => b.has(false) && matches!(b.task, Task::Wait | Task::Weld(_)) && b.chips.is_empty(),
                    "bots-foam" => matches!(b.task, Task::Seal(_)) && b.percent().is_some_and(|p| p < 100),
                    _ => b.chips.len() > 6 && b.arc.is_some(),
                };
                // Wherever there is a clear view of one, and of its work from the side.
                let find = |s: &Sim| {
                    let b = s.bots.all.iter().find(|b| ready(b))?;
                    let at = b.pos;
                    let work = b.arc.map_or(at, |a| a + (at - a).normalize() * 2.5);
                    let around = [24., 20., 28., 36., 48.].into_iter().flat_map(|r| {
                        (0..24).flat_map(move |k| [4., 12., -6.].map(|y| (r, k as f32 * 0.262, y)))
                    });
                    let mut spots = around.map(|(r, a, y)| at + Vec3::new(a.sin() * r, y, a.cos() * r));
                    let spot = spots.find(|p| {
                        let open = |to: Vec3| s.hull.pick_within(*p, (to - *p).normalize(), to.distance(*p)).is_none();
                        let side = at == work || (work - *p).angle_between(at - *p) > 0.2;
                        !s.hull.solid_at(*p, 5.) && open(at) && open(work) && side
                    })?;
                    Some((spot, (at + work) * 0.5))
                };
                let mut found = None;
                for _ in 0..60 * 90 {
                    s.velocity = Vec3::ZERO;
                    s.step(nominal::flight::Input { brake: true, ..Default::default() });
                    found = find(s);
                    if found.is_some() {
                        break;
                    }
                }
                let (from, at) = found.expect("a bot at work");
                s.pos = from;
                s.head = look(from, at);
            }
            s.velocity = Vec3::ZERO;
        }
        "breather" | "breather-worn" => {
            let ports = s.ship.pods.iter();
            let port = ports.clone().position(|p| p.system == System::Socket);
            let port = port.expect("no power port");
            let p = &s.ship.pods[port];
            let (to, out) = (p.center, p.normal.as_vec3());
            s.pos = to + out * 34. + Vec3::new(0., 5., 9.);
            let d = (to - s.pos).normalize();
            s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
                * glam::Quat::from_rotation_x(d.y.asin());
            let kind = nominal::modules::item("BREATHER").unwrap();
            if view == "breather" {
                s.fit_unit(port, kind, 512.);
            } else {
                s.back = Some(nominal::pack::Pack { kind, left: 512 });
            }
            let c = s.ship.pods[1].center + 0.5;
            let from = c + Vec3::new(-15., 8., 12.);
            s.hull.cut(from, from - Vec3::X * 25., 1.5);
            s.fracture();
            for _ in 0..240 {
                s.step(nominal::flight::Input {
                    brake: true,
                    ..Default::default()
                });
            }
        }
        "alert" | "alert-off" => {
            s.ship.tripped = true;
            s.pos = s.ship.pods[1].center + Vec3::new(6., -6., 18.);
            s.head = glam::Quat::from_rotation_y(0.35) * glam::Quat::from_rotation_x(0.35);
            for _ in 0..200 {
                let on = !s.flashing().is_empty();
                if on == (view == "alert") && s.timer > 1. {
                    break;
                }
                s.step(Default::default());
                s.velocity = Vec3::ZERO;
            }
        }
        // The large reactor, from the front and from a corner behind it.
        "reactor" | "reactor-side" => {
            let mut pods = s.ship.pods.iter();
            let big = pods.find(|p| p.spec.name == "LARGE REACTOR");
            let c = big.expect("a large reactor").center;
            let (at, to) = match view {
                "reactor" => (Vec3::new(20., 6., -50.), Vec3::new(2., -1., 0.)),
                _ => (Vec3::new(46., 8., 46.), Vec3::new(0., -1., 0.)),
            };
            s.pos = c + at;
            let d = (to - at).normalize();
            s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
                * glam::Quat::from_rotation_x(d.y.asin());
        }
        // Cabin lights: as usual, while a gun draws its power, and in a flicker.
        "lights" | "lights-gun" | "lights-flicker" => {
            s.pos = s.ship.pods[1].center + Vec3::new(6., -6., 18.);
            s.head = glam::Quat::from_rotation_y(0.35) * glam::Quat::from_rotation_x(0.1);
            if view == "lights-gun" {
                let g = s.guns.first_mut().expect("no gun");
                g.pulse = 10.;
                let (gun, pod) = (g.device(), g.pod);
                let id = s.ship.pods[pod].spec.id;
                let draw = s.ship.pods[pod].stats.get(nominal::modules::Stat::Shot);
                s.ship.set_load(gun, id, draw);
            } else if view == "lights-flicker" {
                let id = s.ship.pods[0].spec.id;
                s.ship.set_load(Device::Light(id), id, 0.);
                s.ship.solve(0.);
                let rest = s.ship.limit() * 0.999 - s.ship.load;
                s.ship.set_load(Device::Light(id), id, rest);
            }
            for n in 0..600 {
                s.step(Default::default());
                s.velocity = Vec3::ZERO;
                if n > 20 && (view != "lights-flicker" || s.ship.brightness(s.timer) < 0.5) {
                    break;
                }
            }
            println!(
                "load {:.1} of {:.1}, brightness {:.2}, tripped {}",
                s.ship.load,
                s.ship.limit(),
                s.ship.brightness(s.timer),
                s.ship.tripped
            );
        }
        // Partway through rebuilding a foamed hole beside the helm.
        "weld" => {
            custom_view(game, design, "foam", part, near);
            let s = &mut game.sim;
            s.tool = nominal::sim::Tool::Weld;
            s.back = Some(nominal::pack::Pack::plate());
            for _ in 0..500 {
                s.step(nominal::flight::Input {
                    trigger: true,
                    brake: true,
                    ..Default::default()
                });
            }
        }
        // Closing a hole without any foam in it.
        "weld-seam" => {
            let c = s.ship.pods[0].center + 0.5;
            s.pos = c + Vec3::new(-2., 2., 8.);
            s.tool = nominal::sim::Tool::Weld;
            s.back = Some(nominal::pack::Pack::plate());
            s.crew.suited = true;
            let at = s.hull.pick(s.pos, Vec3::NEG_X).expect("a wall");
            s.pos = at + Vec3::new(24., 3., 5.);
            s.hull.cut(at + Vec3::X * 4., at - Vec3::X * 5., 5.);
            s.fracture();
            s.head = nominal::camera::level((at - s.pos).normalize());
            for _ in 0..75 {
                let at = s.pos;
                s.step(nominal::flight::Input { trigger: true, brake: true, ..Default::default() });
                (s.pos, s.velocity) = (at, Vec3::ZERO);
            }
        }
        // Halfway through sealing a hole beside the helm.
        "foam" => {
            let c = s.ship.pods[0].center + 0.5;
            s.pos = c + Vec3::new(-12., 2., 8.);
            s.tool = nominal::sim::Tool::Foam;
            s.hull.cut(c + Vec3::X * 10., c + Vec3::X * 34., 8.);
            s.fracture();
            for t in 0..45 {
                let a = t as f32 * 0.08;
                let to = c + Vec3::new(26., a.cos() * 8., a.sin() * 8.) - s.pos;
                s.head = glam::Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)
                    * glam::Quat::from_rotation_arc(
                        Vec3::NEG_Z,
                        glam::Quat::from_rotation_y(std::f32::consts::FRAC_PI_2) * to.normalize(),
                    );
                s.step(nominal::flight::Input {
                    trigger: true,
                    brake: true,
                    ..Default::default()
                });
            }
        }
        // In front of a canister on a shelf with a sprayer that is short.
        "canister" | "canister-hands" | "canister-done" => {
            let i = s.items.iter().position(|i| i.spec().foam && i.slot.is_some()).expect("foam");
            let slot = s.slots[s.items[i].slot.unwrap()];
            let ways = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
            let far = |d: &Vec3| s.hull.pick_within(slot.pos + *d * 6., *d, 40.).map_or(40., |p| p.distance(slot.pos));
            let way = ways.into_iter().max_by(|a, b| far(a).total_cmp(&far(b))).unwrap();
            s.pos = slot.pos + way * 22. + Vec3::Y * 4.;
            s.head = nominal::camera::level((s.items[i].pos - s.pos).normalize());
            s.belt[0] = Some(nominal::sim::Tool::Foam);
            s.foam.left = 90;
            if view != "canister-hands" {
                s.tool = nominal::sim::Tool::Foam;
            }
            if view == "canister-done" {
                s.act(nominal::coop::Action::Secondary);
                eprintln!("sprayer {} canister {:?} tool {:?}", s.foam.left, s.items[i].fill, s.tool);
                s.foam.left = 0;
                s.act(nominal::coop::Action::Secondary);
                eprintln!("sprayer {} items {}", s.foam.left, s.items.len());
            }
        }
        // The armored bow, and the helm with a camera shot away.
        "bow" => {
            s.pos = s.ship.pods[0].center + Vec3::new(-90., 40., -210.);
            let d = (s.ship.pods[0].center - s.pos).normalize();
            s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
                * glam::Quat::from_rotation_x(d.y.asin());
        }
        // The plating, close by and in the sun.
        "plates" => {
            let mid = s.ship.pods.iter().map(|p| p.center).sum::<Vec3>() / s.ship.pods.len() as f32;
            let from = mid + Vec3::new(170., 105., 120.);
            let d = (mid + Vec3::new(20., 0., 10.) - from).normalize();
            s.pos = from;
            s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
                * glam::Quat::from_rotation_x(d.y.asin());
        }
        "no-signal" => {
            let c = s.ship.pods[s.cameras()[0]].center;
            s.hull.cut(c, c, 12.);
            s.fracture();
            s.pos = s.ship.pods[0].mount.seat;
            s.mode = Mode::Console(Role::Bridge);
        }
        "hull" | "split" | "hot" => {
            if view == "hot" {
                s.coolant = 115.;
                // Turned away from the sun, so the lamps show.
                s.flight.attitude = glam::Quat::from_rotation_z(2.6);
            }
            if view == "split" {
                let cut = s.ship.seams[s.ship.seams.len() / 2].cut;
                s.hull.rect(cut.0.into(), cut.1.into(), 0);
                s.fracture();
                for _ in 0..240 {
                    s.step(Default::default());
                }
            }
            s.pos = s.flight.pivot + Vec3::new(260., 150., 300.);
            s.head = glam::Quat::from_rotation_y(0.71) * glam::Quat::from_rotation_x(-0.36);
        }
        // Outside next to the numbered gun, just as it fires.
        _ if view.starts_with("mount-") => {
            let k: usize = view[6..].parse().expect("the number of a gun");
            s.take_gun(k);
            s.guns[k].swing([0., -0.12]);
            s.fire();
            for _ in 0..2 {
                s.step(nominal::flight::Input::default());
            }
            let g = &s.guns[k];
            let (base, at) = (g.base, g.pivot + g.ahead() * 24.);
            s.mode = Mode::Suit;
            s.pos = g.pivot + base * Vec3::new(58., 34., -62.);
            s.head = nominal::camera::level((at - s.pos).normalize());
        }
        // Stand in the numbered part, looking forward or aft.
        _ => {
            let (n, aft) = match view.strip_suffix("-aft") {
                Some(n) => (n, true),
                None => (view, false),
            };
            let n: usize = n.parse().expect("unknown view");
            let tile = design.parts[n].at + design.offset();
            s.pos = (tile * 64).as_vec3() + 32.5 + Vec3::Z * if aft { -12. } else { 12. };
            if aft {
                s.head = glam::Quat::from_rotation_y(std::f32::consts::PI);
            }
        }
    }
}
fn main() {
    fx::check();
    sounds::check();
    placeholder::check();
    let a: Vec<String> = std::env::args().collect();
    // --style classic goes back to the plain look before the main one.
    if let Some(i) = a.iter().position(|s| s == "--style") {
        let name = a.get(i + 1).map_or("", String::as_str);
        assert!(nominal::dress::choose(name), "no style called {name:?}");
    }
    // Tools for whoever makes encounters.
    match a.get(1).map(String::as_str) {
        Some("--scenarios") => std::process::exit(!workshop::list() as i32),
        // How many ships, and how many pieces are adrift before any of them blows up.
        Some("--stress") => {
            let arg = |i: usize, d| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
            return nominal::stress::run(arg(2, nominal::encounter::SHIPS), arg(3, 0));
        }
        Some("--ships") => std::process::exit(!workshop::ships() as i32),
        Some("--workshop") => match workshop::serve() {
            Ok(()) => return,
            Err(why) => quit(&why),
        },
        // A page to put recordings on.
        Some("--sounds") => match soundpage::serve() {
            Ok(()) => return,
            Err(why) => quit(&why),
        },
        _ => {}
    }
    let picture = matches!(a.get(1).map(String::as_str), Some("--replay" | "--render"));
    diagnostics::start(!picture);
    let arg = |i: usize, d: u32| a.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    if a.get(1).map(String::as_str) == Some("--replay") {
        replay::run(
            a.get(2).expect("supply frames directory"),
            arg(3, 800).clamp(320, 1920),
        );
        return;
    }
    if a.get(1).map(String::as_str) == Some("--render") {
        // --ship takes a design file or the number of a built-in example.
        let design = a.iter().position(|s| s == "--ship").map(|i| {
            let name = a.get(i + 1).expect("--ship needs a file or example number");
            let text = match name.parse::<usize>() {
                Ok(n) => nominal::parts::HULLS[n].1.to_owned(),
                Err(_) => std::fs::read_to_string(name).expect("cannot read ship"),
            };
            nominal::parts::Design::read(&text).expect("not a valid ship")
        });
        let sim = design.as_ref().map_or_else(Sim::default, Sim::from_design);
        // --window sets how wide the picture is. The world is stretched to it, as in a
        // window, and everything over it is not.
        let wide = arg(3, 960).clamp(160, 3840);
        let sheet = a.iter().position(|s| s == "--window");
        let sheet = sheet.map_or(wide, |i| arg(i + 1, wide).clamp(160, 3840));
        let mut app = setup(None, Some(wide), sheet, sim);
        {
            let mut game = app.world_mut().resource_mut::<Game>();
            game.overlay = !a.iter().any(|s| s == "--clean");
            let view = a.get(5).map(String::as_str);
            let near = |s: &mut Sim, role| {
                let pod = s.ship.pods.iter().find(|p| p.spec.role == role);
                let p = pod.and_then(|p| p.mount.panel).expect("no such station");
                let to = p.corner + p.across * 16. + p.down * 10.;
                s.pos = to + p.normal() * 27. - p.down * 4.;
                let d = (to - s.pos).normalize();
                s.head = glam::Quat::from_rotation_y((-d.x).atan2(-d.z))
                    * glam::Quat::from_rotation_x(d.y.asin());
            };
            if let (Some(d), Some(view)) = (design, view) {
                // --part picks what the yard view is about to place.
                let part = a.iter().position(|s| s == "--part");
                let part = part.and_then(|i| a.get(i + 1)).map(String::as_str);
                custom_view(&mut game, d, view, part, &near);
            }
            let s = &mut game.sim;
            // The same from behind, or from a free camera at a place seen from there.
            if a.iter().any(|s| s == "--behind") {
                s.toggle_onlook();
                s.follow(None);
            }
            if let Some(i) = a.iter().position(|s| s == "--free") {
                let off = a.get(i + 1).expect("--free needs right,up,back in cells");
                let off: Vec<f32> = off.split(',').map(|n| n.parse().expect("a number")).collect();
                let eye = s.pos + s.head * Vec3::from_slice(&off);
                s.place_free(eye, nominal::camera::level((s.pos - eye).normalize()));
            }
            match view.filter(|_| s.design.is_none()) {
                Some("helm") => {
                    s.pos = Vec3::new(96., 66., 54.);
                    s.mode = Mode::Console(Role::Bridge)
                }
                Some("power") => {
                    s.pos = Vec3::new(104., 64., 150.);
                    s.head = glam::Quat::from_rotation_y(1.57);
                }
                Some("rail") | Some("shot") => {
                    s.pos = nominal::gunnery::SEAT;
                    s.head = s.guns[0].orientation();
                    s.mode = Mode::Console(Role::Weapons);
                    if view == Some("shot") {
                        s.fire()
                    }
                }
                Some("branch") => {
                    s.pos = Vec3::new(96., 64., 150.);
                    s.head = glam::Quat::from_rotation_y(-1.5708);
                }
                Some("split") => {
                    s.hull.rect([150, 0, 0], [155, 127, 319], 0);
                    s.fracture();
                    for _ in 0..300 {
                        s.step(Default::default())
                    }
                    s.pos = Vec3::new(156., 179., -88.);
                    s.head = glam::Quat::from_rotation_arc(
                        Vec3::NEG_Z,
                        (Vec3::new(145., 64., 160.) - s.pos).normalize(),
                    );
                }
                Some("stern") => {
                    s.pos = Vec3::new(96., 64., 232.);
                    s.head = glam::Quat::from_rotation_y(3.1415927)
                }
                Some("hull") => {
                    s.pos = Vec3::new(311., 175., -86.);
                    s.head = glam::Quat::from_rotation_arc(
                        Vec3::NEG_Z,
                        (nominal::sim::MID - s.pos).normalize(),
                    )
                }
                Some("cut") | Some("cabin") => {
                    s.pos = Vec3::new(96., 65., 192.);
                    if view == Some("cut") {
                        s.hull.breach();
                        s.ship.inspect(&s.hull);
                    }
                }
                Some("help") => s.help = true,
                _ => {}
            }
            s.remaining = 0.;
            if a.iter().any(|x| x == "--dark") {
                for c in &mut s.ship.circuits {
                    if matches!(c.device, Device::Light(_)) {
                        c.requested = false
                    }
                }
            }
            s.ship.solve(0.);
        }
        let timed = a.iter().any(|x| x == "--time");
        app.world_mut().resource_mut::<Gpu>().reuse = timed;
        for _ in 0..arg(4, 12).clamp(1, 512) {
            app.update();
        }
        // How long the GPU takes for a picture while the view moves.
        if timed {
            let mut all: Vec<f32> = (0..40)
                .map(|k| {
                    let turn = glam::Quat::from_rotation_y(if k % 2 == 0 { 0.001 } else { -0.001 });
                    let s = &mut app.world_mut().resource_mut::<Game>().sim;
                    s.head = (s.head * turn).normalize();
                    let begun = std::time::Instant::now();
                    app.update();
                    app.world().resource::<Gpu>().wait();
                    begun.elapsed().as_secs_f32() * 1e3
                })
                .collect();
            all.sort_by(f32::total_cmp);
            let gpu = &app.world().resource::<Gpu>().pace;
            let parts: Vec<String> = pace::PASSES.iter().zip(gpu.spent).map(|(n, ms)| format!("{n} {ms:.1}")).collect();
            println!("{:.1} ms for most pictures, {:.1} ms for the slowest. GPU: {:.1} ms, {}", all[20], all[38], gpu.spent.iter().sum::<f32>(), parts.join(", "));
        }
        app.world().resource::<Gpu>().save(&a[2]);
        return;
    }
    let lobby = a.iter().skip(1).find_map(|s| match s.as_str() {
        "--host" => Some(None),
        "--join" => Some(Some(
            a.iter()
                .skip_while(|s| *s != "--join")
                .nth(1)
                .filter(|s| !s.starts_with("--"))
                .cloned()
                .unwrap_or_default(),
        )),
        _ => None,
    });
    let ready = a.iter().any(|s| s == "--ready");
    let after = |k: &str| a.iter().skip_while(|s| *s != k).nth(1).cloned();
    let mut open = desktop::Open::Game;
    if a.iter().any(|s| s == "--scenario") {
        workshop::work();
        let name = after("--scenario").unwrap_or_default();
        let (id, stage) = match name.split_once('@') {
            Some((id, stage)) => (id.to_owned(), Some(stage.to_owned())),
            None => (name, None),
        };
        if let Err(why) = Sim::scenario(&nominal::quest::ship("tug").flatten().expect("the tug"), 1, &id, stage.as_deref(), false) {
            quit(&format!("{why}. --scenarios lists them and what is wrong with them."));
        }
        open = desktop::Open::Scenario(id, stage);
    }
    if a.iter().any(|s| s == "--yard") {
        let name = after("--yard").unwrap_or_default();
        let known = workshop::work();
        let Some(f) = known.filter(|_| nominal::quest::ship(&name).is_some()) else {
            quit("--yard needs the name of a file in ships/, inside the project");
        };
        open = desktop::Open::Yard(f.ships.join(format!("{name}.txt")));
    }
    if a.iter().any(|s| s == "--range") {
        let root = workshop::work().and_then(|f| f.ships.parent().map(Into::into));
        let setup = range_setup(&a).unwrap_or_else(|why| quit(&why));
        match Sim::begin_range(setup.clone(), root.clone()) {
            Err(why) => quit(&why),
            Ok((_, faults)) => faults.iter().for_each(|f| eprintln!("balance.toml: {f} makes no sense, so the game keeps its own number")),
        }
        open = desktop::Open::Range(setup, root);
    }
    desktop::launch(
        a.get(1).and_then(|w| w.parse().ok()).map(|w: u32| w.clamp(480, 2560)),
        lobby,
        ready,
        open,
    )
}
/// What to shoot with and at: --range WEAPON --target SHIP.
fn range_setup(a: &[String]) -> Result<nominal::range::Setup, String> {
    use nominal::range::{Arm, Setup};
    let after = |k: &str| {
        let next = a.iter().skip_while(|s| *s != k).nth(1);
        next.filter(|s| !s.starts_with("--")).map(String::as_str)
    };
    let all = Arm::all();
    let arm = match after("--range") {
        None => all[0],
        Some(name) => Arm::find(name).ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(|a| a.name()).collect();
            format!("there is no weapon \"{name}\". There are: {}", names.join(", "))
        })?,
    };
    Ok(Setup::new(arm, after("--target").unwrap_or("armed_raider")))
}
fn quit(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(2)
}
