use guipui::component::Cx;
use guipui::element::{Element, column, painted, row, text};
use guipui::event::{KeyChange, PointerButton, PointerEvent};
use guipui::paint::Color;
use guipui::paint::canvas::Painter;
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;
use crate::kit::sketch::{KEYS, Sketch};

#[derive(Clone, PartialEq)]
struct Drawing {
    sketch: Sketch,
    color: Color,
}

fn paint_drawing(painter: &mut Painter, drawing: &Drawing) {
    drawing.sketch.paint(painter, drawing.color);
}

fn cap(letter: char, held: bool, theme: &Theme) -> Element<Msg> {
    let (fill, words) = if held { (theme.accent, theme.on_accent) } else { (theme.background, theme.muted) };
    row()
        .size(34, 34)
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(theme.boxed(fill, theme.line))
        .child(text(letter.to_ascii_uppercase()).font_size(theme.text_size).color(words))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let sketch = cx.state("sketch", Sketch::default);
    let (drawn, shifted, held) = (sketch.setter(), sketch.setter(), sketch.setter());
    let (cleared, emptied) = (sketch.update(Sketch::clear), sketch.update(Sketch::clear));
    let now = sketch.get().clone();
    let caps = KEYS.map(|letter| cap(letter, now.holds(letter), &theme));
    let empty = now.is_empty();
    let picture = painted(Drawing { sketch: now, color: theme.accent }, paint_drawing);
    column()
        .gap(14)
        .on_key_change(move |event: &KeyChange| {
            let event = *event;
            held.update(move |sketch| sketch.hold(&event))
        })
        .child(
            column()
                .key("pad")
                .width(Length::Fill(1.0))
                .height(260)
                .clip()
                .paint(theme.boxed(theme.background, theme.line))
                .cursor(Cursor::Crosshair)
                .label("Drawing")
                .on_pointer(move |event: &PointerEvent| {
                    let event = *event;
                    drawn.update(move |sketch| sketch.draw(&event))
                })
                .on_button(PointerButton::Middle, move |event: &PointerEvent| {
                    let event = *event;
                    shifted.update(move |sketch| sketch.shift(&event))
                })
                .on_double_press(cleared)
                .child(picture.expand(1)),
        )
        .child(
            row()
                .gap(8)
                .align(Align::Center)
                .children(caps)
                .child(row().expand(1))
                .child(button(&theme, "Clear", Tone::Plain).key("clear").disabled(empty).on_press(emptied)),
        )
}
