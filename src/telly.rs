//! Robots with a television for a head, who show on it how they feel. The face is a small
//! picture that is worked out here, so that it is the same in person and on the radio.
//! Only for the eye, like the rest of figure.rs.
use glam::Vec3;
/// Pixels across and down, how large one is in cells, and where the middle of the glass is
/// from between the eyes. Its front is as far out as that says.
pub const WIDE: i32 = 20;
pub const TALL: i32 = 14;
pub const DOT: f32 = 0.38;
pub const GLASS: Vec3 = Vec3::new(0., 0.8, -4.25);
/// What is on the screen besides what the eyes and the mouth of anybody else would do.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Show {
    #[default]
    Face,
    /// Something good has happened.
    Joy,
    /// There is fire or no air here.
    Alarm,
    /// The battery is low. This comes and goes.
    Battery,
    /// Nothing has happened for a while.
    Saver,
    /// Switched off for good.
    Off,
}
/// As in figure::Act.
#[derive(Clone, Copy, Debug, Default)]
pub struct Mug {
    pub show: Show,
    pub time: f32,
    pub shut: f32,
    pub mood: f32,
    pub gaze: Vec3,
    pub open: f32,
    /// Knocked out.
    pub out: bool,
}
/// The rows from the top, with the pixel at the left in the lowest bit.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Screen([u32; TALL as usize]);
impl Screen {
    pub fn lit(&self, x: i32, y: i32) -> bool {
        (0..WIDE).contains(&x) && (0..TALL).contains(&y) && self.0[y as usize] >> x & 1 == 1
    }
    fn set(&mut self, x: i32, y: i32) {
        if (0..WIDE).contains(&x) && (0..TALL).contains(&y) {
            self.0[y as usize] |= 1 << x;
        }
    }
    fn fill(&mut self, xs: std::ops::RangeInclusive<i32>, ys: std::ops::RangeInclusive<i32>) {
        for y in ys {
            xs.clone().for_each(|x| self.set(x, y));
        }
    }
    /// For trace.wgsl: 24 pixels in each number, as a float holds no more than that exactly.
    /// The last one is below zero, so that it is not taken for a piece of a body.
    pub fn rows(&self) -> [[f32; 4]; 3] {
        let mut all = [0u32; 12];
        for n in (0..WIDE * TALL).filter(|n| self.lit(n % WIDE, n / WIDE)) {
            all[n as usize / 24] |= 1 << (n % 24);
        }
        let mut out = [[0.; 4]; 3];
        for (k, bits) in all.into_iter().enumerate() {
            out[k / 4][k % 4] = if k == 11 { -1. - bits as f32 } else { bits as f32 };
        }
        out
    }
}
/// Back and forth between 0 and `most`.
fn bounce(n: i32, most: i32) -> i32 {
    most - (n.rem_euclid(2 * most) - most).abs()
}
impl Mug {
    pub fn screen(&self) -> Screen {
        let mut s = Screen::default();
        match self.show {
            // The last of the picture, as an old tube has it.
            Show::Off => s.fill(7..=12, 7..=7),
            _ if self.out => {
                for k in 0..5 {
                    for left in [3, 12] {
                        s.set(left + k, 3 + k);
                        s.set(left + 4 - k, 3 + k);
                    }
                }
                s.fill(6..=13, 11..=11);
            }
            Show::Battery if self.time.rem_euclid(4.) < 1.6 => {
                s.fill(3..=15, 4..=4);
                s.fill(3..=15, 10..=10);
                s.fill(3..=3, 4..=10);
                s.fill(15..=15, 4..=10);
                s.fill(16..=16, 6..=8);
                if self.time.rem_euclid(0.8) < 0.5 {
                    s.fill(5..=6, 6..=8);
                }
            }
            Show::Saver => {
                let n = (self.time * 3.) as i32;
                let (x, y) = (bounce(n, WIDE - 5), bounce(n + 4, TALL - 4));
                s.fill(x..=x + 4, y..=y + 3);
                // A small face of its own.
                for (a, b) in [(1, 1), (3, 1), (1, 2), (2, 2), (3, 2)] {
                    s.0[(y + b) as usize] &= !(1 << (x + a));
                }
            }
            _ => self.face(&mut s),
        }
        s
    }
    fn face(&self, s: &mut Screen) {
        let (pain, sad, angry) = (self.mood < -0.8, self.mood < -0.25, self.mood > 0.35);
        let calm = !sad && !angry;
        let alarm = self.show == Show::Alarm && calm;
        let joy = self.show == Show::Joy && calm;
        // Their own right is to the left of whoever looks at them.
        let dx = -(self.gaze.x * 7.).round().clamp(-2., 2.) as i32;
        let dy = -(self.gaze.y * 5.).round().clamp(-1., 1.) as i32;
        for side in 0..2 {
            for c in 0..5 {
                for y in 3..8 {
                    // From the outside to the middle of the face. Most eyes are four wide.
                    let x = if side == 0 { 4 + c } else { 15 - c };
                    let edge = c == 0 || c == 3;
                    let on = match () {
                        _ if pain => (c - (2 - (y - 5i32).abs()) - 1).abs() < 1,
                        _ if alarm => !(c == 0 || c == 4) && (y == 3 || y == 7) || (c == 0 || c == 4) && (4..7).contains(&y),
                        _ if c > 3 => false,
                        _ if self.shut > 0.6 => y == 6,
                        _ if joy => y == if edge { 6 } else { 5 } || y == if edge { 5 } else { 4 },
                        _ if angry => y >= 3 + (c + 1) / 2 + (c == 3) as i32 && y < 7,
                        _ if sad => y >= 3 + (4 - c) / 2 && y < 8 && !(edge && y == 7),
                        _ if self.shut > 0.2 || self.gaze.z > 0.5 => (5..8).contains(&y) && !(edge && y == 7),
                        _ => !(edge && (y == 3 || y == 7)),
                    };
                    if on {
                        let still = pain || joy;
                        s.set(x + if still { 0 } else { dx }, y + if still { 0 } else { dy });
                    }
                }
            }
        }
        if alarm && self.time.rem_euclid(0.7) < 0.45 {
            s.fill(9..=10, 0..=3);
            s.fill(9..=10, 5..=5);
        }
        let open = (self.open / 0.4).min(1.);
        // What they say goes across as a wave.
        if calm && !alarm && open > 0.08 {
            for x in 5..15 {
                let middle = 1. - (x as f32 - 9.5).abs() / 7.;
                let high = (3.4 * open * middle * (x as f32 * 1.7 + self.time * 19.).sin().abs()).round() as i32;
                s.fill(x..=x, 11 - high.min(2)..=11 + high.min(2));
            }
            return;
        }
        let gap = (open * 2.).round() as i32;
        match () {
            _ if pain || angry => {
                for x in 5..15 {
                    let tooth = x % 2;
                    s.set(x, 10 + tooth);
                    if gap > 0 {
                        s.set(x, 11 + gap - tooth);
                    }
                }
            }
            _ if sad => {
                s.fill(7..=12, 10..=10);
                s.fill(6..=6, 11..=11);
                s.fill(13..=13, 11..=11);
                if gap > 0 {
                    s.fill(7..=12, 11 + gap / 2..=11 + gap / 2);
                }
            }
            _ if alarm => {
                s.fill(8..=11, 10..=12);
                s.0[11] &= !(0b11 << 9);
            }
            _ if joy => {
                s.fill(5..=14, 9..=9);
                s.fill(6..=13, 10..=10);
                s.fill(7..=12, 11..=11);
            }
            _ if self.gaze.z > 0.5 => s.fill(8..=11, 11..=11),
            _ => {
                s.fill(7..=12, 11..=11);
                s.set(6, 10);
                s.set(13, 10);
            }
        }
    }
}
