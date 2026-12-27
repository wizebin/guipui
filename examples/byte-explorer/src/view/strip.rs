use guipui::access::Role;
use guipui::element::{Element, column, painted, stack};
use guipui::event::{PointerEvent, ScrollEvent};
use guipui::geometry::Insets;
use guipui::paint::Color;
use guipui::platform::Cursor;
use guipui::style::Length;

use crate::app::{App, Msg};
use crate::overview::{Picture, paint, slice_range};

pub const WIDTH: f32 = 72.0;

pub fn strip(app: &App) -> Element<Msg> {
    let theme = app.theme;
    let height = app.body_height();
    let (top, tall) = app.rows.band(height);
    let edge = if theme.is_dark() { Color::WHITE } else { Color::BLACK };
    let band = column()
        .absolute()
        .margin(Insets { top, ..Insets::ZERO })
        .size(WIDTH, tall)
        .radius(3)
        .background(edge.with_alpha(0.12))
        .border(1, edge.with_alpha(0.55))
        .decorative();
    let here = (app.head as f64 / app.length().max(1) as f64) as f32 * height;
    let mark = column()
        .absolute()
        .margin(Insets { top: here.min(height - 2.0), ..Insets::ZERO })
        .size(WIDTH, 2)
        .background(theme.accent)
        .decorative();
    let share = app.rows.scrolled() * 100.0;
    column()
        .width(WIDTH)
        .height(Length::Fill(1.0))
        .shrink(0)
        .background(theme.surface)
        .child(column().height(28).shrink(0))
        .child(
            stack()
                .key("map")
                .width(WIDTH)
                .expand(1)
                .clip()
                .cursor(Cursor::Pointer)
                .role(Role::Slider)
                .label("Map of the whole file")
                .description("Colours show what each part is like. Click or drag to move there.")
                .value(share)
                .range(0, 100, 1)
                .value_text(format!("{share:.1} percent of the way"))
                .focusable(true)
                .focused(move |paint| theme.focused(paint))
                .on_set_value(Msg::MapTo)
                .on_pointer(|event: &PointerEvent| Msg::Map(*event))
                .on_scroll(|event: &ScrollEvent| Msg::Scrolled(event.delta))
                .child(painted(picture(app), paint).size(WIDTH, Length::Fill(1.0)).decorative())
                .child(mark)
                .child((!app.is_whole_in_view()).then_some(band)),
        )
}

fn picture(app: &App) -> Picture {
    let length = app.length().max(1);
    let share = |at: u64| (at as f64 / length as f64) as f32;
    let changes = app.document.as_ref().map_or_else(Vec::new, |document| {
        let changed = |slice: &u64| document.changed() > 0 && document.now().is_changed(slice_range(*slice, length));
        (0..app.survey.of).filter(changed).map(|slice| share(slice_range(slice, length).start)).collect()
    });
    Picture {
        slices: app.survey.slices.clone(),
        of: app.survey.of as usize,
        highlights: app.highlights.iter().map(|it| (share(it.start), share(it.end), it.tint.color())).collect(),
        changes,
        changed: if app.theme.is_dark() { Color::hex(0xFF_B454) } else { Color::hex(0xB4_4A00) },
        dark: app.theme.is_dark(),
    }
}
