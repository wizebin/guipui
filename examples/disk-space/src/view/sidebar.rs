use std::sync::Arc;

use guipui::access::Role;
use guipui::element::{Element, column, list, row, text};
use guipui::event::Direction;
use guipui::geometry::Insets;
use guipui::paint::{Color, Paint, Transform};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length, TextAlign};
use guipui_widgets::controls::divider;
use guipui_widgets::icons::chevron;

use crate::app::{App, KindRow, Loaded, Msg, Row};
use crate::arrange::{Arranged, Column, Sorting};
use crate::colors::Look;
use crate::highlight::Highlight;
use crate::tree::{NodeIndex, Tree};
use crate::view::{small, strong};
use crate::words;

pub const ROW: f32 = 26.0;
const INDENT: f32 = 14.0;
const DEEPEST_INDENT: u16 = 12;
const SIZE_WIDTH: f32 = 74.0;
const FILES_WIDTH: f32 = 62.0;
const CHANGED_WIDTH: f32 = 78.0;
const BAR_WIDTH: f32 = 44.0;
const FADED: f32 = 0.6;

pub fn sidebar(app: &App, loaded: &Loaded) -> Element<Msg> {
    let theme = app.look.theme;
    column()
        .width(app.sidebar)
        .height(Length::Fill(1.0))
        .shrink(0)
        .background(theme.surface)
        .child(headings(app))
        .child(divider(&theme))
        .child(tree(app, loaded))
        .child(divider(&theme))
        .child(kinds(app, loaded))
}

fn headings(app: &App) -> Element<Msg> {
    row()
        .height(30)
        .shrink(0)
        .padding(Insets { left: 14.0, right: 14.0, ..Insets::ZERO })
        .align(Align::Center)
        .child(heading(app, Column::Name, "Name", None))
        .child(heading(app, Column::Size, "Size", Some(SIZE_WIDTH + BAR_WIDTH)))
        .child(heading(app, Column::Files, "Files", Some(FILES_WIDTH)))
        .child(heading(app, Column::Changed, "Changed", Some(CHANGED_WIDTH)))
}

fn heading(app: &App, column: Column, name: &'static str, width: Option<f32>) -> Element<Msg> {
    let theme = app.look.theme;
    let Sorting { column: sorted, descending } = app.choices.sorting;
    let chosen = sorted == column;
    let turn = if descending { 0.0 } else { std::f32::consts::PI };
    let arrow = chevron(10.0, theme.muted).transform(Transform { rotate: turn, ..Transform::default() }).decorative();
    let order = match (chosen, descending) {
        (false, _) => name.to_owned(),
        (true, true) => format!("{name}, sorted downward"),
        (true, false) => format!("{name}, sorted upward"),
    };
    let heading = row()
        .key(format!("sort-{name}"))
        .height(24)
        .gap(4)
        .radius(4)
        .align(Align::Center)
        .justify(if width.is_some() { Justify::End } else { Justify::Start })
        .hovered(|paint| Paint { background: Some(theme.raised), ..paint })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .on_press(Msg::SortBy(column))
        .role(Role::ColumnHeader)
        .label(order)
        .selected(chosen)
        .child(chosen.then_some(arrow))
        .child(text(name).font_size(12).color(if chosen { theme.text } else { theme.muted }));
    match width {
        Some(width) => heading.width(width).shrink(0),
        None => heading.expand(1),
    }
}

#[derive(Clone)]
struct TreeRows {
    look: Look,
    tree: Arc<Tree>,
    arranged: Arc<Arranged>,
    highlight: Option<Arc<Highlight>>,
    rows: Arc<Vec<Row>>,
    selected: NodeIndex,
}

fn tree(app: &App, loaded: &Loaded) -> Element<Msg> {
    let rows = TreeRows {
        look: app.look,
        tree: loaded.tree.clone(),
        arranged: loaded.arranged.clone(),
        highlight: loaded.highlight.clone(),
        rows: loaded.rows.clone(),
        selected: loaded.selected,
    };
    list(loaded.rows.len(), ROW, move |place| tree_row(&rows, rows.rows[place]))
        .key("tree")
        .width(Length::Fill(1.0))
        .expand(1.7)
        .height(0)
        .role(Role::List)
        .label("Folders and files")
}

fn tree_row(rows: &TreeRows, Row { node, depth, open }: Row) -> Element<Msg> {
    let TreeRows { look, tree, arranged, highlight, selected, .. } = rows;
    let theme = look.theme;
    let about = tree.node(node);
    let chosen = *selected == node;
    let lit = highlight.as_ref().is_none_or(|highlight| highlight.is_lit(node));
    let ink = |color: Color| if lit { color } else { color.with_alpha(FADED) };
    let total = arranged.total(tree, node);
    let above = tree.parent(node).map_or(total.bytes, |parent| arranged.size(tree, parent));
    let share = total.bytes as f32 / above.max(1) as f32;
    let name = tree.name(node);
    let holds = !arranged.in_order(tree, node).is_empty();
    let size = match about.counted_elsewhere() {
        true => "linked".to_owned(),
        false => words::size(total.bytes),
    };
    let steer = move |direction: Direction| match direction {
        Direction::Right if holds && !open => Some(Msg::Expand(node, true)),
        Direction::Left if open => Some(Msg::Expand(node, false)),
        _ => None,
    };
    let number = |words: String, width: f32| {
        text(words).font_size(12).color(ink(theme.muted)).width(width).shrink(0).text_align(TextAlign::End)
    };
    let spoken = format!("{name}, {size}");
    let line = row()
        .key(format!("row-{}", tree.path_from_root(node)))
        .padding(Insets { left: 10.0 + f32::from(depth.min(DEEPEST_INDENT)) * INDENT, right: 14.0, ..Insets::ZERO })
        .gap(0)
        .align(Align::Center)
        .background(if chosen { theme.accent.with_alpha(0.28) } else { theme.surface.with_alpha(0.0) })
        .hovered(|paint| Paint { background: Some(theme.accent.with_alpha(if chosen { 0.34 } else { 0.12 })), ..paint })
        .focused(|paint| theme.focused(paint))
        .on_press(Msg::Press(node))
        .on_focus(move |focused| focused.then_some(Msg::Pick(node)))
        .on_nav(steer)
        .on_context(move |at| Msg::Menu { node, at })
        .role(Role::ListItem)
        .label(spoken)
        .selected(chosen)
        .child(opener(look, node, holds, open))
        .child(
            if about.is_folder() { strong(name, 13.0) } else { text(name).font_size(13) }
                .color(ink(theme.text))
                .truncate_middle()
                .expand(1)
                .width(0),
        )
        .child(share_bar(look, share, lit))
        .child(number(size, SIZE_WIDTH))
        .child(number(if about.is_folder() { words::count(total.files) } else { String::new() }, FILES_WIDTH))
        .child(number(words::age(tree.changed[node as usize], tree.scanned_at), CHANGED_WIDTH));
    if about.is_folder() { line.expanded(open) } else { line }
}

fn opener(look: &Look, node: NodeIndex, holds: bool, open: bool) -> Element<Msg> {
    if !holds {
        return column().size(20, 20).shrink(0);
    }
    let theme = look.theme;
    let turn = if open { 0.0 } else { -std::f32::consts::FRAC_PI_2 };
    column()
        .size(20, 20)
        .shrink(0)
        .justify(Justify::Center)
        .align(Align::Center)
        .radius(4)
        .hovered(|paint| Paint { background: Some(theme.line), ..paint })
        .cursor(Cursor::Pointer)
        .on_press(Msg::Expand(node, !open))
        .focusable(false)
        .label(if open { "Close" } else { "Open" })
        .child(chevron(12.0, theme.muted).transform(Transform { rotate: turn, ..Transform::default() }).decorative())
}

fn share_bar(look: &Look, share: f32, lit: bool) -> Element<Msg> {
    let theme = look.theme;
    let color = if lit { theme.accent } else { theme.muted.with_alpha(0.4) };
    row()
        .size(BAR_WIDTH, 5)
        .shrink(0)
        .radius(2.5)
        .background(theme.line.with_alpha(0.6))
        .decorative()
        .child(row().size((share.clamp(0.0, 1.0) * BAR_WIDTH).max(1.0), 5).radius(2.5).background(color))
}

fn kinds(app: &App, loaded: &Loaded) -> Element<Msg> {
    let look = app.look;
    let whole = loaded.arranged.whole().bytes;
    let picked = app.query.kinds.clone();
    let rows = loaded.kinds.clone();
    column()
        .width(Length::Fill(1.0))
        .expand(1)
        .height(0)
        .child(
            row()
                .height(30)
                .shrink(0)
                .pad_xy(14, 0)
                .align(Align::Center)
                .justify(Justify::SpaceBetween)
                .child(text("Kinds of file").font_size(12).color(look.theme.text))
                .child(small(app, "Press to highlight")),
        )
        .child(
            list(rows.len(), ROW, move |place| {
                kind_row(&look, &rows[place], whole, picked.is_empty(), picked.contains(&rows[place].kind))
            })
            .key("kinds")
            .size(Length::Fill(1.0), 0)
            .expand(1)
            .role(Role::List)
            .label("Kinds of file"),
        )
}

fn kind_row(look: &Look, about: &KindRow, whole: u64, none_picked: bool, picked: bool) -> Element<Msg> {
    let theme = look.theme;
    let ink = |color: Color| if picked || none_picked { color } else { color.with_alpha(FADED) };
    let name = words::kind(&about.kind);
    let number = |words: String, width: f32| {
        text(words).font_size(12).color(ink(theme.muted)).width(width).shrink(0).text_align(TextAlign::End)
    };
    let spoken = format!("{name}, {}, {}", words::size(about.total.bytes), words::files(about.total.files));
    row()
        .key(format!("kind-{}", about.kind))
        .pad_xy(14, 0)
        .gap(8)
        .align(Align::Center)
        .background(if picked { theme.accent.with_alpha(0.28) } else { theme.surface.with_alpha(0.0) })
        .hovered(|paint| Paint { background: Some(theme.accent.with_alpha(if picked { 0.34 } else { 0.12 })), ..paint })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .on_press(Msg::LightKind(about.kind.clone()))
        .role(Role::Checkbox)
        .checked(picked)
        .label(spoken)
        .child(row().size(12, 12).shrink(0).radius(3).background(ink(look.hue(about.slot))))
        .child(text(name).font_size(13).color(ink(theme.text)).truncate().expand(1).width(0))
        .child(number(words::share(about.total.bytes, whole), 56.0))
        .child(number(words::size(about.total.bytes), SIZE_WIDTH))
        .child(number(words::count(about.total.files), FILES_WIDTH))
}
