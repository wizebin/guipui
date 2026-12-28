use guipui::geometry::Point;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui_widgets::theme::Theme;

pub fn shadow(theme: &Theme) -> (Color, Point, f32) {
    let depth = if theme.is_dark() { 0.5 } else { 0.18 };
    (Color::BLACK.with_alpha(depth), Point::new(0.0, 6.0), 18.0)
}

pub fn card(theme: &Theme) -> Paint {
    Paint { radius: theme.radius * 1.5, ..theme.boxed(theme.surface, theme.line) }
}

pub fn ring_ready(theme: &Theme, radius: f32) -> Paint {
    let clear = Border { width: 2.0, colors: Sides::all(theme.focus.with_alpha(0.0)) };
    Paint { border: Some(clear), radius, ..Paint::default() }
}
