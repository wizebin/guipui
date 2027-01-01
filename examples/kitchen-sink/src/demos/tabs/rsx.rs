use guipui::animation::Feel;
use guipui::component::Cx;
use guipui::element::Element;
use guipui::paint::Transform;
use guipui_macros::{component, rsx};
use guipui_widgets::changing::changing;
use guipui_widgets::controls::{divider, switch, tabs};
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let tab = cx.state("tab", || 0usize);
    let quiet = cx.state("quiet", || false);
    let words = |words: &str| rsx! { <text font_size={theme.text_size} color={theme.text}>{words}</text> };
    let page = |tab: &usize| {
        let inside = match tab {
            0 => words("Each tab is only built while it's showing."),
            1 => switch(&theme, *quiet.get(), "Do not disturb").key("quiet").on_press(quiet.toggle()),
            _ => words("State kept out here outlives the page that shows it."),
        };
        rsx! { <row pad_xy=(12, 18)>{inside}</row> }
    };
    let change = changing(cx, "page", *tab.get(), |tab| *tab, Feel::SMOOTH);
    let way = change.both().map_or(1.0, |(before, after)| if after > before { 1.0 } else { -1.0 });
    let look = move |away: f32| Transform::NONE.faded(1.0 - away.abs() * 2.0).moved((away * way * 40.0, 0.0));
    let leave = change.along().motion(move |along| look(-along));
    let arrive = change.along().motion(move |along| look(1.0 - along));
    rsx! {
        <column>
            {tabs(&theme, &["General", "Alerts", "About"], *tab.get(), tab.setter())}
            {divider(&theme)}
            <stack key="page">
                {change.before(page).map(|page| page.motion(leave))}
                {change.after(page).motion(arrive)}
            </stack>
        </column>
    }
}
