use super::*;
use nominal::{Volume, BRICKS, CELLS};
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
    /// One for each ship.
    cells: [w::Buffer; 2],
    counts: w::Buffer,
    pixels: w::Buffer,
    width: u32,
    height: u32,
    /// Size of the window, or of the one to act as if there was. Letters are drawn as
    /// large as that, whatever size the view has.
    window: Option<[u32; 2]>,
    screen: Option<Screen>,
    /// Milliseconds that the last picture waited for the screen.
    pub(crate) waited: f32,
    /// Looks other than the usual one: the interface, consoles, and their buffers.
    paint: Option<(paint::Painter, w::Buffer, w::Buffer)>,
}
struct Screen {
    surface: w::Surface<'static>,
    config: w::SurfaceConfiguration,
    pipe: w::RenderPipeline,
    group: w::BindGroup,
}
/// The largest picture of a shape that fits into a window.
fn fit([w, h]: [u32; 2], width: u32, height: u32) -> [u32; 2] {
    let scale = (w as f32 / width as f32).min(h as f32 / height as f32);
    let size = |n: u32, most: u32| ((n as f32 * scale).round() as u32).clamp(1, most.max(1));
    [size(width, w), size(height, h)]
}
impl Gpu {
    pub(crate) async fn new(win: Option<Arc<Window>>, width: u32, height: u32) -> Self {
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
        let pieces = device.create_buffer(&w::BufferDescriptor {
            label: Some("Fragments"),
            size: nominal::fracture::BUDGET as u64,
            usage: U::STORAGE | U::COPY_DST,
            mapped_at_creation: false,
        });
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
        let cells = [blank(BRICKS * CELLS), blank(BRICKS * CELLS)];
        let counts = blank(BRICKS * 4 * 2);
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
        let window = match &win {
            Some(w) => Some([w.inner_size().width.max(1), w.inner_size().height.max(1)]),
            None => {
                let mut args = std::env::args().skip_while(|a| a != "--window").skip(1);
                let wide = args.next().and_then(|n| n.parse::<u32>().ok());
                wide.map(|w| [w.clamp(160, 3840), w.clamp(160, 3840) * height / width])
            }
        };
        let paint = styles::styled().then(|| {
            let [w, h] = window.map_or([width, height], |s| fit(s, width, height));
            let over = blank((w * h * 4) as usize);
            let pages = blank(styles::PAGE_WORDS * 4);
            let p = paint::Painter::new(w, h);
            queue.write_buffer(&pages, 0, bytemuck::cast_slice(&p.pages));
            (p, over, pages)
        });
        // What each pixel shows and how far away it is.
        let aux = blank(if paint.is_some() { size as usize * 4 } else { 16 });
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
        let mut used = vec![&params, &cells[0], &counts, &hist, &hud, &pieces, &cells[1], &handles];
        used.extend(paint.iter().flat_map(|p| [&p.2, &aux]));
        let group = bind(&device, &layout, &used);
        let module = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("Resolve"),
            source: w::ShaderSource::Wgsl(resolve_source(window.is_some()).into()),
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
        let resolve_group = match &paint {
            // Its letters are in `over` already.
            Some((_, over, _)) => {
                let mut all = vec![(0, &params), (1, &hist), (2, &pixels), (4, &leaks), (6, &aux)];
                all.extend(window.is_none().then_some((5, over)));
                bind_at(&device, &layout, &all)
            }
            None => {
                let mut all = vec![(0, &params), (1, &hist), (2, &pixels), (4, &leaks)];
                all.extend(window.is_none().then_some((3, &hud)));
                bind_at(&device, &layout, &all)
            }
        };
        let letters = paint.as_ref().map_or(&hud, |p| &p.1);
        let screen = surface.map(|surface| {
            let s = win.unwrap().inner_size();
            let config = surface
                .get_default_config(&adapter, s.width.max(1), s.height.max(1))
                .unwrap();
            diagnostics::note(&format!("Configuring display {config:?}"));
            surface.configure(&device, &config);
            let (pipe, group) = display(&device, config.format, &params, &pixels, letters);
            Screen {
                surface,
                config,
                pipe,
                group,
            }
        });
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
            pixels,
            width,
            height,
            window,
            screen,
            waited: 0.,
            paint,
        }
    }
    fn read(&self) -> Vec<u8> {
        self.fetch(self.pixels.size(), |e, to| {
            e.copy_buffer_to_buffer(&self.pixels, 0, to, 0, self.pixels.size())
        })
    }
    fn fetch(&self, size: u64, copy: impl Fn(&mut w::CommandEncoder, &w::Buffer)) -> Vec<u8> {
        let buffer = self.device.create_buffer(&w::BufferDescriptor {
            label: None,
            size,
            usage: w::BufferUsages::COPY_DST | w::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut e = self.device.create_command_encoder(&Default::default());
        copy(&mut e, &buffer);
        self.queue.submit([e.finish()]);
        buffer.slice(..).map_async(w::MapMode::Read, |r| r.unwrap());
        self.device.poll(w::Maintain::Wait);
        let pixels = buffer.slice(..).get_mapped_range().to_vec();
        pixels
    }
    fn letters(&self) -> &w::Buffer {
        self.paint.as_ref().map_or(&self.hud, |p| &p.1)
    }
    /// The picture just as the window shows it, with its size.
    fn shown(&self) -> ([u32; 2], Vec<u8>) {
        let Some(window) = self.window else {
            return ([self.width, self.height], self.read());
        };
        let [w, h] = fit(window, self.width, self.height);
        let format = w::TextureFormat::Rgba8Unorm;
        let size = w::Extent3d { width: w, height: h, depth_or_array_layers: 1 };
        let texture = self.device.create_texture(&w::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: w::TextureDimension::D2,
            format,
            usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let (pipe, group) = display(&self.device, format, &self.params, &self.pixels, self.letters());
        // Rows of a copy start at multiples of 256 bytes.
        let line = (w * 4).next_multiple_of(256);
        let padded = self.fetch((line * h) as u64, |e, to| {
            let view = texture.create_view(&Default::default());
            let mut p = e.begin_render_pass(&w::RenderPassDescriptor {
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &view,
                    resolve_target: None,
                    ops: Default::default(),
                })],
                ..Default::default()
            });
            p.set_pipeline(&pipe);
            p.set_bind_group(0, &group, &[]);
            p.draw(0..3, 0..1);
            drop(p);
            let layout = w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(line),
                rows_per_image: None,
            };
            let to = w::TexelCopyBufferInfo { buffer: to, layout };
            e.copy_texture_to_buffer(texture.as_image_copy(), to, size);
        });
        let rows = padded.chunks_exact(line as usize);
        ([w, h], rows.flat_map(|r| &r[..w as usize * 4]).copied().collect())
    }
    pub(crate) fn save(&self, path: &str) {
        let ([w, h], pixels) = self.shown();
        let mut enc = png::Encoder::new(std::fs::File::create(path).unwrap(), w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .unwrap()
            .write_image_data(&pixels)
            .unwrap();
    }
}
/// With a window, its letters are left to display.wgsl.
fn resolve_source(window: bool) -> String {
    let all = include_str!("resolve.wgsl");
    let base = if window { styles::without_letters(all) } else { all.to_owned() };
    if styles::styled() {
        styles::resolve(base)
    } else {
        base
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
        "{}\nfn paint(k:u32)->vec3f{{switch k{{\n{colors}default:{{return vec3f(.8);}}\n}}}}\n",
        include_str!("trace.wgsl")
    );
    if styles::styled() {
        return styles::trace(shader, compact);
    }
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
fn bind(device: &w::Device, layout: &w::BindGroupLayout, buf: &[&w::Buffer]) -> w::BindGroup {
    let all: Vec<_> = (0..).zip(buf.iter().copied()).collect();
    bind_at(device, layout, &all)
}
fn bind_at(
    device: &w::Device,
    layout: &w::BindGroupLayout,
    buf: &[(u32, &w::Buffer)],
) -> w::BindGroup {
    let entries = buf
        .iter()
        .map(|(i, b)| w::BindGroupEntry {
            binding: *i,
            resource: b.as_entire_binding(),
        })
        .collect::<Vec<_>>();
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
            self.window = Some([s.config.width, s.config.height]);
        }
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
    let leaks = game.leak_params(time);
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
    let hud = hud::draw(&game.sim, game.overlay, game.yard.as_ref(), &game.notes);
    if gpu.screens != hud[5856..] {
        gpu.frame = 0;
        gpu.screens = hud[5856..].to_vec();
    }
    let gpu = &mut *gpu;
    let size = gpu.window.map_or([gpu.width, gpu.height], |s| fit(s, gpu.width, gpu.height));
    if let Some((p, over, _)) = gpu.paint.as_mut().filter(|p| p.0.size() != size) {
        p.resize(size);
        *over = gpu.device.create_buffer(&w::BufferDescriptor {
            label: None,
            size: (size[0] * size[1] * 4) as u64,
            usage: w::BufferUsages::STORAGE | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if let Some(s) = &mut gpu.screen {
            let layout = s.pipe.get_bind_group_layout(0);
            s.group = bind(&gpu.device, &layout, &[&gpu.params, &gpu.pixels, over]);
        }
    }
    if let Some((p, over, pages)) = &mut gpu.paint {
        let mut out = Vec::new();
        for k in p.consoles(&hud) {
            const PAGE: usize = styles::PAGE_W * styles::PAGE_H;
            out.push((k * PAGE, p.pages[k * PAGE..(k + 1) * PAGE].to_vec()));
        }
        for new in p.visor(&hud, &game.sim, game.yard.is_some(), game.overlay) {
            let at = new.start as u64 * 4;
            gpu.queue.write_buffer(over, at, bytemuck::cast_slice(&p.seen[new]));
        }
        for (at, words) in out {
            gpu.queue.write_buffer(pages, at as u64 * 4, bytemuck::cast_slice(&words));
        }
    }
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
        .write_buffer(&gpu.hud, 0, bytemuck::cast_slice(&hud));
    let lab = &mut *game;
    let mut upload = |slot: usize, hull: &mut Volume| {
        if hull.dirty.is_empty() {
            return;
        }
        let bricks = hull.dirty.sorted();
        for run in bricks.chunk_by(|a, b| a + 1 == *b) {
            let span = run[0] * CELLS..(run[run.len() - 1] + 1) * CELLS;
            gpu.queue
                .write_buffer(&gpu.cells[slot], span.start as u64, &hull.cells[span]);
        }
        let start = (slot * BRICKS * 4) as u64;
        gpu.queue
            .write_buffer(&gpu.counts, start, bytemuck::cast_slice(&hull.counts));
        hull.dirty.clear();
        gpu.frame = 0;
    };
    upload(lab.sim.slot, &mut lab.sim.hull);
    if let Some(o) = &mut lab.sim.other {
        upload(o.slot, &mut o.hull);
    }
    params[17][2] = gpu.frame as f32;
    gpu.queue
        .write_buffer(&gpu.params, 0, bytemuck::cast_slice(&params));
    let mut enc = gpu.device.create_command_encoder(&Default::default());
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
            {
                let mut p = enc.begin_render_pass(&w::RenderPassDescriptor {
                    color_attachments: &[Some(w::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: w::Operations {
                            load: w::LoadOp::Clear(w::Color::BLACK),
                            store: w::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
                p.set_pipeline(&s.pipe);
                p.set_bind_group(0, &s.group, &[]);
                let window = [s.config.width, s.config.height];
                let [a, b] = fit(window, gpu.width, gpu.height).map(|n| n as f32);
                p.set_viewport(
                    ((s.config.width as f32 - a) * 0.5).floor().max(0.),
                    ((s.config.height as f32 - b) * 0.5).floor().max(0.),
                    a,
                    b,
                    0.,
                    1.,
                );
                p.draw(0..3, 0..1);
            }
            present = Some(frame)
        } else {
            s.surface.configure(&gpu.device, &s.config)
        }
    }
    gpu.queue.submit([enc.finish()]);
    if let Some(f) = present {
        f.present()
    }
}
fn display(
    device: &w::Device,
    format: w::TextureFormat,
    params: &w::Buffer,
    pixels: &w::Buffer,
    letters: &w::Buffer,
) -> (w::RenderPipeline, w::BindGroup) {
    let source = display_source(format.is_srgb());
    let module = device.create_shader_module(w::ShaderModuleDescriptor {
        label: None,
        source: w::ShaderSource::Wgsl(source.into()),
    });
    let pipe = device.create_render_pipeline(&w::RenderPipelineDescriptor {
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
    });
    let group = bind(device, &pipe.get_bind_group_layout(0), &[params, pixels, letters]);
    (pipe, group)
}
fn display_source(srgb: bool) -> String {
    include_str!("display.wgsl")
        .replace("SRGB_TARGET", if srgb { "true" } else { "false" })
        .replace("\nLETTERS\n", &format!("\n{}\n", styles::letters()))
}

#[test]
#[ignore = "requires compute-capable adapter"]
fn gameplay_render() {
    use nominal::flight::Input;
    let mut app = setup(None, 320, Sim::default());
    let gpu = app.world().resource::<Gpu>();
    for format in [
        w::TextureFormat::Bgra8UnormSrgb,
        w::TextureFormat::Rgba8Unorm,
    ] {
        let _ = display(&gpu.device, format, &gpu.params, &gpu.pixels, gpu.letters());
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
        for look in ["classic", "cassette"] {
            assert!(nominal::dress::choose(look));
            let mut all = vec![super::tracer_source(true), super::tracer_source(false)];
            all.extend([true, false].map(super::resolve_source));
            all.push(super::display_source(true));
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
