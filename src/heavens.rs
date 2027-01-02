//! Pictures of a system, of the whole sector, and of a ship made of light, for the pages of
//! the sensor station. The sky outside the windows is drawn from the same numbers, so it is
//! always the one on the map. space.wgsl has the stars and planets.
use crate::quads::Rgba;
use glam::{Quat, Vec3};
use nominal::{
    journey::Run,
    sim::Sim,
    space::{planets, turned, Dice, Kind, Planet, KINDS, MOST},
    Volume, BRICKS,
};
use wgpu::{self as w, util::DeviceExt};
/// What space.wgsl knows about.
pub const ROWS: usize = 6 + 4 * MOST;
pub type Rows = [[f32; 4]; ROWS];
pub const SOURCE: &str = include_str!("space.wgsl");
pub fn color(c: u32) -> Vec3 {
    Vec3::new((c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32) / 255.
}
fn linear(c: Vec3) -> Vec3 {
    c.powf(2.2)
}
fn head(k: &Kind, mode: f32, count: usize, time: f32, turn: f32) -> Rows {
    let mut a = [[0.; 4]; ROWS];
    a[0] = [mode, count as f32, time, turn];
    a[1] = color(k.color).extend(k.heart as u8 as f32).into();
    a[2] = color(k.second).extend(k.r).into();
    a[3] = color(k.disc.unwrap_or(0)).extend(k.disc.is_some() as u8 as f32).into();
    a[4] = color(k.sky[0]).extend(0.).into();
    a[5] = color(k.sky[1]).extend(0.).into();
    a
}
/// A system. `turn` is for its clouds, so that no two look the same.
pub fn system(k: &Kind, all: &[Planet], turn: f32, time: f32) -> Rows {
    let mut a = head(k, 0., all.len().min(MOST), time, turn);
    for (p, a) in all.iter().zip(a[6..].chunks_mut(4)) {
        let [x, y, z] = p.colors.map(color);
        a[0] = p.pos.extend(p.r).into();
        a[1] = x.extend(p.ground as u8 as f32).into();
        a[2] = y.extend(p.seed).into();
        a[3] = z.extend(p.ring as u8 as f32).into();
    }
    a
}
/// How large the stars are on the map of the sector.
pub const SMALL: f32 = 0.55;
pub fn sector(run: &Run, time: f32) -> Rows {
    let known = || run.systems.iter().enumerate().filter(|(n, _)| run.heard_of(*n)).map(|y| y.1);
    let mut a = head(&KINDS[0], 1., known().count().min(MOST), time, 0.);
    for (y, a) in known().zip(a[6..].chunks_mut(4)) {
        let k = y.star();
        a[0] = y.pos.extend(k.r * SMALL).into();
        a[1] = color(k.color).extend(k.heart as u8 as f32).into();
        a[2] = color(k.second).extend(0.).into();
    }
    a
}
/// Nothing but the dark of a tube.
pub fn empty() -> Rows {
    head(&KINDS[0], 2., 0, 0., 0.)
}
/// How the clouds of a system are turned.
pub fn drift(system: usize) -> f32 {
    system as f32 * 1.7
}
/// Where the ship is, as far as the sky goes.
pub struct Around {
    pub rows: Rows,
    /// In the system, and the turn from the axes out there to those of the map.
    pub at: Vec3,
    pub turn: Quat,
    /// Light of the star, next to that of the most common kind.
    pub shine: Vec3,
}
/// The same for any place that the crew is not at, by its system and number.
pub fn elsewhere(run: &Run, (system, stop): (usize, usize)) -> Around {
    let chart = run.survey(system);
    let at = chart.stops.get(stop).map_or(Vec3::X, |s| s.pos);
    seen_from(run.systems[system].star(), &chart.planets, at, stop, system)
}
pub fn around(s: &Sim) -> Around {
    let spare;
    let (kind, all, at, stop, n) = match s.run() {
        Some(r) => (r.systems[r.here].star(), &r.planets, r.stops[r.at].pos, r.at, r.here),
        None => {
            // On the gun range and the like.
            let at = Vec3::new(-11., 1., 3.);
            let places = [at, Vec3::new(-2., 0.5, 9.), Vec3::new(7., -1., -6.)];
            spare = planets(&KINDS[0], &mut Dice::new(11), &places);
            (&KINDS[0], &spare, at, 0, 0)
        }
    };
    seen_from(kind, all, at, stop, n)
}
fn seen_from(kind: &'static Kind, all: &[Planet], at: Vec3, stop: usize, n: usize) -> Around {
    // The same as Run::sky.
    let own = all.iter().find(|p| p.by == Some(stop));
    let far = |p: &&Planet| p.pos.distance(at) - p.r;
    let near = own.or_else(|| all.iter().min_by(|a, b| far(a).total_cmp(&far(b))));
    let light = |c: u32| linear(color(c)).lerp(Vec3::ONE, 0.6);
    Around {
        rows: system(kind, all, drift(n), 0.),
        at,
        turn: turned(at, near.map(|p| p.pos), stop == 0 && n > 0),
        shine: light(kind.color) / light(KINDS[0].color),
    }
}
/// A ship made of light, and boxes in it.
#[derive(Clone)]
pub struct Ghost {
    /// Its axes, each as long as a cell, and where its first cell is.
    pub axes: [Vec3; 3],
    pub at: Vec3,
    pub tint: Vec3,
    /// Corners in cells, and color.
    pub boxes: Vec<(Vec3, Vec3, Rgba)>,
}
#[derive(Clone)]
pub struct Scene {
    pub rows: Rows,
    pub eye: Vec3,
    pub turn: Quat,
    /// Half the height of the view, at a distance of one.
    pub lens: f32,
    pub ghost: Option<Ghost>,
}
type Face = [[f32; 4]; 3];
/// How many pictures there can be at once: over the window, on the glass, and on walls.
pub const SHOWS: usize = 7;
/// Boxes in one of them.
const BOXES: usize = 64;
struct Show {
    look: w::Buffer,
    group: w::BindGroup,
    boxes: w::Buffer,
    ghost: bool,
    count: u32,
}
pub struct Heavens {
    /// For consoles and for the window.
    sky: [w::RenderPipeline; 2],
    ghost: [w::RenderPipeline; 2],
    shows: Vec<Show>,
    faces: w::Buffer,
    count: u32,
    /// The hull that those are of, and when it was looked at.
    hull: Option<(u32, std::time::Instant)>,
    stale: bool,
}
pub fn source(srgb: bool) -> String {
    let own = include_str!("heavens.wgsl").replace("SRGB_TARGET", if srgb { "true" } else { "false" });
    format!("{own}\n{SOURCE}")
}
/// The sides of all bricks that nothing is next to.
fn faces(hull: &Volume) -> Vec<Face> {
    let g = nominal::GRID.map(|n| n as i32);
    let at = |x: i32, y: i32, z: i32| (x + g[0] * (y + g[1] * z)) as usize;
    let full = |[x, y, z]: [i32; 3]| {
        let within = (0..g[0]).contains(&x) && (0..g[1]).contains(&y) && (0..g[2]).contains(&z);
        within && hull.counts[at(x, y, z)] > 40
    };
    let mut out = Vec::new();
    for b in (0..BRICKS).filter(|b| hull.counts[*b] > 40) {
        let b = b as i32;
        let p = [b % g[0], b / g[0] % g[1], b / (g[0] * g[1])];
        for way in 0..6 {
            let mut q = p;
            q[way / 2] += if way % 2 == 1 { 1 } else { -1 };
            if !full(q) {
                let c = p.map(|n| n as f32 * 8.);
                out.push([[c[0], c[1], c[2], way as f32], [8., 8., 8., 0.], [0.; 4]]);
            }
        }
    }
    out
}
impl Heavens {
    pub fn new(device: &w::Device, target: w::TextureFormat) -> Self {
        let layout = device.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: None,
            entries: &[w::BindGroupLayoutEntry {
                binding: 0,
                visibility: w::ShaderStages::VERTEX_FRAGMENT,
                ty: w::BindingType::Buffer { ty: w::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                count: None,
            }],
        });
        let through = device.create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let one = w::BlendComponent { src_factor: w::BlendFactor::One, dst_factor: w::BlendFactor::One, operation: w::BlendOperation::Add };
        let make = |format: w::TextureFormat, ghost: bool| {
            let module = device.create_shader_module(w::ShaderModuleDescriptor {
                label: Some("Heavens"),
                source: w::ShaderSource::Wgsl(source(format.is_srgb()).into()),
            });
            let attributes = w::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];
            let faces = w::VertexBufferLayout { array_stride: size_of::<Face>() as u64, step_mode: w::VertexStepMode::Instance, attributes: &attributes };
            device.create_render_pipeline(&w::RenderPipelineDescriptor {
                label: Some("Heavens"),
                layout: Some(&through),
                vertex: w::VertexState {
                    module: &module,
                    entry_point: Some(if ghost { "ghost_vs" } else { "sky_vs" }),
                    buffers: if ghost { std::slice::from_ref(&faces) } else { &[] },
                    compilation_options: Default::default(),
                },
                fragment: Some(w::FragmentState {
                    module: &module,
                    entry_point: Some(if ghost { "ghost_fs" } else { "sky_fs" }),
                    targets: &[Some(w::ColorTargetState {
                        format,
                        blend: ghost.then_some(w::BlendState { color: one, alpha: one }),
                        write_mask: w::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: w::PrimitiveState {
                    topology: if ghost { w::PrimitiveTopology::TriangleStrip } else { w::PrimitiveTopology::TriangleList },
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        };
        let formats = [w::TextureFormat::Rgba8Unorm, target];
        let shows = (0..SHOWS).map(|_| {
            let look = device.create_buffer(&w::BufferDescriptor {
                label: None,
                size: ((5 + ROWS + 5) * 16) as u64,
                usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let group = device.create_bind_group(&w::BindGroupDescriptor {
                label: None,
                layout: &layout,
                entries: &[w::BindGroupEntry { binding: 0, resource: look.as_entire_binding() }],
            });
            let boxes = device.create_buffer(&w::BufferDescriptor {
                label: None,
                size: (BOXES * 6 * size_of::<Face>()) as u64,
                usage: w::BufferUsages::VERTEX | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            Show { look, group, boxes, ghost: false, count: 0 }
        });
        Self {
            sky: formats.map(|f| make(f, false)),
            ghost: formats.map(|f| make(f, true)),
            shows: shows.collect(),
            faces: device.create_buffer(&w::BufferDescriptor { label: None, size: 48, usage: w::BufferUsages::VERTEX, mapped_at_creation: false }),
            count: 0,
            hull: None,
            stale: false,
        }
    }
    /// Something about the hull has changed.
    pub fn touch(&mut self) {
        self.stale = true;
    }
    /// Get ready to draw a scene as number `k`, `size` being that of the picture.
    pub fn prepare(&mut self, device: &w::Device, queue: &w::Queue, k: usize, scene: &Scene, size: [f32; 2], hull: &Volume) {
        let q = scene.turn;
        let mut a = vec![[0.; 4]; 5 + ROWS + 5];
        a[0] = scene.eye.extend(0.).into();
        a[1] = (q * Vec3::X).extend(0.).into();
        a[2] = (q * Vec3::Y).extend(0.).into();
        a[3] = (q * Vec3::NEG_Z).extend(scene.lens).into();
        a[4] = [size[0], size[1], 0., 0.];
        a[5..5 + ROWS].copy_from_slice(&scene.rows);
        let show = &mut self.shows[k];
        (show.ghost, show.count) = (scene.ghost.is_some(), 0);
        if let Some(g) = &scene.ghost {
            let b = &mut a[5 + ROWS..];
            for (row, axis) in b.iter_mut().zip(g.axes) {
                *row = axis.extend(0.).into();
            }
            b[3] = g.at.extend(0.).into();
            b[4] = g.tint.extend(0.).into();
            let side = |(lo, hi, c): &(Vec3, Vec3, Rgba), way: usize| -> Face { [lo.extend(way as f32).into(), (*hi - *lo).extend(0.).into(), *c] };
            let all: Vec<Face> = g.boxes.iter().take(BOXES).flat_map(|b| (0..6).map(move |k| side(b, k))).collect();
            show.count = all.len() as u32;
            queue.write_buffer(&show.boxes, 0, bytemuck::cast_slice(&all));
            let fresh = self.hull.is_some_and(|h| h.0 == hull.id && (!self.stale || h.1.elapsed().as_secs_f32() < 0.5));
            if !fresh {
                let all = faces(hull);
                self.count = all.len() as u32;
                if !all.is_empty() {
                    self.faces = device.create_buffer_init(&w::util::BufferInitDescriptor {
                        label: Some("Ghost"),
                        contents: bytemuck::cast_slice(&all),
                        usage: w::BufferUsages::VERTEX,
                    });
                }
                (self.hull, self.stale) = (Some((hull.id, std::time::Instant::now())), false);
            }
        }
        queue.write_buffer(&self.shows[k].look, 0, bytemuck::cast_slice(&a));
    }
    /// Draw it. `over` is for the window rather than a console.
    pub fn draw(&self, pass: &mut w::RenderPass, k: usize, over: bool) {
        let (show, p) = (&self.shows[k], over as usize);
        pass.set_bind_group(0, &show.group, &[]);
        pass.set_pipeline(&self.sky[p]);
        pass.draw(0..3, 0..1);
        if show.ghost {
            pass.set_pipeline(&self.ghost[p]);
            for (all, n) in [(&self.faces, self.count), (&show.boxes, show.count)] {
                if n > 0 {
                    pass.set_vertex_buffer(0, all.slice(..));
                    pass.draw(0..4, 0..n);
                }
            }
        }
    }
}
