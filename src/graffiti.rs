//! What raiders spray on their hulls: fat bubble letters with an outline, and quick tags
//! by hand. Drawn once at the start, from the strokes of letters, as colors with alpha.
use nominal::torpedo::noise;
pub const PIECES: usize = 16;
pub const W: usize = 192;
pub const H: usize = 80;
/// Strokes of a letter in a box 4 wide and 6 high, from its lower left corner. Each
/// stroke is a chain of points, two digits to a point.
fn strokes(c: char) -> &'static [&'static str] {
    match c {
        'A' => &["00264 0", "1232"],
        'B' => &["0006263534330333", "334241300000"],
        'C' => &["4536160501103041"],
        'D' => &["00062645412000"],
        'E' => &["46060040", "0333"],
        'F' => &["460600", "0333"],
        'G' => &["45361605011030414323"],
        'H' => &["0006", "4046", "0343"],
        'I' => &["2026"],
        'J' => &["4641301001"],
        'K' => &["0006", "460340"],
        'L' => &["060040"],
        'M' => &["0006234640"],
        'N' => &["00064046"],
        'O' => &["1030414536160501 10"],
        'P' => &["000636454433 03"],
        'Q' => &["1030414536160501 10", "2240"],
        'R' => &["000636454433 03", "2340"],
        'S' => &["45361605041342413010 01"],
        'T' => &["0646", "2620"],
        'U' => &["0601103041 46"],
        'V' => &["062046"],
        'W' => &["0610233046"],
        'X' => &["0046", "0640"],
        'Y' => &["062346", "2320"],
        'Z' => &["06460040"],
        '0' => &["1030414536160501 10", "0145"],
        '1' => &["152620"],
        '3' => &["0636454433234241301001"],
        '7' => &["064620"],
        _ => &[],
    }
}
type Line = [[f32; 2]; 2];
fn lines(c: char) -> Vec<Line> {
    let mut out = Vec::new();
    for s in strokes(c) {
        let n: Vec<f32> = s.chars().filter_map(|c| c.to_digit(10)).map(|d| d as f32).collect();
        let points: Vec<[f32; 2]> = n.chunks_exact(2).map(|p| [p[0] / 4., p[1] / 6.]).collect();
        out.extend(points.windows(2).map(|w| [w[0], w[1]]));
    }
    out
}
fn off(p: [f32; 2], [a, b]: &Line) -> f32 {
    let (d, q) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let t = ((q[0] * d[0] + q[1] * d[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-6)).clamp(0., 1.);
    ((q[0] - d[0] * t).powi(2) + (q[1] - d[1] * t).powi(2)).sqrt()
}
/// In linear light: the fill below and above, the outline, and the glow around it.
const SPRAYS: [[[f32; 3]; 4]; 6] = [
    [[0.75, 0.42, 0.02], [0.85, 0.68, 0.1], [0.012, 0.01, 0.01], [0.6, 0.03, 0.02]],
    [[0.62, 0.62, 0.6], [0.8, 0.8, 0.78], [0.02, 0.02, 0.05], [0.03, 0.2, 0.5]],
    [[0.55, 0.02, 0.14], [0.85, 0.16, 0.3], [0.85, 0.85, 0.8], [0.02, 0.015, 0.02]],
    [[0.02, 0.32, 0.36], [0.1, 0.62, 0.5], [0.012, 0.01, 0.012], [0.75, 0.7, 0.5]],
    [[0.2, 0.05, 0.42], [0.55, 0.12, 0.6], [0.85, 0.75, 0.1], [0.02, 0.01, 0.03]],
    [[0.25, 0.5, 0.03], [0.6, 0.75, 0.06], [0.015, 0.02, 0.01], [0.5, 0.05, 0.02]],
];
const BIG: [&str; 8] = ["SKULZ", "RUST", "VOID", "GRIM", "LOOT", "ZERO", "FANG", "RATS"];
const TAGS: [&str; 8] = ["NOGODS", "KILLR", "EATVAC", "TAXED", "REAPR", "OXYGEN7", "MOTHR", "JINX13"];
fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// A color over another, both with alpha.
fn over(c: &mut [f32; 4], with: [f32; 3], a: f32) {
    let all = a + c[3] * (1. - a);
    if all > 0. {
        for k in 0..3 {
            c[k] = (with[k] * a + c[k] * c[3] * (1. - a)) / all;
        }
    }
    c[3] = all;
}
/// Places in letters: x to the right from 0 on, y up. `lean` letters stand side by side.
fn write(word: &str, seed: u32, lean: f32, wild: f32) -> Vec<Vec<Line>> {
    word.chars()
        .enumerate()
        .map(|(k, c)| {
            let r = |j: u32| noise(seed * 97 + k as u32 * 11 + j) - 0.5;
            let (turn, tall) = (r(0) * 0.5 * wild, 1. + r(1) * 0.5 * wild);
            let (up, x0) = (r(2) * 0.3 * wild, k as f32 * 0.98);
            let place = |[x, y]: [f32; 2]| {
                let (x, y) = ((x - 0.5) * 0.86, (y - 0.5) * tall);
                let (x, y) = (x * turn.cos() - y * turn.sin(), x * turn.sin() + y * turn.cos());
                [x0 + 0.5 + x + lean * y, 0.5 + up + y]
            };
            lines(c).into_iter().map(|l| l.map(place)).collect()
        })
        .collect()
}
fn throw_up(k: usize, at: [f32; 2]) -> [f32; 4] {
    let word = BIG[k % BIG.len()];
    let n = word.len() as f32;
    let [low, high, edge, halo] = SPRAYS[k % SPRAYS.len()];
    let letters = write(word, k as u32 + 1, 0.1, 0.8);
    // The word fills the picture, with room around it.
    let p = [at[0] * (n + 0.7) - 0.35, at[1] * 1.7 - 0.36];
    let near = |p: [f32; 2], l: &[Line]| l.iter().map(|l| off(p, l)).fold(9f32, f32::min);
    let mut c = [0.; 4];
    let whole = letters.iter().map(|l| near(p, l)).fold(9f32, f32::min);
    over(&mut c, halo, 0.92 * (1. - step(0.3, 0.36, whole)));
    // A shadow down to the right, then one letter over the next.
    let low_by = [p[0] - 0.07, p[1] + 0.09];
    let shade = letters.iter().map(|l| near(low_by, l)).fold(9f32, f32::min);
    over(&mut c, edge.map(|e| e * 0.5), 0.96 * (1. - step(0.21, 0.235, shade)));
    for l in &letters {
        let d = near(p, l);
        over(&mut c, edge, 1. - step(0.215, 0.235, d));
        let t = (p[1] * 0.9 + 0.12 * (p[0] * 7.).sin()).clamp(0., 1.);
        let fill = [0, 1, 2].map(|k| low[k] + (high[k] - low[k]) * step(0.35, 0.65, t));
        over(&mut c, fill, 1. - step(0.15, 0.17, d));
        // Where the light would catch a bubble.
        let shine = near([p[0] + 0.055, p[1] - 0.075], l);
        over(&mut c, [0.9; 3], 0.85 * (1. - step(0.018, 0.034, shine)) * step(0.55, 0.75, p[1]));
    }
    c
}
fn tag(k: usize, at: [f32; 2]) -> [f32; 4] {
    let word = TAGS[k % TAGS.len()];
    let n = word.len() as f32;
    let ink = [[0.012, 0.01, 0.012], [0.8, 0.8, 0.76], [0.6, 0.03, 0.02], [0.012, 0.012, 0.02]][k % 4];
    let letters = write(word, k as u32 + 31, 0.32, 1.3);
    let p = [at[0] * (n * 0.98 + 1.2) - 0.55, at[1] * 2.1 - 0.62];
    let mut d = letters.iter().flatten().map(|l| off(p, l)).fold(9f32, f32::min);
    // A line under it that ends in an arrow, and a crown or a halo over the first letter.
    let end = n * 0.98;
    let sweep: [Line; 4] = [
        [[0., -0.22], [end * 0.6, -0.3]],
        [[end * 0.6, -0.3], [end, -0.16]],
        [[end, -0.16], [end - 0.22, -0.08]],
        [[end, -0.16], [end - 0.2, -0.32]],
    ];
    d = sweep.iter().map(|l| off(p, l)).fold(d, f32::min);
    let crown: [Line; 4] = [[[0.3, 1.2], [0.36, 1.38]], [[0.36, 1.38], [0.54, 1.24]], [[0.54, 1.24], [0.72, 1.42]], [[0.72, 1.42], [0.8, 1.22]]];
    if k % 2 == 0 {
        d = crown.iter().map(|l| off(p, l)).fold(d, f32::min);
    }
    let mut c = [0.; 4];
    let thick = 0.05 + 0.02 * (p[0] * 5.).sin();
    over(&mut c, ink, 0.96 * (1. - step(thick, thick + 0.022, d)));
    // Paint that ran.
    for j in 0..5u32 {
        let r = |m: u32| noise(k as u32 * 131 + j * 7 + m);
        let x = r(0) * end;
        let long = 0.15 + 0.45 * r(1);
        let from = 0.1 + 0.5 * r(2);
        let run = off(p, &[[x, from], [x, from - long]]);
        // Only from where there is a stroke.
        let wet = letters.iter().flatten().map(|l| off([x, from], l)).fold(9f32, f32::min) < 0.06;
        if wet {
            over(&mut c, ink, 0.9 * (1. - step(0.014, 0.03, run)));
        }
    }
    c
}
/// All pieces one after another, eight bits each for red, green, blue and alpha. Colors
/// are the roots of what they are, for the dark ones.
pub fn all() -> Vec<u32> {
    let mut out = Vec::with_capacity(PIECES * W * H);
    let all: Vec<Vec<u32>> = std::thread::scope(|s| {
        let work: Vec<_> = (0..PIECES)
            .map(|k| {
                s.spawn(move || {
                    let mut out = Vec::with_capacity(W * H);
                    for y in 0..H {
                        for x in 0..W {
                            let at = [(x as f32 + 0.5) / W as f32, 1. - (y as f32 + 0.5) / H as f32];
                            let c = if k < PIECES / 2 { throw_up(k, at) } else { tag(k - PIECES / 2, at) };
                            let q = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u32;
                            out.push(q(c[0].sqrt()) | q(c[1].sqrt()) << 8 | q(c[2].sqrt()) << 16 | q(c[3]) << 24);
                        }
                    }
                    out
                })
            })
            .collect();
        work.into_iter().map(|w| w.join().unwrap()).collect()
    });
    out.extend(all.into_iter().flatten());
    out
}
