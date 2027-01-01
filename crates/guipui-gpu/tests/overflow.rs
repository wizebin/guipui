use std::sync::Arc;

use guipui::element::{Element, column, svg};
use guipui::geometry::Size;
use guipui::paint::image::Svg;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_gpu::atlas::Atlas;
use guipui_gpu::mesh::{Overflow, Packed, TextureKey, build};

fn drawing() -> Arc<Svg> {
    let words = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><rect width="9" height="9"/></svg>"##;
    Arc::new(Svg::parse(words.as_bytes()).expect("a drawing"))
}

fn pictured(side: u32) -> Element<()> {
    svg(drawing()).size(side, side).shrink(0)
}

#[test]
fn what_the_atlas_has_no_room_for_is_left_out_and_the_rest_drawn() {
    let fonts = Fonts::new();
    let root = column().child(pictured(500)).child(pictured(20));
    let commands = Ui::new(Size::new(600.0, 600.0), root).display_list();
    let built = |overflow| build(&commands, (600, 600), 1.0, &fonts, &mut Atlas::new(64), &Packed::new(), overflow);
    assert!(built(Overflow::Stop).is_err());
    let corners: usize =
        built(Overflow::LeaveOut).expect("something to draw").iter().map(|batch| batch.positions.len()).sum();
    assert_eq!(corners, 4, "the small one");
}

#[test]
fn a_large_drawing_has_a_texture_to_itself() {
    let fonts = Fonts::new();
    let commands = Ui::new(Size::new(3000.0, 3000.0), column().child(pictured(3000))).display_list();
    let built = build(&commands, (9000, 9000), 3.0, &fonts, &mut Atlas::new(64), &Packed::new(), Overflow::Stop);
    let batches = built.expect("room for it");
    let batch = batches.iter().find(|batch| batch.pixels.is_some()).expect("its picture");
    assert!(matches!(batch.picture, Some(TextureKey::Svg(_, 8192, 8192))), "{:?}", batch.picture);
}
