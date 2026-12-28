use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column, list, painted, row, spacer, stack, text};
use guipui::event::{PointerEvent, PointerPhase};
use guipui::geometry::{Insets, Rect};
use guipui::paint::canvas::Painter;
use guipui::paint::{Border, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_widgets::select::{SelectProps, select};

use crate::app::{App, Jump, Msg, RATES};
use crate::document::{Document, MOST_FRAMES};
use crate::keys::command;
use crate::raster::{Raster, Tiling};
use crate::resample::resized;
use crate::stage::{EARLIER, LATER, Onion};
use crate::view::color::shown;
use crate::view::controls::{Tool, caption, gauge, separator, stepper};
use crate::view::icons::Icon;
use crate::view::layers::{PAPER_EDGE, along, dragged_by};
use crate::view::{FRAMES, THEME};

const SIDE: f32 = 28.0;
const THUMB_WIDTH: f32 = 88.0;
const THUMB_HEIGHT: f32 = 50.0;
const CARD_WIDTH: f32 = THUMB_WIDTH + 14.0;
pub const THUMB_STEP: f32 = CARD_WIDTH + 4.0;

type Cell = (Arc<Raster>, u8);

#[derive(Clone)]
struct Thumb {
    size: Tiling,
    paper: [u8; 3],
    cells: Vec<Cell>,
}

impl PartialEq for Thumb {
    fn eq(&self, other: &Thumb) -> bool {
        let same = |((mine, opacity), (theirs, other)): (&Cell, &Cell)| Arc::ptr_eq(mine, theirs) && opacity == other;
        self.size == other.size
            && self.paper == other.paper
            && self.cells.len() == other.cells.len()
            && self.cells.iter().zip(&other.cells).all(same)
    }
}

fn paint_thumb(painter: &mut Painter, thumb: &Thumb) {
    let pixels = painter.pixels();
    let [red, green, blue] = thumb.paper;
    let flat = Document::flatten_cells(thumb.size, &thumb.cells, [red, green, blue, 255]);
    let small = resized(&flat, pixels.width, pixels.height);
    pixels.data.copy_from_slice(small.pixels.as_flattened());
}

fn thumb_size(size: Tiling) -> (f32, f32) {
    let shrink = (THUMB_WIDTH / size.width as f32).min(THUMB_HEIGHT / size.height as f32);
    ((size.width as f32 * shrink).max(1.0).round(), (size.height as f32 * shrink).max(1.0).round())
}

struct StripProps {
    document: Arc<Document>,
    frame: usize,
    selected: (usize, usize),
}

impl PartialEq for StripProps {
    fn eq(&self, other: &StripProps) -> bool {
        Arc::ptr_eq(&self.document, &other.document) && self.frame == other.frame && self.selected == other.selected
    }
}

fn card(document: &Document, index: usize, current: bool, selected: bool) -> Element<Msg> {
    let frame = document.frames[index];
    let (id, hold) = (frame.id, frame.hold);
    let (width, height) = thumb_size(document.size);
    let picture =
        painted(Thumb { size: document.size, paper: document.paper, cells: document.shown_cells(index) }, paint_thumb);
    let edge = if current { THEME.accent } else { THEME.accent.with_alpha(0.0) };
    let face = if selected { THEME.accent.with_alpha(0.32) } else { THEME.raised };
    let held = (hold > 1).then(|| {
        row()
            .pad_xy(5, 0)
            .radius(3)
            .background(THEME.line)
            .child(text(format!("x{hold}")).font_size(11).color(THEME.text))
    });
    let follow = move |event: &PointerEvent| match event.phase {
        PointerPhase::Down => Some(Msg::PickFrame { index, extend: event.modifiers.shift }),
        PointerPhase::Up => Some(Msg::Dropped),
        PointerPhase::Move => {
            let by = dragged_by(event.local.x, event.size.width, THUMB_STEP);
            (by != 0).then_some(Msg::DragFrame { id, by })
        }
    };
    let label = match hold {
        1 => format!("Frame {}", index + 1),
        _ => format!("Frame {}, held for {hold}", index + 1),
    };
    let border = Border { width: 2.0, colors: Sides::all(edge) };
    let card = column()
        .key(format!("frame-{id}"))
        .size(CARD_WIDTH, Length::Fill(1.0))
        .pad(4)
        .gap(2)
        .paint(Paint { background: Some(face), border: Some(border), radius: THEME.radius, ..Paint::default() })
        .cursor(Cursor::Pointer)
        .on_pointer(follow)
        .on_press(Msg::PressFrame(index))
        .focusable(false)
        .role(Role::ListItem)
        .label(label)
        .selected(selected)
        .child(
            row()
                .height(THUMB_HEIGHT + 2.0)
                .justify(Justify::Center)
                .align(Align::Center)
                .child(stack().border(1, PAPER_EDGE).child(picture.size(width, height).decorative())),
        )
        .child(
            row()
                .height(16)
                .pad_xy(3, 0)
                .align(Align::Center)
                .child(text((index + 1).to_string()).font_size(11).color(if selected {
                    THEME.text
                } else {
                    THEME.muted
                }))
                .child(spacer())
                .child(held),
        );
    row().size(THUMB_STEP, Length::Fill(1.0)).child(card)
}

fn strip(_: &mut Cx, props: &StripProps) -> Element<Msg> {
    let StripProps { document, frame, selected: (first, last) } = props;
    let (document, frame, first, last) = (document.clone(), *frame, *first, *last);
    let count = document.frames.len();
    let clear = Border { width: 2.0, colors: Sides::all(THEME.focus.with_alpha(0.0)) };
    let cards =
        list(count, THUMB_STEP, move |index| card(&document, index, index == frame, (first..=last).contains(&index)));
    row()
        .key("strip")
        .width(Length::Fill(1.0))
        .expand(1)
        .pad(4)
        .paint(Paint { border: Some(clear), radius: THEME.radius, ..Paint::default() })
        .focused(|paint| THEME.focused(paint))
        .focusable(true)
        .on_nav(|direction| along(direction).map(|by| Msg::Jump(if by < 0 { Jump::Back } else { Jump::On })))
        .role(Role::List)
        .label(format!("Frames, {} of {count}", frame + 1))
        .child(cards.horizontal().key(FRAMES).size(Length::Fill(1.0), Length::Fill(1.0)))
}

#[derive(Clone, PartialEq)]
struct Ruler {
    starts: Vec<f32>,
    from: f32,
    to: f32,
}

fn paint_ruler(painter: &mut Painter, ruler: &Ruler) {
    let size = painter.size();
    let middle = size.height * 0.5;
    painter.rect(Rect::new(0.0, middle - 3.0, size.width, 6.0), 3.0, THEME.line);
    let (left, right) = (ruler.from * size.width, ruler.to * size.width);
    painter.rect(Rect::new(left, middle - 3.0, (right - left).max(2.0), 6.0), 3.0, THEME.accent);
    // Marks closer than this run together.
    if size.width / ruler.starts.len() as f32 >= 4.0 {
        for start in ruler.starts.iter().skip(1) {
            painter.rect(Rect::new(start * size.width - 0.5, middle - 3.0, 1.0, 6.0), 0.0, THEME.background);
        }
    }
}

fn scrubber(app: &App) -> Element<Msg> {
    let total = app.document.ticks() as f32;
    let mut tick = 0;
    let starts: Vec<f32> = app
        .document
        .frames
        .iter()
        .map(|frame| {
            tick += u64::from(frame.hold);
            (tick - u64::from(frame.hold)) as f32 / total
        })
        .collect();
    let from = starts[app.frame];
    let to = starts.get(app.frame + 1).copied().unwrap_or(1.0);
    let clear = Border { width: 2.0, colors: Sides::all(THEME.focus.with_alpha(0.0)) };
    row()
        .key("scrubber")
        .width(Length::Fill(1.0))
        .height(18)
        .shrink(0)
        .paint(Paint { border: Some(clear), radius: 4.0, ..Paint::default() })
        .focused(|paint| THEME.focused(paint))
        .cursor(Cursor::ResizeHorizontal)
        .focusable(true)
        .role(Role::Slider)
        .label("Scrub through the frames")
        .value(from)
        .on_pointer(|event: &PointerEvent| {
            let share = (event.local.x / event.size.width.max(1.0)).clamp(0.0, 1.0);
            (event.phase != PointerPhase::Up).then_some(Msg::Scrub(share))
        })
        .on_nav(|direction| along(direction).map(|by| Msg::Jump(if by < 0 { Jump::Back } else { Jump::On })))
        .child(painted(Ruler { starts, from, to }, paint_ruler).size(Length::Fill(1.0), Length::Fill(1.0)))
}

fn rate(app: &App) -> Element<Msg> {
    let current = app.document.rate;
    let mut rates = RATES.to_vec();
    if !rates.contains(&current) {
        rates.push(current);
        rates.sort_unstable();
    }
    let options = rates.iter().map(|rate| format!("{rate} fps").into()).collect();
    let selected = rates.iter().position(|rate| *rate == current);
    select(SelectProps {
        name: "rate".into(),
        options,
        selected,
        placeholder: "Frame rate".into(),
        width: 92.0,
        on_select: Callback::new(move |place: usize| Msg::Rate(rates[place])),
    })
}

fn onion(onion: Onion) -> Element<Msg> {
    let share = f32::from(onion.strength) / 255.0;
    let dot = |tint: [u8; 3]| column().size(8, 8).radius(4).background(shown(tint)).decorative();
    row()
        .gap(6)
        .align(Align::Center)
        .role(Role::Group)
        .label("Onion skin")
        .child(Tool::new(Icon::Onion, "Onion skin").keys("O").on(onion.on).toggle(SIDE, Msg::ToggleOnion))
        .child(dot(EARLIER))
        .child(stepper("earlier frames", onion.before, Msg::OnionBefore))
        .child(dot(LATER))
        .child(stepper("later frames", onion.after, Msg::OnionAfter))
        .child(gauge("Strength", share, 80.0, format!("{:.0}%", share * 100.0), Msg::OnionStrength))
}

fn controls(app: &App) -> Element<Msg> {
    let document = &app.document;
    let many = document.frames.len() > 1;
    let room = document.frames.len() < MOST_FRAMES;
    let playing = app.playing.is_some();
    let (icon, label) = if playing { (Icon::Pause, "Pause") } else { (Icon::Play, "Play") };
    let tool = |icon: Icon, label: &str, keys: &str, enabled: bool, message: Msg| {
        Tool::new(icon, label).keys(keys).enabled(enabled).button(SIDE, message)
    };
    let hold = document.frames[app.frame].hold;
    row()
        .width(Length::Fill(1.0))
        .height(38)
        .shrink(0)
        .gap(2)
        .align(Align::Center)
        .child(tool(Icon::First, "First frame", "Home", true, Msg::Jump(Jump::First)))
        .child(tool(Icon::Back, "Previous frame", ",", true, Msg::Jump(Jump::Back)))
        .child(
            Tool::new(icon, label).keys("P").enabled(many).on(playing).button(SIDE + 4.0, Msg::TogglePlay).key("play"),
        )
        .child(tool(Icon::On, "Next frame", ".", true, Msg::Jump(Jump::On)))
        .child(tool(Icon::Last, "Last frame", "End", true, Msg::Jump(Jump::Last)))
        .child(Tool::new(Icon::Loop, "Loop").keys("L").on(app.looping).toggle(SIDE, Msg::ToggleLoop))
        .child(separator())
        .child(rate(app))
        .child(separator())
        .child(tool(Icon::Plus, "Add frame", "N", room, Msg::AddFrame))
        .child(tool(Icon::Duplicate, "Duplicate frames", &command("D"), room, Msg::DuplicateFrames))
        .child(tool(Icon::Copy, "Copy frames", &command("C"), true, Msg::CopyFrames))
        .child(tool(Icon::Paste, "Paste frames", &command("V"), app.copied.is_some(), Msg::PasteFrames))
        .child(tool(Icon::Bin, "Delete frames", "Shift+Backspace", true, Msg::DeleteFrames))
        .child(separator())
        .child(caption("Hold"))
        .child(stepper("ticks to hold", hold.min(255) as u8, Msg::HoldBy))
        .child(spacer())
        .child(onion(app.onion))
}

pub fn timeline(app: &App) -> Element<Msg> {
    let selected = app.selected();
    let props =
        StripProps { document: app.document.clone(), frame: app.frame, selected: (*selected.start(), *selected.end()) };
    column()
        .width(Length::Fill(1.0))
        .height(156)
        .shrink(0)
        .padding(Insets { left: 10.0, right: 10.0, bottom: 6.0, top: 0.0 })
        .background(THEME.surface)
        .role(Role::Group)
        .label("Timeline")
        .child(controls(app))
        .child(scrubber(app))
        .child(component(strip, props))
}
