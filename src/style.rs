//! How ships and stations look, from styles.toml: colors by what they are for, how worn
//! they are, and which details cladding.rs puts outside.
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};
/// The file as it was when this was built.
pub const BUILT: &str = include_str!("../styles.toml");
/// Colors of a style, in the order that the shader has them in.
pub const PAINTS: [&str; 26] = [
    "wall", "trim", "floor", "edge", "ceiling", "skin", "plate", "rail", "tubing", "radiator", "blanket", "hull",
    "panel", "frame", "black", "accent", "metal", "pipe", "band", "patch1", "patch2", "patch3", "patch4", "rust",
    "lamp", "glow",
];
/// Rows of a style for the shader: its colors, then wear, then the size of its plates.
pub const ROWS: usize = PAINTS.len() + 2;
/// Which details the outside gets.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Set {
    #[default]
    Ship,
    /// Things welded on wherever there was space.
    Junk,
    /// Trusses and bundles of pipes.
    Works,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Wear {
    pub rust: f32,
    pub patched: f32,
    pub graffiti: f32,
    pub dirt: f32,
}
#[derive(Clone, Debug)]
pub struct Style {
    pub id: String,
    pub name: String,
    pub paint: [[f32; 3]; PAINTS.len()],
    pub plates: [f32; 2],
    pub wear: Wear,
    pub set: Set,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    style: Vec<Entry>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    name: String,
    plates: Option<[f32; 2]>,
    #[serde(default)]
    paint: BTreeMap<String, [f32; 3]>,
    #[serde(default)]
    wear: BTreeMap<String, f32>,
    fit: Option<Fit>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fit {
    set: Set,
}
/// What the file says, or what is wrong with it.
pub fn read(text: &str) -> Result<Vec<Style>, String> {
    let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut all: Vec<Style> = Vec::new();
    for e in file.style {
        let first = all.first();
        let mut s = Style {
            paint: first.map_or([[0.; 3]; PAINTS.len()], |f| f.paint),
            plates: e.plates.or(first.map(|f| f.plates)).unwrap_or([34., 13.]),
            wear: Wear::default(),
            set: e.fit.map_or(Set::Ship, |f| f.set),
            name: e.name,
            id: e.id,
        };
        for (name, c) in e.paint {
            let k = PAINTS.iter().position(|p| *p == name);
            s.paint[k.ok_or_else(|| format!("style {:?} has no use for a color {name:?}", s.id))?] = c;
        }
        for (name, x) in e.wear {
            let to = match name.as_str() {
                "rust" => &mut s.wear.rust,
                "patched" => &mut s.wear.patched,
                "graffiti" => &mut s.wear.graffiti,
                "dirt" => &mut s.wear.dirt,
                _ => return Err(format!("style {:?} has no wear called {name:?}", s.id)),
            };
            *to = x;
        }
        all.push(s);
    }
    match all.is_empty() {
        true => Err("there is no style".into()),
        false => Ok(all),
    }
}
pub fn all() -> &'static [Style] {
    static ALL: LazyLock<Vec<Style>> = LazyLock::new(|| read(BUILT).unwrap_or_else(|e| panic!("styles.toml: {e}")));
    &ALL
}
/// The number of a style, by its name in files.
pub fn find(id: &str) -> Option<u8> {
    all().iter().position(|s| s.id == id).map(|k| k as u8)
}
impl Style {
    pub fn rows(&self) -> Vec<[f32; 4]> {
        let w = self.wear;
        let mut out: Vec<_> = self.paint.iter().map(|[r, g, b]| [*r, *g, *b, 0.]).collect();
        out.push([w.rust, w.patched, w.graffiti, w.dirt]);
        out.push([self.plates[0], self.plates[1], 0., 0.]);
        out
    }
}
