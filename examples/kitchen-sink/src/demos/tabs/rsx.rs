use guipui::component::Cx;
use guipui::element::Element;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{divider, switch, tabs};
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let tab = cx.state("tab", || 0usize);
    let quiet = cx.state("quiet", || false);
    let words = |words: &str| rsx! { <text font_size={theme.text_size} color={theme.text}>{words}</text> };
    let page = match *tab.get() {
        0 => words("Each tab is only built while it's showing."),
        1 => switch(&theme, *quiet.get(), "Do not disturb").key("quiet").on_press(quiet.toggle()),
        _ => words("State kept out here outlives the page that shows it."),
    };
    rsx! {
        <column>
            {tabs(&theme, &["General", "Alerts", "About"], *tab.get(), tab.setter())}
            {divider(&theme)}
            <row key="page" pad_xy=(12, 18)>{page}</row>
        </column>
    }
}
