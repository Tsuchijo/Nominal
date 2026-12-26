//! Finder launches have no visible stderr. Keep the latest and previous run
//! locally, even when process termination prevents normal cleanup.
use std::{
    fs::{self, File},
    io::Write,
    sync::{Mutex, OnceLock},
};
static LOG: OnceLock<Mutex<File>> = OnceLock::new();

pub fn start() {
    if let Some(dir) = std::env::var_os("NOMINAL_LOG_DIR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            if cfg!(target_os = "macos") {
                std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Library/Logs"))
            } else {
                None
            }
        })
    {
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("Nominal.log");
        let _ = fs::rename(&path, dir.join("Nominal-previous.log"));
        if let Ok(file) = File::create(&path) {
            let _ = LOG.set(Mutex::new(file));
        }
    }
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        note(&format!("panic {info}"));
        old(info);
    }));
    note(&format!(
        "Nominal {} / {} {}",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH
    ));
}
pub fn note(message: &str) {
    if let Some(file) = LOG.get() {
        if let Ok(mut f) = file.lock() {
            let _ = writeln!(f, "{message}");
            let _ = f.flush();
        }
    }
    let _ = writeln!(std::io::stderr(), "{message}");
}
