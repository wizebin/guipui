use guipui::access::Role;
use guipui::command::Command;
use guipui::component::{Callback, Cx, component as rendered};
use guipui::element::{Element, column, row, scroll, spacer, stack, text, tiles};
use guipui::event::{Key, Shortcut};
use guipui::geometry::{Axis, Insets};
use guipui::group::Group as FocusGroup;
use guipui::menu::Menu;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::{Cursor, is_apple};
use guipui::style::{Align, Justify, Length};
use guipui::text::commands::SeenKey;
use guipui::ui::Ui;
use guipui_macros::component;
use guipui_widgets::controls::{field, panel};
use guipui_widgets::drawer::{DrawerProps, drawer};
use guipui_widgets::theme::{Theme, theme};

use crate::app::{App, Msg, Preset, SEARCH, Source, Style};
use crate::gallery::{Entry, GROUPS, Written, entries, find, matching};
use crate::kit::backdrop::{Palette, backdrop};
use crate::kit::code::{CodeViewProps, code_view};
use crate::kit::look::ring_ready;
use guipui_widgets::choice::segmented;
use guipui_widgets::icons::{Icon, icon};

const SIDEBAR: f32 = 224.0;
const PAGE: f32 = 880.0;
const NARROW: f32 = 680.0;

fn command(letter: char) -> Shortcut {
    Shortcut::main(Key::Character(letter))
}

fn sidebar_line(theme: &Theme, key: String, title: &str, chosen: bool, message: Msg) -> Element<Msg> {
    let theme = *theme;
    let (face, lit) = (theme.accent.with_alpha(if chosen { 0.2 } else { 0.0 }), theme.accent.with_alpha(0.12));
    row()
        .key(key)
        .height(28)
        .shrink(0)
        .pad_xy(8, 0)
        .align(Align::Center)
        .paint(Paint { background: Some(face), ..ring_ready(&theme, theme.radius) })
        .hovered(|paint| Paint { background: Some(if chosen { face } else { lit }), ..paint })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .on_press(message)
        .role(Role::ListItem)
        .selected(chosen)
        .child(
            text(title)
                .font_size(13)
                .weight(500)
                .color(if chosen { theme.text } else { theme.text.mix(theme.muted, 0.45) })
                .truncate()
                .expand(1),
        )
}

fn sidebar(app: &App, safe: Insets) -> Element<Msg> {
    let theme = app.theme;
    let line = |entry: &Entry| {
        let chosen = app.open == Some(entry.id);
        sidebar_line(&theme, format!("open-{}", entry.id), entry.title, chosen, Msg::Open(entry.id))
    };
    let heading = |words: &str| {
        row()
            .padding(Insets { top: 12.0, bottom: 4.0, left: 10.0, ..Insets::ZERO })
            .shrink(0)
            .child(text(words).font_size(11).weight(600).color(theme.muted).role(Role::Heading))
    };
    let lines: Vec<Element<Msg>> = if app.search.trim().is_empty() {
        let grouped = GROUPS.iter().flat_map(|group| {
            std::iter::once(heading(group.title)).chain(group.entries.iter().map(line)).collect::<Vec<_>>()
        });
        let home = sidebar_line(&theme, "open-home".to_owned(), "Overview", app.open.is_none(), Msg::Home);
        std::iter::once(home).chain(grouped).collect()
    } else {
        let found = matching(&app.search);
        let words = if found.is_empty() { "Nothing by that name".to_owned() } else { format!("{} found", found.len()) };
        std::iter::once(heading(&words)).chain(found.into_iter().map(line)).collect()
    };
    let hint = match cfg!(any(target_os = "ios", target_os = "android")) {
        true => "Search".to_owned(),
        false => format!("Search, {} K", if is_apple() { "Cmd" } else { "Ctrl" }),
    };
    let search = field(&theme, app.search.as_str())
        .key(SEARCH)
        .label("Search the gallery")
        .placeholder(hint)
        .on_change(|text| Msg::Search(text.to_owned()))
        .on_submit(Msg::OpenFirst);
    let clear = Color::TRANSPARENT;
    let edge = Border { width: 1.0, colors: Sides { top: clear, left: clear, bottom: clear, right: theme.line } };
    let themes = segmented(&theme, "theme", &Preset::NAMES, Preset::of(&theme) as usize, Callback::new(Msg::preset));
    column()
        .width(SIDEBAR + safe.left)
        .padding(Insets { right: 0.0, ..safe })
        .shrink(0)
        .paint(Paint { background: Some(theme.surface), border: Some(edge), ..Paint::default() })
        .child(column().pad(10).child(search))
        .child(
            scroll()
                .key("entries")
                .expand(1)
                .padding(Insets { left: 8.0, right: 10.0, bottom: 12.0, ..Insets::ZERO })
                .gap(1)
                .group(FocusGroup::list(Axis::Vertical))
                .role(Role::List)
                .children(lines),
        )
        .child(row().pad(10).justify(Justify::Center).child(themes))
}

#[component]
fn stage(cx: &mut Cx, id: &'static str, #[prop(default = Style::Rsx)] style: Style) -> Element<Msg> {
    let theme = theme(cx);
    let Some(entry) = find(id) else { return column() };
    let Written { show, .. } = written(entry, style);
    panel(&theme).pad(22).child(show())
}

fn written(entry: &Entry, style: Style) -> &Written {
    match style {
        Style::Rsx => &entry.rsx,
        Style::Builders => &entry.builders,
    }
}

fn entry_page(app: &App, entry: &Entry) -> Element<Msg> {
    let theme = app.theme;
    let folder = match app.style {
        Style::Rsx => "rsx",
        Style::Builders => "builders",
    };
    let (path, source) = match (&entry.part, app.source) {
        (Some(part), Source::Component) => (part.path.to_owned(), part.source),
        _ => (format!("src/demos/{}/{folder}.rs", entry.id), written(entry, app.style).source),
    };
    let labels: &[&str] = if entry.part.is_some() { &["rsx!", "Builders", "Component"] } else { &["rsx!", "Builders"] };
    let chosen = match (app.source, app.style) {
        (Source::Component, _) if entry.part.is_some() => 2,
        (_, Style::Rsx) => 0,
        (_, Style::Builders) => 1,
    };
    let choose = Callback::new(|place: usize| match place {
        0 => Msg::Written(Style::Rsx),
        1 => Msg::Written(Style::Builders),
        _ => Msg::Show(Source::Component),
    });
    column()
        .gap(16)
        .child(
            column()
                .gap(6)
                .child(text(entry.title).font_size(24).weight(600).color(theme.text).role(Role::Heading))
                .child(text(entry.about).font_size(14).color(theme.muted)),
        )
        .child(
            column()
                .key(format!("demo-{}-{folder}", entry.id))
                .child(stage(StageProps { id: entry.id, style: app.style })),
        )
        .child(
            row()
                .align(Align::Center)
                .child(text("Written with").font_size(13).color(theme.muted))
                .child(
                    row()
                        .padding(Insets { left: 10.0, ..Insets::ZERO })
                        .child(segmented(&theme, "written", labels, chosen, choose)),
                )
                .child(spacer()),
        )
        .child(column().key(format!("source-{path}")).child(code_view(CodeViewProps {
            name: "code",
            title: path,
            source,
            ..CodeViewProps::default()
        })))
}

fn entry_card(theme: &Theme, entry: &Entry) -> Element<Msg> {
    let theme = *theme;
    panel(&theme)
        .key(format!("card-{}", entry.id))
        .pad(14)
        .gap(5)
        .hovered(|paint| Paint { border: Some(Border { width: 1.0, colors: Sides::all(theme.accent) }), ..paint })
        .focused(|paint| theme.focused(paint))
        .transition(theme.ease)
        .cursor(Cursor::Pointer)
        .on_press(Msg::Open(entry.id))
        .child(text(entry.title).font_size(14).weight(600).color(theme.text))
        .child(text(entry.about).font_size(12).color(theme.muted))
}

fn home(app: &App) -> Element<Msg> {
    let theme = app.theme;
    let welcome = column()
        .gap(6)
        .child(text("Kitchen sink").font_size(28).weight(600).color(theme.text).role(Role::Heading))
        .child(
            text(format!(
                "{} things to make with guipui. Each one runs here beside the code that made it, written both with \
                 rsx! and with builders.",
                entries().count()
            ))
            .font_size(14)
            .color(theme.muted),
        );
    let groups = GROUPS.iter().map(|group| {
        column()
            .gap(10)
            .child(text(group.title).font_size(15).weight(600).color(theme.text).role(Role::Heading))
            .child(tiles(210).gap(10).children(group.entries.iter().map(|entry| entry_card(&theme, entry))))
    });
    column().gap(26).child(welcome).children(groups)
}

pub fn show_in_sidebar(ui: &mut Ui<Msg>, app: &App) {
    let line = app.open.and_then(|id| ui.layout().find(&format!("open-{id}")).map(|node| node.id));
    if let Some(line) = line {
        ui.scroll_into_view(line);
    }
}

pub fn tray_menu() -> Menu {
    Menu::new("Kitchen sink")
        .command("show_window")
        .separator()
        .commands(["dark_theme", "light_theme"])
        .separator()
        .command("quit")
}

fn theme_command(app: &App, name: &str, title: &str, preset: Preset) -> Command<Msg> {
    Command::simple(name, "Changes every colour.", Msg::Theme(preset))
        .title(title)
        .checked(Preset::of(&app.theme) == preset)
}

fn menu_button(theme: &Theme, name: &str, label: &str, message: Msg) -> Element<Msg> {
    let theme = *theme;
    row()
        .key(name)
        .label(label)
        .size(44, 44)
        .shrink(0)
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(ring_ready(&theme, theme.radius))
        .hovered(|paint| Paint { background: Some(theme.accent.with_alpha(0.12)), ..paint })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .on_press(message)
        .child(icon(Icon::Menu, 22.0, theme.text))
}

fn top_bar(app: &App, safe: Insets) -> Element<Msg> {
    let theme = app.theme;
    let title = app.open.and_then(find).map_or("Kitchen sink", |entry| entry.title);
    let clear = Color::TRANSPARENT;
    let edge = Border { width: 1.0, colors: Sides { top: clear, left: clear, right: clear, bottom: theme.line } };
    row()
        .height(52.0 + safe.top)
        .shrink(0)
        .padding(Insets { top: safe.top, left: 4.0 + safe.left, right: 4.0 + safe.right, bottom: 0.0 })
        .gap(4)
        .align(Align::Center)
        .paint(Paint { background: Some(theme.surface), border: Some(edge), ..Paint::default() })
        .child(menu_button(&theme, "drawer-open", "Open the menu", Msg::Drawer(true)))
        .child(text(title).font_size(16).weight(600).color(theme.text).truncate().expand(1))
}

fn in_drawer(app: &App, safe: Insets, page: Element<Msg>) -> Element<Msg> {
    let props = DrawerProps {
        size: SIDEBAR + safe.left,
        ..DrawerProps::new("drawer", "Menu", app.drawer, Callback::new(Msg::Drawer))
    };
    drawer(props, sidebar(app, safe), page)
}

fn window(cx: &mut Cx, app: &App) -> Element<Msg> {
    let theme = app.theme;
    let narrow = cx.screen().width < NARROW;
    let entry = app.open.and_then(find);
    let page = match entry {
        Some(entry) => entry_page(app, entry),
        None => home(app),
    };
    let safe = cx.safe_area();
    let (across, down) = if narrow { (12.0, 16.0) } else { (24.0, 26.0) };
    let left = if narrow { safe.left } else { 0.0 };
    let round = Insets { top: down, right: across + safe.right, bottom: down + safe.bottom, left: across + left };
    let page = scroll()
        .key(format!("page-{}", app.open.unwrap_or("home")))
        .expand(1)
        .align(Align::Center)
        .padding(round)
        .child(page.width(Length::Fill(1.0)).max_width(PAGE));
    let page =
        if narrow { page } else { column().expand(1).padding(Insets { top: safe.top, ..Insets::ZERO }).child(page) };
    let frame = if narrow { column().child(top_bar(app, safe)) } else { row().child(sidebar(app, safe)) };
    let frame = frame.size(Length::Fill(1.0), Length::Fill(1.0)).child(page);
    let flow = app.flow.clone();
    let tapped = move |_: &SeenKey| -> Option<Msg> {
        flow.tap();
        None
    };
    stack()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .provide(theme)
        .provide(app.given.clone())
        .provide(app.pads.clone())
        .provide(app.tube)
        .provide(app.behind)
        .provide(app.creature.clone())
        .provide(app.keymap.clone())
        .background(theme.background)
        .shortcut(command('k'), Msg::FocusSearch)
        .command(Command::simple("show_window", "Brings the window to the front.", Msg::Front).title("Show the window"))
        .command(theme_command(app, "dark_theme", "Dark", Preset::Dark))
        .command(theme_command(app, "light_theme", "Light", Preset::Light))
        .command(Command::simple("quit", "Closes the application.", Msg::Quit).title("Quit"))
        .on_keys(tapped)
        .child(app.behind.0.then(|| backdrop(&app.flow, Palette::quiet(&theme))))
        .child(if narrow { in_drawer(app, safe, frame) } else { frame })
}

pub fn view(app: &App) -> Element<Msg> {
    rendered(window, app.clone())
}
