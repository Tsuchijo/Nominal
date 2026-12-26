use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use glam::Vec3;
use nominal::{
    flight::{APERTURE, GATES},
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
}
const ROWS: usize = 25 + 5 * nominal::fracture::LIMIT;
impl Game {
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
            .extend(if s.bay().is_some() { 1. } else { 0.36 })
            .into();
        a[5] = (q * Vec3::X).extend(0.).into();
        a[6] = (q * Vec3::Y).extend(0.).into();
        a[7] = (q * Vec3::Z).extend(0.).into();
        a[8] = s.flight.pos.extend(s.flight.passed as f32).into();
        for (i, p) in s
            .ship
            .pods
            .iter()
            .filter(|p| p.spec.role != Role::Weapons)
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
                .extend(if s.gun.hits & (1 << i) == 0 {
                    nominal::gunnery::RADIUS
                } else {
                    0.
                })
                .into()
        }
        a[23] = [
            s.gun.yaw,
            s.gun.pitch,
            s.gun.pulse,
            s.debris.bodies.len() as f32,
        ];
        a[24] = [
            s.beam,
            (s.tool == nominal::sim::Tool::Foam) as u8 as f32,
            (s.mode == Mode::Console(Role::Weapons)) as u8 as f32,
            s.ship.pod(Role::Weapons).terminal as u8 as f32,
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
        a
    }
}
fn setup(win: Option<Arc<Window>>, width: u32) -> App {
    diagnostics::note("Building ship");
    let sim = Sim::default();
    let gpu = pollster::block_on(Gpu::new(win, width, width * 9 / 16, &sim.hull));
    diagnostics::note("Starting simulation");
    let mut app = App::new();
    app.insert_resource(Game { sim, overlay: true })
        .insert_resource(gpu)
        .add_systems(Update, renderer::draw);
    app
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
        let mut app = setup(None, arg(3, 960).clamp(160, 3840));
        {
            let mut game = app.world_mut().resource_mut::<Game>();
            game.overlay = !a.iter().any(|s| s == "--clean");
            let s = &mut game.sim;
            match a.get(5).map(String::as_str) {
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
                    s.head = s.gun.orientation();
                    s.mode = Mode::Console(Role::Weapons);
                    if a[5] == "shot" {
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
                    if a[5] == "cut" {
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
