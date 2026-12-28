use std::sync::Arc;

use guipui::component::Cx;
use guipui::element::Element;
use guipui::geometry::Insets;
use guipui::paint::{Color, Corners};
use guipui::style::{Align, Justify, Length};
use guipui_macros::{component, rsx};

use crate::app::Msg;
use crate::kit::tab_bar::{TabBarProps, tab_bar};
use guipui_widgets::icons::Icon;

const RED: Color = Color::hex(0xff_0033);
const BEZEL: Color = Color::hex(0x17_1719);
const TABS: [(Icon, &str); 5] = [
    (Icon::Grid, "Home"),
    (Icon::List, "Tasks"),
    (Icon::Alert, "Alerts"),
    (Icon::Cards, "Library"),
    (Icon::Person, "Profile"),
];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let chosen = cx.state("chosen", || 2usize);
    let (_, title) = TABS[*chosen.get()];
    let tabs: Vec<(Icon, Arc<str>)> = TABS.map(|(icon, label)| (icon, label.into())).to_vec();
    let corners = Corners::bottom(46.0);
    rsx! {
        <row justify={Justify::Center}>
            <stack size={(398, 380)}>
                <column
                    margin={Insets::all(14.0)}
                    background={RED}
                    align={Align::Center}
                >
                    <column expand=1 justify={Justify::Center}>
                        <text key="title" font_size=30 weight=600 color={Color::WHITE}>{title}</text>
                    </column>
                    <tab_bar name="tabs" tabs={tabs} selected={*chosen.get()} width=370.0 on_select={chosen.setter()} />
                </column>
                <column size={(Length::Fill(1.0), Length::Fill(1.0))} border=(16, BEZEL) corners={corners} />
            </stack>
        </row>
    }
}
