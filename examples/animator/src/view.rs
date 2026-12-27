pub mod color;
pub mod controls;
pub mod dialogs;
pub mod icons;
pub mod layers;
pub mod stage;
pub mod timeline;
pub mod toolbar;

use guipui::element::{Element, column, row, stack};
use guipui::paint::Color;
use guipui::style::Length;
use guipui_widgets::theme::Theme;

use crate::app::{App, Msg};

pub const STAGE: &str = "stage";
pub const FRAMES: &str = "frames";
pub const CANVAS: &str = "canvas";
pub const LAYER_NAME: &str = "layer-name";

pub const THEME: Theme = Theme {
    background: Color::hex(0x1b_1c1f),
    surface: Color::hex(0x25_272b),
    raised: Color::hex(0x30_3339),
    line: Color::hex(0x3d_4048),
    text: Color::hex(0xec_edf0),
    muted: Color::hex(0xa3_a7b1),
    accent: Color::hex(0x3d_7eeb),
    on_accent: Color::WHITE,
    danger: Color::hex(0xc9_3a3a),
    focus: Color::hex(0x9c_c3ff),
    radius: 6.0,
    text_size: 13.0,
    control: 30.0,
    ease: 0.1,
    dialog_width: 420.0,
};

pub fn view(app: &App) -> Element<Msg> {
    let fill = Length::Fill(1.0);
    let work = row()
        .width(fill)
        .expand(1)
        .child(toolbar::tools(app))
        .child(stage::stage(app))
        .child(column().width(248).background(THEME.surface).child(color::panel(app)).child(layers::panel(app)));
    let page = column()
        .size(fill, fill)
        .child(toolbar::bar(app))
        .child(toolbar::options(app))
        .child(work)
        .child(timeline::timeline(app));
    stack().size(fill, fill).provide(THEME).background(THEME.background).child(page).child(dialogs::dialogs(app))
}
