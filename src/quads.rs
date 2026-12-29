//! Draws the interface as shapes on the graphics card, so that it is as sharp as the
//! window and costs next to nothing. paint.rs says what to draw. quads.wgsl fills
//! each shape in. Consoles are drawn the same way, on sheets that the world's shader
//! puts on their glass.
use crate::styles::{PAGES, PAGE_H, PAGE_W};
use fontdue::Metrics;
use wgpu as w;
pub type Rgba = [f32; 4];
/// Sides of the sheet with all letters in use.
const SHEET: usize = 2048;
/// Dots of a picture on a console, and how many consoles can have one.
pub const CHART: [usize; 2] = [768, 576];
const CHARTS: usize = PAGES - 6;
/// Which picture a console has, if any.
pub fn chart(page: usize) -> Option<usize> {
    match page {
        4 => Some(0),
        6..=9 => Some(page - 5),
        _ => None,
    }
}
/// The area that it covers, what is in it, and its color.
pub type Quad = [Rgba; 4];
#[derive(Clone, Copy)]
pub struct Box2 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
/// Shapes in the order they are drawn. Colors are not multiplied by their alpha.
pub struct Canvas {
    pub w: f32,
    pub h: f32,
    /// Letters and plates sit between pixels, for things that move.
    pub loose: bool,
    pub quads: Vec<Quad>,
}
impl Canvas {
    pub fn new(w: f32, h: f32) -> Self {
        Self { w, h, loose: false, quads: Vec::new() }
    }
    fn add(&mut self, lo: [f32; 2], hi: [f32; 2], a: [f32; 4], b: [f32; 3], kind: usize, c: Rgba) {
        let area = [lo[0] - 1., lo[1] - 1., hi[0] + 1., hi[1] + 1.];
        self.quads.push([area, a, [b[0], b[1], b[2], kind as f32], c]);
    }
    pub fn rect(&mut self, b: Box2, r: f32, c: Rgba) {
        self.frame(b, r, 0., c);
    }
    pub fn frame(&mut self, b: Box2, r: f32, wide: f32, c: Rgba) {
        self.add([b.x, b.y], [b.x + b.w, b.y + b.h], [b.x, b.y, b.w, b.h], [r, wide, 0.], 0, c);
    }
    pub fn line(&mut self, a: [f32; 2], b: [f32; 2], wide: f32, c: Rgba) {
        let lo = [a[0].min(b[0]) - wide, a[1].min(b[1]) - wide];
        let hi = [a[0].max(b[0]) + wide, a[1].max(b[1]) + wide];
        self.add(lo, hi, [a[0], a[1], b[0], b[1]], [wide, 0., 0.], 1, c);
    }
    /// Part of a ring. Turns go clockwise from the top, 1 all the way around.
    pub fn arc(&mut self, m: [f32; 2], r: f32, wide: f32, from: f32, to: f32, c: Rgba) {
        let far = r + wide;
        let (lo, hi) = ([m[0] - far, m[1] - far], [m[0] + far, m[1] + far]);
        self.add(lo, hi, [m[0], m[1], r, wide], [from, to, 0.], 2, c);
    }
    /// A letter with its top left corner at `at`, from its place on the sheet.
    pub fn letter(&mut self, at: [f32; 2], m: &Metrics, place: [u32; 2], c: Rgba) {
        // The one pixel around it is empty there as well.
        let one = 1. / SHEET as f32;
        let from = [(place[0] as f32 - 1.) * one, (place[1] as f32 - 1.) * one, one, 0.];
        let hi = [at[0] + m.width as f32, at[1] + m.height as f32];
        self.add(at, hi, from, [0.; 3], 3, c);
    }
    /// Lines across a box. Each `step` is dark for a share of it.
    pub fn stripes(&mut self, b: Box2, step: f32, share: f32, c: Rgba) {
        let area = [b.x, b.y, b.x + b.w, b.y + b.h];
        self.quads.push([area, [step, share, 0., 0.], [0., 0., 0., 4.], c]);
    }
    /// One of the pictures, all over.
    pub fn chart(&mut self, k: usize, cold: Rgba, hot: Rgba) {
        let area = [0., 0., self.w, self.h];
        self.quads.push([area, hot, [k as f32, 0., 0., 5.], cold]);
    }
}
/// Where the letters in use are on their sheet, in rows of about the same height.
#[derive(Default)]
pub struct Sheet {
    at: [usize; 2],
    tall: usize,
    /// Not sent off yet: place, size and pixels.
    new: Vec<([u32; 2], [u32; 2], Vec<u8>)>,
}
impl Sheet {
    /// None once it is full.
    pub fn add(&mut self, m: &Metrics, bits: Vec<u8>) -> Option<[u32; 2]> {
        let (w, h) = (m.width + 2, m.height + 2);
        if self.at[0] + w > SHEET {
            self.at = [0, self.at[1] + self.tall];
            self.tall = 0;
        }
        if w > SHEET || self.at[1] + h > SHEET {
            return None;
        }
        // With an empty rim, or something of an older letter might show there.
        let mut framed = vec![0; w * h];
        for (y, row) in bits.chunks(m.width.max(1)).enumerate() {
            framed[(y + 1) * w + 1..][..row.len()].copy_from_slice(row);
        }
        let to = [self.at[0] as u32, self.at[1] as u32];
        self.new.push((to, [w as u32, h as u32], framed));
        self.at[0] += w;
        self.tall = self.tall.max(h);
        Some([to[0] + 1, to[1] + 1])
    }
    pub fn crowded(&self) -> bool {
        self.at[1] + self.tall > SHEET * 3 / 4
    }
}
/// A console to draw again, and the picture on it.
pub struct Page {
    pub k: usize,
    pub quads: Vec<Quad>,
    pub picture: Option<Vec<u8>>,
}
pub struct Ui {
    letters: w::Texture,
    charts: w::Texture,
    pages: w::Texture,
    pub sheets: w::TextureView,
    pub even: w::Sampler,
    /// For consoles and for the window: how large they are.
    sizes: [w::Buffer; 2],
    groups: [w::BindGroup; 2],
    pipes: [w::RenderPipeline; 2],
    shapes: w::Buffer,
    /// How many of them are in front of those for the window.
    first: u32,
    last: u32,
}
pub fn source(srgb: bool) -> String {
    include_str!("quads.wgsl").replace("SRGB_TARGET", if srgb { "true" } else { "false" })
}
const ROOM: u64 = 4096;
fn shapes(device: &w::Device, n: u64) -> w::Buffer {
    device.create_buffer(&w::BufferDescriptor {
        label: Some("Interface"),
        size: n * size_of::<Quad>() as u64,
        usage: w::BufferUsages::VERTEX | w::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}
impl Ui {
    pub fn new(device: &w::Device, target: w::TextureFormat, styled: bool) -> Self {
        use w::TextureFormat as F;
        use w::TextureUsages as U;
        let sheet = |[width, height]: [usize; 2], layers: usize, format, usage| {
            device.create_texture(&w::TextureDescriptor {
                label: None,
                size: w::Extent3d {
                    width: width as u32,
                    height: height as u32,
                    depth_or_array_layers: layers as u32,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: w::TextureDimension::D2,
                format,
                usage: usage | U::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let letters = sheet([SHEET; 2], 1, F::R8Unorm, U::COPY_DST);
        let (page, chart) = match styled {
            true => ([PAGE_W, PAGE_H], CHART),
            false => ([1; 2], [1; 2]),
        };
        let charts = sheet(chart, CHARTS, F::R8Unorm, U::COPY_DST);
        let pages = sheet(page, PAGES, F::Rgba8Unorm, U::RENDER_ATTACHMENT);
        let all = |t: &w::Texture| {
            t.create_view(&w::TextureViewDescriptor {
                dimension: Some(w::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        let even = device.create_sampler(&w::SamplerDescriptor {
            mag_filter: w::FilterMode::Linear,
            min_filter: w::FilterMode::Linear,
            ..Default::default()
        });
        let entry = |binding, ty| w::BindGroupLayoutEntry {
            binding,
            visibility: w::ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        };
        let texture = |view_dimension| w::BindingType::Texture {
            sample_type: w::TextureSampleType::Float { filterable: true },
            view_dimension,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&w::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(
                    0,
                    w::BindingType::Buffer {
                        ty: w::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, texture(w::TextureViewDimension::D2)),
                entry(2, w::BindingType::Sampler(w::SamplerBindingType::Filtering)),
                entry(3, texture(w::TextureViewDimension::D2Array)),
            ],
        });
        let sizes = [(); 2].map(|_| {
            device.create_buffer(&w::BufferDescriptor {
                label: None,
                size: 16,
                usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let (one, many) = (letters.create_view(&Default::default()), all(&charts));
        let groups = [0, 1].map(|k: usize| {
            let entry = |binding, resource| w::BindGroupEntry { binding, resource };
            device.create_bind_group(&w::BindGroupDescriptor {
                label: None,
                layout: &layout,
                entries: &[
                    entry(0, sizes[k].as_entire_binding()),
                    entry(1, w::BindingResource::TextureView(&one)),
                    entry(2, w::BindingResource::Sampler(&even)),
                    entry(3, w::BindingResource::TextureView(&many)),
                ],
            })
        });
        let through = device.create_pipeline_layout(&w::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pipes = [F::Rgba8Unorm, target].map(|format| {
            let module = device.create_shader_module(w::ShaderModuleDescriptor {
                label: Some("Interface"),
                source: w::ShaderSource::Wgsl(source(format.is_srgb()).into()),
            });
            device.create_render_pipeline(&w::RenderPipelineDescriptor {
                label: Some("Interface"),
                layout: Some(&through),
                vertex: w::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    buffers: &[w::VertexBufferLayout {
                        array_stride: size_of::<Quad>() as u64,
                        step_mode: w::VertexStepMode::Instance,
                        attributes: &w::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4],
                    }],
                    compilation_options: Default::default(),
                },
                fragment: Some(w::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    targets: &[Some(w::ColorTargetState {
                        format,
                        blend: Some(w::BlendState::ALPHA_BLENDING),
                        write_mask: w::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: w::PrimitiveState {
                    topology: w::PrimitiveTopology::TriangleStrip,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                multiview: None,
                cache: None,
            })
        });
        Self {
            sheets: all(&pages),
            letters,
            charts,
            pages,
            even,
            sizes,
            groups,
            pipes,
            shapes: shapes(device, ROOM),
            first: 0,
            last: 0,
        }
    }
    /// Send everything off, and draw the consoles that have changed. What is over the
    /// window follows in over().
    pub fn prepare(
        &mut self,
        device: &w::Device,
        queue: &w::Queue,
        enc: &mut w::CommandEncoder,
        sheet: &mut Sheet,
        pages: &[Page],
        visor: &Canvas,
    ) {
        let send = |texture: &w::Texture, [x, y]: [u32; 2], z: u32, [width, height]: [u32; 2], bits: &[u8]| {
            let to = w::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: w::Origin3d { x, y, z },
                aspect: w::TextureAspect::All,
            };
            let rows = w::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width),
                rows_per_image: Some(height),
            };
            let size = w::Extent3d { width, height, depth_or_array_layers: 1 };
            queue.write_texture(to, bits, rows, size);
        };
        for (at, size, bits) in sheet.new.drain(..) {
            send(&self.letters, at, 0, size, &bits);
        }
        let mut all: Vec<Quad> = Vec::new();
        for p in pages {
            if let (Some(bits), Some(k)) = (&p.picture, chart(p.k)) {
                send(&self.charts, [0; 2], k as u32, CHART.map(|n| n as u32), bits);
            }
            all.extend(&p.quads);
        }
        self.first = all.len() as u32;
        all.extend(&visor.quads);
        self.last = all.len() as u32;
        let need = size_of_val(&all[..]) as u64;
        if need > self.shapes.size() {
            self.shapes = shapes(device, (all.len() as u64).next_power_of_two());
        }
        queue.write_buffer(&self.shapes, 0, bytemuck::cast_slice(&all));
        for (b, size) in self.sizes.iter().zip([[PAGE_W as f32, PAGE_H as f32], [visor.w, visor.h]]) {
            queue.write_buffer(b, 0, bytemuck::cast_slice(&[size[0], size[1], 0., 0.]));
        }
        let mut from = 0;
        for p in pages {
            let view = self.pages.create_view(&w::TextureViewDescriptor {
                dimension: Some(w::TextureViewDimension::D2),
                base_array_layer: p.k as u32,
                array_layer_count: Some(1),
                ..Default::default()
            });
            let mut pass = enc.begin_render_pass(&w::RenderPassDescriptor {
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
            let to = from + p.quads.len() as u32;
            self.draw(&mut pass, 0, from..to);
            from = to;
        }
    }
    fn draw(&self, pass: &mut w::RenderPass, k: usize, which: std::ops::Range<u32>) {
        if which.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipes[k]);
        pass.set_bind_group(0, &self.groups[k], &[]);
        pass.set_vertex_buffer(0, self.shapes.slice(..));
        pass.draw(0..4, which);
    }
    /// The interface, over the picture that was drawn before.
    pub fn over(&self, pass: &mut w::RenderPass) {
        self.draw(pass, 1, self.first..self.last);
    }
}
