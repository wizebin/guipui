use guipui::component::{Callback, Cx};
use guipui::element::Element;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::look::Tint;
use crate::kit::toast::{Toast, ToastsProps, toasts};

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let showing = cx.state("showing", Vec::<Toast>::new);
    let next = cx.state("next", || 1u64);
    let (list, id) = (showing.setter(), *next.get());
    let show = |words: &str, tint: Tint| {
        let toast = Toast { id, words: words.into(), tint };
        (next.set(id + 1), list.update(move |showing| showing.push(toast.clone())))
    };
    let on_close = Callback::new(move |gone: u64| list.update(move |showing| showing.retain(|toast| toast.id != gone)));
    rsx! {
        <wrap gap=10>
            {button(&theme, "Save", Tone::Plain).key("save").on_press(show("Your changes are saved", Tint::Good))}
            {button(&theme, "Tell me", Tone::Plain).key("tell").on_press(show("A new version is ready", Tint::Info))}
            {button(&theme, "Go wrong", Tone::Plain).key("wrong").on_press(show("The printer is out of paper", Tint::Bad))}
            <toasts showing={showing.get().clone()} on_close={on_close} />
        </wrap>
    }
}
