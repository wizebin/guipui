//! Draws guipui display lists with wgpu alone.

mod blur;
pub mod draws;
pub mod effects;

use std::collections::HashMap;
use std::sync::Arc;

use guipui::paint::canvas::Canvas;
use guipui::paint::display::DrawCommand;
use guipui::paint::image::{ImageId, Pixmap};
use guipui::paint::raster::PixelRect;
use guipui::paint::{Blend, Color};
use guipui::profile::{self, Phase};
use guipui::text::fonts::Fonts;
use guipui_gpu::SHADER;
use guipui_gpu::atlas::{ATLAS_LIMIT, ATLAS_SIZE, Atlas};
use guipui_gpu::mesh::{AtlasFull, Batch, Overflow, Packed, Step, TextureKey, build};

use crate::blur::{Blur, Blurring};
use crate::draws::{Refreshed, Targets};
use crate::effects::{Effects, Placed};

const FIRST_BUFFER: u64 = 1 << 16;
const VERTEX_FLOATS: usize = 3 + 2 + 4 + 4 + 4 + 16 + 2 + 4 + 4;

fn shader_source() -> String {
    SHADER.replace("#{MATERIAL_BIND_GROUP}", "0")
}

struct Texture {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

/// What to draw and how large, in pixels of the target.
#[derive(Clone, Copy)]
pub struct Drawing<'drawing> {
    pub commands: &'drawing [DrawCommand],
    pub fonts: &'drawing Fonts,
    pub width: u32,
    pub height: u32,
    /// How many of those pixels there are to each of the interface's.
    pub scale: f32,
    /// None draws over what's there.
    pub clear: Option<Color>,
}

/// A buffer that's kept from one frame to the next, and made again only when it's too small.
struct Kept {
    buffer: wgpu::Buffer,
    usage: wgpu::BufferUsages,
}

impl Kept {
    fn new(device: &wgpu::Device, usage: wgpu::BufferUsages) -> Kept {
        let usage = usage | wgpu::BufferUsages::COPY_DST;
        Kept { buffer: Kept::sized(device, usage, FIRST_BUFFER), usage }
    }

    fn sized(device: &wgpu::Device, usage: wgpu::BufferUsages, size: u64) -> wgpu::Buffer {
        let label = Some("guipui buffer");
        device.create_buffer(&wgpu::BufferDescriptor { label, size, usage, mapped_at_creation: false })
    }

    fn write(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, contents: &[u8]) {
        let size = contents.len() as u64;
        if size > self.buffer.size() {
            let room = size.next_power_of_two().min(device.limits().max_buffer_size).max(size);
            self.buffer = Kept::sized(device, self.usage, room);
        }
        if size > 0 {
            queue.write_buffer(&self.buffer, 0, contents);
        }
    }
}

type Views = HashMap<TextureKey, wgpu::TextureView>;
/// What a batch that shows this picture, or none, is drawn with, and the picture that holds on to.
type Groups = HashMap<Option<TextureKey>, (wgpu::BindGroup, Option<wgpu::TextureView>)>;

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    shapes: Shapes,
    puts: HashMap<Put, wgpu::RenderPipeline>,
    blur: Option<Blur>,
    white: Texture,
    layer_textures: LayerTextures,
    bindings: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    repeating: wgpu::Sampler,
    atlas: Atlas,
    atlas_texture: Texture,
    blank: Texture,
    pictures: Views,
    groups: Groups,
    vertices: Vec<f32>,
    indices: Vec<u32>,
    vertex_buffer: Kept,
    index_buffer: Kept,
    packed: Packed,
    effects: Option<Effects>,
    targets: Targets,
    format: wgpu::TextureFormat,
}

fn make_texture(device: &wgpu::Device, width: u32, height: u32) -> Texture {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("guipui texture"),
        size: wgpu::Extent3d { width: width.max(1), height: height.max(1), depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    Texture { texture, view }
}

fn write_pixels(queue: &wgpu::Queue, texture: &wgpu::Texture, x: u32, y: u32, width: u32, height: u32, pixels: &[u8]) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d { x, y, z: 0 },
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None },
        wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
    );
}

fn write_part(queue: &wgpu::Queue, texture: &wgpu::Texture, part: PixelRect, pixels: &[u8]) {
    let PixelRect { left, top, right, bottom } = part;
    let [x, y, width, height] = [left, top, right - left, bottom - top].map(|side| side as u32);
    write_pixels(queue, texture, x, y, width, height, pixels);
}

/// How a batch goes onto what's there.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Put {
    Blend(Blend),
    /// Takes away what's under it.
    Erase,
    /// Adds to what's left once that's done.
    Fill,
}

struct Drawn {
    view: wgpu::TextureView,
    /// None for a layer put down as it is, which the batch that closes it does.
    placed: Option<Placed>,
}

/// Something being drawn on, with the batches still to go on it.
struct Sheet<'drawing> {
    view: &'drawing wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    puts: Vec<usize>,
}

impl Sheet<'_> {
    fn draw(&mut self, encoder: &mut wgpu::CommandEncoder, put: &impl Fn(&mut wgpu::RenderPass<'_>, usize)) {
        let mut pass = begin(encoder, self.view, self.load);
        self.puts.drain(..).for_each(|place| put(&mut pass, place));
        self.load = wgpu::LoadOp::Load;
    }
}

/// Textures for layers, kept from one frame to the next.
#[derive(Default)]
struct LayerTextures(Vec<wgpu::Texture>);

impl LayerTextures {
    fn view(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        place: usize,
        (width, height): (u32, u32),
    ) -> wgpu::TextureView {
        let fits = self.0.get(place).is_some_and(|texture| (texture.width(), texture.height()) == (width, height));
        if !fits {
            let made = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("guipui layer"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            match self.0.get_mut(place) {
                Some(kept) => *kept = made,
                None => self.0.push(made),
            }
        }
        self.0[place].create_view(&wgpu::TextureViewDescriptor::default())
    }
}

/// How each blend mode is done, in colours that already have their alpha in them.
fn blending(put: Put) -> wgpu::BlendState {
    use wgpu::{BlendComponent, BlendFactor, BlendOperation};
    let add = |src_factor, dst_factor| BlendComponent { src_factor, dst_factor, operation: BlendOperation::Add };
    let over = BlendComponent::OVER;
    let erase = add(BlendFactor::Zero, BlendFactor::OneMinusSrcAlpha);
    let fill = add(BlendFactor::One, BlendFactor::One);
    let (color, alpha) = match put {
        Put::Erase | Put::Blend(Blend::Erase) => (erase, erase),
        Put::Fill => (fill, fill),
        Put::Blend(Blend::Multiply) => {
            (add(BlendFactor::Dst, BlendFactor::OneMinusSrcAlpha), add(BlendFactor::Zero, BlendFactor::One))
        }
        Put::Blend(Blend::Screen) => (add(BlendFactor::One, BlendFactor::OneMinusSrc), over),
        Put::Blend(Blend::Add) => (fill, over),
        Put::Blend(_) => (over, over),
    };
    wgpu::BlendState { color, alpha }
}

struct Shapes {
    layout: wgpu::PipelineLayout,
    module: wgpu::ShaderModule,
    format: wgpu::TextureFormat,
}

impl Shapes {
    fn pipeline(&self, device: &wgpu::Device, put: Put) -> wgpu::RenderPipeline {
        let attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4,
            6 => Float32x4, 7 => Float32x4, 8 => Float32x4, 9 => Float32x2, 10 => Float32x4, 11 => Float32x4,
        ];
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("guipui pipeline"),
            layout: Some(&self.layout),
            vertex: wgpu::VertexState {
                module: &self.module,
                entry_point: Some("vertex"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: (VERTEX_FLOATS * size_of::<f32>()) as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &attributes,
                }],
            },
            primitive: wgpu::PrimitiveState { cull_mode: None, ..wgpu::PrimitiveState::default() },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &self.module,
                entry_point: Some("fragment"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: self.format,
                    blend: Some(blending(put)),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        })
    }
}

const CLEARED: wgpu::LoadOp<wgpu::Color> = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);

fn begin<'pass>(
    encoder: &'pass mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'pass> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("guipui pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}

impl Renderer {
    /// `format` should be sRGB, so blending happens in linear light.
    pub fn new(device: wgpu::Device, queue: wgpu::Queue, format: wgpu::TextureFormat) -> Renderer {
        let texture = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let sampler = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let bindings = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guipui bindings"),
            entries: &[texture(1), sampler(2), texture(3), sampler(4)],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("guipui layout"),
            bind_group_layouts: &[&bindings],
            push_constant_ranges: &[],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("guipui shader"),
            source: wgpu::ShaderSource::Wgsl(shader_source().into()),
        });
        let shapes = Shapes { layout, module, format };
        let usual = Put::Blend(Blend::Normal);
        let pipeline = shapes.pipeline(&device, usual);
        let linear = |address: wgpu::AddressMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: address,
                address_mode_v: address,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..wgpu::SamplerDescriptor::default()
            })
        };
        let (sampler, repeating) = (linear(wgpu::AddressMode::ClampToEdge), linear(wgpu::AddressMode::Repeat));
        let atlas_texture = make_texture(&device, ATLAS_SIZE, ATLAS_SIZE);
        let blank = make_texture(&device, 1, 1);
        write_pixels(&queue, &blank.texture, 0, 0, 1, 1, &[0; 4]);
        let white = make_texture(&device, 1, 1);
        write_pixels(&queue, &white.texture, 0, 0, 1, 1, &[255; 4]);
        let vertex_buffer = Kept::new(&device, wgpu::BufferUsages::VERTEX);
        let index_buffer = Kept::new(&device, wgpu::BufferUsages::INDEX);
        Renderer {
            device,
            queue,
            // Making another takes a phone several frames.
            puts: HashMap::from([(usual, pipeline.clone())]),
            pipeline,
            shapes,
            blur: None,
            white,
            layer_textures: LayerTextures::default(),
            bindings,
            sampler,
            repeating,
            atlas: Atlas::new(ATLAS_SIZE),
            atlas_texture,
            blank,
            pictures: HashMap::new(),
            groups: HashMap::new(),
            vertices: Vec::new(),
            indices: Vec::new(),
            vertex_buffer,
            index_buffer,
            packed: Packed::new(),
            effects: None,
            targets: Targets::default(),
            format,
        }
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn set_picture(&mut self, picture: TextureKey, pixels: &Pixmap) {
        let pixels = pixels.fitted(self.device.limits().max_texture_dimension_2d);
        let texture = make_texture(&self.device, pixels.width, pixels.height);
        if !picture.is_drawn() {
            self.targets.shared.give_view((&self.device, &self.queue), picture.clone(), texture.view.clone());
        }
        let straight = pixels.to_straight();
        write_pixels(&self.queue, &texture.texture, 0, 0, pixels.width, pixels.height, &straight.data);
        self.show(picture, texture.view);
    }

    /// The texture must come from this renderer's device, allow sampling, and be sRGB encoded.
    pub fn set_texture(&mut self, id: ImageId, view: wgpu::TextureView) {
        self.targets.shared.give_view((&self.device, &self.queue), TextureKey::Texture(id), view.clone());
        self.show(TextureKey::Texture(id), view);
    }

    fn show(&mut self, picture: TextureKey, view: wgpu::TextureView) {
        self.groups.remove(&Some(picture.clone()));
        self.pictures.insert(picture, view);
    }

    /// Draws each `Picture` in these commands that's new, changed or moving, for `draw` to show. `seconds` is how long it is
    /// since the last frame. Returns whether any goes on moving.
    pub fn draw_pictures(&mut self, commands: &[DrawCommand], scale: f32, seconds: f32) -> bool {
        let Refreshed { shows, moves } = self.targets.draw((&self.device, &self.queue), commands, scale, seconds);
        self.pictures.retain(|key, _| !matches!(key, TextureKey::Picture(..)) || shows.contains_key(key));
        for (key, view) in shows {
            if self.pictures.get(&key) != Some(&view) {
                self.show(key, view);
            }
        }
        moves
    }

    /// Lets go of a picture's memory. Whatever still shows it draws nothing there.
    pub fn forget_texture(&mut self, id: ImageId) {
        self.pictures.remove(&TextureKey::Texture(id));
        self.targets.shared.take_back((&self.device, &self.queue), id);
    }

    pub fn pack(&mut self, path: impl Into<Arc<str>>, pixels: Pixmap) {
        let (path, pixels) = (path.into(), Arc::new(pixels.to_straight()));
        self.targets.shared.give_packed((&self.device, &self.queue), path.clone(), pixels.clone());
        self.packed.insert(path, pixels);
    }

    /// Changes places with another's, for one renderer to draw for many.
    fn swap(&mut self, views: &mut Views, groups: &mut Groups) {
        std::mem::swap(&mut self.pictures, views);
        std::mem::swap(&mut self.groups, groups);
    }

    /// How large the texture with the letters is.
    fn letters(&self) -> u32 {
        self.atlas_texture.texture.width()
    }

    fn batches(&mut self, commands: &[DrawCommand], width: u32, height: u32, scale: f32, fonts: &Fonts) -> Vec<Batch> {
        let mut overflow = Overflow::Stop;
        loop {
            match build(commands, (width, height), scale, fonts, &mut self.atlas, &self.packed, overflow) {
                Ok(batches) => return batches,
                Err(AtlasFull) => {
                    if !self.atlas.grow(ATLAS_LIMIT.min(self.device.limits().max_texture_dimension_2d)) {
                        self.atlas.clear();
                        overflow = Overflow::LeaveOut;
                    }
                }
            }
        }
    }

    fn upload_canvases(&mut self, batches: &[Batch]) {
        let drawn: Vec<&TextureKey> = batches.iter().filter_map(|batch| batch.picture.as_ref()).collect();
        let went = |picture: &TextureKey, _: &mut wgpu::TextureView| picture.is_drawn() && !drawn.contains(&picture);
        let gone: Vec<(TextureKey, wgpu::TextureView)> = self.pictures.extract_if(went).collect();
        for batch in batches {
            if let (Some(picture), Some(pixels)) = (&batch.picture, &batch.pixels)
                && picture.is_drawn()
                && !self.pictures.contains_key(picture)
                && pixels.width > 0
                && pixels.height > 0
            {
                let before =
                    batch.canvas.as_ref().and_then(|canvas| self.brought_up_to_date(canvas, picture, pixels, &gone));
                match before {
                    Some(view) => self.show(picture.clone(), view),
                    None => self.set_picture(picture.clone(), pixels),
                }
            }
        }
    }

    /// What it had before, with what was drawn on it since.
    fn brought_up_to_date(
        &self,
        canvas: &Canvas,
        picture: &TextureKey,
        pixels: &Pixmap,
        gone: &[(TextureKey, wgpu::TextureView)],
    ) -> Option<wgpu::TextureView> {
        let TextureKey::Canvas(id, _, paints) = picture else { return None };
        let (revision, view) = gone.iter().find_map(|(before, view)| match before {
            TextureKey::Canvas(other, revision, painted) if (other, painted) == (id, paints) => Some((*revision, view)),
            _ => None,
        })?;
        let texture = view.texture();
        if (texture.width(), texture.height()) != (pixels.width, pixels.height) {
            return None;
        }
        for part in canvas.written_since(revision)? {
            write_part(&self.queue, texture, part, &pixels.part(part).data);
        }
        Some(view.clone())
    }

    fn upload_atlas(&mut self) {
        let size = self.atlas.size;
        if self.atlas_texture.texture.width() != size {
            self.atlas_texture = make_texture(&self.device, size, size);
            self.groups.clear();
            self.atlas.dirty = true;
        }
        if self.atlas.dirty {
            write_pixels(&self.queue, &self.atlas_texture.texture, 0, 0, size, size, &self.atlas.pixels);
            self.atlas.dirty = false;
            self.atlas.uploads.clear();
            return;
        }
        for upload in self.atlas.uploads.drain(..) {
            let texture = &self.atlas_texture.texture;
            write_pixels(&self.queue, texture, upload.x, upload.y, upload.width, upload.height, &upload.pixels);
        }
    }

    fn layers(&mut self, batches: &[Batch], width: u32, height: u32) -> Vec<Drawn> {
        let largest = self.device.limits().max_texture_dimension_2d;
        let mut sizes = vec![(width, height)];
        let mut drawn = Vec::new();
        for batch in batches {
            let (size, layer) = match &batch.step {
                Step::Enter(layer) => ((layer.width, layer.height), Some(layer)),
                Step::Open { width, height, .. } => ((*width, *height), None),
                Step::Leave | Step::Close(_) => {
                    sizes.pop();
                    continue;
                }
                Step::Draw | Step::Backdrop(_) => continue,
            };
            let outer = sizes.last().copied().unwrap_or((width, height));
            sizes.push(size);
            let fits = (size.0.min(largest), size.1.min(largest));
            let view = self.layer_textures.view(&self.device, self.format, drawn.len(), fits);
            let placed = layer.map(|layer| {
                let effects = self.effects.get_or_insert_with(|| Effects::new(&self.device, self.format));
                effects.placed(&self.device, layer, &view, outer.0, outer.1)
            });
            drawn.push(Drawn { view, placed });
        }
        drawn
    }

    fn bound(&self, picture: &wgpu::TextureView, tiled: bool) -> wgpu::BindGroup {
        let sampler = if tiled { &self.repeating } else { &self.sampler };
        let view = wgpu::BindingResource::TextureView;
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("guipui batch"),
            layout: &self.bindings,
            entries: &[
                entry(1, view(&self.atlas_texture.view)),
                entry(2, wgpu::BindingResource::Sampler(&self.sampler)),
                entry(3, view(picture)),
                entry(4, wgpu::BindingResource::Sampler(sampler)),
            ],
        })
    }

    fn bind_pictures(&mut self, batches: &[Batch]) {
        let there = |picture: &Option<TextureKey>| picture.as_ref().is_none_or(|it| self.pictures.contains_key(it));
        self.groups.retain(|picture, _| there(picture));
        for batch in batches {
            if !self.groups.contains_key(&batch.picture) {
                let picture = batch.picture.as_ref().and_then(|picture| self.pictures.get(picture));
                let tiled = matches!(batch.picture, Some(TextureKey::Tiled(_)));
                let group = (self.bound(picture.unwrap_or(&self.blank.view), tiled), picture.cloned());
                self.groups.insert(batch.picture.clone(), group);
            }
        }
    }

    pub fn draw(&mut self, target: &wgpu::TextureView, drawing: &Drawing<'_>) {
        let Drawing { commands, fonts, width, height, scale, clear } = *drawing;
        let timing = profile::time(Phase::Draw, "mesh");
        let batches = self.batches(commands, width, height, scale, fonts);
        drop(timing);
        let timing = profile::time(Phase::Draw, "upload pictures");
        self.upload_atlas();
        self.upload_canvases(&batches);
        self.bind_pictures(&batches);
        drop(timing);
        let _timing = profile::time(Phase::Draw, "submit");
        let (vertices, indices) = (&mut self.vertices, &mut self.indices);
        vertices.clear();
        indices.clear();
        let mut ranges = Vec::with_capacity(batches.len());
        let mut sizes = vec![(width, height)];
        for batch in &batches {
            match &batch.step {
                Step::Enter(layer) => sizes.push((layer.width, layer.height)),
                Step::Open { width, height, .. } => sizes.push((*width, *height)),
                Step::Leave | Step::Close(_) => drop(sizes.pop()),
                Step::Draw | Step::Backdrop(_) => {}
            }
            let (width, height) = sizes.last().copied().unwrap_or((width, height));
            // WebGL can't start from a vertex other than the first.
            let first_vertex = (vertices.len() / VERTEX_FLOATS) as u32;
            let first_index = indices.len() as u32;
            for vertex in 0..batch.positions.len() {
                let [x, y, far] = batch.positions[vertex];
                vertices.extend([x / width as f32 * 2.0 - far, far - y / height as f32 * 2.0, far]);
                vertices.extend(batch.locals[vertex]);
                vertices.extend(batch.rects[vertex]);
                vertices.extend(batch.params[vertex]);
                vertices.extend(batch.fills[vertex]);
                for side in &batch.borders {
                    vertices.extend(side[vertex]);
                }
                vertices.extend(batch.uvs[vertex]);
                vertices.extend(batch.clips[vertex]);
                vertices.extend(batch.radii[vertex]);
            }
            indices.extend(batch.indices.iter().map(|index| first_vertex + index));
            ranges.push(first_index..indices.len() as u32);
        }
        self.vertex_buffer.write(&self.device, &self.queue, bytemuck::cast_slice(vertices));
        self.index_buffer.write(&self.device, &self.queue, bytemuck::cast_slice(indices));
        let layers = self.layers(&batches, width, height);
        let (mut entered, mut within) = (layers.iter(), Vec::new());
        let mut closes: Vec<Option<&Drawn>> = Vec::with_capacity(batches.len());
        let mut blurrings: Vec<Option<Blurring>> = Vec::with_capacity(batches.len());
        let mut used = layers.len();
        for batch in &batches {
            let (mut closed, mut blurring) = (None, None);
            let mut puts: &[Put] = &[];
            let closing;
            match &batch.step {
                Step::Enter(_) | Step::Open { .. } => within.extend(entered.next()),
                Step::Leave => closed = within.pop(),
                Step::Close(blend) => {
                    closed = within.pop();
                    closing = [Put::Blend(*blend)];
                    puts = &closing;
                }
                Step::Backdrop(frost) => {
                    puts = &[Put::Erase, Put::Fill];
                    if let Some(source) = within.last() {
                        let blur = self.blur.get_or_insert_with(|| Blur::new(&self.device, self.format));
                        let size = (frost.width, frost.height);
                        let views = [used, used + 1]
                            .map(|place| self.layer_textures.view(&self.device, self.format, place, size));
                        used += 2;
                        blurring = Some(blur.ready(&self.device, frost, &source.view, views));
                    }
                }
                Step::Draw => {}
            }
            for put in puts {
                self.puts.entry(*put).or_insert_with(|| self.shapes.pipeline(&self.device, *put));
            }
            closes.push(closed);
            blurrings.push(blurring);
        }
        self.layer_textures.0.truncate(used);
        let white = blurrings.iter().any(Option::is_some).then(|| self.bound(&self.white.view, false));
        // Those of layers aren't kept, as another frame may put another layer in the same texture.
        let layered: Vec<Option<wgpu::BindGroup>> = closes
            .iter()
            .zip(&blurrings)
            .map(|(closed, blurring)| {
                let view = closed.map(|layer| &layer.view).or(blurring.as_ref().map(|blurring| &blurring.blurred));
                view.map(|view| self.bound(view, false))
            })
            .collect();
        let group = |place: usize| layered[place].as_ref().unwrap_or_else(|| &self.groups[&batches[place].picture].0);
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("guipui") });
        let clear = match clear {
            Some(color) => {
                let [red, green, blue, alpha] = color.linear_premultiplied().map(f64::from);
                wgpu::LoadOp::Clear(wgpu::Color { r: red, g: green, b: blue, a: alpha })
            }
            None => wgpu::LoadOp::Load,
        };
        let apart = matches!(batches.first().map(|batch| &batch.step), Some(Step::Open { whole: true, .. }));
        let clear_apart = if apart && matches!(clear, wgpu::LoadOp::Clear(_)) { clear } else { CLEARED };
        let put = |pass: &mut wgpu::RenderPass<'_>, place: usize| {
            let step = &batches[place].step;
            if let (Step::Leave, Some(placed)) = (step, closes[place].and_then(|layer| layer.placed.as_ref())) {
                placed.draw(pass);
                return;
            }
            pass.set_vertex_buffer(0, self.vertex_buffer.buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.buffer.slice(..), wgpu::IndexFormat::Uint32);
            let mut put = |put: Option<Put>, group: &wgpu::BindGroup| {
                pass.set_pipeline(put.and_then(|put| self.puts.get(&put)).unwrap_or(&self.pipeline));
                pass.set_bind_group(0, group, &[]);
                pass.draw_indexed(ranges[place].clone(), 0, 0..1);
            };
            match step {
                Step::Close(blend) => put(Some(Put::Blend(*blend)), group(place)),
                Step::Backdrop(_) => {
                    if let Some(white) = &white {
                        put(Some(Put::Erase), white);
                        put(Some(Put::Fill), group(place));
                    }
                }
                _ => put(None, group(place)),
            }
        };
        // Leaving a pass and coming back to it costs a GPU all of what it's drawing on, so a layer is drawn whole before
        // any of what it's put down on.
        let mut entered = layers.iter();
        let mut open = vec![Sheet { view: target, load: clear, puts: Vec::new() }];
        for (place, batch) in batches.iter().enumerate() {
            match &batch.step {
                Step::Enter(_) | Step::Open { .. } => {
                    let Some(layer) = entered.next() else { break };
                    let load = if place == 0 { clear_apart } else { CLEARED };
                    open.push(Sheet { view: &layer.view, load, puts: Vec::new() });
                    continue;
                }
                Step::Leave | Step::Close(_) => {
                    if let Some(mut sheet) = (open.len() > 1).then(|| open.pop()).flatten() {
                        sheet.draw(&mut encoder, &put);
                    }
                }
                Step::Backdrop(_) => {
                    let (Some(blurring), Some(blur)) = (&blurrings[place], &self.blur) else { continue };
                    if let Some(sheet) = open.last_mut() {
                        sheet.draw(&mut encoder, &put);
                    }
                    blur.run(&mut encoder, blurring);
                }
                Step::Draw => {}
            }
            if let Some(sheet) = open.last_mut() {
                sheet.puts.push(place);
            }
        }
        for mut sheet in open.into_iter().rev() {
            sheet.draw(&mut encoder, &put);
        }
        self.queue.submit([encoder.finish()]);
    }

    pub fn draw_to_pixmap(
        &mut self,
        commands: &[DrawCommand],
        fonts: &Fonts,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Pixmap {
        if width == 0 || height == 0 {
            return Pixmap::new(width, height);
        }
        let format = self.format;
        let extent = wgpu::Extent3d { width, height, depth_or_array_layers: 1 };
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("guipui target"),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        self.draw(&view, &Drawing { commands, fonts, width, height, scale, clear: Some(Color::TRANSPARENT) });
        // wgpu pads rows to its copy alignment.
        let row = width * 4;
        let padded = row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("guipui readback"),
            size: (padded * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder =
            self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("guipui read") });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: None },
            },
            extent,
        );
        self.queue.submit([encoder.finish()]);
        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("the GPU finishes drawing");
        let bytes = slice.get_mapped_range();
        let mut pixels = Pixmap::new(width, height);
        for (line, padded_line) in pixels.data.chunks_mut(row as usize).zip(bytes.chunks(padded as usize)) {
            line.copy_from_slice(&padded_line[..row as usize]);
        }
        if matches!(format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb) {
            for pixel in pixels.data.as_chunks_mut::<4>().0 {
                pixel.swap(0, 2);
            }
        }
        pixels
    }
}

pub fn headless() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions::default())).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()
}
