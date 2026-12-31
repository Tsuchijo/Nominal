//! Embeds every file in modules/, scenarios/ and ships/, so adding one needs no code
//! change. Also numbers the build by its sources, since playing together needs the same one twice.
use std::{env, fmt::Write, fs, path::Path};
fn main() {
    println!("cargo:rerun-if-changed=modules");
    let root = env::var("CARGO_MANIFEST_DIR").unwrap();
    // A list of names and texts for each folder. Only modules keep their ending.
    let embed = |name: &str, dir: &str, end: &str| {
        let mut files: Vec<_> = fs::read_dir(Path::new(&root).join(dir))
            .unwrap_or_else(|_| panic!("{dir} folder"))
            .map(|f| f.unwrap().path())
            .filter(|p| p.extension().is_some_and(|e| e == end))
            .collect();
        files.sort();
        let mut out = format!("pub const {name}: &[(&str, &str)] = &[\n");
        for f in files {
            println!("cargo:rerun-if-changed={}", f.display());
            let id = if dir == "modules" {
                f.file_name()
            } else {
                f.file_stem()
            };
            let id = id.unwrap().to_string_lossy().into_owned();
            writeln!(out, "    ({id:?}, include_str!({f:?})),").unwrap();
        }
        out.push_str("];\n");
        out
    };
    let to = env::var("OUT_DIR").unwrap();
    let modules = embed("FILES", "modules", "toml");
    fs::write(Path::new(&to).join("modules.rs"), modules).unwrap();
    let scenarios = embed("SCENARIOS", "scenarios", "toml") + &embed("SHIPS", "ships", "txt");
    fs::write(Path::new(&to).join("scenarios.rs"), scenarios).unwrap();
    // Recordings, as they are. They are not part of the number below: two people with other
    // sounds can still play together.
    println!("cargo:rerun-if-changed=sounds");
    println!("cargo:rerun-if-changed=sounds.toml");
    let mut files: Vec<_> = fs::read_dir(Path::new(&root).join("sounds"))
        .into_iter()
        .flatten()
        .map(|f| f.unwrap().path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e != "md" && e != "part"))
        .filter(|p| !p.file_name().unwrap().to_string_lossy().starts_with('.'))
        .collect();
    files.sort();
    let mut out = String::from("pub const RECORDINGS: &[(&str, &[u8])] = &[\n");
    for f in files {
        println!("cargo:rerun-if-changed={}", f.display());
        writeln!(out, "    ({:?}, include_bytes!({f:?})),", f.file_name().unwrap().to_string_lossy()).unwrap();
    }
    out.push_str("];\n");
    fs::write(Path::new(&to).join("sounds.rs"), out).unwrap();
    let mut all = vec!["Cargo.toml".into(), "Cargo.lock".into(), "balance.toml".into(), "styles.toml".into(), "effects.toml".into()];
    for dir in ["src", "modules", "ships", "scenarios"] {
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
