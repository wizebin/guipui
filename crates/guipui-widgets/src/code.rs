//! A code editor.

use std::sync::Arc;

use guipui::component::{Callback, Cx, component};
use guipui::element::{Code, Element, column, hscroll, input, row, scroll, text};
use guipui::paint::Paint;
use guipui::style::{Length, TextAlign};
use guipui::text::plugin::Plugin;

use crate::language::Language;
use crate::theme::{Theme, theme};

/// The usual font for code on each system: Menlo on macOS and iPhones, Consolas on Windows, Droid Sans Mono on Android,
/// JetBrains Mono in a browser and DejaVu Sans Mono elsewhere. A browser has none, so give `Window::fonts` one by that name.
pub const MONOSPACE: &str = if cfg!(any(target_os = "macos", target_os = "ios")) {
    "Menlo"
} else if cfg!(target_os = "windows") {
    "Consolas"
} else if cfg!(target_os = "android") {
    "Droid Sans Mono"
} else if cfg!(target_arch = "wasm32") {
    "JetBrains Mono"
} else {
    "DejaVu Sans Mono"
};
const MATCH_ALPHA: f32 = 0.24;
const BRACKET_ALPHA: f32 = 0.4;

pub fn match_plugin(theme: &Theme) -> Plugin {
    Plugin::matches(theme.accent.with_alpha(MATCH_ALPHA))
}

pub fn line_numbers<M: Clone>(theme: &Theme, lines: usize, size: f32) -> Element<M> {
    let numbers = (1..=lines).map(|line| line.to_string()).collect::<Vec<_>>().join("\n");
    text(numbers)
        .font(MONOSPACE)
        .font_size(size)
        .color(theme.muted.with_alpha(0.6))
        .text_align(TextAlign::End)
        .shrink(0)
        .decorative()
}

/// What the editor does beyond text. Each can be turned off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extras {
    pub numbers: bool,
    pub matches: bool,
    pub brackets: bool,
    pub close_pairs: bool,
}

impl Default for Extras {
    fn default() -> Extras {
        Extras { numbers: true, matches: true, brackets: true, close_pairs: true }
    }
}

/// Begin with `CodeEditorProps::new`, and change what should be different.
pub struct CodeEditorProps<M> {
    pub name: Arc<str>,
    pub label: Arc<str>,
    pub source: Arc<str>,
    pub language: Language,
    pub size: f32,
    pub extras: Extras,
    pub plugins: Vec<Plugin>,
    pub on_change: Callback<String, M>,
    /// Given what's written, on Cmd+Enter or Ctrl+Enter. With none to tell those begin a new line below.
    pub on_submit: Callback<String, M>,
}

impl<M> CodeEditorProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        label: impl Into<Arc<str>>,
        source: impl Into<Arc<str>>,
        language: Language,
        on_change: Callback<String, M>,
    ) -> CodeEditorProps<M> {
        CodeEditorProps {
            name: name.into(),
            label: label.into(),
            source: source.into(),
            language,
            size: 14.0,
            extras: Extras::default(),
            plugins: Vec::new(),
            on_change,
            on_submit: Callback::Nothing,
        }
    }
}

impl<M> Clone for CodeEditorProps<M> {
    fn clone(&self) -> CodeEditorProps<M> {
        CodeEditorProps {
            name: self.name.clone(),
            label: self.label.clone(),
            source: self.source.clone(),
            language: self.language.clone(),
            size: self.size,
            extras: self.extras,
            plugins: self.plugins.clone(),
            on_change: self.on_change.clone(),
            on_submit: self.on_submit.clone(),
        }
    }
}

impl<M> PartialEq for CodeEditorProps<M> {
    fn eq(&self, other: &CodeEditorProps<M>) -> bool {
        self.name == other.name
            && self.label == other.label
            && self.source == other.source
            && self.language == other.language
            && self.size == other.size
            && self.extras == other.extras
            && self.plugins == other.plugins
            && self.on_change == other.on_change
            && self.on_submit == other.on_submit
    }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &CodeEditorProps<M>) -> Element<M> {
    let theme = theme(cx);
    let CodeEditorProps { name, label, source, language, size, extras, plugins, on_change, on_submit } = props.clone();
    let tinted = cx.memo("tinted", (source.clone(), theme, language.clone()), || language.tinted(&source, &theme));
    let lines = source.matches('\n').count() + 1;
    let typed = Code { indent: language.indent.clone(), comment: language.line_comment.clone() };
    let own = [
        extras.matches.then(|| match_plugin(&theme)),
        extras.brackets.then(|| Plugin::brackets(theme.muted.with_alpha(BRACKET_ALPHA))),
        extras.close_pairs.then(Plugin::close_pairs),
    ];
    let field = input(source.to_string())
        .key(&*name)
        .label(label.to_string())
        .code(typed)
        .spans(tinted)
        .font(MONOSPACE)
        .font_size(size)
        .paint(Paint { color: Some(theme.text), ..Paint::default() })
        .on_change(move |text| on_change.call(text.to_owned()));
    let field = plugins.into_iter().chain(own.into_iter().flatten()).fold(field, Element::plugin);
    let field = match on_submit.is_nothing() {
        false => field.on_submit(on_submit.call(source.to_string())),
        true => field,
    };
    let numbers = column().pad_xy(14, 0).shrink(0).child(line_numbers(&theme, lines, size));
    scroll().key(format!("{name}-scroll")).expand(1).width(Length::Fill(1.0)).child(
        row()
            .expand(1)
            .shrink(0)
            .pad_xy(0, 12)
            .child(if extras.numbers { numbers } else { column().width(14).shrink(0) })
            .child(hscroll().key(format!("{name}-across")).expand(1).child(field.expand(1).shrink(0))),
    )
}

/// For code of any `Language`: line numbers, colours, indenting, matching brackets and many cursors.
pub fn code_editor<M: Clone + Send + Sync + 'static>(props: CodeEditorProps<M>) -> Element<M> {
    component(render::<M>, props)
}
