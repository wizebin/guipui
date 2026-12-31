use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use guipui::element::{Element, svg};
use guipui::paint::Color;
use guipui::paint::image::Svg;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Pen,
    Eraser,
    Fill,
    Picker,
    Hand,
    New,
    Open,
    Save,
    Undo,
    Redo,
    Play,
    Pause,
    First,
    Back,
    On,
    Last,
    Loop,
    Plus,
    Minus,
    Copy,
    Paste,
    Duplicate,
    Bin,
    Up,
    Down,
    Seen,
    Hidden,
    Locked,
    Unlocked,
    Onion,
    Canvas,
    Rename,
}

impl Icon {
    fn paths(self) -> &'static str {
        match self {
            Icon::Pen => "M4 20l1-5L16 4l4 4L9 19z M13.5 6.5l4 4",
            Icon::Eraser => "M8 20l-4.5-4.5a1.5 1.5 0 0 1 0-2L13 4l7 7-9 9z M8.5 8.5l7 7 M8 20h12",
            Icon::Fill => "M11 3l8.5 8.5-7 7a2 2 0 0 1-3 0L4 13a2 2 0 0 1 0-3z M4 12h15 M21 16v3",
            Icon::Picker => "M4 20l1-4 8-8 3 3-8 8z M12 6l6 6 M14.5 8.5L17 5a2 2 0 0 1 3 3l-3.5 2.5",
            Icon::Hand => {
                "M8 13V6a1.5 1.5 0 0 1 3 0v5-7a1.5 1.5 0 0 1 3 0v7-5a1.5 1.5 0 0 1 3 0v8c0 4-2 7-6 7-3 0-4-1.5-5.5-4L4 13.5a1.5 1.5 0 0 1 2.5-1.5z"
            }
            Icon::New => "M6 3h8l5 5v13H6z M14 3v5h5",
            Icon::Open => "M3 19V5h6l2 3h9v3 M3 19l3-8h16l-3 8z",
            Icon::Save => "M4 4h13l3 3v13H4z M8 4v5h8V4 M7 20v-7h10v7",
            Icon::Undo => "M8 5L4 9l4 4 M4 9h10a5.5 5.5 0 0 1 0 11H9",
            Icon::Redo => "M16 5l4 4-4 4 M20 9H10a5.5 5.5 0 0 0 0 11h5",
            Icon::Play => "M7 4l13 8-13 8z",
            Icon::Pause => "M8 5v14 M16 5v14",
            Icon::First => "M6 5v14 M19 5l-9 7 9 7z",
            Icon::Back => "M15 5l-8 7 8 7",
            Icon::On => "M9 5l8 7-8 7",
            Icon::Last => "M18 5v14 M5 5l9 7-9 7z",
            Icon::Loop => "M4 12V9a3 3 0 0 1 3-3h12 M16 3l3 3-3 3 M20 12v3a3 3 0 0 1-3 3H5 M8 21l-3-3 3-3",
            Icon::Plus => "M12 5v14 M5 12h14",
            Icon::Minus => "M5 12h14",
            Icon::Copy => "M9 9h11v11H9z M5 15H4V4h11v1",
            Icon::Paste => "M8 5H5v16h14V5h-3 M9 3h6v4H9z",
            Icon::Duplicate => "M9 9h11v11H9z M5 15H4V4h11v1 M14.5 12v5 M12 14.5h5",
            Icon::Bin => "M4 7h16 M9 7V4h6v3 M6 7l1 14h10l1-14 M10 11v6 M14 11v6",
            Icon::Up => "M5 15l7-7 7 7",
            Icon::Down => "M5 9l7 7 7-7",
            Icon::Seen => "M2 12c3-5 6.5-7 10-7s7 2 10 7c-3 5-6.5 7-10 7s-7-2-10-7z M12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z",
            Icon::Hidden => {
                "M4 4l16 16 M9 5.5c5-1.5 9.5 1 13 6.5-1 1.7-2 3-3.2 4 M6 7.5C4.5 8.7 3.2 10 2 12c3 5 7 8 13 6.5"
            }
            Icon::Locked => "M5 11h14v10H5z M8 11V7a4 4 0 0 1 8 0v4",
            Icon::Unlocked => "M5 11h14v10H5z M8 11V7a4 4 0 0 1 7.5-2",
            Icon::Onion => "M9 4a8 8 0 1 0 0 16A8 8 0 0 0 9 4z M15 4a8 8 0 0 1 0 16",
            Icon::Canvas => "M7 2v15h15 M2 7h15v15",
            Icon::Rename => "M4 20h16 M6 15l1-3.5L15.5 3l2.5 2.5L9.5 14z",
        }
    }

    fn filled(self) -> bool {
        matches!(self, Icon::Play | Icon::First | Icon::Last)
    }
}

type Drawn = HashMap<(Icon, [u8; 3]), Arc<Svg>>;

static DRAWN: LazyLock<Mutex<Drawn>> = LazyLock::new(Mutex::default);

pub fn icon<M: Clone>(icon: Icon, side: f32, color: Color) -> Element<M> {
    let channels = [color.red, color.green, color.blue].map(|channel| (channel * 255.0).round() as u8);
    let mut drawn = DRAWN.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let picture = drawn.entry((icon, channels)).or_insert_with(|| {
        let [red, green, blue] = channels;
        let ink = format!("#{red:02x}{green:02x}{blue:02x}");
        let fill = if icon.filled() { ink.as_str() } else { "none" };
        let data = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><path d="{}" fill="{fill}" stroke="{ink}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"##,
            icon.paths()
        );
        Arc::new(Svg::parse(data.as_bytes()).expect("the icon is valid SVG"))
    });
    svg(picture.clone()).size(side, side)
}
