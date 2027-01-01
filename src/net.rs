//! Two games in one crew. The host announces itself on the local network and has a
//! code for the internet, the guest finds it, and from then on they trade ship
//! designs and controls over one connection. The host decides which controls count
//! for a tick and never waits. The guest runs the same ticks a moment later.
use crate::{
    coop::{mix, Frame},
    flight::Input,
    parts::Design,
    sim::{Sim, DT},
    wire::{code, Kind, News, Online, Post, Wire},
};
use std::{
    collections::VecDeque,
    io,
    net::{IpAddr, Ipv4Addr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    sync::mpsc::{channel, Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};
/// Where the host listens, and where guests listen for its announcements.
pub const PORT: u16 = 47610;
const HAIL: u16 = 47611;
const NAME: &[u8; 8] = b"NOMINAL\x01";
/// Seconds of silence before the other side counts as gone.
const PATIENCE: f32 = 10.;
/// Ticks between comparisons of the two simulations.
const CHECK: u32 = 60;
/// Controls of the guest that may lie waiting before the host takes several at once.
const SLACK: usize = 4;
/// Ticks without a word from the guest before their hands come off the controls.
const LIMP: u32 = 30;
/// Says so, in place of a number of controls.
const LET_GO: u8 = 255;
/// Most controls that the guest has under way at a time.
const FAR: usize = 900;
/// Ticks the guest may be behind before it runs several at once, how many, and the
/// longest that it spends on them, so that the picture stays smooth.
const BEHIND: usize = 10;
const BURST: usize = 8;
const SPEND: Duration = Duration::from_millis(7);
/// Ticks the guest may be behind before the host eases off, and by how much.
const WAITING: usize = 240;
const EASE: f32 = 0.9;
/// Seconds between looks at how many ticks the guest has in hand.
const WINDOW: f32 = 1.;
/// Same number, same simulation: sources, extra modules and processor.
pub fn build() -> u64 {
    let modules = crate::modules::catalog().print.to_le_bytes();
    let base = mix(0, env!("NOMINAL_BUILD").as_bytes());
    mix(mix(base, &modules), std::env::consts::ARCH.as_bytes())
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
/// An attempt to reach a host.
enum Call {
    Near(Receiver<Result<TcpStream, String>>),
    Far(Online),
}
enum Stage {
    Hosting {
        listener: TcpListener,
        hail: Option<UdpSocket>,
        next: Instant,
        online: Option<Online>,
        /// The code for a friend, or why there is none.
        code: Option<Result<String, String>>,
    },
    Searching {
        ear: Option<UdpSocket>,
        trying: Option<Call>,
        /// When to call a host that did not answer again.
        again: Option<Instant>,
    },
    Linked(Wire),
    Over,
}
/// A shift in progress.
struct Match {
    now: u32,
    /// The guest's controls that have not been used yet. At the host those that have
    /// come in, and at the guest all that it has sent.
    guest: VecDeque<Frame>,
    /// What the guest did last.
    held: Frame,
    /// Ticks without anything from the guest.
    silent: u32,
    /// The host's controls, and how many of the guest's go with each.
    turns: VecDeque<(u8, Frame)>,
    /// Ticks the guest has in hand, as it said last.
    behind: usize,
    /// The fewest it had since then, and whether it could do with fewer.
    fewest: usize,
    since: Instant,
    hurry: bool,
    checks: [VecDeque<(u32, u64)>; 2],
    moved: Instant,
}
impl Match {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            now: 0,
            guest: VecDeque::new(),
            held: Frame::default(),
            silent: 0,
            turns: VecDeque::new(),
            behind: 0,
            fewest: 0,
            since: now,
            hurry: false,
            checks: Default::default(),
            moved: now,
        }
    }
    /// The guest's controls for a tick, made of so many of those that it sent.
    fn draw(&mut self, used: u8) -> Option<Frame> {
        let next = match used {
            LET_GO => Frame::default(),
            0 => self.held.held(),
            n => {
                let mut f = self.guest.pop_front()?;
                for _ in 1..n {
                    f.merge(self.guest.pop_front()?);
                }
                f
            }
        };
        self.held = next.held();
        Some(next)
    }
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
    /// What the other side has said since it was last asked for.
    said: VecDeque<Vec<f32>>,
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
            said: VecDeque::new(),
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
                online: None,
                code: None,
            },
            true,
        ))
    }
    /// The same, and let friends in over the internet too.
    pub fn invite(port: u16) -> io::Result<Self> {
        let mut n = Self::host(port)?;
        if let Stage::Hosting { online, .. } = &mut n.stage {
            *online = Some(Online::host());
        }
        Ok(n)
    }
    /// What a friend elsewhere has to type.
    pub fn code(&self) -> Option<&str> {
        match &self.stage {
            Stage::Hosting { code, .. } => code.as_ref()?.as_deref().ok(),
            _ => None,
        }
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
    /// Join the host with a code, or at a known address with or without a port.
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
        *again = None;
        if let Some(code) = code(&name) {
            *trying = Some(Call::Far(Online::join(code)));
            return;
        }
        let full = match name.contains(':') {
            true => name,
            false => format!("{name}:{PORT}"),
        };
        let (out, back) = channel();
        *trying = Some(Call::Near(back));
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
    /// Put in a whole code or address, and call it.
    pub fn paste(&mut self, text: &str) {
        let text = text.trim();
        if self.searching() && !text.is_empty() && text.len() < 40 && text.is_ascii() {
            self.address = text.into();
            self.dial();
        }
    }
    /// Type or delete a character of the address.
    pub fn typed(&mut self, c: Option<char>) {
        match c {
            Some(c) if self.address.len() < 40 => self.address.push(c.to_ascii_uppercase()),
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
    /// Send some of what this side says, and take what has come in from the other.
    pub fn say(&self, packet: &[u8]) {
        if self.playing() {
            let mut out = vec![self.round];
            out.extend(packet);
            self.send(Kind::Voice, &out);
        }
    }
    pub fn said(&mut self) -> impl Iterator<Item = Vec<f32>> + '_ {
        self.said.drain(..)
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
    fn begin(&mut self, seed: u32) {
        let design = self.ready[0].as_deref().and_then(Design::from_text);
        let Some(design) = design.filter(|d| d.ready().is_ok()) else {
            // The two sides no longer agree on what was offered.
            self.finish("COULD NOT READ THE HOST'S SHIP".into());
            return;
        };
        self.shift = Some(Match::new());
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
            self.finish("THE SHIFT IS OVER   /   THE HOST PRESSES ENTER TO GO AGAIN".into());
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
                online,
                code,
            } => {
                let mut far = None;
                while let Some(news) = online.as_ref().and_then(|o| o.news.try_recv().ok()) {
                    match news {
                        News::Code(c) => *code = Some(Ok(c)),
                        News::Linked(w) => far = Some(Ok(w)),
                        News::Failed(why) => *code = Some(Err(why)),
                    }
                }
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
                far.or_else(|| listener.accept().ok().map(|a| Wire::tcp(a.0)))
            }
            Stage::Searching { ear, trying, again } => {
                let cut = "COULD NOT CONNECT";
                let done = trying.as_ref().and_then(|t| match t {
                    Call::Near(t) => match t.try_recv() {
                        Err(TryRecvError::Empty) => None,
                        Err(_) => Some(Err(cut.into())),
                        Ok(r) => Some(r.and_then(|s| Wire::tcp(s).map_err(|_| cut.into()))),
                    },
                    Call::Far(o) => match o.news.try_recv() {
                        Err(TryRecvError::Empty) | Ok(News::Code(_)) => None,
                        Err(_) => Some(Err(cut.into())),
                        Ok(News::Failed(why)) => Some(Err(why)),
                        Ok(News::Linked(w)) => Some(Ok(w)),
                    },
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
                    Some(Ok(w)) => Some(Ok(w)),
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
        if let Some(w) = link {
            match w {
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
                Post::Trip(t) => w.took(t),
                Post::Gone(why) => self.lose(why),
                Post::Letter(kind, body) => {
                    if self.open(kind, &body).is_none() {
                        self.lose("THE OTHER GAME SENT NONSENSE".into());
                    }
                }
            }
        }
        if let Stage::Linked(w) = &mut self.stage {
            w.ping();
            if w.heard.elapsed().as_secs_f32() > PATIENCE {
                self.lose("LOST TOUCH WITH YOUR FRIEND".into());
                return;
            }
            // The host decides, a moment after both are ready.
            let both = self.ready.iter().all(Option::is_some);
            if self.host && self.met && both && self.shift.is_none() && w.trips() > 1 {
                // Different wrecks every time.
                let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
                let seed = clock.map_or(1, |t| t.as_millis() as u32);
                let mut out = vec![self.round];
                out.extend(seed.to_le_bytes());
                self.send(Kind::Start, &out);
                self.begin(seed);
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
                let seed = u32::from_le_bytes(body.get(..4)?.try_into().ok()?);
                self.begin(seed);
            }
            Kind::End if self.shift.is_some() => {
                self.wrap_up("YOUR FRIEND ENDED THE SHIFT".into());
            }
            Kind::Frame if self.host => {
                let m = self.shift.as_mut()?;
                let (&behind, body) = body.split_first()?;
                // Nobody can be further ahead than this.
                if m.guest.len() > 4 * FAR {
                    return None;
                }
                m.guest.push_back(Frame::decode(body)?);
                m.behind = behind as usize * 4;
                m.moved = Instant::now();
            }
            Kind::Turn if !self.host => {
                let m = self.shift.as_mut()?;
                let (&used, body) = body.split_first()?;
                m.turns.push_back((used, Frame::decode(body)?));
            }
            Kind::Voice => {
                // Nobody has listened for a while.
                if self.said.len() > 50 {
                    self.said.pop_front();
                }
                self.said.push_back(crate::voice::unpack(body)?);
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
    /// How fast to run. The guest hurries a little while it has more ticks in hand
    /// than it needs. The host only eases off for one that is far behind.
    pub fn pace(&self) -> f32 {
        match &self.shift {
            Some(m) if self.host && m.behind > WAITING => EASE,
            Some(m) if !self.host && m.hurry => 1.05,
            _ => 1.,
        }
    }
    /// Ticks this shift has run, and how many of the guest's controls are waiting.
    pub fn clock(&self) -> (u32, usize) {
        self.shift
            .as_ref()
            .map_or((0, 0), |m| (m.now, m.guest.len()))
    }
    /// Ticks the guest still has to run, as far as this side knows.
    pub fn behind(&self) -> usize {
        let hand = |m: &Match| if self.host { m.behind } else { m.turns.len() };
        self.shift.as_ref().map_or(0, hand)
    }
    /// Seconds since anything was heard of the other side.
    pub fn stalled(&self) -> f32 {
        let since = |m: &Match| m.moved.elapsed().as_secs_f32();
        self.shift.as_ref().map_or(0., since)
    }
    /// This side's controls that are not in the picture yet. The host's always are.
    pub fn pending(&self) -> impl Iterator<Item = &Input> {
        let mine = self.shift.iter().filter(|_| !self.host);
        mine.flat_map(|m| m.guest.iter().map(|f| &f.input))
    }
    /// Take controls for one tick, and run whatever there is to run. `sample` is
    /// asked for controls. Returns the ticks that went by: at the host always one,
    /// at the guest as many as the host has sent. The crew member at this computer is
    /// in front before and after.
    pub fn advance(&mut self, sim: &mut Sim, sample: impl FnOnce() -> Frame) -> usize {
        let round = self.round;
        let Some(m) = &mut self.shift else {
            return 0;
        };
        if self.host || m.guest.len() < FAR {
            let body = sample().encode();
            // Read it back, so both sides use exactly the same numbers.
            let mine = Frame::decode(&body).unwrap_or_default();
            let head = if self.host {
                let used = match m.guest.len() {
                    0 if m.silent >= LIMP => LET_GO,
                    n if n <= SLACK => n.min(1) as u8,
                    n => (n - SLACK + 1).min(LET_GO as usize - 1) as u8,
                };
                let silent = matches!(used, 0 | LET_GO);
                m.silent = if silent { m.silent + 1 } else { 0 };
                m.turns.push_back((used, mine));
                used
            } else {
                m.guest.push_back(mine);
                (m.turns.len() / 4).min(255) as u8
            };
            let mut out = vec![round, head];
            out.extend(body);
            let kind = if self.host { Kind::Turn } else { Kind::Frame };
            self.send(kind, &out);
        }
        let begun = Instant::now();
        let mut ran = 0;
        while let Some(m) = &mut self.shift {
            let more = m.turns.len() > BEHIND && ran < BURST && begun.elapsed() < SPEND;
            if ran > 0 && !more {
                break;
            }
            let Some((used, first)) = m.turns.pop_front() else {
                break;
            };
            let Some(second) = m.draw(used) else {
                self.lose("THE OTHER GAME SENT NONSENSE".into());
                return ran;
            };
            ran += 1;
            m.now += 1;
            if !self.host {
                m.moved = begun;
            }
            if !self.host {
                sim.swap_crew();
            }
            sim.step_both([&first, &second]);
            let check = (m.now % CHECK == 0).then(|| (m.now, sim.digest()));
            if !self.host {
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
        if let Some(m) = self.shift.as_mut() {
            m.fewest = m.fewest.min(m.turns.len());
            if m.since.elapsed().as_secs_f32() > WINDOW {
                m.hurry = m.fewest > 1;
                m.fewest = m.turns.len();
                m.since = begun;
            }
        }
        self.compare();
        ran
    }
    /// What to show in the shipyard: a color and a line of text.
    pub fn status(&self) -> Vec<(u32, String)> {
        let mut out = Vec::new();
        match &self.stage {
            Stage::Hosting { code, online, .. } => {
                out.push((3, "WAITING FOR A FRIEND TO JOIN".into()));
                out.push(match code {
                    Some(Ok(c)) => (3, format!("ONLINE CODE  {c}    C COPIES IT")),
                    Some(Err(why)) => (2, format!("{why}   /   SAME NETWORK ONLY")),
                    None if online.is_some() => (4, "GETTING A CODE FOR ONLINE PLAY".into()),
                    None => (4, "SAME NETWORK ONLY".into()),
                });
                if let Some(a) = own_address() {
                    let port = self.port().filter(|p| *p != PORT);
                    let port = port.map_or(String::new(), |p| format!(":{p}"));
                    out.push((4, format!("SAME NETWORK: PRESS J, OR TYPE {a}{port}")));
                }
            }
            Stage::Searching { trying, .. } => {
                out.push((3, "LOOKING FOR A GAME ON THIS NETWORK".into()));
                if trying.is_none() {
                    out.push((
                        4,
                        format!("OR TYPE OR PASTE THE HOST'S CODE: {}_", self.address),
                    ));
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
                    (true, false) => "YOU BOTH FLY THIS SHIP. PRESS ENTER TO BEGIN",
                    _ => "YOUR FRIEND PICKS THE SHIP AND BEGINS",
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
