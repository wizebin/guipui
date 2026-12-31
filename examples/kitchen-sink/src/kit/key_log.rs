use guipui::access::Live;
use guipui::element::{Element, column, row, text};
use guipui::style::Align;
use guipui::text::commands::SeenKey;
use guipui_widgets::code::MONOSPACE;
use guipui_widgets::theme::Theme;

const KEPT: usize = 40;

#[derive(Clone, Debug, PartialEq)]
pub struct Logged {
    key: SeenKey,
    times: u32,
}

pub fn log_key(log: &mut Vec<Logged>, key: &SeenKey) {
    match log.first_mut() {
        Some(last) if last.key == *key => last.times += 1,
        _ => log.insert(0, Logged { key: key.clone(), times: 1 }),
    }
    log.truncate(KEPT);
}

fn line<M: Clone>(theme: &Theme, logged: &Logged) -> Element<M> {
    let Logged { key, times } = logged;
    let small = theme.text_size - 1.0;
    let cap = row()
        .pad_xy(8, 3)
        .shrink(0)
        .paint(theme.boxed(theme.raised, theme.line))
        .child(text(key.shortcut.to_string()).font_size(small).weight(600).color(theme.text));
    let did = match &key.command {
        Some(command) => text(command.to_string()).color(theme.accent),
        None => text("no command").color(theme.muted),
    };
    let again = (*times > 1).then(|| text(format!("x{times}")).font_size(small).color(theme.muted));
    row()
        .gap(10)
        .align(Align::Center)
        .child(row().width(130).shrink(0).child(cap))
        .child(did.font(MONOSPACE).font_size(small).truncate().expand(1))
        .child(again)
}

pub fn key_log<M: Clone>(theme: &Theme, log: &[Logged]) -> Element<M> {
    let empty = log.is_empty().then(|| text("Press some keys").font_size(theme.text_size).color(theme.muted));
    let lines: Vec<Element<M>> = log.iter().map(|logged| line(theme, logged)).collect();
    column().gap(6).live(Live::Polite).child(empty).children(lines)
}
