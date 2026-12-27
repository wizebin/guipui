use std::path::PathBuf;

use guipui::access::Role;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, canvas, column, row, scroll, text};
use guipui::geometry::Insets;
use guipui::paint::Paint;
use guipui::platform::Cursor;
use guipui::style::{Align, Float, Justify, Length};
use guipui_widgets::controls::{Tone, button, divider, switch, tabs};
use guipui_widgets::menu::{MenuItem, menu, popup};
use guipui_widgets::shortcuts::{ShortcutsProps, shortcuts};
use guipui_widgets::theme::{Theme, theme};

use crate::app::{App, Kind, Msg, Notice};
use crate::display::Display;
use crate::files::{Thumb, is_gif};
use crate::folder::short;
use crate::settings::{DELAYS, LIMITS, RATES};
use crate::shortcuts::{CAN_LISTEN, Quick};
use crate::view::glyphs::Glyph;
use crate::view::parts::{Choice, choices, icon_button, icon_text_button, sheet, small, tile, words};

const PREVIEW: f32 = 176.0;
const SMALL_PREVIEW: f32 = 132.0;
const RECENT: (f32, f32) = (56.0, 40.0);
const INSIDE: f32 = 318.0;

pub fn panel(app: &App, theme: &Theme) -> Element<Msg> {
    let picked = if app.kind == Kind::Picture { 0 } else { 1 };
    let pick: Callback<usize, Msg> =
        Callback::new(|place| Msg::Kind(if place == 0 { Kind::Picture } else { Kind::Gif }));
    let starts = match app.kind {
        Kind::Picture => pictures(app, theme),
        Kind::Gif => recordings(app, theme),
    };
    if app.shortcuts_open {
        return keys(app, theme);
    }
    let body = scroll()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .pad_xy(14, 12)
        .gap(12)
        .child(app.notice.as_ref().map(|notice| told(theme, notice)))
        .child(app.finishing.then(|| card(theme).child(words(theme, "Finishing the GIF..."))))
        .child(starts)
        .child(delays(app, theme))
        .child(divider(theme))
        .child(last(app, theme))
        .child(recent(app, theme));
    sheet(theme)
        .key("panel")
        .focus_scope()
        .on_back(Msg::Close)
        .role(Role::Dialog)
        .label("Screenshot")
        .child(header(app, theme))
        .child(row().pad_xy(8, 0).child(tabs(theme, &["Picture", "GIF"], picked, pick)))
        .child(divider(theme))
        .child(body)
        .child(divider(theme))
        .child(if app.in_page { made_up(theme) } else { folder(app, theme) })
}

fn keys(app: &App, theme: &Theme) -> Element<Msg> {
    let commands = Quick::ALL.map(Quick::info).to_vec();
    let props = ShortcutsProps { commands, keymap: app.keymap.clone(), on_change: Callback::new(Msg::Remap) };
    let trouble = app.unheard.iter().map(|(quick, why)| {
        let said = format!("{} has no working shortcut: {why}.", quick.title());
        text(said).key(format!("unheard-{}", quick.name())).font_size(13).color(theme.danger)
    });
    let body = scroll()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .pad_xy(14, 12)
        .gap(12)
        .child(small(theme, "These work whatever application you're in. Press one to change it."))
        .child(shortcuts(props).width(Length::Fill(1.0)))
        .children(trouble);
    let done = button(theme, "Done", Tone::Quiet).height(28).pad_xy(8, 0).key("shortcuts-done");
    let top = row()
        .width(Length::Fill(1.0))
        .padding(Insets { left: 16.0, right: 10.0, top: 10.0, bottom: 10.0 })
        .align(Align::Center)
        .child(words(theme, "Shortcuts").font_size(16).weight(600).expand(1))
        .child(done.autofocus().on_press(Msg::Shortcuts(false)));
    sheet(theme)
        .key("panel")
        .focus_scope()
        .on_back(Msg::Shortcuts(false))
        .role(Role::Dialog)
        .label("Screenshot shortcuts")
        .child(top)
        .child(divider(theme))
        .child(body)
}

fn header(app: &App, theme: &Theme) -> Element<Msg> {
    let light = app.settings.light;
    let (shape, name) = if light { (Glyph::Moon, "Dark colours") } else { (Glyph::Sun, "Light colours") };
    row()
        .width(Length::Fill(1.0))
        .padding(Insets { left: 16.0, right: 10.0, top: 10.0, bottom: 2.0 })
        .gap(4)
        .align(Align::Center)
        .child(words(theme, "Screenshot").font_size(16).weight(600).expand(1))
        .child(CAN_LISTEN.then(|| icon_button(theme, "shortcuts", Glyph::Keyboard, "Shortcuts", Msg::Shortcuts(true))))
        .child(icon_button(theme, "light", shape, name, Msg::Light(!light)))
        .child(
            (!app.in_page)
                .then(|| button(theme, "Quit", Tone::Quiet).height(28).pad_xy(8, 0).key("quit").on_press(Msg::Quit)),
        )
}

fn card(theme: &Theme) -> Element<Msg> {
    column().width(Length::Fill(1.0)).pad(12).gap(10).paint(theme.boxed(theme.surface, theme.line))
}

fn told(theme: &Theme, notice: &Notice) -> Element<Msg> {
    let plain = |said: &str| text(said).font_size(13).color(theme.text);
    match notice {
        Notice::NoPermission => card(theme)
            .key("permission")
            .border(1.0, theme.accent)
            .child(words(theme, "Allow screen recording first").weight(600))
            .child(plain(
                "macOS keeps the screen private until you allow it. In System Settings, under Privacy & Security, \
                 open Screen & System Audio Recording and turn this app on. Then quit it here and open it again.",
            ))
            .child(
                row()
                    .gap(8)
                    .child(button(theme, "Ask macOS", Tone::Primary).height(30).key("ask").on_press(Msg::AskPermission))
                    .child(
                        button(theme, "Open Settings", Tone::Plain)
                            .height(30)
                            .key("settings")
                            .on_press(Msg::OpenPermission),
                    ),
            ),
        Notice::Problem(why) => dismissable(theme, plain(why)).border(1.0, theme.danger).key("problem"),
        Notice::Done(what) => dismissable(theme, plain(what)).key("done"),
    }
}

fn dismissable(theme: &Theme, said: Element<Msg>) -> Element<Msg> {
    let close = icon_button(theme, "dismiss", Glyph::Close, "Dismiss", Msg::Dismiss);
    card(theme).pad_xy(12, 6).child(row().gap(8).align(Align::Center).child(said.expand(1)).child(close))
}

#[derive(Clone, PartialEq)]
struct DisplayMenu {
    displays: Vec<(u32, String)>,
    ready: bool,
}

fn display_tile(cx: &mut Cx, props: &DisplayMenu) -> Element<Msg> {
    let theme = theme(cx);
    let open = cx.state("open", || false);
    let hint = "One whole display";
    if let ([(only, _)], true) = (props.displays.as_slice(), props.ready) {
        return tile(&theme, "display", Glyph::Display, "Display", hint, Some(Msg::Display(*only)));
    }
    let shown = tile(&theme, "display", Glyph::Display, "Display", hint, None);
    if !props.ready || props.displays.is_empty() {
        return shown;
    }
    let choices = props.displays.iter().map(|(id, name)| {
        MenuItem::new(name.clone(), (open.set(false), Msg::Display(*id))).key(format!("display-{id}"))
    });
    let list = popup(menu(&theme, choices.collect()).label("Displays"), Float::below().gap(4), open.set(false));
    tile(&theme, "display", Glyph::Display, "Display", hint, Some(Msg::Dismiss))
        .on_press(open.toggle())
        .expanded(*open.get())
        .child(open.get().then_some(list))
}

fn pictures(app: &App, theme: &Theme) -> Element<Msg> {
    let ready = |message: Msg| (!app.finishing).then_some(message);
    let named = |display: &Display| {
        (display.id, format!("{} ({} \u{d7} {})", display.name, display.pixels.0, display.pixels.1))
    };
    let menu = DisplayMenu { displays: app.displays.iter().map(named).collect(), ready: !app.finishing };
    row()
        .width(Length::Fill(1.0))
        .gap(8)
        .child(tile(theme, "area", Glyph::Area, "Area", "Drag over what you want", ready(Msg::Area)).autofocus())
        .child(tile(theme, "window", Glyph::Window, "Window", "Pick a window", ready(Msg::Window)))
        .child(component(display_tile, menu).width(Length::Fill(1.0)))
        .child(tile(
            theme,
            "everything",
            Glyph::Everything,
            "Everything",
            "Every display in one picture",
            ready(Msg::Everything),
        ))
}

fn chosen(all: &[u32], now: u32, name: fn(u32) -> (String, String), press: fn(u32) -> Msg) -> Vec<Choice> {
    let one = |value: &u32| {
        let (name, label) = name(*value);
        Choice { name, label, chosen: *value == now, press: press(*value) }
    };
    all.iter().map(one).collect()
}

fn recordings(app: &App, theme: &Theme) -> Element<Msg> {
    let settings = &app.settings;
    let rates = chosen(&RATES, settings.rate, |rate| (rate.to_string(), format!("{rate} frames a second")), Msg::Rate);
    let limits = chosen(
        &LIMITS,
        settings.limit,
        |seconds| match seconds {
            0..60 => (format!("{seconds} s"), format!("Stop after {seconds} seconds")),
            _ => (format!("{} min", seconds / 60), format!("Stop after {} minutes", seconds / 60)),
        },
        Msg::Limit,
    );
    let dense = app.displays.iter().any(|display| display.scale > 1.0);
    let full = dense.then(|| {
        switch(theme, settings.full, "Full density, for bigger files").key("full").on_press(Msg::Full(!settings.full))
    });
    let start = (!app.finishing).then_some(Msg::Area);
    column()
        .width(Length::Fill(1.0))
        .gap(10)
        .child(
            tile(theme, "area", Glyph::Area, "Choose an area to record", "Drag over what you want", start).autofocus(),
        )
        .child(choices(theme, "rate", "Frames/s", rates))
        .child(choices(theme, "limit", "Stop after", limits))
        .child(full)
}

fn delays(app: &App, theme: &Theme) -> Element<Msg> {
    let all = chosen(
        &DELAYS,
        app.settings.delay,
        |seconds| match seconds {
            0 => ("None".to_owned(), "No delay".to_owned()),
            _ => (format!("{seconds} s"), format!("Wait {seconds} seconds")),
        },
        Msg::Delay,
    );
    choices(theme, "delay", "Delay", all)
}

fn fit(thumb: &Thumb, wide: f32, tall: f32) -> (f32, f32) {
    let size = thumb.canvas.size();
    let ratio = (wide / size.width.max(1.0)).min(tall / size.height.max(1.0)).min(1.0);
    ((size.width * ratio).max(1.0), (size.height * ratio).max(1.0))
}

fn last(app: &App, theme: &Theme) -> Element<Msg> {
    let tall = if app.kind == Kind::Gif { SMALL_PREVIEW } else { PREVIEW };
    let frame = column()
        .width(Length::Fill(1.0))
        .height(tall)
        .justify(Justify::Center)
        .align(Align::Center)
        .clip()
        .paint(theme.boxed(theme.surface, theme.line));
    let Some((path, thumb)) = app.shown_thumb() else {
        return frame.key("preview").child(small(theme, "What you capture shows here"));
    };
    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let (width, height) = fit(thumb, INSIDE - 12.0, tall - 12.0);
    let picture = canvas(&thumb.canvas).size(width, height).label(format!("Preview of {name}"));
    let kind = if is_gif(path) { "GIF, first frame" } else { "Picture" };
    let copy = (!is_gif(path)).then_some(Msg::Copy);
    let copy = (!app.in_page).then(|| icon_text_button(theme, "copy", Glyph::Copy, "Copy", copy));
    let shape = if app.in_page { Glyph::Download } else { Glyph::Folder };
    let reveal = match () {
        () if app.in_page => "Download",
        () if cfg!(target_os = "macos") => "Show in Finder",
        () if cfg!(windows) => "Show in Explorer",
        () => "Show in folder",
    };
    column()
        .width(Length::Fill(1.0))
        .gap(8)
        .child(frame.key("preview").child(picture))
        .child(
            column()
                .gap(2)
                .child(text(name).font_size(13).color(theme.text).truncate_middle())
                .child(small(theme, format!("{kind}, {} \u{d7} {} pixels", thumb.width, thumb.height))),
        )
        .child(row().gap(8).child(copy).child(icon_text_button(theme, "reveal", shape, reveal, Some(Msg::Reveal))))
}

fn recent(app: &App, theme: &Theme) -> Option<Element<Msg>> {
    let known = |path: &PathBuf| app.thumbs.get(path).map(|thumb| (path.clone(), thumb.clone()));
    let all: Vec<(PathBuf, Thumb)> = app.settings.recent.iter().filter_map(known).collect();
    let one = |(place, (path, thumb)): (usize, (PathBuf, Thumb))| {
        let shown = app.shown.as_ref() == Some(&path);
        let edge = if shown { theme.accent } else { theme.line };
        let (width, height) = fit(&thumb, RECENT.0 - 6.0, RECENT.1 - 6.0);
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let theme = *theme;
        row()
            .key(format!("recent-{place}"))
            .size(RECENT.0, RECENT.1)
            .align(Align::Center)
            .justify(Justify::Center)
            .paint(theme.boxed(theme.surface, edge))
            .hovered(|paint| Paint { background: Some(theme.line), ..paint })
            .focused(|paint| theme.focused(paint))
            .cursor(Cursor::Pointer)
            .on_press(Msg::Show(path))
            .role(Role::ListItem)
            .selected(shown)
            .label(name.clone())
            .hint(name)
            .child(canvas(&thumb.canvas).size(width, height).decorative())
    };
    (all.len() > 1).then(|| {
        row()
            .key("recent")
            .gap(9)
            .role(Role::List)
            .label("Recent captures")
            .children(all.into_iter().enumerate().map(one))
    })
}

fn made_up(theme: &Theme) -> Element<Msg> {
    column()
        .width(Length::Fill(1.0))
        .pad_xy(16, 10)
        .gap(2)
        .child(words(theme, "This desktop is made up").font_size(13))
        .child(small(theme, "What you take stays in this page until you download it."))
}

fn folder(app: &App, theme: &Theme) -> Element<Msg> {
    let own = app.settings.folder.is_some();
    let place = short(&app.folder(), app.home.as_deref());
    let usual = own.then(|| {
        button(theme, "Reset", Tone::Quiet)
            .height(28)
            .pad_xy(8, 0)
            .key("system-folder")
            .hint("Save where the system puts screenshots")
            .on_press(Msg::SystemFolder)
    });
    row()
        .width(Length::Fill(1.0))
        .padding(Insets { left: 16.0, right: 10.0, top: 8.0, bottom: 8.0 })
        .gap(6)
        .align(Align::Center)
        .child(
            column()
                .expand(1)
                .gap(1)
                .child(small(theme, if own { "Saving in" } else { "Saving in, as the system does" }))
                .child(text(place).font_size(13).color(theme.text).truncate_middle()),
        )
        .child(usual)
        .child(button(theme, "Change", Tone::Plain).height(28).pad_xy(10, 0).key("folder").on_press(Msg::ChooseFolder))
}
