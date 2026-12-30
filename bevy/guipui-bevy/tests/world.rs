#![cfg(feature = "world")]

use bevy::math::{Dir3, Ray3d, UVec2, Vec2, Vec3};
use bevy::prelude::{GlobalTransform, Transform};
use guipui::geometry::Point;
use guipui_bevy::world::{WorldPanel, panel_point};

fn panel() -> WorldPanel {
    WorldPanel { size: Vec2::new(2.0, 1.0), pixels: UVec2::new(400, 200), layer: 5 }
}

#[test]
fn rays_land_on_panel_pixels() {
    let at = GlobalTransform::from(Transform::from_xyz(0.0, 1.0, 0.0));
    let ray = |x: f32, y: f32| Ray3d::new(Vec3::new(x, y, 5.0), Dir3::NEG_Z);
    assert_eq!(panel_point(ray(0.0, 1.0), &at, &panel(), 1.0), Some(Point::new(200.0, 100.0)));
    assert_eq!(panel_point(ray(-1.0, 1.5), &at, &panel(), 1.0), Some(Point::new(0.0, 0.0)), "the top left corner");
    assert_eq!(panel_point(ray(0.5, 0.75), &at, &panel(), 2.0), Some(Point::new(150.0, 75.0)), "in logical pixels");
    assert_eq!(panel_point(ray(3.0, 1.0), &at, &panel(), 1.0), None, "beside it");
}

#[test]
fn turned_panels_and_their_backs() {
    let turned = GlobalTransform::from(Transform::from_xyz(0.0, 0.0, 0.0).looking_to(Vec3::X, Vec3::Y));
    let from_side = Ray3d::new(Vec3::new(-5.0, 0.0, 0.0), Dir3::X);
    assert_eq!(panel_point(from_side, &turned, &panel(), 1.0), Some(Point::new(200.0, 100.0)));
    let from_behind = Ray3d::new(Vec3::new(5.0, 0.0, 0.0), Dir3::NEG_X);
    assert_eq!(panel_point(from_behind, &turned, &panel(), 1.0), None);
}
