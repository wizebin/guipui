use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, tiles};
use guipui::event::{Key, Shortcut};
use guipui::paint::Color;
use guipui::text::plugin::{Edits, Mark, Plugin, Writing};
use guipui_macros::{component, rsx};
use guipui_widgets::code::{CodeEditorProps, Extras, code_editor};
use guipui_widgets::controls::switch;
use guipui_widgets::language::Language;
use guipui_widgets::theme::theme;

use crate::app::Msg;

const START: &str = "// TODO: put these in order\nconst FRUIT: [&str; 4] = [\n    \"pear\",\n    \"apple\",\n    \"fig\",\n    \"plum\",\n];\n";
const ABOUT: &str = "Select a word to mark the others like it. Select a few lines and press F5 to sort them.";
const NAMES: [&str; 5] = ["Line numbers", "Matches", "Brackets", "Close pairs", "TODO and F5"];

fn sorted(writing: &Writing) -> Edits {
    let bytes = writing.selected_lines();
    let mut lines: Vec<&str> = writing.text[bytes.clone()].lines().collect();
    lines.sort_unstable();
    Edits::replace(bytes, lines.join("\n"))
}

fn chores(color: Color) -> Plugin {
    Plugin::new("chores")
        .marks(move |writing| {
            let found = writing.text.match_indices("TODO");
            found.map(|(at, word)| Mark { bytes: at..at + word.len(), color }).collect()
        })
        .command("chores.sort_lines", "Sort lines", Shortcut::new(Key::Function(5)), sorted)
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let source = cx.state("source", || START.to_owned());
    let on = cx.state("on", || [true; 5]);
    let turn = on.setter();
    let [numbers, matches, brackets, close_pairs, own] = *on.get();
    let chores = cx.memo("chores", theme, || chores(theme.danger.with_alpha(0.45)));
    let editor = code_editor(CodeEditorProps {
        name: "editor".into(),
        label: "Source".into(),
        source: source.get().as_str().into(),
        language: Language::rust(),
        size: 13.0,
        extras: Extras { numbers, matches, brackets, close_pairs },
        plugins: if own { vec![chores] } else { Vec::new() },
        on_change: Callback::Set(source.setter()),
        on_submit: None,
    });
    let switches = NAMES.into_iter().enumerate().map(|(place, name)| {
        let turned = turn.update(move |on| on[place] = !on[place]);
        switch(&theme, on.get()[place], name).key(format!("extra-{place}")).on_press(turned)
    });
    let frame = column().height(210).paint(theme.boxed(theme.background, theme.line)).clip();
    rsx! {
        <column gap=12>
            {tiles(170).gap(8).children(switches)}
            {frame.child(editor)}
            <text font_size={theme.text_size} color={theme.muted}>{ABOUT}</text>
        </column>
    }
}
