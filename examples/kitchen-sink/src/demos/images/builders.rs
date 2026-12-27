use std::sync::Arc;

use guipui::component::Cx;
use guipui::element::{Element, canvas, column, row, svg, text};
use guipui::geometry::Point;
use guipui::paint::canvas::Canvas;
use guipui::paint::image::{Pixmap, Svg};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::app::Msg;

const BADGE: &str = include_str!("../../../assets/leaf.svg");
const HILLS: &[u8] = include_bytes!("../../../assets/hills.png");

fn leaf() -> Option<Arc<Svg>> {
    Svg::parse(BADGE.as_bytes()).ok().map(Arc::new)
}

fn hills() -> Canvas {
    let Ok(picture) = Pixmap::decode_png(HILLS) else { return Canvas::new(1, 1) };
    let shown = Canvas::new(picture.width, picture.height);
    shown.draw(|painter| painter.picture(&picture, Point::ZERO));
    shown
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let leaf = cx.state("leaf", leaf).get().clone();
    let hills = cx.state("hills", hills).get().clone();
    let leaves = [20, 40, 72].map(|side| leaf.clone().map(|leaf| svg(leaf).size(side, side)));
    let sizes = row()
        .gap(16)
        .align(Align::Center)
        .children(leaves.into_iter().flatten())
        .child(text("One SVG, sharp at any size").font_size(14).color(theme.muted));
    column().gap(16).child(canvas(&hills).size(320, 160).radius(16).label("Hills at dusk")).child(sizes)
}
