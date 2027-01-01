//! Keeps the picture smooth: measures how long the GPU takes for each pass, and picks how
//! fine the picture of the world is so that it is ready in time. The text and the marks
//! over it are always as sharp as the window.
use std::sync::{
    atomic::{AtomicU8, Ordering::Relaxed},
    Arc,
};
use wgpu as w;
pub const PASSES: [&str; 9] = ["see", "quads", "edges", "again", "cast", "light", "fog", "air", "finish"];
const MARKS: u32 = 2 * PASSES.len() as u32;
/// Milliseconds the GPU may take. The rest of a frame is for the interface and other
/// programs, at 60 pictures a second.
const BUDGET: f32 = 12.5;
/// Share of it that clouds and fires may take when there is not enough.
const FOG: f32 = 0.2;
/// The width is always 16 times a number from here on, and the height 9 times.
const LEAST: u32 = 34;
struct Read {
    buffer: w::Buffer,
    /// 0 is free, 1 on its way and 2 ready.
    state: Arc<AtomicU8>,
}
struct Clock {
    set: w::QuerySet,
    buffer: w::Buffer,
    reads: Vec<Read>,
    period: f32,
}
pub struct Pace {
    clock: Option<Clock>,
    most: [u32; 2],
    /// Of the picture now, or `most` where it is not to change.
    pub size: [u32; 2],
    fixed: bool,
    /// Milliseconds of each pass, evened out.
    pub spent: [f32; PASSES.len()],
    /// How much coarser fires are than they should be, up to 2, so that the rest of the
    /// picture does not have to be. Only in a window.
    pub coarse: f32,
    window: bool,
    wait: u32,
}
impl Pace {
    /// `fixed` is for a size that was asked for, and for pictures without a window.
    pub fn new(device: &w::Device, queue: &w::Queue, most: [u32; 2], fixed: bool, window: bool) -> Self {
        let clock = device.features().contains(w::Features::TIMESTAMP_QUERY).then(|| {
            let buffer = |usage| {
                device.create_buffer(&w::BufferDescriptor {
                    label: Some("Times"),
                    size: MARKS as u64 * 8,
                    usage,
                    mapped_at_creation: false,
                })
            };
            Clock {
                set: device.create_query_set(&w::QuerySetDescriptor {
                    label: None,
                    ty: w::QueryType::Timestamp,
                    count: MARKS,
                }),
                buffer: buffer(w::BufferUsages::QUERY_RESOLVE | w::BufferUsages::COPY_SRC),
                reads: (0..4)
                    .map(|_| Read {
                        buffer: buffer(w::BufferUsages::MAP_READ | w::BufferUsages::COPY_DST),
                        state: Default::default(),
                    })
                    .collect(),
                period: queue.get_timestamp_period() * 1e-6,
            }
        });
        // Without a clock nobody knows, so it stays at what most can draw in time.
        let fixed = fixed || most[0] * 9 != most[1] * 16;
        let k = most[0] / 16;
        let k = if fixed { k } else { k.min(if clock.is_some() { 120 } else { 60 }) };
        let size = if fixed { most } else { [k * 16, k * 9] };
        Self { clock, most, size, fixed, spent: [0.; PASSES.len()], coarse: 0., window, wait: 0 }
    }
    /// Where a pass writes down when it begins and ends.
    pub fn marks(&self, pass: usize) -> Option<w::ComputePassTimestampWrites<'_>> {
        self.clock.as_ref().map(|c| w::ComputePassTimestampWrites {
            query_set: &c.set,
            beginning_of_pass_write_index: Some(2 * pass as u32),
            end_of_pass_write_index: Some(2 * pass as u32 + 1),
        })
    }
    /// After the last pass. Gives what has to be told once the work is sent.
    pub fn collect(&self, enc: &mut w::CommandEncoder) -> Option<usize> {
        let c = self.clock.as_ref()?;
        let free = c.reads.iter().position(|r| r.state.load(Relaxed) == 0)?;
        enc.resolve_query_set(&c.set, 0..MARKS, &c.buffer, 0);
        enc.copy_buffer_to_buffer(&c.buffer, 0, &c.reads[free].buffer, 0, MARKS as u64 * 8);
        Some(free)
    }
    pub fn sent(&self, read: usize) {
        let Some(r) = self.clock.as_ref().map(|c| &c.reads[read]) else { return };
        r.state.store(1, Relaxed);
        let state = r.state.clone();
        r.buffer.slice(..).map_async(w::MapMode::Read, move |ok| state.store(if ok.is_ok() { 2 } else { 0 }, Relaxed));
    }
    /// Look at what has come back, and change the size if it has to. `moving` is whether
    /// the picture starts afresh anyway, and `wide` how many pixels the window has for it.
    pub fn step(&mut self, moving: bool, wide: u32) {
        // More than the window shows would be for nothing.
        let most = wide.div_ceil(16).clamp(LEAST, (self.most[0] / 16).max(LEAST));
        if !self.fixed && moving && self.size[0] > most * 16 {
            self.size = [most * 16, most * 9];
        }
        let Some(c) = &self.clock else { return };
        for r in &c.reads {
            if r.state.load(Relaxed) != 2 {
                continue;
            }
            let times: Vec<u64> = bytemuck::cast_slice(&r.buffer.slice(..).get_mapped_range()).to_vec();
            r.buffer.unmap();
            r.state.store(0, Relaxed);
            for (k, old) in self.spent.iter_mut().enumerate() {
                let ms = times[2 * k + 1].saturating_sub(times[2 * k]) as f32 * c.period;
                // A pass that did not run has old marks, or none.
                if ms < 500. {
                    *old += (ms - *old) * 0.2;
                }
            }
        }
        if self.window {
            // Slowly, and with room in between, so that it settles. A GPU that has time to
            // spare slows down, so milliseconds of one pass alone say little.
            let ms = self.spent.iter().sum::<f32>();
            let share = self.spent[6] / ms.max(0.1);
            let change = match () {
                _ if ms > BUDGET * 0.78 && share > FOG => 0.03,
                _ if ms < BUDGET * 0.6 || share < FOG * 0.4 => -0.01,
                _ => 0.,
            };
            self.coarse = (self.coarse + change).clamp(0., 2.);
        }
        self.wait = self.wait.saturating_sub(1);
        if self.fixed || !moving || self.wait > 0 {
            return;
        }
        let ms = self.spent.iter().sum::<f32>();
        if ms < 0.1 || (BUDGET * 0.78..BUDGET).contains(&ms) {
            return;
        }
        // Time goes with the number of pixels. Down at once, but up a little at a time.
        let ratio = (BUDGET * 0.9 / ms).sqrt().clamp(0.7, 1.1);
        let k = self.size[0] / 16;
        let want = ((k as f32 * ratio).round() as u32).clamp(LEAST, most);
        let want = if want == k && ratio > 1. { (k + 1).min(most) } else { want };
        if want != k {
            self.size = [want * 16, want * 9];
            self.spent = self.spent.map(|t| t * (want * want) as f32 / (k * k) as f32);
            self.wait = if want < k { 15 } else { 40 };
        }
    }
}
