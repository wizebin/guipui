use guipui::component::Cx;
use guipui::element::Element;
use guipui::geometry::Point;
use guipui::style::{Align, Float, Justify};
use guipui_macros::{component, rsx};
use guipui_widgets::menu::{MenuItem, menu, popup};
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let asked = cx.state("asked", || None::<Point>);
    let said = cx.state("said", || "Right click in here");
    let (ask, close) = (asked.setter(), asked.set(None));
    let choices = asked.get().map(|at| {
        let choice = |label: &'static str, done: &'static str| MenuItem::new(label, (said.set(done), close.clone()));
        let items = vec![
            MenuItem::Heading("Note".to_owned()),
            choice("Copy", "Copied").key("copy"),
            choice("Duplicate", "Duplicated").key("duplicate"),
            MenuItem::Separator,
            choice("Delete", "Deleted").key("delete").danger(),
        ];
        popup(menu(&theme, items), Float::at(at), close.clone())
    });
    rsx! {
        <column
            key="paper"
            label="Paper"
            height=150
            justify={Justify::Center}
            align={Align::Center}
            paint={theme.boxed(theme.background, theme.line)}
            focused={|paint| theme.focused(paint)}
            focusable
            on_context={move |at| ask.set(Some(at))}
        >
            <text key="said" font_size=14 color={theme.muted}>{*said.get()}</text>
            {choices}
        </column>
    }
}
