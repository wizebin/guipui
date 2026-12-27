use guipui::component::Cx;
use guipui::element::{Element, tiles};
use guipui::paint::Paint;
use guipui::platform::Cursor;
use guipui::style::{Align, Justify};
use guipui_macros::{component, rsx};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const CURSORS: [(Cursor, &str); 18] = [
    (Cursor::Default, "Default"),
    (Cursor::Pointer, "Pointer"),
    (Cursor::Text, "Text"),
    (Cursor::Grab, "Grab"),
    (Cursor::Grabbing, "Grabbing"),
    (Cursor::Move, "Move"),
    (Cursor::Crosshair, "Crosshair"),
    (Cursor::NotAllowed, "NotAllowed"),
    (Cursor::Wait, "Wait"),
    (Cursor::Help, "Help"),
    (Cursor::ZoomIn, "ZoomIn"),
    (Cursor::ZoomOut, "ZoomOut"),
    (Cursor::ResizeColumn, "ResizeColumn"),
    (Cursor::ResizeRow, "ResizeRow"),
    (Cursor::ResizeHorizontal, "ResizeHorizontal"),
    (Cursor::ResizeVertical, "ResizeVertical"),
    (Cursor::ResizeRising, "ResizeRising"),
    (Cursor::ResizeFalling, "ResizeFalling"),
];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let lit = theme.accent.with_alpha(0.2);
    let squares = CURSORS.map(|(cursor, name)| {
        rsx! {
            <column
                key={name}
                height=56
                justify={Justify::Center}
                align={Align::Center}
                paint={theme.boxed(theme.background, theme.line)}
                hovered={|paint| Paint { background: Some(lit), ..paint }}
                blocks_pointer
                cursor={cursor}
            >
                <text font_size=13 color={theme.text}>{name}</text>
            </column>
        }
    });
    tiles(130).gap(8).children(squares)
}
