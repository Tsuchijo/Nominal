//! A retractable leaf stores damage in leaf coordinates. Only materialized
//! cells enter the shared traversal grid. The retracted section lives in a pocket.
use crate::modules::Class;
use crate::{index, Volume};
use glam::{IVec3, Vec3};
/// Whether a doorway of this class is open at (across, height).
pub fn opening(class: Class, a: i32, b: i32) -> bool {
    match class {
        Class::Crew => a.abs() <= 19 && b.abs() <= 19 && a.abs() + b.abs() <= 28,
        // Square, and the same from every side so tipped parts still line up.
        // The power trunk passes just outside.
        Class::Cargo => a.abs() <= 19 && b.abs() <= 19 && a.abs() + b.abs() <= 36,
    }
}
/// The first of nine colors of the light on a door. Each side of it shows how the air is
/// on the other: the grade on the side that the axis comes from, and three times the one
/// on the side it leads to. The shader picks green, yellow or red.
pub const LAMP: u8 = 231;
/// The strip on a door that is free to open, and on a locked one.
const FREE: u8 = 11;
const LOCKED: u8 = 5;
pub const GLASS: u8 = 10;
/// Part of a leaf, without its window, that can go before its lock does.
const HOLDS: f32 = 0.12;
struct LeafCell {
    offset: IVec3,
    design: u8,
    actual: u8,
    /// Part of the strip that shows whether it is locked.
    strip: bool,
    /// Part of the light for the pressure behind it.
    lamp: bool,
}
pub struct Hatch {
    /// Center cell of the leaf, and the axis (0, 1, 2) it closes across.
    pub center: IVec3,
    pub axis: usize,
    pub travel: i32,
    pub closing: bool,
    /// Leads outside.
    pub outer: bool,
    /// Its frame is gone.
    pub dead: bool,
    /// Opens only for the crew it knows, as long as it has power.
    pub locked: bool,
    /// Seconds it has stood open with nobody near.
    pub(crate) idle: f32,
    /// Whether the strip is orange.
    lit: bool,
    /// What the light shows, on ships with air.
    lamp: u8,
    cells: Vec<LeafCell>,
    /// Cells of the seal that boards it up, if there is one.
    pub(crate) boards: Vec<IVec3>,
    class: Class,
}
impl Hatch {
    pub fn new(center: IVec3, axis: usize) -> Self {
        Self::sized(center, axis, Class::Crew)
    }
    pub fn sized(center: IVec3, axis: usize, class: Class) -> Self {
        let mut cells = Vec::new();
        for y in -22i32..=22 {
            for x in -22i32..=22 {
                if !opening(class, x, y) {
                    continue;
                }
                let design = if y <= -17 {
                    5
                } else if x.abs() <= 9 && y.abs() <= 7 {
                    GLASS
                } else if x.abs() <= 11 && y.abs() <= 9 {
                    3
                } else if y == -12 && x.abs() < 7 {
                    FREE
                } else if x.abs() == 14 || y.abs() == 12 {
                    4
                } else {
                    2
                };
                cells.push(LeafCell {
                    offset: Self::map(axis, x, y),
                    design,
                    actual: design,
                    strip: design == FREE,
                    lamp: (12..=14).contains(&y) && x.abs() <= 9,
                });
            }
        }
        Self {
            center,
            axis,
            travel: 0,
            closing: false,
            outer: false,
            dead: false,
            locked: false,
            idle: 0.,
            lit: false,
            lamp: 0,
            cells,
            boards: Vec::new(),
            class,
        }
    }
    pub fn class(&self) -> Class {
        self.class
    }
    /// Every cell the closed leaf covers.
    pub fn plane(&self, class: Class) -> impl Iterator<Item = IVec3> + '_ {
        (-19..=19)
            .flat_map(|y| (-19..=19).map(move |x| (x, y)))
            .filter(move |&(x, y)| opening(class, x, y))
            .map(|(x, y)| self.center + Self::map(self.axis, x, y))
    }
    /// Whether a cell is in the doorway, up to `deep` cells in front of the leaf or behind it.
    pub(crate) fn covers(&self, c: IVec3, deep: i32) -> bool {
        let off = c - self.center;
        off[self.axis].abs() <= deep && Self::visible(self.center, self.axis, self.class, c)
    }
    fn anchor(&self) -> IVec3 {
        self.center + Self::map(self.axis, 0, self.stroke() - self.travel)
    }
    /// Leaf (across, along travel) to hull axes. Deck hatches slide fore and aft.
    pub(crate) fn map(axis: usize, x: i32, y: i32) -> IVec3 {
        match axis {
            0 => IVec3::new(0, y, x),
            1 => IVec3::new(x, 0, y),
            _ => IVec3::new(x, y, 0),
        }
    }
    /// Start shut, writing the leaf into a hull that is still being built.
    pub fn shut(mut self, hull: &mut Volume) -> Self {
        self.travel = self.stroke();
        self.closing = true;
        for c in &self.cells {
            hull.set(self.center + c.offset, c.design);
        }
        self
    }
    /// Whether it is all the way shut, or boarded up.
    pub(crate) fn shut_now(&self) -> bool {
        self.closing && self.travel == self.stroke() || self.sealed()
    }
    /// Travel that hides the leaf completely.
    fn stroke(&self) -> i32 {
        if self.class == Class::Crew {
            39
        } else {
            45
        }
    }
    fn visible(center: IVec3, axis: usize, class: Class, p: IVec3) -> bool {
        let d = p - center;
        let (x, y) = match axis {
            0 => (d.z, d.y),
            1 => (d.x, d.z),
            _ => (d.x, d.y),
        };
        opening(class, x, y)
    }
    /// Whether so much of the leaf is gone that the lock went with it.
    pub fn broken(&self, hull: &Volume) -> bool {
        let at = self.anchor();
        let (mut all, mut gone) = (0, 0);
        for c in self.cells.iter().filter(|c| c.design != GLASS) {
            let p = at + c.offset;
            let seen = Self::visible(self.center, self.axis, self.class, p);
            let now = if seen { hull.get(p) } else { c.actual };
            all += 1;
            gone += (now == 0) as i32;
        }
        gone as f32 > all as f32 * HOLDS
    }
    /// Turn the strip orange for locked, or back.
    pub(crate) fn show(&mut self, lit: bool, hull: &mut Volume, original: &mut [u8]) {
        if self.lit == lit || self.dead {
            return;
        }
        self.lit = lit;
        let color = if lit { LOCKED } else { FREE };
        self.paint(color, |c| c.strip, hull, original);
    }
    /// Show how the air is on both sides.
    pub(crate) fn signal(&mut self, color: u8, hull: &mut Volume, original: &mut [u8]) {
        if self.lamp != color && !self.dead {
            self.lamp = color;
            self.paint(color, |c| c.lamp, hull, original);
        }
    }
    fn paint(
        &mut self,
        color: u8,
        which: impl Fn(&LeafCell) -> bool,
        hull: &mut Volume,
        original: &mut [u8],
    ) {
        let at = self.anchor();
        for c in self.cells.iter_mut().filter(|c| which(c)) {
            c.design = color;
            if c.actual != 0 {
                c.actual = color;
            }
            let p = at + c.offset;
            if Self::visible(self.center, self.axis, self.class, p) {
                original[index(p)] = color;
                if hull.get(p) != 0 {
                    hull.set(p, color);
                }
            }
        }
    }
    /// The frame goes, and the leaf with it.
    pub(crate) fn wreck(&mut self, hull: &mut Volume, original: &mut [u8]) {
        self.unboard(hull);
        let at = self.anchor();
        for c in &self.cells {
            let p = at + c.offset;
            if Self::visible(self.center, self.axis, self.class, p) {
                hull.set(p, 0);
                original[index(p)] = 0;
            }
        }
        self.travel = 0;
        self.closing = false;
        self.dead = true;
    }
    pub fn advance(&mut self, hull: &mut Volume, original: &mut [u8], eyes: &[Vec3]) -> bool {
        let goal = if self.closing { self.stroke() } else { 0 };
        if self.dead || self.sealed() || self.travel == goal {
            return false;
        }
        if self.closing
            && eyes.iter().any(|eye| {
                (0..3).all(|k| {
                    let d = eye[k] - self.center[k] as f32;
                    if k == self.axis {
                        (d - 0.5).abs() < 6.
                    } else {
                        d.abs() < 26.
                    }
                })
            })
        {
            self.closing = false;
            return true;
        }
        let old = self.anchor();
        for c in &mut self.cells {
            let p = old + c.offset;
            if Self::visible(self.center, self.axis, self.class, p) {
                c.actual = hull.get(p);
                hull.set(p, 0);
                original[index(p)] = 0;
            }
        }
        self.travel += (goal - self.travel).signum();
        let new = self.anchor();
        for c in &self.cells {
            let p = new + c.offset;
            if Self::visible(self.center, self.axis, self.class, p) {
                hull.set(p, c.actual);
                original[index(p)] = c.design;
            }
        }
        false
    }
}
