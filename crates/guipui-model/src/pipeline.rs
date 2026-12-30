//! The ways there are of drawing a model.

#[cfg(not(target_arch = "wasm32"))]
use std::{panic::resume_unwind, thread};

use crate::instance::Instance;
use crate::stage::DEPTH;
use crate::vertex::Vertex;

pub const SUN_DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The stencil counts shadows on the ground in all but its last bit, which says where something outlined is hidden.
const HIDDEN: u32 = 0x80;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Solid {
        both_sides: bool,
        rich: bool,
        holed: bool,
    },
    Through {
        both_sides: bool,
    },
    Adds {
        both_sides: bool,
    },
    /// A shadow on level ground.
    Ground,
    /// What the sun sees.
    Cast {
        both_sides: bool,
        holed: bool,
    },
    /// Finds where something outlined is hidden.
    Hidden,
    /// Forgets how far away what hides it is.
    Furthest,
    /// Finds which of its surfaces is nearest.
    Nearest,
    Outline,
}

impl Kind {
    pub fn all() -> impl Iterator<Item = Kind> {
        let sides = [false, true];
        let solid = sides.into_iter().flat_map(|both_sides| {
            [(false, false), (true, false), (true, true)].map(|(rich, holed)| Kind::Solid { both_sides, rich, holed })
        });
        let clear = sides.into_iter().flat_map(|both_sides| [Kind::Through { both_sides }, Kind::Adds { both_sides }]);
        let cast = sides.into_iter().flat_map(move |both_sides| sides.map(|holed| Kind::Cast { both_sides, holed }));
        let rest = [Kind::Ground, Kind::Hidden, Kind::Furthest, Kind::Nearest, Kind::Outline];
        solid.chain(clear).chain(cast).chain(rest)
    }

    pub fn is_lit(self) -> bool {
        matches!(self, Kind::Solid { .. } | Kind::Through { .. } | Kind::Adds { .. })
    }
}

/// What pipelines are made from.
pub struct Maker {
    lit: wgpu::PipelineLayout,
    plain: wgpu::PipelineLayout,
    pub format: wgpu::TextureFormat,
    pub samples: u32,
}

impl Maker {
    /// The groups are the scene's, a model's and what the sun sees.
    pub fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        samples: u32,
        groups: [&wgpu::BindGroupLayout; 3],
    ) -> Maker {
        let layout = |groups: &[&wgpu::BindGroupLayout]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("guipui model"),
                bind_group_layouts: groups,
                push_constant_ranges: &[],
            })
        };
        Maker { lit: layout(&groups), plain: layout(&groups[..2]), format, samples }
    }

    /// Each takes a phone several frames, so they're made at once.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn make(&self, device: &wgpu::Device, kinds: &[Kind]) -> Vec<wgpu::RenderPipeline> {
        if let [kind] = kinds {
            return vec![self.made(device, *kind)];
        }
        thread::scope(|scope| {
            let making: Vec<_> = kinds.iter().map(|kind| scope.spawn(|| self.made(device, *kind))).collect();
            making.into_iter().map(|made| made.join().unwrap_or_else(|panic| resume_unwind(panic))).collect()
        })
    }

    /// A page has only the one thread.
    #[cfg(target_arch = "wasm32")]
    pub fn make(&self, device: &wgpu::Device, kinds: &[Kind]) -> Vec<wgpu::RenderPipeline> {
        kinds.iter().map(|kind| self.made(device, *kind)).collect()
    }

    fn made(&self, device: &wgpu::Device, kind: Kind) -> wgpu::RenderPipeline {
        let (corner, color) = match kind {
            Kind::Solid { .. } | Kind::Through { .. } | Kind::Adds { .. } => ("model_corner", Some("model_color")),
            Kind::Ground => ("ground_corner", Some("ground_color")),
            Kind::Cast { holed, .. } => ("cast_corner", holed.then_some("cast_color")),
            Kind::Hidden | Kind::Nearest | Kind::Outline => ("model_corner", Some("outline_color")),
            Kind::Furthest => ("furthest_corner", Some("ground_color")),
        };
        let is = |yes: bool| f64::from(u8::from(yes));
        let clear = matches!(kind, Kind::Through { .. } | Kind::Adds { .. });
        let constants = [
            ("rich", is(clear || matches!(kind, Kind::Solid { rich: true, .. }))),
            ("holed", is(clear || matches!(kind, Kind::Solid { holed: true, .. }))),
            ("clear", is(clear)),
            ("adds", is(matches!(kind, Kind::Adds { .. }))),
            ("nudge", if kind == Kind::Hidden { 0.05 } else { 0.0 }),
        ];
        let options =
            wgpu::PipelineCompilationOptions { constants: &constants, zero_initialize_workgroup_memory: false };
        let culled = matches!(
            kind,
            Kind::Solid { both_sides: false, .. }
                | Kind::Through { both_sides: false }
                | Kind::Adds { both_sides: false }
                | Kind::Cast { both_sides: false, .. }
        );
        let unseen = matches!(kind, Kind::Hidden | Kind::Furthest | Kind::Nearest);
        let target = wgpu::ColorTargetState {
            format: self.format,
            blend: blend(kind),
            write_mask: if unseen { wgpu::ColorWrites::empty() } else { wgpu::ColorWrites::ALL },
        };
        let targets = [Some(target)];
        let is_cast = matches!(kind, Kind::Cast { .. });
        // Its own, as wgpu's WebGL takes two pipelines of one module for the same whatever their constants are.
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("guipui model"),
            source: wgpu::ShaderSource::Wgsl(include_str!("model.wgsl").into()),
        });
        let buffers = [
            wgpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x3, 1 => Snorm16x4, 2 => Snorm8x4, 3 => Float16x4, 4 => Float16x4, 5 => Unorm8x4,
                    6 => Float32x2, 7 => Uint8x4, 8 => Unorm16x4, 9 => Uint32
                ],
            },
            wgpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    10 => Float32x4, 11 => Float32x4, 12 => Uint32x4, 13 => Uint32x4
                ],
            },
        ];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("guipui model"),
            layout: Some(if kind.is_lit() { &self.lit } else { &self.plain }),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(corner),
                compilation_options: options.clone(),
                buffers: if kind == Kind::Furthest { &[] } else { &buffers },
            },
            fragment: color.map(|color| wgpu::FragmentState {
                module: &shader,
                entry_point: Some(color),
                compilation_options: options,
                targets: if is_cast { &[] } else { &targets },
            }),
            primitive: wgpu::PrimitiveState { cull_mode: culled.then_some(wgpu::Face::Back), ..Default::default() },
            depth_stencil: Some(depth(kind)),
            multisample: wgpu::MultisampleState { count: if is_cast { 1 } else { self.samples }, ..Default::default() },
            multiview: None,
            cache: None,
        })
    }
}

fn blend(kind: Kind) -> Option<wgpu::BlendState> {
    let add =
        |src_factor, dst_factor| wgpu::BlendComponent { src_factor, dst_factor, operation: wgpu::BlendOperation::Add };
    let rest = wgpu::BlendFactor::OneMinusSrcAlpha;
    let one = wgpu::BlendFactor::One;
    match kind {
        Kind::Solid { .. } => None,
        Kind::Adds { .. } => Some(wgpu::BlendState { color: add(one, one), alpha: add(wgpu::BlendFactor::Zero, one) }),
        _ => Some(wgpu::BlendState { color: add(wgpu::BlendFactor::SrcAlpha, rest), alpha: add(one, rest) }),
    }
}

fn depth(kind: Kind) -> wgpu::DepthStencilState {
    use wgpu::{CompareFunction, StencilOperation};
    let face = |compare, pass_op| wgpu::StencilFaceState { compare, pass_op, ..Default::default() };
    let both = |face, read_mask, write_mask| wgpu::StencilState { front: face, back: face, read_mask, write_mask };
    let where_hidden = both(face(CompareFunction::Equal, StencilOperation::Keep), HIDDEN, 0);
    let stencil = match kind {
        // The ground is covered once however many parts fall on it, so its shadow is as dark all over.
        Kind::Ground => both(face(CompareFunction::Equal, StencilOperation::IncrementClamp), !HIDDEN & 0xff, 0x7f),
        Kind::Hidden => both(face(CompareFunction::Always, StencilOperation::Replace), HIDDEN, HIDDEN),
        Kind::Furthest | Kind::Nearest | Kind::Outline => where_hidden,
        _ => wgpu::StencilState::default(),
    };
    let depth_compare = match kind {
        Kind::Hidden => CompareFunction::Greater,
        Kind::Furthest => CompareFunction::Always,
        _ => CompareFunction::LessEqual,
    };
    let is_cast = matches!(kind, Kind::Cast { .. });
    let writes = is_cast || matches!(kind, Kind::Solid { .. } | Kind::Furthest | Kind::Nearest);
    // Steep slopes are the ones that shade themselves.
    let bias = wgpu::DepthBiasState { constant: 1, slope_scale: 1.5, clamp: 0.0 };
    wgpu::DepthStencilState {
        format: if is_cast { SUN_DEPTH } else { DEPTH },
        depth_write_enabled: writes,
        depth_compare,
        stencil,
        bias: if is_cast { bias } else { wgpu::DepthBiasState::default() },
    }
}

/// What the stencil is compared with, or set to.
pub fn stencil_of(kind: Kind) -> u32 {
    match kind {
        Kind::Hidden | Kind::Furthest | Kind::Nearest | Kind::Outline => HIDDEN,
        _ => 0,
    }
}
