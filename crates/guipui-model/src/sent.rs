//! What the GPU keeps of each model and picture.

use std::ops::Range;

use bytemuck::cast_slice;
use wgpu::util::DeviceExt;

use crate::model::{Blend, Cast, Model, Piece, SHAPES_WIDE};
use crate::picture::Picture;
use crate::quick::ByNumber;

/// How many scenes something can be missing from before it has to be sent again.
const KEPT: u64 = 600;

pub struct Sent {
    pub vertices: wgpu::Buffer,
    pub indices: wgpu::Buffer,
    pub pieces: Vec<Piece>,
    /// For when it's far away.
    pub far: Vec<Piece>,
    /// All that can hide something.
    pub body: Range<u32>,
    /// From the finest on.
    pub casts: [Vec<Cast>; 3],
    pub pictured: bool,
    pub holed: bool,
    pub bound: wgpu::BindGroup,
    seen: u64,
}

struct Shown {
    colors: wgpu::TextureView,
    bumps: wgpu::TextureView,
    bound: wgpu::BindGroup,
    seen: u64,
}

pub struct Kept {
    pub layout: wgpu::BindGroupLayout,
    smooth: wgpu::Sampler,
    sharp: wgpu::Sampler,
    white: wgpu::TextureView,
    level: wgpu::TextureView,
    shapeless: wgpu::TextureView,
    /// For a model with nothing of its own.
    bare: wgpu::BindGroup,
    models: ByNumber<Sent>,
    pictures: ByNumber<Shown>,
    scenes: u64,
}

fn sampler(device: &wgpu::Device, near: wgpu::FilterMode) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("guipui model"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: near,
        min_filter: near,
        mipmap_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

fn texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    format: wgpu::TextureFormat,
    (width, height): (u32, u32),
    copies: &[Vec<u8>],
) -> wgpu::TextureView {
    let descriptor = wgpu::TextureDescriptor {
        label: Some("guipui model picture"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: copies.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    };
    let bytes = copies.concat();
    let texture = device.create_texture_with_data(queue, &descriptor, wgpu::util::TextureDataOrder::MipMajor, &bytes);
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

impl Kept {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Kept {
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry { binding, visibility, ty, count: None };
        let seen = |filterable| wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("guipui model"),
            entries: &[
                entry(0, wgpu::ShaderStages::FRAGMENT, seen(true)),
                entry(1, wgpu::ShaderStages::FRAGMENT, seen(true)),
                entry(2, wgpu::ShaderStages::FRAGMENT, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
                entry(3, wgpu::ShaderStages::VERTEX, seen(false)),
            ],
        });
        let (smooth, sharp) = (sampler(device, wgpu::FilterMode::Linear), sampler(device, wgpu::FilterMode::Nearest));
        let dot = |format, bytes: Vec<u8>| texture(device, queue, format, (1, 1), &[bytes]);
        let white = dot(wgpu::TextureFormat::Rgba8UnormSrgb, vec![255; 4]);
        let level = dot(wgpu::TextureFormat::Rgba8Unorm, vec![128, 128, 255, 255]);
        let shapeless = dot(wgpu::TextureFormat::Rgba32Float, vec![0; 16]);
        let bare = bound(device, &layout, [&white, &level, &shapeless], &smooth);
        Kept {
            layout,
            smooth,
            sharp,
            white,
            level,
            shapeless,
            bare,
            models: ByNumber::default(),
            pictures: ByNumber::default(),
            scenes: 0,
        }
    }

    pub fn next_scene(&mut self) {
        self.scenes += 1;
        let now = self.scenes;
        self.models.retain(|_, sent| now - sent.seen < KEPT);
        self.pictures.retain(|_, shown| now - shown.seen < KEPT);
    }

    pub fn model(&self, id: u64) -> Option<&Sent> {
        self.models.get(&id)
    }

    pub fn send(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, model: &Model) {
        let picture = model.picture.as_deref();
        if let Some(picture) = picture {
            self.send_picture(device, queue, picture);
        }
        if let Some(sent) = self.models.get_mut(&model.id) {
            sent.seen = self.scenes;
            return;
        }
        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("guipui model"),
                contents,
                usage,
            })
        };
        let hides = |piece: &&Piece| piece.look.blend != Blend::Adds;
        let body = 0..model.pieces.iter().filter(hides).map(|piece| piece.indices.end).max().unwrap_or(0);
        let start = model.indices.len() as u32;
        let along = |range: &Range<u32>| range.start + start..range.end + start;
        let (indices, far, [finer, coarser]) = match model.thin.as_deref() {
            Some(thin) => {
                let moved = |cast: &Cast| Cast { indices: along(&cast.indices), ..*cast };
                let casts = thin.casts.each_ref().map(|casts| casts.iter().map(moved).collect());
                let far = thin.far.iter().map(|piece| Piece { indices: along(&piece.indices), look: piece.look });
                let all = [&model.indices[..], &thin.indices].concat();
                (buffer(cast_slice(&all), wgpu::BufferUsages::INDEX), far.collect(), casts)
            }
            None => {
                let whole = buffer(cast_slice(&model.indices), wgpu::BufferUsages::INDEX);
                (whole, model.pieces.clone(), [model.casts(), model.casts()])
            }
        };
        let sent = Sent {
            vertices: buffer(cast_slice(&model.vertices), wgpu::BufferUsages::VERTEX),
            indices,
            pieces: model.pieces.clone(),
            far,
            body,
            casts: [model.casts(), finer, coarser],
            pictured: picture.is_some(),
            holed: picture.is_some_and(|picture| picture.holed),
            bound: self.bound(device, queue, model),
            seen: self.scenes,
        };
        self.models.insert(model.id, sent);
    }

    fn bound(&self, device: &wgpu::Device, queue: &wgpu::Queue, model: &Model) -> wgpu::BindGroup {
        let shown = model.picture.as_ref().and_then(|picture| self.pictures.get(&picture.id));
        // One is there for each model read from a file, for corners that don't morph.
        if model.shapes.len() < 2 {
            return shown.map_or(&self.bare, |shown| &shown.bound).clone();
        }
        let mut shapes = model.shapes.clone();
        let tall = (shapes.len() as u32).div_ceil(SHAPES_WIDE);
        shapes.resize((tall * SHAPES_WIDE) as usize, [0.0; 4]);
        let bytes = [cast_slice(&shapes).to_vec()];
        let shapes = texture(device, queue, wgpu::TextureFormat::Rgba32Float, (SHAPES_WIDE, tall), &bytes);
        let (colors, bumps) = shown.map_or((&self.white, &self.level), |shown| (&shown.colors, &shown.bumps));
        let sharp = model.picture.as_ref().is_some_and(|picture| picture.sharp);
        bound(device, &self.layout, [colors, bumps, &shapes], if sharp { &self.sharp } else { &self.smooth })
    }

    fn send_picture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, picture: &Picture) {
        if let Some(shown) = self.pictures.get_mut(&picture.id) {
            shown.seen = self.scenes;
            return;
        }
        // One that's too large for this GPU is shown by the largest of its copies that isn't.
        let most = device.limits().max_texture_dimension_2d;
        let sized = |copy: usize| ((picture.width >> copy).max(1), (picture.height >> copy).max(1));
        let first = (0..picture.copies.len()).find(|copy| sized(*copy).0.max(sized(*copy).1) <= most);
        let Some(first) = first else { return };
        let made = |format, copies: &[Vec<u8>]| texture(device, queue, format, sized(first), &copies[first..]);
        let colors = made(wgpu::TextureFormat::Rgba8UnormSrgb, &picture.copies);
        let bumps = match &picture.bumps {
            Some(bumps) => made(wgpu::TextureFormat::Rgba8Unorm, bumps),
            None => self.level.clone(),
        };
        let sampler = if picture.sharp { &self.sharp } else { &self.smooth };
        let bound = bound(device, &self.layout, [&colors, &bumps, &self.shapeless], sampler);
        self.pictures.insert(picture.id, Shown { colors, bumps, bound, seen: self.scenes });
    }
}

fn bound(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    [colors, bumps, shapes]: [&wgpu::TextureView; 3],
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("guipui model"),
        layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(colors) },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(bumps) },
            wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
            wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(shapes) },
        ],
    })
}
