//! Window events translate to pilot inputs. No game rules in the window loop.
use super::*;
use crate::mic::Mic;
use crate::record::{Record, Work};
use nominal::{
    coop::{Action, Frame, BUSY},
    editor::{Act, Hit, Line, PALETTE_WIDTH, PALETTE_X, START},
    flight::Input,
    net::{Event, Net, PORT},
    parts::starter,
    sim::DT,
    wardrobe::Look,
};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};
/// Between two looks at the clock while the window is out of sight.
const UNSEEN: Duration = Duration::from_millis(8);
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode as K, PhysicalKey},
    window::{CursorGrabMode, WindowId},
};
/// What the window opens with.
pub enum Open {
    /// The choice of a ship, and then a run through the galaxy.
    Game,
    /// In the middle of a scenario, at a stage or from the beginning.
    Scenario(String, Option<String>),
    /// The shipyard, for a ship in a file of its own.
    Yard(std::path::PathBuf),
    /// The gun range, and the project whose numbers it changes.
    Range(nominal::range::Setup, Option<std::path::PathBuf>),
}
impl Open {
    fn sim(&self, design: &nominal::parts::Design) -> Sim {
        if let Open::Range(setup, root) = self {
            let s = Sim::begin_range(setup.clone(), root.clone());
            return s.unwrap_or_else(|why| panic!("{why}")).0;
        }
        let Open::Scenario(id, stage) = self else {
            return Sim::station(design, seed(), false);
        };
        let s = Sim::scenario(design, seed(), id, stage.as_deref(), false);
        s.unwrap_or_else(|why| panic!("{why}"))
    }
}
/// `lobby` begins as a host, or as a guest of some address. `ready` flies the first
/// ship as soon as the other side is there.
pub fn launch(width: Option<u32>, lobby: Option<Option<String>>, ready: bool, open: Open) {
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
        loose: false,
        tapped: None,
        pressed: None,
        mouse: [0.; 2],
        drag: None,
        wheel: 0.,
        net: None,
        actions: Vec::new(),
        shelf: None,
        look: Look::load(),
        sent: None,
        leaving: None,
        done: false,
        lobby,
        greeted: false,
        open,
        eager: ready,
        record: Record::default(),
        ears: crate::ears::Ears::new(),
        mic: Mic::new(),
        talks: false,
        mouth: 0.,
        hidden: false,
        command: false,
        shift: false,
    };
    stay_awake();
    diagnostics::note("Starting window loop");
    EventLoop::new().unwrap().run_app(&mut client).unwrap();
    diagnostics::note("Closed");
    diagnostics::finish();
}
/// What a key does at the gun range, and whether it does so again while it is held.
fn range_key(k: K, shift: bool) -> Option<(nominal::range::Key, bool)> {
    use nominal::range::Key;
    let by = if shift { -1 } else { 1 };
    let step = if shift { 5 } else { 1 };
    Some(match k {
        K::ArrowUp => (Key::Row(-1), true),
        K::ArrowDown => (Key::Row(1), true),
        K::ArrowLeft => (Key::Change(-step), true),
        K::ArrowRight => (Key::Change(step), true),
        K::Backspace => (Key::Undo, false),
        K::F3 => (Key::Switch, false),
        K::F4 => (Key::Arm(by), false),
        K::F2 | K::F5 => (Key::Reset, false),
        K::F6 => (Key::Target(by), false),
        K::F7 => (Key::Far(by), false),
        K::F8 => (Key::Guard, false),
        K::KeyK => (Key::Turn, false),
        K::F12 => (Key::Save, false),
        _ => return None,
    })
}
fn seed() -> u32 {
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    clock.map_or(1, |t| t.as_millis() as u32)
}
struct Client {
    width: Option<u32>,
    open: Open,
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
    /// Pressed since the last tick with a friend.
    actions: Vec<Action>,
    /// The game itself, while the shipyard's plans are on the screen.
    shelf: Option<Sim>,
    /// What this player looks like, and when the game was told.
    look: Option<Look>,
    sent: Option<Instant>,
    /// Whoever worked on a file is done with it.
    done: bool,
    /// When F2 was pressed. A second press means it.
    leaving: Option<Instant>,
    /// The help was on the screen once.
    greeted: bool,
    /// What the command line asked for.
    lobby: Option<Option<String>>,
    eager: bool,
    record: Record,
    ears: crate::ears::Ears,
    mic: Mic,
    /// The key for that is down, and how loud the friend was last.
    talks: bool,
    mouth: f32,
    /// The window is covered or minimized, and Command is held.
    hidden: bool,
    command: bool,
    /// So is shift.
    shift: bool,
    /// Hands off the stick at the helm: a short press of Alt turns that on and off,
    /// and a long one only lasts as long as it is held.
    loose: bool,
    /// A key that does something else when it is held, since when, and both of those.
    pressed: Option<(K, Instant, [Action; 2])>,
    tapped: Option<Instant>,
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
    Range,
    Quit,
}
/// `work` is on a file, which may be a ship that nobody can fly.
fn act(e: &mut Editor, a: Act, work: bool) -> After {
    match a {
        Act::Launch if work => return After::Fly,
        Act::Launch => match e.design.ready() {
            Ok(()) => return After::Fly,
            Err(why) => e.message = why.into(),
        },
        Act::Gone => return After::Stock,
        Act::Host => return After::Host,
        Act::Join => return After::Join,
        Act::Range => return After::Range,
        Act::Quit => return After::Quit,
        _ => e.act(a),
    }
    After::Stay
}
/// Tell a new game what this player looks like, and remember what they pick there.
fn wear(
    s: &mut Sim,
    mine: &mut Option<Look>,
    sent: &mut Option<Instant>,
    queue: Option<&mut Vec<Action>>,
) {
    let keep = |l: Look| {
        if let Err(why) = l.save() {
            diagnostics::note(&format!("Could not save the look: {why}"));
        }
        l
    };
    match s.look {
        Some(l) => {
            if *mine != Some(l) {
                *mine = Some(keep(l));
            }
            *sent = None;
        }
        // It takes a moment to get to a friend and back.
        None if sent.is_some_and(|t| t.elapsed().as_secs_f32() < 2.) => {}
        None => {
            let look = *mine.get_or_insert_with(|| {
                let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                keep(Look::random(clock.map_or(1, |t| t.subsec_nanos())))
            });
            *sent = Some(Instant::now());
            act_on(s, Action::Wear(look.bytes()), queue);
        }
    }
}
/// Do something now, or with a friend leave it for the next tick.
/// Seconds until a key counts as held down, and until that shows.
const HOLD: f32 = 0.35;
const TAP: f32 = 0.1;
fn act_on(s: &mut Sim, a: Action, queue: Option<&mut Vec<Action>>) {
    match queue {
        Some(q) => q.push(a),
        None => s.act(a),
    }
}
impl Client {
    fn open_yard(&mut self) {
        let Some((_, app)) = &mut self.session else {
            return;
        };
        let game = app.world().resource::<Game>();
        let design = game.sim.home().0.cloned().unwrap_or_else(|| starter(0));
        let mut owned = game.sim.spares();
        for m in game.sim.home().0.iter().flat_map(|d| d.modules()) {
            *owned.entry(m.id).or_default() += 1;
        }
        let mut e = Editor::new(design);
        e.owned = owned;
        e.cleared = game.sim.job.as_ref().map(|j| j.unlocked.clone()).unwrap_or_default();
        if let Open::Yard(path) = &self.open {
            let text = std::fs::read_to_string(path).unwrap_or_default();
            if let Some(d) = nominal::parts::Design::read(&text) {
                e = Editor::new(d);
            }
            e.workshop = true;
            e.message = "ENTER SAVES THIS SHIP   /   ESC CLOSES".into();
        }
        self.show(e, true);
    }
    /// The main menu, with a ship to pick for the next run. The last one is gone.
    fn open_start(&mut self) {
        // Whatever was tried out at the gun range does not count in a run.
        nominal::tune::reset();
        self.show(Editor::start(), false);
    }
    fn show(&mut self, e: Editor, go_on: bool) {
        let Some((window, app)) = &mut self.session else {
            return;
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        game.sim.help = false;
        game.sim.paused = false;
        game.sim.desk = false;
        let sim = game.replace(e.preview());
        self.shelf = go_on.then_some(sim);
        game.yard = Some(e);
        self.grab = false;
        self.held = false;
        self.drag = None;
        self.keys.clear();
        cursor(window, false);
        window.request_redraw();
    }
    /// Back to the game from the shipyard.
    fn close_yard(&mut self, sim: Sim) {
        let Some((window, app)) = &mut self.session else {
            return;
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        game.yard = None;
        game.replace(sim);
        self.last = Instant::now();
        self.accum = 0.;
        self.turn = [0.; 2];
        self.keys.clear();
        self.held = false;
        self.grab = true;
        cursor(window, true);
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
            self.say("LEFT THE CREW");
            return;
        }
        self.net = if host {
            match Net::invite(PORT) {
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
            diagnostics::note(&format!("Crew: {}", net.note()));
        }
        let mut back = None;
        for e in events {
            match e {
                Event::Begin(design, seed) => {
                    diagnostics::note("Shift begins");
                    let mut sim = Sim::station(&design, seed, true);
                    if net.me() == 1 {
                        sim.swap_crew();
                    }
                    game.yard = None;
                    self.shelf = None;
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
                    diagnostics::note(&format!("Crew: {why}"));
                    back = Some(why);
                }
            }
        }
        if let Some(e) = game
            .yard
            .as_ref()
            .filter(|_| net.linked() && !net.playing())
        {
            if net.me() == 1 {
                // A guest comes along on whatever the host flies.
                if !net.is_ready() {
                    net.set_ready(Some(&starter(0)));
                }
            } else if self.eager && !net.is_ready() && e.design.ready().is_ok() {
                self.eager = false;
                net.set_ready(Some(&e.design));
            } else if net.is_ready() && !net.offers(&e.design) {
                // A design that changed after it was offered no longer counts.
                net.set_ready(None);
            }
        }
        game.notes = if game.yard.is_some() && !net.playing() {
            net.status()
        } else if net.stalled() > 0.5 {
            vec![(2, "NOTHING HEARD FROM YOUR FRIEND'S COMPUTER".into())]
        } else {
            Vec::new()
        };
        let over = net.over();
        if over {
            self.net = None;
            game.notes.clear();
        }
        let together = game.sim.mate.is_some() && game.yard.is_none();
        if let Some(why) = back {
            // The shift cannot go on alone.
            let ordering = self.shelf.as_ref().is_some_and(|s| s.mate.is_some());
            self.actions.clear();
            if together || ordering {
                self.open_start();
            }
            self.say(why);
        }
    }
    /// What both players say to each other.
    fn voices(&mut self) {
        let Some((_, app)) = &mut self.session else { return };
        let mut game = app.world_mut().resource_mut::<Game>();
        let shift = self.net.as_ref().is_some_and(Net::playing);
        let crew = &self.shelf.as_ref().filter(|s| s.mate.is_some()).unwrap_or(&game.sim).crew;
        let able = !crew.lost && !crew.health.out();
        let packets = self.mic.step(able, shift, self.talks);
        game.spoken = None;
        game.voices.clear();
        let Some(net) = self.net.as_mut().filter(|_| shift) else { return };
        packets.iter().for_each(|p| net.say(p));
        if let Some(why) = self.mic.trouble() {
            game.sim.notify(why);
        }
        for samples in net.said() {
            let loud = (samples.iter().map(|x| x * x).sum::<f32>() / samples.len() as f32).sqrt();
            self.mouth += ((loud * 3.5).min(0.5) - self.mouth) * 0.5;
            self.ears.said(samples);
        }
        let how = |on_air: bool, suited: bool| match (on_air, suited) {
            (false, _) => "IN THE ROOM",
            (true, true) => "RADIO",
            (true, false) => "SHIP SPEAKERS",
        };
        let heard = self.ears.talking();
        if let Some(on_air) = heard {
            game.spoken = Some(self.mouth);
            if on_air {
                let way = how(true, game.sim.crew.suited || game.sim.synth());
                game.voices.push((3, format!("YOUR FRIEND   /   {way}")));
            }
        }
        if self.mic.talking() {
            let m = game.sim.mate.as_ref();
            let suited = m.is_some_and(|m| m.crew.suited || m.look.is_some_and(|l| l.machine()));
            let way = how(self.ears.apart(), suited);
            game.voices.push((4, format!("YOU ARE TALKING   /   {way}")));
        }
    }
    /// Keep up with the clock and the network, and draw a picture if anyone can see.
    fn frame(&mut self) {
        self.network();
        self.voices();
        if let Some(n) = self.net.as_ref().filter(|n| n.playing()) {
            self.record.crew(n.clock(), n.behind(), self.hidden);
        }
        let Some((window, app)) = &mut self.session else {
            return;
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        if game.yard.is_some() {
            // It all has a price.
            if let Some(s) = self.shelf.as_ref().filter(|s| s.job.is_some()) {
                let bank = s.job.as_ref().map_or(0., |j| j.bank);
                let Some(b) = game.yard.as_ref().map(|e| s.quote(&e.design)) else { return };
                let bill = b.total();
                let style = if bill > bank { 5 } else { 3 };
                let text = format!("ENTER ORDERS THIS FOR {bill:.0} CR   /   YOU HAVE {bank:.0}");
                let ours = ["BILL ", "ENTER ORDERS", "FREE "];
                game.notes.retain(|n| !ours.iter().any(|o| n.1.starts_with(o)));
                game.notes.extend([(4, b.items()), (style, text)]);
                let name = |id: &&str| nominal::modules::find(id).map_or("", |m| m.name);
                let spares: Vec<_> = s.spares().iter().map(|(id, n)| format!("{n} {}", name(id))).collect();
                if !spares.is_empty() {
                    let text = format!("FREE   {}", spares.join("   "));
                    game.notes.push((3, text.chars().take(40).collect()));
                }
            }
            drop(game);
            // The other player does not wait.
            let now = Instant::now();
            let together = self.net.as_ref().is_some_and(Net::playing);
            if let Some(s) = self.shelf.as_mut().filter(|_| together) {
                let pace = self.net.as_ref().map_or(1., Net::pace);
                self.accum += (now - self.last).as_secs_f32().min(0.15) * pace;
                run(
                    &mut self.net,
                    &mut self.accum,
                    &mut self.actions,
                    s,
                    &mut [0.; 2],
                    |_, _| Input::default(),
                );
            }
            self.last = now;
            self.record.pause();
            if !self.hidden {
                app.update();
                window.request_redraw();
            }
            return;
        }
        // Nothing shows for a tap.
        game.held = self.pressed.as_ref().and_then(|(_, since, [_, held])| {
            let t = (since.elapsed().as_secs_f32() - TAP) / (HOLD - TAP);
            (t > 0.).then_some((*held, t))
        });
        {
            let Game { nav, sim, .. } = &mut *game;
            for a in nav.wants.drain(..) {
                act_on(sim, a, self.net.as_ref().is_some_and(Net::playing).then_some(&mut self.actions));
            }
            // The keys work the pages there.
            if chart::open(sim) {
                self.keys.retain(|k| matches!(k, K::AltLeft | K::AltRight));
            }
        }
        let s = &mut game.sim;
        let now = Instant::now();
        let pace = self.net.as_ref().map_or(1., Net::pace);
        self.accum += (now - self.last).as_secs_f32().min(0.15) * pace;
        let dt = (now - self.last).as_secs_f32().min(0.15);
        self.last = now;
        let key = |k| self.keys.contains(&k) as i32 as f32;
        let trigger = self.grab && (self.held || key(K::KeyF) > 0.);
        let button = self.grab && self.held;
        self.loose &= matches!(s.mode, Mode::Console(Role::Bridge | Role::Nav));
        let loose = self.loose;
        let axes = Vec3::new(
            key(K::KeyD) - key(K::KeyA),
            key(K::Space) - key(K::KeyC),
            key(K::KeyS) - key(K::KeyW),
        );
        let roll = key(K::KeyQ) - key(K::KeyE);
        let fast = key(K::ShiftLeft) > 0.;
        // The body stays as it is while the camera flies about.
        let free = s.flying_free();
        if free {
            let turn = std::mem::take(&mut self.turn);
            s.fly_free(dt, axes, roll, fast, turn);
        }
        let input = |s: &Sim, a: [f32; 2]| Input {
            axes,
            roll,
            brake: key(K::KeyX) > 0.,
            fast,
            look: loose || key(K::AltLeft) + key(K::AltRight) > 0.,
            // F also takes a gun, so it only works tools on foot.
            trigger: if s.mode == Mode::Suit {
                trigger
            } else {
                button
            },
            turn: [
                a[0] + (key(K::ArrowRight) - key(K::ArrowLeft)) * DT * 1.3,
                a[1] + (key(K::ArrowDown) - key(K::ArrowUp)) * DT * 1.3,
            ],
        };
        let controls = |s: &Sim, a| if free { Input::default() } else { input(s, a) };
        let together = self.net.as_ref().is_some_and(Net::playing);
        let queue = together.then_some(&mut self.actions);
        wear(s, &mut self.look, &mut self.sent, queue);
        // Keys that were let go of while the game was not in front do nothing.
        self.pressed.take_if(|p| !self.keys.contains(&p.0));
        if let Some((.., [_, held])) = self.pressed.take_if(|p| p.1.elapsed().as_secs_f32() > HOLD) {
            act_on(s, held, together.then_some(&mut self.actions));
        }
        let begun = Instant::now();
        let (ticks, waited) = run(
            &mut self.net,
            &mut self.accum,
            &mut self.actions,
            s,
            &mut self.turn,
            controls,
        );
        let step = begun.elapsed().as_secs_f32() * 1e3;
        if std::mem::take(&mut s.desk) {
            drop(game);
            self.open_yard();
            return;
        }
        if self.hidden {
            self.record.pause();
            return;
        }
        self.ears.step(s);
        // The dead look over the shoulder of whoever is left.
        let haunting = s.haunting();
        // This side's own controls show at once, however long they take to come back.
        let ahead = self.net.as_ref().filter(|n| n.playing());
        let ahead = ahead.map(|n| s.foresee(n.pending()));
        if haunting {
            s.swap_crew();
        }
        s.follow(Some(dt));
        drop(game);
        let begun = Instant::now();
        app.update();
        if haunting {
            app.world_mut().resource_mut::<Game>().sim.swap_crew();
        }
        if let Some(now) = ahead {
            app.world_mut().resource_mut::<Game>().sim.recall(now);
        }
        let work = Work {
            ticks,
            step,
            draw: begun.elapsed().as_secs_f32() * 1e3,
            screen: app.world().resource::<Gpu>().waited,
            waited,
        };
        let s = &app.world().resource::<Game>().sim;
        if s.paused {
            // Hidden windows are not drawn.
            self.record.pause();
        } else {
            let net = self.net.as_ref().filter(|n| n.playing());
            self.record.frame(work, s, net.map(Net::clock));
        }
        window.request_redraw();
    }
    /// Shipyard input. The simulation is not stepped while it is open.
    fn yard_event(&mut self, event: &WindowEvent) {
        let work = matches!(self.open, Open::Yard(_));
        let Some((window, app)) = &mut self.session else {
            return;
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        let Some(e) = &mut game.yard else { return };
        let mut after = After::Stay;
        let before = e.design.parts.len() + e.design.gear.len();
        if matches!(event, WindowEvent::MouseInput { state: ElementState::Pressed, .. }) {
            self.ears.click("menu_click");
        }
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
                } else if e.first.is_some() {
                    let spot = place(window, now).map(glyph);
                    e.hover(spot.and_then(|(x, y)| e.control(x, y)));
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
                        (MouseButton::Left, Some(Hit::Line(Line::Back))) => e.leave_shelf(),
                        (MouseButton::Left, Some(Hit::Line(Line::Item(k)))) => e.stock(k, true),
                        (MouseButton::Right, Some(Hit::Line(Line::Item(k)))) => e.stock(k, false),
                        (MouseButton::Left, Some(Hit::Search)) => e.typing = true,
                        (MouseButton::Left, Some(Hit::Act(a))) => after = act(e, a, work),
                        _ if e.first.is_some() => {}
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
                let over = over && e.first.is_none();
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
                if let Some(code) = self.net.as_ref().and_then(Net::code) {
                    if k == K::KeyC && !e.typing {
                        e.message = match copy(code) {
                            true => "COPIED THE CODE   /   SEND IT TO YOUR FRIEND".into(),
                            false => format!("COULD NOT COPY   /   THE CODE IS {code}"),
                        };
                        return;
                    }
                }
                // A code is made of the same keys as the shortcuts.
                if let Some(n) = self.net.as_mut().filter(|n| n.searching() && !e.typing) {
                    match k {
                        K::KeyV if self.command => {
                            if let Some(text) = pasted() {
                                n.paste(&text);
                            }
                            return;
                        }
                        K::Escape => {
                            self.net = None;
                            e.message = "LEFT THE CREW".into();
                            return;
                        }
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
                    let part = |c: char| c.is_ascii_alphanumeric() || ".:-".contains(c);
                    if !text.is_empty() && text.chars().all(part) {
                        for c in text.chars() {
                            n.typed(Some(c));
                        }
                        return;
                    }
                }
                match k {
                    // Before a run there is only a ship to pick.
                    _ if e.first.is_some() => match k {
                        _ if event.repeat => {}
                        K::ArrowUp => e.mark(-1),
                        K::ArrowDown => e.mark(1),
                        K::ArrowLeft => e.browse(-1),
                        K::ArrowRight => e.browse(1),
                        K::Digit1 => e.act(Act::Ship(0)),
                        K::Digit2 => e.act(Act::Ship(1)),
                        K::Digit3 => e.act(Act::Ship(2)),
                        K::KeyH => after = After::Host,
                        K::KeyJ => after = After::Join,
                        K::KeyG => after = After::Range,
                        K::Enter | K::NumpadEnter => {
                            // With a crew it only ever begins.
                            let line = if self.net.is_some() { 0 } else { e.marked };
                            after = act(e, START[line].act, work);
                        }
                        K::Escape if self.net.take().is_some() => {
                            e.message = "LEFT THE CREW".into();
                        }
                        _ => {}
                    },
                    _ if e.leaving => match k {
                        _ if event.repeat => {}
                        K::KeyY => after = act(e, Act::Gone, work),
                        K::KeyN | K::Escape => e.act(Act::Stay),
                        _ => {}
                    },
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
                    K::KeyI if !event.repeat => e.act(Act::Inspect),
                    K::KeyR => e.act(Act::Turn),
                    K::KeyT => e.act(Act::Tip),
                    K::KeyZ => e.act(Act::Undo),
                    K::KeyV => e.act(Act::Cut),
                    _ if event.repeat => {}
                    K::KeyN => e.act(Act::Preset),
                    K::KeyP => e.act(Act::Style),
                    K::KeyO => e.act(Act::Works),
                    K::KeyG => e.act(Act::Run),
                    K::KeyF => e.act(Act::Factory),
                    K::Backspace => e.act(Act::Clear),
                    K::Delete | K::KeyX => e.remove(),
                    K::Enter | K::NumpadEnter | K::F2 => after = act(e, Act::Launch, work),
                    K::Escape => after = act(e, Act::Leave, work),
                    _ => {}
                }
            }
            _ => {}
        }
        let parts = e.design.parts.len() + e.design.gear.len();
        // More at once is another ship.
        if before.abs_diff(parts) == 1 {
            self.ears.click(if parts > before { "yard_place" } else { "yard_remove" });
        }
        // Somebody works on a file. There is no game to go back to.
        if let Open::Yard(path) = &self.open {
            match after {
                After::Stay => {}
                After::Stock => self.done = true,
                After::Host | After::Join | After::Range | After::Quit => {}
                After::Fly => {
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    e.message = match crate::workshop::put(path, &e.design.to_text()) {
                        Err(why) => format!("NOT SAVED   /   {why}").to_uppercase(),
                        Ok(()) => match e.design.ready() {
                            Ok(()) => format!("SAVED {name}"),
                            Err(why) => format!("SAVED {name}   /   IT CANNOT FLY: {why}"),
                        },
                    };
                }
            }
            return;
        }
        let next = match after {
            After::Stay => return,
            After::Quit => {
                self.done = true;
                return;
            }
            After::Range if self.net.is_some() => {
                e.message = "LEAVE THE CREW FIRST   /   ESC".into();
                return;
            }
            After::Range => {
                use nominal::range::{Arm, Setup};
                match Sim::begin_range(Setup::new(Arm::all()[0], "armed_raider"), None) {
                    Ok((mut sim, _)) => {
                        sim.notify("F2 TWICE GOES BACK TO THE MENU");
                        sim
                    }
                    Err(why) => {
                        e.message = why.to_uppercase();
                        return;
                    }
                }
            }
            After::Host | After::Join => {
                let host = matches!(after, After::Host);
                drop(game);
                self.open_lobby(host);
                return;
            }
            // During a shift the order goes to both computers, a bit at a time.
            After::Fly | After::Stock if self.net.as_ref().is_some_and(Net::playing) => {
                let Some(sim) = self.shelf.take() else { return };
                if matches!(after, After::Fly) {
                    let text = e.design.to_text();
                    self.actions.extend(text.as_bytes().chunks(4).map(|c| {
                        let mut four = [0; 4];
                        four[..c.len()].copy_from_slice(c);
                        Action::Paper(four)
                    }));
                    self.actions.push(Action::Order);
                }
                self.close_yard(sim);
                return;
            }
            // With a friend connected, both go.
            After::Fly if self.net.as_ref().is_some_and(Net::linked) => {
                let net = self.net.as_mut().unwrap();
                if net.me() == 1 {
                    e.message = "THE HOST BEGINS THE SHIFT   /   YOU GO ALONG".into();
                    return;
                }
                let offer = (!net.is_ready()).then_some(&e.design);
                net.set_ready(offer);
                return;
            }
            After::Fly if self.net.is_some() => {
                self.net = None;
                e.message = "LEFT THE CREW   /   AGAIN TO GO ON ALONE".into();
                return;
            }
            After::Fly => match self.shelf.take() {
                Some(mut sim) => match sim.refit(&e.design) {
                    Ok(()) => sim,
                    Err(why) => {
                        e.message = why.into();
                        self.shelf = Some(sim);
                        return;
                    }
                },
                None => {
                    let mut sim = self.open.sim(&e.design);
                    sim.help = !std::mem::replace(&mut self.greeted, true);
                    sim
                }
            },
            After::Stock => match self.shelf.take() {
                Some(sim) => sim,
                None => return,
            },
        };
        self.close_yard(next);
    }
}
/// Catch up with the clock. With a friend, both computers run the game in step.
/// `turn` is how far the mouse has moved, and `input` makes controls of that.
/// Returns how many ticks went by, and whether nothing has come from the friend.
fn run(
    net: &mut Option<Net>,
    accum: &mut f32,
    actions: &mut Vec<Action>,
    s: &mut Sim,
    turn: &mut [f32; 2],
    input: impl Fn(&Sim, [f32; 2]) -> Input,
) -> (u32, bool) {
    let mut ticks = 0;
    while *accum >= DT {
        *accum -= DT;
        let now = input(s, *turn);
        let Some(net) = net.as_mut().filter(|n| n.playing()) else {
            *turn = [0.; 2];
            s.step(now);
            ticks += 1;
            continue;
        };
        ticks += net.advance(s, || {
            *turn = [0.; 2];
            let n = actions.len().min(BUSY);
            Frame {
                input: now,
                actions: actions.drain(..n).collect(),
            }
        }) as u32;
    }
    (
        ticks,
        net.as_ref()
            .is_some_and(|n| n.playing() && n.stalled() > 0.1),
    )
}
/// What the pasteboard holds, and putting something there.
fn pasted() -> Option<String> {
    let out = std::process::Command::new("pbpaste").output().ok()?;
    String::from_utf8(out.stdout).ok()
}
fn copy(text: &str) -> bool {
    use std::{io::Write, process};
    let mut go = process::Command::new("pbcopy");
    let Ok(mut child) = go.stdin(process::Stdio::piped()).spawn() else {
        return false;
    };
    let sent = child.stdin.take().map(|mut i| i.write_all(text.as_bytes()));
    child.wait().is_ok_and(|s| s.success()) && sent.is_some_and(|r| r.is_ok())
}
/// Ask macOS not to slow the game down while its window is out of sight. A friend
/// may be playing on.
fn stay_awake() {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
        // User initiated, but the computer may still go to sleep.
        let how = NSActivityOptions(0x00FF_FFFF & !(1 << 20));
        let why = NSString::from_str("Playing with a friend");
        let info = NSProcessInfo::processInfo();
        // It lasts for as long as this is kept.
        // SAFETY: both arguments are valid, and nothing ends the activity.
        std::mem::forget(unsafe { info.beginActivityWithOptions_reason(how, &why) });
    }
}
/// What is written on a key of the sensor station.
fn cap(k: K) -> Option<&'static str> {
    Some(match k {
        K::Enter | K::NumpadEnter => "ENTER",
        K::Escape => "ESC",
        K::ArrowRight | K::ArrowDown | K::Tab => "NEXT",
        K::ArrowLeft | K::ArrowUp => "PREV",
        K::KeyC => "C",
        K::KeyF => "F",
        K::KeyG => "G",
        K::KeyI => "I",
        K::KeyO => "O",
        K::KeyR => "R",
        K::KeyV => "V",
        K::KeyX => "X",
        K::Digit1 => "1",
        K::Digit2 => "2",
        K::Digit3 => "3",
        K::Digit4 => "4",
        K::Digit5 => "5",
        K::Digit6 => "6",
        K::Minus | K::NumpadSubtract => "-",
        K::Equal | K::NumpadAdd => "+",
        _ => return None,
    })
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
    /// The game and the network go on behind other windows, without a picture.
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        if self.hidden && self.session.is_some() {
            self.frame();
            e.set_control_flow(ControlFlow::WaitUntil(Instant::now() + UNSEEN));
        } else {
            e.set_control_flow(ControlFlow::Wait);
        }
    }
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
                if let Some((w, app)) = &mut self.session {
                    let mut game = app.world_mut().resource_mut::<Game>();
                    let Game { nav, sim, yard, .. } = &mut *game;
                    let look = self.loose || self.keys.contains(&K::AltLeft) || self.keys.contains(&K::AltRight);
                    if yard.is_none() && chart::open(sim) && !look {
                        // As far as any other cursor would go.
                        let size = w.inner_size().to_logical::<f64>(w.scale_factor());
                        let tall = size.height.min(size.width * 9. / 16.).max(1.);
                        let turn = nav.slide([(x / tall) as f32, (y / tall) as f32]);
                        self.turn[0] += turn[0];
                        self.turn[1] += turn[1];
                        return;
                    }
                }
                self.turn[0] += x as f32 * 0.00225;
                self.turn[1] += y as f32 * 0.00225;
            }
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                e.exit();
                return;
            }
            // Drawing to a window nobody can see waits for a second each time.
            WindowEvent::Occluded(hidden) => {
                self.hidden = hidden;
                if let Some((w, _)) = &self.session {
                    w.request_redraw();
                }
                return;
            }
            WindowEvent::ModifiersChanged(m) => {
                self.command = m.state().super_key();
                self.shift = m.state().shift_key();
                return;
            }
            _ => {}
        }
        // Let AppKit attach the window before configuring its CAMetalLayer.
        if self.pending.is_some() && !self.failed && matches!(event, WindowEvent::RedrawRequested) {
            let w = self.pending.as_ref().unwrap().clone();
            let initialized = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut app = setup(Some(w.clone()), self.width, 0, self.open.sim(&starter(0)));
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
                    if matches!(self.open, Open::Yard(_)) {
                        self.open_yard();
                    } else if matches!(self.open, Open::Game) {
                        self.open_start();
                        match self.lobby.take() {
                            Some(Some(a)) if !a.is_empty() => self.net = Some(Net::join(&a)),
                            Some(to) => self.open_lobby(to.is_none()),
                            None => {}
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
            if !self.hidden {
                self.frame();
            }
            return;
        }
        let Some((window, app)) = &mut self.session else {
            return;
        };
        let mut game = app.world_mut().resource_mut::<Game>();
        let together = self.net.as_ref().is_some_and(Net::playing);
        if let WindowEvent::KeyboardInput { event: key, .. } = &event {
            let pressed = key.state.is_pressed() && !key.repeat;
            if key.state.is_pressed() && self.grab && game.sim.range.is_some() {
                let shift = self.keys.contains(&K::ShiftLeft) || self.keys.contains(&K::ShiftRight);
                if let PhysicalKey::Code(k) = key.physical_key {
                    // Arrows repeat while they are held.
                    // From the main menu, F2 goes back there. F5 begins again as well.
                    let back = k == K::F2 && matches!(self.open, Open::Game);
                    let known = range_key(k, shift).filter(|k| !back && (pressed || k.1));
                    if let Some((k, _)) = known {
                        if let Some(next) = game.sim.range_key(k) {
                            game.replace(next);
                        }
                        return;
                    }
                }
            }
            if pressed && key.physical_key == PhysicalKey::Code(K::F10) {
                e.exit();
                return;
            }
            if pressed && game.yard.is_none() {
                match key.physical_key {
                    // The desk itself is on the station. This saves the walk.
                    PhysicalKey::Code(K::KeyB) => {
                        if let Err(why) = game.sim.berthed() {
                            game.sim.notify(why);
                            return;
                        }
                        drop(game);
                        self.open_yard();
                        return;
                    }
                    PhysicalKey::Code(K::F2) => {
                        let sure = self.leaving.is_some_and(|t| t.elapsed().as_secs() < 3);
                        if !sure {
                            self.leaving = Some(Instant::now());
                            game.sim.notify(if together {
                                "PRESS F2 AGAIN TO END THE SHIFT FOR BOTH"
                            } else {
                                "PRESS F2 AGAIN FOR THE MAIN MENU"
                            });
                            return;
                        }
                        self.leaving = None;
                        if together {
                            self.net.as_mut().unwrap().leave();
                            return;
                        }
                        if matches!(self.open, Open::Game) {
                            drop(game);
                            self.open_start();
                            return;
                        }
                        let design = game.sim.home().0.cloned();
                        game.replace(self.open.sim(&design.unwrap_or_else(|| starter(0))));
                        return;
                    }
                    _ => {}
                }
            }
        }
        if game.yard.is_some() {
            match event {
                // Resizing is shared with flight, below.
                WindowEvent::Resized(_) => {}
                _ => {
                    drop(game);
                    self.yard_event(&event);
                    if self.done {
                        e.exit();
                    }
                    return;
                }
            }
        }
        // These work at every desk.
        if let WindowEvent::KeyboardInput { event: key, .. } = &event {
            if key.physical_key == PhysicalKey::Code(K::KeyY) {
                self.talks = key.state.is_pressed() && self.grab;
                return;
            }
            if key.physical_key == PhysicalKey::Code(K::KeyM) && key.state.is_pressed() && !key.repeat && self.grab {
                self.mic.change();
                game.sim.notify(format!("VOICE   /   {}", self.mic.when.name()));
                return;
            }
        }
        if self.grab && chart::open(&game.sim) {
            let Game { nav, sim, .. } = &mut *game;
            match &event {
                WindowEvent::KeyboardInput { event: key, .. } if key.state.is_pressed() => {
                    let PhysicalKey::Code(k) = key.physical_key else { return };
                    // Pictures, the help and the like are the same everywhere.
                    if !matches!(k, K::KeyP | K::F1 | K::F5 | K::AltLeft | K::AltRight) {
                        if let Some(name) = cap(k).filter(|_| !key.repeat) {
                            nav.key(sim, name);
                        }
                        return;
                    }
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    nav.zoom(sim, match delta {
                        MouseScrollDelta::LineDelta(_, y) => *y,
                        MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.,
                    });
                    return;
                }
                WindowEvent::MouseInput { state, button, .. } => {
                    if sim.glancing() {
                        nav.rest();
                        if *button == MouseButton::Left && state.is_pressed() {
                            nav.touch(sim);
                        }
                    } else if *button == MouseButton::Left {
                        nav.more = self.shift;
                        nav.button(sim, state.is_pressed());
                    }
                    // It may have been down since before.
                    self.held = false;
                    return;
                }
                _ => {}
            }
        }
        let s = &mut game.sim;
        match event {
            WindowEvent::CloseRequested => e.exit(),
            WindowEvent::Focused(false) => {
                self.keys.clear();
                self.talks = false;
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
                    let alt = matches!(k, K::AltLeft | K::AltRight);
                    if alt && !event.repeat {
                        let short = |t: Instant| t.elapsed().as_secs_f32() < 0.3;
                        if event.state.is_pressed() {
                            self.tapped = Some(Instant::now());
                        } else if self.tapped.take().is_some_and(short) && self.grab {
                            self.loose = !self.loose;
                        }
                    }
                    if !event.state.is_pressed() {
                        self.keys.remove(&k);
                        if let Some((.., [tap, _])) = self.pressed.take_if(|p| p.0 == k) {
                            if self.grab {
                                act_on(&mut game.sim, tap, together.then_some(&mut self.actions));
                            }
                        }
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
                            // With a gun in hand it changes magazines instead.
                            K::KeyV if s.flying_free() => {}
                            K::KeyV if s.mode != Mode::Suit || s.weapon().is_none() => {
                                game.leak_vision = !game.leak_vision;
                                let on = if game.leak_vision { "ON" } else { "OFF" };
                                game.sim.notify(format!("LEAK VISION   /   {on}"));
                            }
                            K::F5 if !together && !matches!(self.open, Open::Game) => {
                                let design = s.home().0.cloned();
                                game.replace(self.open.sim(&design.unwrap_or_else(|| starter(0))));
                            }
                            K::KeyP => {
                                let shift = [K::ShiftLeft, K::ShiftRight];
                                let bare = shift.iter().any(|k| self.keys.contains(k));
                                drop(game);
                                let mut gpu = app.world_mut().resource_mut::<Gpu>();
                                gpu.snapshots.take(bare);
                                return;
                            }
                            K::Tab => game.overlay = !game.overlay,
                            K::KeyO => s.toggle_onlook(),
                            K::KeyU => {
                                s.toggle_free();
                                self.held = false;
                                self.turn = [0.; 2];
                            }
                            // Everything else is for the body, which is left alone.
                            _ if s.flying_free() => {}
                            _ => {
                                use nominal::wardrobe::{BACK, DOWN, ON, UP};
                                let action = match k {
                                    K::KeyW | K::ArrowUp if s.mirror.is_some() => Action::Draw(UP),
                                    K::KeyS | K::ArrowDown if s.mirror.is_some() => Action::Draw(DOWN),
                                    K::KeyA | K::ArrowLeft if s.mirror.is_some() => Action::Draw(BACK),
                                    K::KeyD | K::ArrowRight if s.mirror.is_some() => Action::Draw(ON),
                                    K::KeyF => Action::Interact,
                                    K::KeyG => Action::Hatch,
                                    K::KeyZ => Action::Assist,
                                    K::KeyR => Action::Spin,
                                    K::KeyT => Action::Lock,
                                    K::KeyH => Action::Follow,
                                    K::KeyL => Action::Lamp,
                                    K::KeyV => Action::Reload,
                                    K::KeyN => Action::Path,
                                    K::KeyJ => Action::Exit,
                                    K::F8 => Action::Prick,
                                    K::F9 => Action::Refill,
                                    K::Digit1 => Action::Draw(1),
                                    K::Digit2 => Action::Draw(2),
                                    K::Digit3 => Action::Draw(3),
                                    K::Digit4 => Action::Draw(4),
                                    K::Digit5 => Action::Draw(5),
                                    K::Digit6 => Action::Draw(6),
                                    K::Digit7 => Action::Draw(7),
                                    _ => return,
                                };
                                // On foot these wait for what the finger does.
                                let held = match action {
                                    _ if s.mode != Mode::Suit || s.mirror.is_some() || s.talk.is_some() => None,
                                    Action::Spin => Some(Action::Drop),
                                    Action::Draw(n) if s.aimed_item().is_some() => Some(Action::Trade(n)),
                                    _ => None,
                                };
                                if let Some(held) = held {
                                    let was = self.pressed.replace((k, Instant::now(), [action, held]));
                                    if let Some((.., [tap, _])) = was {
                                        act_on(s, tap, together.then_some(&mut self.actions));
                                    }
                                    return;
                                }
                                act_on(s, action, together.then_some(&mut self.actions));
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
                if self.grab && s.flying_free() {
                    s.pace_free(n);
                } else if self.grab {
                    let by = Action::Wheel(n);
                    act_on(s, by, together.then_some(&mut self.actions));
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
                } else if s.flying_free() {
                    // Clicks are for the hands as well.
                } else if button == MouseButton::Middle {
                    act_on(s, Action::Snap, together.then_some(&mut self.actions));
                } else if matches!(button, MouseButton::Left | MouseButton::Right) {
                    let action = if button == MouseButton::Left {
                        self.held = true;
                        Action::Primary
                    } else {
                        Action::Secondary
                    };
                    act_on(s, action, together.then_some(&mut self.actions));
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => self.held = false,
            _ => {}
        }
    }
}
