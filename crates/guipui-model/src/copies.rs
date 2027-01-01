//! Smaller copies of a picture that changes, made on the GPU, for when it's far away.

use guipui_wgpu::draws::{FORMAT, Shown};

pub struct Copier {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    between: wgpu::Sampler,
}

/// A picture with its copies, each half as large as the last.
pub struct Copied {
    from: Shown,
    pub view: wgpu::TextureView,
    /// Each copy, and what it's made from.
    steps: Vec<(wgpu::TextureView, wgpu::BindGroup)>,
}

impl Copier {
    pub fn new(device: &wgpu::Device) -> Copier {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guipui model copies"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("guipui model copies"),
            source: wgpu::ShaderSource::Wgsl(include_str!("copies.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("guipui model copies"),
            layout: Some(&device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("guipui model copies"),
                bind_group_layouts: &[&layout],
                push_constant_ranges: &[],
            })),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("corner"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("color"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(FORMAT.into())],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });
        let between = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("guipui model copies"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Copier { pipeline, layout, between }
    }

    pub fn copied(&self, device: &wgpu::Device, queue: &wgpu::Queue, from: &Shown) -> Copied {
        let size = from.view.texture().size();
        let count = size.width.max(size.height).ilog2() + 1;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("guipui model copies"),
            size,
            mip_level_count: count,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let only = |level| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };
        let steps = (1..count)
            .map(|level| {
                let bound = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("guipui model copies"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&only(level - 1)),
                        },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.between) },
                    ],
                });
                (only(level), bound)
            })
            .collect();
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let copied = Copied { from: from.clone(), view, steps };
        self.fill(device, queue, &copied);
        copied
    }

    /// Makes them again if it was drawn since. Returns false if it's another size by now.
    pub fn renew(&self, device: &wgpu::Device, queue: &wgpu::Queue, copied: &mut Copied, from: &Shown) -> bool {
        if copied.from == *from {
            return true;
        }
        let same = copied.view.texture().size() == from.view.texture().size();
        if same {
            copied.from = from.clone();
            self.fill(device, queue, copied);
        }
        same
    }

    fn fill(&self, device: &wgpu::Device, queue: &wgpu::Queue, Copied { from, view, steps }: &Copied) {
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let (source, target) = (from.view.texture(), view.texture());
        encoder.copy_texture_to_texture(source.as_image_copy(), target.as_image_copy(), source.size());
        for (smaller, larger) in steps {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("guipui model copies"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: smaller,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, larger, &[]);
            pass.draw(0..3, 0..1);
        }
        queue.submit([encoder.finish()]);
    }
}
