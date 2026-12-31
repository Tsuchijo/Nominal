//! The list of sounds in sounds.toml, and the recordings for them in sounds/. A game that
//! is started inside the project reads that folder and keeps up with it, so a new recording
//! can be heard at once. Any other has the recordings that it was built with.
use crate::placeholder;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, OnceLock, RwLock,
    },
    time::{Duration, SystemTime},
};
include!(concat!(env!("OUT_DIR"), "/sounds.rs"));
const LIST: &str = include_str!("../sounds.toml");
/// Endings of files that can be read.
pub const KINDS: [&str; 11] = ["wav", "wave", "aif", "aiff", "caf", "flac", "ogg", "mp3", "m4a", "mp4", "aac"];
/// How loud the loudest moment of every recording is made, and the most that takes. Then
/// it does not matter how far from the microphone each of them was.
const LOUD: f32 = 0.2;
const BOOST: f32 = 24.;
/// What counts as silence at either end, as a share of the loudest sample.
const HUSH: f32 = 0.01;
/// Seconds that the two ends of a loop are blended over, and the longest recording.
const BLEND: f32 = 0.12;
pub const LONGEST: f32 = 90.;
/// A way for sound to get to the ear. See ears.rs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum By {
    Air,
    Hull,
    Gas,
    Touch,
    Helmet,
    Alarm,
    Flat,
}
impl By {
    pub fn name(self) -> &'static str {
        match self {
            By::Air => "air",
            By::Hull => "hull",
            By::Gas => "gas",
            By::Touch => "touch",
            By::Helmet => "helmet",
            By::Alarm => "alarm",
            By::Flat => "flat",
        }
    }
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Def {
    pub id: String,
    pub group: String,
    pub title: String,
    pub like: String,
    pub when: String,
    pub length: String,
    #[serde(default = "one")]
    pub takes: usize,
    #[serde(default, rename = "loop")]
    pub looped: bool,
    pub by: Vec<By>,
    #[serde(default)]
    pub volume: f32,
    #[serde(default = "near")]
    pub reach: f32,
    #[serde(default)]
    pub gap: f32,
    #[serde(default)]
    pub every: f32,
    #[serde(default)]
    pub urgent: bool,
    #[serde(default)]
    pub once: bool,
}
fn one() -> usize {
    1
}
fn near() -> f32 {
    5.
}
#[derive(serde::Deserialize)]
struct List {
    sound: Vec<Def>,
}
/// All of them, in the order that people read them in.
pub fn defs() -> &'static [Def] {
    static ALL: OnceLock<Vec<Def>> = OnceLock::new();
    ALL.get_or_init(|| toml::from_str::<List>(LIST).unwrap_or_else(|e| panic!("sounds.toml: {e}")).sound)
}
/// Read the list, so that a mistake in it shows at once.
pub fn check() {
    let mut seen = std::collections::HashSet::new();
    for d in defs() {
        assert!(seen.insert(&d.id), "sounds.toml: {} is in there twice", d.id);
        assert!(!d.by.is_empty() && d.takes > 0 && d.reach > 0., "sounds.toml: {}", d.id);
    }
}
pub fn find(id: &str) -> Option<usize> {
    static BY_ID: OnceLock<HashMap<&'static str, usize>> = OnceLock::new();
    BY_ID.get_or_init(|| defs().iter().enumerate().map(|(i, d)| (d.id.as_str(), i)).collect()).get(id).copied()
}
/// A recording that is ready to play.
pub struct Clip {
    pub rate: f32,
    pub channels: usize,
    pub data: Vec<i16>,
}
impl Clip {
    pub fn frames(&self) -> usize {
        self.data.len() / self.channels
    }
    pub fn seconds(&self) -> f32 {
        self.frames() as f32 / self.rate
    }
}
/// A recording as it is in its file.
pub struct Raw {
    pub rate: f32,
    pub channels: usize,
    pub data: Vec<f32>,
}
/// Read a file of any kind that is known. `kind` is its ending, which is only a hint.
pub fn decode(bytes: Vec<u8>, kind: &str) -> Result<Raw, String> {
    use symphonia::core::{audio::SampleBuffer, codecs::DecoderOptions, errors::Error, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};
    let source = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut hint = Hint::new();
    hint.with_extension(kind);
    let gapless = FormatOptions { enable_gapless: true, ..Default::default() };
    let known = symphonia::default::get_probe().format(&hint, source, &gapless, &MetadataOptions::default());
    let mut format = known.map_err(|_| "this is not a sound file that the game can read")?.format;
    let track = format.default_track().ok_or("there is no sound in this file")?;
    let (id, params) = (track.id, track.codec_params.clone());
    let mut decoder = symphonia::default::get_codecs()
        .make(&params, &DecoderOptions::default())
        .map_err(|_| "the game cannot read this sort of sound. WAV, FLAC, MP3, AAC and OGG Vorbis work")?;
    let mut raw = Raw { rate: 0., channels: 0, data: Vec::new() };
    let mut some = None;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            // That is how it says that the file is over.
            Err(_) => break,
        };
        if packet.track_id() != id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(part) => {
                let spec = *part.spec();
                if raw.channels == 0 {
                    (raw.rate, raw.channels) = (spec.rate as f32, spec.channels.count());
                }
                if spec.channels.count() != raw.channels {
                    break;
                }
                let room = part.capacity() as u64;
                let buffer = some.get_or_insert_with(|| SampleBuffer::<f32>::new(room, spec));
                if buffer.capacity() < part.capacity() * raw.channels {
                    *buffer = SampleBuffer::new(room, spec);
                }
                buffer.copy_interleaved_ref(part);
                raw.data.extend_from_slice(buffer.samples());
                if raw.data.len() as f32 > raw.rate * raw.channels as f32 * LONGEST {
                    break;
                }
            }
            Err(Error::DecodeError(_)) => {}
            Err(_) => break,
        }
    }
    raw.data.iter_mut().filter(|x| !x.is_finite()).for_each(|x| *x = 0.);
    match raw.data.is_empty() || raw.channels == 0 || raw.rate < 1000. {
        true => Err("there is no sound in this file".into()),
        false => Ok(raw),
    }
}
/// What the game does to every recording: one channel for what has a place in the world, no
/// silence at the start, the same loudness for all, and loops without a seam.
pub fn prepare(raw: &Raw, d: &Def) -> Result<Clip, String> {
    let wide = raw.channels == 2 && d.by.contains(&By::Flat);
    let n = raw.channels;
    let mut data: Vec<f32> = match wide {
        true => raw.data.clone(),
        false => raw.data.chunks_exact(n).map(|f| f.iter().sum::<f32>() / n as f32).collect(),
    };
    let channels = if wide { 2 } else { 1 };
    // A microphone may push everything to one side.
    let mean = data.iter().sum::<f32>() / data.len().max(1) as f32;
    data.iter_mut().for_each(|x| *x -= mean);
    let top = data.iter().fold(0f32, |a, x| a.max(x.abs()));
    if top < 1e-4 {
        return Err("this recording is silent".into());
    }
    let loud = |x: &f32| x.abs() > top * HUSH;
    let first = data.iter().position(loud).unwrap_or(0) / channels;
    let last = data.iter().rposition(loud).unwrap_or(0) / channels + 1;
    // A little is left, so that nothing begins with a click.
    let ease = (raw.rate * 0.003) as usize;
    data.truncate((last + ease * 4) * channels);
    data.drain(..first.saturating_sub(ease) * channels);
    // The loudest twentieth of a second counts, as it does for the ear.
    let some = ((raw.rate * 0.05) as usize * channels).clamp(1, data.len());
    let power = |w: &[f32]| (w.iter().map(|x| x * x).sum::<f32>() / some as f32).sqrt();
    let level = data.chunks(some).map(power).fold(0f32, f32::max).max(1e-5);
    let gain = (LOUD / level).min(10f32.powf(BOOST / 20.)).min(0.98 / top);
    let mut frames = data.len() / channels;
    if d.looped {
        let blend = ((raw.rate * BLEND) as usize).min(frames / 4);
        let whole = frames - blend;
        for i in 0..blend {
            let t = (i as f32 + 0.5) / blend as f32 * std::f32::consts::FRAC_PI_2;
            for c in 0..channels {
                let (a, b) = (data[i * channels + c], data[(whole + i) * channels + c]);
                data[i * channels + c] = a * t.sin() + b * t.cos();
            }
        }
        frames = whole;
        data.truncate(frames * channels);
    } else {
        for i in 0..ease.min(frames / 2) {
            let t = i as f32 / ease as f32;
            for c in 0..channels {
                data[i * channels + c] *= t;
                data[(frames - 1 - i) * channels + c] *= t;
            }
        }
    }
    let whole = |x: &f32| (x * gain * 32767.).clamp(-32767., 32767.) as i16;
    match frames < 16 {
        true => Err("this recording is too short".into()),
        false => Ok(Clip { rate: raw.rate, channels, data: data.iter().map(whole).collect() }),
    }
}
/// Which sound a file is for: everything before the first dot.
pub fn owner(file: &str) -> Option<usize> {
    let (id, rest) = file.split_once('.')?;
    let kind = rest.rsplit('.').next()?.to_ascii_lowercase();
    KINDS.contains(&kind.as_str()).then(|| find(id))?
}
pub fn kind(file: &str) -> String {
    file.rsplit('.').next().unwrap_or("").to_ascii_lowercase()
}
/// The folder of the recordings, if this was started inside the project. NOMINAL_SOUNDS
/// names another.
pub fn folder() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("NOMINAL_SOUNDS") {
        return Some(p.into());
    }
    let f = crate::workshop::folder()?;
    Some(f.scenarios.parent()?.join("sounds"))
}
/// Decibels that the page has added to some of them.
pub const LEVELS: &str = "levels.toml";
pub fn levels(text: &str) -> HashMap<String, f32> {
    let all: toml::Table = toml::from_str(text).unwrap_or_default();
    let number = |v: &toml::Value| v.as_float().or(v.as_integer().map(|n| n as f64));
    all.iter().filter_map(|(k, v)| Some((k.clone(), number(v)?.clamp(-40., 20.) as f32))).collect()
}
/// Whether the stand-ins are wanted, as the page has it.
pub fn stand_in(text: &str) -> bool {
    let all: toml::Table = toml::from_str(text).unwrap_or_default();
    all.get("placeholders").and_then(|v| v.as_bool()).unwrap_or(true)
}
/// Everything that is ready to play. It fills up while the game goes on.
pub struct Store {
    takes: RwLock<Vec<Vec<(String, Arc<Clip>)>>>,
    gains: RwLock<Vec<f32>>,
    /// For those that have no recording, if they are wanted.
    stand: OnceLock<Vec<Vec<Arc<Clip>>>>,
    wanted: AtomicBool,
}
impl Store {
    pub fn open() -> Arc<Self> {
        let n = defs().len();
        let s = Arc::new(Self { takes: RwLock::new(vec![Vec::new(); n]), gains: RwLock::new(vec![1.; n]), stand: OnceLock::new(), wanted: AtomicBool::new(true) });
        s.weigh("");
        let own = s.clone();
        let work = move || match folder() {
            Some(dir) => own.keep_up(&dir),
            None => own.unpack(),
        };
        let _ = std::thread::Builder::new().name("sounds".into()).spawn(work);
        s
    }
    /// One of the recordings of a sound. The same number gives the same one.
    pub fn take(&self, i: usize, roll: u32) -> Option<Arc<Clip>> {
        let all = self.takes.read().ok()?;
        let own = &all[i];
        if own.is_empty() {
            let stand = self.stand(i);
            return stand.get(roll as usize % stand.len().max(1)).cloned();
        }
        own.get(roll as usize % own.len()).map(|t| t.1.clone())
    }
    fn stand(&self, i: usize) -> &[Arc<Clip>] {
        let all = self.stand.get().filter(|_| self.wanted.load(Ordering::Relaxed));
        all.map_or(&[], |a| a[i].as_slice())
    }
    /// Make all of the stand-ins.
    fn fill_in(&self) {
        let one = |i: usize, k| Some(Arc::new(prepare(&placeholder::make(i, k)?, &defs()[i]).ok()?));
        let all = (0..defs().len()).map(|i| (0..placeholder::takes(i)).filter_map(|k| one(i, k)).collect());
        let _ = self.stand.set(all.collect());
    }
    pub fn has(&self, i: usize) -> bool {
        self.takes.read().is_ok_and(|t| !t[i].is_empty()) || !self.stand(i).is_empty()
    }
    pub fn gain(&self, i: usize) -> f32 {
        self.gains.read().map_or(1., |g| g[i])
    }
    fn weigh(&self, text: &str) {
        let own = levels(text);
        self.wanted.store(stand_in(text), Ordering::Relaxed);
        let gain = |d: &Def| 10f32.powf((d.volume + own.get(&d.id).copied().unwrap_or(0.)) / 20.);
        if let Ok(mut g) = self.gains.write() {
            *g = defs().iter().map(gain).collect();
        }
    }
    fn put(&self, file: &str, bytes: Vec<u8>) {
        let Some(i) = owner(file) else { return };
        match decode(bytes, &kind(file)).and_then(|raw| prepare(&raw, &defs()[i])) {
            Ok(clip) => {
                if let Ok(mut all) = self.takes.write() {
                    all[i].retain(|t| t.0 != file);
                    all[i].push((file.to_owned(), Arc::new(clip)));
                    all[i].sort_by(|a, b| a.0.cmp(&b.0));
                }
            }
            Err(why) => crate::diagnostics::note(&format!("sounds/{file}: {why}")),
        }
    }
    /// What the game was built with.
    fn unpack(&self) {
        for (file, bytes) in RECORDINGS {
            match *file == LEVELS {
                true => self.weigh(std::str::from_utf8(bytes).unwrap_or("")),
                false => self.put(file, bytes.to_vec()),
            }
        }
        self.fill_in();
    }
    /// Read a folder, and again whatever changes in it, for as long as the game runs.
    fn keep_up(self: Arc<Self>, dir: &Path) {
        let mut known: HashMap<String, (SystemTime, u64)> = HashMap::new();
        // Nobody listens any more once this is the last one.
        while Arc::strong_count(&self) > 1 {
            let mut now = HashMap::new();
            for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let (Ok(name), Ok(m)) = (f.file_name().into_string(), f.metadata()) else { continue };
                if owner(&name).is_some() || name == LEVELS {
                    now.insert(name, (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()));
                }
            }
            for name in known.keys().filter(|k| !now.contains_key(*k)) {
                match owner(name) {
                    Some(i) => {
                        if let Ok(mut all) = self.takes.write() {
                            all[i].retain(|t| &t.0 != name);
                        }
                    }
                    None => self.weigh(""),
                }
            }
            let mut fresh: Vec<&String> = now.keys().filter(|k| known.get(*k) != now.get(*k)).collect();
            fresh.sort();
            for name in fresh {
                let Ok(bytes) = std::fs::read(dir.join(name)) else { continue };
                match name == LEVELS {
                    true => self.weigh(std::str::from_utf8(&bytes).unwrap_or("")),
                    false => self.put(name, bytes),
                }
            }
            known = now;
            if self.stand.get().is_none() {
                self.fill_in();
            }
            std::thread::sleep(Duration::from_millis(700));
        }
    }
}
