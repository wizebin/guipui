//! Drawing models with a light and their shadows.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;
use std::ops::Range;
#[cfg(not(target_arch = "wasm32"))]
use std::{panic::resume_unwind, thread};

use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use glam::{Mat4, Vec3, Vec4};
use guipui::paint::{Color, srgb_to_linear};
use wgpu::util::DeviceExt;

use crate::model::{Joint, Model, Piece, Vertex};
use crate::scene::{Camera, Lens, Placed, Scene};

pub const SAMPLES: u32 = 4;
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
/// Texels across the picture of bones, and what one takes of them. A row holds whole ones.
const BONES_WIDE: u32 = 768;
const TEXELS: u32 = 3;
/// How many scenes a model can be missing from before it has to be sent again.
const KEPT: u64 = 600;
const FIELD: f32 = 0.5;
const ROOM: f32 = 1.12;
const LIGHT: Vec3 = Vec3::new(-0.45, 1.0, 0.55);

/// Which of your own things `Stage::draw_among` has room for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Among {
    /// Over the background, with the models and their shadows still to come.
    Under,
    /// Over everything that isn't nearer, or over all of it if you don't ask how far that is.
    Over,
}

/// How a model is looked at. The light stays with the viewer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Round it, in radians. 0 sees its front.
    pub turn: f32,
    /// Up from level, in radians. Its shadow only shows from above.
    pub tilt: f32,
    pub zoom: f32,
    pub background: Color,
}

impl Default for View {
    fn default() -> View {
        View { turn: 0.5, tilt: 0.25, zoom: 1.0, background: Color::BLACK }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Seen {
    project: Mat4,
    eye: [f32; 4],
    light: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Instance {
    tint: [f32; 4],
    wash: [f32; 4],
    first_bone: u32,
    glow: f32,
}

struct Sent {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    pieces: Vec<Piece>,
    corners: u32,
    /// The last scene it was in.
    seen: u64,
}

struct Layers {
    size: (u32, u32),
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

/// Everyone's bones, in a picture: a browser's graphics have nothing else that's big enough.
struct Bones {
    texture: wgpu::Texture,
    bound: wgpu::BindGroup,
}

impl Bones {
    fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout, seen: &wgpu::Buffer, tall: u32) -> Bones {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("guipui model bones"),
            size: wgpu::Extent3d { width: BONES_WIDE, height: tall, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba32Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("guipui model"),
            layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: seen.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&view) },
            ],
        });
        Bones { texture, bound }
    }
}

/// Instances next to each other of the same model.
struct Run {
    model: u64,
    instances: Range<u32>,
    faded: bool,
}

#[derive(Default)]
struct Ready {
    solid: Vec<Run>,
    shadows: Vec<Run>,
    clear: Vec<Run>,
}

/// Draws models with wgpu. What's sent of each is kept while it's in use, so keep the models and not copies read again.
pub struct Stage {
    format: wgpu::TextureFormat,
    solid: [wgpu::RenderPipeline; 2],
    clear: [wgpu::RenderPipeline; 2],
    shadow: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    seen: wgpu::Buffer,
    bones: Bones,
    instances: wgpu::Buffer,
    sent: HashMap<u64, Sent>,
    layers: Option<Layers>,
    ready: Ready,
    scenes: u64,
}

impl Stage {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Stage {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("guipui model"),
            source: wgpu::ShaderSource::Wgsl(include_str!("model.wgsl").into()),
        });
        let seen = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("guipui model scene"),
            size: size_of::<Seen>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guipui model"),
            entries: &[
                entry(
                    0,
                    wgpu::ShaderStages::VERTEX_FRAGMENT,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::ShaderStages::VERTEX,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let bones = Bones::new(device, &layout, &seen, 1);
        let shape = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("guipui model"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let made = |kind: Kind| pipeline(device, &shape, &shader, format, kind);
        let [solid, solid_both, clear, clear_both, shadow] = side_by_side(
            [
                Kind::Solid { both_sides: false },
                Kind::Solid { both_sides: true },
                Kind::Clear { both_sides: false },
                Kind::Clear { both_sides: true },
                Kind::Shadow,
            ],
            made,
        );
        Stage {
            format,
            solid: [solid, solid_both],
            clear: [clear, clear_both],
            shadow,
            layout,
            seen,
            bones,
            instances: instance_buffer(device, 64),
            sent: HashMap::new(),
            layers: None,
            ready: Ready::default(),
            scenes: 0,
        }
    }

    /// One model by itself, as large as fits.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        size: (u32, u32),
        model: &Model,
        pose: &[Joint],
        view: &View,
    ) {
        let models = [Placed::new(model, pose)];
        self.draw_scene(
            device,
            queue,
            target,
            size,
            &alone(model, view, &models, size.0 as f32 / size.1.max(1) as f32),
        );
    }

    /// Every model of a scene, over its background.
    pub fn draw_scene(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        (width, height): (u32, u32),
        scene: &Scene,
    ) {
        self.draw_among(device, queue, target, (width, height), scene, |_, _| {});
    }

    /// As `draw_scene`, with things of your own under the models and over them. `own` is called once for each, to draw into
    /// a pass that `paint` says more of.
    pub fn draw_among(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        (width, height): (u32, u32),
        scene: &Scene,
        mut own: impl FnMut(&mut wgpu::RenderPass, Among),
    ) {
        self.prepare(device, queue, (width, height), scene);
        if self.layers.as_ref().is_none_or(|layers| layers.size != (width, height)) {
            self.layers = Some(Layers {
                size: (width, height),
                color: layer(device, self.format, width, height),
                depth: layer(device, DEPTH, width, height),
            });
        }
        let Some(layers) = &self.layers else { return };
        let Color { red, green, blue, alpha } = scene.background;
        let [red, green, blue] = [red, green, blue].map(|channel| f64::from(srgb_to_linear(channel) * alpha));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("guipui model"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &layers.color,
                depth_slice: None,
                resolve_target: Some(target),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r: red, g: green, b: blue, a: f64::from(alpha) }),
                    store: wgpu::StoreOp::Discard,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &layers.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard }),
            }),
            ..Default::default()
        });
        own(&mut pass, Among::Under);
        self.paint(&mut pass);
        own(&mut pass, Among::Over);
        drop(pass);
        queue.submit([encoder.finish()]);
    }

    /// Sends what a scene needs, for `paint` to draw among things of your own.
    pub fn prepare(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, (width, height): (u32, u32), scene: &Scene) {
        self.scenes += 1;
        let camera = &scene.camera;
        let project = camera.matrix(width as f32 / height.max(1) as f32);
        let eye = match camera.lens {
            Lens::Deep(_) => camera.eye.extend(1.0),
            Lens::Flat(_) | Lens::Board(_) => (camera.eye - camera.toward).normalize_or(Vec3::Y).extend(0.0),
        };
        let light = scene.light.normalize_or(Vec3::Y);
        let ground = scene.ground.filter(|_| light.y > 0.0);
        let seen = Seen { project, eye: eye.to_array(), light: light.extend(ground.unwrap_or_default()).to_array() };
        queue.write_buffer(&self.seen, 0, bytes_of(&seen));

        let sides = sides(&project);
        let shown = |(middle, reach): (Vec3, f32)| sides.iter().all(|side| side.dot(middle.extend(1.0)) >= -reach);
        let falls = |(middle, reach): (Vec3, f32)| {
            let Some(ground) = ground else { return false };
            let down = ((middle.y - ground) / light.y).max(0.0);
            shown((middle - light * down, reach / light.y))
        };
        let most = (device.limits().max_texture_dimension_2d * BONES_WIDE / TEXELS) as usize;
        let mut rows: Vec<[Vec4; 3]> = Vec::new();
        let mut first_bones = Vec::with_capacity(scene.models.len());
        for placed in scene.models {
            let ball = placed.ball();
            let (here, shadow) = (shown(ball), placed.shadow && falls(ball));
            if !(here || shadow) || rows.len() + placed.model.parts() > most || placed.model.pieces.is_empty() {
                continue;
            }
            self.send(device, placed.model);
            first_bones.push((placed, rows.len() as u32, here, shadow));
            let whole = placed.matrix();
            rows.extend(placed.model.bones(placed.pose).into_iter().map(|bone| {
                let across = (whole * bone).transpose();
                [across.x_axis, across.y_axis, across.z_axis]
            }));
        }
        self.send_bones(device, queue, rows);

        let mut instances: Vec<Instance> = Vec::new();
        let mut ready = Ready::default();
        let mut add = |runs: &mut Vec<Run>, placed: &Placed, first_bone: u32| {
            let [tint, wash] = [placed.tint, placed.wash].map(|Color { red, green, blue, alpha }| {
                [srgb_to_linear(red), srgb_to_linear(green), srgb_to_linear(blue), alpha]
            });
            let place = instances.len() as u32;
            instances.push(Instance { tint, wash, first_bone, glow: placed.glow });
            let (model, faded) = (placed.model.id, placed.tint.alpha < 1.0);
            match runs.last_mut() {
                Some(run) if run.model == model && run.faded == faded => run.instances.end = place + 1,
                _ => runs.push(Run { model, instances: place..place + 1, faded }),
            }
        };
        first_bones.sort_by_key(|(placed, ..)| (placed.model.id, placed.tint.alpha < 1.0));
        for (placed, first_bone, here, _) in &first_bones {
            if *here && placed.tint.alpha >= 1.0 && placed.model.pieces.iter().any(|piece| !piece.blended) {
                add(&mut ready.solid, placed, *first_bone);
            }
        }
        for (placed, first_bone, _, shadow) in &first_bones {
            if *shadow {
                add(&mut ready.shadows, placed, *first_bone);
            }
        }
        // Each shows what's behind it, which has to be there already.
        let clear = |placed: &Placed| placed.tint.alpha < 1.0 || placed.model.pieces.iter().any(|piece| piece.blended);
        first_bones.retain(|(placed, _, here, _)| *here && clear(placed));
        let near = |placed: &Placed| (project * placed.ball().0.extend(1.0)).w;
        let flat = |placed: &Placed| (project * placed.ball().0.extend(1.0)).z;
        first_bones.sort_by(|(one, ..), (two, ..)| {
            near(two).total_cmp(&near(one)).then_with(|| flat(two).total_cmp(&flat(one)))
        });
        for (placed, first_bone, ..) in &first_bones {
            add(&mut ready.clear, placed, *first_bone);
        }
        self.ready = ready;
        if self.instances.size() < size_of_val(&instances[..]) as u64 {
            self.instances = instance_buffer(device, instances.len().next_power_of_two());
        }
        queue.write_buffer(&self.instances, 0, cast_slice(&instances));
        let now = self.scenes;
        self.sent.retain(|_, sent| now - sent.seen < KEPT);
    }

    /// Draws what was prepared, into a pass with a target of the format this was made for, a depth of `DEPTH`, and
    /// `SAMPLES` samples. Shadows count how often they cover the ground in its stencil, which has to be 0.
    pub fn paint(&self, pass: &mut wgpu::RenderPass) {
        pass.set_bind_group(0, &self.bones.bound, &[]);
        pass.set_vertex_buffer(1, self.instances.slice(..));
        for run in &self.ready.solid {
            let Some(sent) = self.held(pass, run) else { continue };
            for piece in sent.pieces.iter().filter(|piece| !piece.blended) {
                pass.set_pipeline(&self.solid[usize::from(piece.both_sides)]);
                pass.draw_indexed(piece.indices.clone(), 0, 0..run.instances.len() as u32);
            }
        }
        pass.set_pipeline(&self.shadow);
        pass.set_stencil_reference(0);
        for run in &self.ready.shadows {
            let Some(sent) = self.held(pass, run) else { continue };
            pass.draw_indexed(0..sent.corners, 0, 0..run.instances.len() as u32);
        }
        for run in &self.ready.clear {
            let Some(sent) = self.held(pass, run) else { continue };
            for piece in sent.pieces.iter().filter(|piece| piece.blended || run.faded) {
                pass.set_pipeline(&self.clear[usize::from(piece.both_sides)]);
                pass.draw_indexed(piece.indices.clone(), 0, 0..run.instances.len() as u32);
            }
        }
    }

    /// A browser can't start from an instance other than the first, so the buffer does.
    fn held(&self, pass: &mut wgpu::RenderPass, run: &Run) -> Option<&Sent> {
        let sent = self.sent.get(&run.model)?;
        pass.set_vertex_buffer(0, sent.vertices.slice(..));
        pass.set_vertex_buffer(
            1,
            self.instances.slice(u64::from(run.instances.start) * size_of::<Instance>() as u64..),
        );
        pass.set_index_buffer(sent.indices.slice(..), wgpu::IndexFormat::Uint32);
        Some(sent)
    }

    fn send(&mut self, device: &wgpu::Device, model: &Model) {
        let sent = self.sent.entry(model.id).or_insert_with(|| {
            let buffer = |contents: &[u8], usage| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("guipui model"),
                    contents,
                    usage,
                })
            };
            Sent {
                vertices: buffer(cast_slice(&model.vertices), wgpu::BufferUsages::VERTEX),
                indices: buffer(cast_slice(&model.indices), wgpu::BufferUsages::INDEX),
                pieces: model.pieces.clone(),
                corners: model.indices.len() as u32,
                seen: 0,
            }
        });
        sent.seen = self.scenes;
    }

    fn send_bones(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, mut rows: Vec<[Vec4; 3]>) {
        let tall = (rows.len() as u32 * TEXELS).div_ceil(BONES_WIDE);
        if tall == 0 {
            return;
        }
        if self.bones.texture.height() < tall {
            let most = device.limits().max_texture_dimension_2d;
            self.bones = Bones::new(device, &self.layout, &self.seen, tall.next_power_of_two().min(most));
        }
        rows.resize((tall * BONES_WIDE / TEXELS) as usize, [Vec4::ZERO; 3]);
        queue.write_texture(
            self.bones.texture.as_image_copy(),
            cast_slice(&rows),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(BONES_WIDE * size_of::<Vec4>() as u32),
                rows_per_image: None,
            },
            wgpu::Extent3d { width: BONES_WIDE, height: tall, depth_or_array_layers: 1 },
        );
    }
}

/// Each takes a phone several frames.
#[cfg(not(target_arch = "wasm32"))]
fn side_by_side<const COUNT: usize>(
    kinds: [Kind; COUNT],
    make: impl Fn(Kind) -> wgpu::RenderPipeline + Sync,
) -> [wgpu::RenderPipeline; COUNT] {
    thread::scope(|scope| {
        let making = kinds.map(|kind| {
            scope.spawn({
                let make = &make;
                move || make(kind)
            })
        });
        making.map(|made| made.join().unwrap_or_else(|panic| resume_unwind(panic)))
    })
}

/// A page has only the one thread.
#[cfg(target_arch = "wasm32")]
fn side_by_side<const COUNT: usize>(
    kinds: [Kind; COUNT],
    make: impl Fn(Kind) -> wgpu::RenderPipeline,
) -> [wgpu::RenderPipeline; COUNT] {
    kinds.map(make)
}

fn instance_buffer(device: &wgpu::Device, count: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("guipui model instances"),
        size: (count * size_of::<Instance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// What's in view is on the inner side of each of these.
fn sides(project: &Mat4) -> [Vec4; 5] {
    let rows = project.transpose();
    [
        rows.w_axis + rows.x_axis,
        rows.w_axis - rows.x_axis,
        rows.w_axis + rows.y_axis,
        rows.w_axis - rows.y_axis,
        rows.w_axis - rows.z_axis,
    ]
    .map(|side| side / side.truncate().length().max(f32::MIN_POSITIVE))
}

fn alone<'scene>(model: &Model, view: &View, models: &'scene [Placed<'scene>], aspect: f32) -> Scene<'scene> {
    let (low, high) = model.bounds();
    let (middle, radius) = ((low + high) * 0.5, ((high - low).length() * 0.5).max(1e-3) * ROOM);
    let narrow = (FIELD * 0.5).tan() * aspect.min(1.0);
    let away = radius / narrow.atan().sin() / view.zoom.max(0.05);
    let tilt = view.tilt.clamp(-FRAC_PI_2 + 0.01, FRAC_PI_2 - 0.01);
    let round = Mat4::from_rotation_y(view.turn);
    let from = round.transform_vector3(Vec3::new(0.0, tilt.sin(), tilt.cos()));
    let near = (away - radius * 3.0).max(away * 0.02);
    let far = away + radius * 6.0;
    let camera = Camera { near, far, ..Camera::new(middle + from * away, middle).lens(Lens::Deep(FIELD)) };
    Scene {
        light: round.transform_vector3(LIGHT),
        ground: (view.tilt > 0.0).then_some(low.y),
        background: view.background,
        ..Scene::new(camera, models)
    }
}

fn layer(device: &wgpu::Device, format: wgpu::TextureFormat, width: u32, height: u32) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("guipui model layer"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: SAMPLES,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Solid { both_sides: bool },
    Clear { both_sides: bool },
    Shadow,
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    kind: Kind,
) -> wgpu::RenderPipeline {
    let (corner, color) =
        if kind == Kind::Shadow { ("shadow_corner", "shadow_color") } else { ("model_corner", "model_color") };
    let both_sides = !matches!(kind, Kind::Solid { both_sides: false } | Kind::Clear { both_sides: false });
    let solid = matches!(kind, Kind::Solid { .. });
    // The ground is covered once however many parts fall on it, so its shadow is as dark all over.
    let covered = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Equal,
        pass_op: wgpu::StencilOperation::IncrementClamp,
        ..Default::default()
    };
    let stencil = match kind {
        Kind::Shadow => wgpu::StencilState { front: covered, back: covered, read_mask: 0xff, write_mask: 0xff },
        _ => wgpu::StencilState::default(),
    };
    let blend = wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::SrcAlpha,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        },
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("guipui model"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(corner),
            compilation_options: Default::default(),
            buffers: &[
                wgpu::VertexBufferLayout {
                    array_stride: size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Uint16x4, 4 => Float32x4, 5 => Float32x3,
                        6 => Float32x2
                    ],
                },
                wgpu::VertexBufferLayout {
                    array_stride: size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![8 => Float32x4, 9 => Float32x4, 7 => Uint32, 10 => Float32],
                },
            ],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(color),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: (!solid).then_some(blend),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState { cull_mode: (!both_sides).then_some(wgpu::Face::Back), ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH,
            depth_write_enabled: solid,
            depth_compare: wgpu::CompareFunction::LessEqual,
            stencil,
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState { count: SAMPLES, ..Default::default() },
        multiview: None,
        cache: None,
    })
}
