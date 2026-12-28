use guipui::component::{Callback, Cx, Setter};
use guipui::element::Element;
use guipui::style::Float;
use guipui_macros::{component, rsx};
use guipui_widgets::menu::{MenuItem, menu, popup};
use guipui_widgets::table::{Cells, Column, TableProps, table};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const ROWS: usize = 100_000;
const NAMES: [&str; 6] = ["Fern", "Moss", "Reed", "Ivy", "Sage", "Clover"];

fn cell(row: usize, column: usize) -> String {
    match column {
        0 => (row + 1).to_string(),
        1 => format!("{} {}", NAMES[row % 6], row / 6 + 1),
        2 => ["Shade", "Sun", "Water"][row * 7 % 3].to_owned(),
        _ => format!("{:.1}", (row * 37 % 1000) as f32 / 10.0),
    }
}

fn column(title: &str, width: f32, numeric: bool) -> Column {
    Column { title: title.into(), width, numeric }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let said = cx.state("said", || "Press a cell, or right click one".to_owned());
    let asked = cx.state("asked", || None);
    let close = asked.set(None);
    let pick = Callback::with(said.setter(), |said: &Setter<String>, (row, column)| said.set(cell(row, column)));
    let open = Callback::with(asked.setter(), |asked: &Setter<_>, at| asked.set(Some(at)));
    let columns = vec![
        column("No.", 80.0, true),
        column("Plant", 170.0, false),
        column("Likes", 110.0, false),
        column("Height", 100.0, true),
    ];
    let choices = asked.get().map(|(at, row, _)| {
        let told = said.set(format!("Watered row {}", row + 1));
        let water = MenuItem::new("Water it", (told, close.clone())).key("water");
        popup(menu(&theme, vec![water]), Float::at(at), close)
    });
    rsx! {
        <column gap=10>
            <column height=260>
                {table(TableProps {
                    name: "plants".into(),
                    columns,
                    rows: ROWS,
                    cells: Cells::new(cell),
                    row_height: 30.0,
                    on_pick: pick,
                    on_menu: open,
                })}
            </column>
            <text key="said" font_size={theme.text_size} color={theme.muted}>{said.get()}</text>
            {choices}
        </column>
    }
}
