//! Running shaders over elements and the window.

use std::collections::HashMap;

use guipui::paint::shader::Shader;
use guipui_gpu::mesh::Layer;
use wgpu::naga::front::wgsl::parse_str;
use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};
use wgpu::util::DeviceExt;

/// It comes after the application's own source, so that the lines a problem names are the application's.
const AROUND: &str = include_str!("effect.wgsl");
const UNCHANGED: &str = "fn effect(uv: vec2<f32>) -> vec4<f32> { return shown(uv); }";
const CORNER_FLOATS: usize = 4 + 2;

pub(crate) struct Effects {
    bindings: wgpu::BindGroupLayout,
    layout: wgpu::PipelineLayout,
    sampler: wgpu::Sampler,
    format: wgpu::TextureFormat,
    pipelines: HashMap<u64, wgpu::RenderPipeline>,
    unchanged: wgpu::RenderPipeline,
}

pub(crate) struct Placed {
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    corners: wgpu::Buffer,
}

fn whole(source: &str) -> String {
    format!("{source}\n{AROUND}")
}

/// What's wrong with the source of an `Effect`.
pub fn problem_in(source: &str) -> Option<String> {
    problem_within(source, &whole(source))
}

/// What's wrong with an application's WGSL, which `source` begins with.
pub fn problem_within(own: &str, source: &str) -> Option<String> {
    let module = match parse_str(source) {
        Ok(module) => module,
        Err(problem) => return Some(problem.emit_to_string(source)),
    };
    // wgpu would only find these as it makes a pipeline, and end the application.
    let bound = module.global_variables.iter().filter(|(_, variable)| variable.binding.is_some());
    let bound = bound.map(|(handle, _)| module.global_variables.get_span(handle));
    let overrides = module.overrides.iter().map(|(handle, _)| module.overrides.get_span(handle));
    let asks = bound.chain(overrides).find(|span| span.to_range().is_some_and(|range| range.start < own.len()));
    if let Some(span) = asks {
        let line = span.location(source).line_number;
        return Some(format!("line {line} asks for a `@group` or an `override`, which there's nothing to give"));
    }
    let checked = Validator::new(ValidationFlags::all(), Capabilities::empty()).validate(&module);
    checked.err().map(|problem| problem.emit_to_string(source))
}

fn pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    format: wgpu::TextureFormat,
    source: &str,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("guipui effect"),
        source: wgpu::ShaderSource::Wgsl(whole(source).into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("guipui effect"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("guipui_place"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: (CORNER_FLOATS * size_of::<f32>()) as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2],
            }],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("guipui_color"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview: None,
        cache: None,
    })
}

impl Effects {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Effects {
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guipui effect bindings"),
            entries: &[
                entry(
                    0,
                    fragment,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    fragment,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(2, fragment, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("guipui effect layout"),
            bind_group_layouts: &[&bindings],
            push_constant_ranges: &[],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let unchanged = pipeline(device, &layout, format, UNCHANGED);
        Effects { bindings, layout, sampler, format, pipelines: HashMap::new(), unchanged }
    }

    fn pipeline_of(&mut self, device: &wgpu::Device, shader: &Shader) -> wgpu::RenderPipeline {
        if let Some(ready) = self.pipelines.get(&shader.id()) {
            return ready.clone();
        }
        let made = match problem_in(shader.source()) {
            None => pipeline(device, &self.layout, self.format, shader.source()),
            Some(problem) => {
                log::error!("a shader can't be used: {problem}");
                shader.set_problem(problem);
                self.unchanged.clone()
            }
        };
        self.pipelines.insert(shader.id(), made.clone());
        made
    }

    pub fn placed(
        &mut self,
        device: &wgpu::Device,
        layer: &Layer,
        drawn: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Placed {
        let affected = &layer.affected;
        let pointer = affected.pointer.map_or([-1.0; 2], |pointer| [pointer.x, pointer.y]);
        let mut view: Vec<f32> = Vec::with_capacity(28);
        view.extend(layer.size);
        view.extend(pointer);
        view.extend([affected.time, layer.scale, layer.opacity, 0.0]);
        view.extend(layer.shown);
        view.extend(layer.clip);
        view.extend(affected.effect.values);
        let init = |contents: &[u8], usage: wgpu::BufferUsages| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("guipui effect"),
                contents,
                usage,
            })
        };
        let view = init(bytemuck::cast_slice(&view), wgpu::BufferUsages::UNIFORM);
        let corner = |place: usize| {
            let ([x, y, far], [across, down]) = (layer.corners[place], layer.uvs[place]);
            let (x, y) = (x / width as f32 * 2.0 - far, far - y / height as f32 * 2.0);
            [x, y, 0.0, far, across, down]
        };
        let corners: Vec<f32> = [0, 1, 2, 0, 2, 3].into_iter().flat_map(corner).collect();
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("guipui effect"),
            layout: &self.bindings,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: view.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(drawn) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
        Placed {
            pipeline: self.pipeline_of(device, &affected.effect.shader),
            group,
            corners: init(bytemuck::cast_slice(&corners), wgpu::BufferUsages::VERTEX),
        }
    }
}

impl Placed {
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.group, &[]);
        pass.set_vertex_buffer(0, self.corners.slice(..));
        pass.draw(0..6, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::{UNCHANGED, problem_in};

    #[test]
    fn a_problem_names_the_line_it_is_on() {
        assert_eq!(problem_in(UNCHANGED), None);
        let problem = problem_in("fn effect(uv: vec2<f32>) -> vec4<f32> {\n    return nothing;\n}").unwrap();
        assert!(problem.contains("nothing") && problem.contains(":2:"), "{problem}");
        assert!(problem_in("fn effect(uv: vec2<f32>) -> f32 { return 1.0; }").is_some());
        assert!(problem_in("").is_some());
    }
}
