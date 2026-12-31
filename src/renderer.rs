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
    resolve: w::ComputePipeline,
    resolve_group: w::BindGroup,
    pipe: w::ComputePipeline,
    group: w::BindGroup,
    params: w::Buffer,
    leaks: w::Buffer,
    handles: w::Buffer,
    /// Those last drawn, and when.
    thrown: Vec<[u32; 4]>,
    drawn: f32,
    start: std::time::Instant,
    /// Bricks of all ships, and where in there each brick of each ship is.
    cells: w::Buffer,
    counts: w::Buffer,
    store: Store,
    /// The other ships and all guns, and what was last sent.
    fleet: w::Buffer,
    ships: Vec<[f32; 4]>,
    width: u32,
    height: u32,
    screen: Option<Screen>,
    /// Milliseconds that the last picture waited for the screen.
    pub(crate) waited: f32,
    /// What goes over the world, in pixels of the window.
    painter: paint::Painter,
    ui: quads::Ui,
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
/// Which brick of which ship is where on the GPU. The empty ones are not there at all.
struct Store {
    /// Places that are free, the first ones last.
    free: Vec<u32>,
    slots: Vec<Slot>,
}
struct Slot {
    /// The hull that is there now. See Volume.
    id: Option<u32>,
    /// For each brick 0, or its place counted from 1.
    table: Vec<u32>,
    /// The box in cells that all of its bricks are in.
    bounds: (Vec3, Vec3),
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
            slots: (0..SHIPS).map(|_| slot()).collect(),
        }
    }
    fn clear(&mut self, slot: usize) {
        let s = &mut self.slots[slot];
        s.id = None;
        s.bounds = (Vec3::ZERO, Vec3::ZERO);
        self.free.extend(s.table.iter().filter(|p| **p > 0).map(|p| p - 1));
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
        let mut sent = Vec::with_capacity(bricks.len());
        for b in bricks {
            let was = s.table[b];
            if hull.counts[b] == 0 {
                self.free.extend((was > 0).then(|| was - 1));
                s.table[b] = 0;
            } else {
                if was == 0 {
                    // What there is no room for is not seen.
                    let Some(at) = self.free.pop() else { continue };
                    s.table[b] = at + 1;
                    let at = Vec3::new((b % 56) as f32, (b / 56 % 56) as f32, (b / 3136) as f32);
                    let (lo, hi) = (at * 8., at * 8. + 8.);
                    s.bounds = match s.bounds.0 == s.bounds.1 {
                        true => (lo, hi),
                        false => (s.bounds.0.min(lo), s.bounds.1.max(hi)),
                    };
                }
                sent.push((s.table[b] as usize - 1, b));
            }
            if s.table[b] != was {
                let (from, to) = table.unwrap_or((b, b + 1));
                table = Some((from.min(b), to.max(b + 1)));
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
    pub(crate) async fn new(win: Option<Arc<Window>>, width: u32, height: u32, sheet: u32) -> Self {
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
        let info = adapter.get_info();
        diagnostics::note(&format!(
            "Adapter {} / {:?}, {} x {}",
            info.name, info.backend, width, height
        ));
        let (device, queue) = adapter
            .request_device(
                &w::DeviceDescriptor {
                    required_limits: w::Limits {
                        max_storage_buffers_per_shader_stage: if styles::styled() { 8 } else { 6 },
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
            size: (nominal::fracture::BUDGET + people.len()) as u64,
            usage: U::STORAGE | U::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&pieces, nominal::fracture::BUDGET as u64, &people);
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
        let counts = blank(BRICKS * 4 * SHIPS);
        let fleet = blank(FLEET_ROWS * 16);
        let size = (width * height * 4) as u64;
        let hist = device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: size * 4,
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
        let pipe = match make_tracer(&device, compact).await {
            Ok(p) => p,
            Err(reason) => {
                diagnostics::note(&format!(
                    "Trace pipeline failed: {reason}. Trying alternate pipeline"
                ));
                make_tracer(&device, !compact)
                    .await
                    .expect("Neither trace pipeline could start")
            }
        };
        let layout = pipe.get_bind_group_layout(0);
        let mut used = buffers(&[&params, &cells, &counts, &hist, &hud, &pieces, &fleet, &handles]);
        if styles::styled() {
            used.extend(buffers(&[&shapes, &aux]));
            used.push(w::BindingResource::TextureView(&ui.sheets));
            used.push(w::BindingResource::Sampler(&ui.even));
        }
        let group = bind(&device, &layout, used);
        let module = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Resolve"),
            source: w::ShaderSource::Wgsl(resolve_source().into()),
        });
        diagnostics::note("Building resolve pipeline");
        let resolve = device.create_compute_pipeline(&w::ComputePipelineDescriptor {
            label: None,
            layout: None,
            module: &module,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });
        let layout = resolve.get_bind_group_layout(0);
        let mut used = vec![&params, &hist, &pixels];
        if styles::styled() {
            used.push(&aux);
        }
        let resolve_group = bind(&device, &layout, buffers(&used));
        let pipe_out = display(&device, format);
        let mut used = buffers(&[&params, &pixels, &leaks, &hud, &window]);
        if styles::styled() {
            used.extend(buffers(&[&aux, &shapes]));
            used.push(w::BindingResource::TextureView(&ui.sheets));
            used.push(w::BindingResource::Sampler(&ui.even));
            used.extend(buffers(&[&handles]));
        }
        let display = (bind(&device, &pipe_out.get_bind_group_layout(0), used), pipe_out);
        let display = (display.1, display.0);
        Self {
            frame: 0,
            last: [[0.; 4]; ROWS],
            hud,
            pieces,
            screens: vec![],
            device,
            queue,
            resolve,
            resolve_group,
            pipe,
            group,
            params,
            leaks,
            handles,
            thrown: Vec::new(),
            drawn: 0.,
            start: std::time::Instant::now(),
            cells,
            counts,
            store: Store::new(),
            fleet,
            ships: Vec::new(),
            width,
            height,
            screen,
            waited: 0.,
            painter,
            ui,
            display,
            window,
            sheet,
            snapshots: Default::default(),
        }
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
        include_str!("trace.wgsl")
            .replace("GUN_ROWS", &(3 * GUNS).to_string())
            .replace("JET_ROWS", &(3 * JETS).to_string())
            .replace("HAZE_ROWS", &(2 * HAZE).to_string())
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
    let text = include_str!("resolve.wgsl").to_owned();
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
async fn make_tracer(device: &w::Device, compact: bool) -> Result<w::ComputePipeline, String> {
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
    let pipe = device.create_compute_pipeline(&w::ComputePipelineDescriptor {
        label: Some(label),
        layout: None,
        module: &module,
        entry_point: Some("main"),
        compilation_options: Default::default(),
        cache: None,
    });
    let validation = device.pop_error_scope().await;
    let internal = device.pop_error_scope().await;
    if let Some(e) = validation.or(internal) {
        return Err(e.to_string());
    }
    Ok(pipe)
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
        p.set_pipeline(&self.display.0);
        p.set_bind_group(0, &self.display.1, &[]);
        p.draw(0..3, 0..1);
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
pub(crate) fn draw(mut game: ResMut<Game>, mut gpu: ResMut<Gpu>) {
    // A picture for a file has to be of the finished ship.
    game.show_yard(gpu.screen.is_none());
    let mut params = game.params(gpu.width, gpu.height);
    if params != gpu.last {
        gpu.frame = 0;
        gpu.last = params;
    }
    // Captures hold the animation still, so they come out the same each time.
    let time = match gpu.screen {
        Some(_) => gpu.start.elapsed().as_secs_f32(),
        None => 0.4,
    };
    let still = gpu.screen.is_none();
    let Game { shower, sim, .. } = &mut *game;
    shower.step(sim, still);
    let light = game.visor_light(time);
    let mut leaks = game.leak_params(time);
    leaks[0][2] = light;
    gpu.queue
        .write_buffer(&gpu.leaks, 0, bytemuck::cast_slice(&leaks));
    // Without a screen nothing is seen to move.
    let dt = gpu.screen.is_some().then_some(time - gpu.drawn);
    gpu.drawn = time;
    let handles = game.handles(dt);
    if gpu.thrown != handles {
        gpu.frame = 0;
        gpu.queue
            .write_buffer(&gpu.handles, 0, bytemuck::cast_slice(&handles));
        gpu.thrown = handles;
    }
    let mut hud = hud::draw(&game.sim, game.overlay, game.yard.as_ref(), &game.notes);
    if let Some((does, done)) = &game.held {
        hud.hold(&game.sim, does, *done);
    }
    let words = hud.words();
    if gpu.screens != words[5856..] {
        gpu.frame = 0;
        gpu.screens = words[5856..].to_vec();
    }
    let [_, _, wide, tall] = gpu.frame();
    gpu.queue
        .write_buffer(&gpu.window, 0, bytemuck::cast_slice(&[wide, tall, 0., 0.]));
    gpu.painter.tidy();
    let pages = match styles::styled() {
        true => gpu.painter.consoles(words),
        false => Vec::new(),
    };
    let visor = gpu
        .painter
        .visor([wide, tall], &hud, &game.sim, game.yard.is_some(), game.overlay, dt);
    if game.sim.debris.dirty {
        gpu.queue
            .write_buffer(&gpu.pieces, 0, &game.sim.debris.packed);
        game.sim.debris.dirty = false;
        game.sim.debris.touched = None;
        gpu.frame = 0;
    }
    if let Some((from, to)) = game.sim.debris.touched.take() {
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
    let others = others.map(|o| (o.slot, &mut o.hull));
    let mut hulls: Vec<_> = std::iter::once((s.slot, &mut s.hull)).chain(others).collect();
    // First make room.
    for slot in 0..SHIPS {
        let id = hulls.iter().find(|h| h.0 == slot).map(|h| h.1.id);
        if gpu.store.slots[slot].id != id {
            gpu.store.clear(slot);
        }
    }
    for (slot, hull) in &mut hulls {
        if !gpu.store.wants(*slot, hull) {
            continue;
        }
        let (runs, table) = gpu.store.take(*slot, hull);
        for (at, bytes) in runs {
            gpu.queue
                .write_buffer(&gpu.cells, (at * CELLS) as u64, &bytes);
        }
        if let Some((from, to)) = table {
            let start = ((*slot * BRICKS + from) * 4) as u64;
            let rows = &gpu.store.slots[*slot].table[from..to];
            gpu.queue
                .write_buffer(&gpu.counts, start, bytemuck::cast_slice(rows));
        }
        hull.dirty.clear();
        gpu.frame = 0;
    }
    let boxes: Vec<_> = gpu.store.slots.iter().map(|s| s.bounds).collect();
    let ships = lab.fleet(&boxes);
    if gpu.ships != ships {
        gpu.frame = 0;
        gpu.queue
            .write_buffer(&gpu.fleet, 0, bytemuck::cast_slice(&ships));
        gpu.ships = ships;
    }
    params[FRAME][2] = gpu.frame as f32;
    gpu.queue
        .write_buffer(&gpu.params, 0, bytemuck::cast_slice(&params));
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    {
        // Consoles come first, since they are seen in the world.
        gpu.ui
            .prepare(&gpu.device, &gpu.queue, &mut enc, gpu.painter.sheet(), &pages, &visor);
    }
    if gpu.frame < 512 {
        let mut p = enc.begin_compute_pass(&Default::default());
        p.set_pipeline(&gpu.pipe);
        p.set_bind_group(0, &gpu.group, &[]);
        p.dispatch_workgroups(gpu.width.div_ceil(8), gpu.height.div_ceil(8), 1);
        drop(p);
        gpu.frame += 1;
    }
    {
        let mut p = enc.begin_compute_pass(&Default::default());
        p.set_pipeline(&gpu.resolve);
        p.set_bind_group(0, &gpu.resolve_group, &[]);
        p.dispatch_workgroups(gpu.width.div_ceil(8), gpu.height.div_ceil(8), 1);
    }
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
    let mut app = setup(None, 320, 320, Sim::default());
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
    /// The cassette look is put together from pieces of two shaders. They have to
    /// go on fitting when one of them changes.
    #[test]
    fn shaders_are_sound() {
        use super::w::naga::{
            front::wgsl::parse_str,
            valid::{Capabilities, ValidationFlags, Validator},
        };
        let _turn = super::LOOK.lock().unwrap_or_else(|e| e.into_inner());
        for look in ["classic", "cassette"] {
            assert!(nominal::dress::choose(look));
            let mut all = vec![super::tracer_source(true), super::tracer_source(false)];
            all.push(super::resolve_source());
            all.extend([false, true].map(super::display_source));
            all.extend([false, true].map(crate::quads::source));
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
