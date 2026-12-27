use std::sync::Arc;

use guipui::component::Cx;
use guipui::element::{Element, text};
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::accordion::{AccordionProps, accordion};

const QUESTIONS: [(&str, &str); 3] = [
    ("Can I open more than one?", "Yes, with `many`. This one closes the last as it opens the next."),
    ("Does it work from the keyboard?", "Tab or the arrows reach each heading, and Enter opens it."),
    ("What goes inside?", "Any elements at all: there's a child for each title."),
];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let titles: Vec<Arc<str>> = QUESTIONS.map(|(question, _)| question.into()).to_vec();
    let answer = |(_, answer): (&str, &str)| text(answer).font_size(theme.text_size).color(theme.muted);
    accordion(AccordionProps {
        name: "questions",
        titles,
        opened: vec![0],
        children: QUESTIONS.map(answer).to_vec(),
        ..AccordionProps::default()
    })
}
