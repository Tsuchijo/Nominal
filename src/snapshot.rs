//! Pictures of the game that the player takes. The frame is drawn once more, into a
//! texture that can be read. Another thread waits for it, and packs and saves it, so the
//! game goes on.
use std::{path::PathBuf, sync::mpsc, thread::JoinHandle};
use wgpu as w;
type Saved = Result<PathBuf, String>;
#[derive(Default)]
pub(crate) struct Snapshots {
    /// Take one of the next frame, with or without what goes over the world.
    wanted: Option<bool>,
    waiting: Vec<JoinHandle<Saved>>,
}
/// What to cut out of a frame, in pixels.
pub(crate) struct Crop {
    pub at: [u32; 2],
    pub size: [u32; 2],
}
/// A picture on its way from the graphics card.
pub(crate) struct Shot {
    pub texture: w::Texture,
    buffer: w::Buffer,
    step: u32,
}
impl Shot {
    pub fn new(device: &w::Device, format: w::TextureFormat, [width, height]: [u32; 2]) -> Self {
        let texture = device.create_texture(&w::TextureDescriptor {
            label: Some("Snapshot"),
            size: w::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format,
            usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        // Rows are padded to a multiple of 256 bytes.
        let step = (width * 4).next_multiple_of(256);
        let buffer = device.create_buffer(&w::BufferDescriptor {
            label: Some("Snapshot"),
            size: step as u64 * height as u64,
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        Self { texture, buffer, step }
    }
    /// After it has been drawn.
    pub fn copy(&self, enc: &mut w::CommandEncoder) {
        let layout = w::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(self.step),
            rows_per_image: None,
        };
        let to = w::TexelCopyBufferInfo { buffer: &self.buffer, layout };
        enc.copy_texture_to_buffer(self.texture.as_image_copy(), to, self.texture.size());
    }
}
impl Snapshots {
    pub fn take(&mut self, bare: bool) {
        self.wanted = Some(bare);
    }
    pub fn wanted(&mut self) -> Option<bool> {
        self.wanted.take()
    }
    /// Save it, once the commands that draw it have been submitted.
    pub fn save(&mut self, shot: Shot, crop: Crop) {
        let (ready, drawn) = mpsc::channel();
        shot.buffer.slice(..).map_async(w::MapMode::Read, move |r| {
            let _ = ready.send(r.is_ok());
        });
        self.waiting.push(std::thread::spawn(move || match drawn.recv() {
            Ok(true) => write(&shot, &crop),
            _ => Err("the graphics card gave no picture".to_owned()),
        }));
    }
    /// One that is finished, or why it failed.
    pub fn finished(&mut self) -> Option<Saved> {
        let k = self.waiting.iter().position(|t| t.is_finished())?;
        let result = self.waiting.remove(k).join();
        Some(result.unwrap_or_else(|_| Err("something went wrong".to_owned())))
    }
    pub fn busy(&self) -> bool {
        !self.waiting.is_empty()
    }
}
fn write(shot: &Shot, crop: &Crop) -> Saved {
    use w::TextureFormat as F;
    let swapped = matches!(shot.texture.format(), F::Bgra8Unorm | F::Bgra8UnormSrgb);
    let [wide, tall] = crop.size;
    let mut rgb = Vec::with_capacity((wide * tall * 3) as usize);
    {
        let all = shot.buffer.slice(..).get_mapped_range();
        for y in crop.at[1]..crop.at[1] + tall {
            let from = (y * shot.step + crop.at[0] * 4) as usize;
            for p in all[from..from + wide as usize * 4].chunks_exact(4) {
                rgb.extend(if swapped { [p[2], p[1], p[0]] } else { [p[0], p[1], p[2]] });
            }
        }
    }
    let folder = folder().ok_or("there is no home folder")?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let stamp = stamp();
    // Several may be taken within a second.
    for n in 1..1000 {
        let more = if n == 1 { String::new() } else { format!(" ({n})") };
        let path = folder.join(format!("Nominal {stamp}{more}.png"));
        let file = match std::fs::File::create_new(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            f => f.map_err(|e| e.to_string())?,
        };
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), wide, tall);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut out = enc.write_header().map_err(|e| e.to_string())?;
        out.write_image_data(&rgb).map_err(|e| e.to_string())?;
        out.finish().map_err(|e| e.to_string())?;
        return Ok(path);
    }
    Err("there are too many already".to_owned())
}
fn folder() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join("Pictures").join("Nominal"))
}
/// The time on the clock of this computer, or else in seconds since 1970.
fn stamp() -> String {
    let form = "%Y-%m-%d at %H.%M.%S";
    let mut ask = if cfg!(windows) {
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-Command", "Get-Date -Format \"yyyy-MM-dd 'at' HH.mm.ss\""]);
        c
    } else {
        let mut c = std::process::Command::new("date");
        c.arg(format!("+{form}"));
        c
    };
    let said = ask.output().ok().filter(|o| o.status.success());
    let said = said.and_then(|o| String::from_utf8(o.stdout).ok()).map(|t| t.trim().to_owned());
    let plain = |t: &String| {
        !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || " .-".contains(c))
    };
    said.filter(plain).unwrap_or_else(|| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        now.map_or(0, |t| t.as_secs()).to_string()
    })
}
