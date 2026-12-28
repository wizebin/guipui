//! Headings over any number of rows.

use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, Function, Setter, component};
use guipui::element::{Element, column, grid, row, text};
use guipui::event::{PointerEvent, PointerPhase};
use guipui::geometry::{Insets, Point};
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Length, TextAlign};
use guipui::tracks::Tracks;

use crate::theme::{Theme, theme};

const NARROWEST_COLUMN: f32 = 60.0;
const GRIP: f32 = 6.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub title: Arc<str>,
    pub width: f32,
    pub numeric: bool,
}

/// What's in each cell, by row and column. It's asked only for those near the view.
#[derive(Clone, PartialEq)]
pub struct Cells(Function<(usize, usize), String>);

impl Cells {
    pub fn new(value: impl Fn(usize, usize) -> String + Send + Sync + 'static) -> Cells {
        Cells(Function::new(move |(row, column)| value(row, column)))
    }

    /// `value` captures nothing, and is given what the cells come from each time, so a table is only made again when
    /// that changes.
    pub fn of<Source, Value>(source: Source, value: Value) -> Cells
    where
        Source: PartialEq + Send + Sync + 'static,
        Value: Fn(&Source, usize, usize) -> String + Send + Sync + 'static,
    {
        Cells(Function::with(source, move |source: &Source, (row, column)| value(source, row, column)))
    }

    fn at(&self, row: usize, column: usize) -> String {
        self.0.call((row, column))
    }
}

pub struct TableProps<M> {
    pub name: Arc<str>,
    pub columns: Vec<Column>,
    pub rows: usize,
    pub cells: Cells,
    pub row_height: f32,
    pub on_pick: Callback<(usize, usize), M>,
    pub on_menu: Callback<(Point, usize, usize), M>,
}

impl<M> Clone for TableProps<M> {
    fn clone(&self) -> TableProps<M> {
        TableProps {
            name: self.name.clone(),
            columns: self.columns.clone(),
            rows: self.rows,
            cells: self.cells.clone(),
            row_height: self.row_height,
            on_pick: self.on_pick.clone(),
            on_menu: self.on_menu.clone(),
        }
    }
}

impl<M> PartialEq for TableProps<M> {
    fn eq(&self, other: &TableProps<M>) -> bool {
        self.name == other.name
            && self.columns == other.columns
            && self.rows == other.rows
            && self.cells == other.cells
            && self.row_height == other.row_height
            && self.on_pick == other.on_pick
            && self.on_menu == other.on_menu
    }
}

fn ruled(color: Color, bottom: bool) -> Border {
    let clear = Color::TRANSPARENT;
    Border {
        width: 1.0,
        colors: Sides { top: clear, left: clear, right: clear, bottom: if bottom { color } else { clear } },
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Dragging {
    column: usize,
    held: f32,
}

fn grip<M: 'static>(
    theme: &Theme,
    key: String,
    (place, title, width): (usize, Arc<str>, f32),
    widths: Setter<Vec<(Arc<str>, f32)>>,
    drag: Setter<Option<Dragging>>,
    held: Option<Dragging>,
) -> Element<M> {
    let follow = move |event: &PointerEvent| match (event.phase, held) {
        (PointerPhase::Down, _) => Some(drag.set(Some(Dragging { column: place, held: event.local.x }))),
        (PointerPhase::Move, Some(Dragging { held, .. })) => {
            let moved = event.local.x - held;
            let title = title.clone();
            Some(widths.update(move |widths| {
                let known = widths.iter().position(|(known, _)| *known == title);
                let known = known.unwrap_or_else(|| {
                    widths.push((title.clone(), width));
                    widths.len() - 1
                });
                widths[known].1 = (widths[known].1 + moved).max(NARROWEST_COLUMN);
            }))
        }
        (PointerPhase::Up, _) => Some(drag.set(None)),
        _ => None,
    };
    let lit = theme.accent;
    column()
        .key(key)
        .width(GRIP)
        .height(Length::Fill(1.0))
        .hovered(|paint| Paint { background: Some(lit), ..paint })
        .cursor(Cursor::ResizeColumn)
        .on_pointer(follow)
        .decorative()
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &TableProps<M>) -> Element<M> {
    let theme = theme(cx);
    let TableProps { name, columns, rows, cells, row_height, on_pick, on_menu } = props.clone();
    let widths = cx.state("widths", Vec::<(Arc<str>, f32)>::new);
    let dragging = cx.state("dragging", || None::<Dragging>);
    let picked = cx.state("picked", || None::<(usize, usize)>);
    let hot = cx.state("hot", || None::<usize>);
    let (resize, drag, pick, warm) = (widths.setter(), dragging.setter(), picked.setter(), hot.setter());
    let (held, chosen, lit) = (*dragging.get(), *picked.get(), *hot.get());
    let dragged = |title: &str| widths.get().iter().find(|(known, _)| **known == *title).map(|(_, width)| *width);
    let sizes: Vec<f32> = columns.iter().map(|column| dragged(&column.title).unwrap_or(column.width)).collect();
    let tracks = Tracks::sized(sizes.iter().copied());
    let table = name.clone();
    let square = move |row_place: usize, across: usize| {
        let Some(data_row) = row_place.checked_sub(1) else {
            let edge = grip(
                &theme,
                format!("{name}-grip-{across}"),
                (across, columns[across].title.clone(), sizes[across]),
                resize,
                drag,
                held.filter(|held| held.column == across),
            );
            let title = text(columns[across].title.to_string()).font_size(theme.text_size - 1.0).color(theme.muted);
            return row()
                .key(format!("{name}-heading-{across}"))
                .align(Align::Center)
                .padding(Insets { left: 12.0, ..Insets::ZERO })
                .paint(Paint {
                    background: Some(theme.raised),
                    border: Some(ruled(theme.line, true)),
                    ..Paint::default()
                })
                .role(Role::ColumnHeader)
                .child(title.truncate().expand(1))
                .child(edge);
        };
        let here = chosen == Some((data_row, across));
        let face = match (chosen.is_some_and(|(row, _)| row == data_row), lit == Some(data_row)) {
            (true, _) => theme.accent.with_alpha(0.22),
            (false, true) => theme.raised,
            (false, false) => theme.surface,
        };
        let edge = if here { Border { width: 1.0, colors: Sides::all(theme.accent) } } else { ruled(theme.line, true) };
        let shown =
            text(cells.at(data_row, across)).font_size(theme.text_size - 1.0).color(theme.text).truncate().expand(1);
        let (picked_here, asked_here) = (on_pick.clone(), on_menu.clone());
        row()
            .key(format!("{name}-cell-{data_row}-{across}"))
            .pad_xy(12, 0)
            .align(Align::Center)
            .paint(Paint { background: Some(face), border: Some(edge), ..Paint::default() })
            .focused(|paint| theme.focused(paint))
            .focusable(true)
            .role(Role::Cell)
            .selected(here)
            .on_hover(move |over| over.then(|| warm.set(Some(data_row))))
            .on_press((pick.set(Some((data_row, across))), picked_here.call((data_row, across))))
            .on_context(move |at| (pick.set(Some((data_row, across))), asked_here.call((at, data_row, across))))
            .child(if columns[across].numeric { shown.text_align(TextAlign::End) } else { shown })
    };
    let outline = Border { width: 1.0, colors: Sides::all(theme.line) };
    grid(Tracks::uniform(rows + 1, row_height), tracks, square)
        .key(&*table)
        .pin(1, 0)
        .expand(1)
        .role(Role::Grid)
        .paint(Paint { border: Some(outline), radius: theme.radius, ..Paint::default() })
}

/// Any number of rows, with headings that stay put and can be dragged wider.
pub fn table<M: Clone + Send + Sync + 'static>(props: TableProps<M>) -> Element<M> {
    component(render::<M>, props)
}
