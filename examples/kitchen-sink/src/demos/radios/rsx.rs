use guipui::component::Cx;
use guipui::element::Element;
use guipui_macros::{component, rsx};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::choice::{radio, segmented};

const SPEEDS: [&str; 3] = ["Standard, 5 days", "Express, 2 days", "Overnight"];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let speed = cx.state("speed", || 0usize);
    let span = cx.state("span", || 1usize);
    let speeds = SPEEDS.iter().enumerate().map(|(place, label)| {
        radio(&theme, *speed.get() == place, *label).key(format!("speed-{place}")).on_press(speed.set(place))
    });
    rsx! {
        <column gap=18>
            <column gap=4>{speeds.collect::<Vec<_>>()}</column>
            <row>{segmented(&theme, "span", &["Day", "Week", "Month"], *span.get(), span.setter().into())}</row>
        </column>
    }
}
