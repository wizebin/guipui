//! Drawing a model with a light and a shadow.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use bytemuck::{Pod, Zeroable, bytes_of, cast_slice};
use glam::{Mat4, Vec3};
use guipui::paint::{Color, srgb_to_linear};
use wgpu::util::DeviceExt;

use crate::model::{Joint, MOST_BONES, Model, Vertex};

const SAMPLES: u32 = 4;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
const FIELD: f32 = 0.5;
const ROOM: f32 = 1.12;
const LIGHT: Vec3 = Vec3::new(-0.45, 1.0, 0.55);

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
struct Scene {
    project: Mat4,
    eye: [f32; 4],
    light: [f32; 4],
}

struct Sent {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
}

struct Layers {
    size: (u32, u32),
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
}

/// Draws models with wgpu. What's sent of each is kept, so keep the models and not copies read again.
pub struct Stage {
    format: wgpu::TextureFormat,
    solid: [wgpu::RenderPipeline; 2],
    clear: [wgpu::RenderPipeline; 2],
    shadow: wgpu::RenderPipeline,
    scene: wgpu::Buffer,
    bones: wgpu::Buffer,
    bound: wgpu::BindGroup,
    sent: HashMap<u64, Sent>,
    layers: Option<Layers>,
}

impl Stage {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Stage {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("guipui model"),
            source: wgpu::ShaderSource::Wgsl(include_str!("model.wgsl").into()),
        });
        let buffer = |label, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let scene = buffer("guipui model scene", size_of::<Scene>());
        let bones = buffer("guipui model bones", size_of::<Mat4>() * MOST_BONES);
        let entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let shape = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guipui model"),
            entries: &[entry(0), entry(1)],
        });
        let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("guipui model"),
            layout: &shape,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: scene.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: bones.as_entire_binding() },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("guipui model"),
            bind_group_layouts: &[&shape],
            push_constant_ranges: &[],
        });
        let made = |kind: Kind| pipeline(device, &layout, &shader, format, kind);
        Stage {
            format,
            solid: [false, true].map(|both_sides| made(Kind::Solid { both_sides })),
            clear: [false, true].map(|both_sides| made(Kind::Clear { both_sides })),
            shadow: made(Kind::Shadow),
            scene,
            bones,
            bound,
            sent: HashMap::new(),
            layers: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &wgpu::TextureView,
        (width, height): (u32, u32),
        model: &Model,
        pose: &[Joint],
        view: &View,
    ) {
        let bones = model.bones(pose);
        queue.write_buffer(&self.bones, 0, cast_slice(&bones));
        queue.write_buffer(&self.scene, 0, bytes_of(&seen(model, view, width as f32 / height.max(1) as f32)));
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
            }
        });
        if self.layers.as_ref().is_none_or(|layers| layers.size != (width, height)) {
            self.layers = Some(Layers {
                size: (width, height),
                color: layer(device, self.format, width, height),
                depth: layer(device, DEPTH, width, height),
            });
        }
        let Some(layers) = &self.layers else { return };
        let behind = [view.background.red, view.background.green, view.background.blue];
        let [red, green, blue] = behind.map(|channel| f64::from(srgb_to_linear(channel)));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("guipui model"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &layers.color,
                depth_slice: None,
                resolve_target: Some(target),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color { r: red, g: green, b: blue, a: 1.0 }),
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
        pass.set_bind_group(0, &self.bound, &[]);
        pass.set_vertex_buffer(0, sent.vertices.slice(..));
        pass.set_index_buffer(sent.indices.slice(..), wgpu::IndexFormat::Uint32);
        for piece in model.pieces.iter().filter(|piece| !piece.blended) {
            pass.set_pipeline(&self.solid[usize::from(piece.both_sides)]);
            pass.draw_indexed(piece.indices.clone(), 0, 0..1);
        }
        if view.tilt > 0.0 {
            pass.set_pipeline(&self.shadow);
            pass.set_stencil_reference(0);
            pass.draw_indexed(0..model.indices.len() as u32, 0, 0..1);
        }
        for piece in model.pieces.iter().filter(|piece| piece.blended) {
            pass.set_pipeline(&self.clear[usize::from(piece.both_sides)]);
            pass.draw_indexed(piece.indices.clone(), 0, 0..1);
        }
        drop(pass);
        queue.submit([encoder.finish()]);
    }
}

fn seen(model: &Model, view: &View, aspect: f32) -> Scene {
    let (low, high) = model.bounds();
    let (middle, radius) = ((low + high) * 0.5, ((high - low).length() * 0.5).max(1e-3) * ROOM);
    let narrow = (FIELD * 0.5).tan() * aspect.min(1.0);
    let away = radius / narrow.atan().sin() / view.zoom.max(0.05);
    let tilt = view.tilt.clamp(-FRAC_PI_2 + 0.01, FRAC_PI_2 - 0.01);
    let round = Mat4::from_rotation_y(view.turn);
    let from = round.transform_vector3(Vec3::new(0.0, tilt.sin(), tilt.cos()));
    let eye = middle + from * away;
    let near = (away - radius * 3.0).max(away * 0.02);
    let project =
        Mat4::perspective_rh(FIELD, aspect, near, away + radius * 6.0) * Mat4::look_at_rh(eye, middle, Vec3::Y);
    let light = round.transform_vector3(LIGHT).normalize();
    Scene { project, eye: eye.extend(1.0).to_array(), light: light.extend(low.y).to_array() }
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
            src_factor: wgpu::BlendFactor::Zero,
            dst_factor: wgpu::BlendFactor::One,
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
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Uint16x4, 4 => Float32x4, 5 => Float32x3,
                    6 => Float32x2
                ],
            }],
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
