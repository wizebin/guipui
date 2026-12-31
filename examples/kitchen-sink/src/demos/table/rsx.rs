use std::collections::BTreeMap;
use std::sync::Arc;

use guipui::component::{Callback, Cx, Function, Setter, focus_key};
use guipui::element::Element;
use guipui::style::Float;
use guipui::text::rich::TextStyle;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::field;
use guipui_widgets::menu::{MenuItem, menu, popup};
use guipui_widgets::reorder::Moved;
use guipui_widgets::table::{Cell, Cells, Column, Order, Selects, TableProps, table};
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;

const ROWS: usize = 100_000;
const NAMES: [&str; 6] = ["Fern", "Moss", "Reed", "Ivy", "Sage", "Clover"];
const LIKES: [&str; 3] = ["Shade", "Sun", "Water"];

#[derive(Clone, PartialEq)]
struct Garden {
    /// The plants in the order they're shown.
    plants: Arc<[usize]>,
    renamed: Arc<BTreeMap<usize, String>>,
    columns: Vec<Column>,
    sorted: Option<(Arc<str>, Order)>,
    editing: Option<Cell>,
}

impl Garden {
    fn planted() -> Garden {
        let columns = vec![
            Column::new("No.", 80.0).numeric(),
            Column::new("Plant", 170.0),
            Column::new("Likes", 110.0),
            Column::new("Height", 100.0).numeric(),
        ];
        let plants = (0..ROWS).collect();
        Garden { plants, renamed: Arc::default(), columns, sorted: None, editing: None }
    }

    fn cell(&self, row: usize, column: usize) -> String {
        let plant = self.plants[row];
        match &*self.columns[column].title {
            "No." => (plant + 1).to_string(),
            "Plant" => self.renamed.get(&plant).cloned().unwrap_or_else(|| NAMES[plant % 6].to_owned()),
            "Likes" => LIKES[plant * 7 % 3].to_owned(),
            _ => format!("{:.1}", height(plant) as f32 / 10.0),
        }
    }

    fn sort(&mut self, (column, order): (usize, Order)) {
        let title = self.columns[column].title.clone();
        let mut plants = self.plants.to_vec();
        match &*title {
            "No." => plants.sort_unstable(),
            "Plant" => plants.sort_by_key(|plant| self.renamed.get(plant).map_or(NAMES[plant % 6], String::as_str)),
            "Likes" => plants.sort_by_key(|plant| LIKES[plant * 7 % 3]),
            _ => plants.sort_by_key(|plant| height(*plant)),
        }
        if order == Order::Descending {
            plants.reverse();
        }
        (self.plants, self.sorted) = (plants.into(), Some((title, order)));
    }

    fn sorted_by(&self) -> Option<(usize, Order)> {
        let (title, order) = self.sorted.as_ref()?;
        Some((self.columns.iter().position(|column| column.title == *title)?, *order))
    }

    fn rename(&mut self, name: &str) {
        if let Some(Cell { row, .. }) = self.editing {
            Arc::make_mut(&mut self.renamed).insert(self.plants[row], name.to_owned());
        }
    }
}

/// The tallest stand out.
fn style((theme, garden): &(Theme, Garden), at: Cell) -> TextStyle {
    let tall = &*garden.columns[at.column].title == "Height" && height(garden.plants[at.row]) >= 900;
    if tall { TextStyle::new().bold().color(theme.accent) } else { TextStyle::new() }
}

fn height(plant: usize) -> usize {
    plant * 37 % 1000
}

/// A field in the cell that's being edited.
fn edited((theme, garden, change): &(Theme, Garden, Setter<Garden>), at: Cell) -> Option<Element<Msg>> {
    let change = *change;
    let back = focus_key(format!("plants-cell-{}-Plant", at.row));
    let done = (change.update(|garden| garden.editing = None), back);
    let typed = move |name: &str| {
        let name = name.to_owned();
        change.update(move |garden| garden.rename(&name))
    };
    let shown = (garden.editing == Some(at)).then(|| garden.cell(at.row, at.column))?;
    Some(field(theme, shown).key("name").fill().on_change(typed).on_submit(done.clone()).on_back(done))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let garden = cx.state("garden", Garden::planted);
    let said = cx.state("said", || "Press a cell, or right click one".to_owned());
    let asked = cx.state("asked", || None);
    let (close, change, now) = (asked.set(None), garden.setter(), garden.get().clone());
    let choices = asked.get().map(|(at, cell): (_, Cell)| {
        let told = said.set(format!("Watered row {}", cell.row + 1));
        let water = MenuItem::new("Water it", (told, close.clone())).key("water");
        popup(menu(&theme, vec![water]), Float::at(at), close)
    });
    let pick = Callback::with((said.setter(), now.clone()), |(said, garden), at: Cell| {
        said.set(garden.cell(at.row, at.column))
    });
    let edit = Callback::with((change, now.clone()), |(change, garden), at: Cell| {
        let named = &*garden.columns[at.column].title == "Plant";
        named.then(|| (change.update(move |garden| garden.editing = Some(at)), focus_key("name")))
    });
    let begin = Callback::with((change, now.clone()), |(change, garden), (at, typed): (Cell, String)| {
        let named = &*garden.columns[at.column].title == "Plant";
        let begun = change.update(move |garden| {
            garden.editing = Some(at);
            garden.rename(&typed);
        });
        named.then(|| (begun, focus_key("name")))
    });
    let plants = table(TableProps {
        cell_style: Some(Function::with((theme, now.clone()), style)),
        own_cell: Some(Function::with((theme, now.clone(), change), edited)),
        editing: now.editing,
        selects: Selects::Block,
        sorted: now.sorted_by(),
        pinned: 1,
        on_pick: pick,
        on_open: edit,
        on_type: begin,
        on_menu: Callback::with(asked.setter(), |asked: &Setter<_>, at| asked.set(Some(at))),
        on_sort: Callback::with(change, |change, by| change.update(move |garden| garden.sort(by))),
        on_move_column: Callback::with(change, |change, moved: Moved| {
            change.update(move |garden| moved.apply(&mut garden.columns))
        }),
        ..TableProps::new("plants", now.columns.clone(), ROWS, Cells::of(now.clone(), Garden::cell))
    });
    rsx! {
        <column gap=10>
            <column height=260>{plants}</column>
            <text key="said" font_size={theme.text_size} color={theme.muted}>{said.get()}</text>
            {choices}
        </column>
    }
}
