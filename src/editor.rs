//! Shipyard state: camera, picking and edits. The window loop feeds it input
//! and draws the ship it previews. No GPU or window types here.
use crate::{
    parts::{rotate, Design, Kind, Part, CATALOG, PRESETS, TILE},
    sim::Sim,
};
use glam::{IVec3, Quat, Vec3};
/// Horizontal field scale shared with the trace shader.
pub const LENS: f32 = 0.72;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Launch,
    Turn,
    Undo,
    Cut,
    Preset,
    Clear,
    Leave,
}
/// Text buttons as (column, row, label), on the 100 x 56 glyph screen.
pub const BUTTONS: [(usize, usize, &str, Act); 7] = [
    (73, 40, " ENTER   LAUNCH          ", Act::Launch),
    (73, 42, " R       TURN PART       ", Act::Turn),
    (73, 43, " Z       UNDO            ", Act::Undo),
    (73, 44, " V       CUTAWAY         ", Act::Cut),
    (73, 45, " N       NEXT EXAMPLE    ", Act::Preset),
    (73, 46, " BKSP    START OVER      ", Act::Clear),
    (73, 48, " ESC     FLY STOCK SHIP  ", Act::Leave),
];
pub const PALETTE_X: usize = 2;
pub const PALETTE_WIDTH: usize = 20;
pub fn palette_row(i: usize) -> usize {
    match i {
        0..=4 => 6 + i,
        5..=12 => 8 + i,
        _ => 10 + i,
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Part(usize),
    Act(Act),
}
/// Side of a placed tile under the mouse.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Hover {
    pub part: usize,
    pub tile: IVec3,
    pub dir: IVec3,
}
pub struct Editor {
    pub design: Design,
    pub pick: usize,
    pub turn: usize,
    pub hover: Option<Hover>,
    /// Part that a click would place, or why it cannot.
    pub ghost: Option<Result<Part, &'static str>>,
    /// Decks hidden from the top.
    pub cut: i32,
    pub message: String,
    /// The preview no longer matches the design.
    pub stale: bool,
    undo: Vec<Design>,
    preset: usize,
    yaw: f32,
    pitch: f32,
    distance: f32,
    focus: Vec3,
    mouse: Option<[f32; 2]>,
}
impl Editor {
    pub fn new(design: Design) -> Self {
        let mut e = Self {
            design,
            pick: 5,
            turn: 0,
            hover: None,
            ghost: None,
            cut: 0,
            message: "PICK A PART, THEN CLICK A MINT RING ON THE SHIP".into(),
            stale: true,
            undo: Vec::new(),
            preset: 0,
            yaw: 0.7,
            pitch: -0.55,
            distance: 0.,
            focus: Vec3::ZERO,
            mouse: None,
        };
        e.focus = e.middle();
        e.step_back();
        e
    }
    pub fn kind(&self) -> Kind {
        CATALOG[self.pick]
    }
    /// The design including the part under the cursor.
    pub fn draft(&self) -> Design {
        let mut d = self.design.clone();
        if let Some(Ok(p)) = self.ghost {
            d.parts.push(p);
        }
        d
    }
    pub fn preview(&self) -> Sim {
        Sim::from_design(&self.draft())
    }
    /// Center of the placed parts, in design cells.
    fn middle(&self) -> Vec3 {
        let (lo, hi) = self.design.bounds();
        (lo + hi + 1).as_vec3() * TILE as f32 * 0.5
    }
    /// Fit the whole ship in view.
    fn step_back(&mut self) {
        let (lo, hi) = self.design.bounds();
        self.distance = 150. + ((hi - lo + 1).max_element() * TILE) as f32 * 0.5;
    }
    /// Ease the view toward the middle of the ship. True while moving.
    pub fn glide(&mut self) -> bool {
        let to = self.middle() - self.focus;
        if to.length() < 0.3 {
            return false;
        }
        self.focus += to * 0.18;
        true
    }
    /// Design cells to hull cells. The draft may be centered differently.
    pub fn shift(&self) -> Vec3 {
        (self.draft().offset() * TILE).as_vec3()
    }
    /// Camera in hull cells.
    pub fn pose(&self) -> (Vec3, Quat) {
        let (eye, head) = self.camera();
        (eye + self.shift(), head)
    }
    fn camera(&self) -> (Vec3, Quat) {
        let head = Quat::from_rotation_y(self.yaw) * Quat::from_rotation_x(self.pitch);
        (self.focus + head * Vec3::Z * self.distance, head)
    }
    /// Height above which the cutaway hides the ship, in design cells.
    fn ceiling(&self) -> Option<f32> {
        let top = self.design.bounds().1.y;
        (self.cut > 0).then(|| ((top + 1 - self.cut) * TILE + TILE / 2 + 12) as f32)
    }
    /// The same height in hull cells, for the renderer.
    pub fn clip(&self) -> Option<f32> {
        self.ceiling().map(|y| y + self.shift().y)
    }
    /// Box around the tiles of the part being placed, in hull cells.
    pub fn frame(&self) -> Option<(Vec3, Vec3, bool)> {
        let (lo, hi, ok) = match (self.ghost?, self.hover) {
            (Ok(p), _) => {
                let (lo, hi) = p
                    .tiles()
                    .fold((IVec3::MAX, IVec3::MIN), |(a, b), t| (a.min(t), b.max(t)));
                (lo, hi, true)
            }
            (Err(_), Some(h)) => (h.tile + h.dir, h.tile + h.dir, false),
            _ => return None,
        };
        let s = self.shift();
        Some((
            (lo * TILE).as_vec3() + s,
            ((hi + 1) * TILE).as_vec3() + s,
            ok,
        ))
    }
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx;
        self.pitch = (self.pitch - dy).clamp(-1.5, 1.5);
    }
    pub fn zoom(&mut self, n: f32) {
        self.distance = (self.distance * (-n * 0.08).exp()).clamp(120., 900.);
    }
    /// Which text control is at a glyph cell.
    pub fn control(x: usize, y: usize) -> Option<Hit> {
        if (PALETTE_X..PALETTE_X + PALETTE_WIDTH).contains(&x) {
            return (0..CATALOG.len())
                .find(|&i| palette_row(i) == y)
                .map(Hit::Part);
        }
        BUTTONS
            .iter()
            .find(|b| b.1 == y && (b.0..b.0 + b.2.len()).contains(&x))
            .map(|b| Hit::Act(b.3))
    }
    /// Move the mouse. `uv` spans -1 to 1 vertically, y down. None is off the ship view.
    pub fn aim(&mut self, uv: Option<[f32; 2]>) {
        self.mouse = uv;
        let hover = uv.and_then(|uv| self.find(uv));
        if hover != self.hover {
            self.hover = hover;
            self.turn = 0;
        }
        self.refresh();
    }
    fn refresh(&mut self) {
        let ghost = self.hover.map(|h| {
            let options = self.options(h);
            match options
                .iter()
                .filter(|p| self.design.fits(**p).is_ok())
                .count()
            {
                0 => Err(options.first().map_or("NO PORT ON THIS SIDE", |p| {
                    self.design.fits(*p).unwrap_err()
                })),
                n => Ok(options
                    .into_iter()
                    .filter(|p| self.design.fits(*p).is_ok())
                    .nth(self.turn % n)
                    .unwrap()),
            }
        });
        if ghost != self.ghost {
            self.stale |= ghost.and_then(Result::ok) != self.ghost.and_then(Result::ok);
            self.ghost = ghost;
        }
    }
    /// Every way the current part can mate with a port.
    fn options(&self, h: Hover) -> Vec<Part> {
        let host = self.design.parts[h.part];
        let mut out: Vec<Part> = Vec::new();
        if !host.ports().any(|p| p == (h.tile, h.dir)) {
            return out;
        }
        let kind = self.kind();
        for rot in 0..if kind.fixed() { 1 } else { 4 } {
            for &(t, d) in kind.ports() {
                let part = Part {
                    kind,
                    at: h.tile + h.dir - rotate(t, rot),
                    rot,
                };
                if rotate(d, rot) == -h.dir && !out.contains(&part) {
                    out.push(part);
                }
            }
        }
        out
    }
    /// Nearest placed tile under the mouse. Tests tile boxes, not voxels, so
    /// the previewed part never gets in its own way.
    fn find(&self, uv: [f32; 2]) -> Option<Hover> {
        let (mut eye, head) = self.camera();
        let ray = head * Vec3::new(uv[0] * LENS, -uv[1] * LENS, -1.).normalize();
        let ceiling = self.ceiling().unwrap_or(f32::INFINITY);
        if eye.y > ceiling {
            if ray.y >= 0. {
                return None;
            }
            eye += ray * ((ceiling - eye.y) / ray.y);
        }
        let inv = ray.map(|v| 1. / if v.abs() < 1e-7 { 1e-7 } else { v });
        let mut best = None;
        let mut nearest = f32::INFINITY;
        for (i, p) in self.design.parts.iter().enumerate() {
            for tile in p.tiles() {
                let lo = (tile * TILE).as_vec3() + 4.;
                let hi = lo + TILE as f32 - 8.;
                if lo.y > ceiling {
                    continue;
                }
                let (a, b) = ((lo - eye) * inv, (hi - eye) * inv);
                let (near, far) = (a.min(b), a.max(b));
                let t = near.max_element();
                if t < far.min_element() && far.min_element() > 0. && t < nearest {
                    let axis = (0..3).find(|&k| near[k] == t).unwrap();
                    let mut dir = IVec3::ZERO;
                    if t > 0. {
                        dir[axis] = -ray[axis].signum() as i32;
                    } else {
                        dir = IVec3::Y;
                    }
                    nearest = t;
                    best = Some(Hover { part: i, tile, dir });
                }
            }
        }
        best
    }
    fn change(&mut self, next: Design) {
        self.undo.push(std::mem::replace(&mut self.design, next));
        self.settle();
    }
    /// Indices moved, so anything derived from them has to be found again.
    fn settle(&mut self) {
        self.hover = None;
        self.ghost = None;
        self.stale = true;
        let decks = self.design.bounds();
        self.cut = self.cut.min(decks.1.y - decks.0.y + 1);
        self.aim(self.mouse);
    }
    pub fn place(&mut self) {
        match self.ghost {
            Some(Ok(p)) => {
                let mut d = self.design.clone();
                d.parts.push(p);
                self.message = format!("{} ADDED", p.kind.name());
                self.change(d);
            }
            Some(Err(why)) => self.message = why.into(),
            None => {}
        }
    }
    pub fn remove(&mut self) {
        let Some(h) = self.hover else { return };
        let kind = self.design.parts[h.part].kind;
        if kind == Kind::Bridge {
            self.message = "EVERY SHIP KEEPS ITS BRIDGE".into();
            return;
        }
        let mut d = self.design.clone();
        d.parts.remove(h.part);
        self.message = format!("{} REMOVED", kind.name());
        self.change(d);
    }
    pub fn select(&mut self, i: usize) {
        self.pick = i % CATALOG.len();
        self.turn = 0;
        self.message.clear();
        self.refresh();
    }
    /// Everything but launching and leaving, which belong to the window loop.
    pub fn act(&mut self, act: Act) {
        match act {
            Act::Turn => {
                self.turn += 1;
                self.refresh();
            }
            Act::Undo => {
                if let Some(d) = self.undo.pop() {
                    self.design = d;
                    self.message = "UNDONE".into();
                    self.settle();
                }
            }
            Act::Cut => {
                let (lo, hi) = self.design.bounds();
                self.cut = (self.cut + 1) % (hi.y - lo.y + 2);
                self.message = if self.cut > 0 {
                    format!("CUTAWAY   DECK {}", hi.y - lo.y + 2 - self.cut)
                } else {
                    "CUTAWAY OFF".into()
                };
                self.aim(self.mouse);
            }
            Act::Preset => {
                let (name, text) = PRESETS[self.preset % PRESETS.len()];
                self.preset += 1;
                self.change(Design::from_text(text).expect("presets are tested"));
                self.step_back();
                self.message = format!("EXAMPLE   {name}");
            }
            Act::Clear => {
                self.change(Design::default());
                self.step_back();
                self.message = "BACK TO A BARE BRIDGE. Z TO UNDO".into();
            }
            Act::Launch | Act::Leave => {}
        }
    }
}
/// The last design is kept between sessions.
pub fn store() -> Option<std::path::PathBuf> {
    let home = std::path::PathBuf::from(std::env::var_os("HOME")?);
    Some(if cfg!(target_os = "macos") {
        home.join("Library/Application Support/Nominal/ship.txt")
    } else {
        home.join(".nominal-ship.txt")
    })
}
pub fn load() -> Design {
    store()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| Design::from_text(&t))
        .unwrap_or_default()
}
pub fn save(design: &Design) -> std::io::Result<()> {
    let Some(path) = store() else { return Ok(()) };
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(path, design.to_text())
}
