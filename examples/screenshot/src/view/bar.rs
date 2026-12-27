use std::time::Duration;

use guipui::access::Role;
use guipui::element::{Element, column, row, text};
use guipui::style::{Align, Length};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::Theme;

use crate::app::{Job, Msg, clock};
use crate::recorder::Plan;
use crate::view::glyphs::Glyph;
use crate::view::parts::{dot, icon_button, icon_text_button, sheet, small, words};

fn progress(theme: &Theme, share: f32) -> Element<Msg> {
    let track = column()
        .size(Length::Fill(1.0), 3)
        .radius(1.5)
        .background(theme.line)
        .child(column().size(Length::Parent(share.clamp(0.0, 1.0)), 3).radius(1.5).background(theme.accent));
    row().absolute().align_y(Align::End).size(Length::Parent(1.0), 5).pad_xy(14, 0).decorative().child(track)
}

pub fn countdown(theme: &Theme, left: f32, total: u32, job: &Job) -> Element<Msg> {
    let seconds = left.ceil().max(1.0) as u32;
    let what = match job {
        Job::Shoot(_) => "Taking the picture in",
        Job::Record(_) => "Recording in",
    };
    let told = format!("{what} {seconds} {}", if seconds == 1 { "second" } else { "seconds" });
    let line = row()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .pad_xy(14, 0)
        .gap(12)
        .align(Align::Center)
        .child(
            row()
                .expand(1)
                .gap(10)
                .align(Align::Center)
                .role(Role::Label)
                .label(told)
                .child(text(seconds.to_string()).font_size(30).weight(700).color(theme.accent).min_width(20))
                .child(words(theme, what.trim_end_matches(" in"))),
        )
        .child(button(theme, "Now", Tone::Plain).height(30).key("now").on_press(Msg::Now))
        .child(icon_button(theme, "cancel", Glyph::Close, "Cancel", Msg::Cancel));
    sheet(theme).key("countdown").on_back(Msg::Cancel).child(line).child(progress(theme, left / total.max(1) as f32))
}

pub fn recording(theme: &Theme, plan: &Plan, elapsed: Duration) -> Element<Msg> {
    let limit = plan.limit;
    let line = row()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .pad_xy(14, 0)
        .gap(10)
        .align(Align::Center)
        .child(dot(theme.danger, 11.0))
        .child(
            row()
                .expand(1)
                .gap(6)
                .align(Align::Center)
                .role(Role::Label)
                .label(format!("Recording, {} of {}", clock(elapsed), clock(limit)))
                .child(text(clock(elapsed)).font_size(18).weight(600).color(theme.text))
                .child(small(theme, format!("of {}", clock(limit)))),
        )
        .child(icon_text_button(theme, "stop", Glyph::Stop, "Stop", Some(Msg::Stop)))
        .child(icon_button(theme, "discard", Glyph::Close, "Throw the recording away", Msg::Discard));
    let share = elapsed.as_secs_f32() / limit.as_secs_f32().max(1.0);
    sheet(theme).key("recording").on_back(Msg::Stop).child(line).child(progress(theme, share))
}
