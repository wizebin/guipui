use guipui::access::Role;
use guipui::element::{Element, column, row, stack, text};
use guipui::geometry::{Insets, Point};
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::style::{Align, Justify, Length};
use guipui_widgets::theme::Theme;
use guipui_window::pad::{Pad, PadButton};

const KEY: f32 = 30.0;
const WELL: f32 = 92.0;
const KNOB: f32 = 34.0;

fn lit(theme: &Theme, down: bool, radius: f32) -> Paint {
    let face = if down { theme.accent } else { theme.background };
    Paint { radius, ..theme.boxed(face, if down { theme.accent } else { theme.line }) }
}

fn key<M: Clone>(theme: &Theme, pad: &Pad, button: PadButton, words: &str, width: f32) -> Element<M> {
    let down = pad.is_down(button);
    row()
        .size(width, KEY)
        .justify(Justify::Center)
        .align(Align::Center)
        .paint(lit(theme, down, KEY * 0.5))
        .child(text(words).font_size(theme.text_size - 2.0).color(if down { theme.on_accent } else { theme.muted }))
}

fn cross<M: Clone>(theme: &Theme, pad: &Pad, keys: [(PadButton, &str); 4]) -> Element<M> {
    let [top, left, right, bottom] = keys.map(|(button, words)| key(theme, pad, button, words, KEY));
    column().align(Align::Center).child(top).child(row().gap(KEY).child(left).child(right)).child(bottom)
}

fn stick<M: Clone>(theme: &Theme, at: Point, pressed: bool) -> Element<M> {
    let reach = (WELL - KNOB) * 0.5;
    // A square's corners are further than a round stick goes.
    let at = if at.length() > 1.0 { Point::new(at.x / at.length(), at.y / at.length()) } else { at };
    let corner = Insets { left: reach * (1.0 + at.x), top: reach * (1.0 + at.y), ..Insets::ZERO };
    stack().size(WELL, WELL).paint(lit(theme, false, WELL * 0.5)).child(
        row().absolute().margin(corner).size(KNOB, KNOB).paint(Paint {
            background: Some(if pressed { theme.accent } else { theme.raised }),
            border: Some(Border { width: 2.0, colors: Sides::all(theme.accent) }),
            radius: KNOB * 0.5,
            ..Paint::default()
        }),
    )
}

fn trigger<M: Clone>(theme: &Theme, pulled: f32) -> Element<M> {
    let fill = Paint { background: Some(theme.accent), radius: 4.0, ..Paint::default() };
    row()
        .size(WELL, 10)
        .paint(Paint {
            border: None,
            background: Some(theme.line),
            radius: 4.0,
            color: Some(Color::WHITE),
            ..Paint::default()
        })
        .child(row().width(WELL * pulled.clamp(0.0, 1.0)).height(Length::Fill(1.0)).paint(fill))
}

fn side<M: Clone>(theme: &Theme, children: [Element<M>; 4]) -> Element<M> {
    column().gap(10).align(Align::Center).children(children).min_width(theme.control * 3.0)
}

pub fn pad<M: Clone>(theme: &Theme, pad: &Pad) -> Element<M> {
    let arrows = [
        (PadButton::Up, "\u{2191}"),
        (PadButton::Left, "\u{2190}"),
        (PadButton::Right, "\u{2192}"),
        (PadButton::Down, "\u{2193}"),
    ];
    let faces = [(PadButton::North, "Y"), (PadButton::West, "X"), (PadButton::East, "B"), (PadButton::South, "A")];
    let number = |value: f32| format!("{value:.2}").replace("-0.00", "0.00");
    let sticks = [pad.left, pad.right].map(|at| format!("{}, {}", number(at.x), number(at.y)));
    let words = |words: String| text(words).font_size(theme.text_size - 2.0).color(theme.muted);
    let [left_words, right_words] = sticks.map(words);
    column()
        .key(format!("pad-{}", pad.id))
        .role(Role::Group)
        .label(pad.name.clone())
        .gap(14)
        .child(text(pad.name.clone()).font_size(theme.text_size).color(theme.text))
        .child(
            row()
                .gap(28)
                .align(Align::End)
                .child(side(
                    theme,
                    [
                        trigger(theme, pad.left_trigger),
                        key(theme, pad, PadButton::LeftShoulder, "LB", WELL),
                        stick(theme, pad.left, pad.is_down(PadButton::LeftStick)),
                        left_words,
                    ],
                ))
                .child(cross(theme, pad, arrows))
                .child(
                    column()
                        .gap(8)
                        .child(key(theme, pad, PadButton::Home, "Home", 64.0))
                        .child(key(theme, pad, PadButton::Select, "Select", 64.0))
                        .child(key(theme, pad, PadButton::Start, "Start", 64.0)),
                )
                .child(cross(theme, pad, faces))
                .child(side(
                    theme,
                    [
                        trigger(theme, pad.right_trigger),
                        key(theme, pad, PadButton::RightShoulder, "RB", WELL),
                        stick(theme, pad.right, pad.is_down(PadButton::RightStick)),
                        right_words,
                    ],
                )),
        )
}
