//! Window events translate to pilot inputs. No game rules in the window loop.
use super::*;
use nominal::{
    duel::{Action, Frame},
    editor::{Act, Hit, Line, PALETTE_WIDTH, PALETTE_X},
    flight::Input,
    net::{Event, Net, PORT},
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
/// `lobby` opens the shipyard as a host, or as a guest of some address. `ready`
/// flies the last ship as soon as the other side is there.
pub fn launch(width: u32, lobby: Option<Option<String>>, ready: bool) {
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
        net: None,
        actions: Vec::new(),
        leaving: None,
        lobby,
        eager: ready,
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
    /// Another player, or the search for one.
    net: Option<Net>,
    /// Pressed since the last tick of a duel.
    actions: Vec<Action>,
    /// When F2 was pressed during a fight. A second press means it.
    leaving: Option<Instant>,
    /// What the command line asked for.
    lobby: Option<Option<String>>,
    eager: bool,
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
    Host,
    Join,
}
fn act(e: &mut Editor, a: Act) -> After {
    match a {
        Act::Launch => match e.design.ready() {
            Ok(()) => return After::Fly,
            Err(why) => e.message = why.into(),
        },
        Act::Leave => return After::Stock,
        Act::Host => return After::Host,
        Act::Join => return After::Join,
        _ => e.act(a),
    }
    After::Stay
}
/// Do something now, or in a duel leave it for the next tick.
fn act_on(s: &mut Sim, a: Action, queue: Option<&mut Vec<Action>>) {
    match queue {
        Some(q) => q.push(a),
        None => s.act(a),
    }
}
impl Client {
    fn open_yard(&mut self) {
        let Some((window, app)) = &mut self.session else {
            return;
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        let design = game.sim.home().0.cloned().unwrap_or_else(editor::load);
        game.sim.duel = None;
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
    /// Put a line at the bottom of the shipyard.
    fn say(&mut self, text: impl Into<String>) {
        if let Some((_, app)) = &mut self.session {
            if let Some(e) = &mut app.world_mut().resource_mut::<Game>().yard {
                e.message = text.into();
            }
        }
    }
    fn open_lobby(&mut self, host: bool) {
        // The same key again gives up.
        if self.net.take().is_some() {
            self.say("LEFT THE DUEL");
            return;
        }
        self.net = if host {
            match Net::host(PORT) {
                Ok(n) => Some(n),
                Err(e) => {
                    let why = format!("CANNOT HOST   /   {:?}", e.kind()).to_uppercase();
                    self.say(why);
                    None
                }
            }
        } else {
            Some(Net::search())
        };
    }
    /// Keep up with the other player. Runs before every picture.
    fn network(&mut self) {
        let Some((window, app)) = &mut self.session else {
            return;
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        let Some(net) = &mut self.net else {
            game.notes.clear();
            return;
        };
        let old = net.note().to_owned();
        let events = net.poll();
        if net.note() != old {
            diagnostics::note(&format!("Duel: {}", net.note()));
        }
        let mut back = None;
        for e in events {
            match e {
                Event::Begin(designs) => {
                    diagnostics::note("Duel begins");
                    let own = &designs[net.me()];
                    if let Err(why) = editor::save(own) {
                        diagnostics::note(&format!("Could not save the ship: {why}"));
                    }
                    let mut sim = Sim::duel([&designs[0], &designs[1]]);
                    if net.me() == 1 {
                        sim.swap_crew();
                    }
                    game.yard = None;
                    game.replace(sim);
                    self.actions.clear();
                    self.leaving = None;
                    self.last = Instant::now();
                    self.accum = 0.;
                    self.turn = [0.; 2];
                    self.keys.clear();
                    self.held = false;
                    self.grab = true;
                    cursor(window, true);
                }
                Event::Ended(why) | Event::Lost(why) => {
                    diagnostics::note(&format!("Duel: {why}"));
                    back = Some(why);
                }
            }
        }
        // A design that changed after it was offered no longer counts.
        if let Some(e) = game.yard.as_ref().filter(|_| net.linked()) {
            if self.eager && !net.is_ready() && e.design.ready().is_ok() {
                self.eager = false;
                net.set_ready(Some(&e.design));
            } else if net.is_ready() && !net.offers(&e.design) {
                net.set_ready(None);
            }
        }
        game.notes = if game.yard.is_some() {
            net.status()
        } else if net.stalled() > 0.5 {
            vec![(2, "WAITING FOR YOUR FRIEND'S COMPUTER".into())]
        } else {
            Vec::new()
        };
        let over = net.over();
        if over {
            self.net = None;
            game.notes.clear();
        }
        let fighting = game.sim.duel.is_some() && game.yard.is_none();
        if let Some(why) = back {
            if fighting {
                self.open_yard();
            }
            self.say(why);
        }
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
                // An address is made of the same keys as some shortcuts.
                if let Some(n) = self.net.as_mut().filter(|n| n.searching() && !e.typing) {
                    match k {
                        K::Backspace => {
                            n.typed(None);
                            return;
                        }
                        K::Enter | K::NumpadEnter => {
                            n.dial();
                            return;
                        }
                        _ => {}
                    }
                    let text = event.text.as_deref().unwrap_or_default();
                    let part = |c: char| c.is_ascii_digit() || c == '.' || c == ':';
                    if !text.is_empty() && text.chars().all(part) {
                        for c in text.chars() {
                            n.typed(Some(c));
                        }
                        return;
                    }
                }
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
                    K::KeyH => after = act(e, Act::Host),
                    K::KeyJ => after = act(e, Act::Join),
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
            After::Host | After::Join => {
                let host = matches!(after, After::Host);
                drop(game);
                self.open_lobby(host);
                return;
            }
            // With a friend connected, launching waits for both.
            After::Fly if self.net.as_ref().is_some_and(Net::linked) => {
                let net = self.net.as_mut().unwrap();
                let offer = (!net.is_ready()).then_some(&e.design);
                net.set_ready(offer);
                return;
            }
            After::Fly | After::Stock if self.net.is_some() => {
                self.net = None;
                e.message = "LEFT THE DUEL   /   AGAIN TO FLY ALONE".into();
                return;
            }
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
                    if let Some(to) = self.lobby.take() {
                        self.open_yard();
                        match to {
                            Some(a) if !a.is_empty() => self.net = Some(Net::join(&a)),
                            to => self.open_lobby(to.is_none()),
                        }
                    }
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
        if matches!(event, WindowEvent::RedrawRequested) {
            self.network();
        }
        let Some((window, app)) = &mut self.session else {
            return;
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        let fighting = self.net.as_ref().is_some_and(Net::fighting);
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
                if fighting {
                    // B is too close to the other keys to end a fight with.
                    if key.physical_key != PhysicalKey::Code(K::F2) {
                        return;
                    }
                    let decided = game.sim.duel.as_ref().is_some_and(|d| d.over.is_some());
                    let sure = self.leaving.is_some_and(|t| t.elapsed().as_secs() < 3);
                    if !decided && !sure {
                        self.leaving = Some(Instant::now());
                        game.sim.notify("PRESS F2 AGAIN TO END THE FIGHT");
                        return;
                    }
                    self.net.as_mut().unwrap().leave();
                    return;
                }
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
                            K::KeyV => {
                                game.leak_vision = !game.leak_vision;
                                let on = if game.leak_vision { "ON" } else { "OFF" };
                                game.sim.notify(format!("LEAK VISION   /   {on}"));
                            }
                            K::F5 | K::F6 if !fighting => {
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
                            _ => {
                                let action = match k {
                                    K::KeyF => Action::Interact,
                                    K::KeyG => Action::Hatch,
                                    K::KeyZ => Action::Assist,
                                    K::KeyR => Action::Spin,
                                    K::KeyT => Action::Lock,
                                    K::KeyH => Action::Follow,
                                    K::KeyL => Action::Lamp,
                                    K::F9 => Action::Refill,
                                    K::Digit1 => Action::Draw(1),
                                    K::Digit2 => Action::Draw(2),
                                    K::Digit3 => Action::Draw(3),
                                    K::Digit4 => Action::Draw(4),
                                    K::Digit5 => Action::Draw(5),
                                    _ => return,
                                };
                                act_on(s, action, fighting.then_some(&mut self.actions));
                            }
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
                        let by = Action::Cycle(-self.wheel.signum() as i8);
                        act_on(s, by, fighting.then_some(&mut self.actions));
                        self.wheel = 0.;
                    }
                } else if self.grab {
                    let by = Action::Wheel(n);
                    act_on(s, by, fighting.then_some(&mut self.actions));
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
                } else if button == MouseButton::Middle {
                    act_on(s, Action::Snap, fighting.then_some(&mut self.actions));
                } else if matches!(button, MouseButton::Left | MouseButton::Right) {
                    let action = if button == MouseButton::Left {
                        self.held = true;
                        Action::Primary
                    } else {
                        Action::Secondary
                    };
                    act_on(s, action, fighting.then_some(&mut self.actions));
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => self.held = false,
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let pace = self.net.as_ref().map_or(1., Net::pace);
                self.accum += (now - self.last).as_secs_f32().min(0.15) * pace;
                self.last = now;
                let key = |k| self.keys.contains(&k) as i32 as f32;
                while self.accum >= DT {
                    self.accum -= DT;
                    let a = self.turn;
                    let turn = [
                        a[0] + (key(K::ArrowRight) - key(K::ArrowLeft)) * DT * 1.3,
                        a[1] + (key(K::ArrowDown) - key(K::ArrowUp)) * DT * 1.3,
                    ];
                    let input = Input {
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
                    };
                    let Some(net) = self.net.as_mut().filter(|n| n.fighting()) else {
                        self.turn = [0.; 2];
                        s.step(input);
                        if s.crew.lost {
                            let mut next = s.rebuild().with_raider();
                            next.notify("YOU BLACKED OUT   /   STARTING OVER");
                            next.remaining = 6.;
                            game.replace(next);
                            self.accum = 0.;
                            break;
                        }
                        continue;
                    };
                    // Asked for only once per tick, however long that takes.
                    let (turn, actions) = (&mut self.turn, &mut self.actions);
                    let moved = net.advance(s, || {
                        *turn = [0.; 2];
                        Frame {
                            input,
                            actions: std::mem::take(actions),
                        }
                    });
                    let (tick, delay) = net.clock();
                    if moved && tick % 600 == 0 {
                        diagnostics::note(&format!("Duel tick {tick}, delay {delay}"));
                    }
                    if !moved {
                        // Nothing to catch up on once their controls arrive.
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
