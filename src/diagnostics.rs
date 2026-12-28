//! Finder launches have no visible stderr. Keep the last few games on this
//! computer, even when process termination prevents normal cleanup. Files are
//! written on a thread of their own, so that the game never waits for a disk.
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    sync::{mpsc, OnceLock},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
/// Games that are kept, counting the present one.
const KEEP: usize = 10;
enum Entry {
    Line(String),
    /// Look up how much memory the game takes.
    Memory,
    /// Answer once everything before this is written.
    Sync(mpsc::Sender<()>),
}
static LOG: OnceLock<mpsc::Sender<Entry>> = OnceLock::new();

fn folder() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    var("NOMINAL_LOG_DIR").or_else(|| {
        if cfg!(target_os = "macos") {
            Some(var("HOME")?.join("Library/Logs"))
        } else if cfg!(windows) {
            Some(var("LOCALAPPDATA")?.join("Nominal"))
        } else {
            let state = var("XDG_STATE_HOME").or_else(|| Some(var("HOME")?.join(".local/state")));
            Some(state?.join("nominal"))
        }
    })
}
/// Nominal.log is the present game, Nominal-1.log the one before it, and so on.
fn rotate(dir: &Path) -> PathBuf {
    let name = |n: usize| match n {
        0 => dir.join("Nominal.log"),
        n => dir.join(format!("Nominal-{n}.log")),
    };
    for n in (0..KEEP - 1).rev() {
        let _ = fs::rename(name(n), name(n + 1));
    }
    name(0)
}
/// Time of day in UTC, so that the logs of two players can be compared.
fn clock() -> String {
    let t = SystemTime::now().duration_since(UNIX_EPOCH);
    let t = t.unwrap_or_default();
    let s = t.as_secs() % 86400;
    let tenth = t.subsec_millis() / 100;
    format!("{:02}:{:02}:{:02}.{tenth}", s / 3600, s / 60 % 60, s % 60)
}
/// Megabytes in use, where that is easy to find out.
fn memory() -> Option<u64> {
    if cfg!(target_os = "linux") {
        let all = fs::read_to_string("/proc/self/status").ok()?;
        let line = all.lines().find_map(|l| l.strip_prefix("VmRSS:"))?;
        return Some(line.split_whitespace().next()?.parse::<u64>().ok()? / 1024);
    }
    if cfg!(target_os = "macos") {
        let id = std::process::id().to_string();
        let mut ps = std::process::Command::new("/bin/ps");
        let out = ps.args(["-o", "rss=", "-p", &id]).output().ok()?;
        let text = String::from_utf8(out.stdout).ok()?;
        return Some(text.trim().parse::<u64>().ok()? / 1024);
    }
    None
}
fn write(inbox: mpsc::Receiver<Entry>, mut file: Option<File>) {
    let mut put = |line: &str| {
        let line = format!("{} {line}\n", clock());
        if let Some(f) = &mut file {
            let _ = f.write_all(line.as_bytes());
        }
        let _ = std::io::stderr().write_all(line.as_bytes());
    };
    for e in inbox {
        match e {
            Entry::Line(l) => put(&l),
            Entry::Memory => {
                if let Some(mb) = memory() {
                    put(&format!("Memory {mb} MB"));
                }
            }
            Entry::Sync(done) => {
                let _ = done.send(());
            }
        }
    }
}
/// `keep` is false for pictures made from the command line. Those are not games.
pub fn start(keep: bool) {
    let dir = folder().filter(|_| keep);
    let file = dir.and_then(|dir| {
        fs::create_dir_all(&dir).ok()?;
        File::create(rotate(&dir)).ok()
    });
    let (outbox, inbox) = mpsc::channel();
    let _ = LOG.set(outbox);
    let _ = std::thread::Builder::new()
        .name("log".into())
        .spawn(move || write(inbox, file));
    let old = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        note(&format!("panic {info}"));
        finish();
        old(info);
    }));
    let day = SystemTime::now().duration_since(UNIX_EPOCH);
    note(&format!(
        "Nominal {} / {} {} / day {} UTC",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        day.unwrap_or_default().as_secs() / 86400
    ));
}
fn send(e: Entry) {
    if let Some(log) = LOG.get() {
        let _ = log.send(e);
    }
}
pub fn note(message: &str) {
    send(Entry::Line(message.to_owned()));
}
pub fn note_memory() {
    send(Entry::Memory);
}
/// Wait until everything is written, but not for long.
pub fn finish() {
    let (done, wait) = mpsc::channel();
    send(Entry::Sync(done));
    let _ = wait.recv_timeout(Duration::from_secs(1));
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_last_ten_games_are_kept() {
        let dir = std::env::temp_dir().join(format!("nominal-log-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for n in 0..13 {
            fs::write(rotate(&dir), n.to_string()).unwrap();
        }
        let read = |name: &str| fs::read_to_string(dir.join(name)).ok();
        assert_eq!(read("Nominal.log").as_deref(), Some("12"));
        assert_eq!(read("Nominal-9.log").as_deref(), Some("3"));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), KEEP);
        fs::remove_dir_all(&dir).unwrap();
    }
}
