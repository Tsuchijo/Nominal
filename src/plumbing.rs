//! Pipes over the outside of a ship. The faces of its modules are one grid that goes
//! over edges and up steps, and lines find their own way across it: around ports,
//! hatches and equipment, side by side where they can, from one end of the ship to
//! the other. Equipment is then joined to the nearest of them.
use crate::{
    cladding::{sides, BLANKET, DARK, HALF, MARK, PLATE, RADIATOR, RAIL, SKIN, TUBING},
    parts::{middle, TILE},
    Volume,
};
use glam::IVec3;
use std::{
    cmp::Reverse,
    collections::{BinaryHeap, HashMap},
};
/// Cells between two places on the grid, and how many there are across a tile.
const STEP: i32 = 4;
const WIDE: i32 = 16;
const EACH: usize = (WIDE * WIDE) as usize;
/// The outermost places that still lie on the flat part when the edge is cut.
const RIM: [i32; 2] = [3, 12];
const NONE: u32 = u32::MAX;
/// What a turn costs, in cells of pipe.
const TURN: u32 = 22;
struct Face {
    tile: IVec3,
    out: IVec3,
    /// How much a line would rather go elsewhere.
    dear: u32,
}
#[derive(Clone, Copy, PartialEq)]
enum State {
    Free,
    Blocked,
    Pipe,
}
pub(crate) struct Grid {
    faces: Vec<Face>,
    index: HashMap<(IVec3, IVec3), usize>,
    /// For each place and way: the next place, and the way that is straight on.
    links: Vec<[(u32, u8); 4]>,
    state: Vec<State>,
    /// Which ways a pipe runs at each place: 1 and 2 for the axes of the face.
    runs: Vec<u8>,
    dice: u32,
}
/// A main line as it lies on a ship without equipment.
pub(crate) struct Line {
    path: Vec<usize>,
    kind: Kind,
    /// Whether each end goes into the hull.
    caps: [bool; 2],
}
/// How far a line goes around something that stands on it.
const DETOUR: u32 = 3000;
/// How a line looks.
#[derive(Clone, Copy)]
struct Kind {
    material: u8,
    thin: bool,
}
impl Grid {
    /// `bare` are the outer faces of the modules, and `taken` tells where modules are.
    pub fn new(v: &Volume, bare: &[(IVec3, IVec3)], taken: impl Fn(IVec3) -> bool, seed: u32) -> Self {
        let mut dice = seed;
        let faces: Vec<Face> = (bare.iter())
            .map(|&(tile, out)| Face { tile, out, dear: 4 + roll(&mut dice, 5) })
            .collect();
        let index = faces.iter().enumerate().map(|(i, f)| ((f.tile, f.out), i)).collect();
        let n = faces.len() * EACH;
        let mut g = Self { faces, index, links: vec![[(NONE, 0); 4]; n], state: vec![State::Free; n], runs: vec![0; n], dice };
        for i in 0..n {
            if !g.clear(v, i) {
                g.state[i] = State::Blocked;
            }
        }
        for i in 0..n {
            if g.state[i] == State::Free {
                g.links[i] = std::array::from_fn(|k| g.link(v, i, k, &taken));
            }
        }
        g
    }
    fn split(&self, i: usize) -> (&Face, i32, i32) {
        let q = (i % EACH) as i32;
        (&self.faces[i / EACH], q % WIDE, q / WIDE)
    }
    /// The four ways along a face.
    fn ways(out: IVec3) -> [IVec3; 4] {
        let (u, w) = sides(out);
        [u, -u, w, -w]
    }
    /// The lowest cell of the pipe there. It covers two cells each way.
    fn cell(&self, i: usize) -> IVec3 {
        let (f, a, b) = self.split(i);
        let (u, w) = sides(f.out);
        let up = HALF + if f.out.element_sum() > 0 { 1 } else { 2 };
        middle(f.tile) + f.out * up + u * (a * STEP - 30) + w * (b * STEP - 30)
    }
    /// Whether there is plain hull under a place and nothing on it.
    fn clear(&self, v: &Volume, i: usize) -> bool {
        let (f, a, b) = self.split(i);
        let (u, w) = sides(f.out);
        let mid = middle(f.tile) + f.out * HALF;
        let (a, b) = (a * STEP - 30, b * STEP - 30);
        // Not across a door or its ring. A port with only wall in it is just paint.
        let wall = matches!(v.get(mid), SKIN | MARK | BLANKET);
        let round = a.abs().max(b.abs()).max((a.abs() + b.abs()) * 7 / 10);
        if !wall && round < 25 && (-24..=24).filter(|k| v.get(mid + u * *k) == 11).count() > 1 {
            return false;
        }
        (-1..=2).all(|x| {
            (-1..=2).all(|y| {
                let p = mid + u * (a + x) + w * (b + y);
                (matches!(v.get(p), SKIN | MARK | BLANKET | DARK) || wall && matches!(v.get(p), 5 | 11)) && (1..=4).all(|h| v.get(p + f.out * h) == 0)
            })
        })
    }
    fn link(&self, v: &Volume, i: usize, k: usize, taken: &impl Fn(IVec3) -> bool) -> (u32, u8) {
        let (f, a, b) = self.split(i);
        let d = Self::ways(f.out)[k];
        let on = if k < 2 { a } else { b };
        let forward = k % 2 == 0;
        let at = |face: usize, a: i32, b: i32| (face * EACH) as u32 + (a + b * WIDE) as u32;
        let own = i / EACH;
        let open = |j: u32| self.state[j as usize] == State::Free;
        let last = if forward { WIDE - 1 } else { 0 };
        let next = f.tile + d;
        let step = |n: i32| if k < 2 { (n, b) } else { (a, n) };
        // To another face, which has axes of its own.
        let other = |tile: IVec3, out: IVec3, way: IVec3, along: i32| {
            let face = *self.index.get(&(tile, out))?;
            let k2 = Self::ways(out).iter().position(|w| *w == way)?;
            // The place across the way stays the same in the world.
            let (u, w) = sides(f.out);
            let cross = if k < 2 { (w, b) } else { (u, a) };
            let (u2, _) = sides(out);
            let (a2, b2) = if cross.0.abs() == u2.abs() { (cross.1, along) } else { (along, cross.1) };
            Some((at(face, a2, b2), k2 as u8))
        };
        let to = if on != last {
            let edge = RIM[forward as usize];
            if on == edge && !taken(next) && !taken(next + f.out) {
                // Over the edge, and on down the other side.
                other(f.tile, d, -f.out, RIM[(f.out.element_sum() > 0) as usize])
            } else {
                let (a, b) = step(on + if forward { 1 } else { -1 });
                Some((at(own, a, b), k as u8))
            }
        } else if taken(next + f.out) {
            // Up the wall.
            other(next + f.out, -d, f.out, if f.out.element_sum() > 0 { 0 } else { WIDE - 1 })
        } else {
            let (a, b) = step(WIDE - 1 - last);
            self.index.get(&(next, f.out)).map(|n| (at(*n, a, b), k as u8))
        };
        let Some(to) = to.filter(|t| open(t.0)) else { return (NONE, 0) };
        // Around a corner there may still be something in the way.
        let same = to.0 as usize / EACH == own;
        if !same && self.course(i, to.0 as usize).iter().any(|p| cube(*p, 2).any(|c| !matches!(v.get(c), 0 | SKIN | 1..=5))) {
            return (NONE, 0);
        }
        to
    }
    /// The cells that a pipe goes through between two neighbors.
    fn course(&self, i: usize, j: usize) -> Vec<IVec3> {
        let (p, q) = (self.cell(i), self.cell(j));
        let (f, g) = (self.faces[i / EACH].out, self.faces[j / EACH].out);
        if f == g {
            return line(p, q);
        }
        let (du, dw) = ((q - p) * g.abs(), (q - p) * f.abs());
        if dw.dot(f) > 0 {
            // Along the floor to the wall, then up it.
            let mut all = line(p, p + du);
            all.extend(line(p + du, q));
            return all;
        }
        // The cut edge: straight on a little, across it, and straight on again.
        let (a, b) = (p + g * 5, q + f * 5);
        let mut all = line(p, a);
        all.extend(line(a, b));
        all.extend(line(b, q));
        all
    }
    /// The cheapest way from one place to any that `goal` picks.
    fn route(&self, start: usize, facing: Option<u8>, goal: impl Fn(usize) -> bool, most: u32) -> Option<Vec<usize>> {
        let key = |i: usize, k: usize| i * 4 + k;
        let mut best = vec![u32::MAX; self.links.len() * 4];
        let mut back = vec![NONE; self.links.len() * 4];
        let mut heap = BinaryHeap::new();
        for k in 0..4 {
            let cost = if facing.is_none_or(|f| f as usize == k) { 0 } else { TURN * 4 };
            best[key(start, k)] = cost;
            heap.push(Reverse((cost, key(start, k) as u32)));
        }
        while let Some(Reverse((cost, s))) = heap.pop() {
            let s = s as usize;
            if cost > best[s] || cost > most {
                continue;
            }
            let (i, k) = (s / 4, s % 4);
            if i != start && goal(i) {
                let mut path = vec![i];
                let mut s = s;
                while back[s] != NONE {
                    s = back[s] as usize;
                    if *path.last().unwrap() != s / 4 {
                        path.push(s / 4);
                    }
                }
                path.reverse();
                return Some(path);
            }
            // A turn on the spot, never right back, nor on top of another pipe.
            let over = i != start && self.state[i] == State::Pipe;
            for t in (0..4).filter(|t| t / 2 != k / 2 && !over) {
                let c = cost + TURN * 4;
                if c < best[key(i, t)] {
                    best[key(i, t)] = c;
                    back[key(i, t)] = s as u32;
                    heap.push(Reverse((c, key(i, t) as u32)));
                }
            }
            let (j, t) = self.links[i][k];
            if j == NONE {
                continue;
            }
            let j = j as usize;
            // Another pipe can be stepped over, straight across and not on an edge.
            let same = i / EACH == j / EACH;
            let hop = self.state[j] == State::Pipe && same && i != start && self.runs[j] == 2 - (k as u8 / 2);
            if (over && !same) || !(self.state[j] == State::Free || goal(j) || hop) {
                continue;
            }
            // Side by side with another line is cheaper.
            let beside = self.links[j].iter().any(|n| n.0 != NONE && self.state[n.0 as usize] == State::Pipe);
            // Better around the middle of a face than through it, where a hatch goes.
            let (_, a, b) = self.split(j);
            let center = (4..12).contains(&a) && (4..12).contains(&b);
            let c = cost + if center { 9 } else { 0 } + self.faces[j / EACH].dear * if beside { 2 } else { 4 } + if hop { TURN } else { 0 };
            let n = key(j, t as usize);
            if c < best[n] {
                best[n] = c;
                back[n] = s as u32;
                heap.push(Reverse((c, n as u32)));
            }
        }
        None
    }
    /// The free place nearest to one on the same face.
    fn near(&self, i: usize) -> Option<usize> {
        let (_, a, b) = self.split(i);
        let own = i / EACH * EACH;
        let far = |j: &usize| {
            let (_, x, y) = self.split(*j);
            (x - a).pow(2) + (y - b).pow(2)
        };
        (own..own + EACH).filter(|j| self.state[*j] == State::Free).min_by_key(far)
    }
    /// Take the places along a path.
    fn mark(&mut self, path: &[usize]) {
        for s in path.windows(2) {
            let k = self.links[s[0]].iter().position(|l| l.0 as usize == s[1]).unwrap_or(0) as u8 / 2;
            let k2 = self.links[s[0]][k as usize * 2..][..2].iter().find(|l| l.0 as usize == s[1]).map_or(k, |l| l.1 / 2);
            self.runs[s[0]] |= 1 + k;
            self.runs[s[1]] |= 1 + k2;
        }
        for &i in path {
            self.state[i] = State::Pipe;
        }
    }
    fn lay(&mut self, v: &mut Volume, path: &[usize], kind: Kind) {
        let fill = |v: &mut Volume, p: IVec3, m: u8| {
            if v.get(p) == 0 {
                v.set(p, m);
            }
        };
        // Raised where it steps over others, with a leg on each side.
        let last = path.len() - 1;
        let over: Vec<bool> = (0..=last).map(|n| n > 0 && n < last && self.state[path[n]] == State::Pipe).collect();
        for (n, s) in path.windows(2).enumerate() {
            let out = self.faces[s[0] / EACH].out;
            if over[n] || over[n + 1] {
                let (p, q) = (self.cell(s[0]), self.cell(s[1]));
                let mut all = line(p + out * 2, q + out * 2);
                if !over[n] {
                    all.extend(line(p, p + out * 2));
                }
                if !over[n + 1] {
                    all.extend(line(q, q + out * 2));
                }
                for p in all {
                    cube(p, 2).for_each(|c| fill(v, c, kind.material));
                }
                continue;
            }
            for p in self.course(s[0], s[1]) {
                if kind.thin {
                    // The lower half of a pipe, one cell wide.
                    let low = if out.element_sum() > 0 { IVec3::ZERO } else { out.abs() };
                    fill(v, p + low, kind.material);
                    // On a corner it would come loose from one side of it.
                    if self.faces[s[1] / EACH].out != out {
                        cube(p, 2).for_each(|c| fill(v, c, kind.material));
                    }
                } else {
                    cube(p, 2).for_each(|c| fill(v, c, kind.material));
                }
            }
        }
        self.mark(path);
        if kind.thin {
            return;
        }
        for (n, s) in path.windows(3).enumerate() {
            let (f, a, b) = self.split(s[1]);
            let (p, q) = (self.cell(s[0]), self.cell(s[2]));
            if over[n..n + 3].contains(&true) || s.iter().any(|i| i / EACH != s[1] / EACH) {
                continue;
            }
            let way = (q - p).signum();
            let c = self.cell(s[1]);
            let straight = way.abs().element_sum() == 1;
            // Clamps of lines that run side by side are in one row.
            let on = if sides(f.out).0.abs() == way.abs() { a } else { b };
            if straight && on % 6 == 2 {
                let side = way.cross(f.out).abs();
                for x in -1..=2 {
                    for h in 0..2 {
                        for l in 0..2 {
                            let p = c + side * x + f.out.abs() * h + way.abs() * l;
                            if matches!(v.get(p), 0 | TUBING | RAIL | RADIATOR) {
                                v.set(p, DARK);
                            }
                        }
                    }
                }
            } else if !straight && n % 3 != 1 {
                // A joint at a bend.
                for p in cube(c - (IVec3::ONE - f.out.abs()), 4) {
                    let h = (p - c).dot(f.out.abs());
                    if (0..2).contains(&h) && matches!(v.get(p), 0 | TUBING | RAIL | RADIATOR) {
                        v.set(p, PLATE);
                    }
                }
            }
        }
    }
    /// A box where a line goes into the hull.
    fn cap(&mut self, v: &mut Volume, i: usize) {
        let (f, ..) = self.split(i);
        let (u, w) = sides(f.out);
        let out = f.out;
        let base = self.cell(i);
        let low = if out.element_sum() > 0 { 0 } else { 1 };
        for a in -2..=3 {
            for b in -2..=3 {
                for h in 0..3 {
                    let p = base + u.abs() * a + w.abs() * b + out.abs() * low + out * h;
                    let under = v.get(p - out);
                    if under != 0 && matches!(v.get(p), 0 | TUBING | RAIL | RADIATOR | DARK) {
                        let rim = h == 2 && (a == -2 || b == -2 || a == 3 || b == 3);
                        v.set(p, if rim { DARK } else { PLATE });
                    }
                }
            }
        }
    }
    /// Main lines from end to end. Only finds their ways, and draws nothing.
    pub fn plan(&mut self) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut order: Vec<usize> = (0..self.faces.len()).collect();
        order.sort_by_key(|i| (self.faces[*i].tile.z, *i));
        let n = order.len();
        if n < 4 {
            return lines;
        }
        let trunks = (n / 7).clamp(4, 10);
        for t in 0..trunks {
            // Wherever there are the fewest pipes yet, among faces with space for some.
            let pick = |g: &mut Self, from: usize, to: usize, side: IVec3| {
                let count = |g: &Self, f: usize, s: State| (0..EACH).filter(|k| g.state[f * EACH + k] == s).count();
                let mut best = (true, usize::MAX, 0, order[from]);
                for &f in &order[from..to.max(from + 1)] {
                    let luck = roll(&mut g.dice, 1000);
                    if count(g, f, State::Free) >= 48 {
                        best = best.min((g.faces[f].out != side, count(g, f, State::Pipe) / 8, luck, f));
                    }
                }
                best.3 * EACH + roll(&mut g.dice, EACH as u32) as usize
            };
            // Every side has a line along it, and some go by way of another side.
            let around = [IVec3::X, IVec3::Y, IVec3::NEG_X, IVec3::NEG_Y];
            let side = around[t % 4];
            let by = around[(t + [0, 1, 3][roll(&mut self.dice, 3) as usize]) % 4];
            let ends = [pick(self, 0, n / 3, side), pick(self, n / 4, n * 3 / 4, by), pick(self, n * 2 / 3, n, side)];
            let count = 3 + roll(&mut self.dice, 3) as usize;
            let odd = roll(&mut self.dice, 3) as usize;
            for k in 0..count {
                let material = if k == odd { [RAIL, RADIATOR][t % 2] } else { TUBING };
                let kind = Kind { material, thin: false };
                let Some(start) = self.near(ends[0]) else { break };
                let Some(first) = self.route(start, None, |i| i / EACH == ends[1] / EACH && self.state[i] == State::Free, u32::MAX) else { break };
                self.mark(&first);
                let middle = *first.last().unwrap();
                let goal = |i: usize| i / EACH == ends[2] / EACH && self.state[i] == State::Free;
                let second = self.route(middle, self.facing(&first), goal, u32::MAX);
                let ended = second.is_none();
                lines.push(Line { path: first, kind, caps: [true, ended] });
                if let Some(second) = second {
                    self.mark(&second);
                    lines.push(Line { path: second, kind, caps: [false, true] });
                }
            }
        }
        lines
    }
    /// Whether a planned line can still go from the nth place of its path to the next.
    fn goes(&self, path: &[usize], n: usize) -> bool {
        let (i, j) = (path[n], path[n + 1]);
        let Some(k) = self.links[i].iter().position(|l| l.0 as usize == j) else { return false };
        match self.state[j] {
            State::Free => true,
            State::Blocked => false,
            // Straight over another one, as in `route`.
            State::Pipe => {
                let on = path.get(n + 2).is_some_and(|m| self.links[j][k].0 as usize == *m && i / EACH == m / EACH);
                on && i / EACH == j / EACH && self.runs[j] == 2 - (k as u8 / 2)
            }
        }
    }
    /// Draw what was planned. Where equipment is in the way a line goes around it, or
    /// else into the hull on either side, and the rest of it stays as it is.
    pub fn follow(&mut self, v: &mut Volume, lines: &[Line]) {
        for l in lines {
            let path = &l.path;
            let last = path.len() - 1;
            // The end of one line can be the start of the next.
            let joined = !l.caps[0] && self.state[path[0]] == State::Pipe;
            let Some(mut n) = (0..last).find(|n| self.state[path[*n]] == State::Free || *n == 0 && joined) else { continue };
            let mut open = !(n == 0 && joined);
            while n < last {
                let mut to = n;
                while to < last && self.goes(path, to) {
                    to += 1;
                }
                // Never stop on top of another pipe.
                while to > n && self.state[path[to]] != State::Free {
                    to -= 1;
                }
                let run = &path[n..=to];
                // A stub between two boxes is no pipe.
                let short = open && run.len() < 4 && to < last;
                if run.len() > 1 && !short {
                    self.lay(v, run, l.kind);
                    if open {
                        self.cap(v, path[n]);
                    }
                    open = false;
                }
                if to == last {
                    if l.caps[1] {
                        self.cap(v, path[last]);
                    }
                    break;
                }
                let next: Vec<usize> = (to + 1..=last).filter(|m| self.state[path[*m]] == State::Free).collect();
                let around = (!open).then(|| {
                    let facing = if run.len() > 1 { self.facing(run) } else { None };
                    [0, 2, 5].iter().filter_map(|k| next.get(*k)).find_map(|m| {
                        let goal = |i: usize| i == path[*m] && self.state[i] == State::Free;
                        Some((*m, self.route(path[to], facing, goal, DETOUR)?))
                    })
                });
                if let Some((m, way)) = around.flatten() {
                    self.lay(v, &way, l.kind);
                    if m == last && l.caps[1] {
                        self.cap(v, path[last]);
                    }
                    n = m;
                    continue;
                }
                if !open {
                    self.cap(v, path[to]);
                }
                open = true;
                let Some(m) = next.first() else { break };
                n = *m;
            }
        }
    }
    /// A branch for each of `gear`, which is where equipment stands and on which face.
    pub fn branch(&mut self, v: &mut Volume, gear: &[(IVec3, IVec3)]) {
        for (n, &(at, out)) in gear.iter().enumerate() {
            let tile = at.div_euclid(IVec3::splat(TILE));
            let Some(&face) = self.index.get(&(tile, out)) else { continue };
            let own = face * EACH..(face + 1) * EACH;
            let far = |i: &usize| (self.cell(*i) - at).length_squared();
            let Some(start) = own.filter(|i| self.state[*i] == State::Free).min_by_key(far) else { continue };
            let kind = match n % 3 {
                0 => Kind { material: RAIL, thin: true },
                1 => Kind { material: DARK, thin: true },
                _ => Kind { material: TUBING, thin: false },
            };
            let Some(path) = self.route(start, None, |i| self.state[i] == State::Pipe, 4000) else { continue };
            self.lay(v, &path, kind);
            // On to the foot of the equipment.
            let from = self.cell(start);
            let (u, w) = sides(out);
            let to = from + u * (at - from).dot(u) + w * (at - from).dot(w);
            for p in line(from, to).into_iter().take(14) {
                let q = if kind.thin && out.element_sum() < 0 { p + out.abs() } else { p };
                if !cube(q, if kind.thin { 1 } else { 2 }).all(|c| matches!(v.get(c), 0 | RAIL | DARK | TUBING)) {
                    break;
                }
                // Only where there is hull to lie on.
                let under = if out.element_sum() > 0 { q - out } else { p + out.abs() * 2 };
                if v.get(under) == 0 {
                    break;
                }
                cube(q, if kind.thin { 1 } else { 2 }).for_each(|c| v.set(c, kind.material));
            }
        }
    }
    /// The way that a path is going at its end.
    fn facing(&self, path: &[usize]) -> Option<u8> {
        let [.., a, b] = path else { return None };
        self.links[*a].iter().find(|l| l.0 as usize == *b).map(|l| l.1)
    }
}
fn roll(dice: &mut u32, n: u32) -> u32 {
    *dice = dice.wrapping_mul(0x2C1B3C6D).rotate_left(13) ^ 0x9E3779B1;
    (*dice >> 7) % n
}
fn cube(p: IVec3, n: i32) -> impl Iterator<Item = IVec3> {
    (0..n * n * n).map(move |i| p + IVec3::new(i % n, i / n % n, i / (n * n)))
}
/// Every cell from p to q, both included.
fn line(p: IVec3, q: IVec3) -> Vec<IVec3> {
    let d = q - p;
    let n = d.abs().max_element().max(1);
    (0..=n).map(|i| p + (d * i * 2 + d.signum() * n) / (2 * n)).collect()
}
