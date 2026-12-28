use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Cx, Setter};
use guipui::element::Element;
use guipui::event::ItemOver;
use guipui::geometry::Axis;
use guipui::platform::Cursor;
use guipui::style::Length;
use guipui_macros::{component, rsx};
use guipui_widgets::badge::badge;
use guipui_widgets::controls::panel;
use guipui_widgets::theme::{Theme, Tint, theme};

use crate::app::Msg;

const COLUMNS: [&str; 3] = ["To do", "Doing", "Done"];

type Board = Vec<Vec<Arc<str>>>;
/// A column, and the card that something would go before.
type Place = (usize, usize);

fn chores() -> Board {
    let column = |cards: &[&str]| cards.iter().map(|card| Arc::from(*card)).collect();
    vec![column(&["Plant the beans", "Oil the gate", "Count the bees"]), column(&["Paint the shed"]), Vec::new()]
}

/// Gone from where it was, and before the card that was at `to`.
fn move_card(board: &mut Board, card: &str, (column, place): Place) {
    let from = board.iter().enumerate().find_map(|(at, cards)| Some((at, cards.iter().position(|it| &**it == card)?)));
    let Some((was, at)) = from else { return };
    let card = board[was].remove(at);
    let place = if was == column && at < place { place - 1 } else { place };
    let place = place.min(board[column].len());
    board[column].insert(place, card);
}

fn beside(over: &ItemOver, (column, place): Place) -> Place {
    (column, if over.along(Axis::Vertical) < 0.5 { place } else { place + 1 })
}

fn card(
    theme: &Theme,
    words: &Arc<str>,
    place: Place,
    board: Setter<Board>,
    landing: Setter<Option<Place>>,
) -> Element<Msg> {
    let theme = *theme;
    rsx! {
        <row
            key={words.to_string()}
            pad=10
            paint={theme.boxed(theme.raised, theme.line)}
            cursor={Cursor::Grab}
            role={Role::ListItem}
            drag_item={words.clone()}
            on_item_over={move |over: Option<&ItemOver>| landing.set(over.map(|over| beside(over, place)))}
            on_item_drop={move |over: &ItemOver| {
                let (item, to) = (over.item.clone(), beside(over, place));
                board.update(move |board| move_card(board, &item, to))
            }}
        >
            <text font_size={theme.text_size} color={theme.text}>{&**words}</text>
        </row>
    }
}

fn gap(theme: &Theme, landing: Option<Place>, place: Place) -> Element<Msg> {
    let lit = landing == Some(place);
    rsx! { <row height=4 radius=2 background={theme.focus.with_alpha(if lit { 1.0 } else { 0.0 })} /> }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let board = cx.state("board", chores);
    let landing = cx.state("landing", || None::<Place>);
    let (set, land, over) = (board.setter(), landing.setter(), *landing.get());
    let columns = board.get().iter().zip(COLUMNS).enumerate().map(|(at, (cards, title))| {
        let end = cards.len();
        let shown = cards
            .iter()
            .enumerate()
            .flat_map(|(place, words)| [gap(&theme, over, (at, place)), card(&theme, words, (at, place), set, land)]);
        let inside = rsx! {
            <>
                <row gap=8>
                    <text font_size={theme.text_size} weight=600 color={theme.muted}>{title}</text>
                    {badge(&theme, end.to_string(), Tint::Neutral)}
                </row>
                {shown.collect::<Vec<_>>()}
                {gap(&theme, over, (at, end))}
            </>
        };
        panel(&theme)
            .key(title)
            .pad(10)
            .gap(4)
            .expand(1)
            .width(Length::Fill(1.0))
            .min_height(240)
            .role(Role::List)
            .label(title)
            .on_item_over(move |over: Option<&ItemOver>| land.set(over.map(|_| (at, end))))
            .on_item_drop(move |over: &ItemOver| {
                let item = over.item.clone();
                set.update(move |board| move_card(board, &item, (at, end)))
            })
            .children(inside)
    });
    rsx! { <row gap=12>{columns.collect::<Vec<_>>()}</row> }
}
