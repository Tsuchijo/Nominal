//! Two games on one network. The host announces itself, the guest finds it, and
//! from then on they trade ship designs and controls over one connection. Neither
//! moves past a tick until it has the other's controls for it.
use crate::{
    coop::{mix, Frame},
    parts::Design,
    sim::{Sim, DT},
};
use std::{
    collections::VecDeque,
    io::{self, ErrorKind, Read, Write},
    net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    sync::{
        mpsc::{channel, Receiver, TryRecvError},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
/// Where the host listens, and where guests listen for its announcements.
pub const PORT: u16 = 47610;
const HAIL: u16 = 47611;
const NAME: &[u8; 8] = b"NOMINAL\x01";
/// Longest message either side accepts.
const MOST: usize = 256 * 1024;
/// Seconds of silence before the other side counts as gone.
const PATIENCE: f32 = 10.;
/// Ticks between comparisons of the two simulations.
const CHECK: u32 = 60;
/// Same number, same simulation: sources, extra modules and processor.
pub fn build() -> u64 {
    let modules = crate::modules::catalog().print.to_le_bytes();
    let base = mix(0, env!("NOMINAL_BUILD").as_bytes());
    mix(mix(base, &modules), std::env::consts::ARCH.as_bytes())
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Hello,
    Ping,
    Pong,
    Ready,
    Start,
    Frame,
    Check,
    End,
}
impl Kind {
    fn read(n: u8) -> Option<Self> {
        use Kind::*;
        [Hello, Ping, Pong, Ready, Start, Frame, Check, End]
            .into_iter()
            .find(|k| *k as u8 == n)
    }
}
pub enum Event {
    /// Both are ready. The host's ship, which both are on, and the number their
    /// wrecks are made from.
    Begin(Box<Design>, u32),
    /// Back to the shipyard, still connected.
    Ended(String),
    /// The connection is gone, or never came about.
    Lost(String),
}
enum Post {
    Letter(Kind, Vec<u8>),
    /// Seconds there and back.
    Trip(f32),
    Gone(String),
}
/// An open connection. A thread reads it, and answers pings even while the game
/// is busy.
struct Wire {
    stream: Arc<Mutex<TcpStream>>,
    raw: TcpStream,
    post: Receiver<Post>,
    epoch: Instant,
    heard: Instant,
    pinged: Instant,
    trips: VecDeque<f32>,
}
fn send(w: &Mutex<TcpStream>, kind: Kind, body: &[u8]) -> io::Result<()> {
    let mut out = ((body.len() + 1) as u32).to_le_bytes().to_vec();
    out.push(kind as u8);
    out.extend(body);
    w.lock().unwrap().write_all(&out)
}
fn receive(r: &mut TcpStream) -> io::Result<(Kind, Vec<u8>)> {
    let mut size = [0; 4];
    r.read_exact(&mut size)?;
    let size = u32::from_le_bytes(size) as usize;
    if !(1..=MOST).contains(&size) {
        return Err(ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; size];
    r.read_exact(&mut body)?;
    let kind = Kind::read(body.remove(0)).ok_or(ErrorKind::InvalidData)?;
    Ok((kind, body))
}
impl Wire {
    fn new(raw: TcpStream) -> io::Result<Self> {
        raw.set_nonblocking(false)?;
        raw.set_nodelay(true)?;
        raw.set_write_timeout(Some(Duration::from_secs(2)))?;
        let stream = Arc::new(Mutex::new(raw.try_clone()?));
        let mut reader = raw.try_clone()?;
        let reply = stream.clone();
        let (out, post) = channel();
        let epoch = Instant::now();
        thread::spawn(move || loop {
            let letter = match receive(&mut reader) {
                Ok((Kind::Ping, body)) => {
                    let _ = send(&reply, Kind::Pong, &body);
                    continue;
                }
                Ok((Kind::Pong, body)) => {
                    let then = body.try_into().map_or(0, u64::from_le_bytes);
                    let now = epoch.elapsed().as_micros() as u64;
                    Post::Trip(now.saturating_sub(then) as f32 * 1e-6)
                }
                Ok((kind, body)) => Post::Letter(kind, body),
                Err(e) => Post::Gone(match e.kind() {
                    ErrorKind::InvalidData => "THE OTHER GAME SENT NONSENSE".into(),
                    _ => "YOUR FRIEND DISCONNECTED".into(),
                }),
            };
            let last = matches!(letter, Post::Gone(_));
            if out.send(letter).is_err() || last {
                return;
            }
        });
        let w = Self {
            stream,
            raw,
            post,
            epoch,
            heard: epoch,
            pinged: epoch,
            trips: VecDeque::new(),
        };
        w.send(Kind::Hello, &build().to_le_bytes());
        Ok(w)
    }
    /// A failure shows up on the reading side soon enough.
    fn send(&self, kind: Kind, body: &[u8]) {
        if send(&self.stream, kind, body).is_err() {
            let _ = self.raw.shutdown(Shutdown::Both);
        }
    }
    /// The slowest recent round trip, in seconds.
    fn trip(&self) -> f32 {
        self.trips.iter().copied().fold(0., f32::max)
    }
}
impl Drop for Wire {
    fn drop(&mut self) {
        let _ = self.raw.shutdown(Shutdown::Both);
    }
}
enum Stage {
    Hosting {
        listener: TcpListener,
        hail: Option<UdpSocket>,
        next: Instant,
    },
    Searching {
        ear: Option<UdpSocket>,
        trying: Option<Receiver<Result<TcpStream, String>>>,
        /// When to call a host that did not answer again.
        again: Option<Instant>,
    },
    Linked(Wire),
    Over,
}
/// A shift in progress.
struct Match {
    now: u32,
    delay: usize,
    mine: VecDeque<Frame>,
    theirs: VecDeque<Frame>,
    /// How far each side thinks it is ahead of the other, in ticks.
    lead: [i32; 2],
    checks: [VecDeque<(u32, u64)>; 2],
    moved: Instant,
}
pub struct Net {
    stage: Stage,
    host: bool,
    /// The other side runs the same build.
    met: bool,
    round: u8,
    /// Designs of the host and the guest, once they are ready.
    ready: [Option<String>; 2],
    shift: Option<Match>,
    events: Vec<Event>,
    /// Address typed so far while looking for a host.
    pub address: String,
    note: String,
}
/// This computer's address on the local network. Sends nothing.
pub fn own_address() -> Option<IpAddr> {
    let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    Some(s.local_addr().ok()?.ip())
}
impl Net {
    fn new(stage: Stage, host: bool) -> Self {
        Self {
            stage,
            host,
            met: false,
            round: 0,
            ready: [None, None],
            shift: None,
            events: Vec::new(),
            address: String::new(),
            note: String::new(),
        }
    }
    /// Wait for a guest. Port 0 picks any free one.
    pub fn host(port: u16) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, port))?;
        listener.set_nonblocking(true)?;
        let hail = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok();
        let hail = hail.filter(|s| s.set_broadcast(true).is_ok());
        let next = Instant::now();
        Ok(Self::new(
            Stage::Hosting {
                listener,
                hail,
                next,
            },
            true,
        ))
    }
    /// Look for a host, and join the first one with the same build.
    pub fn search() -> Self {
        let ear = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, HAIL)).ok();
        let ear = ear.filter(|s| s.set_nonblocking(true).is_ok());
        Self::new(
            Stage::Searching {
                ear,
                trying: None,
                again: None,
            },
            false,
        )
    }
    /// Join the host at a known address, with or without a port.
    pub fn join(address: &str) -> Self {
        let mut n = Self::search();
        n.address = address.into();
        n.dial();
        n
    }
    /// Try the address that was typed.
    pub fn dial(&mut self) {
        let Stage::Searching { trying, again, .. } = &mut self.stage else {
            return;
        };
        let name = self.address.trim().to_owned();
        if name.is_empty() || trying.is_some() {
            return;
        }
        self.note = format!("CONNECTING TO {name}");
        let full = match name.contains(':') {
            true => name,
            false => format!("{name}:{PORT}"),
        };
        let (out, back) = channel();
        *again = None;
        *trying = Some(back);
        thread::spawn(move || {
            let spot = full.to_socket_addrs().ok().and_then(|mut a| a.next());
            let result = match spot {
                Some(a) => TcpStream::connect_timeout(&a, Duration::from_secs(4))
                    .map_err(|e| format!("NO ANSWER FROM {}   /   {:?}", a.ip(), e.kind())),
                None => Err("THAT IS NOT AN ADDRESS".into()),
            };
            let _ = out.send(result);
        });
    }
    /// Type or delete a character of the address.
    pub fn typed(&mut self, c: Option<char>) {
        match c {
            Some(c) if self.address.len() < 40 => self.address.push(c),
            Some(_) => {}
            None => {
                self.address.pop();
            }
        }
        // No more calls to the old one.
        if let Stage::Searching { again, .. } = &mut self.stage {
            *again = None;
        }
    }
    /// Why the last attempt failed, or what is being tried.
    pub fn note(&self) -> &str {
        &self.note
    }
    pub fn searching(&self) -> bool {
        matches!(self.stage, Stage::Searching { .. })
    }
    /// Port the host listens on.
    pub fn port(&self) -> Option<u16> {
        match &self.stage {
            Stage::Hosting { listener, .. } => Some(listener.local_addr().ok()?.port()),
            _ => None,
        }
    }
    /// Connected to a game that can play this one.
    pub fn linked(&self) -> bool {
        self.met && matches!(self.stage, Stage::Linked(_))
    }
    pub fn playing(&self) -> bool {
        self.shift.is_some()
    }
    /// Crew member at this computer.
    pub fn me(&self) -> usize {
        !self.host as usize
    }
    /// The design this side is ready to fly.
    pub fn is_ready(&self) -> bool {
        self.ready[self.me()].is_some()
    }
    /// Whether this is the ship that was offered.
    pub fn offers(&self, design: &Design) -> bool {
        self.ready[self.me()].as_ref() == Some(&design.to_text())
    }
    /// Nothing more will come of this.
    pub fn over(&self) -> bool {
        matches!(self.stage, Stage::Over)
    }
    fn send(&self, kind: Kind, body: &[u8]) {
        if let Stage::Linked(w) = &self.stage {
            w.send(kind, body);
        }
    }
    /// Say that this side is ready, with the ship it has, or take that back.
    pub fn set_ready(&mut self, design: Option<&Design>) {
        if !self.linked() || self.playing() {
            return;
        }
        let text = design.map(Design::to_text);
        let mut body = vec![self.round];
        body.extend(text.as_deref().unwrap_or_default().bytes());
        self.send(Kind::Ready, &body);
        let me = self.me();
        self.ready[me] = text;
    }
    fn begin(&mut self, delay: usize, seed: u32) {
        let design = self.ready[0].as_deref().and_then(Design::from_text);
        let Some(design) = design.filter(|d| d.ready().is_ok()) else {
            // The two sides no longer agree on what was offered.
            self.finish("COULD NOT READ THE HOST'S SHIP".into());
            return;
        };
        let blank = || std::iter::repeat_with(Frame::default).take(delay).collect();
        self.shift = Some(Match {
            now: 0,
            delay,
            mine: blank(),
            theirs: blank(),
            lead: [0; 2],
            checks: Default::default(),
            moved: Instant::now(),
        });
        self.events.push(Event::Begin(Box::new(design), seed));
    }
    /// Close this shift on both sides and get ready for the next.
    fn finish(&mut self, why: String) {
        self.send(Kind::End, &[self.round]);
        self.wrap_up(why);
    }
    fn wrap_up(&mut self, why: String) {
        self.round = self.round.wrapping_add(1);
        self.shift = None;
        self.ready = [None, None];
        self.events.push(Event::Ended(why));
    }
    /// Leave the shift, but stay connected.
    pub fn leave(&mut self) {
        if self.playing() {
            self.finish("BACK IN THE SHIPYARD   /   THE HOST PRESSES ENTER TO GO AGAIN".into());
        }
    }
    fn lose(&mut self, why: String) {
        self.stage = Stage::Over;
        self.shift = None;
        self.events.push(Event::Lost(why));
    }
    /// Do whatever the network calls for. Never blocks.
    pub fn poll(&mut self) -> Vec<Event> {
        let link = match &mut self.stage {
            Stage::Hosting {
                listener,
                hail,
                next,
            } => {
                if let Some(s) = hail.as_ref().filter(|_| Instant::now() >= *next) {
                    *next = Instant::now() + Duration::from_secs(1);
                    let mut hello = NAME.to_vec();
                    hello.extend(build().to_le_bytes());
                    let port = listener.local_addr().map_or(PORT, |a| a.port());
                    hello.extend(port.to_le_bytes());
                    // The second is for a game on this same computer.
                    for to in [Ipv4Addr::BROADCAST, Ipv4Addr::LOCALHOST] {
                        let _ = s.send_to(&hello, (to, HAIL));
                    }
                }
                listener.accept().ok().map(|a| a.0)
            }
            Stage::Searching { ear, trying, again } => {
                let done = trying.as_ref().and_then(|t| match t.try_recv() {
                    Err(TryRecvError::Empty) => None,
                    Err(_) => Some(Err("COULD NOT CONNECT".into())),
                    Ok(r) => Some(r),
                });
                if done.is_some() {
                    *trying = None;
                }
                let mut b = [0; 64];
                let mut found = None;
                while let Some((n, from)) = ear.as_ref().and_then(|e| e.recv_from(&mut b).ok()) {
                    if n == 18 && b.starts_with(NAME) {
                        let same = b[8..16] == build().to_le_bytes();
                        let port = u16::from_le_bytes([b[16], b[17]]);
                        found = Some((same, format!("{}:{port}", from.ip())));
                    }
                }
                let busy = trying.is_some();
                match done {
                    Some(Ok(s)) => Some(s),
                    other => {
                        if let Some(Err(why)) = other {
                            self.note = why;
                            *again = Some(Instant::now() + Duration::from_secs(2));
                        } else if let Some((same, at)) = found.filter(|_| !busy) {
                            if same {
                                self.address = at;
                                self.dial();
                            } else {
                                self.note = "FOUND A GAME, BUT IT IS A DIFFERENT VERSION".into();
                            }
                        } else if again.is_some_and(|t| Instant::now() > t) {
                            // The host may only be starting up.
                            self.dial();
                        }
                        None
                    }
                }
            }
            _ => None,
        };
        if let Some(s) = link {
            match Wire::new(s) {
                Ok(w) => self.stage = Stage::Linked(w),
                Err(e) => self.lose(format!("COULD NOT CONNECT   /   {:?}", e.kind())),
            }
        }
        self.read_post();
        std::mem::take(&mut self.events)
    }
    fn read_post(&mut self) {
        while let Stage::Linked(w) = &mut self.stage {
            let Ok(post) = w.post.try_recv() else { break };
            w.heard = Instant::now();
            match post {
                Post::Trip(t) => {
                    w.trips.push_back(t);
                    if w.trips.len() > 12 {
                        w.trips.pop_front();
                    }
                }
                Post::Gone(why) => self.lose(why),
                Post::Letter(kind, body) => {
                    if self.open(kind, &body).is_none() {
                        self.lose("THE OTHER GAME SENT NONSENSE".into());
                    }
                }
            }
        }
        if let Stage::Linked(w) = &mut self.stage {
            if w.pinged.elapsed().as_secs_f32() > 0.25 {
                w.pinged = Instant::now();
                w.send(
                    Kind::Ping,
                    &(w.epoch.elapsed().as_micros() as u64).to_le_bytes(),
                );
            }
            if w.heard.elapsed().as_secs_f32() > PATIENCE {
                self.lose("LOST TOUCH WITH YOUR FRIEND".into());
                return;
            }
            // The host decides, a moment after both are ready. A few round trips
            // tell how far ahead controls have to be sent.
            let both = self.ready.iter().all(Option::is_some);
            if self.host && self.met && both && self.shift.is_none() && w.trips.len() > 3 {
                let delay = ((w.trip() * 0.5 / DT).ceil() as usize + 1).clamp(2, 12);
                // Different wrecks every time.
                let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                let seed = clock.map_or(1, |t| t.as_millis() as u32);
                let mut out = vec![self.round, delay as u8];
                out.extend(seed.to_le_bytes());
                self.send(Kind::Start, &out);
                self.begin(delay, seed);
            }
        }
    }
    /// Handle one message. None if it makes no sense.
    fn open(&mut self, kind: Kind, body: &[u8]) -> Option<()> {
        if kind == Kind::Hello {
            if *body != build().to_le_bytes() {
                self.lose("YOUR FRIEND HAS A DIFFERENT VERSION OF THE GAME".into());
            }
            self.met = true;
            return Some(());
        }
        if !self.met {
            return None;
        }
        let (&round, body) = body.split_first()?;
        // Anything left over from an earlier shift.
        if round != self.round {
            return Some(());
        }
        let them = 1 - self.me();
        match kind {
            Kind::Ready if self.shift.is_none() => {
                let text = std::str::from_utf8(body).ok()?;
                let good = Design::from_text(text).is_some_and(|d| d.ready().is_ok());
                self.ready[them] = good.then(|| text.to_owned());
            }
            Kind::Start if !self.host && self.shift.is_none() => {
                let delay = (*body.first()? as usize).clamp(2, 12);
                let seed = u32::from_le_bytes(body.get(1..5)?.try_into().ok()?);
                self.begin(delay, seed);
            }
            Kind::End if self.shift.is_some() => {
                self.wrap_up("YOUR FRIEND WENT BACK TO THE SHIPYARD".into());
            }
            Kind::Frame => {
                let m = self.shift.as_mut()?;
                let (&lead, body) = body.split_first()?;
                // Nobody can be further ahead than this.
                if m.theirs.len() > 2 * m.delay + 2 {
                    return None;
                }
                m.theirs.push_back(Frame::decode(body)?);
                m.lead[1] = lead as i8 as i32;
            }
            Kind::Check => {
                let m = self.shift.as_mut()?;
                let tick = u32::from_le_bytes(body.get(..4)?.try_into().ok()?);
                let hash = u64::from_le_bytes(body.get(4..12)?.try_into().ok()?);
                m.checks[1].push_back((tick, hash));
                self.compare();
            }
            _ => {}
        }
        Some(())
    }
    fn compare(&mut self) {
        let Some(m) = &mut self.shift else { return };
        while let (Some(a), Some(b)) = (m.checks[0].front(), m.checks[1].front()) {
            if a != b {
                let tick = a.0;
                self.finish(format!(
                    "THE TWO GAMES STOPPED AGREEING AT {:.0} S",
                    tick as f32 * DT
                ));
                return;
            }
            m.checks[0].pop_front();
            m.checks[1].pop_front();
        }
    }
    /// How fast to run. Whichever side is ahead eases off, so that neither keeps
    /// bumping into the end of the other's controls.
    pub fn pace(&self) -> f32 {
        match &self.shift {
            Some(m) if m.lead[0] - m.lead[1] > 1 => 0.97,
            _ => 1.,
        }
    }
    /// Ticks this shift has run, and how many of them controls are sent ahead.
    pub fn clock(&self) -> (u32, usize) {
        self.shift.as_ref().map_or((0, 0), |m| (m.now, m.delay))
    }
    /// Seconds since the shift last moved.
    pub fn stalled(&self) -> f32 {
        let since = |m: &Match| m.moved.elapsed().as_secs_f32();
        self.shift.as_ref().map_or(0., since)
    }
    /// Run one tick, if the other side's controls for it are here. `sample` is
    /// asked for controls once per tick. The crew member at this computer is in
    /// front before and after.
    pub fn advance(&mut self, sim: &mut Sim, sample: impl FnOnce() -> Frame) -> bool {
        let me = self.me();
        let round = self.round;
        let Some(m) = &mut self.shift else {
            return false;
        };
        let mut letter = None;
        if m.mine.len() <= m.delay {
            // What they sent last was for this many ticks from their present.
            m.lead[0] = m.delay as i32 - m.theirs.len() as i32;
            let body = sample().encode();
            // Read it back, so both sides use exactly the same numbers.
            m.mine.push_back(Frame::decode(&body).unwrap_or_default());
            let mut out = vec![round, m.lead[0].clamp(-100, 100) as i8 as u8];
            out.extend(body);
            letter = Some(out);
        }
        let ready = !m.theirs.is_empty();
        if ready {
            let mine = m.mine.pop_front().expect("own controls");
            let theirs = m.theirs.pop_front().unwrap();
            m.now += 1;
            m.moved = Instant::now();
            let frames = match me {
                0 => [&mine, &theirs],
                _ => [&theirs, &mine],
            };
            if me == 1 {
                sim.swap_crew();
            }
            sim.step_both(frames);
            let check = (m.now % CHECK == 0).then(|| (m.now, sim.digest()));
            if me == 1 {
                sim.swap_crew();
            }
            if let Some((tick, hash)) = check {
                m.checks[0].push_back((tick, hash));
                let mut out = vec![round];
                out.extend(tick.to_le_bytes());
                out.extend(hash.to_le_bytes());
                self.send(Kind::Check, &out);
            }
        }
        if let Some(out) = letter {
            self.send(Kind::Frame, &out);
        }
        self.compare();
        ready
    }
    /// What to show in the shipyard: a color and a line of text.
    pub fn status(&self) -> Vec<(u32, String)> {
        let mut out = Vec::new();
        match &self.stage {
            Stage::Hosting { .. } => {
                out.push((3, "WAITING FOR A FRIEND TO JOIN".into()));
                if let Some(a) = own_address() {
                    let port = self.port().filter(|p| *p != PORT);
                    let port = port.map_or(String::new(), |p| format!(":{p}"));
                    out.push((4, format!("THEY PRESS J, OR TYPE {a}{port}")));
                }
            }
            Stage::Searching { trying, .. } => {
                out.push((3, "LOOKING FOR A GAME ON THIS NETWORK".into()));
                if trying.is_none() {
                    out.push((4, format!("OR TYPE THE HOST'S ADDRESS: {}_", self.address)));
                }
            }
            Stage::Linked(_) if !self.met => out.push((3, "CONNECTING".into())),
            Stage::Linked(w) => {
                let ping = w.trip() * 1000.;
                out.push(if self.host {
                    (3, format!("YOUR FRIEND IS HERE    PING {ping:.0} MS"))
                } else {
                    (3, format!("YOU ARE IN THE CREW    PING {ping:.0} MS"))
                });
                let go = match (self.host, self.is_ready()) {
                    (true, true) => "WAITING FOR YOUR FRIEND",
                    (true, false) => "YOU BOTH FLY THIS SHIP. PRESS ENTER TO LAUNCH",
                    _ => "YOUR FRIEND PICKS THE SHIP AND LAUNCHES",
                };
                out.push((4, go.into()));
            }
            Stage::Over => {}
        }
        if !self.note.is_empty() && !self.met {
            out.push((2, self.note.clone()));
        }
        out
    }
}
