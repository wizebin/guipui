use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::paint::canvas::{Canvas, Painter};
use guipui::paint::image::Pixmap;
use guipui_window::tray::Tray;

const SIDE: u32 = 44;
const NAME: &str = "Screenshot";

fn viewfinder(painter: &mut Painter, ink: Color, recording: bool) {
    let (near, far, reach) = (6.0, SIDE as f32 - 6.0, 9.0);
    for (x, along) in [(near, reach), (far, -reach)] {
        for (y, down) in [(near, reach), (far, -reach)] {
            painter.path(&[Point::new(x + along, y), Point::new(x, y), Point::new(x, y + down)], 4.0, ink);
        }
    }
    let middle = Point::new(SIDE as f32 * 0.5, SIDE as f32 * 0.5);
    painter.circle(middle, if recording { 10.0 } else { 7.0 }, ink);
}

fn drawn(recording: bool) -> Pixmap {
    let ink = match (cfg!(target_os = "macos"), recording) {
        // macOS colours it to suit the menu bar.
        (true, _) => Color::BLACK,
        (false, true) => Color::hex(0xff_5a52),
        (false, false) => Color::hex(0x5b_9dff),
    };
    let canvas = Canvas::new(SIDE, SIDE);
    canvas.draw(|painter| viewfinder(painter, ink, recording));
    (*canvas.picture()).clone()
}

pub fn tray(words: Option<String>) -> Tray {
    Tray::new(NAME, drawn(words.is_some()).into()).template().words(words).hears_presses()
}
