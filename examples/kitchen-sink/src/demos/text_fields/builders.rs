use guipui::component::Cx;
use guipui::element::{Element, column, text};
use guipui_macros::component;
use guipui_widgets::controls::{field, form_row};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const LONGEST: usize = 12;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let name = cx.state("name", String::new);
    let code = cx.state("code", String::new);
    let secret = cx.state("secret", String::new);
    let greeted = cx.state("greeted", String::new);
    let (rename, recode, hide, greet) = (name.setter(), code.setter(), secret.setter(), greeted.setter());
    // The field only offers what it would become. Keep whatever you like: this is how limits and filters work.
    let digits = move |text: &str| recode.set(text.chars().filter(char::is_ascii_digit).take(6).collect());
    let unfinished = (1..6).contains(&code.get().len()).then_some("It has six digits");
    let short = move |text: &str| rename.set(text.chars().take(LONGEST).collect());
    let greeting = if greeted.get().is_empty() { "Nobody yet" } else { greeted.get() };
    column()
        .gap(10)
        .max_width(320)
        .child(
            field(&theme, name.get())
                .key("name")
                .label("Name")
                .placeholder("Your name, then Enter")
                .on_change(short)
                .on_submit(greet.set(format!("Hello, {}!", name.get()))),
        )
        .child(form_row(
            &theme,
            "Code",
            field(&theme, code.get()).verbatim().key("code").placeholder("Six digits").on_change(digits),
            unfinished,
        ))
        .child(
            field(&theme, secret.get())
                .key("secret")
                .label("Password")
                .placeholder("Password")
                .password()
                .on_change(move |text| hide.set(text.to_owned())),
        )
        .child(text(greeting).key("greeted").font_size(theme.text_size).color(theme.muted))
}
