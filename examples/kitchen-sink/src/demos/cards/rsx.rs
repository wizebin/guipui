use guipui::component::{Callback, Cx};
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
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
    let play = button(&theme, "Play", Tone::Primary).key("play").on_press(game.update(Game::play));
    let discard = button(&theme, "Discard", Tone::Danger).key("discard").on_press(game.update(Game::discard));
    let rank = button(&theme, "Sort by rank", Tone::Plain).key("rank").on_press(game.update(Game::sort_by_rank));
    let suit = button(&theme, "Sort by suit", Tone::Plain).key("suit").on_press(game.update(Game::sort_by_suit));
    rsx! {
        <column gap=12>
            <row align={Align::Center}>
                <text font_size={theme.text_size + 1.0} color={theme.text}>{said}</text>
                <spacer />
                <text font_size={theme.text_size + 1.0} color={theme.text}>{format!("Total {}", now.total)}</text>
            </row>
            <cards name="cards" game={now.clone()} on_move={on_move} />
            <wrap gap=8>
                {play}
                {discard}
                {rank}
                {suit}
            </wrap>
        </column>
    }
}
