use bevy::asset::{AssetId, Assets, Handle};
use bevy::ecs::prelude::*;
use bevy::mesh::Mesh;
use bevy::prelude::Visibility;
use bevy::sprite_render::MeshMaterial2d;

use crate::material::GuipuiMaterial;
use crate::surface::GuipuiBatch;

#[derive(Resource, Default)]
pub struct Faults {
    pub blank_every: u32,
    pub late_materials: bool,
    pub late_meshes: bool,
    frame: u32,
    pending_materials: Vec<(Entity, Handle<GuipuiMaterial>)>,
    pending_meshes: Vec<(AssetId<Mesh>, Mesh)>,
}

pub fn update_mesh(faults: &mut Option<ResMut<Faults>>, meshes: &mut Assets<Mesh>, id: AssetId<Mesh>, mesh: Mesh) {
    match faults {
        Some(faults) if faults.late_meshes => faults.pending_meshes.push((id, mesh)),
        _ => {
            meshes.insert(id, mesh).ok();
        }
    }
}

pub fn switch_material(
    faults: &mut Option<ResMut<Faults>>,
    commands: &mut Commands,
    entity: Entity,
    material: Handle<GuipuiMaterial>,
) {
    match faults {
        Some(faults) if faults.late_materials => faults.pending_materials.push((entity, material)),
        _ => {
            commands.entity(entity).insert(MeshMaterial2d(material));
        }
    }
}

pub fn apply_late(mut faults: ResMut<Faults>, mut meshes: ResMut<Assets<Mesh>>, mut commands: Commands) {
    for (id, mesh) in std::mem::take(&mut faults.pending_meshes) {
        meshes.insert(id, mesh).ok();
    }
    for (entity, material) in std::mem::take(&mut faults.pending_materials) {
        commands.entity(entity).insert(MeshMaterial2d(material));
    }
}

pub fn blank(mut faults: ResMut<Faults>, mut batches: Query<&mut Visibility, With<GuipuiBatch>>) {
    faults.frame += 1;
    if faults.blank_every == 0 {
        return;
    }
    let hidden = faults.frame.is_multiple_of(faults.blank_every);
    for mut visibility in &mut batches {
        visibility.set_if_neq(if hidden { Visibility::Hidden } else { Visibility::Inherited });
    }
}
