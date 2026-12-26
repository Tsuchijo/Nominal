//! Embeds every file in modules/, so adding one needs no code change.
use std::{env, fmt::Write, fs, path::Path};
fn main() {
    println!("cargo:rerun-if-changed=modules");
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    let mut files: Vec<_> = fs::read_dir(Path::new(&root).join("modules"))
        .expect("modules folder")
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
        .collect();
    files.sort();
    let mut out = String::from("pub const FILES: &[(&str, &str)] = &[\n");
    for f in files {
        println!("cargo:rerun-if-changed={}", f.display());
        let name = f.file_name().unwrap().to_string_lossy().into_owned();
        writeln!(out, "    ({name:?}, include_str!({f:?})),").unwrap();
    }
    out.push_str("];\n");
    fs::write(
        Path::new(&env::var("OUT_DIR").unwrap()).join("modules.rs"),
        out,
    )
    .unwrap();
}
