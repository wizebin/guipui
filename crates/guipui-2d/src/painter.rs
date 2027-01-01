//! Sends recordings to the GPU and draws them.

use std::collections::HashMap;
use std::iter;
use std::ops::Range;
use std::pin::pin;
use std::sync::{Arc, Weak};
use std::task::{Context, Poll, Waker};

use bytemuck::{Pod, Zeroable, bytes_of, cast, cast_slice};
use glam::{Mat2, Mat4, UVec2, Vec2};
use guipui::geometry::Rect;
use guipui::paint::projection::Projection;
use guipui::paint::shader::Shader;
use guipui_wgpu::draws::{FORMAT, Gpu, Place};

use crate::camera::{Camera, Seen};
use crate::frame::{Recording, State, What, joins};
use crate::kept::Inner;
use crate::material::{Material, plain, problem_in, whole};
use crate::raw::{Around, DEPTH, Raw, SAMPLES};
use crate::scene::size_of_place;
use crate::sheet::Pixels;
use crate::vertex::{ADDS, PICTURE, Vertex};

const FIRST_BYTES: u64 = 1 << 16;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
struct Uniform {
    turn: [f32; 4],
    moved: [f32; 2],
    size: [f32; 2],
    pixels: f32,
    up: f32,
    whole: f32,
    spare: f32,
    by: [f32; 2],
    spare_too: [f32; 2],
    values: [f32; 8],
}

impl Uniform {
    fn new(seen: Seen, by: Vec2, values: [f32; 8]) -> Uniform {
        Uniform {
            turn: seen.turn.to_cols_array(),
            moved: seen.moved.into(),
            size: seen.size.into(),
            pixels: seen.pixels,
            up: if seen.up { -1.0 } else { 1.0 },
            whole: f32::from(u8::from(seen.whole)),
            spare: 0.0,
            by: by.into(),
            spare_too: [0.0; 2],
            values,
        }
    }
}

struct Buffer {
    buffer: wgpu::Buffer,
    usage: wgpu::BufferUsages,
}

impl Buffer {
    fn new(device: &wgpu::Device, usage: wgpu::BufferUsages, size: u64) -> Buffer {
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        let label = Some("guipui 2d");
        Buffer {
            buffer: device.create_buffer(&wgpu::BufferDescriptor { label, size, usage, mapped_at_creation: false }),
            usage,
        }
    }

    /// Returns whether it's another buffer than before.
    fn fill(&mut self, gpu: &Gpu, bytes: &[u8]) -> bool {
        let (had, needed) = (self.buffer.size(), bytes.len() as u64);
        if needed > had {
            *self = Buffer::new(gpu.device, self.usage, needed.next_power_of_two());
        }
        if needed > 0 {
            gpu.queue.write_buffer(&self.buffer, 0, bytes);
        }
        needed > had
    }
}

struct Sent<Owner> {
    owner: Weak<Owner>,
    vertices: Buffer,
    indices: Buffer,
}

struct Picture {
    owner: Weak<Pixels>,
    /// The one it was last sent for.
    painting: u64,
    view: wgpu::TextureView,
    bound: wgpu::BindGroup,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Source {
    Frame,
    Kept(u64),
}

enum Ready {
    Mesh { from: Source, pixels: Option<Arc<Pixels>>, indices: Range<u32> },
    Raw(Raw, Mat4),
}

/// One thing to draw, with all that's around it known.
struct Step {
    layer: i32,
    camera: usize,
    /// Left, top, width and height, in pixels.
    clip: [u32; 4],
    material: Option<Material>,
    ready: Ready,
}

/// What a recording is drawn within.
struct Outer<'within> {
    layer: i32,
    camera: Camera,
    by: Vec2,
    clip: [u32; 4],
    material: Option<&'within Material>,
}

pub(crate) struct Painter {
    /// By the material's program, and whether there's a depth, as where there's something of `raw`.
    pipelines: HashMap<(u64, bool), wgpu::RenderPipeline>,
    layout: wgpu::PipelineLayout,
    plain: Shader,
    pictures: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// White, for what has no picture.
    blank: wgpu::BindGroup,
    nothing: wgpu::TextureView,
    unseen: wgpu::BindGroup,
    cameras: Buffer,
    cameras_bound: wgpu::BindGroup,
    cameras_layout: wgpu::BindGroupLayout,
    /// How far apart they are in their buffer.
    stride: usize,
    vertices: Buffer,
    indices: Buffer,
    kept: HashMap<u64, Sent<Inner>>,
    sheets: HashMap<u64, Picture>,
    /// How many times this has painted.
    painting: u64,
    depth: Option<(UVec2, wgpu::TextureView)>,
    sorted: Vec<u32>,
}

fn pipeline(device: &wgpu::Device, layout: &wgpu::PipelineLayout, source: &str, depth: bool) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("guipui 2d"),
        source: wgpu::ShaderSource::Wgsl(whole(source).into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("guipui 2d"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("guipui_vertex"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Vertex::LAYOUT],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("guipui_fragment"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: FORMAT,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: depth.then(|| wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: false,
            depth_compare: wgpu::CompareFunction::Always,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState { count: SAMPLES, ..Default::default() },
        multiview: None,
        cache: None,
    })
}

fn picture(gpu: (&wgpu::Device, &wgpu::Queue), width: u32, height: u32, data: &[u8]) -> wgpu::TextureView {
    let (device, queue) = gpu;
    let size = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("guipui sheet"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let rows = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None };
    queue.write_texture(texture.as_image_copy(), data, rows, size);
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

/// What's told at once, which everything but a browser does.
fn told_already(told: impl Future<Output = Option<wgpu::Error>>) -> Option<wgpu::Error> {
    match pin!(told).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(problem) => problem,
        Poll::Pending => None,
    }
}

fn fits(gpu: &Gpu, Pixels { wide, tall, .. }: &Pixels) -> bool {
    let most = gpu.device.limits().max_texture_dimension_2d;
    let fits = *wide.max(tall) <= most && *wide.min(tall) > 0;
    if !fits {
        log::error!("A sheet of {wide} by {tall} isn't shown. This GPU has none of over {most}.");
    }
    fits
}

impl Painter {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Painter {
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let cameras_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guipui 2d camera"),
            entries: &[entry(
                0,
                wgpu::ShaderStages::VERTEX_FRAGMENT,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(size_of::<Uniform>() as u64),
                },
            )],
        });
        let pictures = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guipui 2d picture"),
            entries: &[
                entry(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let stride = (size_of::<Uniform>() as u32).next_multiple_of(device.limits().min_uniform_buffer_offset_alignment)
            as usize;
        let cameras = Buffer::new(device, wgpu::BufferUsages::UNIFORM, stride as u64 * 16);
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("guipui 2d"),
            bind_group_layouts: &[&cameras_layout, &pictures, &pictures],
            push_constant_ranges: &[],
        });
        let nothing = picture((device, queue), 1, 1, &[0; 4]);
        Painter {
            unseen: bound(device, &pictures, &sampler, &nothing),
            nothing,
            pipelines: HashMap::new(),
            layout,
            plain: plain(),
            blank: bound(device, &pictures, &sampler, &picture((device, queue), 1, 1, &[255; 4])),
            cameras_bound: cameras_bound(device, &cameras_layout, &cameras),
            vertices: Buffer::new(device, wgpu::BufferUsages::VERTEX, FIRST_BYTES),
            indices: Buffer::new(device, wgpu::BufferUsages::INDEX, FIRST_BYTES),
            pictures,
            sampler,
            cameras,
            cameras_layout,
            stride,
            kept: HashMap::new(),
            sheets: HashMap::new(),
            painting: 0,
            depth: None,
            sorted: Vec::new(),
        }
    }

    fn ready(&mut self, device: &wgpu::Device, shader: &Shader, depth: bool) {
        let known = (shader.id(), depth);
        if self.pipelines.contains_key(&known) {
            return;
        }
        let problem = shader.problem().is_some() || {
            let found = problem_in(shader.source());
            if let Some(problem) = &found {
                log::error!("a material can't be used: {problem}");
                shader.set_problem(problem.as_str());
            }
            found.is_some()
        };
        let plain = || pipeline(device, &self.layout, self.plain.source(), depth);
        let made = if problem {
            plain()
        } else {
            // Some of what a GPU refuses is only known by trying. A browser says so later, in its console.
            device.push_error_scope(wgpu::ErrorFilter::Validation);
            device.push_error_scope(wgpu::ErrorFilter::Internal);
            let made = pipeline(device, &self.layout, shader.source(), depth);
            let refused = [device.pop_error_scope(), device.pop_error_scope()].map(told_already);
            match refused.into_iter().flatten().next() {
                Some(refused) => {
                    log::error!("a material can't be used: {refused}");
                    shader.set_problem(refused.to_string());
                    plain()
                }
                None => made,
            }
        };
        self.pipelines.insert(known, made);
    }

    /// Has a sheet's pixels on the GPU. What something else draws was there before anything of this.
    fn send_sheet(&mut self, gpu: &Gpu, place: &Place, pixels: &Arc<Pixels>) {
        let sent = self.sheets.get(&pixels.id);
        if pixels.canvas.is_none()
            || sent.is_some_and(|sent| sent.painting == self.painting || sent.view == self.nothing)
        {
            return;
        }
        let view = match fits(gpu, pixels) {
            true => gpu.picture(&pixels.picture, (pixels.wide, pixels.tall), place),
            false => self.nothing.clone(),
        };
        self.bind(gpu, pixels, view);
    }

    fn bind(&mut self, gpu: &Gpu, pixels: &Arc<Pixels>, view: wgpu::TextureView) {
        let painting = self.painting;
        if let Some(sent) = self.sheets.get_mut(&pixels.id).filter(|sent| sent.view == view) {
            sent.painting = painting;
            return;
        }
        let bound = bound(gpu.device, &self.pictures, &self.sampler, &view);
        self.sheets.insert(pixels.id, Picture { owner: Arc::downgrade(pixels), painting, view, bound });
    }

    pub fn view(&mut self, gpu: &Gpu, place: &Place, pixels: &Arc<Pixels>) -> wgpu::TextureView {
        self.send_sheet(gpu, place, pixels);
        self.sheets.get(&pixels.id).map_or_else(
            || {
                log::error!(
                    "What draws itself isn't there for `raw` until `frame.shows(&sheet)` was called before it."
                );
                self.nothing.clone()
            },
            |sent| sent.view.clone(),
        )
    }

    fn send_kept(&mut self, gpu: &Gpu, kept: &Arc<Inner>) {
        self.kept.entry(kept.id).or_insert_with(|| {
            let (vertices, indices) = (cast_slice(&kept.recording.vertices), cast_slice(&kept.recording.indices));
            let filled = |bytes: &[u8], usage| {
                let mut buffer = Buffer::new(gpu.device, usage, (bytes.len() as u64).max(4));
                buffer.fill(gpu, bytes);
                buffer
            };
            Sent {
                owner: Arc::downgrade(kept),
                vertices: filled(vertices, wgpu::BufferUsages::VERTEX),
                indices: filled(indices, wgpu::BufferUsages::INDEX),
            }
        });
    }

    fn depth(&mut self, device: &wgpu::Device, size: UVec2) -> wgpu::TextureView {
        if let Some((had, view)) = &self.depth
            && *had == size
        {
            return view.clone();
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("guipui 2d depth"),
            size: wgpu::Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: SAMPLES,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.depth = Some((size, view.clone()));
        view
    }
}

fn bound(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("guipui 2d picture"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(view) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(sampler) },
        ],
    })
}

fn cameras_bound(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, cameras: &Buffer) -> wgpu::BindGroup {
    let binding = wgpu::BufferBinding {
        buffer: &cameras.buffer,
        offset: 0,
        size: wgpu::BufferSize::new(size_of::<Uniform>() as u64),
    };
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("guipui 2d camera"),
        layout,
        entries: &[wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::Buffer(binding) }],
    })
}

fn crossed([left, top, width, height]: [u32; 4], (low, high): (Vec2, Vec2)) -> [u32; 4] {
    let whole = |side: f32, from: u32, long: u32| (side.round().max(0.0) as u32).clamp(from, from + long);
    let (near_x, near_y) = (whole(low.x, left, width), whole(low.y, top, height));
    let (far_x, far_y) = (whole(high.x, left, width), whole(high.y, top, height));
    [near_x, near_y, far_x - near_x, far_y - near_y]
}

/// Every step of a recording and of what's kept in it.
struct Steps<'steps> {
    painter: &'steps mut Painter,
    gpu: &'steps Gpu<'steps>,
    place: &'steps Place<'steps>,
    uniforms: Vec<Uniform>,
    /// Where each is, by its bytes.
    known: HashMap<[u8; size_of::<Uniform>()], usize>,
    steps: Vec<Step>,
    /// Where each live picture is shown, and in which layer.
    places: Vec<(i32, Arc<Pixels>, Projection, Rect)>,
}

impl Steps<'_> {
    fn add(&mut self, recording: &Recording, from: Source, within: Outer) {
        let camera_of = |camera: Option<usize>| camera.map_or(within.camera, |at| recording.cameras[at]);
        let (size, &Place { scale, zoom, .. }) = (size_of_place(self.place), self.place);
        let seen = |camera: Option<usize>| camera_of(camera).seen(size, scale / zoom).zoomed(zoom).shifted(within.by);
        // Each clip is after the one it's within.
        let mut clips: Vec<[u32; 4]> = Vec::with_capacity(recording.clips.len());
        for clip in &recording.clips {
            let around = clip.within.map_or(within.clip, |at| clips[at]);
            clips.push(crossed(around, seen(clip.camera).covered(clip.area)));
        }
        let mut last: Option<(Option<usize>, Option<usize>, usize)> = None;
        for (State { layer, camera, clip, material: own }, what) in &recording.calls {
            let (layer, clip) = (within.layer.saturating_add(*layer), clip.map_or(within.clip, |at| clips[at]));
            if clip[2] == 0 || clip[3] == 0 {
                continue;
            }
            let material = own.map(|at| &recording.materials[at]).or(within.material);
            if let Some(pixels) = material.and_then(|material| material.picture.as_ref()) {
                self.painter.send_sheet(self.gpu, self.place, pixels);
            }
            let at = match last {
                Some((had, had_material, at)) if (had, had_material) == (*camera, *own) => at,
                _ => self.uniform(Uniform::new(
                    seen(*camera),
                    within.by,
                    material.map_or([0.0; 8], |material| material.values),
                )),
            };
            last = Some((*camera, *own, at));
            let ready = match what {
                What::Mesh { pixels, from: first, to } => {
                    if let Some(pixels) = pixels {
                        self.painter.send_sheet(self.gpu, self.place, pixels);
                        if pixels.canvas.is_none() && pixels.picture.has_panel() {
                            let corners = &recording.indices[*first as usize..*to as usize];
                            let there = places_of(pixels, &recording.vertices, corners, seen(*camera), clip);
                            let places = there.into_iter().map(|(there, part)| (layer, pixels.clone(), there, part));
                            self.places.extend(places);
                        }
                    }
                    Ready::Mesh { from, pixels: pixels.clone(), indices: *first..*to }
                }
                What::Raw(raw) => Ready::Raw(raw.clone(), seen(*camera).matrix()),
                What::Kept(placed) => {
                    let inner = &placed.kept.0;
                    self.painter.send_kept(self.gpu, inner);
                    let inside = Outer { layer, camera: camera_of(*camera), by: within.by + placed.by, clip, material };
                    self.add(&inner.recording, Source::Kept(inner.id), inside);
                    continue;
                }
            };
            self.steps.push(Step { layer, camera: at, clip, material: material.cloned(), ready });
        }
    }

    fn uniform(&mut self, uniform: Uniform) -> usize {
        *self.known.entry(cast(uniform)).or_insert_with(|| {
            self.uniforms.push(uniform);
            self.uniforms.len() - 1
        })
    }
}

/// Where the whole of a picture is on the screen, 1 wide and 1 tall, for each sprite that shows some of it, and which part
/// does.
fn places_of(
    pixels: &Pixels,
    vertices: &[Vertex],
    indices: &[u32],
    seen: Seen,
    clip: [u32; 4],
) -> Vec<(Projection, Rect)> {
    let [left, top, wide, tall] = clip.map(|side| side as f32);
    let clip = Rect::new(left / seen.size.x, top / seen.size.y, wide / seen.size.x, tall / seen.size.y);
    let size = Vec2::new(pixels.wide as f32, pixels.tall as f32);
    let up = if seen.up { -1.0 } else { 1.0 };
    let corner = |vertex: &Vertex| {
        let place = seen.screen(Vec2::from(vertex.place) + Vec2::from(vertex.offset) * up) / seen.size;
        (place, Vec2::from(vertex.at) / size)
    };
    let triangles = indices.as_chunks::<3>().0;
    // A sprite is two of them from the same corner, and one is enough.
    let before = iter::once(None).chain(triangles.iter().map(|corners| Some(corners[0])));
    let firsts = triangles.iter().zip(before).filter(|(corners, before)| *before != Some(corners[0]));
    firsts
        .map(|(corners, _)| corners.map(|at| &vertices[at as usize]))
        .filter(|corners| corners[0].kind % ADDS == PICTURE)
        .filter_map(|corners| {
            let [first, second, third] = corners.map(corner);
            let from = Mat2::from_cols(second.1 - first.1, third.1 - first.1);
            let to = Mat2::from_cols(second.0 - first.0, third.0 - first.0);
            let turn = (from.determinant().abs() > f32::EPSILON).then(|| to * from.inverse())?;
            let moved = first.0 - turn * first.1;
            let (across, down) = (turn.x_axis, turn.y_axis);
            let there = Projection([across.x, down.x, moved.x, across.y, down.y, moved.y, 0.0, 0.0, 1.0]);
            let (low, high) = (first.1.min(second.1).min(third.1), first.1.max(second.1).max(third.1));
            let part = Rect::new(low.x, low.y, high.x - low.x, high.y - low.y);
            Some((there, part.intersect(&there.inverse()?.bounds(&clip)?)))
        })
        .collect()
}

/// Puts layers in order, and together what can be drawn at once. What the frame has itself is put one after another for
/// that.
fn in_order(mut steps: Vec<Step>, indices: &[u32], sorted: &mut Vec<u32>) -> Vec<Step> {
    steps.sort_by_key(|step| step.layer);
    sorted.clear();
    let mut joined: Vec<Step> = Vec::with_capacity(steps.len());
    for mut step in steps {
        if let Ready::Mesh { from: Source::Frame, indices: range, .. } = &mut step.ready {
            let first = sorted.len() as u32;
            sorted.extend_from_slice(&indices[range.start as usize..range.end as usize]);
            *range = first..sorted.len() as u32;
        }
        if let Some(Step { camera, clip, material, ready: Ready::Mesh { from, pixels, indices }, .. }) =
            joined.last_mut()
            && let Ready::Mesh { from: next_from, pixels: next_pixels, indices: next } = &step.ready
            && (*camera, *clip, *from) == (step.camera, step.clip, *next_from)
            && *material == step.material
            && indices.end == next.start
            && joins(pixels, next_pixels.as_ref())
        {
            indices.end = next.end;
            if pixels.is_none() {
                pixels.clone_from(next_pixels);
            }
            continue;
        }
        joined.push(step);
    }
    joined
}

/// Over what's there already if it `keeps` that and has no background of its own.
pub(crate) fn paint(gpu: &Gpu, place: &Place, recording: &Recording, keeps: bool) {
    // These may be drawn with the painter too, so they come first.
    let shown: Vec<_> = recording
        .shown
        .iter()
        .filter(|pixels| fits(gpu, pixels))
        .map(|pixels| (pixels, gpu.picture(&pixels.picture, (pixels.wide, pixels.tall), place)))
        .collect();
    let painter = &mut *gpu.shared(Painter::new);
    painter.painting += 1;
    for (pixels, view) in shown {
        painter.bind(gpu, pixels, view);
    }
    painter.kept.retain(|_, sent| sent.owner.strong_count() > 0);
    painter.sheets.retain(|_, sent| sent.owner.strong_count() > 0);
    let whole = Outer {
        layer: 0,
        camera: Camera::default(),
        by: Vec2::ZERO,
        clip: [0, 0, place.width, place.height],
        material: None,
    };
    let (uniforms, steps) = (Vec::new(), Vec::new());
    let mut all =
        Steps { painter: &mut *painter, gpu, place, uniforms, known: HashMap::new(), steps, places: Vec::new() };
    all.add(recording, Source::Frame, whole);
    let Steps { uniforms, steps, mut places, .. } = all;
    places.sort_by_key(|(layer, ..)| *layer);
    places.iter().for_each(|(_, pixels, there, part)| gpu.places(&pixels.picture, *there, *part));

    let mut sorted = std::mem::take(&mut painter.sorted);
    let steps = in_order(steps, &recording.indices, &mut sorted);
    painter.vertices.fill(gpu, cast_slice(&recording.vertices));
    painter.indices.fill(gpu, cast_slice(&sorted));
    painter.sorted = sorted;
    let mut cameras = vec![0; uniforms.len() * painter.stride];
    for (slot, uniform) in cameras.chunks_exact_mut(painter.stride).zip(&uniforms) {
        slot[..size_of::<Uniform>()].copy_from_slice(bytes_of(uniform));
    }
    if painter.cameras.fill(gpu, &cameras) {
        painter.cameras_bound = cameras_bound(gpu.device, &painter.cameras_layout, &painter.cameras);
    }

    let plain = painter.plain.clone();
    let has_raw = steps.iter().any(|step| matches!(step.ready, Ready::Raw(..)));
    let depth = has_raw.then(|| painter.depth(gpu.device, UVec2::new(place.width, place.height)));
    painter.ready(gpu.device, &plain, has_raw);
    for Step { material, .. } in &steps {
        material.iter().for_each(|material| painter.ready(gpu.device, &material.shader, has_raw));
    }
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let [red, green, blue, alpha] =
        recording.background.map_or([0.0; 4], |color| color.linear_premultiplied()).map(f64::from);
    let load = match keeps && recording.background.is_none() {
        true => wgpu::LoadOp::Load,
        false => wgpu::LoadOp::Clear(wgpu::Color { r: red, g: green, b: blue, a: alpha }),
    };
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("guipui 2d"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: place.target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: depth.as_ref().map(|view| wgpu::RenderPassDepthStencilAttachment {
            view,
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
            stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
        }),
        ..Default::default()
    });
    let (mut bound_from, mut bound_program) = (None, None);
    for Step { camera, clip: [left, top, width, height], material, ready, .. } in steps {
        pass.set_scissor_rect(left, top, width, height);
        match ready {
            Ready::Raw(raw, matrix) => {
                let mut around =
                    Around { camera: matrix, width: place.width, height: place.height, painter, gpu, place };
                raw.paint(gpu, &mut pass, &mut around);
                // Whatever that left set isn't ours.
                (bound_from, bound_program) = (None, None);
                pass.set_viewport(0.0, 0.0, place.width as f32, place.height as f32, 0.0, 1.0);
            }
            Ready::Mesh { from, pixels, indices } => {
                if bound_from != Some(from) {
                    let (vertices, indices) = match from {
                        Source::Frame => (&painter.vertices, &painter.indices),
                        Source::Kept(id) => (&painter.kept[&id].vertices, &painter.kept[&id].indices),
                    };
                    pass.set_vertex_buffer(0, vertices.buffer.slice(..));
                    pass.set_index_buffer(indices.buffer.slice(..), wgpu::IndexFormat::Uint32);
                    bound_from = Some(from);
                }
                let program = material.as_ref().map_or(&plain, |material| &material.shader).id();
                if bound_program != Some(program) {
                    pass.set_pipeline(&painter.pipelines[&(program, has_raw)]);
                    bound_program = Some(program);
                }
                let bound = |pixels: Option<Arc<Pixels>>| {
                    pixels.map_or(&painter.blank, |pixels| {
                        painter.sheets.get(&pixels.id).map_or(&painter.unseen, |sent| &sent.bound)
                    })
                };
                let (picture, beside) = (bound(pixels), bound(material.and_then(|material| material.picture)));
                pass.set_bind_group(0, &painter.cameras_bound, &[(camera * painter.stride) as u32]);
                pass.set_bind_group(1, picture, &[]);
                pass.set_bind_group(2, beside, &[]);
                pass.draw_indexed(indices, 0, 0..1);
            }
        }
    }
    drop(pass);
    gpu.queue.submit([encoder.finish()]);
}
