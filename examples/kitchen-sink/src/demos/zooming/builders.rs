use guipui::component::Cx;
use guipui::element::{Element, column, row, stack, text, wrap};
use guipui::event::Pinch;
use guipui::geometry::Point;
use guipui::paint::Transform;
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::controls::icon_button;
use guipui_widgets::icons::{Icon, icon};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const LEAST: f32 = 0.5;
const MOST: f32 = 6.0;

#[derive(Clone, Copy)]
struct View {
    zoom: f32,
    corner: Point,
}

impl View {
    /// What's under `at` stays there.
    fn zoomed(&mut self, by: f32, at: Point) {
        let zoom = (self.zoom * by).clamp(LEAST, MOST);
        let kept = zoom / self.zoom;
        self.corner = Point::new(at.x - (at.x - self.corner.x) * kept, at.y - (at.y - self.corner.y) * kept);
        self.zoom = zoom;
    }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let view = cx.state("view", || View { zoom: 1.0, corner: Point::ZERO });
    let View { zoom, corner } = *view.get();
    let set = view.setter();
    let follow = move |pinch: &Pinch| {
        let pinch = *pinch;
        set.update(move |view| {
            view.zoomed(pinch.by, pinch.position);
            view.corner = view.corner + pinch.moved;
        })
    };
    let by = |factor: f32| view.update(move |view| view.zoomed(factor, Point::new(150.0, 100.0)));
    let placed =
        Transform { translate: corner, scale: Point::new(zoom, zoom), origin: Point::ZERO, ..Transform::default() };
    let shapes = Icon::ALL.map(|shape| icon(shape, 36.0, theme.accent));
    let map = wrap().gap(14).pad(14).width(520).transform(placed).children(shapes);
    let less = icon_button(&theme, "Smaller", icon(Icon::Minus, 16.0, theme.text)).key("less").on_press(by(0.8));
    let more = icon_button(&theme, "Bigger", icon(Icon::Plus, 16.0, theme.text)).key("more").on_press(by(1.25));
    let said = text(format!("{:.0}%", zoom * 100.0)).key("said").font_size(14).color(theme.muted);
    column()
        .gap(10)
        .child(
            stack()
                .key("map")
                .height(260)
                .clip()
                .paint(theme.boxed(theme.surface, theme.line))
                .on_pinch(follow)
                .child(map),
        )
        .child(row().gap(6).align(Align::Center).child(less).child(more).child(said))
}
