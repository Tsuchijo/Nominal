//! Window events translate to pilot inputs. No game rules in the window loop.
use super::*;
use nominal::{flight::Input, sim::DT};
use std::{collections::HashSet, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode as K, PhysicalKey},
    window::{CursorGrabMode, WindowId},
};
pub fn launch(width: u32) {
    let mut client = Client {
        width,
        session: None,
        pending: None,
        failed: false,
        keys: HashSet::new(),
        turn: [0.; 2],
        last: Instant::now(),
        accum: 0.,
        grab: false,
    };
    diagnostics::note("Starting window loop");
    EventLoop::new().unwrap().run_app(&mut client).unwrap();
}
struct Client {
    width: u32,
    pending: Option<Arc<Window>>,
    failed: bool,
    session: Option<(Arc<Window>, App)>,
    keys: HashSet<K>,
    turn: [f32; 2],
    last: Instant,
    accum: f32,
    grab: bool,
}
fn cursor(w: &Window, grab: bool) {
    if grab {
        let _ = w
            .set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined));
    } else {
        let _ = w.set_cursor_grab(CursorGrabMode::None);
    }
    w.set_cursor_visible(!grab);
}
impl ApplicationHandler for Client {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        if self.session.is_some() || self.pending.is_some() {
            return;
        }
        diagnostics::note("Creating window");
        let w = Arc::new(
            e.create_window(
                Window::default_attributes()
                    .with_title("NOMINAL   /   Starting graphics...")
                    .with_inner_size(winit::dpi::LogicalSize::new(1280., 720.)),
            )
            .unwrap(),
        );
        self.pending = Some(w.clone());
        w.request_redraw();
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if self.grab {
            if let DeviceEvent::MouseMotion { delta: (x, y) } = event {
                self.turn[0] += x as f32 * 0.00225;
                self.turn[1] += y as f32 * 0.00225;
            }
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            e.exit();
            return;
        }
        // Let AppKit attach the window before configuring its CAMetalLayer.
        if self.pending.is_some() && !self.failed && matches!(event, WindowEvent::RedrawRequested) {
            let w = self.pending.as_ref().unwrap().clone();
            let initialized = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut app = setup(Some(w.clone()), self.width);
                app.world_mut().resource_mut::<Game>().sim.help = true;
                diagnostics::note("Submitting first frame");
                app.update();
                app
            }));
            match initialized {
                Ok(app) => {
                    diagnostics::note("First frame submitted");
                    self.pending = None;
                    self.last = Instant::now();
                    w.set_title("NOMINAL   /   Flight test 04.1");
                    self.session = Some((w.clone(), app));
                    w.request_redraw();
                }
                Err(_) => {
                    self.failed = true;
                    diagnostics::note("Startup failed before first frame");
                    w.set_title("Nominal failed to start  /  See ~/Library/Logs/Nominal.log");
                }
            }
            return;
        }
        let Some((window, app)) = &mut self.session else {
            return;
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        let s = &mut game.sim;
        match event {
            WindowEvent::CloseRequested => e.exit(),
            WindowEvent::Focused(false) => {
                self.keys.clear();
                self.turn = [0.; 2];
                self.grab = false;
                cursor(window, false);
                s.paused = true;
            }
            WindowEvent::Resized(size) => {
                drop(game);
                if size.width > 0 && size.height > 0 {
                    app.world_mut()
                        .resource_mut::<Gpu>()
                        .resize(size.width, size.height);
                }
                window.request_redraw();
                return;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(k) = event.physical_key {
                    if !event.state.is_pressed() {
                        self.keys.remove(&k);
                        return;
                    }
                    if event.repeat {
                        return;
                    }
                    if k == K::F10 {
                        e.exit();
                        return;
                    }
                    if matches!(k, K::F1 | K::Escape | K::Enter) {
                        game.overlay = true;
                        let s = &mut game.sim;
                        self.grab = s.help || s.paused;
                        s.help = !self.grab;
                        s.paused = false;
                        self.turn = [0.; 2];
                        self.keys.clear();
                        cursor(window, self.grab);
                    } else if self.grab {
                        self.keys.insert(k);
                        match k {
                            K::KeyF if s.mode != Mode::Suit => s.use_station(),
                            K::KeyF => s.click(),
                            K::KeyG => s.hatch(),
                            K::KeyZ => s.assist = !s.assist,
                            K::KeyL => s.flash = !s.flash,
                            K::F5 | K::F6 => {
                                *s = Sim::build(s.buffered ^ (k == K::F6));
                                s.hull.dirty.extend(0..nominal::BRICKS);
                            }
                            K::KeyP => {
                                drop(game);
                                #[cfg(target_os = "macos")]
                                let capture = std::path::PathBuf::from(
                                    std::env::var_os("HOME").unwrap_or_default(),
                                )
                                .join("Nominal-capture.png");
                                #[cfg(not(target_os = "macos"))]
                                let capture = std::path::PathBuf::from("capture.png");
                                app.world()
                                    .resource::<Gpu>()
                                    .save(&capture.to_string_lossy());
                                return;
                            }
                            K::Tab => game.overlay = !game.overlay,
                            K::Digit1 => s.tool = nominal::sim::Tool::Hands,
                            K::Digit2 => s.tool = nominal::sim::Tool::Laser,
                            K::Digit4 => s.tool = nominal::sim::Tool::Saw,
                            K::Digit3 => s.tool = nominal::sim::Tool::Foam,
                            _ => {}
                        }
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let n = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.,
                };
                if self.grab {
                    s.radius = (s.radius + n).clamp(2., 17.)
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                if !self.grab {
                    self.grab = true;
                    s.help = false;
                    s.paused = false;
                    cursor(window, true);
                    self.turn = [0.; 2]
                } else if matches!(button, MouseButton::Left | MouseButton::Right) {
                    if button == MouseButton::Left {
                        s.click()
                    } else if s.mode != Mode::Suit {
                        s.use_station()
                    } else {
                        s.tool = nominal::sim::Tool::Hands
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                self.accum += (now - self.last).as_secs_f32().min(0.15);
                self.last = now;
                let key = |k| self.keys.contains(&k) as i32 as f32;
                while self.accum >= DT {
                    let a = self.turn;
                    self.turn = [0.; 2];
                    let turn = [
                        a[0] + (key(K::ArrowRight) - key(K::ArrowLeft)) * DT * 1.3,
                        a[1] + (key(K::ArrowDown) - key(K::ArrowUp)) * DT * 1.3,
                    ];
                    s.step(Input {
                        axes: Vec3::new(
                            key(K::KeyD) - key(K::KeyA),
                            key(K::Space) - key(K::KeyC),
                            key(K::KeyS) - key(K::KeyW),
                        ),
                        roll: key(K::KeyQ) - key(K::KeyE),
                        brake: key(K::KeyX) > 0.,
                        fast: key(K::ShiftLeft) > 0.,
                        turn,
                    });
                    self.accum -= DT;
                }
                drop(game);
                app.update();
                window.request_redraw();
            }
            _ => {}
        }
    }
}
