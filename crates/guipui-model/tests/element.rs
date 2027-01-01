//! Models as elements.

use std::sync::Arc;

use glam::Vec3;
use guipui::element::{Element, row};
use guipui::geometry::Size;
use guipui::paint::Color;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_model::element::model;
use guipui_model::mesh::{Mesh, Surface};
use guipui_model::model::Model;
use guipui_model::stage::View;
use guipui_wgpu::draws::FORMAT;
use guipui_wgpu::{Renderer, headless};

fn block(color: Color) -> Arc<Model> {
    let surface = Surface { unlit: true, ..color.into() };
    Arc::new(Mesh::default().block(Vec3::splat(-1.0), Vec3::ONE, surface).into())
}

#[test]
fn two_models_side_by_side_are_each_drawn_in_their_own_place() {
    let Some((device, queue)) = headless() else { return };
    let (red, blue) = (block(Color::srgb(1.0, 0.0, 0.0)), block(Color::srgb(0.0, 0.0, 1.0)));
    let view = View { background: Color::TRANSPARENT, ..View::default() };
    let shown: Element<()> = row().child(model(&red, None, view)).child(model(&blue, None, view));
    let mut ui = Ui::new(Size::new(120.0, 60.0), shown);
    let mut renderer = Renderer::new(device, queue, FORMAT);
    let commands = ui.display_list();
    assert!(!renderer.draw_pictures(&commands, 1.0, 0.016));
    let picture = renderer.draw_to_pixmap(&commands, &Fonts::default(), 120, 60, 1.0);
    let [left, right] = [30, 90].map(|x| picture.pixel(x, 30));
    assert!(left[0] > 200 && left[2] < 50, "{left:?}");
    assert!(right[2] > 200 && right[0] < 50, "{right:?}");
    assert_eq!(picture.pixel(1, 1)[0], picture.pixel(61, 1)[0]);
}
