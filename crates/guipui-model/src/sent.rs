//! What the GPU keeps of each model and picture.

use std::ops::Range;

use bytemuck::cast_slice;
use guipui_wgpu::draws::Shown;
use wgpu::util::DeviceExt;

use crate::copies::{Copied, Copier};
use crate::cover::Cover;
use crate::model::{Blend, Cast, Model, Piece, SHAPES_WIDE};
use crate::quick::ByNumber;

/// How many scenes something can be missing from before it has to be sent again.
const KEPT: u64 = 600;
/// How many times as long as it's wide what one pixel shows can be.
const SLANTED: u16 = 8;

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
    /// Which making of its picture that has.
    wears: u64,
    seen: u64,
}

struct Dressed {
    colors: wgpu::TextureView,
    bumps: wgpu::TextureView,
    bound: wgpu::BindGroup,
    /// For one that changes.
    copied: Option<Copied>,
    /// Another each time its texture is.
    made: u64,
    seen: u64,
}

pub struct Kept {
    pub layout: wgpu::BindGroupLayout,
    /// Smooth and sharp.
    repeated: [wgpu::Sampler; 2],
    /// The same for what's `shown`.
    edged: [wgpu::Sampler; 2],
    white: wgpu::TextureView,
    level: wgpu::TextureView,
    shapeless: wgpu::TextureView,
    /// For a model with nothing of its own.
    bare: wgpu::BindGroup,
    models: ByNumber<Sent>,
    pictures: ByNumber<Dressed>,
    copier: Option<Copier>,
    /// What covers show in this scene, by their numbers.
    pub worn: ByNumber<Shown>,
    made: u64,
    pub scenes: u64,
}

fn sampler(device: &wgpu::Device, near: wgpu::FilterMode, past: wgpu::AddressMode) -> wgpu::Sampler {
    // It's mostly seen at a slant, and a GPU only does this for what's smooth.
    let slanted = past == wgpu::AddressMode::ClampToEdge && near == wgpu::FilterMode::Linear;
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("guipui model"),
        address_mode_u: past,
        address_mode_v: past,
        mag_filter: near,
        min_filter: near,
        mipmap_filter: wgpu::FilterMode::Linear,
        anisotropy_clamp: if slanted { SLANTED } else { 1 },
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
        let both = |past| [wgpu::FilterMode::Linear, wgpu::FilterMode::Nearest].map(|near| sampler(device, near, past));
        let (repeated, edged) = (both(wgpu::AddressMode::Repeat), both(wgpu::AddressMode::ClampToEdge));
        let dot = |format, bytes: Vec<u8>| texture(device, queue, format, (1, 1), &[bytes]);
        let white = dot(wgpu::TextureFormat::Rgba8UnormSrgb, vec![255; 4]);
        let level = dot(wgpu::TextureFormat::Rgba8Unorm, vec![128, 128, 255, 255]);
        let shapeless = dot(wgpu::TextureFormat::Rgba32Float, vec![0; 16]);
        let bare = bound(device, &layout, [&white, &level, &shapeless], &repeated[0]);
        Kept {
            layout,
            repeated,
            edged,
            white,
            level,
            shapeless,
            bare,
            models: ByNumber::default(),
            pictures: ByNumber::default(),
            copier: None,
            worn: ByNumber::default(),
            made: 0,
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
        let wears = picture.map_or(0, |picture| self.send_picture(device, queue, picture));
        let scenes = self.scenes;
        let had = self.models.get_mut(&model.id).map(|sent| {
            sent.seen = scenes;
            sent.wears == wears
        });
        match had {
            Some(true) => return,
            Some(false) => {
                let bound = self.bound(device, queue, model);
                self.models.entry(model.id).and_modify(|sent| (sent.bound, sent.wears) = (bound, wears));
                return;
            }
            None => {}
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
            wears,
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
        let sampler = model.picture.as_ref().map_or(&self.repeated[0], |picture| self.sampler_of(picture));
        bound(device, &self.layout, [colors, bumps, &shapes], sampler)
    }

    fn sampler_of(&self, picture: &Cover) -> &wgpu::Sampler {
        let samplers = if picture.shown.is_some() { &self.edged } else { &self.repeated };
        &samplers[usize::from(picture.sharp)]
    }

    /// Returns which making of it this is.
    fn send_picture(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, picture: &Cover) -> u64 {
        let worn = self.worn.get(&picture.id);
        if let Some(had) = self.pictures.get_mut(&picture.id) {
            had.seen = self.scenes;
            let fits = match (&mut had.copied, worn, &self.copier) {
                (Some(copied), Some(worn), Some(copier)) => copier.renew(device, queue, copied, worn),
                (None, Some(_), _) => false,
                _ => true,
            };
            if fits {
                return had.made;
            }
        }
        // One that's too large for this GPU is shown by the largest of its copies that isn't.
        let most = device.limits().max_texture_dimension_2d;
        let sized = |copy: usize| ((picture.width >> copy).max(1), (picture.height >> copy).max(1));
        let fitted = |format, copies: &[Vec<u8>]| {
            let first = (0..copies.len()).find(|copy| sized(*copy).0.max(sized(*copy).1) <= most)?;
            Some(texture(device, queue, format, sized(first), &copies[first..]))
        };
        let copied =
            worn.map(|worn| self.copier.get_or_insert_with(|| Copier::new(device)).copied(device, queue, worn));
        let read = fitted(wgpu::TextureFormat::Rgba8UnormSrgb, &picture.copies);
        let colors = copied.as_ref().map(|copied| copied.view.clone()).or(read).unwrap_or_else(|| self.white.clone());
        let bumps = picture.bumps.as_ref().and_then(|bumps| fitted(wgpu::TextureFormat::Rgba8Unorm, bumps));
        let bumps = bumps.unwrap_or_else(|| self.level.clone());
        let bound = bound(device, &self.layout, [&colors, &bumps, &self.shapeless], self.sampler_of(picture));
        self.made += 1;
        let (made, seen) = (self.made, self.scenes);
        self.pictures.insert(picture.id, Dressed { colors, bumps, bound, copied, made, seen });
        made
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
