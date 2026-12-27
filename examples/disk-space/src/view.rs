mod details;
mod map;
mod overlays;
mod sidebar;
mod toolbar;

use guipui::element::{Element, column, row, text};
use guipui::event::{Direction, Key, PointerEvent, PointerPhase, Shortcut};
use guipui::paint::Paint;
use guipui::platform::Cursor;
use guipui::style::{Align, Length};
use guipui::ui::Ui;

use crate::app::{App, Loaded, Msg};
use crate::platform::MADE_UP;
use crate::view::details::details;
use crate::view::map::map_side;
use crate::view::overlays::{file_menu, problem, reading_card, skipped_dialog, start};
use crate::view::sidebar::sidebar;
use crate::view::toolbar::toolbar;

const NUDGE: f32 = 20.0;

fn body(app: &App, loaded: &Loaded) -> Element<Msg> {
    let theme = app.look.theme;
    let follow =
        |event: &PointerEvent| (event.phase == PointerPhase::Move).then_some(Msg::DragSidebar(event.position.x));
    let nudge = |direction: Direction| match direction {
        Direction::Left => Some(Msg::WidenSidebar(-NUDGE)),
        Direction::Right => Some(Msg::WidenSidebar(NUDGE)),
        _ => None,
    };
    let divider = row()
        .key("divider")
        .width(5)
        .height(Length::Fill(1.0))
        .background(theme.line.with_alpha(0.5))
        .hovered(|paint| Paint { background: Some(theme.accent), ..paint })
        .focused(|paint| Paint { background: Some(theme.focus), ..paint })
        .cursor(Cursor::ResizeColumn)
        .focusable(true)
        .on_pointer(follow)
        .on_nav(nudge)
        .label("Width of the list");
    row()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .expand(1)
        .align(Align::Stretch)
        .child(sidebar(app, loaded))
        .child(divider)
        .child(map_side(app, loaded))
}

fn with_shortcuts(root: Element<Msg>) -> Element<Msg> {
    let chords = [
        (Shortcut::new(Key::Character('r')), Msg::Reload),
        (Shortcut::new(Key::Character('r')).shift(), Msg::RescanSelected),
        (Shortcut::new(Key::Character('f')), Msg::FocusSearch),
        (Shortcut::new(Key::Down), Msg::ZoomToSelected),
        (Shortcut::new(Key::Up), Msg::ZoomOut),
    ];
    let of_a_real_disk = [
        (Shortcut::new(Key::Character('o')), Msg::ChooseFolder),
        (Shortcut::new(Key::Character('e')), Msg::RevealSelected),
    ];
    let chords = chords.into_iter().chain(of_a_real_disk.into_iter().filter(|_| !MADE_UP));
    let root = root.shortcut(Key::Function(5), Msg::Reload).shortcut(Key::Backspace, Msg::ZoomOut);
    chords.fold(root, |root, (chord, message)| {
        root.shortcut(chord.control(), message.clone()).shortcut(chord.meta(), message)
    })
}

pub fn view(app: &App) -> Element<Msg> {
    let theme = app.look.theme;
    let main = match (&app.loaded, &app.underway) {
        (Some(loaded), _) => body(app, loaded),
        (None, Some(underway)) => reading_card(app, underway),
        (None, None) => start(app),
    };
    let loaded = app.loaded.as_ref();
    let root = column()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .provide(theme)
        .background(theme.background)
        .color(theme.text)
        .on_back(Msg::Back)
        .child(loaded.map(|_| toolbar(app)))
        .child(app.problem.as_ref().map(|words| problem(app, words)))
        .child(main)
        .child(loaded.map(|loaded| details(app, loaded)))
        .child(loaded.and_then(|loaded| file_menu(app, loaded)))
        .child(loaded.filter(|_| app.showing_skipped).map(|loaded| skipped_dialog(app, loaded)));
    with_shortcuts(root)
}

pub fn refresh(app: &mut App, ui: &mut Ui<Msg>) {
    ui.set_root(view(app));
    let map = ui.rect_of("map");
    if map.is_some_and(|rect| app.place_map(rect)) {
        ui.set_root(view(app));
    }
    if std::mem::take(&mut app.scroll_to_row)
        && let Some(row) = app.loaded.as_ref().and_then(Loaded::selected_row)
    {
        ui.scroll_to_row("tree", row);
    }
    if let Some(key) = app.focus.take() {
        ui.focus_key(key);
    }
}

const APART_IN_CACHE: f32 = 0.01;

fn strong(words: impl Into<String>, size: f32) -> Element<Msg> {
    text(words).font_size(size + APART_IN_CACHE).weight(600)
}

fn small(app: &App, words: impl Into<String>) -> Element<Msg> {
    text(words).font_size(12).color(app.look.theme.muted)
}
