use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, row, spacer, text, wrap};
use guipui::style::Align;
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::cards::{CardsProps, Game, Move, Scored, cards, game};

fn worth(scored: Scored) -> String {
    let Scored { name, chips, times } = scored;
    format!("{name}: {chips} x {times} = {}", chips * times)
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let game = game(cx);
    let step = game.setter();
    let on_move = Callback::new(move |made: Move| step.update(move |game| game.make(made)));
    let now = game.get();
    let said = match (now.playing(), now.played, now.chosen()) {
        (true, Some(played), _) => worth(played),
        (_, _, Some(chosen)) => worth(chosen),
        _ => "Pick up to five cards".to_owned(),
    };
    let words = |words: String| text(words).font_size(theme.text_size + 1.0).color(theme.text);
    let buttons = wrap()
        .gap(8)
        .child(button(&theme, "Play", Tone::Primary).key("play").on_press(game.update(Game::play)))
        .child(button(&theme, "Discard", Tone::Danger).key("discard").on_press(game.update(Game::discard)))
        .child(button(&theme, "Sort by rank", Tone::Plain).key("rank").on_press(game.update(Game::sort_by_rank)))
        .child(button(&theme, "Sort by suit", Tone::Plain).key("suit").on_press(game.update(Game::sort_by_suit)));
    column()
        .gap(12)
        .child(
            row().align(Align::Center).child(words(said)).child(spacer()).child(words(format!("Total {}", now.total))),
        )
        .child(cards(CardsProps { name: "cards", game: now.clone(), on_move }))
        .child(buttons)
}
