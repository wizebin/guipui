use guipui::component::Cx;
use guipui::element::Element;
use guipui::event::{Key, Shortcut};
use guipui::platform::is_apple;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::theme::theme;

use crate::app::Msg;

fn command(letter: char) -> Shortcut {
    Shortcut::main(Key::Character(letter))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let said = cx.state("said", || "Nothing pressed yet");
    let held = if is_apple() { "Cmd" } else { "Ctrl" };
    let line = |keys: String, does: &str| {
        rsx! {
            <row gap=12 align={Align::Center}>
                <row pad_xy=(8, 4) paint={theme.boxed(theme.background, theme.line)} width=130>
                    <text font_size=13 weight=600 color={theme.text}>{keys}</text>
                </row>
                <text font_size=14 color={theme.muted}>{does}</text>
            </row>
        }
    };
    rsx! {
        <column
            gap=8
            shortcut={(command('b'), said.set("Bold"))}
            shortcut={(command('b').shift(), said.set("Very bold"))}
            shortcut={(Key::Function(2), said.set("Rename"))}
        >
            {line(format!("{held} B"), "Bold")}
            {line(format!("{held} Shift B"), "Very bold")}
            {line("F2".to_owned(), "Rename")}
            <text key="said" font_size=18 weight=600 color={theme.accent}>{*said.get()}</text>
        </column>
    }
}
