//! Embeds every file in modules/, so adding one needs no code change. Also
//! numbers the build by its sources, since playing together needs the same one twice.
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
    let mut all = vec!["Cargo.toml".into(), "Cargo.lock".into()];
    for dir in ["src", "modules", "ships"] {
        println!("cargo:rerun-if-changed={dir}");
        all.extend(fs::read_dir(Path::new(&root).join(dir)).unwrap().map(|f| {
            let name = f.unwrap().file_name();
            format!("{dir}/{}", name.to_string_lossy())
        }));
    }
    all.sort();
    let mut hash = 0xcbf29ce484222325u64;
    for name in all {
        println!("cargo:rerun-if-changed={name}");
        let text = fs::read(Path::new(&root).join(&name)).unwrap_or_default();
        for b in name.bytes().chain(text) {
            hash = (hash ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    println!("cargo:rustc-env=NOMINAL_BUILD={hash:016x}");
}
