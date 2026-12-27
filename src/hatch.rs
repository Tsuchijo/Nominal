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
struct LeafCell {
    offset: IVec3,
    design: u8,
    actual: u8,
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
    cells: Vec<LeafCell>,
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
                    // Window.
                    10
                } else if x.abs() <= 11 && y.abs() <= 9 {
                    3
                } else if y == -12 && x.abs() < 7 {
                    11
                } else if x.abs() == 14 || y.abs() == 12 {
                    4
                } else {
                    2
                };
                cells.push(LeafCell {
                    offset: Self::map(axis, x, y),
                    design,
                    actual: design,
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
            cells,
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
    fn anchor(&self) -> IVec3 {
        self.center + Self::map(self.axis, 0, self.stroke() - self.travel)
    }
    /// Leaf (across, along travel) to hull axes. Deck hatches slide fore and aft.
    fn map(axis: usize, x: i32, y: i32) -> IVec3 {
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
    /// The frame goes, and the leaf with it.
    pub(crate) fn wreck(&mut self, hull: &mut Volume, original: &mut [u8]) {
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
        if self.dead || self.travel == goal {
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
