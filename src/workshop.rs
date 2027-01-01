//! Tools for whoever makes encounters: check them, begin one right away, and a page
//! in the browser to write them on. scenarios/README.md tells how to use it. None of
//! this runs in the game itself.
use nominal::{
    parts::Design,
    quest::{self, Folder},
};
use std::{
    fmt::Write as _,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::Duration,
};
const PAGE: &str = include_str!("workshop.html");
/// The longest request and the longest file.
const HEAD: usize = 16 << 10;
const BODY: usize = 1 << 20;
/// The project around the folder this was started in.
pub fn folder() -> Option<Folder> {
    let here = std::env::current_dir().ok()?;
    here.ancestors().find_map(Folder::of)
}
/// Use the files of the project from here on, if there is one around.
pub fn work() -> Option<Folder> {
    let f = folder()?;
    quest::work_in(f.clone()).then_some(f)
}
/// Whether a name is good for a file: nothing in it leads anywhere else.
fn sound(id: &str) -> bool {
    let fine = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
    (1..=40).contains(&id.len()) && id.chars().all(fine)
}
/// List all scenarios with what is wrong with them. False if any cannot be played.
pub fn list() -> bool {
    match work() {
        Some(f) => println!("{}\n", f.scenarios.display()),
        None => println!("No project here, so these are the ones built in.\n"),
    }
    for q in quest::quests() {
        let stages: Vec<&str> = q.stages.iter().map(|s| s.id.as_str()).collect();
        let kind = format!("{:?}", q.start.kind).to_lowercase();
        println!("{:<18} {:<8} {}", q.id, kind, q.title);
        println!("{:<27} stages: {}", "", stages.join(", "));
    }
    let faults = quest::faults();
    if faults.is_empty() {
        println!("\nNothing wrong with any of them.");
    }
    for (id, f) in faults {
        let kind = if f.fatal { "ERROR" } else { "note" };
        println!("\n{kind}  scenarios/{id}.toml\n       {}", f.text.trim());
    }
    !faults.iter().any(|f| f.1.fatal)
}
/// List all ships with the names of their rooms. False if any cannot be read.
pub fn ships() -> bool {
    work();
    let mut fine = true;
    for id in quest::ships() {
        match quest::ship(&id).flatten() {
            Some(d) => println!("{id:<18} {}", rooms(&d).join(", ")),
            None => {
                println!("{id:<18} ERROR  {}", quest::ship_fault(&id).unwrap_or_default());
                fine = false;
            }
        }
    }
    fine
}
/// The names of the rooms people can be in.
fn rooms(d: &Design) -> Vec<&'static str> {
    let open = d.parts.iter().filter(|p| p.module.walkable);
    let mut all: Vec<&str> = open.map(|p| p.module.name).collect();
    all.sort();
    all.dedup();
    all
}
/// What to mind about a ship, for whoever puts it in a scenario.
fn advice(d: &Design) -> Option<&'static str> {
    let locks = d.parts.iter().filter(|p| p.module.id == "AIRLOCK").count();
    match d.ready() {
        _ if locks == 0 => Some("NO AIRLOCK, SO PEOPLE CANNOT GO ACROSS"),
        Err(why) => Some(why),
        Ok(()) => None,
    }
}
/// Text as it is written in JSON, and safe inside a script.
pub fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c < ' ' || matches!(c, '<' | '\u{2028}' | '\u{2029}') => {
                write!(out, "\\u{:04x}", c as u32).unwrap()
            }
            c => out.push(c),
        }
    }
    out + "\""
}
fn json(v: &toml::Value) -> String {
    let list = |all: Vec<String>| all.join(",");
    match v {
        toml::Value::String(s) => quoted(s),
        toml::Value::Integer(n) => n.to_string(),
        // Written for f32, and there is no NaN in JSON.
        toml::Value::Float(n) if n.is_finite() => format!("{n}"),
        toml::Value::Float(_) => "0".into(),
        toml::Value::Boolean(b) => b.to_string(),
        toml::Value::Datetime(d) => quoted(&d.to_string()),
        toml::Value::Array(a) => format!("[{}]", list(a.iter().map(json).collect())),
        toml::Value::Table(t) => {
            let one = |(k, v): (&String, &toml::Value)| format!("{}:{}", quoted(k), json(v));
            format!("{{{}}}", list(t.iter().map(one).collect()))
        }
    }
}
fn stamp(text: &str) -> String {
    blake3::hash(text.as_bytes()).to_hex()[..16].to_owned()
}
struct Bench {
    folder: Folder,
    key: String,
    port: u16,
}
pub struct Request {
    pub method: String,
    pub path: String,
    query: Vec<(String, String)>,
    pub host: String,
    pub key: String,
    body: String,
}
impl Request {
    /// Something from the part of the address after the question mark.
    pub fn asked(&self, k: &str) -> &str {
        let found = self.query.iter().find(|q| q.0 == k);
        found.map_or("", |q| q.1.as_str())
    }
}
pub type Answer = (u16, &'static str, String);
pub fn no(code: u16, why: &str) -> Answer {
    let text = format!("{{\"error\":{}}}", quoted(why));
    (code, "application/json", text)
}
/// Listen for the browser, and open it. Returns the key that every request has to have, and
/// the port.
pub fn open(name: &str) -> Result<(TcpListener, String, u16), String> {
    // Only for programs on this computer, and only for those that know the key.
    let ear = TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
    let port = ear.local_addr().map_err(|e| e.to_string())?.port();
    let mut noise = [0u8; 16];
    let mut dice = std::fs::File::open("/dev/urandom").map_err(|e| e.to_string())?;
    dice.read_exact(&mut noise).map_err(|e| e.to_string())?;
    let key = noise.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let url = format!("http://127.0.0.1:{port}/?k={key}");
    println!("The {name} is open at\n\n  {url}\n\nCtrl-C closes it.");
    if !std::env::args().any(|a| a == "--no-browser") {
        let _ = std::process::Command::new(if cfg!(target_os = "macos") { "open" } else { "xdg-open" })
            .arg(&url)
            .status();
    }
    Ok((ear, key, port))
}
/// The page in the browser, until this is stopped with ctrl-c.
pub fn serve() -> Result<(), String> {
    let folder = work().ok_or("start this in the folder of the project")?;
    let (ear, key, port) = open("workshop")?;
    let bench = Bench { folder, key, port };
    for s in ear.incoming().flatten() {
        let _ = bench.attend(s);
    }
    Ok(())
}
impl Bench {
    fn attend(&self, mut s: TcpStream) -> std::io::Result<()> {
        // One at a time, so nobody may keep it waiting.
        s.set_read_timeout(Some(Duration::from_secs(2)))?;
        s.set_write_timeout(Some(Duration::from_secs(5)))?;
        let (code, kind, body) = match request(&mut s) {
            Some(r) => self.answer(&r),
            None => no(400, "what?"),
        };
        reply(&mut s, code, &format!("{kind}; charset=utf-8"), body.as_bytes())
    }
    fn answer(&self, r: &Request) -> Answer {
        // Other web pages can send things here too, but not under this name.
        if r.host != format!("127.0.0.1:{}", self.port) {
            return no(403, "not from here");
        }
        let asked = |k: &str| r.asked(k);
        if (r.method.as_str(), r.path.as_str()) == ("GET", "/") {
            if asked("k") != self.key {
                return no(403, "open the address that the workshop printed");
            }
            return (200, "text/html", PAGE.to_owned());
        }
        if r.key != self.key {
            return no(403, "open the address that the workshop printed");
        }
        let id = asked("id");
        match (r.method.as_str(), r.path.as_str()) {
            ("GET", "/api/state") => (200, "application/json", self.state()),
            ("POST", "/api/check") => (200, "application/json", self.look(id, &r.body)),
            ("POST", "/api/save") => self.save(id, asked("was"), &r.body),
            ("POST", "/api/play") => {
                let stage = asked("stage");
                let names = [id, if stage.is_empty() { "x" } else { stage }];
                let word = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
                if !names.iter().all(|n| !n.is_empty() && n.chars().all(word)) {
                    return no(400, "that is not the name of a scenario");
                }
                let what = match stage {
                    "" => id.to_owned(),
                    s => format!("{id}@{s}"),
                };
                self.run(&["--scenario", &what])
            }
            ("POST", "/api/yard") => self.yard(id, asked("from")),
            _ => no(404, "there is nothing here"),
        }
    }
    fn files(&self) -> Vec<(String, String)> {
        Folder::files(&self.folder.scenarios, "toml")
    }
    fn state(&self) -> String {
        let all: Vec<String> = self
            .files()
            .iter()
            .map(|(id, text)| self.look(id, text))
            .collect();
        let ships: Vec<String> = quest::ships()
            .iter()
            .map(|id| {
                let d = quest::ship(id).flatten();
                let names = d.as_ref().map_or(Vec::new(), rooms);
                let names: Vec<String> = names.into_iter().map(quoted).collect();
                let why = d.as_ref().map_or(Some("CANNOT BE READ"), advice);
                format!(
                    "{{\"id\":{},\"rooms\":[{}],\"advice\":{}}}",
                    quoted(id),
                    names.join(","),
                    quoted(why.unwrap_or(""))
                )
            })
            .collect();
        let items = &nominal::modules::catalog().items;
        let all_items: Vec<String> = items.iter().map(|i| quoted(&i.id)).collect();
        let hall = quest::ship("station").flatten();
        let mut hall: Vec<String> = hall.iter().flat_map(rooms).map(quoted).collect();
        // Those who rent a unit are at some of the stations.
        let specs = &nominal::modules::catalog().specs;
        hall.extend(specs.iter().filter(|m| m.lot.is_some()).map(|m| quoted(m.name)));
        let gear = specs.iter().filter(|m| m.locked.is_some()).map(|m| quoted(m.id));
        let goods = items.iter().filter(|i| i.locked.is_some()).map(|i| quoted(&i.id));
        let locked: Vec<String> = gear.chain(goods).collect();
        format!(
            "{{\"scenarios\":[{}],\"ships\":[{}],\"items\":[{}],\"station\":[{}],\"locked\":[{}],\
             \"limits\":{{\"answers\":{},\"text\":{},\"reply\":{},\"party\":{}}}}}",
            all.join(","),
            ships.join(","),
            all_items.join(","),
            hall.join(","),
            locked.join(","),
            quest::ANSWERS,
            quest::TEXT,
            quest::REPLY,
            quest::PARTY,
        )
    }
    /// A scenario as the page wants it, and what is wrong with it.
    fn look(&self, id: &str, text: &str) -> String {
        let mut names: Vec<String> = self.files().into_iter().map(|f| f.0).collect();
        if !names.iter().any(|n| n == id) {
            names.push(id.to_owned());
        }
        let data = toml::from_str::<toml::Value>(text);
        let faults = match quest::Quest::read(id, text) {
            Ok(q) => quest::check(&q, &names),
            Err(text) => vec![quest::Fault { fatal: true, text }],
        };
        let one = |f: &quest::Fault| {
            format!("{{\"fatal\":{},\"text\":{}}}", f.fatal, quoted(&f.text))
        };
        let faults: Vec<String> = faults.iter().map(one).collect();
        format!(
            "{{\"id\":{},\"text\":{},\"was\":{},\"data\":{},\"faults\":[{}]}}",
            quoted(id),
            quoted(text),
            quoted(&stamp(text)),
            data.map_or("null".into(), |d| json(&d)),
            faults.join(",")
        )
    }
    /// `was` is the stamp of the text that the page began with, or nothing for a new
    /// one. Somebody else, such as Claude, may be at work on the same file.
    fn save(&self, id: &str, was: &str, text: &str) -> Answer {
        if !sound(id) {
            return no(400, "names have small letters, digits and _ only");
        }
        if let Err(e) = toml::from_str::<toml::Value>(text) {
            return no(400, &e.to_string());
        }
        let path = self.folder.scenarios.join(format!("{id}.toml"));
        let now = std::fs::read_to_string(&path).ok();
        if now.as_deref().map_or(String::new(), stamp) != was {
            return no(409, "this file has changed since you opened it");
        }
        match put(&path, text) {
            Ok(()) => (200, "application/json", self.look(id, text)),
            Err(e) => no(500, &e.to_string()),
        }
    }
    /// Open the shipyard for a ship. A new one begins as a copy.
    fn yard(&self, id: &str, from: &str) -> Answer {
        let known = quest::ships();
        if !known.iter().any(|s| s == id) {
            if !sound(id) {
                return no(400, "names have small letters, digits and _ only");
            }
            let Some(d) = quest::ship(from).flatten() else {
                return no(400, "there is no such ship to begin with");
            };
            let path = self.folder.ships.join(format!("{id}.txt"));
            if path.exists() {
                return no(409, "there is a file of that name");
            }
            if let Err(e) = put(&path, &d.to_text()) {
                return no(500, &e.to_string());
            }
        }
        self.run(&["--yard", id])
    }
    fn run(&self, args: &[&str]) -> Answer {
        launch(self.folder.scenarios.parent().unwrap_or(Path::new(".")), args)
    }
}
/// Start the game in a window of its own.
pub fn launch(root: &Path, args: &[&str]) -> Answer {
    let own = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return no(500, &e.to_string()),
    };
    match std::process::Command::new(own).args(args).current_dir(root).spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
            (200, "application/json", "{}".into())
        }
        Err(e) => no(500, &e.to_string()),
    }
}
/// Never leaves half a file behind.
pub fn put(path: &Path, text: impl AsRef<[u8]>) -> std::io::Result<()> {
    let mut near: PathBuf = path.to_owned();
    near.set_extension("part");
    std::fs::write(&near, text)?;
    std::fs::rename(near, path)
}
pub fn reply(s: &mut TcpStream, code: u16, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        s,
        "HTTP/1.1 {code} -\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\
         X-Content-Type-Options: nosniff\r\nContent-Security-Policy: default-src 'none'; \
         style-src 'unsafe-inline'; script-src 'unsafe-inline'; connect-src 'self'; \
         form-action 'none'; base-uri 'none'\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    s.write_all(body)
}
fn request(s: &mut TcpStream) -> Option<Request> {
    let (r, body) = read(s, BODY)?;
    Some(Request { body: String::from_utf8(body).ok()?, ..r })
}
/// A request, and what came with it.
pub fn read(s: &mut TcpStream, most: usize) -> Option<(Request, Vec<u8>)> {
    let mut all = Vec::new();
    let mut some = [0; 4096];
    let end = loop {
        if let Some(i) = all.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        let n = s.read(&mut some).ok().filter(|n| *n > 0)?;
        all.extend_from_slice(&some[..n]);
        if all.len() > HEAD + 4096 {
            return None;
        }
    };
    let head = std::str::from_utf8(&all[..end]).ok()?.to_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?.to_owned(), first.next()?);
    let field = |name: &str| {
        let mut own = head.split("\r\n").skip(1).filter_map(|l| l.split_once(':'));
        let v = own.find(|(k, _)| k.eq_ignore_ascii_case(name));
        v.map_or(String::new(), |v| v.1.trim().to_owned())
    };
    let (host, key) = (field("host"), field("x-key"));
    let long = field("content-length").parse::<usize>().unwrap_or(0);
    if long > most {
        return None;
    }
    let mut body = all.split_off(end + 4);
    while body.len() < long {
        let n = s.read(&mut some).ok().filter(|n| *n > 0)?;
        body.extend_from_slice(&some[..n]);
    }
    body.truncate(long);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    // Everything that is asked for has plain names, so there is nothing to decode.
    let query = query.split('&').filter_map(|p| p.split_once('='));
    let r = Request {
        method,
        path: path.to_owned(),
        query: query.map(|(k, v)| (k.to_owned(), v.to_owned())).collect(),
        host,
        key,
        body: String::new(),
    };
    Some((r, body))
}
#[cfg(test)]
mod tests {
    use super::*;
    fn bench(name: &str) -> Bench {
        let root = std::env::temp_dir().join(format!("nominal-{}-{name}", std::process::id()));
        for d in ["scenarios", "ships"] {
            std::fs::create_dir_all(root.join(d)).unwrap();
        }
        Bench {
            folder: Folder::of(&root).unwrap(),
            key: "k".into(),
            port: 9,
        }
    }
    fn ask(b: &Bench, method: &str, target: &str, host: &str, key: &str, body: &str) -> u16 {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let query = query.split('&').filter_map(|p| p.split_once('='));
        let r = Request {
            method: method.into(),
            path: path.into(),
            query: query.map(|(k, v)| (k.into(), v.into())).collect(),
            host: host.into(),
            key: key.into(),
            body: body.into(),
        };
        b.answer(&r).0
    }
    #[test]
    fn strangers_get_nothing() {
        let b = bench("strangers");
        let home = "127.0.0.1:9";
        assert_eq!(ask(&b, "GET", "/?k=k", home, "", ""), 200);
        assert_eq!(ask(&b, "GET", "/?k=no", home, "", ""), 403);
        assert_eq!(ask(&b, "GET", "/api/state", home, "", ""), 403);
        assert_eq!(ask(&b, "GET", "/api/state", "evil.example", "k", ""), 403);
    }
    #[test]
    fn files_stay_in_their_folder_and_are_not_run_over() {
        let b = bench("files");
        let home = "127.0.0.1:9";
        let save = |id: &str, was: &str, text: &str| {
            let to = format!("/api/save?id={id}&was={was}");
            ask(&b, "POST", &to, home, "k", text)
        };
        for bad in ["", "..", "../x", "a/b", "%2e%2e", "A"] {
            assert_eq!(save(bad, "", "a = 1"), 400, "{bad}");
        }
        assert_eq!(save("one", "", "a = "), 400);
        assert_eq!(save("one", "", "a = 1"), 200);
        assert_eq!(save("one", "", "a = 2"), 409);
        assert_eq!(save("one", &stamp("a = 1"), "a = 2"), 200);
        let text = std::fs::read_to_string(b.folder.scenarios.join("one.toml")).unwrap();
        assert_eq!(text, "a = 2");
    }
}
