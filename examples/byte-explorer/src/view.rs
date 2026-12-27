use guipui::command::Command;
use guipui::component::{Cx, copy};
use guipui::element::{Element, column, row, text};
use guipui::event::{Key, Shortcut};
use guipui::menu::Menu;
use guipui::style::{Align, Justify, Length};
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::menu_bar::{MenuBarProps, menu_bar};
use guipui_widgets::theme::Theme;
use guipui_window::NATIVE_MENUS;

use crate::app::{App, Leaving, Msg};
use crate::find::Way;
use crate::format::Format;

mod bytes;
mod dialogs;
mod finder;
mod panel;
mod strip;
mod toolbar;

/// Puts `App::copied` on the clipboard, which only the interface can do in a browser.
pub const COPY_NOW: &str = "copy_now";
pub const PER_ROW: [u64; 5] = [8, 16, 24, 32, 64];
pub const MONO: &str = "JetBrains Mono NL";
const NARROW: f32 = 760.0;
pub const SIDE_KEYS: [&str; 2] = ["side-0", "side-1"];

pub fn page(app: &App) -> Element<Msg> {
    let theme = app.theme;
    let commands = commands(app);
    let bar = (!NATIVE_MENUS)
        .then(|| menu_bar(MenuBarProps { menus: menus(), commands: commands.clone(), keymap: Default::default() }));
    let body = if app.document.is_some() { workspace(app) } else { welcome(app) };
    let page = column()
        .fill()
        .provide(theme)
        .background(theme.background)
        .color(theme.text)
        .child(bar.map(|bar| row().width(Length::Fill(1.0)).background(theme.surface).pad_xy(6, 2).child(bar)))
        .child(app.document.is_some().then(|| toolbar::toolbar(app)))
        .child(app.finding.as_ref().map(|finding| finder::finder(app, finding)))
        .child(body)
        .child(toolbar::status(app))
        .child(dialogs::over(app));
    commands.into_iter().fold(page, Element::command)
}

fn workspace(app: &App) -> Element<Msg> {
    let main = row()
        .width(Length::Fill(1.0))
        .expand(1)
        .align(Align::Stretch)
        .child(bytes::bytes(app))
        .child(strip::strip(app));
    sides(SidesProps { panel: app.panel, children: vec![main, panel::panel(app)] })
}

/// The bytes with the panel beside them, or below on a narrow screen.
#[component]
fn sides(cx: &mut Cx, panel: bool, children: Vec<Element<Msg>>) -> Element<Msg> {
    let narrow = cx.screen().width < NARROW;
    let mut children = children.into_iter();
    let main = children.next();
    let beside = children.next().filter(|_| panel);
    let holder = if narrow { column() } else { row() };
    let beside =
        beside.map(|beside| if narrow { beside.width(Length::Fill(1.0)).height(Length::Parent(0.4)) } else { beside });
    holder.width(Length::Fill(1.0)).expand(1).align(Align::Stretch).child(main).child(beside)
}

fn welcome(app: &App) -> Element<Msg> {
    let theme = &app.theme;
    column()
        .width(Length::Fill(1.0))
        .expand(1)
        .justify(Justify::Center)
        .align(Align::Center)
        .gap(14)
        .child(text("Byte explorer").font_size(30).weight(700))
        .child(words(theme, "Open a file of any size, or drop one here, to see what's in it.").color(theme.muted))
        .child(
            row()
                .gap(10)
                .pad(8)
                .child(button(theme, "Open a file", Tone::Primary).key("open").on_press(Msg::Leave(Leaving::Ask)))
                .child(
                    button(theme, "Look at a sample", Tone::Plain).key("sample").on_press(Msg::Leave(Leaving::Sample)),
                ),
        )
}

/// Text at the size of the theme, which isn't handed down as its colour is.
fn words(theme: &Theme, words: impl Into<String>) -> Element<Msg> {
    text(words.into()).font_size(theme.text_size)
}

fn main_key(letter: char) -> Shortcut {
    Shortcut::main(Key::Character(letter))
}

fn commands(app: &App) -> Vec<Command<Msg>> {
    let has_file = app.length() > 0;
    let document = app.document.as_ref();
    let simple = |name: &'static str, title: &'static str, does: &'static str, message: Msg| {
        Command::simple(name, does, message).title(title)
    };
    let needs_file = |command: Command<Msg>| command.only_if(has_file, "There's no file open");
    let copied = app.copied.clone().map(|words| Command::simple(COPY_NOW, "", copy(words)).private());
    let usual = vec![
        simple("open", "Open...", "Opens a file.", Msg::Leave(Leaving::Ask)).shortcut(main_key('o')),
        simple("sample", "Open the sample", "Opens a made-up file.", Msg::Leave(Leaving::Sample)),
        needs_file(simple("save", "Save", "Writes the changes to the file.", Msg::Save)).shortcut(main_key('s')),
        needs_file(simple("save_as", "Save as...", "Writes everything to another file.", Msg::SaveAs))
            .shortcut(main_key('s').shift()),
        simple("undo", "Undo", "Takes back the last change.", Msg::Undo)
            .shortcut(main_key('z'))
            .only_if(document.is_some_and(|document| document.can_undo()), "There's nothing to undo"),
        simple("redo", "Redo", "Makes the change again.", Msg::Redo)
            .shortcut(main_key('z').shift())
            .also(main_key('y'))
            .only_if(document.is_some_and(|document| document.can_redo()), "There's nothing to do again"),
        needs_file(simple("copy", "Copy", "Copies the selection as it's shown.", Msg::Copy(None)))
            .shortcut(main_key('c')),
        needs_file(simple("copy_hex", "Copy as hex", "", Msg::Copy(Some(Format::Hex)))).shortcut(main_key('c').shift()),
        needs_file(simple("copy_text", "Copy as text", "", Msg::Copy(Some(Format::Text)))),
        needs_file(simple("copy_base64", "Copy as Base64", "", Msg::Copy(Some(Format::Base64)))),
        needs_file(simple("paste", "Paste over", "Writes what was copied over the bytes here.", Msg::Paste))
            .shortcut(main_key('v')),
        needs_file(simple("select_all", "Select all", "", Msg::SelectAll)).shortcut(main_key('a')),
        needs_file(simple("find", "Find...", "Looks for bytes or text.", Msg::OpenFind)).shortcut(main_key('f')),
        needs_file(simple("find_next", "Find next", "", Msg::Find(Way::Next)))
            .shortcut(main_key('g'))
            .also(Key::Function(3)),
        needs_file(simple("find_previous", "Find previous", "", Msg::Find(Way::Previous)))
            .shortcut(main_key('g').shift())
            .also(Shortcut::new(Key::Function(3)).shift()),
        needs_file(simple("go_to", "Go to offset...", "Moves to a place in the file.", Msg::AskWhere))
            .shortcut(main_key('j'))
            .also(main_key('l')),
        needs_file(simple("highlight", "Highlight the selection...", "", Msg::NewHighlight))
            .shortcut(main_key('h').shift()),
        simple("next_highlight", "Next highlight", "", Msg::NextHighlight(Way::Next))
            .shortcut(Key::Function(4))
            .only_if(!app.highlights.is_empty(), "There are no highlights"),
        simple("previous_highlight", "Previous highlight", "", Msg::NextHighlight(Way::Previous))
            .shortcut(Shortcut::new(Key::Function(4)).shift())
            .only_if(!app.highlights.is_empty(), "There are no highlights"),
        simple("panel", "Side panel", "Shows or hides the panel.", Msg::TogglePanel)
            .shortcut(main_key('b'))
            .checked(app.panel),
        simple("palette", "Find a command...", "", Msg::OpenPalette).shortcut(main_key('p').shift()),
    ];
    usual.into_iter().chain(copied).collect()
}

pub fn menus() -> Vec<Menu> {
    vec![
        Menu::new("File").command("open").command("sample").separator().commands(["save", "save_as"]),
        Menu::new("Edit")
            .commands(["undo", "redo"])
            .separator()
            .command("copy")
            .menu(Menu::new("Copy as").commands(["copy_hex", "copy_text", "copy_base64"]))
            .commands(["paste", "select_all"]),
        Menu::new("Go")
            .commands(["go_to", "find", "find_next", "find_previous"])
            .separator()
            .commands(["next_highlight", "previous_highlight"]),
        Menu::new("View").command("highlight").separator().commands(["panel", "palette"]),
    ]
}
