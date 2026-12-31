//! Headings over any number of rows, to read, select from, sort and edit.

use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use guipui::access::Role;
use guipui::component::{
    Action, Callback, Cx, Function, IntoAction, Setter, component, copy_with, focus_key, scroll_to_cell,
};
use guipui::element::{Element, column, grid, rich, row, text};
use guipui::event::{CellEvent, Direction, ItemOver, Key, PointerEvent, PointerPhase, Shortcut};
use guipui::geometry::{Axis, Insets, Point};
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Length, TextAlign};
use guipui::text::rich::{RichText, TextStyle};
use guipui::tracks::Tracks;
use guipui::ui::layout::Place;

use crate::icons::{Icon, icon};
use crate::reorder::Moved;
use crate::theme::{Theme, theme};
use crate::words::{Words, words};

const NARROWEST_COLUMN: f32 = 60.0;
const GRIP: f32 = 6.0;
const MARK: f32 = 2.0;
/// Between what a dragged heading is of and its place, which no name should have in it.
const BETWEEN: char = '\u{1f}';

/// Begin with `Column::new`.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// What it's known by wherever it's moved, which is its title unless two share one.
    pub key: Arc<str>,
    pub title: Arc<str>,
    /// Until it's dragged wider or narrower.
    pub width: f32,
    /// Puts what's in it at the end of its cell, with digits of even width.
    pub numeric: bool,
}

impl Column {
    pub fn new(title: impl Into<Arc<str>>, width: f32) -> Column {
        let title = title.into();
        Column { key: title.clone(), title, width, numeric: false }
    }

    /// Lines it up on the right, with digits all as wide as each other.
    pub fn numeric(self) -> Column {
        Column { numeric: true, ..self }
    }

    /// What it's known by, as columns move or two have one title. It's the title otherwise.
    pub fn key(self, key: impl Into<Arc<str>>) -> Column {
        Column { key: key.into(), ..self }
    }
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

    /// What a cell says.
    pub fn at(&self, row: usize, column: usize) -> String {
        self.0.call((row, column))
    }

    /// With tabs between the columns and each row on a line, as a spreadsheet takes it.
    pub fn written(&self, rows: RangeInclusive<usize>, columns: RangeInclusive<usize>) -> String {
        let line = |row| columns.clone().map(|column| self.at(row, column)).collect::<Vec<_>>().join("\t");
        rows.map(line).collect::<Vec<_>>().join("\n")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Ascending,
    Descending,
}

/// What can be selected.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Selects {
    Nothing,
    #[default]
    Cell,
    /// Any block of cells, by dragging or with Shift.
    Block,
    Row,
    /// Rows next to each other, by dragging or with Shift.
    Rows,
}

impl Selects {
    fn many(self) -> bool {
        matches!(self, Selects::Block | Selects::Rows)
    }

    fn whole_rows(self) -> bool {
        matches!(self, Selects::Row | Selects::Rows)
    }
}

/// Where a cell is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    pub row: usize,
    pub column: usize,
}

impl Cell {
    pub const fn new(row: usize, column: usize) -> Cell {
        Cell { row, column }
    }
}

/// Everything between two cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    /// Where it began, which stays as it's made bigger.
    pub from: Cell,
    /// Where it got to, which has the focus.
    pub to: Cell,
}

impl Selection {
    pub fn cell(row: usize, column: usize) -> Selection {
        let cell = Cell::new(row, column);
        Selection { from: cell, to: cell }
    }

    pub fn rows(&self) -> RangeInclusive<usize> {
        self.from.row.min(self.to.row)..=self.from.row.max(self.to.row)
    }

    pub fn columns(&self) -> RangeInclusive<usize> {
        self.from.column.min(self.to.column)..=self.from.column.max(self.to.column)
    }

    /// What's left of it where there are only so many rows and columns.
    fn within(self, rows: usize, columns: usize) -> Option<Selection> {
        let hold = |cell: Cell| Cell::new(cell.row.min(rows - 1), cell.column.min(columns - 1));
        let any = *self.rows().start() < rows && *self.columns().start() < columns;
        any.then(|| Selection { from: hold(self.from), to: hold(self.to) })
    }
}

/// What a cell shows instead of its words.
pub type OwnCell<M> = Function<Cell, Option<Element<M>>>;

/// Begin with `TableProps::new`, and change what should be different.
pub struct TableProps<M> {
    pub name: Arc<str>,
    pub columns: Vec<Column>,
    /// How many there are.
    pub rows: usize,
    /// What each says.
    pub cells: Cells,
    pub row_height: f32,
    /// How many of the first columns stay put as the rest scroll sideways.
    pub pinned: usize,
    /// What a row is known by, so that the focus and what the table remembers as selected go with it as rows are sorted or put
    /// in between. It's its place otherwise.
    pub row_key: Option<Function<usize, Arc<str>>>,
    /// How a cell's words look where that differs from the rest, as red for a loss.
    pub cell_style: Option<Function<Cell, TextStyle>>,
    /// Shown in a cell instead of its words, where it gives something: a picture, a button, words further in, or a field
    /// while it's edited. It has the whole of the cell.
    pub own_cell: Option<OwnCell<M>>,
    /// The cell that has a field in it, which then has the keys to itself. Give the cell the focus back as that ends, with
    /// `focus_key` and `cell_key`.
    pub editing: Option<Cell>,
    pub selects: Selects,
    /// What's selected, if the application says so, and otherwise the table remembers it.
    pub selected: Option<Option<Selection>>,
    /// What's selected, each time that changes.
    pub on_select: Callback<Selection, M>,
    /// A cell that's pressed, or chosen with Enter.
    pub on_pick: Callback<Cell, M>,
    /// A cell that's pressed twice, or F2 on it, as for editing it. Enter too, if there's no `on_pick`.
    pub on_open: Callback<Cell, M>,
    /// What's typed while a cell has the focus, as for editing it from there.
    pub on_type: Callback<(Cell, String), M>,
    /// A right click on a cell, and where a menu would go.
    pub on_menu: Callback<(Point, Cell), M>,
    /// The column with an arrow by its title.
    pub sorted: Option<(usize, Order)>,
    /// Makes headings buttons. Told which way to sort by one, which is the other way for the one it's sorted by already.
    pub on_sort: Callback<(usize, Order), M>,
    /// Lets headings be dragged, or moved with Alt and the arrows. `Moved::apply` on the columns does it.
    pub on_move_column: Callback<Moved, M>,
    /// A column that was dragged wider or narrower. The table remembers that itself, by the column's key, until the column is
    /// given another `width`.
    pub on_resize: Callback<(usize, f32), M>,
    /// A right click on a heading, as for hiding its column.
    pub on_heading_menu: Callback<(Point, usize), M>,
    /// The row the pointer has come to, and None as it leaves one.
    pub on_hover: Callback<Option<usize>, M>,
}

impl<M> TableProps<M> {
    pub fn new(name: impl Into<Arc<str>>, columns: Vec<Column>, rows: usize, cells: Cells) -> TableProps<M> {
        TableProps {
            name: name.into(),
            columns,
            rows,
            cells,
            row_height: 30.0,
            pinned: 0,
            row_key: None,
            cell_style: None,
            own_cell: None,
            editing: None,
            selects: Selects::default(),
            selected: None,
            on_select: Callback::Nothing,
            on_pick: Callback::Nothing,
            on_open: Callback::Nothing,
            on_type: Callback::Nothing,
            on_menu: Callback::Nothing,
            sorted: None,
            on_sort: Callback::Nothing,
            on_move_column: Callback::Nothing,
            on_resize: Callback::Nothing,
            on_heading_menu: Callback::Nothing,
            on_hover: Callback::Nothing,
        }
    }

    /// The key a cell has, for `focus_key` and for tests.
    pub fn cell_key(&self, cell: Cell) -> String {
        let row = self.row_key.as_ref().map_or_else(|| cell.row.to_string().into(), |key| key.call(cell.row));
        format!("{}-cell-{row}-{}", self.name, self.columns[cell.column].key)
    }
}

impl<M> Clone for TableProps<M> {
    fn clone(&self) -> TableProps<M> {
        TableProps {
            name: self.name.clone(),
            columns: self.columns.clone(),
            rows: self.rows,
            cells: self.cells.clone(),
            row_height: self.row_height,
            pinned: self.pinned,
            row_key: self.row_key.clone(),
            cell_style: self.cell_style.clone(),
            own_cell: self.own_cell.clone(),
            editing: self.editing,
            selects: self.selects,
            selected: self.selected,
            on_select: self.on_select.clone(),
            on_pick: self.on_pick.clone(),
            on_open: self.on_open.clone(),
            on_type: self.on_type.clone(),
            on_menu: self.on_menu.clone(),
            sorted: self.sorted,
            on_sort: self.on_sort.clone(),
            on_move_column: self.on_move_column.clone(),
            on_resize: self.on_resize.clone(),
            on_heading_menu: self.on_heading_menu.clone(),
            on_hover: self.on_hover.clone(),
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
            && self.pinned == other.pinned
            && self.row_key == other.row_key
            && self.cell_style == other.cell_style
            && self.own_cell == other.own_cell
            && self.editing == other.editing
            && self.selects == other.selects
            && self.selected == other.selected
            && self.on_select == other.on_select
            && self.on_pick == other.on_pick
            && self.on_open == other.on_open
            && self.on_type == other.on_type
            && self.on_menu == other.on_menu
            && self.sorted == other.sorted
            && self.on_sort == other.on_sort
            && self.on_move_column == other.on_move_column
            && self.on_resize == other.on_resize
            && self.on_heading_menu == other.on_heading_menu
            && self.on_hover == other.on_hover
    }
}

/// A line below, and the other sides as what's inside them.
fn ruled(color: Color, face: Color) -> Border {
    Border { width: 1.0, colors: Sides { top: face, left: face, right: face, bottom: color } }
}

#[derive(Clone, Copy, PartialEq)]
struct Dragging {
    column: usize,
    held: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Focused {
    Cell,
    Heading(usize),
}

/// Shared, so that what the application has overruled can be let go of while the table is made.
#[derive(Clone, Default)]
struct Widths(Arc<Mutex<Vec<Dragged>>>);

impl Widths {
    fn all(&self) -> MutexGuard<'_, Vec<Dragged>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A column that was dragged to a width.
#[derive(Clone, PartialEq)]
struct Dragged {
    column: Arc<str>,
    width: f32,
    /// What the application had given it.
    given: f32,
}

/// What the table itself remembers as selected.
#[derive(Clone, PartialEq)]
struct Chosen {
    selection: Selection,
    /// What its first and last rows are known by.
    rows: Option<[Arc<str>; 2]>,
}

impl Chosen {
    /// Where it is among the rows there are now. One that no longer has the same rows is only the last of them.
    fn found<M>(&self, props: &TableProps<M>) -> Option<Selection> {
        let (Some([from, to]), Some(key)) = (&self.rows, &props.row_key) else { return Some(self.selection) };
        let Selection { from: began, to: got } = self.selection;
        let find = |wanted: &Arc<str>, was: usize| {
            let is_it = |row: &usize| *row < props.rows && key.call(*row) == *wanted;
            Some(was).filter(is_it).or_else(|| (0..props.rows).find(is_it))
        };
        let row = find(to, got.row)?;
        let to = Cell { row, ..got };
        let from = find(from, began.row).filter(|from| from.abs_diff(row) == began.row.abs_diff(got.row));
        let from = from.filter(|from| (*from < row) == (began.row < got.row));
        Some(Selection { from: from.map_or(to, |row| Cell { row, ..began }), to })
    }
}

/// Everything a table was made with, and what it knows by now.
struct Made<M> {
    props: TableProps<M>,
    theme: Theme,
    words: Arc<Words>,
    sizes: Vec<f32>,
    selection: Option<Selection>,
    lit: Option<usize>,
    held: Option<Dragging>,
    landing: Option<usize>,
    choose: Setter<Option<Chosen>>,
    warm: Setter<Option<usize>>,
    resize: Setter<Widths>,
    drag: Setter<Option<Dragging>>,
    land: Setter<Option<usize>>,
    focus: Setter<Option<Focused>>,
}

impl<M: Clone + Send + Sync + 'static> Made<M> {
    fn select(&self, selection: Selection) -> Action<M> {
        let told = match self.props.selects {
            Selects::Nothing => Action::Nothing,
            _ => self.props.on_select.call(selection),
        };
        let known = |key: &Function<usize, Arc<str>>| [selection.from, selection.to].map(|cell| key.call(cell.row));
        let rows = self.props.row_key.as_ref().map(known);
        (self.choose.set(Some(Chosen { selection, rows })), told).into_action()
    }

    /// Selects as far as there, from where it is or from where it began, and takes the focus and the view along.
    fn go(&self, to: Cell, extends: bool) -> Action<M> {
        let from = self.selection.filter(|_| extends && self.props.selects.many()).map_or(to, |held| held.from);
        let follow = (scroll_to_cell(&*self.props.name, to.row, to.column), focus_key(self.props.cell_key(to)));
        (self.select(Selection { from, to }), follow).into_action()
    }

    fn covers(&self, Cell { row, column }: Cell) -> bool {
        let selects = self.props.selects;
        self.selection.filter(|_| selects != Selects::Nothing).is_some_and(|selection| {
            selection.rows().contains(&row) && (selects.whole_rows() || selection.columns().contains(&column))
        })
    }

    fn follow(&self, event: &CellEvent) -> Option<Action<M>> {
        let many = self.props.selects.many();
        if event.phase == PointerPhase::Down && !event.inside {
            return None;
        }
        let to = Cell::new(event.row, event.column);
        if self.props.editing == Some(to) {
            return None;
        }
        match event.phase {
            PointerPhase::Down => {
                let held = self.selection.filter(|_| many && event.modifiers.shift);
                Some(self.select(Selection { from: held.map_or(to, |held| held.from), to }))
            }
            PointerPhase::Move => {
                let held = self.selection.filter(|_| many)?;
                Some(self.select(Selection { to, ..held }))
            }
            PointerPhase::Up => Some(focus_key(self.props.cell_key(to))),
        }
    }

    fn grip(&self, place: usize) -> Element<M> {
        let Column { key, width: given, .. } = self.props.columns[place].clone();
        let (resize, drag, width) = (self.resize, self.drag, self.sizes[place]);
        let held = self.held.filter(|held| held.column == place);
        let resized = self.props.on_resize.call((place, width));
        let follow = move |event: &PointerEvent| match (event.phase, held) {
            (PointerPhase::Down, _) => {
                Some((drag.set(Some(Dragging { column: place, held: event.local.x })), Action::Nothing))
            }
            (PointerPhase::Move, Some(Dragging { held, .. })) => {
                let moved = event.local.x - held;
                let key = key.clone();
                let wider = resize.update(move |widths| {
                    let mut widths = widths.all();
                    let known = widths.iter().find(|known| known.column == key);
                    let from = known.map_or(width, |known| known.width);
                    widths.retain(|known| known.column != key);
                    let width = (from + moved).max(NARROWEST_COLUMN.min(given));
                    widths.push(Dragged { column: key.clone(), width, given });
                });
                Some((wider, Action::Nothing))
            }
            (PointerPhase::Up, _) => Some((drag.set(None), resized.clone())),
            _ => None,
        };
        let lit = self.theme.accent;
        column()
            .key(format!("{}-grip-{place}", self.props.name))
            .width(GRIP)
            .height(Length::Fill(1.0))
            .hovered(|paint| Paint { background: Some(lit), ..paint })
            .cursor(Cursor::ResizeColumn)
            .on_pointer(follow)
            .decorative()
    }

    fn is_heading(&self, over: &ItemOver) -> bool {
        over.item.split_once(BETWEEN).is_some_and(|(name, _)| name == &*self.props.name)
    }

    /// What would come of dropping a heading on this one, and the one it would go before.
    fn landing(&self, over: &ItemOver, place: usize) -> Option<(Moved, usize)> {
        let (_, key) = over.item.split_once(BETWEEN).filter(|_| self.is_heading(over))?;
        let from = self.props.columns.iter().position(|column| *column.key == *key)?;
        let before = if over.along(Axis::Horizontal) < 0.5 { place } else { place + 1 };
        let to = if before > from { before - 1 } else { before };
        (to != from).then(|| (self.moved(from, to), before))
    }

    fn moved(&self, from: usize, to: usize) -> Moved {
        Moved { key: self.props.columns[from].key.clone(), from_list: self.props.name.clone(), from, to }
    }

    fn heading(self: &Arc<Self>, place: usize) -> Element<M> {
        let (theme, props) = (self.theme, &self.props);
        let Column { title, numeric, key, .. } = &props.columns[place];
        let order = props.sorted.filter(|(column, _)| *column == place).map(|(_, order)| order);
        let words = text(title.to_string()).font_size(theme.text_size - 1.0).color(theme.muted).truncate().expand(1);
        let (arrow, said) = match order {
            Some(Order::Ascending) => (Some(Icon::Ascending), Some(&self.words.ascending)),
            Some(Order::Descending) => (Some(Icon::Descending), Some(&self.words.descending)),
            None => (None, None),
        };
        let focus = self.focus;
        let heading = row()
            .key(format!("{}-heading-{place}", props.name))
            .align(Align::Center)
            .gap(4)
            .padding(Insets { left: 12.0, ..Insets::ZERO })
            .paint(Paint {
                background: Some(theme.raised),
                border: Some(ruled(theme.line, theme.raised)),
                ..Paint::default()
            })
            .role(Role::ColumnHeader)
            .label(&**title)
            .on_focus(move |has| focus.set(has.then_some(Focused::Heading(place))))
            .child(if *numeric { words.text_align(TextAlign::End) } else { words })
            .child(arrow.map(|arrow| icon(arrow, 14.0, theme.text)));
        let heading = match said {
            Some(said) => heading.description(&**said),
            None => heading,
        };
        let heading = if !props.on_sort.is_nothing() {
            let next = if order == Some(Order::Ascending) { Order::Descending } else { Order::Ascending };
            let lit = theme.raised.mix(theme.text, 0.06);
            heading
                .on_press(props.on_sort.call((place, next)))
                .cursor(Cursor::Pointer)
                .hovered(move |paint| Paint { background: Some(lit), ..paint })
                .focused(move |paint| theme.focused(paint))
        } else {
            heading
        };
        let heading = if !props.on_heading_menu.is_nothing() {
            let ask = props.on_heading_menu.clone();
            heading.on_context(move |at| ask.call((at, place)))
        } else {
            heading
        };
        let heading = if !props.on_move_column.is_nothing() {
            let (over, dropped, land) = (self.clone(), self.clone(), self.land);
            let last = place + 1 == props.columns.len();
            let mark = || row().absolute().width(MARK).height(Length::Fill(1.0)).background(theme.focus).decorative();
            heading
                .focusable(true)
                .focused(move |paint| theme.focused(paint))
                .drag_item(format!("{}{BETWEEN}{key}", props.name))
                .on_item_over(move |item: Option<&ItemOver>| {
                    let before = item.and_then(|item| over.landing(item, place)).map(|(_, before)| before);
                    item.is_none_or(|item| over.is_heading(item)).then(|| land.set(before))
                })
                .on_item_drop(move |item| {
                    let landed = dropped.landing(item, place);
                    let moved = landed.map(|(moved, _)| dropped.props.on_move_column.call(moved));
                    dropped.is_heading(item).then(|| moved.unwrap_or(Action::Heard))
                })
                .child((self.landing == Some(place)).then(mark))
                .child((last && self.landing == Some(place + 1)).then(|| mark().align_x(Align::End)))
        } else {
            heading
        };
        heading.child(self.grip(place))
    }

    fn square(self: &Arc<Self>, at: Cell) -> Element<M> {
        let (theme, props, Cell { row: place, column: across }) = (self.theme, &self.props, at);
        let (covered, whole) = (self.covers(at), props.selects.whole_rows());
        let shows_place = !whole && props.selects != Selects::Nothing;
        let here = shows_place && self.selection.is_some_and(|selection| selection.to == at);
        let lit = self.lit == Some(place);
        let in_row = shows_place && self.selection.is_some_and(|selection| selection.rows().contains(&place));
        let face = match (covered, in_row || lit) {
            (true, _) => theme.surface.mix(theme.accent, 0.22),
            (false, true) => theme.raised.mix(theme.text, 0.03),
            (false, false) => theme.surface,
        };
        let edge = here.then_some(Border { width: 1.0, colors: Sides::all(theme.accent) });
        // A border of four colors is cut across at its corners, which would break the line under a row between columns.
        let line =
            || row().absolute().align_y(Align::End).size(Length::Fill(1.0), 1).background(theme.line).decorative();
        let own = props.own_cell.as_ref().and_then(|own| own.call(at));
        let bare = own.is_some();
        let words = || {
            let said = props.cells.at(place, across);
            let shown = match &props.cell_style {
                Some(style) => rich(RichText::new().styled(said, style.call(at))),
                None => text(said),
            };
            let shown = shown.font_size(theme.text_size - 1.0).color(theme.text);
            let shown = shown.truncate().expand(1);
            if props.columns[across].numeric { shown.even_digits().text_align(TextAlign::End) } else { shown }
        };
        let (warm, focus, hovered) = (self.warm, self.focus, props.on_hover.clone());
        let square = row()
            .key(props.cell_key(at))
            .align(Align::Center)
            .paint(Paint { background: Some(face), border: edge, ..Paint::default() })
            .role(Role::Cell)
            .selected(covered)
            .on_hover(move |over| {
                let lit = warm.update(move |lit| {
                    if over {
                        *lit = Some(place);
                    } else if *lit == Some(place) {
                        *lit = None;
                    }
                });
                (lit, hovered.call(over.then_some(place)))
            })
            .child(own.unwrap_or_else(words))
            .child((!here).then(line));
        if props.editing == Some(at) {
            return square;
        }
        let (arrived, asked) = (self.clone(), self.clone());
        square
            .pad_xy(if bare { 0 } else { 12 }, 0)
            .focused(move |paint| theme.focused(paint))
            .focusable(true)
            .on_own_focus(move |has| {
                let moved = has && arrived.selection.is_none_or(|selection| selection.to != at);
                let chosen = moved.then(|| arrived.select(Selection::cell(place, across)));
                (focus.set(has.then_some(Focused::Cell)), chosen)
            })
            .when(!props.on_pick.is_nothing(), |cell| cell.on_press(props.on_pick.call(at)))
            .on_double_press(props.on_open.call(at))
            .when(!props.on_type.is_nothing(), |cell| {
                let typed = props.on_type.clone();
                cell.on_text(move |words| typed.call((at, words.to_owned())))
            })
            .when(!props.on_menu.is_nothing(), |cell| {
                cell.on_context(move |point| {
                    let outside = (!asked.covers(at)).then(|| asked.select(Selection::cell(place, across)));
                    (outside, asked.props.on_menu.call((point, at)))
                })
            })
    }

    /// Where a key goes from a cell.
    fn steps(&self, at: Cell, page: usize) -> [(Shortcut, Cell); 10] {
        let (Cell { row, column }, last) = (at, Cell::new(self.props.rows - 1, self.props.columns.len() - 1));
        let main = |key: Key| Shortcut::main(key);
        [
            (Shortcut::new(Key::Home), Cell { column: 0, ..at }),
            (Shortcut::new(Key::End), Cell { column: last.column, ..at }),
            (Shortcut::new(Key::PageUp), Cell::new(row.saturating_sub(page), column)),
            (Shortcut::new(Key::PageDown), Cell::new((row + page).min(last.row), column)),
            (main(Key::Up), Cell { row: 0, ..at }),
            (main(Key::Down), Cell { row: last.row, ..at }),
            (main(Key::Left), Cell { column: 0, ..at }),
            (main(Key::Right), Cell { column: last.column, ..at }),
            (main(Key::Home), Cell::new(0, 0)),
            (main(Key::End), last),
        ]
    }

    fn beside(&self, at: Cell, direction: Direction) -> Option<Cell> {
        let (row, column) = match direction {
            Direction::Up => (at.row.checked_sub(1)?, at.column),
            Direction::Down => (at.row + 1, at.column),
            Direction::Left => (at.row, at.column.checked_sub(1)?),
            Direction::Right => (at.row, at.column + 1),
        };
        (row < self.props.rows && column < self.props.columns.len()).then_some(Cell { row, column })
    }

    /// The keys that work while a cell has the focus.
    fn keyed(self: &Arc<Self>, table: Element<M>, page: usize) -> Element<M> {
        let props = &self.props;
        let Some(at) = self.selection.map(|selection| selection.to) else { return table };
        let mut table = table;
        for (shortcut, to) in self.steps(at, page) {
            table = table.shortcut(shortcut, self.go(to, false)).shortcut(shortcut.shift(), self.go(to, true));
        }
        let arrows = [
            (Key::Up, Direction::Up),
            (Key::Down, Direction::Down),
            (Key::Left, Direction::Left),
            (Key::Right, Direction::Right),
        ];
        for (key, direction) in arrows {
            let to = self.beside(at, direction).unwrap_or(at);
            table = table.shortcut(Shortcut::new(key).shift(), self.go(to, true));
        }
        if props.selects.many() {
            let (first, last) = (Cell::new(0, 0), Cell::new(props.rows - 1, props.columns.len() - 1));
            let all = self.select(Selection { from: last, to: first });
            table = table.shortcut(Shortcut::main(Key::Character('a')), (all, focus_key(props.cell_key(first))));
        }
        if props.selects != Selects::Nothing {
            let copied = self.clone();
            table = table.shortcut(Shortcut::main(Key::Character('c')), copy_with(move || copied.copied()));
        }
        if props.on_pick.is_nothing() && !props.on_open.is_nothing() {
            table = table.shortcut(Shortcut::new(Key::Enter), props.on_open.call(at));
        }
        table.shortcut(Shortcut::new(Key::Function(2)), props.on_open.call(at))
    }

    fn copied(&self) -> String {
        let Some(selection) = self.selection else { return String::new() };
        let columns = match self.props.selects.whole_rows() {
            true => 0..=self.props.columns.len() - 1,
            false => selection.columns(),
        };
        self.props.cells.written(selection.rows(), columns)
    }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &TableProps<M>) -> Element<M> {
    let theme = theme(cx);
    let words = words(cx);
    let widths = cx.state("widths", Widths::default);
    let dragging = cx.state("dragging", || None::<Dragging>);
    let chosen = cx.state("chosen", || None::<Chosen>);
    let hot = cx.state("hot", || None::<usize>);
    let landing = cx.state("landing", || None::<usize>);
    let focused = cx.state("focused", || None::<Focused>);
    let place = cx.memo("place", (), Place::default);
    let overruled =
        |known: &Dragged| props.columns.iter().any(|column| column.key == known.column && column.width != known.given);
    widths.get().all().retain(|known| !overruled(known));
    let dragged = |key: &str| widths.get().all().iter().find(|known| *known.column == *key).map(|known| known.width);
    let sizes: Vec<f32> = props.columns.iter().map(|column| dragged(&column.key).unwrap_or(column.width)).collect();
    let tracks = Tracks::sized(sizes.iter().copied());
    let remembered = cx.memo("found", (chosen.get().clone(), props.row_key.clone(), props.rows), || {
        chosen.get().as_ref().and_then(|chosen| chosen.found(props))
    });
    let selection = props.selected.unwrap_or(remembered);
    let made = Arc::new(Made {
        props: props.clone(),
        theme,
        words,
        sizes,
        selection: selection.and_then(|selection| selection.within(props.rows, props.columns.len())),
        lit: *hot.get(),
        held: *dragging.get(),
        landing: *landing.get(),
        choose: chosen.setter(),
        warm: hot.setter(),
        resize: widths.setter(),
        drag: dragging.setter(),
        land: landing.setter(),
        focus: focused.setter(),
    });

    let (build, follow, steer) = (made.clone(), made.clone(), made.clone());
    let square = move |row_place: usize, across: usize| match row_place.checked_sub(1) {
        Some(row) => build.square(Cell::new(row, across)),
        None => build.heading(across),
    };
    let on_cell = *focused.get() == Some(Focused::Cell) && props.editing.is_none();
    let outline = Border { width: 1.0, colors: Sides::all(theme.line) };
    let table = grid(Tracks::uniform(props.rows + 1, props.row_height), tracks, square)
        .key(&*props.name)
        .headings(1)
        .pin(1, props.pinned)
        .expand(1)
        .role(Role::Grid)
        .paint(Paint { border: Some(outline), radius: theme.radius, ..Paint::default() })
        .place_in(&place)
        .on_cells(move |event| follow.follow(event))
        .on_nav(move |direction| {
            let at = steer.selection.filter(|_| on_cell)?.to;
            steer.beside(at, direction).map(|to| steer.go(to, false))
        });
    match *focused.get() {
        Some(Focused::Cell) if on_cell => {
            let seen = (place.get().height / props.row_height).floor() as usize;
            made.keyed(table, seen.saturating_sub(2).max(1))
        }
        Some(Focused::Heading(from)) if !props.on_move_column.is_nothing() => {
            let step = |to: Option<usize>| {
                let to = to.filter(|to| *to < props.columns.len());
                to.map(|to| {
                    (props.on_move_column.call(made.moved(from, to)), focus_key(format!("{}-heading-{to}", props.name)))
                })
            };
            table
                .shortcut(Shortcut::new(Key::Left).alt(), step(from.checked_sub(1)))
                .shortcut(Shortcut::new(Key::Right).alt(), step(Some(from + 1)))
        }
        _ => table,
    }
}

/// Any number of rows and columns, of which only those near the view are made. Headings stay put, and can be dragged
/// wider. The arrows, Page Up and Down, Home and End go from cell to cell, with Shift to select more, and copying takes
/// what's selected.
pub fn table<M: Clone + Send + Sync + 'static>(props: TableProps<M>) -> Element<M> {
    component(render::<M>, props)
}
