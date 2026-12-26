//! A retractable leaf stores damage in leaf coordinates. Only materialized
//! cells enter the shared traversal grid. The retracted section lives in a pocket.
use crate::{index, Volume};
use glam::{IVec3, Vec3};
struct LeafCell {
    offset: IVec3,
    design: u8,
    actual: u8,
}
pub struct Hatch {
    pub z: i32,
    pub travel: i32,
    pub closing: bool,
    cells: Vec<LeafCell>,
}
impl Hatch {
    pub fn new(z: i32) -> Self {
        let mut cells = Vec::new();
        for y in -19i32..=19 {
            for x in -19i32..=19 {
                if x.abs() + y.abs() > 28 {
                    continue;
                }
                let design = if y <= -17 {
                    5
                } else if x.abs() == 12 || y.abs() == 12 {
                    4
                } else if y == 0 && x.abs() < 7 {
                    11
                } else if x.abs() <= 8 && y.abs() < 7 {
                    3
                } else {
                    2
                };
                cells.push(LeafCell {
                    offset: IVec3::new(x, y, 0),
                    design,
                    actual: design,
                });
            }
        }
        Self {
            z,
            travel: 0,
            closing: false,
            cells,
        }
    }
    fn anchor(&self) -> IVec3 {
        IVec3::new(96, 64 + 39 - self.travel, self.z)
    }
    fn visible(p: IVec3) -> bool {
        let x = (p.x - 96).abs();
        let y = (p.y - 64).abs();
        x <= 19 && y <= 19 && x + y <= 28
    }
    pub fn advance(&mut self, hull: &mut Volume, original: &mut [u8], eye: Vec3) -> bool {
        let goal = if self.closing { 39 } else { 0 };
        if self.travel == goal {
            return false;
        }
        if self.closing
            && (eye.z - self.z as f32 - 0.5).abs() < 6.
            && (eye.x - 96.).abs() < 26.
            && (eye.y - 64.).abs() < 26.
        {
            self.closing = false;
            return true;
        }
        let old = self.anchor();
        for c in &mut self.cells {
            let p = old + c.offset;
            if Self::visible(p) {
                c.actual = hull.get(p);
                hull.set(p, 0);
                original[index(p)] = 0;
            }
        }
        self.travel += (goal - self.travel).signum();
        let new = self.anchor();
        for c in &self.cells {
            let p = new + c.offset;
            if Self::visible(p) {
                hull.set(p, c.actual);
                original[index(p)] = c.design;
            }
        }
        false
    }
}
