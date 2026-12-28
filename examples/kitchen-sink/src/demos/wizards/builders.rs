use std::sync::Arc;

use guipui::component::{Callback, Cx};
use guipui::element::{Element, text};
use guipui_macros::component;
use guipui_widgets::controls::{checkbox, field};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::wizard::{WizardProps, wizard};
use guipui_widgets::choice::radio;

const PLANS: [&str; 3] = ["Just me", "A few of us", "A whole company"];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let step = cx.state("step", || 0usize);
    let name = cx.state("name", String::new);
    let plan = cx.state("plan", || None::<usize>);
    let agreed = cx.state("agreed", || false);
    let done = cx.state("done", || false);
    let (rename, finish) = (name.setter(), done.setter());
    let ready = match *step.get() {
        0 => !name.get().trim().is_empty(),
        1 => plan.get().is_some(),
        _ => *agreed.get() && !*done.get(),
    };
    let words = |words: String| text(words).font_size(theme.text_size).color(theme.text);
    let body: Vec<Element<Msg>> = match *step.get() {
        0 => vec![
            words("What should we call your workspace?".to_owned()),
            field(&theme, name.get())
                .key("workspace")
                .label("Workspace name")
                .placeholder("Fern Hollow Bakery")
                .on_change(move |text| rename.set(text.to_owned())),
        ],
        1 => PLANS
            .iter()
            .enumerate()
            .map(|(place, label)| {
                let chosen = *plan.get() == Some(place);
                radio(&theme, chosen, *label).key(format!("plan-{place}")).on_press(plan.set(Some(place)))
            })
            .collect(),
        _ => [
            Some(words(format!("{} is ready to be made.", name.get().trim()))),
            Some(checkbox(&theme, *agreed.get(), "I'll be kind to it").key("agree").on_press(agreed.toggle())),
            done.get().then(|| words("All done!".to_owned())),
        ]
        .into_iter()
        .flatten()
        .collect(),
    };
    wizard(WizardProps {
        name: "setup",
        titles: ["Name", "Size", "Agree"].map(Arc::from).to_vec(),
        step: *step.get(),
        ready,
        finish: "Create".into(),
        on_step: step.setter().into(),
        on_finish: Callback::new(move |()| finish.set(true)),
        children: body,
    })
}
