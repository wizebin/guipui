use guipui::component::Cx;
use guipui::element::{Element, MotionInput, column, row, spacer, text};
use guipui::geometry::Point;
use guipui::paint::{Pose, Transform};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::Theme;

use crate::app::Msg;

const SECONDS: f32 = 0.6;

fn arriving(input: &MotionInput) -> Pose {
    let left = 1.0 - (input.age / SECONDS).min(1.0);
    let translate = Point::new(left * left * 160.0, 0.0);
    Pose { transform: Transform { translate, ..Transform::default() }, settled: left == 0.0 }
}

fn line((name, value): (&'static str, &'static str), theme: &Theme) -> Element<Msg> {
    row()
        .child(text(name).font_size(theme.text_size).color(theme.muted))
        .child(spacer())
        .child(text(value).font_size(theme.text_size).color(theme.text))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let asked = cx.preferences();
    let theme = Theme::of(&asked);
    let runs = cx.state("runs", || 0u32);
    let colors = match asked.dark {
        Some(true) => "Dark",
        Some(false) => "Light",
        None => "Not said",
    };
    let motion = if asked.less_motion { "Less" } else { "As usual" };
    let contrast = if asked.more_contrast { "More" } else { "As usual" };
    let lines = [("Colours", colors), ("Movement", motion), ("Contrast", contrast)];
    let ball = format!("ball {}", runs.get());
    let again = button(&theme, "Move it again", Tone::Plain).key("again").on_press(runs.update(|runs| *runs += 1));
    column()
        .gap(12)
        .padding(18)
        .max_width(380)
        .paint(theme.boxed(theme.surface, theme.line))
        .children(lines.map(|told| line(told, &theme)))
        .child(
            row()
                .gap(16)
                .align(Align::Center)
                .child(again)
                .child(column().key(ball).size(24, 24).radius(12).background(theme.accent).motion(arriving)),
        )
}
