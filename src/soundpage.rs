//! The page that recordings are put on: every sound the game needs, and a place to drop
//! files for each. It works on the files in sounds/ right away, and a game that runs in the
//! same project hears of it by itself.
use crate::{
    placeholder,
    sounds::{self, Clip, Def, Raw},
    workshop::{launch, no, open, put, quoted, read, reply, Answer, Request},
};
use std::{
    collections::HashMap,
    fs,
    net::TcpStream,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, SystemTime},
};
const PAGE: &str = include_str!("soundpage.html");
/// The largest file.
const MOST: usize = 64 << 20;
/// Where files go that are taken off the page. Nothing is ever deleted.
const REMOVED: &str = "removed";
struct Desk {
    dir: PathBuf,
    key: String,
    port: u16,
    /// What is known of each file, by its name, for as long as it stays the same.
    known: Mutex<HashMap<String, (SystemTime, u64, String)>>,
    /// One change at a time.
    turn: Mutex<()>,
}
pub fn serve() -> Result<(), String> {
    let dir = sounds::folder().ok_or("start this in the folder of the project")?;
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let (ear, key, port) = open("sound page")?;
    let desk = Arc::new(Desk { dir, key, port, known: Default::default(), turn: Default::default() });
    for s in ear.incoming().flatten() {
        // A browser likes to open several at once and say nothing on some.
        let desk = desk.clone();
        std::thread::spawn(move || desk.attend(s));
    }
    Ok(())
}
/// What there is to mind about a recording. The first word is "bad" for what cannot be
/// used, "mind" for what would be better otherwise and "fine" for what is only good to know.
fn notes(d: &Def, raw: &Raw, clip: &Clip) -> Vec<(&'static str, String)> {
    let mut all = Vec::new();
    let long = raw.data.len() as f32 / raw.channels as f32 / raw.rate;
    let top = raw.data.iter().fold(0f32, |a, x| a.max(x.abs()));
    let mut row = 0;
    let clipped = raw.data.chunks(raw.channels).any(|f| {
        row = if f[0].abs() >= top * 0.9999 && top > 0.98 { row + 1 } else { 0 };
        row >= 4
    });
    if clipped {
        all.push(("mind", "It is cut off at the top (clipping). Record it again a little quieter".into()));
    }
    if top < 0.03 {
        all.push(("mind", "Very quiet. The game turns it up, and its noise with it".into()));
    }
    if raw.rate < 32000. {
        all.push(("mind", format!("Only {:.0} kHz, so it has no highs", raw.rate / 1000.)));
    }
    if long >= sounds::LONGEST {
        all.push(("mind", format!("Only the first {:.0} seconds are used", sounds::LONGEST)));
    }
    // The last number is the longest that is suggested.
    let words = d.length.split(|c: char| !c.is_ascii_digit() && c != '.');
    let most = words.filter_map(|w| w.parse::<f32>().ok()).nth(if d.length.contains("to") { 1 } else { 0 });
    if let Some(most) = most.filter(|m| !d.looped && clip.seconds() > m * 1.8 + 0.2) {
        all.push(("mind", format!("Long for what it is. {most} s or less would be better")));
    }
    if d.looped && clip.seconds() < 1. {
        all.push(("mind", "Short for a loop. People will hear it repeat".into()));
    }
    let ahead = long - clip.seconds();
    if !d.looped && ahead > 0.15 {
        all.push(("fine", format!("{ahead:.1} s of silence is left out")));
    }
    if raw.channels > 1 && clip.channels == 1 {
        all.push(("fine", "Played in mono, since it has a place in the world".into()));
    }
    all
}
/// A recording the way that the game plays it.
fn wav(c: &Clip) -> Vec<u8> {
    let size = c.data.len() as u32 * 2;
    let (rate, wide) = (c.rate as u32, c.channels as u16);
    let mut out = Vec::with_capacity(size as usize + 44);
    out.extend(b"RIFF");
    out.extend((size + 36).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(wide.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((rate * wide as u32 * 2).to_le_bytes());
    out.extend((wide * 2).to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(size.to_le_bytes());
    c.data.iter().for_each(|x| out.extend(x.to_le_bytes()));
    out
}
/// Whether this is the plain name of a recording, which leads nowhere else.
fn proper(file: &str) -> bool {
    let fine = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    file.chars().all(fine) && !file.contains("..") && sounds::owner(file).is_some()
}
impl Desk {
    fn attend(&self, mut s: TcpStream) -> std::io::Result<()> {
        s.set_read_timeout(Some(Duration::from_secs(10)))?;
        s.set_write_timeout(Some(Duration::from_secs(20)))?;
        let Some((r, body)) = read(&mut s, MOST) else { return Ok(()) };
        if let Some(clip) = self.wants_to_hear(&r) {
            return match clip {
                Ok(c) => reply(&mut s, 200, "audio/wav", &wav(&c)),
                Err(why) => reply(&mut s, 404, "application/json", no(404, &why).2.as_bytes()),
            };
        }
        let (code, kind, text) = self.answer(&r, body);
        reply(&mut s, code, &format!("{kind}; charset=utf-8"), text.as_bytes())
    }
    /// Whether it comes from the page: from this address, and with the key.
    fn known_to_us(&self, r: &Request) -> bool {
        r.host == format!("127.0.0.1:{}", self.port) && r.key == self.key
    }
    fn wants_to_hear(&self, r: &Request) -> Option<Result<Clip, String>> {
        let asks = (r.method.as_str(), r.path.as_str()) == ("GET", "/api/hear");
        (asks && self.known_to_us(r)).then(|| {
            // Without a recording there is only the stand-in.
            if let Some(i) = sounds::find(r.asked("id")) {
                let raw = placeholder::make(i, 0).ok_or("there is no placeholder for this")?;
                return sounds::prepare(&raw, &sounds::defs()[i]);
            }
            let file = r.asked("file");
            let i = sounds::owner(file).filter(|_| proper(file)).ok_or("there is no such recording")?;
            let bytes = fs::read(self.dir.join(file)).map_err(|e| e.to_string())?;
            sounds::prepare(&sounds::decode(bytes, &sounds::kind(file))?, &sounds::defs()[i])
        })
    }
    fn answer(&self, r: &Request, body: Vec<u8>) -> Answer {
        let home = r.host == format!("127.0.0.1:{}", self.port);
        if home && (r.method.as_str(), r.path.as_str()) == ("GET", "/") && r.asked("k") == self.key {
            return (200, "text/html", PAGE.to_owned());
        }
        if !self.known_to_us(r) {
            return no(403, "open the address that the sound page printed");
        }
        let _turn = self.turn.lock().unwrap_or_else(|e| e.into_inner());
        let done = |r: Result<String, (u16, String)>| match r {
            Ok(text) => (200, "application/json", text),
            Err((code, why)) => no(code, &why),
        };
        match (r.method.as_str(), r.path.as_str()) {
            ("GET", "/api/state") => (200, "application/json", self.state()),
            ("POST", "/api/put") => done(self.put(r.asked("id"), r.asked("kind"), body)),
            ("POST", "/api/remove") => done(self.shift(r.asked("file"), true)),
            ("POST", "/api/restore") => done(self.shift(r.asked("file"), false)),
            ("POST", "/api/level") => done(self.level(r.asked("id"), r.asked("db"))),
            ("POST", "/api/stand") => done(self.stand(r.asked("on") == "true")),
            ("POST", "/api/play") => launch(self.dir.parent().unwrap_or(Path::new(".")), &[]),
            _ => no(404, "there is nothing here"),
        }
    }
    fn files(&self) -> Vec<String> {
        let all = fs::read_dir(&self.dir).into_iter().flatten().flatten();
        let mut all: Vec<String> = all.filter_map(|f| f.file_name().into_string().ok()).filter(|n| proper(n)).collect();
        all.sort_by_key(|n| (n.split('.').next().map(str::to_owned), number(n), n.clone()));
        all
    }
    fn levels(&self) -> HashMap<String, f32> {
        sounds::levels(&self.text())
    }
    fn text(&self) -> String {
        fs::read_to_string(self.dir.join(sounds::LEVELS)).unwrap_or_default()
    }
    fn state(&self) -> String {
        let (files, levels) = (self.files(), self.levels());
        let all: Vec<String> = (0..sounds::defs().len()).map(|i| self.one(i, &files, &levels)).collect();
        let on = sounds::stand_in(&self.text());
        format!("{{\"stand\":{on},\"folder\":{},\"sounds\":[{}]}}", quoted(&self.dir.display().to_string()), all.join(","))
    }
    /// One sound the way that the page wants it.
    fn one(&self, i: usize, files: &[String], levels: &HashMap<String, f32>) -> String {
        let d = &sounds::defs()[i];
        let own = files.iter().filter(|f| sounds::owner(f) == Some(i));
        let own: Vec<String> = own.map(|f| self.file(d, f)).collect();
        let by: Vec<String> = d.by.iter().map(|b| quoted(b.name())).collect();
        format!(
            "{{\"id\":{},\"group\":{},\"title\":{},\"like\":{},\"when\":{},\"length\":{},\"takes\":{},\"loop\":{},\
             \"every\":{},\"volume\":{},\"level\":{},\"by\":[{}],\"files\":[{}]}}",
            quoted(&d.id),
            quoted(&d.group),
            quoted(&d.title),
            quoted(&d.like),
            quoted(&d.when),
            quoted(&d.length),
            d.takes,
            d.looped,
            if d.once { 0. } else { d.every },
            d.volume,
            levels.get(&d.id).copied().unwrap_or(0.),
            by.join(","),
            own.join(",")
        )
    }
    fn file(&self, d: &Def, name: &str) -> String {
        let path = self.dir.join(name);
        let m = fs::metadata(&path).ok();
        let stamp = m.map_or((SystemTime::UNIX_EPOCH, 0), |m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()));
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((t, n, text)) = known.get(name) {
            if (*t, *n) == stamp {
                return text.clone();
            }
        }
        let bytes = fs::read(&path).unwrap_or_default();
        let look = sounds::decode(bytes, &sounds::kind(name)).and_then(|raw| Ok((sounds::prepare(&raw, d)?, raw)));
        let (long, notes) = match look {
            Ok((clip, raw)) => (clip.seconds(), notes(d, &raw, &clip)),
            Err(why) => (0., vec![("bad", why)]),
        };
        let notes: Vec<String> = notes.iter().map(|(k, t)| format!("[{},{}]", quoted(k), quoted(t))).collect();
        let text = format!("{{\"name\":{},\"seconds\":{long:.2},\"notes\":[{}]}}", quoted(name), notes.join(","));
        known.insert(name.to_owned(), (stamp.0, stamp.1, text.clone()));
        text
    }
    fn again(&self, i: usize) -> String {
        self.one(i, &self.files(), &self.levels())
    }
    /// One more recording. It has to be one that the game can play.
    fn put(&self, id: &str, kind: &str, body: Vec<u8>) -> Result<String, (u16, String)> {
        let i = sounds::find(id).ok_or((400, "there is no such sound".to_owned()))?;
        let kind = kind.to_ascii_lowercase();
        if !sounds::KINDS.contains(&kind.as_str()) {
            return Err((415, format!("the game cannot read .{kind} files")));
        }
        let raw = sounds::decode(body.clone(), &kind).map_err(|e| (415, e))?;
        sounds::prepare(&raw, &sounds::defs()[i]).map_err(|e| (400, e))?;
        // A number is not used twice, or one that is brought back would have no room.
        let gone = fs::read_dir(self.dir.join(REMOVED)).into_iter().flatten().flatten();
        let gone = gone.filter_map(|f| f.file_name().into_string().ok());
        let own = |n: &String| n.split('.').next() == Some(id);
        let last = self.files().into_iter().chain(gone).filter(own).map(|n| number(&n)).max().unwrap_or(0);
        let to = self.dir.join(format!("{id}.{}.{kind}", last + 1));
        put(&to, body).map_err(|e| (500, e.to_string()))?;
        Ok(self.again(i))
    }
    /// Take a recording off the page, or bring it back.
    fn shift(&self, file: &str, away: bool) -> Result<String, (u16, String)> {
        let i = sounds::owner(file).filter(|_| proper(file)).ok_or((400, "there is no such recording".to_owned()))?;
        let bin = self.dir.join(REMOVED);
        fs::create_dir_all(&bin).map_err(|e| (500, e.to_string()))?;
        let (from, to) = match away {
            true => (self.dir.join(file), bin.join(file)),
            false => (bin.join(file), self.dir.join(file)),
        };
        if to.exists() {
            return Err((409, format!("there is a {file} already in {}", to.parent().unwrap_or(&bin).display())));
        }
        fs::rename(from, to).map_err(|e| (500, e.to_string()))?;
        Ok(self.again(i))
    }
    fn level(&self, id: &str, db: &str) -> Result<String, (u16, String)> {
        let i = sounds::find(id).ok_or((400, "there is no such sound".to_owned()))?;
        let db = db.parse::<f32>().ok().filter(|d| (-40. ..=20.).contains(d));
        let db = db.ok_or((400, "that is not a number of decibels".to_owned()))?;
        let mut all: Vec<(String, f32)> = self.levels().into_iter().filter(|l| l.0 != id && l.1 != 0.).collect();
        if db != 0. {
            all.push((id.to_owned(), db));
        }
        self.write(all, sounds::stand_in(&self.text()))?;
        Ok(self.again(i))
    }
    /// Whether the game fills in for what has no recording.
    fn stand(&self, on: bool) -> Result<String, (u16, String)> {
        self.write(self.levels().into_iter().collect(), on)?;
        Ok("{}".into())
    }
    fn write(&self, mut all: Vec<(String, f32)>, stand: bool) -> Result<(), (u16, String)> {
        all.sort_by(|a, b| a.0.cmp(&b.0));
        let lines: String = all.iter().map(|(k, v)| format!("{k} = {v:.1}\n")).collect();
        let head = "# The page of \"nominal --sounds\" writes this: whether there are stand-ins for what has\n\
                    # no recording, and decibels on top of what sounds.toml says.";
        put(&self.dir.join(sounds::LEVELS), format!("{head}\nplaceholders = {stand}\n{lines}")).map_err(|e| (500, e.to_string()))
    }
}
/// Which of the recordings of a sound a file is.
fn number(file: &str) -> u32 {
    file.split('.').nth(1).and_then(|n| n.parse().ok()).unwrap_or(0)
}
