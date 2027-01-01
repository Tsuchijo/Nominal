//! Connections to another game, over the local network or the internet. Threads of
//! their own do the reading and the writing, so the game never waits for either, and
//! pings are answered even while it is busy.
use std::{
    collections::VecDeque,
    io::{self, ErrorKind, Read, Write},
    net::{Shutdown, TcpStream},
    sync::mpsc::{channel, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
/// Longest message either side accepts.
const MOST: usize = 256 * 1024;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Hello,
    Ping,
    Pong,
    Ready,
    Start,
    /// The guest's controls for a tick.
    Frame,
    Check,
    End,
    /// The host's controls for a tick, and which of the guest's go with them.
    Turn,
    /// A little of what somebody says. See voice.rs.
    Voice,
}
impl Kind {
    fn read(n: u8) -> Option<Self> {
        use Kind::*;
        [Hello, Ping, Pong, Ready, Start, Frame, Check, End, Turn, Voice]
            .into_iter()
            .find(|k| *k as u8 == n)
    }
}
pub(crate) enum Post {
    Letter(Kind, Vec<u8>),
    /// Seconds there and back.
    Trip(f32),
    Gone(String),
}
/// Takes bytes to send, or None to hang up after what was sent before.
type Out = Box<dyn Fn(Option<Vec<u8>>) + Send>;
/// An open connection.
pub(crate) struct Wire {
    out: Out,
    pub post: Receiver<Post>,
    epoch: Instant,
    pub heard: Instant,
    pinged: Instant,
    trips: VecDeque<f32>,
}
fn pack(kind: Kind, body: &[u8]) -> Vec<u8> {
    let mut out = ((body.len() + 1) as u32).to_le_bytes().to_vec();
    out.push(kind as u8);
    out.extend(body);
    out
}
fn length(size: [u8; 4]) -> io::Result<usize> {
    let size = u32::from_le_bytes(size) as usize;
    match (1..=MOST).contains(&size) {
        true => Ok(size),
        false => Err(ErrorKind::InvalidData.into()),
    }
}
/// What to do with a message: answer it, or hand it on.
fn sort(mut body: Vec<u8>, epoch: Instant) -> io::Result<Result<Post, Vec<u8>>> {
    let kind = Kind::read(body.remove(0)).ok_or(ErrorKind::InvalidData)?;
    Ok(match kind {
        Kind::Ping => Err(pack(Kind::Pong, &body)),
        Kind::Pong => {
            let then = body.try_into().map_or(0, u64::from_le_bytes);
            let now = epoch.elapsed().as_micros() as u64;
            Ok(Post::Trip(now.saturating_sub(then) as f32 * 1e-6))
        }
        _ => Ok(Post::Letter(kind, body)),
    })
}
fn gone(e: &io::Error) -> Post {
    Post::Gone(match e.kind() {
        ErrorKind::InvalidData => "THE OTHER GAME SENT NONSENSE".into(),
        _ => "YOUR FRIEND DISCONNECTED".into(),
    })
}
fn receive(r: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut size = [0; 4];
    r.read_exact(&mut size)?;
    let mut body = vec![0; length(size)?];
    r.read_exact(&mut body)?;
    Ok(body)
}
impl Wire {
    fn new(out: Out, post: Receiver<Post>, epoch: Instant) -> Self {
        let w = Self {
            out,
            post,
            epoch,
            heard: epoch,
            pinged: epoch,
            trips: VecDeque::new(),
        };
        w.send(Kind::Hello, &crate::net::build().to_le_bytes());
        w
    }
    pub fn tcp(raw: TcpStream) -> io::Result<Self> {
        raw.set_nonblocking(false)?;
        raw.set_nodelay(true)?;
        let (mut reader, mut writer) = (raw.try_clone()?, raw);
        let (out, letters) = channel::<Option<Vec<u8>>>();
        thread::spawn(move || {
            while let Ok(Some(b)) = letters.recv() {
                if writer.write_all(&b).is_err() {
                    break;
                }
            }
            // A failure shows up on the reading side.
            let _ = writer.shutdown(Shutdown::Both);
        });
        let (tell, post) = channel();
        let epoch = Instant::now();
        let reply = out.clone();
        thread::spawn(move || loop {
            let next = receive(&mut reader).and_then(|b| sort(b, epoch));
            let sent = match next {
                Ok(Err(answer)) => reply.send(Some(answer)).is_ok(),
                Ok(Ok(p)) => tell.send(p).is_ok(),
                Err(e) => {
                    let _ = tell.send(gone(&e));
                    false
                }
            };
            if !sent {
                return;
            }
        });
        let out = move |b| {
            let _ = out.send(b);
        };
        Ok(Self::new(Box::new(out), post, epoch))
    }
    pub fn send(&self, kind: Kind, body: &[u8]) {
        (self.out)(Some(pack(kind, body)));
    }
    /// The slowest recent round trip, in seconds.
    pub fn trip(&self) -> f32 {
        self.trips.iter().copied().fold(0., f32::max)
    }
    pub fn trips(&self) -> usize {
        self.trips.len()
    }
    pub fn took(&mut self, trip: f32) {
        self.trips.push_back(trip);
        if self.trips.len() > 12 {
            self.trips.pop_front();
        }
    }
    /// Measure the way there and back every now and then.
    pub fn ping(&mut self) {
        if self.pinged.elapsed().as_secs_f32() > 0.25 {
            self.pinged = Instant::now();
            let now = self.epoch.elapsed().as_micros() as u64;
            self.send(Kind::Ping, &now.to_le_bytes());
        }
    }
}
impl Drop for Wire {
    fn drop(&mut self) {
        (self.out)(None);
    }
}
/// Characters of a code. Nothing that looks or sounds like something else.
const LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
const CODE: usize = 12;
const ALPN: &[u8] = b"nominal/crew/1";
/// Seconds to wait for an answer over the internet.
const ANSWER: u64 = 12;
const OFFLINE: &str = "NO INTERNET CONNECTION";
/// Tidy up what somebody typed, if it can be a code at all.
pub(crate) fn code(text: &str) -> Option<String> {
    let all = text.chars().filter(|c| !matches!(c, '-' | ' '));
    let all: String = all.map(|c| c.to_ascii_uppercase()).collect();
    let good = all.len() == CODE && all.bytes().all(|b| LETTERS.contains(&b));
    good.then_some(all)
}
/// In groups, for reading it out.
fn grouped(code: &str) -> String {
    let parts: Vec<&str> = (0..CODE).step_by(4).map(|i| &code[i..i + 4]).collect();
    parts.join("-")
}
/// Both sides make the same key from the code. The host answers to it, and the
/// guest knows from it whom to call.
fn key(code: &str) -> iroh::SecretKey {
    let bytes = blake3::derive_key("nominal 2026 crew code", code.as_bytes());
    iroh::SecretKey::from_bytes(&bytes)
}
pub(crate) enum News {
    /// The code to tell a friend.
    Code(String),
    Linked(Wire),
    Failed(String),
}
/// Something under way on the internet. Dropping it gives up, unless a connection
/// came of it.
pub(crate) struct Online {
    pub news: Receiver<News>,
    _stop: tokio::sync::oneshot::Sender<()>,
}
/// An open line, and what keeps it open.
struct Line {
    end: iroh::Endpoint,
    line: iroh::endpoint::Connection,
    send: iroh::endpoint::SendStream,
    read: iroh::endpoint::RecvStream,
}
impl Online {
    /// Find the other side on a thread of its own, which then carries the letters.
    fn start<F>(find: impl FnOnce(Sender<News>) -> F + Send + 'static) -> Self
    where
        F: std::future::Future<Output = Result<Line, String>>,
    {
        let (tell, news) = channel();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        thread::spawn(move || {
            let run = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build();
            let Ok(run) = run else {
                let _ = tell.send(News::Failed(OFFLINE.into()));
                return;
            };
            run.block_on(async {
                let found = tokio::select! {
                    r = find(tell.clone()) => r,
                    _ = stopped => return,
                };
                match found {
                    Ok(line) => carry(line, tell).await,
                    Err(why) => {
                        let _ = tell.send(News::Failed(why));
                    }
                }
            });
        });
        Self { news, _stop: stop }
    }
    /// Wait for a friend who has the code.
    pub fn host() -> Self {
        let raw = iroh::SecretKey::generate().to_bytes();
        let text: String = raw[..CODE]
            .iter()
            .map(|b| LETTERS[(b % 32) as usize] as char)
            .collect();
        Self::start(move |tell| async move {
            let end = iroh::Endpoint::builder(iroh::endpoint::presets::N0)
                .secret_key(key(&text))
                .alpns(vec![ALPN.to_vec()])
                .bind()
                .await
                .map_err(|_| OFFLINE)?;
            let wait = Duration::from_secs(20);
            let up = tokio::time::timeout(wait, end.online()).await;
            up.map_err(|_| OFFLINE)?;
            let _ = tell.send(News::Code(grouped(&text)));
            loop {
                let call = end.accept().await.ok_or(OFFLINE)?;
                let Ok(line) = call.await else { continue };
                let first = tokio::time::timeout(Duration::from_secs(5), line.accept_bi());
                let Ok(Ok((send, read))) = first.await else {
                    continue;
                };
                return Ok(Line {
                    end,
                    line,
                    send,
                    read,
                });
            }
        })
    }
    /// Call the host that gave out a code.
    pub fn join(code: String) -> Self {
        Self::start(move |_| async move {
            let end = iroh::Endpoint::builder(iroh::endpoint::presets::N0)
                .bind()
                .await
                .map_err(|_| OFFLINE)?;
            let call = end.connect(key(&code).public(), ALPN);
            let call = tokio::time::timeout(Duration::from_secs(ANSWER), call).await;
            let Ok(Ok(line)) = call else {
                end.close().await;
                return Err(
                    "NO ANSWER   /   CHECK THE CODE, AND THAT YOUR FRIEND IS HOSTING".into(),
                );
            };
            let (send, read) = line.open_bi().await.map_err(|_| "COULD NOT CONNECT")?;
            Ok(Line {
                end,
                line,
                send,
                read,
            })
        })
    }
}
/// Keep a connection going until one side hangs up.
async fn carry(l: Line, tell: Sender<News>) {
    let Line {
        end,
        line,
        mut send,
        mut read,
    } = l;
    let (out, mut letters) = tokio::sync::mpsc::unbounded_channel::<Option<Vec<u8>>>();
    let (post, inbox) = channel();
    let epoch = Instant::now();
    let reply = out.clone();
    let hand = move |b| {
        let _ = out.send(b);
    };
    let wire = Wire::new(Box::new(hand), inbox, epoch);
    if tell.send(News::Linked(wire)).is_ok() {
        let write = async {
            while let Some(Some(b)) = letters.recv().await {
                if send.write_all(&b).await.is_err() {
                    return;
                }
            }
            // The last words should still get there.
            let _ = send.finish();
            let _ = tokio::time::timeout(Duration::from_secs(2), send.stopped()).await;
        };
        let listen = async {
            loop {
                let next = async {
                    let lost = |_| io::Error::from(ErrorKind::ConnectionAborted);
                    let mut size = [0; 4];
                    read.read_exact(&mut size).await.map_err(lost)?;
                    let mut body = vec![0; length(size)?];
                    read.read_exact(&mut body).await.map_err(lost)?;
                    sort(body, epoch)
                };
                match next.await {
                    Ok(Err(answer)) => {
                        let _ = reply.send(Some(answer));
                    }
                    Ok(Ok(p)) => {
                        let _ = post.send(p);
                    }
                    Err(e) => {
                        let _ = post.send(gone(&e));
                        return;
                    }
                }
            }
        };
        tokio::select! {
            _ = write => {}
            _ = listen => {}
        }
    }
    line.close(0u32.into(), b"");
    let _ = tokio::time::timeout(Duration::from_secs(2), end.close()).await;
}
