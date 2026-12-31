use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use guipui::element::{Element, svg};
use guipui::paint::Color;
use guipui::paint::image::Svg;

use crate::app::Tool;
use crate::shape::Kind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Tool(Tool),
    Kind(Kind),
    Undo,
    Redo,
    Plus,
    Minus,
    Eye,
    EyeShut,
    Cross,
    Chevron,
}

impl Icon {
    fn drawing(self) -> &'static str {
        match self {
            Icon::Tool(Tool::Select) => r#"<path d="M4 2l8.5 7.2-4 .5L6.4 13z" fill="currentColor"/>"#,
            Icon::Tool(Tool::Nodes) => {
                r#"<path d="M3 12C3 6 8 4 13 4"/><rect x="1.5" y="10.5" width="3" height="3" fill="currentColor"/><rect x="11.5" y="2.5" width="3" height="3" fill="currentColor"/>"#
            }
            Icon::Tool(Tool::Gradient) => {
                r#"<rect x="2" y="2" width="12" height="12" rx="2"/><path d="M4.5 11.5l7-7"/><circle cx="4.5" cy="11.5" r="1.4" fill="currentColor"/><circle cx="11.5" cy="4.5" r="1.4" fill="currentColor"/>"#
            }
            Icon::Tool(Tool::Pan) => r#"<path d="M8 2v12M2 8h12M6 4l2-2 2 2M6 12l2 2 2-2M4 6L2 8l2 2M12 6l2 2-2 2"/>"#,
            Icon::Tool(Tool::Rectangle) | Icon::Kind(Kind::Rect) => r#"<rect x="2" y="3.5" width="12" height="9"/>"#,
            Icon::Tool(Tool::Ellipse) | Icon::Kind(Kind::Circle | Kind::Ellipse) => {
                r#"<ellipse cx="8" cy="8" rx="6" ry="5"/>"#
            }
            Icon::Tool(Tool::Line) | Icon::Kind(Kind::Line) => r#"<path d="M3 13L13 3"/>"#,
            Icon::Tool(Tool::Triangle) => r#"<path d="M8 2.5l6 11H2z"/>"#,
            Icon::Tool(Tool::Polygon) | Icon::Kind(Kind::Polygon) => r#"<path d="M8 1.8l5.6 3.2v6L8 14.2 2.4 11V5z"/>"#,
            Icon::Tool(Tool::Star) => {
                r#"<path d="M8 1.8l1.9 4.1 4.4.5-3.3 3 .9 4.5L8 11.700l-3.900 2.200.900-4.500-3.300-3 4.400-.500z"/>"#
            }
            Icon::Tool(Tool::Pen) => r#"<path d="M3 13l1-4 6.500-6.500 3 3L7 12zM3 13l3.500-3.500"/>"#,
            Icon::Tool(Tool::Pencil) => r#"<path d="M2 11c2-6 4-7 5-6s-2 6 0 6.500S11 5 14 5"/>"#,
            Icon::Kind(Kind::Group) => r#"<path d="M2 12.500v-9h4l1.500 1.500H14v7.500z"/>"#,
            Icon::Kind(Kind::Polyline) => r#"<path d="M2 12l4-7 4 5 4-7"/>"#,
            Icon::Kind(Kind::Path) => r#"<path d="M2 12C4 2 12 14 14 4"/>"#,
            Icon::Kind(Kind::Text) => r#"<path d="M3 4V3h10v1M8 3v10M6 13h4"/>"#,
            Icon::Kind(Kind::Image) => r#"<rect x="2" y="3" width="12" height="10"/><path d="M2 11l4-4 3 3 2-2 3 3"/>"#,
            Icon::Kind(Kind::Use) => r#"<rect x="2" y="2" width="8" height="8"/><path d="M6 13.500h7.500V6"/>"#,
            Icon::Kind(Kind::Nested) => {
                r#"<rect x="2" y="2" width="12" height="12"/><rect x="5" y="5" width="6" height="6"/>"#
            }
            Icon::Undo => r#"<path d="M5.500 3L2.500 6l3 3M2.500 6h7a3.500 3.500 0 0 1 0 7H6"/>"#,
            Icon::Redo => r#"<path d="M10.500 3l3 3-3 3M13.500 6h-7a3.500 3.500 0 0 0 0 7H10"/>"#,
            Icon::Plus => r#"<path d="M8 3v10M3 8h10"/>"#,
            Icon::Minus => r#"<path d="M3 8h10"/>"#,
            Icon::Eye => {
                r#"<path d="M1.500 8S4 3.500 8 3.500 14.500 8 14.500 8 12 12.500 8 12.500 1.500 8 1.500 8z"/><circle cx="8" cy="8" r="2"/>"#
            }
            Icon::EyeShut => {
                r#"<path d="M1.500 7S4 11 8 11s6.500-4 6.500-4M3.500 9.500L2 11.500M12.500 9.500l1.500 2M8 11v2.500"/>"#
            }
            Icon::Cross => r#"<path d="M4 4l8 8M12 4l-8 8"/>"#,
            Icon::Chevron => r#"<path d="M4 6l4 4 4-4"/>"#,
        }
    }
}

type Drawn = Mutex<HashMap<(Icon, [u8; 3]), Arc<Svg>>>;

pub fn icon<M: Clone>(which: Icon, side: f32, color: Color) -> Element<M> {
    static DRAWN: OnceLock<Drawn> = OnceLock::new();
    let ink = [color.red, color.green, color.blue].map(|channel| (channel * 255.0).round() as u8);
    let mut drawn = DRAWN.get_or_init(Drawn::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let picture = drawn.entry((which, ink)).or_insert_with(|| {
        let [red, green, blue] = ink;
        let hex = format!("#{red:02x}{green:02x}{blue:02x}");
        let inside = which.drawing().replace("currentColor", &hex);
        let text = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16"><g fill="none" stroke="{hex}" stroke-width="1.3" stroke-linecap="round" stroke-linejoin="round">{inside}</g></svg>"#
        );
        Arc::new(Svg::parse(text.as_bytes()).expect("the icon is valid SVG"))
    });
    svg(picture.clone()).size(side, side)
}
