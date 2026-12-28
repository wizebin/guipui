use guipui::component::{Callback, Cx};
use guipui::element::{Element, wrap};
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::{Tint, theme};

use crate::app::Msg;
use guipui_widgets::toast::{Toast, toasts};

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
    let press = |key: &str, label: &str, words: &str, tint: Tint| {
        button(&theme, label, Tone::Plain).key(key).on_press(show(words, tint))
    };
    wrap()
        .gap(10)
        .child(press("save", "Save", "Your changes are saved", Tint::Good))
        .child(press("tell", "Tell me", "A new version is ready", Tint::Info))
        .child(press("wrong", "Go wrong", "The printer is out of paper", Tint::Bad))
        .child(toasts(showing.get(), 4.0, on_close))
}
