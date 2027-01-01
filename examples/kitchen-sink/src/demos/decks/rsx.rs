use guipui::animation::Feel;
use guipui::component::Cx;
use guipui::element::Element;
use guipui::event::Key;
use guipui_macros::{component, rsx};
use guipui_widgets::changing::changing;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::deck::{At, PAGES, arriving, sheet};

const SLOW: Feel = Feel { stiffness: 90.0, damping: 19.0 };

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let at = cx.state("at", At::default);
    let now = *at.get();
    let change = changing(cx, "page", now, |at| at.page, SLOW);
    let page = |at: &At| sheet(at, &theme);
    let arrives = match change.both() {
        Some((before, after)) => arriving(change.after(page), before, after, change.along()),
        None => change.after(page),
    };
    let dots: Vec<_> = (0..PAGES)
        .map(|page| {
            let tone = if page == now.page { Tone::Primary } else { Tone::Quiet };
            button(&theme, (page + 1).to_string(), tone).key(format!("to-{page}")).on_press(at.set(At::page(page)))
        })
        .collect();
    rsx! {
        <column gap=12 shortcut=(Key::Right, at.set(now.next())) shortcut=(Key::Left, at.set(now.back()))>
            <stack key="deck" height=300 radius={theme.radius} border=(1, theme.line) clip>
                {change.before(page)}
                {arrives}
            </stack>
            <row gap=6>
                {button(&theme, "Back", Tone::Plain).key("back").on_press(at.set(now.back()))}
                {dots}
                {button(&theme, "Next", Tone::Plain).key("next").on_press(at.set(now.next()))}
            </row>
        </column>
    }
}
