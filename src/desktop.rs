//! Window events translate to pilot inputs. No game rules in the window loop.
use super::*;
use nominal::{
    editor::{Act, Hit, Line, PALETTE_WIDTH, PALETTE_X},
    flight::Input,
    sim::DT,
};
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
        held: false,
        mouse: [0.; 2],
        drag: None,
        wheel: 0.,
    };
    diagnostics::note("Starting window loop");
    EventLoop::new().unwrap().run_app(&mut client).unwrap();
}
/// The game starts in a warship with a gun, torpedoes and somebody to use them on.
fn opening() -> Sim {
    let text = nominal::parts::PRESETS.iter().find(|p| p.0 == "GUNSHIP");
    let design = text.and_then(|p| nominal::parts::Design::from_text(p.1));
    Sim::from_design(&design.expect("the gunship")).with_raider()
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
    /// Left button down since the mouse was captured.
    held: bool,
    /// Pointer in window pixels, and how far a held button has dragged it.
    mouse: [f32; 2],
    drag: Option<f32>,
    /// Part of a line scrolled so far.
    wheel: f32,
}
/// Position in the letterboxed 16:9 image, 0 to 1 each way.
fn place(w: &Window, [x, y]: [f32; 2]) -> Option<[f32; 2]> {
    let size = w.inner_size();
    let (sw, sh) = (size.width as f32, size.height as f32);
    let scale = (sw / 16.).min(sh / 9.);
    let p = [
        (x - (sw - 16. * scale) * 0.5) / (16. * scale),
        (y - (sh - 9. * scale) * 0.5) / (9. * scale),
    ];
    p.iter().all(|v| (0. ..1.).contains(v)).then_some(p)
}
fn glyph([x, y]: [f32; 2]) -> (usize, usize) {
    ((x * 100.) as usize, (y * 56.) as usize)
}
enum After {
    Stay,
    Fly,
    Stock,
}
fn act(e: &mut Editor, a: Act) -> After {
    match a {
        Act::Launch => match e.design.ready() {
            Ok(()) => return After::Fly,
            Err(why) => e.message = why.into(),
        },
        Act::Leave => return After::Stock,
        _ => e.act(a),
    }
    After::Stay
}
impl Client {
    fn open_yard(&mut self) {
        let Some((window, app)) = &mut self.session else {
            return;
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        let design = game.sim.home().0.cloned().unwrap_or_else(editor::load);
        game.yard = Some(Editor::new(design));
        game.sim.help = false;
        game.sim.paused = false;
        self.grab = false;
        self.held = false;
        self.drag = None;
        self.keys.clear();
        cursor(window, false);
        window.request_redraw();
    }
    /// Shipyard input. The simulation is not stepped while it is open.
    fn yard_event(&mut self, event: &WindowEvent) {
        let Some((window, app)) = &mut self.session else {
            return;
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        let Some(e) = &mut game.yard else { return };
        let mut after = After::Stay;
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let now = [position.x as f32, position.y as f32];
                let d = [now[0] - self.mouse[0], now[1] - self.mouse[1]];
                self.mouse = now;
                if let Some(moved) = &mut self.drag {
                    *moved += d[0].abs() + d[1].abs();
                    if *moved > 8. {
                        let k = 5. / window.inner_size().height.max(1) as f32;
                        e.orbit(d[0] * k, d[1] * k);
                    }
                } else {
                    let spot = place(window, now);
                    let over = spot.is_some_and(|p| {
                        let (x, y) = glyph(p);
                        e.control(x, y).is_some()
                    });
                    e.aim(
                        spot.filter(|_| !over)
                            .map(|[x, y]| [(2. * x - 1.) * 16. / 9., 2. * y - 1.]),
                    );
                }
            }
            WindowEvent::CursorLeft { .. } if self.drag.is_none() => e.aim(None),
            WindowEvent::MouseInput { state, button, .. } => {
                if state.is_pressed() {
                    if self.drag.is_none() {
                        self.drag = Some(0.);
                    }
                } else if let Some(moved) = self.drag.take() {
                    let control = place(window, self.mouse).and_then(|p| {
                        let (x, y) = glyph(p);
                        e.control(x, y)
                    });
                    match (button, control) {
                        _ if moved > 8. => {}
                        (MouseButton::Left, Some(Hit::Line(Line::Module(i)))) => e.select(i),
                        (MouseButton::Left, Some(Hit::Line(Line::Group(g)))) => e.unfold(g),
                        (MouseButton::Left, Some(Hit::Search)) => e.typing = true,
                        (MouseButton::Left, Some(Hit::Act(a))) => after = act(e, a),
                        (MouseButton::Left, None) => e.place(),
                        (MouseButton::Right, None) => e.remove(),
                        _ => {}
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let n = match delta {
                    MouseScrollDelta::LineDelta(_, y) => *y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.,
                };
                let list = PALETTE_X..PALETTE_X + PALETTE_WIDTH;
                let over = place(window, self.mouse).is_some_and(|p| list.contains(&glyph(p).0));
                // Trackpads send many small steps. Save them up for the list.
                self.wheel = if over { self.wheel + n } else { 0. };
                if over {
                    let whole = self.wheel.trunc();
                    self.wheel -= whole;
                    e.roll(-whole as i32);
                } else {
                    e.zoom(n);
                }
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                let PhysicalKey::Code(k) = event.physical_key else {
                    return;
                };
                match k {
                    K::ArrowDown => e.walk(1),
                    K::ArrowUp => e.walk(-1),
                    // Typing a filter takes every other key.
                    K::Enter | K::NumpadEnter if e.typing => e.typing = false,
                    K::Escape if e.typing || !e.search.is_empty() => e.unfold(e.open),
                    K::Backspace if e.typing => e.typed(None),
                    _ if e.typing => {
                        for c in event.text.iter().flat_map(|t| t.chars()) {
                            e.typed(Some(c));
                        }
                    }
                    K::Slash => e.typing = true,
                    K::ArrowLeft => e.orbit(-0.12, 0.),
                    K::ArrowRight => e.orbit(0.12, 0.),
                    K::KeyR => e.act(Act::Turn),
                    K::KeyT => e.act(Act::Tip),
                    K::KeyZ => e.act(Act::Undo),
                    K::KeyV => e.act(Act::Cut),
                    _ if event.repeat => {}
                    K::KeyN => e.act(Act::Preset),
                    K::KeyG => e.act(Act::Run),
                    K::KeyF => e.act(Act::Factory),
                    K::Digit1 => e.stock(0),
                    K::Digit2 => e.stock(1),
                    K::Digit3 => e.stock(2),
                    K::Backspace => e.act(Act::Clear),
                    K::Delete | K::KeyX => e.remove(),
                    K::Enter | K::NumpadEnter | K::F2 => after = act(e, Act::Launch),
                    K::Escape => after = act(e, Act::Leave),
                    _ => {}
                }
            }
            _ => {}
        }
        let next = match after {
            After::Stay => return,
            After::Fly => Sim::from_design(&e.design).with_raider(),
            After::Stock => Sim::default().with_raider(),
        };
        if let Err(why) = editor::save(&e.design) {
            diagnostics::note(&format!("Could not save the ship: {why}"));
        }
        game.yard = None;
        game.replace(next);
        self.last = Instant::now();
        self.accum = 0.;
        self.turn = [0.; 2];
        self.keys.clear();
        self.held = false;
        self.grab = true;
        cursor(window, true);
    }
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
                let mut app = setup(Some(w.clone()), self.width, opening());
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
        if let WindowEvent::KeyboardInput { event: key, .. } = &event {
            let pressed = key.state.is_pressed() && !key.repeat;
            if pressed && key.physical_key == PhysicalKey::Code(K::F10) {
                e.exit();
                return;
            }
            if pressed
                && game.yard.is_none()
                && matches!(key.physical_key, PhysicalKey::Code(K::F2 | K::KeyB))
            {
                drop(game);
                self.open_yard();
                return;
            }
        }
        if game.yard.is_some() {
            match event {
                WindowEvent::RedrawRequested => {
                    drop(game);
                    app.update();
                    window.request_redraw();
                    return;
                }
                // Resizing is shared with flight, below.
                WindowEvent::Resized(_) => {}
                _ => {
                    drop(game);
                    self.yard_event(&event);
                    return;
                }
            }
        }
        let s = &mut game.sim;
        match event {
            WindowEvent::CloseRequested => e.exit(),
            WindowEvent::Focused(false) => {
                self.keys.clear();
                self.turn = [0.; 2];
                self.grab = false;
                self.held = false;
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
                            K::KeyZ if s.mode == Mode::Console(Role::Bridge) => {
                                s.flight.damp = !s.flight.damp;
                                let on = if s.flight.damp { "ON" } else { "OFF" };
                                s.notify(format!("DRIFT DAMPING   /   {on}"));
                            }
                            K::KeyR if s.mode == Mode::Console(Role::Bridge) => {
                                let free = !s.flight.free;
                                s.flight.set_free(free);
                                s.follow = false;
                                s.notify(if free {
                                    "FREE SPIN   /   THE SHIP KEEPS TURNING"
                                } else {
                                    "POINT TO STEER"
                                });
                            }
                            K::KeyR => s.stash_tool(),
                            K::KeyT if s.mode == Mode::Console(Role::Nav) => s.cycle(1),
                            K::KeyT if s.mode != Mode::Suit => s.lock_on(),
                            K::KeyH if s.mode != Mode::Suit => s.toggle_follow(),
                            K::KeyZ => s.assist = !s.assist,
                            K::KeyL => s.flash = !s.flash,
                            K::F9 => s.refill(),
                            K::KeyV => {
                                game.leak_vision = !game.leak_vision;
                                let on = if game.leak_vision { "ON" } else { "OFF" };
                                game.sim.notify(format!("LEAK VISION   /   {on}"));
                            }
                            K::F5 | K::F6 => {
                                let next = if k == K::F5 {
                                    s.rebuild()
                                } else {
                                    let (design, buffered) = s.home();
                                    Sim::build(design.is_none() && !buffered)
                                };
                                game.replace(next.with_raider());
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
                            K::Digit1 => s.draw_tool(nominal::sim::Tool::Hands),
                            K::Digit2 => s.draw_tool(nominal::sim::Tool::Laser),
                            K::Digit4 => s.draw_tool(nominal::sim::Tool::Saw),
                            K::Digit3 => s.draw_tool(nominal::sim::Tool::Foam),
                            K::Digit5 => s.draw_tool(nominal::sim::Tool::Weld),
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
                if self.grab && s.mode == Mode::Console(Role::Nav) {
                    // Trackpads send many small steps.
                    self.wheel += n;
                    if self.wheel.abs() >= 1. {
                        s.cycle(-self.wheel.signum() as i32);
                        self.wheel = 0.;
                    }
                } else if self.grab {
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
                        let on_foot = s.mode == Mode::Suit;
                        self.held = true;
                        s.click();
                        // The click that takes a gun does not also fire it.
                        self.held &= !on_foot || s.mode == Mode::Suit;
                    } else if s.guiding().is_some() {
                        s.cut_link()
                    } else if s.mode != Mode::Suit {
                        s.use_station()
                    } else {
                        s.tool = nominal::sim::Tool::Hands
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => self.held = false,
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
                        look: key(K::AltLeft) + key(K::AltRight) > 0.,
                        // F also takes a gun, so it only works tools on foot.
                        trigger: self.grab
                            && (self.held || s.mode == Mode::Suit && key(K::KeyF) > 0.),
                        turn,
                    });
                    self.accum -= DT;
                    if s.crew.lost {
                        let mut next = s.rebuild().with_raider();
                        next.notify("YOU BLACKED OUT   /   STARTING OVER");
                        next.remaining = 6.;
                        game.replace(next);
                        self.accum = 0.;
                        break;
                    }
                }
                drop(game);
                app.update();
                window.request_redraw();
            }
            _ => {}
        }
    }
}
