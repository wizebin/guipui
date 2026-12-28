use guipui::component::{Cx, Function, Setter};
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::icons::Icon;
use guipui_widgets::menu::MenuItem;
use guipui_widgets::menu_button::{MenuButtonProps, menu_button};
use guipui_widgets::theme::theme;

use crate::app::Msg;

fn items(said: &Setter<&'static str>, (): ()) -> Vec<MenuItem<Msg>> {
    vec![
        MenuItem::new("Rename", said.set("Renamed")),
        MenuItem::new("Duplicate", said.set("Duplicated")),
        MenuItem::Separator,
        MenuItem::new("Delete", said.set("Deleted")).danger(),
    ]
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let said = cx.state("said", || "Nothing chosen yet");
    let items = Function::with(said.setter(), items);
    let words = menu_button(MenuButtonProps::new("file", "File", items.clone()));
    let picture =
        menu_button(MenuButtonProps { icon: Some(Icon::More), ..MenuButtonProps::new("more", "More", items) });
    rsx! {
        <row gap=12 align={Align::Center}>
            {words}
            {picture}
            <text key="done" font_size={theme.text_size} color={theme.muted}>{*said.get()}</text>
        </row>
    }
}
