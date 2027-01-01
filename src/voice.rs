//! What the crew says to each other, made small enough to send along with the controls: four
//! bits for each sample, as the difference from a guess. Every packet can be read without the
//! ones before it. The sound itself never touches the rules of the game.
/// Samples a second, and in each packet.
pub const RATE: u32 = 16000;
pub const LONG: usize = 320;
/// Bytes of one.
pub const SIZE: usize = 3 + LONG / 2;
const STEPS: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66, 73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190,
    209, 230, 253, 279, 307, 337, 371, 408, 449, 494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272, 2499,
    2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493, 10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350,
    22385, 24623, 27086, 29794, 32767,
];
/// The guess for the next sample, and which step it goes by.
#[derive(Clone, Copy, Default)]
struct Guess {
    value: i32,
    step: i32,
}
impl Guess {
    fn take(&mut self, code: u8) -> i32 {
        let size = STEPS[self.step as usize];
        let part = |bit: u8, n: i32| if code & bit != 0 { n } else { 0 };
        let by = (size >> 3) + part(4, size) + part(2, size >> 1) + part(1, size >> 2);
        self.value = (self.value + if code & 8 != 0 { -by } else { by }).clamp(-32768, 32767);
        self.step = (self.step + [-1, -1, -1, -1, 2, 4, 6, 8][(code & 7) as usize]).clamp(0, 88);
        self.value
    }
    fn code(&self, x: i32) -> u8 {
        let off = x - self.value;
        let n = (off.abs() * 4 / STEPS[self.step as usize]).min(7) as u8;
        n | if off < 0 { 8 } else { 0 }
    }
}
#[derive(Default)]
pub struct Coder(Guess);
impl Coder {
    /// Samples from -1 to 1, as many as go into a packet.
    pub fn pack(&mut self, samples: &[f32]) -> Vec<u8> {
        let mut out = (self.0.value as i16).to_le_bytes().to_vec();
        out.push(self.0.step as u8);
        let mut codes = samples.iter().map(|x| {
            let code = self.0.code((x.clamp(-1., 1.) * 32767.) as i32);
            self.0.take(code);
            code
        });
        while let Some(a) = codes.next() {
            out.push(a | codes.next().unwrap_or(0) << 4);
        }
        out
    }
}
/// None if that is no packet.
pub fn unpack(b: &[u8]) -> Option<Vec<f32>> {
    if b.len() != SIZE || b[2] > 88 {
        return None;
    }
    let mut g = Guess { value: i16::from_le_bytes([b[0], b[1]]) as i32, step: b[2] as i32 };
    Some(b[3..].iter().flat_map(|c| [c & 15, c >> 4]).map(|c| g.take(c) as f32 / 32768.).collect())
}
