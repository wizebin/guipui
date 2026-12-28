use guipui::component::{Callback, Cx};
use guipui::element::{Element, column};
use guipui_macros::{component, rsx};
use guipui_widgets::code::{CodeEditorProps, Extras, code_editor};
use guipui_widgets::controls::field;
use guipui_widgets::language::Language;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use guipui_widgets::choice::segmented;

const NAMES: [&str; 5] = ["Rust", "JavaScript", "Python", "SQL", "Your own"];
const SAMPLES: [&str; 5] = [
    "// Counts the vowels.\nfn vowels(words: &str) -> usize {\n    words.chars().filter(|letter| \"aeiou\".contains(*letter)).count()\n}\n",
    "// Counts the vowels.\nexport const vowels = (words) => {\n  const found = words.match(/[aeiou]/g);\n  return found ? found.length : 0;\n};\n",
    "# Counts the vowels.\ndef vowels(words: str) -> int:\n    return sum(1 for letter in words if letter in 'aeiou')\n",
    "-- The words with the most vowels.\nselect word, vowels\nfrom words\nwhere vowels > 3\norder by vowels desc limit 10;\n",
    "# Bread\nmix 500 grams of flour with 300 grams of water\nrest for 1 hour\nbake at 230 until \"golden\"\n",
];

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let chosen = cx.state("chosen", || 0);
    let sources = cx.state("sources", || SAMPLES.map(str::to_owned));
    let keywords = cx.state("keywords", || "mix rest bake".to_owned());
    let (write, name, place) = (sources.setter(), keywords.setter(), *chosen.get());
    let language = match place {
        0 => Language::rust(),
        1 => Language::javascript(),
        2 => Language::python(),
        3 => Language::sql(),
        _ => Language::new("Recipes").keywords(keywords.get().split_whitespace()).comment("#").quote("\""),
    };
    let own = (place == 4).then(|| {
        field(&theme, keywords.get()).key("keywords").label("Keywords").on_change(move |text| name.set(text.to_owned()))
    });
    let editor = code_editor(CodeEditorProps {
        name: "editor".into(),
        label: "Source".into(),
        source: sources.get()[place].as_str().into(),
        language,
        size: 13.0,
        extras: Extras::default(),
        plugins: Vec::new(),
        on_change: Callback::new(move |text: String| write.update(move |sources| sources[place] = text.clone())),
        on_submit: None,
    });
    let tabs = segmented(&theme, "language", &NAMES, place, chosen.setter());
    let frame = column().height(210).paint(theme.boxed(theme.background, theme.line)).clip();
    rsx! {
        <column gap=12>
            <row>{tabs}</row>
            {own}
            {frame.child(editor)}
        </column>
    }
}
