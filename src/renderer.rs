use super::*;
use nominal::{encounter::SHIPS, Volume, BRICKS, CELLS};
use wgpu::{self as w, util::DeviceExt};
#[derive(Resource)]
pub(crate) struct Gpu {
    frame: u32,
    last: [[f32; 4]; ROWS],
    hud: w::Buffer,
    pieces: w::Buffer,
    screens: Vec<u32>,
    device: w::Device,
    queue: w::Queue,
    /// The glow at a quarter of the size, in two steps, and the finished picture.
    resolve: [(w::ComputePipeline, w::BindGroup); 3],
    /// What is seen, its light, and the air in front of it. See trace.wgsl.
    pipes: Vec<(usize, w::ComputePipeline)>,
    group: w::BindGroup,
    params: w::Buffer,
    leaks: w::Buffer,
    handles: w::Buffer,
    /// Everything that moves: a tree, and then the pieces.
    things: w::Buffer,
    /// Lights and clouds, those last sent, and streaks. See fx.rs.
    airs: w::Buffer,
    aired: Vec<[f32; 4]>,
    streaks: w::Buffer,
    streaked: u32,
    watched: Vec<u32>,
    sparks: (w::BindGroup, w::RenderPipeline),
    /// Pixels that need shadow rays of their own, and how many groups of them.
    todo: w::Buffer,
    rest: w::Buffer,
    /// A list with nothing on it.
    empty: w::Buffer,
    /// Where everything was in the last picture, for again.wgsl, and which half of its
    /// store is that picture. A picture for a file never uses the last one, unless `reuse`.
    old: w::Buffer,
    olds: Vec<[f32; 4]>,
    turn: usize,
    pub(crate) reuse: bool,
    parts: Vec<[f32; 4]>,
    /// Those last drawn, and when.
    thrown: Vec<[u32; 4]>,
    drawn: f32,
    /// Time in the game at the last picture.
    ticked: f32,
    start: std::time::Instant,
    /// Bricks of all ships, and where in there each brick of each ship is.
    cells: w::Buffer,
    counts: w::Buffer,
    bits: w::Buffer,
    store: Store,
    /// The other ships and all guns, and what was last sent.
    fleet: w::Buffer,
    ships: Vec<[f32; 4]>,
    /// Room for this many pixels. The picture may have fewer, see pace.rs.
    width: u32,
    height: u32,
    pub(crate) pace: pace::Pace,
    screen: Option<Screen>,
    /// Milliseconds that the last picture waited for the screen.
    pub(crate) waited: f32,
    /// What goes over the world, in pixels of the window.
    painter: paint::Painter,
    ui: quads::Ui,
    heavens: heavens::Heavens,
    glass: chart::Glass,
    /// A page of the sensor station takes the place of the world.
    charted: bool,
    /// Stretches the picture of the world to the window. See display.wgsl.
    display: (w::RenderPipeline, w::BindGroup),
    /// Size of the picture in the window.
    window: w::Buffer,
    /// Stands in for the window when there is none.
    sheet: Option<w::Texture>,
    pub(crate) snapshots: crate::snapshot::Snapshots,
}
/// Bricks that there is room for, for all ships together: 128 MB. A large ship has some
/// 15,000, and one built into rock 40,000.
const ROOM: usize = 1 << 18;
/// Rows for each pixel that one pass leaves for the next, as in trace.wgsl.
const KEPT: usize = 6;
/// As Old in again.wgsl.
const OLD_ROWS: usize = 10 + 2 * REST;
/// One pixel in so many is lit anew each time.
const TURNS: usize = 16;
/// Which brick of which ship is where on the GPU. The empty ones are not there at all.
struct Store {
    /// Places that are free, the first ones last.
    free: Vec<u32>,
    slots: Vec<Slot>,
}
struct Slot {
    /// The hull that is there now. See Volume.
    id: Option<u32>,
    /// For each brick its place counted from 1. For an empty one HOLLOW, and how many
    /// bricks in every direction are empty as well, itself included.
    table: Vec<u32>,
    /// The box in cells that all of its bricks are in.
    bounds: (Vec3, Vec3),
}
/// See trace.wgsl, which crosses that much in one step.
const HOLLOW: u32 = 1 << 31;
/// Set for a brick with windows in it.
const PANES: u32 = 1 << 30;
/// The most that is looked for.
const OPEN: u32 = 12;
fn at(b: usize) -> [i32; 3] {
    let [x, y, _] = nominal::GRID;
    [(b % x) as i32, (b / x % y) as i32, (b / (x * y)) as i32]
}
fn brick([x, y, z]: [i32; 3]) -> Option<usize> {
    let g = nominal::GRID.map(|n| n as i32);
    let within = (0..g[0]).contains(&x) && (0..g[1]).contains(&y) && (0..g[2]).contains(&z);
    within.then_some((x + g[0] * (y + g[1] * z)) as usize)
}
/// How far it is from every empty brick to the next one with something in it: once from
/// one corner to the other and once back.
fn hollows(table: &mut [u32]) {
    let far = |t: &[u32], b: usize| if t[b] >= HOLLOW { t[b] & 255 } else { 0 };
    let before: Vec<[i32; 3]> = (0..13).map(|k| [k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1]).collect();
    for b in table.iter_mut().filter(|b| **b == 0) {
        *b = HOLLOW | OPEN;
    }
    for back in [false, true] {
        for k in 0..table.len() {
            let b = if back { table.len() - 1 - k } else { k };
            if table[b] < HOLLOW {
                continue;
            }
            let p = at(b);
            let mut most = far(table, b);
            for d in &before {
                let s = if back { -1 } else { 1 };
                if let Some(n) = brick([0, 1, 2].map(|k| p[k] + s * d[k])) {
                    most = most.min(far(table, n) + 1);
                }
            }
            table[b] = HOLLOW | most;
        }
    }
}
impl Store {
    fn new() -> Self {
        let slot = || Slot {
            id: None,
            table: Vec::new(),
            bounds: (Vec3::ZERO, Vec3::ZERO),
        };
        Self {
            free: (0..ROOM as u32).rev().collect(),
            slots: (0..SHIPS + 3).map(|_| slot()).collect(),
        }
    }
    fn clear(&mut self, slot: usize) {
        let s = &mut self.slots[slot];
        s.id = None;
        s.bounds = (Vec3::ZERO, Vec3::ZERO);
        self.free.extend(s.table.iter().filter(|p| (1..HOLLOW).contains(*p)).map(|p| (p & !PANES) - 1));
        s.table.clear();
        // Bricks next to each other go up in one piece.
        self.free.sort_unstable_by(|a, b| b.cmp(a));
    }
    fn wants(&self, slot: usize, hull: &Volume) -> bool {
        self.slots[slot].id != Some(hull.id) || !hull.dirty.is_empty()
    }
    /// Find places for what has changed in a hull. Gives the bytes to send and where
    /// they go, in bricks, and the part of the table that is different now.
    fn take(&mut self, slot: usize, hull: &Volume) -> (Vec<(usize, Vec<u8>)>, Option<(usize, usize)>) {
        let s = &mut self.slots[slot];
        let mut table = None;
        let bricks: Vec<usize> = if s.id == Some(hull.id) {
            hull.dirty.sorted()
        } else {
            s.id = Some(hull.id);
            s.table = vec![0; BRICKS];
            table = Some((0, BRICKS));
            (0..BRICKS).filter(|b| hull.counts[*b] > 0).collect()
        };
        let fresh = table.is_some();
        let mut sent = Vec::with_capacity(bricks.len());
        let mut filled = Vec::new();
        for b in bricks {
            let was = s.table[b];
            if hull.counts[b] == 0 {
                self.free.extend((1..HOLLOW).contains(&was).then(|| (was & !PANES) - 1));
                // Those around it may see less than there is, but never more.
                s.table[b] = if was >= HOLLOW { was } else { HOLLOW | 1 };
            } else {
                if was == 0 || was >= HOLLOW {
                    // What there is no room for is not seen.
                    let Some(at) = self.free.pop() else { continue };
                    s.table[b] = at + 1;
                    filled.push(b);
                    let at = Vec3::new((b % 56) as f32, (b / 56 % 56) as f32, (b / 3136) as f32);
                    let (lo, hi) = (at * 8., at * 8. + 8.);
                    s.bounds = match s.bounds.0 == s.bounds.1 {
                        true => (lo, hi),
                        false => (s.bounds.0.min(lo), s.bounds.1.max(hi)),
                    };
                }
                let place = s.table[b] & !PANES;
                let glass = hull.cells[b * CELLS..(b + 1) * CELLS].contains(&nominal::hatch::GLASS);
                s.table[b] = place | if glass { PANES } else { 0 };
                sent.push((place as usize - 1, b));
            }
            if s.table[b] != was {
                let (from, to) = table.unwrap_or((b, b + 1));
                table = Some((from.min(b), to.max(b + 1)));
            }
        }
        if fresh {
            hollows(&mut s.table);
        } else {
            for b in filled {
                let p = at(b);
                let reach = OPEN as i32 - 1;
                for (z, y, x) in (-reach..=reach).flat_map(|z| (-reach..=reach).flat_map(move |y| (-reach..=reach).map(move |x| (z, y, x)))) {
                    let Some(n) = brick([p[0] + x, p[1] + y, p[2] + z]) else { continue };
                    let far = HOLLOW | x.abs().max(y.abs()).max(z.abs()) as u32;
                    if s.table[n] > far {
                        s.table[n] = far;
                        let (from, to) = table.unwrap_or((n, n + 1));
                        table = Some((from.min(n), to.max(n + 1)));
                    }
                }
            }
        }
        sent.sort_unstable();
        let runs = sent.chunk_by(|a, b| a.0 + 1 == b.0);
        let runs = runs.map(|run| {
            let cells = run.iter().flat_map(|(_, b)| &hull.cells[b * CELLS..(b + 1) * CELLS]);
            (run[0].0, cells.copied().collect())
        });
        (runs.collect(), table)
    }
}
struct Screen {
    surface: w::Surface<'static>,
    config: w::SurfaceConfiguration,
}
/// Colors that are blended just as they are written, whatever the screen makes of them.
const PLAIN: w::TextureFormat = w::TextureFormat::Rgba8Unorm;
impl Gpu {
    /// `width` and `height` are for the world. `sheet` is how wide a picture is without a
    /// window.
    pub(crate) async fn new(win: Option<Arc<Window>>, width: u32, height: u32, sheet: u32, fixed: bool) -> Self {
        diagnostics::note("Opening graphics surface");
        let instance = w::Instance::default();
        let surface = win
            .as_ref()
            .map(|s| instance.create_surface(s.clone()).unwrap());
        let adapter = instance
            .request_adapter(&w::RequestAdapterOptions {
                compatible_surface: surface.as_ref(),
                power_preference: w::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .expect("No compatible GPU");
        // Smaller if there is no room for what is kept of so many pixels.
        let room = adapter.limits().max_storage_buffer_binding_size as u64 / (KEPT as u64 * 16);
        let (mut width, mut height) = (width, height);
        while !fixed && width as u64 * height as u64 > room {
            width -= 16;
            height = width * 9 / 16;
        }
        let info = adapter.get_info();
        diagnostics::note(&format!(
            "Adapter {} / {:?}, {} x {}",
            info.name, info.backend, width, height
        ));
        let (device, queue) = adapter
            .request_device(
                &w::DeviceDescriptor {
                    required_features: adapter.features() & w::Features::TIMESTAMP_QUERY,
                    required_limits: w::Limits {
                        max_storage_buffers_per_shader_stage: 20.min(adapter.limits().max_storage_buffers_per_shader_stage),
                        max_storage_buffer_binding_size: adapter.limits().max_storage_buffer_binding_size,
                        max_buffer_size: adapter.limits().max_buffer_size,
                        max_uniform_buffer_binding_size: adapter.limits().max_uniform_buffer_binding_size.min(1 << 16),
                        ..w::Limits::downlevel_defaults().using_resolution(adapter.limits())
                    },
                    ..Default::default()
                },
                None,
            )
            .await
            .unwrap();
        diagnostics::note("Allocating graphics buffers");
        use w::BufferUsages as U;
        let init = |contents: &[u8], usage| {
            device.create_buffer_init(&w::util::BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        let hud = {
            let mut all = vec![0; hud::MOST * 4];
            all.extend(hud::FONT);
            init(&all, U::STORAGE | U::COPY_DST)
        };
        // People never change, and come after all that does.
        let smooth = nominal::figure::grain() == nominal::figure::SMOOTH;
        let smooth = smooth || std::env::args().any(|a| a.starts_with("figures"));
        let people = nominal::figure::atlas(smooth);
        let pieces = device.create_buffer(&w::BufferDescriptor {
            label: Some("Fragments"),
            size: (nominal::fracture::BUDGET + nominal::attire::ROOM + people.len()) as u64,
            usage: U::STORAGE | U::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&pieces, (nominal::fracture::BUDGET + nominal::attire::ROOM) as u64, &people);
        let params = init(&[0; ROWS * 16], U::UNIFORM | U::COPY_DST);
        let leaks = init(&[0; LEAK_ROWS * 16], U::UNIFORM | U::COPY_DST);
        let handles = init(&[0; HANDLE_ROWS * 16], U::UNIFORM | U::COPY_DST);
        // Start out zeroed. Hulls arrive as changed bricks.
        let blank = |size: usize| {
            device.create_buffer(&w::BufferDescriptor {
                label: None,
                size: size as u64,
                usage: U::STORAGE | U::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let cells = blank(ROOM * CELLS);
        let counts = blank(BRICKS * 4 * (SHIPS + 3));
        let bits = blank(ROOM * 64);
        let todo = device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: 64 + (width * height * 16) as u64,
            usage: U::STORAGE | U::COPY_DST | U::COPY_SRC,
            mapped_at_creation: false,
        });
        let rest = device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: 64,
            usage: U::INDIRECT | U::COPY_DST,
            mapped_at_creation: false,
        });
        let things = blank((NODE_ROWS + 5 * PIECES) * 16);
        let fleet = blank(FLEET_ROWS * 16);
        let size = (width * height * 4) as u64;
        let hist = device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: size * 2,
            usage: U::STORAGE,
            mapped_at_creation: false,
        });
        let pixels = device.create_buffer(&w::BufferDescriptor {
            label: None,
            size,
            usage: U::STORAGE | U::COPY_SRC,
            mapped_at_creation: false,
        });
        let painter = paint::Painter::new();
        let shapes = init(bytemuck::cast_slice(&painter.shapes()), U::STORAGE);
        let rows: Vec<_> = nominal::style::all().iter().flat_map(nominal::style::Style::rows).collect();
        let paints = init(bytemuck::cast_slice(&rows), U::STORAGE);
        let spray = init(bytemuck::cast_slice(&graffiti::all()), U::STORAGE);
        // What each pixel shows and how far away it is.
        let aux = blank(if styles::styled() { size as usize * 4 } else { 16 });
        let screen = surface.map(|surface| {
            let s = win.as_ref().unwrap().inner_size();
            let mut config = surface
                .get_default_config(&adapter, s.width.max(1), s.height.max(1))
                .unwrap();
            let formats = surface.get_capabilities(&adapter).formats;
            let plain = [PLAIN, w::TextureFormat::Bgra8Unorm];
            if let Some(f) = plain.iter().find(|f| formats.contains(f)) {
                config.format = *f;
            }
            diagnostics::note(&format!("Configuring display {config:?}"));
            surface.configure(&device, &config);
            Screen { surface, config }
        });
        let format = screen.as_ref().map_or(PLAIN, |s| s.config.format);
        let ui = quads::Ui::new(&device, format, styles::styled());
        let heavens = heavens::Heavens::new(&device, format);
        let window = init(&[0; 16], U::UNIFORM | U::COPY_DST);
        let sheet = screen.is_none().then(|| {
            device.create_texture(&w::TextureDescriptor {
                label: Some("Picture"),
                size: w::Extent3d {
                    width: sheet,
                    height: sheet * 9 / 16,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format: PLAIN,
                usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
                view_formats: &[],
            })
        });
        let full = std::env::args().any(|a| a == "--full");
        let compact =
            std::env::args().any(|a| a == "--compact") || (cfg!(target_os = "macos") && !full);
        let entry = |binding, ty| w::BindGroupLayoutEntry {
            binding,
            visibility: w::ShaderStages::COMPUTE,
            ty,
            count: None,
        };
        let buffer = |ty| w::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let (own, read) = (buffer(w::BufferBindingType::Uniform), w::BufferBindingType::Storage { read_only: true });
        let (read, write) = (buffer(read), buffer(w::BufferBindingType::Storage { read_only: false }));
        let sheets = w::BindingType::Texture {
            sample_type: w::TextureSampleType::Float { filterable: true },
            view_dimension: w::TextureViewDimension::D2Array,
            multisampled: false,
        };
        let kinds = [own, read, read, write, read, read, read, own, read, write, sheets];
        let kinds = kinds.into_iter().chain([w::BindingType::Sampler(w::SamplerBindingType::Filtering), write, read, read, write, read, read, read, write, read, write]);
        let entries: Vec<_> = (0..).zip(kinds).map(|(k, ty)| entry(k, ty)).collect();
        let layout = device.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: None,
            entries: &entries,
        });
        let pipes = match make_tracer(&device, &layout, compact).await {
            Ok(p) => p,
            Err(reason) => {
                diagnostics::note(&format!(
                    "Trace pipeline failed: {reason}. Trying alternate pipeline"
                ));
                make_tracer(&device, &layout, !compact)
                    .await
                    .expect("Neither trace pipeline could start")
            }
        };
        let grain = fx::grain();
        let airs = blank(fx::AIR_ROWS * 16 + grain.len() * 4);
        queue.write_buffer(&airs, (fx::AIR_ROWS * 16) as u64, bytemuck::cast_slice(&grain));
        // One more says whether there is anything in it.
        let fogs = blank((width.div_ceil(2) * height.div_ceil(2)) as usize * 32 + 16);
        let streaks = device.create_buffer(&w::BufferDescriptor {
            label: Some("Sparks"),
            size: (fx::QUADS * fx::QUAD_ROWS * 16) as u64,
            usage: U::VERTEX | U::COPY_DST,
            mapped_at_creation: false,
        });
        let kept = blank(size as usize / 4 * KEPT * 16);
        let mut used = buffers(&[&params, &cells, &counts, &hist, &hud, &pieces, &fleet, &handles, &shapes, &aux]);
        used.push(w::BindingResource::TextureView(&ui.sheets));
        used.push(w::BindingResource::Sampler(&ui.even));
        let old = blank(OLD_ROWS * 16);
        let lights = blank(if styles::styled() { size as usize * 4 } else { 32 });
        let empty = init(bytemuck::cast_slice(&[[0u32, 1, 1, 0]; 4]), U::COPY_SRC);
        used.extend(buffers(&[&kept, &bits, &things, &todo, &paints, &spray, &airs, &fogs, &old, &lights]));
        let group = bind(&device, &layout, used);
        let module = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Resolve"),
            source: w::ShaderSource::Wgsl(resolve_source().into()),
        });
        diagnostics::note("Building resolve pipeline");
        let small = [width, height].map(|n| n.div_ceil(4) as usize);
        let halos = blank(small[0] * small[1] * 32);
        // The glow first, and then the picture with it.
        let make = |entry_point: &str, used: &[(u32, &w::Buffer)]| {
            let pipe = device.create_compute_pipeline(&w::ComputePipelineDescriptor {
                label: Some(entry_point),
                layout: None,
                module: &module,
                entry_point: Some(entry_point),
                compilation_options: Default::default(),
                cache: None,
            });
            let entries: Vec<_> = used.iter().map(|(binding, b)| w::BindGroupEntry { binding: *binding, resource: b.as_entire_binding() }).collect();
            let group = device.create_bind_group(&w::BindGroupDescriptor { label: None, layout: &pipe.get_bind_group_layout(0), entries: &entries });
            (pipe, group)
        };
        let resolve = [
            make("shrink", &[(0, &params), (1, &hist), (6, &halos)]),
            make("spread", &[(0, &params), (6, &halos)]),
            make("main", &[(0, &params), (1, &hist), (2, &pixels), (4, &kept), (5, &fogs), (6, &halos)]),
        ];
        let pipe_out = display(&device, format);
        let mut used = buffers(&[&params, &pixels, &leaks, &hud, &window]);
        if styles::styled() {
            used.extend(buffers(&[&aux, &shapes]));
            used.push(w::BindingResource::TextureView(&ui.sheets));
            used.push(w::BindingResource::Sampler(&ui.even));
            used.extend(buffers(&[&handles, &fogs]));
        }
        let display = (bind(&device, &pipe_out.get_bind_group_layout(0), used), pipe_out);
        let display = (display.1, display.0);
        let sparks = sparks(&device, format);
        let used = buffers(&[&params, &window, &kept, &fogs]);
        let sparks = (bind(&device, &sparks.get_bind_group_layout(0), used), sparks);
        let pace = pace::Pace::new(&device, &queue, [width, height], fixed || screen.is_none(), screen.is_some());
        Self {
            pace,
            frame: 0,
            last: [[0.; 4]; ROWS],
            hud,
            pieces,
            screens: vec![],
            device,
            queue,
            resolve,
            pipes,
            group,
            params,
            leaks,
            handles,
            things,
            airs,
            streaks,
            streaked: 0,
            watched: Vec::new(),
            aired: Vec::new(),
            sparks,
            todo,
            rest,
            empty,
            old,
            olds: Vec::new(),
            turn: 0,
            reuse: screen.is_some(),
            parts: Vec::new(),
            thrown: Vec::new(),
            drawn: 0.,
            ticked: 0.,
            start: std::time::Instant::now(),
            cells,
            counts,
            bits,
            store: Store::new(),
            fleet,
            ships: Vec::new(),
            width,
            height,
            screen,
            waited: 0.,
            painter,
            ui,
            heavens,
            glass: Default::default(),
            charted: false,
            display,
            window,
            sheet,
            snapshots: Default::default(),
        }
    }
    /// Until everything asked for is drawn.
    pub(crate) fn wait(&self) {
        self.device.poll(w::Maintain::Wait);
    }
    /// The last picture that was drawn without a window.
    fn read(&self) -> Vec<u8> {
        let from = self.sheet.as_ref().expect("a picture without a window");
        // Rows are padded to a multiple of 256 bytes.
        let row = from.width() * 4;
        let step = row.next_multiple_of(256);
        let buffer = self.device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: (step * from.height()) as u64,
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut e = self.device.create_command_encoder(&Default::default());
        e.copy_texture_to_buffer(
            from.as_image_copy(),
            w::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: w::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(step),
                    rows_per_image: None,
                },
            },
            from.size(),
        );
        self.queue.submit([e.finish()]);
        buffer.slice(..).map_async(w::MapMode::Read, |r| r.unwrap());
        self.device.poll(w::Maintain::Wait);
        let all = buffer.slice(..).get_mapped_range();
        let rows = all.chunks(step as usize);
        rows.flat_map(|r| &r[..row as usize]).copied().collect()
    }
    pub(crate) fn save(&self, path: &str) {
        let size = self.sheet.as_ref().map_or((0, 0), |s| (s.width(), s.height()));
        let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), size.0, size.1);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&self.read())
            .unwrap();
    }
}
// The compact path keeps primary voxel and debris rays and direct sun shadows.
// Remove secondary traversal at source so the Metal compiler need not inline it.
fn tracer_source(compact: bool) -> String {
    // Items stacked in pens are hull cells in the colors of the catalog.
    let items = nominal::modules::catalog().items.iter().enumerate();
    let colors: String = items
        .map(|(k, i)| {
            let [r, g, b] = i.color;
            format!("case {k}u:{{return vec3f({r:?},{g:?},{b:?});}}\n")
        })
        .collect();
    let shader = format!(
        "{}\n{LETTERS}\nfn paint(k:u32)->vec3f{{switch k{{\n{colors}default:{{return vec3f(.8);}}\n}}}}\n",
        (styles::file("trace.wgsl", include_str!("trace.wgsl")) + &styles::file("fog.wgsl", include_str!("fog.wgsl")) + heavens::SOURCE)
            .replace("CLOUD_COUNT", &format!("{}u", fx::CLOUDS))
            .replace("AIR_ROWS", &format!("{}u", fx::AIR_ROWS))
            .replace("GRAIN", &fx::GRAIN.to_string())
            .replace("GUN_ROWS", &(3 * GUNS).to_string())
            .replace("NODE_ROWS", &NODE_ROWS.to_string())
            .replace("HAZE_ROWS", &(2 * HAZE).to_string())
            .replace("TELLY_DOT", &format!("{:?}", nominal::telly::DOT))
            .replace("TELLY_WIDE", &nominal::telly::WIDE.to_string())
            .replace("TELLY_TALL", &nominal::telly::TALL.to_string())
            .replace("TELLY_AT", &format!("vec3f{:?}", nominal::telly::GLASS.to_array()).replace('[', "(").replace(']', ")"))
            .replace("HELMET_OPEN", &format!("{:?}", nominal::figure::OPEN))
            .replace("EYE_LID", &format!("{:?}", nominal::figure::LID))
            .replace("EYE_AT", &format!("vec3f{:?}", nominal::figure::EYE.0.to_array()).replace('[', "(").replace(']', ")"))
            .replace("EYE_SIZE", &format!("vec3f{:?}", nominal::figure::EYE.1.to_array()).replace('[', "(").replace(']', ")"))
            .replace("FOLK_BASE", &format!("{}u", nominal::fracture::BUDGET / 4))
    );
    if styles::styled() {
        return styles::trace(shader, compact);
    }
    let shader = shader + "const SHARP=false;\n";
    if !compact {
        return shader;
    }
    let (start, rest) = shader
        .split_once("// INDIRECT START")
        .expect("lighting marker");
    let (_, end) = rest.split_once("// INDIRECT END").expect("lighting marker");
    let start = start.replace("trace(h.p", "mainHull(h.p");
    format!("{start}return color+base*vec3f(.024,.038,.06)*cam.cfg.y;\n{end}")
}
/// Letters, and the glass of a helmet.
const LETTERS: &str = concat!(include_str!("letters.wgsl"), "\n", include_str!("visor.wgsl"));
fn resolve_source() -> String {
    let text = styles::file("resolve.wgsl", include_str!("resolve.wgsl"));
    match styles::styled() {
        true => styles::resolve(text),
        false => text,
    }
}
/// `srgb` is for screens that take light rather than the color of a pixel.
fn display_source(srgb: bool) -> String {
    let trace = include_str!("trace.wgsl");
    let (view, _) = trace.split_once("const DIM=").expect("the end of View");
    let text = include_str!("display.wgsl").replace("SRGB_TARGET", if srgb { "true" } else { "false" });
    let text = match styles::styled() {
        true => styles::display(text),
        false => text + "fn sharpen(p:vec2f,i:vec2u,rgb:vec3f)->vec3f{return rgb;}\n",
    };
    format!("{view}\n{LETTERS}\n{text}")
}
async fn make_tracer(device: &w::Device, layout: &w::BindGroupLayout, compact: bool) -> Result<Vec<(usize, w::ComputePipeline)>, String> {
    let label = if compact {
        "Compact voxel traversal"
    } else {
        "Full voxel traversal"
    };
    diagnostics::note(label);
    device.push_error_scope(w::ErrorFilter::Internal);
    device.push_error_scope(w::ErrorFilter::Validation);
    let module = device.create_shader_module(w::ShaderModuleDescriptor {
        label: Some(label),
        source: w::ShaderSource::Wgsl(tracer_source(compact).into()),
    });
    let layout = device.create_pipeline_layout(&w::PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: &[layout],
        push_constant_ranges: &[],
    });
    // Each is small enough that everything it works with stays in the registers. In one
    // piece it took twice as long.
    let all: &[(usize, &'static str)] = match styles::styled() {
        true => &[(0, "see_first"), (1, "see_quad"), (2, "see_rest"), (3, "again_rest"), (4, "cast_rest"), (5, "light_rest"), (7, "air_rest"), (6, "fog")],
        false => &[(0, "see"), (5, "light"), (7, "air"), (6, "fog")],
    };
    let make = |&(k, name): &(usize, &'static str)| {
        let pipe = device.create_compute_pipeline(&w::ComputePipelineDescriptor {
            label: Some(name),
            layout: Some(&layout),
            module: &module,
            entry_point: Some(name),
            compilation_options: Default::default(),
            cache: None,
        });
        (k, pipe)
    };
    // The first time each takes seconds, so all at once. After that they are remembered.
    let pipes = std::thread::scope(|s| {
        let all: Vec<_> = all.iter().map(|p| s.spawn(move || make(p))).collect();
        all.into_iter().map(|t| t.join().expect("a pass")).collect()
    });
    let validation = device.pop_error_scope().await;
    let internal = device.pop_error_scope().await;
    if let Some(e) = validation.or(internal) {
        return Err(e.to_string());
    }
    Ok(pipes)
}
fn buffers<'a>(all: &[&'a w::Buffer]) -> Vec<w::BindingResource<'a>> {
    all.iter().map(|b| b.as_entire_binding()).collect()
}
/// Everything that a shader uses, in order.
fn bind(device: &w::Device, layout: &w::BindGroupLayout, all: Vec<w::BindingResource>) -> w::BindGroup {
    let entries: Vec<_> = (0..)
        .zip(all)
        .map(|(binding, resource)| w::BindGroupEntry { binding, resource })
        .collect();
    device.create_bind_group(&w::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}
impl Gpu {
    pub(crate) fn resize(&mut self, w: u32, h: u32) {
        if let Some(s) = self.screen.as_mut() {
            s.config.width = w.max(1);
            s.config.height = h.max(1);
            s.surface.configure(&self.device, &s.config);
        }
    }
    /// Where the picture goes in the window: a corner and its size, 16 by 9.
    fn frame(&self) -> [f32; 4] {
        let (w, h) = match (&self.screen, &self.sheet) {
            (Some(s), _) => (s.config.width, s.config.height),
            (_, Some(s)) => (s.width(), s.height()),
            _ => (self.width, self.height),
        };
        let (w, h) = (w as f32, h as f32);
        let wide = self.width as f32 / self.height as f32;
        let (a, b) = (w.min(h * wide), h.min(w / wide));
        [((w - a) * 0.5).max(0.), ((h - b) * 0.5).max(0.), a, b]
    }
    /// The last pass, onto the window or its stand-in.
    fn show(&self, enc: &mut w::CommandEncoder, view: &w::TextureView, bare: bool) {
        let mut p = enc.begin_render_pass(&w::RenderPassDescriptor {
            color_attachments: &[Some(w::RenderPassColorAttachment {
                view,
                resolve_target: None,
                ops: w::Operations {
                    load: w::LoadOp::Clear(w::Color::BLACK),
                    store: w::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        let [x, y, w, h] = self.frame();
        p.set_viewport(x, y, w, h, 0., 1.);
        if self.charted {
            self.heavens.draw(&mut p, 0, true);
            if !bare {
                self.ui.over(&mut p);
            }
            return;
        }
        p.set_pipeline(&self.display.0);
        p.set_bind_group(0, &self.display.1, &[]);
        p.draw(0..3, 0..1);
        if self.streaked > 0 {
            p.set_pipeline(&self.sparks.1);
            p.set_bind_group(0, &self.sparks.0, &[]);
            p.set_vertex_buffer(0, self.streaks.slice(..));
            p.draw(0..4, 0..self.streaked);
            // Once more for each screen with a camera.
            for k in &self.watched {
                p.draw(4 * k + 4..4 * k + 8, 0..self.streaked);
            }
        }
        if !bare {
            self.ui.over(&mut p);
        }
    }
    /// Draw this frame once more for a file, if somebody asked for that. Black bars
    /// beside the picture are left out.
    fn snapshot(&mut self, enc: &mut w::CommandEncoder) -> Option<(snapshot::Shot, snapshot::Crop)> {
        let bare = self.snapshots.wanted()?;
        let (format, size) = match (&self.screen, &self.sheet) {
            (Some(s), _) => (s.config.format, [s.config.width, s.config.height]),
            (_, Some(s)) => (s.format(), [s.width(), s.height()]),
            _ => return None,
        };
        let shot = snapshot::Shot::new(&self.device, format, size);
        self.show(enc, &shot.texture.create_view(&Default::default()), bare);
        shot.copy(enc);
        let [x, y, wide, tall] = self.frame();
        let at = [x.ceil() as u32, y.ceil() as u32];
        let end = [(x + wide).floor() as u32, (y + tall).floor() as u32];
        let size = [0, 1].map(|k| end[k].min(size[k]).saturating_sub(at[k]).max(1));
        Some((shot, snapshot::Crop { at, size }))
    }
}
/// Whether the passes of again.wgsl run for this picture.
fn styled_and_working(gpu: &Gpu) -> bool {
    styles::styled() && gpu.frame < 512 && !gpu.charted
}
pub(crate) fn draw(mut game: ResMut<Game>, mut gpu: ResMut<Gpu>) {
    // A picture for a file has to be of the finished ship.
    game.show_yard(gpu.screen.is_none());
    let moving = gpu.frame <= 1;
    let wide = gpu.frame()[2];
    gpu.pace.step(moving, wide as u32);
    let [width, height] = gpu.pace.size;
    game.look_back();
    let still = gpu.screen.is_none();
    let time = match still {
        true => 0.4,
        false => gpu.start.elapsed().as_secs_f32(),
    };
    // Whoever sits at the sensor station looks at space from there.
    // Without glass the page is all over the window, so that goes when they look around.
    let about = game.sim.glancing();
    let seated = game.yard.is_none() && chart::open(&game.sim) && (styles::styled() || !about);
    {
        let Game { nav, sim, .. } = &mut *game;
        nav.step(sim, (!still).then_some(time - gpu.drawn));
    }
    let glassy = styles::styled();
    game.scope = game.nav.scope(&game.sim).filter(|_| seated && glassy);
    {
        // The world stands still behind a card or in the yard.
        let jets = game.jets();
        let Game { fx, sim, streaks, yard, .. } = &mut *game;
        fx.step(sim, still);
        let rows = fx.rows(sim, &jets, (gpu.pace.coarse * 20.).round() / 20.);
        *streaks = rows.quads;
        if yard.is_some() {
            streaks.clear();
        }
        if gpu.aired != rows.air {
            // Clouds are laid over the picture, but lights are part of it.
            let lit = 1 + 2 * fx::LIGHTS;
            if gpu.aired.is_empty() || gpu.aired[0][1] != rows.air[0][1] || gpu.aired[1..lit] != rows.air[1..lit] {
                gpu.frame = 0;
            }
            gpu.queue.write_buffer(&gpu.airs, 0, bytemuck::cast_slice(&rows.air));
            gpu.aired = rows.air;
        }
    }
    let (mut params, parts) = game.params(width, height);
    if params != gpu.last || parts != gpu.parts {
        gpu.frame = 0;
        gpu.last = params;
    }
    let Game { shower, sim, .. } = &mut *game;
    shower.step(sim, still);
    let light = game.visor_light(time);
    let mut leaks = game.leak_params(time);
    leaks[0][2] = light;
    gpu.queue
        .write_buffer(&gpu.leaks, 0, bytemuck::cast_slice(&leaks));
    // Without a screen nothing is seen to move.
    let ticked = std::mem::replace(&mut gpu.ticked, game.sim.timer);
    // Nobody walks on while the game is paused. With a friend it goes on behind the card.
    let stopped = (game.sim.paused || game.sim.help) && ticked == game.sim.timer;
    let dt = gpu.screen.is_some().then_some(if stopped { 0. } else { time - gpu.drawn });
    gpu.drawn = time;
    let handles = game.handles(dt);
    if gpu.thrown != handles {
        gpu.frame = 0;
        gpu.queue
            .write_buffer(&gpu.handles, 0, bytemuck::cast_slice(&handles));
        gpu.thrown = handles;
    }
    let mut hud = hud::draw(&game.sim, game.overlay && (!seated || about), game.yard.as_ref(), &game.notes);
    if game.yard.is_none() {
        hud.voices(&game.voices);
    }
    if let Some((does, done)) = &game.held {
        hud.hold(&game.sim, does, *done);
    }
    let words = hud.words();
    let hidden = words[256..5856].iter().any(|c| c / 256 == 7);
    let watched = (0..8).filter(|k| {
        let row = &params[MONITORS + 5 * k..];
        (1.5..8.).contains(&row[0][3]) && row[3][3] > 0.
    });
    gpu.watched = watched.map(|k| k as u32).collect();
    gpu.streaked = if hidden { 0 } else { (game.streaks.len() / fx::QUAD_ROWS) as u32 };
    gpu.queue.write_buffer(&gpu.streaks, 0, bytemuck::cast_slice(&game.streaks));
    if gpu.screens != words[5856..] {
        gpu.frame = 0;
        gpu.screens = words[5856..].to_vec();
    }
    let [_, _, wide, tall] = gpu.frame();
    gpu.queue
        .write_buffer(&gpu.window, 0, bytemuck::cast_slice(&[wide, tall, 0., 0.]));
    gpu.painter.tidy();
    let charts = game.sim.ship.pods.iter().any(|p| p.mount.nav.is_some());
    let mut pages = match styles::styled() {
        true => gpu.painter.consoles(words, hud.graph.as_ref(), &hud.deals, charts),
        false => Vec::new(),
    };
    let mut scenes = Vec::new();
    if styles::styled() && game.yard.is_none() {
        let Gpu { glass, painter, .. } = &mut *gpu;
        for (k, c, scene) in glass.fresh(painter, &game.sim, charts && !seated) {
            let show = scenes.len() + 2;
            if show < heavens::SHOWS {
                pages.push(quads::Page { k, quads: c.quads, scene: Some(show) });
                scenes.push((show, scene, [c.w, c.h]));
                // Everybody sees it by the light of the last one.
                gpu.frame = 0;
            }
        }
    }
    gpu.charted = seated && !glassy;
    let visor = if seated {
        let Game { nav, sim, scope, overlay, .. } = &mut *game;
        // The page is on the glass in front of them. A look without such glass has it all
        // over the window.
        let (size, u) = match glassy {
            true => ([styles::PAGE_W as f32, styles::PAGE_H as f32], styles::PAGE_H as f32 / 760.),
            false => ([wide, tall], tall / 900.),
        };
        let (c, scene) = gpu.painter.station(sim, Some(nav), sim.nav.page, size, u, time);
        let show = glassy as usize;
        if scope.is_none() {
            scenes.push((show, scene, size));
        }
        if glassy {
            // It is laid over the picture each time, so nothing has to be traced again.
            pages.push(quads::Page { k: 4, quads: c.quads, scene: scope.is_none().then_some(show) });
            match about {
                true => gpu.painter.visor([wide, tall], &hud, sim, false, *overlay, dt),
                false => quads::Canvas::new(wide, tall),
            }
        } else {
            c
        }
    } else {
        gpu.painter.visor([wide, tall], &hud, &game.sim, game.yard.is_some(), game.overlay, dt)
    };
    if !game.sim.hull.dirty.is_empty() {
        gpu.heavens.touch();
    }
    {
        let gpu = &mut *gpu;
        for (k, scene, size) in &scenes {
            gpu.heavens.prepare(&gpu.device, &gpu.queue, *k, scene, *size, &game.sim.hull);
        }
    }
    if let Some((at, cells)) = nominal::attire::fresh() {
        gpu.queue.write_buffer(&gpu.pieces, (nominal::fracture::BUDGET + at) as u64, &cells);
    }
    if game.sim.debris.dirty {
        gpu.queue
            .write_buffer(&gpu.pieces, 0, &game.sim.debris.packed);
        game.sim.debris.dirty = false;
        game.sim.debris.touched.clear();
        gpu.frame = 0;
    }
    for (from, to) in std::mem::take(&mut game.sim.debris.touched) {
        let packed = &game.sim.debris.packed;
        let (from, to) = (from / 4 * 4, to.next_multiple_of(4).min(packed.len()));
        gpu.queue
            .write_buffer(&gpu.pieces, from as u64, &packed[from..to]);
        gpu.frame = 0;
    }
    gpu.queue
        .write_buffer(&gpu.hud, 0, bytemuck::cast_slice(words));
    let lab = &mut *game;
    let gpu = &mut *gpu;
    let s = &mut lab.sim;
    let others = s.other.iter_mut().chain(&mut s.more);
    let mut works = s.design.as_ref().and_then(nominal::works::of);
    let others = others.map(|o| {
        works = works.take().or_else(|| o.design.as_ref().and_then(nominal::works::of));
        (o.slot, &mut o.hull)
    });
    let mut hulls: Vec<_> = std::iter::once((s.slot, &mut s.hull)).chain(others).collect();
    // First make room.
    let ring = works.as_ref().and_then(|w| w.ring.as_ref());
    let hole = works.as_ref().and_then(|w| w.hole);
    for slot in 0..SHIPS + 3 {
        let id = match slot {
            SHIPS => works.as_ref().map(|w| w.still.id),
            _ if slot == SHIPS + 1 => ring.map(|w| w.id),
            _ if slot > SHIPS => hole.map(|w| w.id),
            _ => hulls.iter().find(|h| h.0 == slot).map(|h| h.1.id),
        };
        if gpu.store.slots[slot].id != id {
            gpu.store.clear(slot);
        }
    }
    let all = hulls.iter().map(|(slot, hull)| (*slot, &**hull)).chain(works.as_ref().map(|w| (SHIPS, &w.still))).chain(ring.map(|w| (SHIPS + 1, w))).chain(hole.map(|w| (SHIPS + 2, w)));
    for (slot, hull) in all {
        if !gpu.store.wants(slot, hull) {
            continue;
        }
        let (runs, table) = gpu.store.take(slot, hull);
        for (at, bytes) in runs {
            // Light goes through windows.
            let solid = bytes.chunks(32).map(|row| {
                (0..).zip(row).fold(0u32, |all, (k, m)| all | (((*m != 0 && *m != nominal::hatch::GLASS) as u32) << k))
            });
            let solid: Vec<u32> = solid.collect();
            gpu.queue
                .write_buffer(&gpu.bits, (at * 64) as u64, bytemuck::cast_slice(&solid));
            gpu.queue
                .write_buffer(&gpu.cells, (at * CELLS) as u64, &bytes);
        }
        if let Some((from, to)) = table {
            let start = ((slot * BRICKS + from) * 4) as u64;
            let rows = &gpu.store.slots[slot].table[from..to];
            gpu.queue
                .write_buffer(&gpu.counts, start, bytemuck::cast_slice(rows));
        }
        gpu.frame = 0;
    }
    for (_, hull) in &mut hulls {
        hull.dirty.clear();
    }
    let boxes: Vec<_> = gpu.store.slots.iter().map(|s| s.bounds).collect();
    let ships = lab.fleet(&boxes);
    if gpu.ships != ships {
        gpu.frame = 0;
        gpu.queue
            .write_buffer(&gpu.fleet, 0, bytemuck::cast_slice(&ships));
        gpu.ships = ships;
    }
    // All that moves, in boxes. What a ray never meets takes no time.
    let n = |x: u32| f32::from_bits(x) as usize;
    let count = params[GUNS_AT][1] as usize;
    let leaves = tree::guns(&gpu.ships[REST * SHIP_ROWS..], count)
        .chain(tree::items(&params[ITEMS_AT..], params[ITEMS_AT - 1][1] as usize))
        .chain(tree::pieces(&parts))
        .chain(tree::people(&gpu.thrown[FOLK_AT..], FOLK_ROWS, n(gpu.thrown[0][1])))
        .chain(tree::handles(&gpu.thrown[1..FOLK_AT], n(gpu.thrown[0][0])));
    let nodes = tree::grow(leaves.collect(), NODE_ROWS / 4);
    params[GUNS_AT][1] = (nodes.len() / 2) as f32;
    gpu.queue.write_buffer(&gpu.things, 0, bytemuck::cast_slice(&nodes));
    gpu.queue
        .write_buffer(&gpu.things, NODE_ROWS as u64 * 16, bytemuck::cast_slice(&parts));
    gpu.parts = parts;
    params[FRAME][2] = gpu.frame as f32;
    // Haze, lines, sights, and what is shown before it is put down. See is_airy().
    let haze = gpu.ships.get(REST * SHIP_ROWS + 3 * GUNS).is_some_and(|h| h[3] > 0.);
    let sight = params[SIGHT][0] > 0. || params[SIGHT][2] > 0.;
    let lines = params[EFFECTS][0] > 0. || params[GUNS_AT][2] != 0. || params[GUNS_AT][3] > 0.;
    params[EFFECTS][1] = (haze || sight || lines || !styles::styled()) as u8 as f32;
    gpu.queue
        .write_buffer(&gpu.params, 0, bytemuck::cast_slice(&params));
    if styled_and_working(gpu) {
        // Where all that was in the last picture, in the order that ships have now.
        let mut now = vec![[0.; 4]; OLD_ROWS];
        now[1..5].copy_from_slice(&params[..4]);
        // Works are around the ship of the eye or another, and turn by the same clock.
        now[1][3] = (0..REST.min(params[FLEET][0] as usize)).map(|k| gpu.ships[k * SHIP_ROWS + 5][3]).fold(params[FLEET][3], f32::max);
        now[5] = params[BODIES + 1];
        now[6..9].copy_from_slice(&params[5..8]);
        now[9] = [width as f32, height as f32, params[FLEET][1], gpu.frame as f32];
        for k in 0..REST.min(params[FLEET][0] as usize) {
            now[10 + 2 * k] = gpu.ships[k * SHIP_ROWS];
            // Slots are counted from 1 here, so that 0 is none.
            now[10 + 2 * k][3] += 1.;
            now[11 + 2 * k] = gpu.ships[k * SHIP_ROWS + 1];
        }
        let last = std::mem::replace(&mut gpu.olds, now.clone());
        let mut rows = last.clone();
        // Another ship has other places.
        let there = gpu.reuse && !last.is_empty() && last[9][2] == now[9][2];
        rows.resize(OLD_ROWS, [0.; 4]);
        for k in 0..REST {
            let slot = now[10 + 2 * k][3];
            let was = (0..REST).find(|j| there && slot > 0. && last[10 + 2 * j][3] == slot);
            let was = was.map(|j| [last[10 + 2 * j], last[11 + 2 * j]]);
            [rows[10 + 2 * k], rows[11 + 2 * k]] = was.unwrap_or_default();
        }
        gpu.turn = gpu.turn.wrapping_add(1);
        // In another order each round, or what sways along with the turns would never have one.
        let due = (gpu.turn ^ ((gpu.turn / TURNS).wrapping_mul(0x9e37_79b1) >> 13)) % TURNS;
        rows[0] = [there as u8 as f32, (gpu.turn % 2) as f32, due as f32, 0.];
        gpu.queue.write_buffer(&gpu.old, 0, bytemuck::cast_slice(&rows));
    }
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        // Consoles come first, since they are seen in the world.
        gpu.ui
            .prepare(&gpu.device, &gpu.queue, &mut enc, gpu.painter.sheet(), &pages, &gpu.heavens, &visor);
    }
    let styled = styles::styled();
    let run = |enc: &mut w::CommandEncoder, k: usize, pipe, group| {
        let mut p = enc.begin_compute_pass(&w::ComputePassDescriptor {
            label: Some(pace::PASSES[k]),
            timestamp_writes: gpu.pace.marks(k),
        });
        p.set_pipeline(pipe);
        p.set_bind_group(0, group, &[]);
        match k {
            // One pixel in four, and later those on a list.
            0 | 1 if styled => p.dispatch_workgroups(width.div_ceil(16), height.div_ceil(16), 1),
            2 | 3 if styled => p.dispatch_workgroups_indirect(&gpu.rest, 0),
            4 if styled => p.dispatch_workgroups_indirect(&gpu.rest, 48),
            5 if styled => p.dispatch_workgroups_indirect(&gpu.rest, 16),
            7 if styled => p.dispatch_workgroups_indirect(&gpu.rest, 32),
            // One in four as well, but larger.
            6 => p.dispatch_workgroups(width.div_ceil(16), height.div_ceil(16), 1),
            _ => p.dispatch_workgroups(width.div_ceil(8), height.div_ceil(8), 1),
        }
    };
    let working = gpu.frame < 512 && !gpu.charted;
    if working {
        for (k, pipe) in &gpu.pipes {
            match k {
                1 => enc.copy_buffer_to_buffer(&gpu.empty, 0, &gpu.todo, 0, 64),
                2 | 4 | 7 => enc.copy_buffer_to_buffer(&gpu.todo, 0, &gpu.rest, 0, 64),
                _ => {}
            }
            run(&mut enc, *k, pipe, &gpu.group);
        }
        gpu.frame += 1;
    } else if let Some((k, pipe)) = gpu.pipes.iter().find(|p| p.0 == 6 && !gpu.charted) {
        // Smoke moves on over a picture that is done.
        run(&mut enc, *k, pipe, &gpu.group);
    }
    if !gpu.charted {
        let mut p = enc.begin_compute_pass(&w::ComputePassDescriptor {
            label: Some("finish"),
            timestamp_writes: gpu.pace.marks(8),
        });
        for ((pipe, group), cell) in gpu.resolve.iter().zip([32, 32, 8]) {
            p.set_pipeline(pipe);
            p.set_bind_group(0, group, &[]);
            p.dispatch_workgroups(width.div_ceil(cell), height.div_ceil(cell), 1);
        }
    }
    let read = if working { gpu.pace.collect(&mut enc) } else { None };
    let mut present = None;
    if let Some(s) = &gpu.screen {
        let asked = std::time::Instant::now();
        let frame = s.surface.get_current_texture();
        gpu.waited = asked.elapsed().as_secs_f32() * 1e3;
        if let Ok(frame) = frame {
            let view = frame.texture.create_view(&Default::default());
            gpu.show(&mut enc, &view, false);
            present = Some(frame)
        } else {
            s.surface.configure(&gpu.device, &s.config)
        }
    } else if let Some(s) = &gpu.sheet {
        gpu.show(&mut enc, &s.create_view(&Default::default()), false);
    }
    let shot = gpu.snapshot(&mut enc);
    gpu.queue.submit([enc.finish()]);
    if let Some(k) = read {
        gpu.pace.sent(k);
        gpu.device.poll(w::Maintain::Poll);
    }
    if let Some(f) = present {
        f.present()
    }
    if let Some((shot, crop)) = shot {
        gpu.snapshots.save(shot, crop);
    }
    if gpu.snapshots.busy() {
        gpu.device.poll(w::Maintain::Poll);
    }
    match gpu.snapshots.finished() {
        Some(Ok(path)) => {
            diagnostics::note(&format!("Saved a picture to {}", path.display()));
            lab.sim.notify("PICTURE SAVED   /   PICTURES, NOMINAL");
        }
        Some(Err(why)) => {
            diagnostics::note(&format!("Could not save a picture: {why}"));
            lab.sim.notify("COULD NOT SAVE THE PICTURE");
        }
        None => {}
    }
}
/// See sparks.wgsl.
fn sparks_source(srgb: bool) -> String {
    let (view, _) = include_str!("trace.wgsl").split_once("const DIM=").expect("the end of View");
    let text = styles::file("sparks.wgsl", include_str!("sparks.wgsl"));
    format!("{view}\n{}\n{}", include_str!("visor.wgsl"), text.replace("SRGB_TARGET", if srgb { "true" } else { "false" }))
}
fn sparks(device: &w::Device, format: w::TextureFormat) -> w::RenderPipeline {
    let module = device.create_shader_module(w::ShaderModuleDescriptor {
        label: Some("Sparks"),
        source: w::ShaderSource::Wgsl(sparks_source(format.is_srgb()).into()),
    });
    // Light adds up, but never beyond white.
    let blend = w::BlendComponent { src_factor: w::BlendFactor::One, dst_factor: w::BlendFactor::OneMinusSrc, operation: w::BlendOperation::Add };
    device.create_render_pipeline(&w::RenderPipelineDescriptor {
        label: Some("Sparks"),
        layout: None,
        vertex: w::VertexState {
            module: &module,
            entry_point: Some("vs"),
            buffers: &[w::VertexBufferLayout {
                array_stride: (fx::QUAD_ROWS * 16) as u64,
                step_mode: w::VertexStepMode::Instance,
                attributes: &w::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
            }],
            compilation_options: Default::default(),
        },
        fragment: Some(w::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            targets: &[Some(w::ColorTargetState { format, blend: Some(w::BlendState { color: blend, alpha: blend }), write_mask: w::ColorWrites::COLOR })],
            compilation_options: Default::default(),
        }),
        primitive: w::PrimitiveState { topology: w::PrimitiveTopology::TriangleStrip, ..Default::default() },
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}
fn display(device: &w::Device, format: w::TextureFormat) -> w::RenderPipeline {
    let source = display_source(format.is_srgb());
    let module = device.create_shader_module(w::ShaderModuleDescriptor {
        label: None,
        source: w::ShaderSource::Wgsl(source.into()),
    });
    device.create_render_pipeline(&w::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: w::VertexState {
            module: &module,
            entry_point: Some("vs"),
            buffers: &[],
            compilation_options: Default::default(),
        },
        fragment: Some(w::FragmentState {
            module: &module,
            entry_point: Some("fs"),
            targets: &[Some(format.into())],
            compilation_options: Default::default(),
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview: None,
        cache: None,
    })
}

/// The look is the same for the whole program, so tests that need one take turns.
#[cfg(test)]
static LOOK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
#[ignore = "requires compute-capable adapter"]
fn gameplay_render() {
    let _turn = LOOK.lock().unwrap_or_else(|e| e.into_inner());
    use nominal::flight::Input;
    let mut app = setup(None, Some(320), 320, Sim::default());
    let gpu = app.world().resource::<Gpu>();
    for format in [
        w::TextureFormat::Bgra8UnormSrgb,
        w::TextureFormat::Rgba8Unorm,
    ] {
        let _ = display(&gpu.device, format);
    }
    fn capture(app: &mut App) -> Vec<u8> {
        app.update();
        app.world().resource::<Gpu>().read()
    }
    let edit = |app: &mut App, f: fn(&mut Sim)| {
        let mut game = app.world_mut().resource_mut::<Game>();
        game.overlay = false;
        f(&mut game.sim)
    };
    edit(&mut app, |s| s.pos = Vec3::new(96., 65., 192.));
    let closed = capture(&mut app);
    edit(&mut app, |s| s.hull.breach());
    let open = capture(&mut app);
    let lit = open
        .chunks_exact(4)
        .zip(closed.chunks_exact(4))
        .enumerate()
        .filter(|(i, (a, b))| *i / 320 > 105 && a[0] > 215 && b[0] < 160)
        .count();
    assert!(
        lit > 30,
        "expected sunlight through the hull, got {lit} more bright pixels"
    );
    edit(&mut app, |s| s.hull.undo());
    assert!(capture(&mut app) == closed);
    edit(&mut app, |s| {
        s.pos = Vec3::new(104., 64., 150.);
        s.head = glam::Quat::from_rotation_y(1.57);
        s.use_station();
    });
    let bright = capture(&mut app);
    edit(&mut app, |s| s.toggle(2));
    let dark = capture(&mut app);
    assert!(
        bright.iter().map(|x| *x as i64).sum::<i64>() > dark.iter().map(|x| *x as i64).sum::<i64>()
    );
    edit(&mut app, |s| {
        s.head = glam::Quat::IDENTITY;
        s.pos = Vec3::new(96., 66., 54.);
        s.mode = Mode::Console(Role::Bridge);
    });
    let before = capture(&mut app);
    edit(&mut app, |s| {
        for _ in 0..300 {
            s.step(Input {
                axes: Vec3::NEG_Z,
                ..Default::default()
            });
        }
    });
    let after = capture(&mut app);
    assert!(before != after);
}
#[cfg(test)]
mod tests {
    /// The main look is put together from pieces of two shaders. They have to
    /// go on fitting when one of them changes.
    #[test]
    fn shaders_are_sound() {
        use super::w::naga::{
            front::wgsl::parse_str,
            valid::{Capabilities, ValidationFlags, Validator},
        };
        let _turn = super::LOOK.lock().unwrap_or_else(|e| e.into_inner());
        for look in ["classic", "main"] {
            assert!(nominal::dress::choose(look));
            let mut all = vec![super::tracer_source(true), super::tracer_source(false)];
            all.push(super::resolve_source());
            all.extend([false, true].map(super::display_source));
            all.extend([false, true].map(crate::quads::source));
            all.extend([false, true].map(crate::heavens::source));
            all.extend([false, true].map(super::sparks_source));
            for text in all {
                let module = parse_str(&text).unwrap_or_else(|e| panic!("{look}: {}", e.emit_to_string(&text)));
                let mut check = Validator::new(ValidationFlags::all(), Capabilities::all());
                if let Err(e) = check.validate(&module) {
                    panic!("{look}: {}", e.emit_to_string(&text));
                }
            }
        }
    }
}
