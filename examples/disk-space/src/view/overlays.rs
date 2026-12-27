use std::sync::Arc;
use std::sync::atomic::Ordering;

use guipui::access::Role;
use guipui::component::copy;
use guipui::element::{Element, column, list, row, text};
use guipui::style::{Align, Float, Justify, Length};
use guipui_widgets::controls::{Tone, button, panel};
use guipui_widgets::dialog::dialog;
use guipui_widgets::menu::{MenuItem, menu, popup};

use crate::app::{App, Loaded, Msg, Underway};
use crate::colors::Look;
use crate::platform::MADE_UP;
use crate::reveal::MANAGER;
use crate::tree::{NodeIndex, Skipped, Tree};
use crate::view::{small, strong};
use crate::words;

const SKIPPED_ROW: f32 = 40.0;
const TALLEST_LIST: f32 = 320.0;

fn middle(content: Element<Msg>) -> Element<Msg> {
    column()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .expand(1)
        .justify(Justify::Center)
        .align(Align::Center)
        .child(content)
}

pub fn start(app: &App) -> Element<Msg> {
    let theme = app.look.theme;
    let choice = |label: &str, key: &str, message: Msg| {
        button(&theme, label, Tone::Plain).key(key).expand(1).width(0).on_press(message)
    };
    middle(
        panel(&theme)
            .width(460)
            .pad(28)
            .gap(16)
            .child(strong("What's taking up the space?", 22.0).color(theme.text))
            .child(
                text("Choose a folder, or drop one here. Files are only looked at, never changed.")
                    .font_size(14)
                    .color(theme.muted),
            )
            .child(button(&theme, "Choose a folder", Tone::Primary).key("choose").on_press(Msg::ChooseFolder))
            .child(row().gap(10).child(choice("Home folder", "home", Msg::OpenHome)).child(choice(
                "This whole disk",
                "disk",
                Msg::OpenDisk,
            ))),
    )
}

pub fn reading_card(app: &App, underway: &Underway) -> Element<Msg> {
    let theme = app.look.theme;
    let progress = &underway.progress;
    let files = progress.files.load(Ordering::Relaxed);
    let folders = progress.folders.load(Ordering::Relaxed);
    let bytes = progress.bytes.load(Ordering::Relaxed);
    let unread = progress.unread.load(Ordering::Relaxed);
    let found = format!("{} in {}", words::files(files), words::counted(folders, "folder", "folders"));
    let seconds = underway.started.elapsed().as_secs();
    middle(
        panel(&theme)
            .width(460)
            .pad(28)
            .gap(12)
            .child(text(format!("Reading {}", underway.name)).font_size(16).color(theme.text).truncate_middle())
            .child(strong(words::size(bytes), 34.0).color(theme.text))
            .child(text(found).font_size(14).color(theme.text))
            .child(small(app, progress.current().to_string_lossy()).truncate_middle())
            .child(
                row()
                    .align(Align::Center)
                    .justify(Justify::SpaceBetween)
                    .child(small(
                        app,
                        match unread {
                            0 => format!("{seconds} s"),
                            _ => format!("{seconds} s, {} not read", words::counted(unread, "folder", "folders")),
                        },
                    ))
                    .child(button(&theme, "Stop", Tone::Plain).key("stop").on_press(Msg::Stop)),
            ),
    )
}

pub fn problem(app: &App, words: &str) -> Element<Msg> {
    let theme = app.look.theme;
    row()
        .key("problem")
        .width(Length::Fill(1.0))
        .shrink(0)
        .pad_xy(14, 6)
        .align(Align::Center)
        .justify(Justify::SpaceBetween)
        .background(theme.danger.with_alpha(0.22))
        .child(text(words).font_size(13).color(theme.text))
        .child(button(&theme, "Dismiss", Tone::Quiet).key("dismiss").height(28).on_press(Msg::ForgetProblem))
}

pub fn file_menu(app: &App, loaded: &Loaded) -> Option<Element<Msg>> {
    let (node, at) = app.menu?;
    let tree = &loaded.tree;
    let is_folder = tree.node(node).is_folder();
    let kind = tree.kinds[usize::from(tree.node(node).kind)].clone();
    let path = tree.path(node).to_string_lossy().into_owned();
    let mut items = Vec::new();
    if !MADE_UP {
        items.push(MenuItem::new(MANAGER.invitation(), Msg::Reveal(node)).key("menu-reveal"));
    }
    if is_folder {
        items.push(MenuItem::new("Zoom in", Msg::Zoom(node)).key("menu-zoom"));
        items.push(MenuItem::new("Read this folder again", Msg::Rescan(node)).key("menu-rescan"));
    } else {
        let label = format!("Highlight {}", words::kind(&kind));
        items.push(MenuItem::new(label, (Msg::LightKind(kind), Msg::CloseMenu)).key("menu-kind"));
        items.push(MenuItem::new("Read its folder again", Msg::Rescan(node)).key("menu-rescan"));
    }
    let first = items.remove(0).autofocus();
    items.insert(0, first);
    items.push(MenuItem::Separator);
    items.push(MenuItem::new("Copy path", (copy(path), Msg::CloseMenu)).key("menu-copy"));
    Some(popup(menu(&app.look.theme, items).key("menu"), Float::at(at), Msg::CloseMenu))
}

pub fn skipped_dialog(app: &App, loaded: &Loaded) -> Element<Msg> {
    let theme = app.look.theme;
    let look = app.look;
    let tree = loaded.tree.clone();
    let rows: Arc<Vec<(NodeIndex, Skipped)>> = Arc::new(tree.skipped.clone());
    let height = (rows.len() as f32 * SKIPPED_ROW).clamp(SKIPPED_ROW, TALLEST_LIST);
    let private = loaded.left_out(Skipped::Private);
    let mut body = vec![
        list(rows.len(), SKIPPED_ROW, move |place| skipped_row(&look, &tree, rows[place]))
            .key("skipped-list")
            .width(Length::Fill(1.0))
            .height(height)
            .role(Role::List)
            .label("Folders left out"),
    ];
    if private > 0 {
        let words = "The system asks before an application looks in private folders, once for each. Giving this \
                     application Full Disk Access in System Settings includes them without asking.";
        body.push(text(words).font_size(13).color(theme.muted));
        body.push(
            button(&theme, "Include them, asking for each", Tone::Plain).key("private").on_press(Msg::IncludePrivate),
        );
    }
    body.push(button(&theme, "Close", Tone::Primary).key("close").autofocus().on_press(Msg::ShowSkipped(false)));
    dialog(&theme, "Folders left out", body, Msg::ShowSkipped(false))
}

fn skipped_row(look: &Look, tree: &Tree, (node, why): (NodeIndex, Skipped)) -> Element<Msg> {
    let theme = look.theme;
    column()
        .justify(Justify::Center)
        .gap(1)
        .role(Role::ListItem)
        .child(text(tree.path(node).to_string_lossy()).font_size(13).color(theme.text).truncate_middle())
        .child(text(why.words()).font_size(12).color(theme.muted))
}
