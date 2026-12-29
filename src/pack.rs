//! What people carry on their backs: a hull plate that the repair tool takes apart
//! cell by cell, a breaching charge, a door seal, or emergency life support. There is room for
//! one thing.
use crate::{
    items::Item,
    modules::{catalog, ItemSpec},
    sim::{Mode, Sim, Tool},
};
use glam::{IVec3, Quat, Vec3};
/// A plate as it is drawn: width, thickness and height in cells. The repair tool
/// takes it from the top down, one cell for each it puts into the hull.
pub const PLATE: IVec3 = IVec3::new(16, 6, 26);
/// Cells in a whole one, enough for two holes from the cutter as it starts out.
pub const FULL: u32 = (PLATE.x * PLATE.y * PLATE.z) as u32;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Pack {
    /// Which item it is.
    pub kind: usize,
    /// Cells left of a plate, or seconds in a tank.
    pub left: u32,
}
impl Pack {
    /// A whole hull plate.
    pub fn plate() -> Self {
        let kind = catalog().items.iter().position(|i| i.plate);
        Self {
            kind: kind.expect("hull plates"),
            left: FULL,
        }
    }
    pub fn spec(&self) -> &'static ItemSpec {
        &catalog().items[self.kind]
    }
    pub fn percent(&self) -> Option<u32> {
        let full = full(self.spec())?;
        Some((self.left.min(full) * 100).div_ceil(full))
    }
}
/// What a new one holds, for things that run out.
pub fn full(spec: &ItemSpec) -> Option<u32> {
    if spec.plate {
        Some(FULL)
    } else if spec.breather || spec.tank {
        Some(crate::backup::TANK as u32)
    } else {
        None
    }
}
/// The plate for the atlas of small models: seams, a frame and a stripe.
pub fn model() -> Vec<u8> {
    let mut out = Vec::new();
    for z in 0..PLATE.z {
        for y in 0..PLATE.y {
            for x in 0..PLATE.x {
                let rim = x == 0 || x == PLATE.x - 1 || z == 0 || z == PLATE.z - 1;
                out.push(match (rim, y) {
                    (_, 2..=3) => 3,
                    (true, _) => 1,
                    (_, 0 | 5) if (z - 13).abs() < 2 => 5,
                    _ => 2,
                });
            }
        }
    }
    out
}
/// From the eyes to a plate beside the work.
pub const BESIDE: Vec3 = Vec3::new(-29., -9., -36.);
/// What is left of a plate, as up to three boxes: whole layers, whole rows of the
/// next one, and part of a row. Size, start in the model, and middle.
pub fn boxes(left: u32) -> impl Iterator<Item = (IVec3, usize, Vec3)> {
    let n = left.min(FULL) as i32;
    let sheet = PLATE.x * PLATE.y;
    let (layers, rest) = (n / sheet, n % sheet);
    let (rows, last) = (rest / PLATE.x, rest % PLATE.x);
    let whole = layers * sheet;
    [
        (IVec3::new(PLATE.x, PLATE.y, layers), 0, IVec3::ZERO),
        (
            IVec3::new(PLATE.x, rows, 1),
            whole,
            IVec3::new(0, 0, layers),
        ),
        (
            IVec3::new(last, 1, 1),
            whole + rows * PLATE.x,
            IVec3::new(0, rows, layers),
        ),
    ]
    .into_iter()
    .filter(|b| b.0.min_element() > 0)
    .map(|(size, at, lo)| {
        let mid = lo.as_vec3() + size.as_vec3() * 0.5 - PLATE.as_vec3() * 0.5;
        (size, at as usize, mid)
    })
}
/// Middle of the next cell to come off, from the middle of the plate.
pub fn edge(left: u32) -> Vec3 {
    let n = left.clamp(1, FULL) as i32 - 1;
    let row = n / PLATE.x;
    let c = IVec3::new(n % PLATE.x, row % PLATE.y, row / PLATE.y);
    c.as_vec3() + 0.5 - PLATE.as_vec3() * 0.5
}
/// Where a plate is and how it is turned. `out` goes from 0 on the back to 1 beside
/// the work, in view of whoever is repairing. `near` is how much of the way there is
/// clear.
pub fn place(eye: Vec3, head: Quat, trunk: Quat, out: f32, near: f32) -> (Vec3, Quat) {
    // Its height runs up the back, and its thickness away from it.
    let stand = Quat::from_xyzw(-1., 0., 0., 1.).normalize();
    let turned = Quat::from_xyzw(0., 0.38, 0., 0.92).normalize();
    let s = out * out * (3. - 2. * out);
    // Around the shoulder rather than through the head.
    let back = trunk * Vec3::new(0., -14., 8.5);
    let side = head * Vec3::new(-28., -12., -2.);
    let work = head * BESIDE * near;
    let at = back.lerp(side, s).lerp(side.lerp(work, s), s);
    let turn = (trunk * stand).slerp(head * turned * stand, s);
    (eye + at, turn.normalize())
}
impl Sim {
    /// Whether an item goes on the back when it is taken.
    pub fn fits_back(&self, spec: &ItemSpec) -> bool {
        self.back.is_none() && (spec.plate || spec.charge || spec.seal || spec.breather)
    }
    pub(crate) fn wear(&mut self, i: usize) {
        let item = self.remove_item(i);
        let spec = item.spec();
        let left = item.fill.or(full(spec)).unwrap_or(0);
        self.back = Some(Pack {
            kind: item.kind,
            left,
        });
        let how = if spec.charge {
            "4 SETS IT ON THE WALL AHEAD"
        } else if spec.seal {
            "4 BOARDS UP THE DOORWAY AHEAD"
        } else if spec.breather {
            "4 FITS IT TO A POWER PORT"
        } else {
            "USE THE REPAIR TOOL"
        };
        self.notify(format!("{} ON YOUR BACK   /   {how}", spec.name));
    }
    /// Off the back into the slot ahead, or else let go of it.
    pub(crate) fn unload(&mut self) {
        let Some(p) = self.back.filter(|_| self.mode == Mode::Suit) else {
            return;
        };
        if self.maimed() {
            return;
        }
        let ahead = self.basis()[0];
        let mut item = Item::new(p.kind, self.pos + ahead * 12.);
        item.fill = full(p.spec()).map(|_| p.left);
        if let Some(s) = self.free_slot(item.spec().size) {
            item.secure(s, &self.slots[s]);
        } else if self.hull.solid_at(item.pos, item.half() * 1.8) {
            return self.notify("NO ROOM TO PUT IT DOWN HERE");
        } else {
            item.velocity = self.velocity + ahead * 8.;
        }
        self.back = None;
        self.notify(format!("{} OFF YOUR BACK", p.spec().name));
        self.items.push(item);
    }
    /// Put what is on the back to use, whatever is in hand.
    pub(crate) fn use_back(&mut self) {
        let Some(p) = self.back else {
            return self
                .notify("NOTHING ON YOUR BACK   /   PLATES, CHARGES, DOOR SEALS AND LIFE SUPPORT GO THERE");
        };
        if p.spec().plate {
            if self.has(Tool::Weld) {
                self.tool = Tool::Weld;
            } else {
                self.notify("YOU NEED A REPAIR TOOL TO USE IT");
            }
        } else if self.maimed() {
        } else if p.spec().seal {
            if !self.seal() {
                self.notify("AIM AT A DOORWAY TO SEAL IT");
            }
        } else if p.spec().breather {
            if let Some(port) = self.free_socket() {
                if self.fit_unit(port, p.left as f32) {
                    self.back = None;
                }
            } else {
                self.notify("AIM AT A FREE POWER PORT TO FIT IT");
            }
        } else {
            if self.plant() {
                self.back = None;
            } else {
                self.notify("GET CLOSER TO A WALL TO SET IT");
            }
        }
    }
}
