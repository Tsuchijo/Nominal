//! Stand-ins for sounds without a recording, made out of the recipes in placeholders.toml.
//! That file says how to read them.
use crate::sounds::{self, Raw};
use std::{collections::HashMap, f32::consts::TAU, sync::OnceLock};
const RATE: f32 = 24000.;
/// Recordings that are made of each sound at most, so that a row of them is not all alike.
pub const TAKES: usize = 3;
/// What metal rings with, on top of the pitch that it is said to have.
const RINGS: [f32; 7] = [1., 1.593, 2.136, 2.83, 3.71, 4.87, 6.24];
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Sin,
    Tri,
    Saw,
    Sq,
    Hiss,
    Hit,
    Thud,
    Crack,
}
#[derive(Clone, Copy)]
struct Layer {
    kind: Kind,
    from: f32,
    to: f32,
    start: f32,
    long: f32,
    loud: f32,
    at: f32,
    de: f32,
    am: f32,
    gate: f32,
    vib: f32,
    by: f32,
    rep: usize,
    gap: f32,
    up: f32,
    q: f32,
    f: f32,
}
fn layer(text: &str) -> Option<Layer> {
    let mut w = text.split_whitespace();
    let kind = match w.next()? {
        "sin" => Kind::Sin,
        "tri" => Kind::Tri,
        "saw" => Kind::Saw,
        "sq" => Kind::Sq,
        "hiss" => Kind::Hiss,
        "hit" => Kind::Hit,
        "thud" => Kind::Thud,
        "crack" => Kind::Crack,
        _ => return None,
    };
    let pitch = w.next()?;
    let (from, to) = pitch.split_once('>').unwrap_or((pitch, pitch));
    let mut n = || w.next()?.parse::<f32>().ok();
    let (from, to) = (from.parse().ok()?, to.parse().ok()?);
    let (start, long, loud) = (n()?, n()?, n()?);
    let mut l = Layer { kind, from, to, start, long, loud, at: 0.004, de: 0., am: 0., gate: 0., vib: 0., by: 0., rep: 1, gap: 0., up: 1., q: 1., f: 3000. };
    for o in w {
        let (k, v) = o.split_once('=')?;
        let v = v.parse::<f32>().ok()?;
        match k {
            "at" => l.at = v,
            "de" => l.de = v,
            "am" => l.am = v,
            "gate" => l.gate = v,
            "vib" => l.vib = v,
            "by" => l.by = v,
            "rep" => l.rep = v as usize,
            "gap" => l.gap = v,
            "up" => l.up = v,
            "q" => l.q = v,
            "f" => l.f = v,
            _ => return None,
        }
    }
    (l.from > 0. && l.to > 0. && l.long > 0. && l.q > 0.).then_some(l)
}
fn recipes() -> &'static HashMap<String, Vec<Layer>> {
    static ALL: OnceLock<HashMap<String, Vec<Layer>>> = OnceLock::new();
    ALL.get_or_init(|| {
        let text: HashMap<String, Vec<String>> =
            toml::from_str(include_str!("../placeholders.toml")).unwrap_or_else(|e| panic!("placeholders.toml: {e}"));
        let read = |id: &str, t: &String| layer(t).unwrap_or_else(|| panic!("placeholders.toml: {id}: cannot read \"{t}\""));
        text.iter().map(|(id, all)| (id.clone(), all.iter().map(|t| read(id, t)).collect())).collect()
    })
}
/// Read the recipes, so that a mistake in them shows at once.
pub fn check() {
    for id in recipes().keys() {
        assert!(sounds::find(id).is_some(), "placeholders.toml: there is no sound called {id}");
    }
}
struct Dice(u32);
impl Dice {
    fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }
    fn both(&mut self) -> f32 {
        self.unit() * 2. - 1.
    }
}
/// A filter that leaves what is around one pitch.
#[derive(Default)]
struct Band(f32, f32);
impl Band {
    fn pass(&mut self, x: f32, f: f32, q: f32) -> f32 {
        let g = (std::f32::consts::PI * (f / RATE).min(0.45)).tan();
        let k = 1. / q;
        let v = (self.0 + g * (x - self.1)) / (1. + g * (g + k));
        let w = self.1 + g * v;
        (self.0, self.1) = (2. * v - self.0, 2. * w - self.1);
        v * k
    }
}
/// Takes the edge off a jump in a wave, which would sound like something else.
fn round(p: f32, step: f32) -> f32 {
    if p < step {
        let t = p / step;
        2. * t - t * t - 1.
    } else if p > 1. - step {
        let t = (p - 1.) / step;
        t * t + 2. * t + 1.
    } else {
        0.
    }
}
fn play(l: &Layer, start: f32, pitch: f32, out: &mut [f32], dice: &mut Dice) {
    let n = (l.long * RATE) as usize;
    let struck = matches!(l.kind, Kind::Hit | Kind::Thud);
    let de = if l.de == 0. && struck { l.long / 4.5 } else { l.de };
    let (mut phase, mut band, mut dull) = (0f32, Band::default(), 0f32);
    let mut rings = [0f32; RINGS.len()];
    let (mut spit, mut kick) = (0f32, 0f32);
    let dt = 1. / RATE;
    for (i, o) in out.iter_mut().skip((start * RATE) as usize).take(n).enumerate() {
        let t = i as f32 * dt;
        let share = t / l.long;
        let f = l.from * (l.to / l.from).powf(share) * pitch * (1. + l.by * (TAU * l.vib * t).sin());
        let step = f * dt;
        phase = (phase + step).fract();
        let saw = || 2. * phase - 1. - round(phase, step);
        let x = match l.kind {
            Kind::Sin => (TAU * phase).sin(),
            Kind::Tri => 1. - 4. * (phase - 0.5).abs(),
            Kind::Saw => saw() * 0.7,
            Kind::Sq => (if phase < 0.5 { 1. } else { -1. } + round(phase, step) - round((phase + 0.5).fract(), step)) * 0.6,
            // A narrow band has less in it, which this makes up for.
            Kind::Hiss => band.pass(dice.both(), f, l.q) * (4000. * l.q / f).sqrt().clamp(0.7, 9.),
            Kind::Hit => {
                let mut x = dice.both() * (-t / 0.003).exp() * 0.7;
                for (k, (p, ring)) in rings.iter_mut().zip(RINGS).enumerate() {
                    *p = (*p + step * ring).fract();
                    if f * ring < RATE * 0.45 {
                        x += (TAU * *p).sin() * 0.45 / (1. + k as f32 * 0.4) * (-t / de * k as f32 * 0.5).exp();
                    }
                }
                x
            }
            Kind::Thud => {
                // It starts high and falls at once.
                kick = (kick + step * (0.75 + 1.2 * (-t / 0.03).exp())).fract();
                dull += (dice.both() - dull) * 0.12;
                (TAU * kick).sin() + dull * 2.5 * (-t / 0.03).exp()
            }
            Kind::Crack => {
                if dice.unit() < l.from * dt {
                    spit = 0.3 + 0.7 * dice.unit();
                }
                spit *= 1. - dt / 0.003;
                band.pass(dice.both() * spit, l.f, 1.2) * 4.
            }
        };
        let swell = if l.at > 0. { (t / l.at).min(1.) } else { 1. };
        let end = ((l.long - t) / 0.012).min(1.);
        let die = if de > 0. { (-t / de).exp() } else { 1. };
        let wobble = if l.am > 0. { 0.65 + 0.35 * (TAU * l.am * t).sin() } else { 1. };
        let gate = if l.gate > 0. { ((TAU * l.gate * t).sin() * 6. + 0.5).clamp(0., 1.) } else { 1. };
        *o += x * l.loud * swell * end * die * wobble * gate;
    }
}
/// How many of them there are of a sound.
pub fn takes(i: usize) -> usize {
    let d = &sounds::defs()[i];
    if recipes().contains_key(&d.id) { d.takes.min(TAKES) } else { 0 }
}
/// One of them, the same every time.
pub fn make(i: usize, take: usize) -> Option<Raw> {
    let d = &sounds::defs()[i];
    let all = recipes().get(&d.id)?;
    let seed = d.id.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    let mut dice = Dice(seed.wrapping_add(take as u32 * 0x9e37_79b9) | 1);
    let other = [1., 0.93, 1.08][take % 3];
    let end = |l: &Layer| l.start + l.long + l.gap * (l.rep.max(1) - 1) as f32;
    let long = all.iter().map(end).fold(0f32, f32::max);
    let mut data = vec![0.; (long * RATE) as usize + 1];
    for l in all {
        for k in 0..l.rep.max(1) {
            play(l, l.start + l.gap * k as f32, other * l.up.powi(k as i32), &mut data, &mut dice);
        }
    }
    let top = data.iter().fold(0f32, |a, x| a.max(x.abs())).max(1e-6);
    // The end of a loop is blended with its start, so it must not fade by itself.
    data.iter_mut().for_each(|x| *x *= 0.8 / top);
    Some(Raw { rate: RATE, channels: 1, data })
}
