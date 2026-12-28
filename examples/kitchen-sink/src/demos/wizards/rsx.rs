use std::sync::Arc;

use guipui::component::{Callback, Cx};
use guipui::element::Element;
use guipui_macros::{component, rsx};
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
    let titles: Vec<Arc<str>> = ["Name", "Size", "Agree"].map(Arc::from).to_vec();
    let ready = match *step.get() {
        0 => !name.get().trim().is_empty(),
        1 => plan.get().is_some(),
        _ => *agreed.get() && !*done.get(),
    };
    let words = |words: String| rsx! { <text font_size={theme.text_size} color={theme.text}>{words}</text> };
    let body: Vec<Element<Msg>> = match *step.get() {
        0 => rsx! {
            <>
                {words("What should we call your workspace?".to_owned())}
                {field(&theme, name.get())
                    .key("workspace")
                    .label("Workspace name")
                    .placeholder("Fern Hollow Bakery")
                    .on_change(move |text| rename.set(text.to_owned()))}
            </>
        },
        1 => PLANS
            .iter()
            .enumerate()
            .map(|(place, label)| {
                let chosen = *plan.get() == Some(place);
                radio(&theme, chosen, *label).key(format!("plan-{place}")).on_press(plan.set(Some(place)))
            })
            .collect(),
        _ => rsx! {
            <>
                {words(format!("{} is ready to be made.", name.get().trim()))}
                {checkbox(&theme, *agreed.get(), "I'll be kind to it").key("agree").on_press(agreed.toggle())}
                {done.get().then(|| words("All done!".to_owned()))}
            </>
        },
    };
    rsx! {
        <wizard
            name="setup"
            titles={titles}
            step={*step.get()}
            ready={ready}
            finish="Create"
            on_step={step.setter()}
            on_finish={Callback::new(move |()| finish.set(true))}
        >
            {body}
        </wizard>
    }
}
