use guipui::component::Cx;
use guipui::element::{Element, row};
use guipui::style::Justify;
use guipui_macros::component;
use guipui_widgets::controls::{Tone, button, field};
use guipui_widgets::dialog::dialog;
use guipui_widgets::theme::theme;

use crate::app::Msg;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let name = cx.state("name", || "Untitled".to_owned());
    let draft = cx.state("draft", || None::<String>);
    let (write, close) = (draft.setter(), draft.set(None));
    let renaming = draft.get().clone().map(|text| {
        let save = (name.set(text.clone()), close.clone());
        let entry = field(&theme, text)
            .key("draft")
            .label("New name")
            .autofocus()
            .on_change(move |text| write.set(Some(text.to_owned())))
            .on_submit(save.clone());
        let buttons = row()
            .gap(8)
            .justify(Justify::End)
            .child(button(&theme, "Cancel", Tone::Plain).key("cancel").on_press(close.clone()))
            .child(button(&theme, "Rename", Tone::Primary).key("rename").on_press(save));
        dialog(&theme, "Rename this drawing", vec![entry, buttons], close.clone())
    });
    let open = button(&theme, format!("Rename {}", name.get()), Tone::Plain).key("open");
    row().child(open.on_press(draft.set(Some(name.get().clone())))).child(renaming)
}
