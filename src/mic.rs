//! The microphone of whoever plays, for talking to the rest of the crew. It is only listened
//! to during a shift with a friend, and nothing is kept. voice.rs packs what it hears.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use nominal::voice::{Coder, LONG, RATE};
use std::{
    path::PathBuf,
    sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};
/// How loud speech should be, and the most that a quiet microphone is turned up.
const LEVEL: f32 = 0.12;
const MOST: f32 = 10.;
/// Fainter than this is no speech, nor is less than so many times the noise of the room.
const FAINT: f32 = 0.005;
const OVER: f32 = 3.;
/// Packets after the last speech, or after the key, and from just before it.
const AFTER: u32 = 15;
const TAIL: u32 = 5;
const BEFORE: usize = 3;
/// Seconds of nothing at all after which the system probably does not allow it.
const MUTE: f32 = 4.;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum When {
    /// While the key is held.
    Key,
    /// Whenever they speak.
    Always,
    Never,
}
impl When {
    pub fn name(self) -> &'static str {
        match self {
            When::Key => "HOLD Y TO TALK",
            When::Always => "OPEN MICROPHONE",
            When::Never => "OFF",
        }
    }
    fn next(self) -> Self {
        match self {
            When::Key => When::Always,
            When::Always => When::Never,
            When::Never => When::Key,
        }
    }
}
/// It stays open for as long as this is kept.
struct Line {
    heard: Receiver<Result<Vec<f32>, String>>,
    _stay: Sender<()>,
}
pub struct Mic {
    pub when: When,
    line: Option<Line>,
    /// Said once: why it does not work.
    told: bool,
    trouble: Option<&'static str>,
    opened: Instant,
    any: bool,
    rest: Vec<f32>,
    before: std::collections::VecDeque<Vec<f32>>,
    coder: Coder,
    /// Packets that still go out.
    left: u32,
    noise: f32,
    gain: f32,
}
/// Where the choice is kept.
fn store() -> Option<PathBuf> {
    Some(nominal::wardrobe::Look::store()?.with_file_name("voice.txt"))
}
impl Mic {
    pub fn new() -> Self {
        let kept = store().and_then(|p| std::fs::read_to_string(p).ok());
        let when = match kept.as_deref().map(str::trim) {
            Some("open") => When::Always,
            Some("off") => When::Never,
            _ => When::Key,
        };
        Self {
            when,
            line: None,
            told: false,
            trouble: None,
            opened: Instant::now(),
            any: false,
            rest: Vec::new(),
            before: Default::default(),
            coder: Coder::default(),
            left: 0,
            noise: 0.01,
            gain: 1.,
        }
    }
    /// The next way to talk.
    pub fn change(&mut self) {
        self.when = self.when.next();
        let text = match self.when {
            When::Key => "key",
            When::Always => "open",
            When::Never => "off",
        };
        if let Some(p) = store() {
            let _ = p.parent().map_or(Ok(()), std::fs::create_dir_all);
            let _ = std::fs::write(p, text);
        }
        self.told = false;
    }
    /// What is wrong with it, once.
    pub fn trouble(&mut self) -> Option<&'static str> {
        self.trouble.take()
    }
    fn fail(&mut self, why: &'static str) {
        if !std::mem::replace(&mut self.told, true) {
            self.trouble = Some(why);
        }
    }
    /// Look at what has come in. Gives packets to send, if any. `able` is whether there is
    /// somebody to talk to and breath to do it with.
    pub fn step(&mut self, able: bool, shift: bool, key: bool) -> Vec<Vec<u8>> {
        // With a key it is first opened when that is pressed.
        let wanted = shift && match self.when {
            When::Key => key || self.line.is_some(),
            When::Always => true,
            When::Never => false,
        };
        if !wanted {
            self.close();
            return Vec::new();
        }
        if self.line.is_none() {
            (self.line, self.opened, self.any) = (Some(open()), Instant::now(), false);
        }
        let mut failed = false;
        for more in self.line.iter().flat_map(|l| l.heard.try_iter()) {
            match more {
                Ok(s) => {
                    self.any |= s.iter().any(|x| *x != 0.);
                    self.rest.extend(s);
                }
                Err(why) => {
                    crate::diagnostics::note(&format!("No microphone: {why}"));
                    failed = true;
                }
            }
        }
        if failed {
            self.fail("NO MICROPHONE   /   YOUR CREW CANNOT HEAR YOU");
        } else if !self.any && self.opened.elapsed().as_secs_f32() > MUTE {
            self.fail("MICROPHONE SILENT   /   ALLOW IT IN SYSTEM SETTINGS, PRIVACY");
        }
        let mut out = Vec::new();
        // Nobody wants to hear what piled up while the window was away.
        let old = self.rest.len().saturating_sub(RATE as usize / 2);
        self.rest.drain(..old);
        while self.rest.len() >= LONG {
            let mut part: Vec<f32> = self.rest.drain(..LONG).collect();
            let loud = (part.iter().map(|x| x * x).sum::<f32>() / LONG as f32).sqrt();
            // The noise of the room is what stays when nobody speaks.
            self.noise += (loud - self.noise) * if loud < self.noise { 0.1 } else { 0.002 };
            let speech = loud > FAINT.max(self.noise * OVER);
            if speech {
                let goal = (LEVEL / loud).clamp(0.3, MOST);
                self.gain += (goal - self.gain) * if goal < self.gain { 0.3 } else { 0.05 };
            }
            let go = able && match self.when {
                When::Key => key,
                _ => speech,
            };
            if !able {
                self.left = 0;
            }
            let begins = go && self.left == 0;
            if go {
                self.left = if self.when == When::Key { TAIL } else { AFTER };
            }
            part.iter_mut().for_each(|x| *x = (*x * self.gain).tanh());
            if self.left > 0 {
                if begins {
                    out.extend(self.before.drain(..).map(|b| self.coder.pack(&b)));
                }
                self.left -= 1;
                out.push(self.coder.pack(&part));
            } else {
                self.before.push_back(part);
                if self.before.len() > BEFORE {
                    self.before.pop_front();
                }
            }
        }
        out
    }
    pub fn talking(&self) -> bool {
        self.left > 0
    }
    pub fn close(&mut self) {
        self.line = None;
        self.rest.clear();
        self.before.clear();
        self.left = 0;
    }
}
fn open() -> Line {
    let (send, heard) = channel();
    let (stay, gone) = channel::<()>();
    // As with the loudspeaker, the stream cannot leave its thread.
    let work = move || {
        let mut told = false;
        loop {
            let device = cpal::default_host().default_input_device();
            let name = device.as_ref().and_then(|d| d.name().ok());
            let stream = device.ok_or("there is none".to_owned()).and_then(|d| start(&d, &send));
            if let Err(why) = &stream {
                if !std::mem::replace(&mut told, true) {
                    let _ = send.send(Err(why.clone()));
                }
            }
            loop {
                if gone.recv_timeout(Duration::from_secs(2)) != Err(RecvTimeoutError::Timeout) {
                    return;
                }
                // Somebody may plug in another.
                let now = cpal::default_host().default_input_device().and_then(|d| d.name().ok());
                if stream.is_err() || now != name {
                    break;
                }
            }
        }
    };
    let _ = std::thread::Builder::new().name("microphone".into()).spawn(work);
    Line { heard, _stay: stay }
}
/// Makes one channel of few samples out of whatever comes in.
struct Thin {
    step: f64,
    at: f64,
    was: f32,
    smooth: [f32; 3],
    share: f32,
}
impl Thin {
    fn new(rate: f32) -> Self {
        // Nothing higher than half the samples may be left, or it comes back as noise.
        let share = 1. - (-std::f32::consts::TAU * 6500. / rate).exp();
        Self { step: RATE as f64 / rate as f64, at: 0., was: 0., smooth: [0.; 3], share }
    }
    fn take(&mut self, x: f32, out: &mut Vec<f32>) {
        let mut x = x;
        for s in &mut self.smooth {
            *s += (x - *s) * self.share;
            x = *s;
        }
        self.at += self.step;
        while self.at >= 1. {
            self.at -= 1.;
            let t = 1. - (self.at / self.step).min(1.) as f32;
            out.push(self.was + (x - self.was) * t);
        }
        self.was = x;
    }
}
fn start(device: &cpal::Device, send: &Sender<Result<Vec<f32>, String>>) -> Result<cpal::Stream, String> {
    let kind = device.default_input_config().map_err(|e| e.to_string())?;
    fn build<T: cpal::SizedSample>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        send: Sender<Result<Vec<f32>, String>>,
    ) -> Result<cpal::Stream, cpal::BuildStreamError>
    where
        f32: cpal::FromSample<T>,
    {
        use cpal::Sample;
        let channels = config.channels.max(1) as usize;
        let mut thin = Thin::new(config.sample_rate.0 as f32);
        let hear = move |all: &[T], _: &cpal::InputCallbackInfo| {
            let mut out = Vec::with_capacity(all.len() / channels);
            for f in all.chunks_exact(channels) {
                let x = f.iter().map(|x| f32::from_sample(*x)).sum::<f32>() / channels as f32;
                thin.take(x, &mut out);
            }
            let _ = send.send(Ok(out));
        };
        device.build_input_stream(config, hear, |_| {}, None)
    }
    let (config, send) = (kind.config(), send.clone());
    let stream = match kind.sample_format() {
        cpal::SampleFormat::I16 => build::<i16>(device, &config, send),
        cpal::SampleFormat::I32 => build::<i32>(device, &config, send),
        cpal::SampleFormat::U16 => build::<u16>(device, &config, send),
        _ => build::<f32>(device, &config, send),
    };
    let stream = stream.map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok(stream)
}
