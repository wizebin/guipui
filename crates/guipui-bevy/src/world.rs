use bevy::asset::{Assets, RenderAssetUsages};
use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::color::Color;
use bevy::ecs::prelude::*;
use bevy::image::Image;
use bevy::math::primitives::Rectangle;
use bevy::math::{Ray3d, UVec2, Vec2, Vec3};
use bevy::mesh::{Mesh, Mesh3d};
use bevy::pbr::{MeshMaterial3d, StandardMaterial};
use bevy::prelude::{AlphaMode, App, GlobalTransform, Plugin, PostUpdate, Transform, TransformSystems};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use guipui::geometry::Point;

use crate::surface::{Surface, surface_camera};

#[derive(Component, Clone, Copy, Debug)]
#[require(Surface)]
pub struct WorldPanel {
    pub size: Vec2,
    pub pixels: UVec2,
    pub layer: usize,
}

#[derive(Component, Default)]
pub struct Billboard;

#[derive(Component, Default)]
pub struct PanelViewer;

pub struct WorldPanelPlugin;

impl Plugin for WorldPanelPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, (prepare_panels, face_viewer.before(TransformSystems::Propagate)));
    }
}

impl Default for Surface {
    fn default() -> Surface {
        Surface { commands: Vec::new(), scale: 1.0, physical: UVec2::ONE, layer: 0, order: 0 }
    }
}

fn prepare_panels(
    mut commands: Commands,
    mut panels: Query<(Entity, &WorldPanel, &mut Surface), Added<WorldPanel>>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (entity, panel, mut surface) in &mut panels {
        let (width, height) = (panel.pixels.x.max(1), panel.pixels.y.max(1));
        let mut target = Image::new(
            Extent3d { width, height, depth_or_array_layers: 1 },
            TextureDimension::D2,
            vec![0; (width * height * 4) as usize],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        target.texture_descriptor.usage =
            TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST | TextureUsages::RENDER_ATTACHMENT;
        let target = images.add(target);
        surface.physical = UVec2::new(width, height);
        surface.layer = panel.layer;
        commands.spawn(surface_camera(
            RenderTarget::Image(target.clone().into()),
            -10,
            panel.layer,
            ClearColorConfig::Custom(Color::NONE),
        ));
        let material = StandardMaterial {
            base_color_texture: Some(target),
            unlit: true,
            alpha_mode: AlphaMode::Premultiplied,
            cull_mode: None,
            ..Default::default()
        };
        commands
            .entity(entity)
            .insert((Mesh3d(meshes.add(Rectangle::from_size(panel.size))), MeshMaterial3d(materials.add(material))));
    }
}

fn face_viewer(
    viewer: Query<&GlobalTransform, With<PanelViewer>>,
    mut billboards: Query<&mut Transform, With<Billboard>>,
) {
    let Ok(viewer) = viewer.single() else { return };
    let eye = viewer.translation();
    for mut transform in &mut billboards {
        let toward = eye - transform.translation;
        if toward.length_squared() > 1e-6 {
            transform.look_to(-toward, Vec3::Y);
        }
    }
}

pub fn panel_point(ray: Ray3d, panel: &GlobalTransform, world: &WorldPanel, scale: f32) -> Option<Point> {
    let inverse = panel.affine().inverse();
    let origin = inverse.transform_point3(ray.origin);
    let direction = inverse.transform_vector3(*ray.direction);
    if direction.z >= 0.0 {
        return None;
    }
    let distance = -origin.z / direction.z;
    if distance < 0.0 {
        return None;
    }
    let hit = origin + direction * distance;
    let (across, down) = (hit.x / world.size.x + 0.5, 0.5 - hit.y / world.size.y);
    if !(0.0..=1.0).contains(&across) || !(0.0..=1.0).contains(&down) {
        return None;
    }
    Some(Point::new(across * world.pixels.x as f32 / scale, down * world.pixels.y as f32 / scale))
}
