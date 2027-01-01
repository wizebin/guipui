//! Interfaces in a scene, on the screen or in the world.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hasher};
use std::path::{Path, PathBuf};

use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::asset::{AssetEventSystems, AssetServer, Assets, Handle, RenderAssetUsages};
use bevy::camera::visibility::VisibilitySystems;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::camera::{Camera, Camera2d, ClearColorConfig, RenderTarget};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::message::MessageWriter;
use bevy::ecs::prelude::*;
use bevy::image::{Image, ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::log::warn_once;
use bevy::math::UVec2;
use bevy::mesh::{Indices, Mesh, Mesh2d, PrimitiveTopology};
use bevy::prelude::{App, First, GlobalTransform, Plugin, PostUpdate, Transform, Visibility};
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::{
    Extent3d, Origin3d, TexelCopyBufferLayout, TexelCopyTextureInfo, TextureAspect, TextureDimension, TextureFormat,
};
use bevy::render::renderer::RenderQueue;
use bevy::render::texture::GpuImage;
use bevy::render::view::Msaa;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use bevy::sprite_render::{Material2dPlugin, MeshMaterial2d};
use bevy::window::RequestRedraw;
use guipui::paint::display::DrawCommand;
use guipui::paint::image::{ImageId, Pixmap};
use guipui::paint::layers::flattened;
use guipui::text::fonts::Fonts;

#[cfg(feature = "faults")]
use crate::faults::{switch_material, update_mesh};
use crate::material::{
    BORDER_BOTTOM, BORDER_LEFT, BORDER_RIGHT, BORDER_TOP, CLIP, FILL, GuipuiMaterial, LOCAL, PARAMS, RADII, RECT, UV,
};
use guipui_gpu::SHADER;
use guipui_gpu::atlas::{ATLAS_LIMIT, ATLAS_SIZE, Atlas, AtlasUpload, PACKED_LIMIT};
use guipui_gpu::mesh::{AtlasFull, Batch, Overflow, Packed, Picture, build};

pub const LARGEST_TEXTURE: u32 = 8192;

#[derive(Component, Clone, Debug, PartialEq)]
#[require(Transform, Visibility)]
pub struct Surface {
    pub commands: Vec<DrawCommand>,
    pub scale: f32,
    pub physical: UVec2,
    pub layer: usize,
    pub order: i32,
}

#[derive(Resource, Clone, Default)]
pub struct GuipuiFonts(pub Fonts);

#[derive(Resource, Default)]
pub struct GuipuiTextures(pub HashMap<ImageId, Handle<Image>>);

#[derive(Resource, Clone, ExtractResource)]
pub struct AtlasImage(pub Handle<Image>);

#[derive(Resource)]
struct Blank(Handle<Image>);

/// A batch switches between materials instead of changing one, which would draw a frame late.
#[derive(Resource, Default)]
struct PictureMaterials(HashMap<Option<Picture>, (Handle<Image>, Handle<GuipuiMaterial>)>);

#[derive(Resource, Default)]
struct Pictures {
    loaded: HashMap<Picture, Handle<Image>>,
    packed: Packed,
}

fn await_pictures(pictures: Res<Pictures>, assets: Res<AssetServer>, mut redraw: MessageWriter<RequestRedraw>) {
    if pictures.loaded.values().any(|handle| assets.load_state(handle).is_loading()) {
        redraw.write(RequestRedraw);
    }
}

#[derive(Resource)]
struct SharedAtlas(Atlas);

#[derive(Resource, Default)]
struct AtlasGeneration(u64);

#[derive(Component)]
pub struct GuipuiBatch;

#[cfg(feature = "faults")]
type Faults<'w> = Option<ResMut<'w, crate::faults::Faults>>;
#[cfg(not(feature = "faults"))]
type Faults<'w> = ();

#[cfg(not(feature = "faults"))]
fn update_mesh(_: &mut Faults, meshes: &mut Assets<Mesh>, id: bevy::asset::AssetId<Mesh>, mesh: Mesh) {
    meshes.insert(id, mesh).ok();
}

#[cfg(not(feature = "faults"))]
fn switch_material(_: &mut Faults, commands: &mut Commands, entity: Entity, material: Handle<GuipuiMaterial>) {
    commands.entity(entity).insert(MeshMaterial2d(material));
}

#[derive(Component, Default)]
struct Drawn {
    generation: u64,
    batches: Vec<DrawnBatch>,
}

struct DrawnBatch {
    entity: Entity,
    mesh: Handle<Mesh>,
    material: Handle<GuipuiMaterial>,
    picture: Option<Picture>,
    fingerprint: u64,
}

/// Replacing a mesh reallocates its GPU buffers, which Firefox stalls on when done every frame.
fn fingerprint(batch: &Batch, width: u32, height: u32) -> u64 {
    let mut hasher = DefaultHasher::new();
    hasher.write_u32(width);
    hasher.write_u32(height);
    let mut floats = |values: &[f32]| {
        hasher.write_usize(values.len());
        for value in values {
            hasher.write_u32(value.to_bits());
        }
    };
    floats(batch.positions.as_flattened());
    floats(batch.locals.as_flattened());
    floats(batch.rects.as_flattened());
    floats(batch.params.as_flattened());
    floats(batch.fills.as_flattened());
    for side in &batch.borders {
        floats(side.as_flattened());
    }
    floats(batch.uvs.as_flattened());
    floats(batch.clips.as_flattened());
    floats(batch.radii.as_flattened());
    hasher.write_usize(batch.indices.len());
    for index in &batch.indices {
        hasher.write_u32(*index);
    }
    hasher.finish()
}

#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub struct DrawSurfaces;

pub struct GuipuiPlugin;

impl Plugin for GuipuiPlugin {
    fn build(&self, app: &mut App) {
        let embedded = app.world_mut().resource_mut::<EmbeddedAssetRegistry>();
        embedded.insert_asset(PathBuf::new(), Path::new("guipui_bevy/guipui.wgsl"), SHADER.as_bytes());
        app.add_plugins(Material2dPlugin::<GuipuiMaterial>::default())
            .insert_resource(SharedAtlas(Atlas::new(ATLAS_SIZE)))
            .init_resource::<GuipuiFonts>()
            .init_resource::<GuipuiTextures>()
            .init_resource::<AtlasGeneration>()
            .init_resource::<AtlasUploads>()
            .init_resource::<PictureMaterials>()
            .init_resource::<Pictures>()
            .add_systems(PostUpdate, await_pictures.after(DrawSurfaces))
            .add_plugins(ExtractResourcePlugin::<AtlasImage>::default())
            .add_systems(First, forget_uploads)
            .add_systems(PostUpdate, (draw_surfaces, upload_atlas).chain().in_set(DrawSurfaces))
            // Bevy works out visibility and pipelines after this, so new batches draw this frame, not the next.
            .configure_sets(
                PostUpdate,
                DrawSurfaces.before(AssetEventSystems).before(VisibilitySystems::VisibilityPropagate),
            )
            .add_observer(forget_batches);
        #[cfg(feature = "faults")]
        app.init_resource::<crate::faults::Faults>().add_systems(
            PostUpdate,
            (crate::faults::apply_late.before(DrawSurfaces), crate::faults::blank.after(DrawSurfaces)),
        );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<RenderAtlasUploads>()
                .add_systems(ExtractSchedule, extract_uploads)
                .add_systems(Render, write_uploads.in_set(RenderSystems::PrepareResources));
        }
        let mut images = app.world_mut().resource_mut::<Assets<Image>>();
        let mut atlas = Image::new(
            Extent3d { width: ATLAS_SIZE, height: ATLAS_SIZE, depth_or_array_layers: 1 },
            TextureDimension::D2,
            vec![0; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        atlas.sampler = ImageSampler::linear();
        let atlas = images.add(atlas);
        let blank = images.add(Image::new(
            Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            TextureDimension::D2,
            vec![0; 4],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        ));
        app.insert_resource(AtlasImage(atlas)).insert_resource(Blank(blank));
    }
}

pub fn surface_camera(target: RenderTarget, order: isize, layer: usize, clear: ClearColorConfig) -> impl Bundle {
    (
        Camera2d,
        Camera { order, clear_color: clear, ..Default::default() },
        target,
        Msaa::Off,
        Tonemapping::None,
        RenderLayers::layer(layer),
    )
}

fn mesh(batch: Batch, width: u32, height: u32) -> Mesh {
    let [top, right, bottom, left] = batch.borders;
    let positions: Vec<[f32; 3]> = batch
        .positions
        .iter()
        .map(|[x, y, far]| [x / width as f32 * 2.0 - far, far - y / height as f32 * 2.0, *far])
        .collect();
    // Bevy only allows rebuilding in place for assets kept in the main world too.
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(LOCAL, batch.locals)
        .with_inserted_attribute(RECT, batch.rects)
        .with_inserted_attribute(PARAMS, batch.params)
        .with_inserted_attribute(FILL, batch.fills)
        .with_inserted_attribute(BORDER_TOP, top)
        .with_inserted_attribute(BORDER_RIGHT, right)
        .with_inserted_attribute(BORDER_BOTTOM, bottom)
        .with_inserted_attribute(BORDER_LEFT, left)
        .with_inserted_attribute(UV, batch.uvs)
        .with_inserted_attribute(CLIP, batch.clips)
        .with_inserted_attribute(RADII, batch.radii)
        .with_inserted_indices(Indices::U32(batch.indices))
}

fn build_all(
    surfaces: &Query<(Entity, Ref<Surface>, Option<&mut Drawn>)>,
    fonts: &Fonts,
    atlas: &mut Atlas,
    packed: &Packed,
    generation: &mut AtlasGeneration,
    refresh_all: bool,
) -> Vec<(Entity, Vec<Batch>)> {
    let mut overflow = Overflow::Stop;
    'round: loop {
        let mut built = Vec::new();
        for (entity, surface, drawn) in surfaces {
            let stale = drawn.is_none_or(|drawn| drawn.generation != generation.0);
            if !surface.is_changed() && !stale && !refresh_all {
                continue;
            }
            let size = (surface.physical.x, surface.physical.y);
            match build(&flattened(&surface.commands), size, surface.scale, fonts, atlas, packed, overflow) {
                Ok(batches) => built.push((entity, batches)),
                Err(AtlasFull) => {
                    if !atlas.grow(ATLAS_LIMIT) {
                        atlas.clear();
                        overflow = Overflow::LeaveOut;
                    }
                    generation.0 += 1;
                    continue 'round;
                }
            }
        }
        return built;
    }
}

#[expect(clippy::too_many_arguments, reason = "a system asks for what it uses")]
fn draw_surfaces(
    mut commands: Commands,
    mut surfaces: Query<(Entity, Ref<Surface>, Option<&mut Drawn>)>,
    fonts: Res<GuipuiFonts>,
    mut atlas: ResMut<SharedAtlas>,
    mut generation: ResMut<AtlasGeneration>,
    atlas_image: Res<AtlasImage>,
    blank: Res<Blank>,
    textures: Res<GuipuiTextures>,
    assets: Res<AssetServer>,
    mut pictures: ResMut<Pictures>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<GuipuiMaterial>>,
    mut picture_materials: ResMut<PictureMaterials>,
    mut faults: Faults,
) {
    let Pictures { loaded, packed } = &mut *pictures;
    let mut newly_packed = false;
    for (picture, handle) in loaded.iter() {
        let Picture::Asset(path) = picture else { continue };
        if packed.contains_key(path) {
            continue;
        }
        let Some(image) = images.get(handle) else { continue };
        let Extent3d { width, height, .. } = image.texture_descriptor.size;
        let fits = width <= PACKED_LIMIT && height <= PACKED_LIMIT;
        if let Some(data) = &image.data
            && fits
            && image.texture_descriptor.format == TextureFormat::Rgba8UnormSrgb
            && data.len() == (width * height * 4) as usize
        {
            packed.insert(path.clone(), std::sync::Arc::new(Pixmap::picture(width, height, data.clone())));
            newly_packed = true;
        }
    }
    let refresh = textures.is_changed() || newly_packed;
    let built = build_all(&surfaces, &fonts.0, &mut atlas.0, packed, &mut generation, refresh);
    if built.is_empty() {
        return;
    }
    let mut picture_handle = |picture: &Option<Picture>, pixels: Option<&Pixmap>| match picture {
        None => blank.0.clone(),
        Some(canvas @ (Picture::Canvas(..) | Picture::Svg(..))) => {
            match pixels.filter(|pixels| pixels.width > 0 && pixels.height > 0) {
                Some(pixels) => loaded
                    .entry(canvas.clone())
                    .or_insert_with(|| {
                        let pixels = pixels.fitted(LARGEST_TEXTURE);
                        let size = Extent3d { width: pixels.width, height: pixels.height, depth_or_array_layers: 1 };
                        images.add(Image::new(
                            size,
                            TextureDimension::D2,
                            pixels.to_straight().data,
                            TextureFormat::Rgba8UnormSrgb,
                            RenderAssetUsages::RENDER_WORLD,
                        ))
                    })
                    .clone(),
                None => blank.0.clone(),
            }
        }
        Some(Picture::Brought(..)) => {
            warn_once!(
                "An element that brings its own drawing isn't shown in Bevy. Draw it to an image, and show that."
            );
            blank.0.clone()
        }
        Some(Picture::Texture(id)) => textures.0.get(id).cloned().unwrap_or_else(|| blank.0.clone()),
        Some(picture @ Picture::Asset(path)) => {
            loaded.entry(picture.clone()).or_insert_with(|| assets.load(path.to_string())).clone()
        }
        Some(Picture::Tiled(path)) if let Some(supplied) = textures.0.get(&ImageId::asset(path)) => supplied.clone(),
        Some(picture @ Picture::Tiled(path)) => loaded
            .entry(picture.clone())
            .or_insert_with(|| {
                assets.load_with_settings(path.to_string(), |settings: &mut ImageLoaderSettings| {
                    settings.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                        address_mode_u: ImageAddressMode::Repeat,
                        address_mode_v: ImageAddressMode::Repeat,
                        ..ImageSamplerDescriptor::linear()
                    });
                })
            })
            .clone(),
    };
    let mut material_for = |picture: &Option<Picture>, pixels: Option<&Pixmap>| {
        let image = picture_handle(picture, pixels);
        if let Some((made_for, material)) = picture_materials.0.get(picture)
            && *made_for == image
        {
            return material.clone();
        }
        let material = materials.add(GuipuiMaterial { atlas: atlas_image.0.clone(), picture: image.clone() });
        picture_materials.0.insert(picture.clone(), (image, material.clone()));
        material
    };
    for (entity, batches) in built {
        let Ok((_, surface, drawn)) = surfaces.get_mut(entity) else { continue };
        let (width, height) = (surface.physical.x, surface.physical.y);
        let previous = match drawn {
            Some(mut drawn) => {
                drawn.generation = generation.0;
                std::mem::take(&mut drawn.batches)
            }
            None => {
                commands.entity(entity).insert(Drawn { generation: generation.0, batches: Vec::new() });
                Vec::new()
            }
        };
        let mut previous = previous.into_iter();
        let mut kept = Vec::with_capacity(batches.len());
        for (index, batch) in batches.into_iter().enumerate() {
            let picture = batch.picture.clone();
            let material = material_for(&picture, batch.pixels.as_deref());
            let fingerprint = fingerprint(&batch, width, height);
            let drawn_batch = match previous.next() {
                Some(mut reused) => {
                    if reused.fingerprint != fingerprint {
                        update_mesh(&mut faults, &mut meshes, reused.mesh.id(), mesh(batch, width, height));
                        reused.fingerprint = fingerprint;
                    }
                    if reused.material != material {
                        switch_material(&mut faults, &mut commands, reused.entity, material.clone());
                        reused.material = material;
                    }
                    reused.picture = picture;
                    reused
                }
                None => {
                    let mesh = meshes.add(mesh(batch, width, height));
                    // Transforms have already propagated this frame. It isn't a child of the surface, whose transform mustn't
                    // reorder the batches.
                    let place = Transform::from_xyz(0.0, 0.0, surface.order as f32 + index as f32 * 0.0001);
                    let batch_entity = commands
                        .spawn((
                            Mesh2d(mesh.clone()),
                            MeshMaterial2d(material.clone()),
                            place,
                            GlobalTransform::from(place),
                            RenderLayers::layer(surface.layer),
                            NoFrustumCulling,
                            GuipuiBatch,
                        ))
                        .id();
                    DrawnBatch { entity: batch_entity, mesh, material, picture, fingerprint }
                }
            };
            kept.push(drawn_batch);
        }
        for unused in previous {
            commands.entity(unused.entity).despawn();
        }
        match surfaces.get_mut(entity) {
            Ok((_, _, Some(mut drawn))) => drawn.batches = kept,
            _ => {
                commands.entity(entity).entry::<Drawn>().and_modify(move |mut drawn| drawn.batches = kept);
            }
        }
    }
    let used: HashSet<Option<Picture>> = surfaces
        .iter()
        .filter_map(|(_, _, drawn)| drawn)
        .flat_map(|drawn| drawn.batches.iter().map(|batch| batch.picture.clone()))
        .collect();
    let fresh_surfaces = surfaces.iter().any(|(_, _, drawn)| drawn.is_none());
    if !fresh_surfaces {
        picture_materials.0.retain(|picture, _| used.contains(picture));
        loaded.retain(|picture, _| used.contains(&Some(picture.clone())));
    }
}

fn forget_batches(removed: On<Remove, Drawn>, drawn: Query<&Drawn>, mut commands: Commands) {
    if let Ok(drawn) = drawn.get(removed.entity) {
        for batch in &drawn.batches {
            commands.entity(batch.entity).try_despawn();
        }
    }
}

fn upload_atlas(
    mut atlas: ResMut<SharedAtlas>,
    atlas_image: Res<AtlasImage>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<GuipuiMaterial>>,
    mut pending: ResMut<AtlasUploads>,
) {
    let atlas = &mut atlas.0;
    if atlas.dirty {
        if let Some(image) = images.get_mut(&atlas_image.0) {
            let size = Extent3d { width: atlas.size, height: atlas.size, depth_or_array_layers: 1 };
            if image.texture_descriptor.size != size {
                image.resize(size);
            }
            image.data = Some(atlas.pixels.clone());
        }
        for _ in materials.iter_mut() {}
        atlas.dirty = false;
        atlas.uploads.clear();
        return;
    }
    pending.0.append(&mut atlas.uploads);
}

#[derive(Resource, Default, Clone, ExtractResource)]
pub struct AtlasUploads(pub Vec<AtlasUpload>);

#[derive(Resource, Default)]
struct RenderAtlasUploads(Vec<AtlasUpload>);

fn forget_uploads(mut pending: ResMut<AtlasUploads>) {
    pending.0.clear();
}

fn extract_uploads(mut waiting: ResMut<RenderAtlasUploads>, uploads: Extract<Res<AtlasUploads>>) {
    waiting.0.extend(uploads.0.iter().cloned());
}

fn write_uploads(
    mut waiting: ResMut<RenderAtlasUploads>,
    atlas_image: Option<Res<AtlasImage>>,
    images: Res<RenderAssets<GpuImage>>,
    queue: Res<RenderQueue>,
) {
    let Some(texture) = atlas_image.and_then(|atlas_image| images.get(&atlas_image.0)) else { return };
    for upload in waiting.0.drain(..) {
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &texture.texture,
                mip_level: 0,
                origin: Origin3d { x: upload.x, y: upload.y, z: 0 },
                aspect: TextureAspect::All,
            },
            &upload.pixels,
            TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(upload.width * 4), rows_per_image: None },
            Extent3d { width: upload.width, height: upload.height, depth_or_array_layers: 1 },
        );
    }
}
