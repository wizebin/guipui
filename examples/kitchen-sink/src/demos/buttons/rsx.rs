use guipui::component::Cx;
use guipui::element::Element;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button, icon_button};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use guipui_widgets::icons::{Icon, icon};
use guipui_widgets::progress::spinner;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let pressed = cx.state("pressed", || "nothing yet");
    let busy = cx.state("busy", || false);
    let (working, done) = (*busy.get(), busy.set(false));
    cx.effect("work", working, move |effects| {
        if working {
            effects.after(2, done);
        }
    });
    let save = button(&theme, if working { "Saving" } else { "Save" }, Tone::Primary).key("save");
    let save = if working { save.child(spinner(&theme, 16.0, "Working")) } else { save.on_press(busy.set(true)) };
    rsx! {
        <column gap=14>
            <wrap gap=10>
                {button(&theme, "Primary", Tone::Primary).key("primary").on_press(pressed.set("Primary"))}
                {button(&theme, "Plain", Tone::Plain).key("plain").on_press(pressed.set("Plain"))}
                {button(&theme, "Quiet", Tone::Quiet).key("quiet").on_press(pressed.set("Quiet"))}
                {button(&theme, "Danger", Tone::Danger).key("danger").on_press(pressed.set("Danger"))}
            </wrap>
            <wrap gap=10>
                {button(&theme, "With an icon", Tone::Plain)
                    .key("icon")
                    .on_press(pressed.set("With an icon"))
                    .child(icon(Icon::Right, 14.0, theme.muted))}
                <row
                    key="round"
                    size={(theme.control, theme.control)}
                    radius={theme.control * 0.5}
                    background={theme.accent}
                    on_press={pressed.set("the round one")}
                    label="Add"
                >
                    {icon(Icon::Plus, theme.control, theme.on_accent)}
                </row>
                {icon_button(&theme, "Remove", icon(Icon::Close, 14.0, theme.text)).key("bare").on_press(pressed.set("the bare one"))}
                {save}
            </wrap>
            <row align={Align::Center}>
                <text key="pressed" font_size={theme.text_size} color={theme.muted}>"You pressed "{pressed.get()}</text>
            </row>
        </column>
    }
}
