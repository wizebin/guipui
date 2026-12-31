//! An editor for styled text, with buttons.

use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column, rich, rich_input, row};
use guipui::paint::Paint;
use guipui::platform::Cursor;
use guipui::style::{Align, Justify};
use guipui::text::rich::{Restyle, RichText, Selected, TextStyle};

use crate::theme::{Theme, theme};
use crate::words::words;

const TOOL_SIZE: f32 = 30.0;

/// Begin with `RichEditorProps::new`, and change what should be different.
pub struct RichEditorProps<M> {
    pub name: Arc<str>,
    pub label: Arc<str>,
    pub words: RichText,
    pub min_height: f32,
    pub on_change: Callback<RichText, M>,
}

impl<M> RichEditorProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        label: impl Into<Arc<str>>,
        words: RichText,
        on_change: Callback<RichText, M>,
    ) -> RichEditorProps<M> {
        RichEditorProps { name: name.into(), label: label.into(), words, min_height: 120.0, on_change }
    }
}

impl<M> Clone for RichEditorProps<M> {
    fn clone(&self) -> RichEditorProps<M> {
        RichEditorProps {
            name: self.name.clone(),
            label: self.label.clone(),
            words: self.words.clone(),
            min_height: self.min_height,
            on_change: self.on_change.clone(),
        }
    }
}

impl<M> PartialEq for RichEditorProps<M> {
    fn eq(&self, other: &RichEditorProps<M>) -> bool {
        self.name == other.name
            && self.label == other.label
            && self.words == other.words
            && self.min_height == other.min_height
            && self.on_change == other.on_change
    }
}

/// Changes the look of whatever is selected in the field being typed in. It doesn't take the focus, which would leave
/// nothing selected.
pub fn style_tool<M: Clone>(theme: &Theme, sign: RichText, label: &str, on: bool, change: Restyle) -> Element<M> {
    let (lit, fill) = (theme.raised, if on { theme.raised } else { theme.surface });
    row()
        .size(TOOL_SIZE, TOOL_SIZE)
        .align(Align::Center)
        .justify(Justify::Center)
        .radius(theme.radius)
        .background(fill)
        .hovered(move |paint| Paint { background: Some(lit), ..paint })
        .cursor(Cursor::Pointer)
        .role(Role::Button)
        .label(label.to_owned())
        .hint(label.to_owned())
        .selected(on)
        .on_press(change)
        .focusable(false)
        .child(rich(sign).font_size(theme.text_size).color(if on { theme.accent } else { theme.text }))
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &RichEditorProps<M>) -> Element<M> {
    let theme = theme(cx);
    let said = words(cx);
    let RichEditorProps { name, label, words, min_height, on_change } = props.clone();
    let selected = cx.state("selected", Selected::default);
    let now = selected.get().style(&words);
    let keep = selected.setter();
    let tool = |sign: &str, label: &str, style: TextStyle| {
        let on = style.common(&now) == style;
        style_tool(&theme, RichText::new().styled(sign, style.clone()), label, on, Restyle::Toggle(style))
    };
    let tools = row()
        .key(format!("{name}-tools"))
        .role(Role::Toolbar)
        .label(said.text_style.to_string())
        .gap(4)
        .child(tool("B", &said.bold, TextStyle::new().bold()))
        .child(tool("I", &said.italic, TextStyle::new().italic()))
        .child(tool("U", &said.underline, TextStyle::new().underline()))
        .child(tool("S", &said.strike, TextStyle::new().strike()))
        .child(style_tool(&theme, "T".into(), &said.plain, false, Restyle::Clear));
    let field = rich_input(&words)
        .key(&*name)
        .label(label.to_string())
        .min_height(min_height)
        .pad(10)
        .font_size(theme.text_size)
        .paint(theme.boxed(theme.background, theme.line))
        .focused(move |paint| theme.focused(paint))
        .on_selection(move |now| keep.set(now.clone()))
        .on_rich_change(move |words| on_change.call(words.clone()));
    column().gap(6).child(tools).child(field)
}

/// Text with styles in it, and buttons for them. Cmd or Ctrl with B, I and U work too.
pub fn rich_editor<M: Clone + Send + Sync + 'static>(props: RichEditorProps<M>) -> Element<M> {
    component(render::<M>, props)
}
