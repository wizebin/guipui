use std::sync::Arc;

use guipui::component::{Cx, Function, Setter};
use guipui::element::{Element, strokes};
use guipui::geometry::{Point, Rect};
use guipui::paint::canvas::Path;
use guipui::paint::stroke::Stroke;
use guipui::style::{Align, Justify};
use guipui_macros::{component, rsx};
use guipui_widgets::plane::{PlaneProps, View, plane};
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;

const PEOPLE: usize = 2_000;
const ACROSS: usize = 50;
const WIDE: f32 = 130.0;
const TALL: f32 = 44.0;

/// Everyone but the first was told by who's before them or above them.
fn teller(person: usize) -> usize {
    let (row, column) = (person / ACROSS, person % ACROSS);
    let above = column == 0 || (row > 0 && person * 7 % 5 < 2);
    if above { person - ACROSS } else { person - 1 }
}

fn places() -> Arc<[Rect]> {
    let place = |person: usize| {
        let (row, column) = (person / ACROSS, person % ACROSS);
        let aside = Point::new((person * 37 % 50) as f32, (person * 53 % 60) as f32);
        Rect::new(column as f32 * 210.0 + aside.x, row as f32 * 130.0 + aside.y, WIDE, TALL)
    };
    (0..PEOPLE).map(place).collect()
}

fn wires((places, picked, theme): &(Arc<[Rect]>, Option<usize>, Theme), seen: Rect) -> Element<Msg> {
    strokes((1..PEOPLE).filter_map(|person| {
        let (from, to) = (places[teller(person)].center(), places[person].center());
        let reach = Rect::new(from.x, from.y, 0.0, 0.0).around(&Rect::new(to.x, to.y, 0.0, 0.0));
        let lit = *picked == Some(person) || *picked == Some(teller(person));
        let mut path = Path::new();
        path.move_to(from);
        match (to.x - from.x).abs() > (to.y - from.y).abs() {
            true => path.curve_to(Point::new(from.x + 80.0, from.y), Point::new(to.x - 80.0, to.y), to),
            false => path.curve_to(Point::new(from.x, from.y + 60.0), Point::new(to.x, to.y - 60.0), to),
        }
        let line = Stroke::new(&path, if lit { 4.0 } else { 2.0 }, if lit { theme.accent } else { theme.muted });
        reach.intersects(&seen).then_some(line)
    }))
}

fn person((picked, pick, theme): &(Option<usize>, Setter<Option<usize>>, Theme), person: usize) -> Element<Msg> {
    let theme = *theme;
    let edge = if *picked == Some(person) { theme.accent } else { theme.line };
    rsx! {
        <column
            align={Align::Center}
            justify={Justify::Center}
            paint={theme.boxed(theme.raised, edge)}
            focused={move |paint| theme.focused(paint)}
            on_press={pick.set(Some(person))}
        >
            <text font_size={theme.text_size} color={theme.text}>{format!("Person {}", person + 1)}</text>
        </column>
    }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let picked = cx.state("picked", || None::<usize>);
    let places = cx.memo("places", (), places);
    let rumour = PlaneProps {
        under: Some(Function::with((places.clone(), *picked.get(), theme), wires)),
        starts_at: Some(View { corner: Point::new(24.0, 24.0), zoom: 0.8 }),
        overview: true,
        ..PlaneProps::new("rumour", places, Function::with((*picked.get(), picked.setter(), theme), person))
    };
    rsx! {
        <column height=420 paint={theme.boxed(theme.surface, theme.line)} clip>{plane(rumour).label("Who told whom")}</column>
    }
}
