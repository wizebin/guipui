use guipui::paint::frost::Frost;
use wgpu::util::DeviceExt;

pub(crate) struct Blur {
    bindings: wgpu::BindGroupLayout,
    shrink: wgpu::RenderPipeline,
    spread: wgpu::RenderPipeline,
}

/// What's needed to blur one part of a surface: onto the first texture, across onto the second, and down onto the first.
pub(crate) struct Blurring {
    pub blurred: wgpu::TextureView,
    between: wgpu::TextureView,
    groups: [wgpu::BindGroup; 3],
}

impl Blur {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Blur {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guipui blur bindings"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("guipui blur layout"),
            bind_group_layouts: &[&bindings],
            push_constant_ranges: &[],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("guipui blur"),
            source: wgpu::ShaderSource::Wgsl(include_str!("blur.wgsl").into()),
        });
        let pipeline = |fragment: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("guipui blur"),
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vertex"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fragment),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(format.into())],
                }),
                multiview: None,
                cache: None,
            })
        };
        let (shrink, spread) = (pipeline("shrink"), pipeline("spread"));
        Blur { bindings, shrink, spread }
    }

    pub fn ready(
        &self,
        device: &wgpu::Device,
        frost: &Frost,
        source: &wgpu::TextureView,
        [blurred, between]: [wgpu::TextureView; 2],
    ) -> Blurring {
        let group = |size: [i32; 2], along: [i32; 2], view: &wgpu::TextureView| {
            let [left, top] = frost.from;
            let whole = [left, top, frost.step, frost.reach, size[0], size[1], along[0], along[1]];
            let mut contents = bytemuck::cast_slice::<i32, u8>(&whole).to_vec();
            contents.extend(bytemuck::cast_slice::<f32, u8>(&[frost.spread, 0.0, 0.0, 0.0]));
            let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("guipui blur"),
                contents: &contents,
                usage: wgpu::BufferUsages::UNIFORM,
            });
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("guipui blur"),
                layout: &self.bindings,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: uniform.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                ],
            })
        };
        let small = [frost.width as i32, frost.height as i32];
        let groups =
            [group(frost.surface, [0, 0], source), group(small, [1, 0], &blurred), group(small, [0, 1], &between)];
        Blurring { blurred, between, groups }
    }

    pub fn run(&self, encoder: &mut wgpu::CommandEncoder, blurring: &Blurring) {
        let [shrunk, across, down] = &blurring.groups;
        let steps = [
            (&self.shrink, shrunk, &blurring.blurred),
            (&self.spread, across, &blurring.between),
            (&self.spread, down, &blurring.blurred),
        ];
        for (pipeline, group, target) in steps {
            let mut pass = crate::begin(encoder, target, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT));
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}
