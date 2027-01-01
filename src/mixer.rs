//! Adds up everything that sounds right now and gives it to the loudspeakers. Every voice is
//! split into lows and highs with a strength of their own on either side, which is all it
//! takes to put it somewhere and to hear it through a wall. It knows nothing of the game.
use crate::sounds::Clip;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc::{channel, Receiver, Sender},
    Arc, Mutex,
};
/// Where lows end and highs begin, in hertz.
const SPLIT: f32 = 420.;
/// Voices at once. The faintest makes room.
const MOST: usize = 64;
/// Seconds for most of a change in strength, and until a loop that nobody asks for any
/// longer begins to fade.
const EASE: f32 = 0.015;
const LAPSE: f32 = 0.3;
const FADE: f32 = 0.12;
/// Share that the limiter gets back in a second.
const RECOVER: f32 = 1.5;
/// How strong a voice is on the left and on the right, and how fast it plays.
#[derive(Clone, Copy, Debug)]
pub struct Tone {
    pub low: [f32; 2],
    pub high: [f32; 2],
    pub rate: f32,
}
/// How whoever talks gets to the ear: from their mouth, out of the loudspeakers of the
/// ship, and over a radio.
#[derive(Clone, Copy, Debug)]
pub struct Talk {
    pub near: Tone,
    pub deck: Tone,
    pub radio: f32,
}
pub enum Order {
    /// More of what somebody says, as many samples a second as voice.rs has.
    Say(Vec<f32>),
    /// How it sounds from now on.
    Tune(Talk),
    /// Nothing more comes of it, with static if it was over the air.
    Cut(bool),
    /// Once, after so many seconds.
    Play(Arc<Clip>, Tone, f32),
    /// Over and over for as long as this keeps coming. The number tells them apart.
    Hold(u64, Arc<Clip>, Tone),
    /// Nothing any more.
    Hush,
}
struct Voice {
    key: Option<u64>,
    clip: Arc<Clip>,
    at: f64,
    wait: f32,
    tone: Tone,
    goal: Tone,
    /// Seconds since a loop was last asked for.
    idle: f32,
    /// What is left of it while it fades.
    left: f32,
    memory: [[f32; 2]; 2],
}
impl Voice {
    fn strength(&self) -> f32 {
        let t = &self.goal;
        t.low.iter().chain(&t.high).fold(0f32, |a, x| a.max(*x)) * self.left
    }
    /// A sample between two others, on a curve through four of them.
    fn read(&self, channel: usize) -> f32 {
        let (c, n) = (&self.clip, self.clip.frames() as i64);
        let i = self.at.floor() as i64;
        let t = (self.at - i as f64) as f32;
        let get = |k: i64| {
            let k = match self.key {
                Some(_) => k.rem_euclid(n),
                None if (0..n).contains(&k) => k,
                None => return 0.,
            };
            c.data[k as usize * c.channels + channel.min(c.channels - 1)] as f32 / 32768.
        };
        let (a, b, c, d) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        b + 0.5 * t * (c - a + t * (2. * a - 5. * b + 4. * c - d + t * (3. * (b - c) + d - a)))
    }
}
/// Seconds that are kept in hand against a bad connection, and the most there may be.
const AHEAD: f32 = 0.08;
const BEHIND: f32 = 0.45;
/// Seconds that a radio hisses after the last word, and that static lasts and fades.
const SQUELCH: f32 = 0.07;
const STATIC: (f32, f32) = (1.1, 0.7);
/// Keeps what is between two pitches, in hertz.
#[derive(Default)]
struct Band {
    low: [f32; 2],
    high: [f32; 2],
}
impl Band {
    fn pass(&mut self, x: f32, (from, to): (f32, f32), dt: f32) -> f32 {
        let share = |f: f32| 1. - (-std::f32::consts::TAU * f * dt).exp();
        let (a, b) = (share(from), share(to));
        let mut x = x;
        for l in &mut self.low {
            *l += (x - *l) * a;
            x -= *l;
        }
        for h in &mut self.high {
            *h += (x - *h) * b;
            x = *h;
        }
        x
    }
}
/// Somebody who talks.
struct Talker {
    queue: std::collections::VecDeque<f32>,
    /// Between the second and the third of them.
    at: f32,
    /// Seconds since more came in, and whether any of it plays.
    idle: f32,
    plays: bool,
    talk: Talk,
    goal: Talk,
    memory: [f32; 2],
    bands: [Band; 3],
    /// What the walls send back of the loudspeakers.
    echo: Vec<f32>,
    tick: usize,
    squelch: f32,
    rush: f32,
    crackle: f32,
    dice: u32,
}
impl Talker {
    fn new() -> Self {
        let none = Tone { low: [0.; 2], high: [0.; 2], rate: 1. };
        let talk = Talk { near: none, deck: none, radio: 0. };
        Self {
            queue: Default::default(),
            at: 0.,
            idle: 0.,
            plays: false,
            talk,
            goal: talk,
            memory: [0.; 2],
            bands: Default::default(),
            echo: vec![0.; 4096],
            tick: 0,
            squelch: 0.,
            rush: 0.,
            crackle: 1.,
            dice: 0x1234_5679,
        }
    }
    fn noise(&mut self) -> f32 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 17;
        self.dice ^= self.dice << 5;
        self.dice as f32 / u32::MAX as f32 * 2. - 1.
    }
    /// The next of what they say, or None while they are silent.
    fn next(&mut self, dt: f32) -> Option<f32> {
        let rate = nominal::voice::RATE as f32;
        self.idle += dt;
        let have = self.queue.len() as f32 / rate;
        if !self.plays {
            // The end of something short comes without waiting for more.
            self.plays = self.queue.len() > 3 && (have >= AHEAD || self.idle > AHEAD);
        }
        if !self.plays {
            return None;
        }
        if self.queue.len() < 4 {
            (self.plays, self.squelch) = (false, SQUELCH);
            self.queue.clear();
            return None;
        }
        let q = &self.queue;
        let (a, b, c, d, t) = (q[0], q[1], q[2], q[3], self.at);
        let x = b + 0.5 * t * (c - a + t * (2. * a - 5. * b + 4. * c - d + t * (3. * (b - c) + d - a)));
        self.at += rate * dt;
        while self.at >= 1. {
            self.at -= 1.;
            self.queue.pop_front();
        }
        Some(x)
    }
    fn add(&mut self, f: &mut [f32], dt: f32, ease: f32, split: f32) {
        if self.queue.is_empty() && !self.plays && self.squelch <= 0. && self.rush <= 0. {
            return;
        }
        let said = self.next(dt);
        let (now, goal) = (&mut self.talk, &self.goal);
        for (n, g) in [(&mut now.near, &goal.near), (&mut now.deck, &goal.deck)] {
            for k in 0..2 {
                n.low[k] += (g.low[k] - n.low[k]) * ease;
                n.high[k] += (g.high[k] - n.high[k]) * ease;
            }
        }
        now.radio += (goal.radio - now.radio) * ease;
        let talk = self.talk;
        let x = said.unwrap_or(0.);
        self.memory[0] += (x - self.memory[0]) * split;
        self.memory[1] += (self.memory[0] - self.memory[1]) * split;
        let low = self.memory[1];
        let deck = (self.bands[0].pass(x, (320., 4200.), dt) * 2.6).tanh() * 0.5;
        let back = self.echo[(self.tick + self.echo.len() - (0.055 / dt).min(4000.) as usize) % self.echo.len()];
        let deck = deck + back * 0.3;
        let n = self.echo.len();
        self.echo[self.tick % n] = deck;
        self.tick = self.tick.wrapping_add(1);
        self.squelch -= dt;
        let hiss = if said.is_some() { 0.012 } else if self.squelch > 0. { 0.09 } else { 0. };
        let hiss = self.noise() * hiss;
        let mut radio = (self.bands[1].pass(x, (420., 2900.), dt) * 3.2).tanh() * 0.5 + hiss;
        let mut burst = 0.;
        if self.rush > 0. {
            self.rush -= dt;
            // It comes and goes in crackles.
            if self.noise() > 1. - 60. * dt {
                self.crackle = 0.25 + 0.75 * self.noise().abs();
            }
            let n = self.noise() * self.crackle;
            burst = self.bands[2].pass(n, (500., 5200.), dt) * 1.1 * (self.rush / STATIC.1).min(1.);
        }
        radio += burst;
        for k in 0..2.min(f.len()) {
            f[k] += low * talk.near.low[k] + (x - low) * talk.near.high[k];
            f[k] += (deck + burst) * (0.35 * talk.deck.low[k] + 0.65 * talk.deck.high[k]) + radio * talk.radio;
        }
    }
}
pub struct Mixer {
    talker: Talker,
    orders: Receiver<Order>,
    voices: Vec<Voice>,
    rate: f32,
    limit: f32,
}
impl Mixer {
    pub fn new(rate: f32) -> (Sender<Order>, Self) {
        let (send, orders) = channel();
        (send, Self { talker: Talker::new(), orders, voices: Vec::with_capacity(MOST + 1), rate, limit: 1. })
    }
    fn obey(&mut self, o: Order) {
        let quiet = |t: Tone| Tone { low: [0.; 2], high: [0.; 2], ..t };
        let new = |key, clip, tone: Tone, goal, wait| Voice { key, clip, at: 0., wait, tone, goal, idle: 0., left: 1., memory: [[0.; 2]; 2] };
        match o {
            Order::Play(clip, tone, wait) => self.voices.push(new(None, clip, tone, tone, wait)),
            Order::Hold(key, clip, tone) => match self.voices.iter_mut().find(|v| v.key == Some(key)) {
                Some(v) => {
                    // Another recording has taken the place of this one.
                    if !Arc::ptr_eq(&v.clip, &clip) {
                        (v.clip, v.at) = (clip, 0.);
                    }
                    (v.goal, v.idle) = (tone, 0.);
                }
                None => {
                    let mut v = new(Some(key), clip, quiet(tone), tone, 0.);
                    // So that two of a kind do not go in step.
                    v.at = (key % 997) as f64 / 997. * v.clip.frames() as f64;
                    self.voices.push(v);
                }
            },
            Order::Hush => {
                self.voices.clear();
                self.talker = Talker::new();
            }
            Order::Say(more) => {
                let t = &mut self.talker;
                t.queue.extend(more);
                t.idle = 0.;
                // After a stall all of it comes at once.
                let rate = nominal::voice::RATE as f32;
                if t.queue.len() as f32 > BEHIND * rate {
                    t.queue.drain(..t.queue.len() - (AHEAD * rate) as usize);
                }
            }
            Order::Tune(talk) => self.talker.goal = talk,
            Order::Cut(on_air) => {
                let t = &mut self.talker;
                t.queue.clear();
                t.plays = false;
                if on_air {
                    t.rush = STATIC.0 + STATIC.1;
                }
            }
        }
        if self.voices.len() > MOST {
            let faint = (0..self.voices.len()).min_by(|a, b| self.voices[*a].strength().total_cmp(&self.voices[*b].strength()));
            self.voices.swap_remove(faint.unwrap_or(0));
        }
    }
    /// The next stretch, `channels` samples for each moment.
    pub fn fill(&mut self, out: &mut [f32], channels: usize) {
        while let Ok(o) = self.orders.try_recv() {
            self.obey(o);
        }
        out.fill(0.);
        let dt = 1. / self.rate;
        let (ease, split) = (1. - (-dt / EASE).exp(), 1. - (-std::f32::consts::TAU * SPLIT * dt).exp());
        for v in &mut self.voices {
            let wide = v.clip.channels == 2;
            let (frames, looped) = (v.clip.frames() as f64, v.key.is_some());
            let pace = v.clip.rate as f64 / self.rate as f64;
            for f in out.chunks_exact_mut(channels) {
                if v.wait > 0. {
                    v.wait -= dt;
                    continue;
                }
                if looped {
                    v.idle += dt;
                    v.left = (v.left + if v.idle > LAPSE { -dt } else { dt } / FADE).clamp(0., 1.);
                    v.at = v.at.rem_euclid(frames);
                }
                if v.left <= 0. || !looped && v.at >= frames {
                    v.left = 0.;
                    break;
                }
                for k in 0..2 {
                    v.tone.low[k] += (v.goal.low[k] - v.tone.low[k]) * ease;
                    v.tone.high[k] += (v.goal.high[k] - v.tone.high[k]) * ease;
                }
                v.tone.rate += (v.goal.rate - v.tone.rate) * ease * 0.3;
                let mut parts = [(0., 0.); 2];
                for c in 0..=wide as usize {
                    let x = v.read(c);
                    let m = &mut v.memory[c];
                    m[0] += (x - m[0]) * split;
                    m[1] += (m[0] - m[1]) * split;
                    parts[c] = (m[1], x - m[1]);
                }
                if !wide {
                    parts[1] = parts[0];
                }
                for (k, x) in f.iter_mut().take(2).enumerate() {
                    *x += (parts[k].0 * v.tone.low[k] + parts[k].1 * v.tone.high[k]) * v.left;
                }
                v.at += pace * v.tone.rate as f64;
            }
        }
        self.voices.retain(|v| v.left > 0.);
        for f in out.chunks_exact_mut(channels) {
            self.talker.add(f, dt, ease, split);
        }
        // Many things at once would be more than a loudspeaker can do.
        for f in out.chunks_exact_mut(channels) {
            let top = f.iter().fold(0f32, |a, x| a.max(x.abs()));
            self.limit = (self.limit + (1. - self.limit) * RECOVER * dt).min(0.95 / top.max(0.95));
            f.iter_mut().for_each(|x| *x *= self.limit);
            if channels == 1 {
                f[0] *= 0.8;
            }
        }
    }
}
/// The loudspeakers. Without any, everything else goes on as usual.
pub struct Speaker {
    orders: Sender<Order>,
    open: Arc<AtomicBool>,
    _stay: Sender<()>,
}
impl Speaker {
    pub fn open() -> Self {
        let (orders, mixer) = Mixer::new(48000.);
        let open = Arc::new(AtomicBool::new(false));
        let (stay, gone) = channel::<()>();
        let (mixer, on) = (Arc::new(Mutex::new(mixer)), open.clone());
        // It has a thread of its own, since a stream cannot go from one to another.
        let work = move || {
            let mut stream: Option<(String, cpal::Stream)> = None;
            let failed = Arc::new(AtomicBool::new(false));
            let mut told = false;
            loop {
                // Somebody may put on headphones.
                let device = cpal::default_host().default_output_device();
                let name = device.as_ref().and_then(|d| d.name().ok()).unwrap_or_default();
                let same = stream.as_ref().is_some_and(|s| s.0 == name) && !failed.load(Ordering::Relaxed);
                if !same {
                    drop(stream.take());
                    on.store(false, Ordering::Relaxed);
                    failed.store(false, Ordering::Relaxed);
                    match device.ok_or("there is no loudspeaker".to_owned()).and_then(|d| start(&d, &mixer, &failed)) {
                        Ok(s) => {
                            stream = Some((name, s));
                            on.store(true, Ordering::Relaxed);
                        }
                        Err(why) if !told => {
                            told = true;
                            crate::diagnostics::note(&format!("No sound: {why}"));
                        }
                        Err(_) => {}
                    }
                }
                if gone.recv_timeout(std::time::Duration::from_secs(2)) != Err(std::sync::mpsc::RecvTimeoutError::Timeout) {
                    return;
                }
            }
        };
        let _ = std::thread::Builder::new().name("loudspeaker".into()).spawn(work);
        Self { orders, open, _stay: stay }
    }
    pub fn give(&self, o: Order) {
        // They would only pile up.
        if self.open.load(Ordering::Relaxed) {
            let _ = self.orders.send(o);
        }
    }
}
fn start(device: &cpal::Device, mixer: &Arc<Mutex<Mixer>>, failed: &Arc<AtomicBool>) -> Result<cpal::Stream, String> {
    let kind = device.default_output_config().map_err(|e| e.to_string())?;
    if let Ok(mut m) = mixer.lock() {
        m.rate = kind.sample_rate().0 as f32;
    }
    let (config, mixer, failed) = (kind.config(), mixer.clone(), failed.clone());
    let fail = move |_| failed.store(true, Ordering::Relaxed);
    fn build<T: cpal::SizedSample + cpal::FromSample<f32>>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        mixer: Arc<Mutex<Mixer>>,
        fail: impl FnMut(cpal::StreamError) + Send + 'static,
    ) -> Result<cpal::Stream, cpal::BuildStreamError> {
        let channels = config.channels as usize;
        let mut mix = Vec::new();
        let fill = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
            mix.resize(out.len(), 0.);
            if let Ok(mut m) = mixer.lock() {
                m.fill(&mut mix, channels);
            }
            out.iter_mut().zip(&mix).for_each(|(o, x)| *o = T::from_sample(*x));
        };
        device.build_output_stream(config, fill, fail, None)
    }
    let stream = match kind.sample_format() {
        cpal::SampleFormat::I16 => build::<i16>(device, &config, mixer, fail),
        cpal::SampleFormat::I32 => build::<i32>(device, &config, mixer, fail),
        cpal::SampleFormat::U16 => build::<u16>(device, &config, mixer, fail),
        _ => build::<f32>(device, &config, mixer, fail),
    };
    let stream = stream.map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}
