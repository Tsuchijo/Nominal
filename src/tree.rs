//! A tree of boxes around everything that moves by itself: guns, loose things, wreckage,
//! people and switches. A ray only looks at what is in the boxes it goes through. Hulls
//! are not in it, since for those the grid of bricks is quicker, see Store in renderer.rs.
use glam::Vec3;
/// What a leaf is, as in trace.wgsl.
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Gun = 1,
    Item,
    Piece,
    Person,
    Handle,
}
pub struct Leaf {
    at: Vec3,
    reach: f32,
    kind: Kind,
    index: usize,
}
/// Rows for the GPU, two to a node, each before all that is under it: a corner of its box
/// and which node to go on with if the ray misses that, then the other corner and what is
/// there, 0 for more nodes.
pub fn grow(mut all: Vec<Leaf>, most: usize) -> Vec<[f32; 4]> {
    all.truncate(most);
    let mut rows = Vec::with_capacity(4 * all.len());
    if !all.is_empty() {
        split(&mut all, &mut rows);
    }
    rows
}
fn split(all: &mut [Leaf], rows: &mut Vec<[f32; 4]>) {
    let lo = all.iter().fold(Vec3::INFINITY, |a, l| a.min(l.at - l.reach));
    let hi = all.iter().fold(Vec3::NEG_INFINITY, |a, l| a.max(l.at + l.reach));
    let at = rows.len();
    let code = match all {
        [l] => l.kind as usize * 4096 + l.index,
        _ => 0,
    };
    rows.extend([lo.extend(0.).to_array(), hi.extend(code as f32).to_array()]);
    if all.len() > 1 {
        let (a, b) = all.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), l| (a.min(l.at), b.max(l.at)));
        let wide = b - a;
        let k = if wide.x >= wide.y && wide.x >= wide.z { 0 } else if wide.y >= wide.z { 1 } else { 2 };
        let half = all.len() / 2;
        all.select_nth_unstable_by(half, |a, b| a.at[k].total_cmp(&b.at[k]));
        let (a, b) = all.split_at_mut(half);
        split(a, rows);
        split(b, rows);
    }
    rows[at][3] = (rows.len() / 2) as f32;
}
fn point(r: &[f32; 4]) -> Vec3 {
    Vec3::new(r[0], r[1], r[2])
}
/// From the rows that the shader gets: `n` things of each kind.
pub fn guns(rows: &[[f32; 4]], n: usize) -> impl Iterator<Item = Leaf> + '_ {
    rows.chunks_exact(3).take(n).enumerate().filter(|(_, r)| r[0][3] >= 0.5).map(|(index, r)| {
        let slide = (r[2][0] - 0.38).max(0.) * 28.;
        let reach = (r[2][1] - slide).abs().max(r[2][2].abs()) + 18.;
        Leaf { at: point(&r[0]), reach, kind: Kind::Gun, index }
    })
}
pub fn items(rows: &[[f32; 4]], n: usize) -> impl Iterator<Item = Leaf> + '_ {
    rows.chunks_exact(3)
        .take(n)
        .enumerate()
        .map(|(index, r)| Leaf { at: point(&r[0]), reach: r[0][3] * 1.74, kind: Kind::Item, index })
}
pub fn pieces(rows: &[[f32; 4]]) -> impl Iterator<Item = Leaf> + '_ {
    rows.chunks_exact(5).enumerate().map(|(index, r)| Leaf {
        at: point(&r[0]),
        reach: point(&r[1]).length() * 0.5 / r[2][3].max(1.) + 0.1,
        kind: Kind::Piece,
        index,
    })
}
pub fn people(rows: &[[u32; 4]], each: usize, n: usize) -> impl Iterator<Item = Leaf> + '_ {
    rows.chunks_exact(each).take(n).enumerate().map(|(index, r)| {
        let ball = r[0].map(f32::from_bits);
        Leaf { at: point(&ball), reach: ball[3], kind: Kind::Person, index }
    })
}
pub fn handles(rows: &[[u32; 4]], n: usize) -> impl Iterator<Item = Leaf> + '_ {
    rows.chunks_exact(6).take(n).enumerate().map(|(index, r)| {
        let (at, size) = (r[0].map(f32::from_bits), r[3].map(f32::from_bits));
        // Sticks and balls keep how they lean where others have their size.
        let reach = match at[3] {
            k if k > 2.5 && k < 3.5 || k > 4.5 && k < 5.5 => 8.,
            _ => (size[0] * size[0] + size[1] * size[1]).sqrt() + 2.7,
        };
        Leaf { at: point(&at), reach, kind: Kind::Handle, index }
    })
}
