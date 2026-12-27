use guipui::element::{Element, column, row, text};
use guipui::style::{Align, Length};
use guipui_widgets::controls::{Tone, button};

use crate::app::{App, Loaded, Msg};
use crate::platform::MADE_UP;
use crate::reveal::MANAGER;
use crate::tree::{Measure, Skipped};
use crate::view::{small, strong};
use crate::words;

pub fn details(app: &App, loaded: &Loaded) -> Element<Msg> {
    let theme = app.look.theme;
    let tree = &loaded.tree;
    let node = loaded.pointed_at.map_or(loaded.selected, |(node, _)| node);
    let about = tree.node(node);
    let kind = &tree.kinds[usize::from(about.kind)];
    let is_folder = about.is_folder();
    let selected_folder = loaded.selected_folder();
    let action = |label: &str, key: &str, message: Msg| {
        button(&theme, label, Tone::Plain).key(key).height(32).shrink(0).on_press(message)
    };
    row()
        .key("details")
        .width(Length::Fill(1.0))
        .height(56)
        .shrink(0)
        .pad_xy(14, 0)
        .gap(14)
        .align(Align::Center)
        .background(theme.surface)
        .border(1, theme.line)
        .child(
            (!is_folder)
                .then(|| row().size(14, 14).shrink(0).radius(3).background(app.look.hue(app.slot(kind))).decorative()),
        )
        .child(
            column()
                .expand(1)
                .width(0)
                .gap(2)
                .child(strong(tree.name(node), 13.0).color(theme.text).truncate_middle())
                .child(small(app, tree.path(node).to_string_lossy()).truncate_middle()),
        )
        .children(facts(app, loaded).into_iter().map(|(name, value)| fact(app, name, value)))
        .child(skipped(app, loaded))
        .child((loaded.zoom != selected_folder).then(|| action("Zoom in", "zoom-in", Msg::ZoomToSelected)))
        .child((!MADE_UP).then(|| action(MANAGER.invitation(), "reveal", Msg::RevealSelected)))
}

fn facts(app: &App, loaded: &Loaded) -> Vec<(&'static str, String)> {
    let tree = &loaded.tree;
    let node = loaded.pointed_at.map_or(loaded.selected, |(node, _)| node);
    let about = tree.node(node);
    let total = loaded.arranged.total(tree, node);
    let whole = loaded.arranged.whole().bytes;
    let changed = words::ago(tree.changed[node as usize], tree.scanned_at);
    if about.is_folder() {
        let measured = if app.choices.measure == Measure::Disk { "On disk" } else { "Apparent" };
        return vec![
            (measured, words::size(total.bytes)),
            ("Of everything", words::share(total.bytes, whole)),
            ("Holds", words::files(total.files)),
            ("Changed", changed),
        ];
    }
    let on_disk = match about.counted_elsewhere() {
        true => format!("{}, counted at another name", words::size(about.disk)),
        false => words::size(about.disk),
    };
    if about.is_symlink() {
        return vec![("Symbolic link", "Not followed".to_owned()), ("Changed", changed)];
    }
    vec![
        ("On disk", on_disk),
        ("Apparent", words::size(about.apparent)),
        ("Of everything", words::share(total.bytes, whole)),
        ("Changed", changed),
    ]
}

fn fact(app: &App, name: &str, value: String) -> Element<Msg> {
    column()
        .shrink(0)
        .min_width(92)
        .gap(2)
        .child(small(app, name))
        .child(text(value).font_size(13).color(app.look.theme.text))
}

fn skipped(app: &App, loaded: &Loaded) -> Option<Element<Msg>> {
    let failed = loaded.failures();
    let private = loaded.left_out(Skipped::Private);
    let words = match (failed + private) as u64 {
        0 if loaded.tree.skipped.is_empty() => return None,
        0 => "Not followed".to_owned(),
        count => words::counted(count, "folder not read", "folders not read"),
    };
    let button = button(&app.look.theme, words, Tone::Quiet);
    Some(
        button
            .key("skipped")
            .height(32)
            .shrink(0)
            .hint("See which folders were left out, and why")
            .on_press(Msg::ShowSkipped(true)),
    )
}
