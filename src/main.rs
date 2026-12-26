use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use glam::Vec3;
use nominal::{
    editor::{self, Editor},
    flight::{APERTURE, GATES},
    items::Offer,
    modules::{slot_half, System},
    ship::{Device, Role},
    sim::{Mode, Sim},
};
use std::sync::Arc;
use winit::window::Window;
mod desktop;
mod diagnostics;
mod hud;
mod renderer;
mod replay;
use renderer::Gpu;
#[derive(Resource)]
struct Game {
    sim: Sim,
    overlay: bool,
    /// Whether the visor points out leaks.
    leak_vision: bool,
    /// Present while the shipyard is open. `sim` then holds the preview.
    yard: Option<Editor>,
}
const BODIES: usize = 25 + 5 * nominal::fracture::LIMIT;
const PANELS: usize = 16;
const GUNS: usize = 4;
/// Rows of the View uniform in trace.wgsl.
const ROWS: usize = SYSTEMS + 1 + 3 * ITEMS + 2 * LAMPS;
/// Rows after the ones above: cfg, mid, num, seven of lights and two of frame.
const FIXED: usize = 12;
const SYSTEMS: usize = BODIES + FIXED + 3 * PANELS + 3 * GUNS;
const ITEMS: usize = 48;
const LAMPS: usize = 4;
/// Leaks the visor can mark at once, and rows of the buffer that lists them.
const LEAKS: usize = 8;
/// The last row is the welding arc.
const LEAK_ROWS: usize = 2 + 2 * LEAKS;
impl Game {
    /// Swap ships, queueing only the bricks that differ for upload.
    fn replace(&mut self, mut next: Sim) {
        next.hull.succeed(&self.sim.hull);
        self.sim = next;
    }
    /// Bring the preview and camera up to date with the editor.
    fn show_yard(&mut self) {
        let Some(e) = &mut self.yard else { return };
        e.glide();
        let next = std::mem::take(&mut e.stale).then(|| e.preview());
        let (pos, head) = e.pose();
        if let Some(next) = next {
            self.replace(next);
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
    fn leak_params(&self, time: f32) -> [[f32; 4]; LEAK_ROWS] {
        let mut a = [[0.; 4]; LEAK_ROWS];
        let s = &self.sim;
        a[0][1] = time;
        if let Some(p) = s.weld.arc.filter(|_| self.yard.is_none()) {
            a[LEAK_ROWS - 1] = p.extend(1.).into();
        }
        let aiming = s.mode == Mode::Console(Role::Weapons);
        if !self.leak_vision || !self.overlay || self.yard.is_some() || s.help || aiming {
            return a;
        }
        let marks = s.leaks();
        a[0] = [marks.len().min(LEAKS) as f32, time, 0., 0.];
        for (i, m) in marks.iter().take(LEAKS).enumerate() {
            a[1 + 2 * i] = m.at.extend(m.radius).into();
            a[2 + 2 * i] = [m.size as u8 as f32 / 3., m.clear as u8 as f32, 0., 0.];
        }
        a
    }
    fn yard_params(&self, a: &mut [[f32; 4]]) {
        let s = &self.sim;
        let live = s.ship.live(Device::Propulsion) as u8 as f32;
        let edit = self.yard.as_ref();
        a[0] = [
            s.design.is_some() as u8 as f32,
            if edit.is_some() { 5. } else { 1. },
            live,
            edit.and_then(Editor::clip).unwrap_or(0.),
        ];
        a[1] = s.flight.pivot.extend(0.).into();
        let frame = match edit {
            Some(e) => e.frame(),
            // Outline the place an item in hand would go.
            None => match s.offer() {
                Some(Offer::Stow(i)) => {
                    let half = slot_half(s.slots[i].size) as f32 + 0.5;
                    Some((s.slots[i].pos - half, s.slots[i].pos + half, true))
                }
                _ => None,
            },
        };
        let panels: Vec<_> = s.ship.pods.iter().filter_map(|p| p.mount.panel).collect();
        a[2] = [
            panels.len().min(PANELS) as f32,
            s.guns.len().min(GUNS) as f32,
            frame.map_or(0., |f| if f.2 { 1. } else { 2. }),
            0.,
        ];
        // Sixteen tiles to a float, which holds that many bits exactly.
        for (i, &pod) in s.ship.tiles.iter().enumerate() {
            if pod != u16::MAX && s.ship.live(Device::Light(pod)) {
                a[3 + i / 64][i / 16 % 4] += (1 << (i % 16)) as f32;
            }
        }
        if let Some((lo, hi, _)) = frame {
            a[10] = lo.extend(0.).into();
            a[11] = hi.extend(0.).into();
        }
        for (i, p) in panels.iter().take(PANELS).enumerate() {
            a[FIXED + 3 * i] = p.corner.extend(p.material as f32).into();
            a[FIXED + 1 + 3 * i] = p.across.extend(0.).into();
            a[FIXED + 2 + 3 * i] = p.down.extend(0.).into();
        }
        for (i, g) in s.guns.iter().take(GUNS).enumerate() {
            let j = FIXED + 3 * PANELS + 3 * i;
            let intact = s.ship.pods[g.pod].terminal as u8 as f32;
            a[j] = g.pivot.extend(intact).into();
            a[j + 1] = g.orientation().into();
            a[j + 2] = [g.pulse, 0., 0., 0.];
        }
        let a = &mut a[SYSTEMS - BODIES..];
        let mut near: Vec<_> = s.items.iter().collect();
        near.sort_by(|a, b| {
            let d = |i: &nominal::items::Item| i.pos.distance_squared(s.pos);
            d(a).total_cmp(&d(b))
        });
        // Foam in flight borrows places from the farthest items.
        let globs = s.foam.globs.len().min(ITEMS / 2);
        let room = ITEMS - globs;
        let lit = s.ship.live(Device::Floodlight) as u8 as f32;
        // Steps of a few percent, so slow warming does not restart the image.
        let glow = ((s.coolant - 35.) / 85.).clamp(0., 1.2);
        a[0] = [
            (glow * glow * 40.).round() / 40.,
            (near.len().min(room) + globs) as f32,
            lit,
            0.,
        ];
        for (i, item) in near.iter().take(room).enumerate() {
            a[1 + 3 * i] = item.pos.extend(item.half()).into();
            a[2 + 3 * i] = item.rotation.into();
            a[3 + 3 * i] = Vec3::from(item.spec().color).extend(0.).into();
        }
        for (i, g) in s.foam.globs.iter().rev().take(globs).enumerate() {
            let j = 1 + 3 * (near.len().min(room) + i);
            a[j] = g.pos.extend(g.half()).into();
            a[j + 1] = glam::Quat::IDENTITY.into();
            // One in the last place means no crate markings.
            a[j + 2] = [0.06, 0.62, 0.45, 1.];
        }
        let lamps = s.ship.pods.iter().filter(|p| {
            p.system == System::Floodlight && s.ship.live_at(Device::Floodlight, p.spec.id)
        });
        for (i, p) in lamps.take(LAMPS).enumerate() {
            let (lo, hi) = p.bounds.unwrap_or_default();
            let (f, n) = (p.facing.as_vec3(), p.normal.as_vec3());
            let reach = (hi - lo + 1).as_vec3().dot(f.abs()) * 0.5 + 1.;
            let at = p.center + f * reach + n * 3.;
            let j = 1 + 3 * ITEMS + 2 * i;
            a[j] = at.extend(1.).into();
            a[j + 1] = (f - n * 0.35).normalize().extend(0.).into();
        }
    }
    fn params(&self, width: u32, height: u32) -> [[f32; 4]; ROWS] {
        let s = &self.sim;
        let [d, r, u] = s.basis();
        let q = s.flight.attitude;
        let mut a = [[0.; 4]; ROWS];
        a[0] = s.pos.extend(0.).into();
        a[1] = d.extend(0.72).into();
        a[2] = r.extend(0.).into();
        a[3] = u.extend(0.).into();
        a[4] = (q.inverse() * Vec3::new(1., 0.95, 0.35).normalize())
            .extend(if s.bay().is_some() && self.yard.is_none() {
                1.
            } else {
                0.36
            })
            .into();
        a[5] = (q * Vec3::X).extend(0.).into();
        a[6] = (q * Vec3::Y).extend(0.).into();
        a[7] = (q * Vec3::Z).extend(0.).into();
        a[8] = s.flight.pos.extend(s.flight.passed as f32).into();
        for (i, p) in s
            .ship
            .pods
            .iter()
            .filter(|p| s.design.is_none() && p.spec.role != Role::Weapons)
            .enumerate()
        {
            a[9 + i] = [
                p.spec.end as f32,
                s.ship.live(Device::Light(p.spec.id)) as u8 as f32,
                0.,
                0.,
            ];
        }
        for (i, g) in GATES.iter().enumerate() {
            a[13 + i] = g.extend(APERTURE).into();
        }
        a[17] = [width as f32, height as f32, 0., s.flash as u8 as f32];
        for (i, p) in nominal::gunnery::TARGETS.iter().enumerate() {
            a[18 + i] = p
                .extend(if s.hits & (1 << i) == 0 {
                    nominal::gunnery::RADIUS
                } else {
                    0.
                })
                .into()
        }
        let gun = s.gunner().map(|k| &s.guns[k]);
        a[23] = [
            0.,
            0.,
            gun.map_or(0., |g| g.pulse),
            s.debris.bodies.len() as f32,
        ];
        a[24] = [
            s.beam,
            0.,
            (s.mode == Mode::Console(Role::Weapons)) as u8 as f32,
            gun.is_some_and(|g| s.ship.pods[g.pod].terminal) as u8 as f32,
        ];
        for (i, b) in s.debris.bodies.iter().enumerate() {
            let (center, rot) = b.relative(&s.flight);
            let j = 25 + 5 * i;
            a[j] = center.extend((b.offset / 4) as f32).into();
            a[j + 1] = b.size.as_vec3().extend(0.).into();
            for (k, axis) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
                a[j + 2 + k] = (rot * axis).extend(0.).into()
            }
        }
        self.yard_params(&mut a[BODIES..]);
        a
    }
}
fn setup(win: Option<Arc<Window>>, width: u32, sim: Sim) -> App {
    let gpu = pollster::block_on(Gpu::new(win, width, width * 9 / 16, &sim.hull));
    diagnostics::note("Starting simulation");
    let mut app = App::new();
    app.insert_resource(Game {
        sim,
        overlay: true,
        leak_vision: true,
        yard: None,
    })
    .insert_resource(gpu)
    .add_systems(Update, renderer::draw);
    app
}
/// Offscreen poses for ships built in the yard.
fn custom_view(
    game: &mut Game,
    design: nominal::parts::Design,
    view: &str,
    part: Option<&str>,
    near: &dyn Fn(&mut Sim, Role),
) {
    let s = &mut game.sim;
    match view {
        "yard" | "cutaway" => {
            let mut e = Editor::new(design);
            if view == "cutaway" {
                e.act(editor::Act::Cut);
            }
            // Offer the first part that fits near the middle of the view.
            'find: for pick in part
                .into_iter()
                .chain(["RADIATOR", "HALLWAY", "HUB", "HOLD"])
            {
                e.show(pick);
                for n in 0..1600 {
                    let (x, y) = (n % 40 - 20, n / 40 - 20);
                    e.aim(Some([x as f32 / 20., y as f32 / 20.]));
                    if matches!(e.ghost, Some(Ok(_))) {
                        break 'find;
                    }
                }
            }
            game.yard = Some(e);
            game.show_yard();
        }
        "helm" => {
            s.pos = s.ship.pods[0].mount.seat;
            s.mode = Mode::Console(Role::Bridge);
        }
        "power" => near(s, Role::Distribution),
        "engine" => near(s, Role::Engine),
        "rail" => {
            s.pos = s.guns[0].pivot;
            s.head = s.guns[0].orientation();
            s.station = s.guns[0].pod;
            s.mode = Mode::Console(Role::Weapons);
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
        // Partway through rebuilding a foamed hole beside the helm.
        "weld" => {
            custom_view(game, design, "foam", part, near);
            let s = &mut game.sim;
            s.tool = nominal::sim::Tool::Weld;
            for _ in 0..500 {
                s.step(nominal::flight::Input {
                    trigger: true,
                    brake: true,
                    ..Default::default()
                });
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
    diagnostics::start();
    let a: Vec<String> = std::env::args().collect();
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
                Ok(n) => nominal::parts::PRESETS[n].1.to_owned(),
                Err(_) => std::fs::read_to_string(name).expect("cannot read ship"),
            };
            nominal::parts::Design::from_text(&text).expect("not a valid ship")
        });
        let sim = design.as_ref().map_or_else(Sim::default, Sim::from_design);
        let mut app = setup(None, arg(3, 960).clamp(160, 3840), sim);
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
        for _ in 0..arg(4, 12).clamp(1, 512) {
            app.update();
        }
        app.world().resource::<Gpu>().save(&a[2]);
        return;
    }
    desktop::launch(arg(1, if cfg!(target_os = "macos") { 800 } else { 1120 }).clamp(480, 2560))
}
