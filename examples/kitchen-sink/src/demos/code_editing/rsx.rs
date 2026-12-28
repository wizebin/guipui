use guipui::component::{Callback, Cx};
use guipui::element::{Element, column};
use guipui_macros::{component, rsx};
use guipui_widgets::code::{CodeEditorProps, Extras, code_editor};
use guipui_widgets::language::Language;
use guipui_widgets::theme::theme;

use crate::app::Msg;

const START: &str = r#"use std::collections::HashMap;

/// Change anything you like.
fn count(words: &str) -> HashMap<String, usize> {
    let mut counts = HashMap::new();
    for word in words.split_whitespace() {
        let word = word.to_lowercase();
        *counts.entry(word).or_insert(0) += 1;
    }
    counts
}

fn main() {
    let counts = count("the cat and the hat");
    assert_eq!(counts["the"], 2);
}
"#;
const KEYS: &str = "Tab and Shift+Tab move lines in and out, Ctrl or \u{2318} and / makes them comments, and with D \
                    selects the next match. Escape, then Tab, leaves.";

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let source = cx.state("source", || START.to_owned());
    let editor = code_editor(CodeEditorProps {
        name: "editor".into(),
        label: "Source".into(),
        source: source.get().as_str().into(),
        language: Language::rust(),
        size: 13.0,
        extras: Extras::default(),
        plugins: Vec::new(),
        on_change: Callback::Set(source.setter()),
        on_submit: None,
    });
    let frame = column().height(330).paint(theme.boxed(theme.background, theme.line)).clip();
    rsx! {
        <column gap=12>
            {frame.child(editor)}
            <text font_size={theme.text_size - 1.0} color={theme.muted}>{KEYS}</text>
        </column>
    }
}
