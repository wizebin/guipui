use guipui::access::Role;
use guipui::element::{Element, canvas, column, row, stack, text};
use guipui::geometry::{Rect, Size};
use guipui::paint::canvas::Canvas;
use guipui::paint::{Color, Paint};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};

use crate::app::{App, Msg, Placement, Stage};
use crate::recorder::Plan;
use crate::view::glyphs::{Glyph, glyph};
use crate::view::parts::at;
use crate::view::{overlay, theme_of, view};

pub const PAGE: &str = "page";
const ICON: Size = Size::new(118.0, 26.0);
const FRAME: f32 = 2.0;

pub struct Scene<'a> {
    pub size: Size,
    pub backdrop: &'a Canvas,
    pub filmed: Option<(&'a Canvas, Plan)>,
}

/// Where the application's own icon is, in the menu bar the desktop has.
pub fn icon_place(size: Size) -> Rect {
    Rect::new((size.width - ICON.width - 12.0).max(0.0), 0.0, ICON.width, ICON.height)
}

pub fn page(app: &App, scene: &Scene) -> Element<Msg> {
    let whole = Rect::new(0.0, 0.0, scene.size.width, scene.size.height);
    let desktop = canvas(scene.backdrop).label("A made-up desktop with a few windows");
    let floating = match app.placement() {
        Placement::Small { corner, size, .. } => {
            Some(at(view(app), Rect::new(corner.x, corner.y, size.width, size.height)))
        }
        Placement::Cover { display } => Some(at(overlay(app, display), whole)),
        Placement::Hidden | Placement::Away => None,
    };
    stack()
        .key(PAGE)
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .clip()
        .background(Color::hex(0x24_3b6b))
        .child(at(desktop, whole))
        .children(scene.filmed.into_iter().flat_map(|(newest, plan)| filmed(app, newest, &plan)))
        .child(icon(app, scene.size))
        .child(floating)
}

/// The newest frame over where it's from, so that what's recorded is what's seen to move.
fn filmed(app: &App, newest: &Canvas, plan: &Plan) -> [Element<Msg>; 2] {
    let side = |length: u32| length as f32 / plan.scale;
    let area = Rect::new(side(plan.area.x), side(plan.area.y), side(plan.area.width), side(plan.area.height));
    let around = Rect::new(area.x - FRAME, area.y - FRAME, area.width + FRAME * 2.0, area.height + FRAME * 2.0);
    let edge = column().border(FRAME, theme_of(app).danger).decorative();
    [at(canvas(newest).decorative(), area), at(edge, around)]
}

fn icon(app: &App, size: Size) -> Element<Msg> {
    let words = app.tray_words();
    let shape = if words.is_some() { Glyph::Stop } else { Glyph::Area };
    let lit = Paint { background: Some(Color::WHITE.with_alpha(0.22)), radius: 5.0, ..Paint::default() };
    let icon = row()
        .key("icon")
        .gap(6)
        .align(Align::Center)
        .justify(Justify::Center)
        .hovered(move |_| lit)
        .focused(move |_| lit)
        .cursor(Cursor::Pointer)
        .on_press(Msg::Tray(None))
        .role(Role::Button)
        .label("Screenshot")
        .expanded(app.stage == Stage::Panel)
        .child(glyph(shape, Color::WHITE, 15.0))
        .child(text(words.unwrap_or_else(|| "Screenshot".to_owned())).font_size(13).color(Color::WHITE));
    at(icon, icon_place(size))
}
