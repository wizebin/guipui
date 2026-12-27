use guipui::geometry::Rect;
use guipui::paint::Color;
use guipui::paint::canvas::Canvas;
use guipui_window::tray::Tray;

use crate::view::tray_menu;

const SIDE: u32 = 44;
const TILE: f32 = 15.0;

pub fn tray() -> Tray {
    let canvas = Canvas::new(SIDE, SIDE);
    canvas.draw(|painter| {
        for (x, y, radius) in [(5.0, 5.0, 4.0), (24.0, 5.0, TILE * 0.5), (5.0, 24.0, 4.0), (24.0, 24.0, 4.0)] {
            painter.rect(Rect::new(x, y, TILE, TILE), radius, Color::hex(0x5b_9dff));
        }
    });
    Tray::new("Kitchen sink", (*canvas.picture()).clone().into()).template().menu(tray_menu())
}
