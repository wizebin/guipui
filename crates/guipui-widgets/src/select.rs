//! Picking one from a list that opens.

use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, row, text};
use guipui::platform::Cursor;
use guipui::style::{Align, Float};

use crate::icons::chevron;
use crate::menu::{MenuItem, popup, tall_menu};
use crate::theme::theme;

const MOST_SHOWN: f32 = 10.5;

/// Begin with `SelectProps::new`, and change what should be different.
pub struct SelectProps<M> {
    pub name: Arc<str>,
    pub options: Vec<Arc<str>>,
    pub selected: Option<usize>,
    pub placeholder: Arc<str>,
    pub width: f32,
    pub on_select: Callback<usize, M>,
}

impl<M> SelectProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        options: Vec<Arc<str>>,
        selected: Option<usize>,
        on_select: Callback<usize, M>,
    ) -> SelectProps<M> {
        SelectProps { name: name.into(), options, selected, placeholder: "".into(), width: 200.0, on_select }
    }
}

impl<M> Clone for SelectProps<M> {
    fn clone(&self) -> SelectProps<M> {
        SelectProps {
            name: self.name.clone(),
            options: self.options.clone(),
            selected: self.selected,
            placeholder: self.placeholder.clone(),
            width: self.width,
            on_select: self.on_select.clone(),
        }
    }
}

impl<M> PartialEq for SelectProps<M> {
    fn eq(&self, other: &SelectProps<M>) -> bool {
        self.name == other.name
            && self.options == other.options
            && self.selected == other.selected
            && self.placeholder == other.placeholder
            && self.width == other.width
            && self.on_select == other.on_select
    }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &SelectProps<M>) -> Element<M> {
    let theme = theme(cx);
    let open = cx.state("open", || false);
    let close = open.setter();
    let SelectProps { name, options, selected, placeholder, width, on_select } = props.clone();
    let picked = selected.and_then(|place| options.get(place));
    let ink = if picked.is_some() { theme.text } else { theme.muted };
    let label = picked.unwrap_or(&placeholder).to_string();
    let shown = picked.map(|picked| picked.to_string()).unwrap_or_default();
    let choices = options.iter().enumerate().map(|(place, option)| {
        let choice = MenuItem::new(option.to_string(), (close.set(false), on_select.call(place)));
        let choice = choice.key(format!("{name}-{place}"));
        if selected == Some(place) { choice.autofocus().chosen() } else { choice }
    });
    // Half a line is cut off where there are more, and the longest still fits above or below in a low window.
    let most = (theme.control - 4.0) * MOST_SHOWN;
    let room = cx.screen().height * 0.5;
    let tallest = if room > 0.0 { most.min(room) } else { most };
    let list = popup(
        tall_menu(&theme, choices.collect(), tallest).key(format!("{name}-menu")).min_width(width),
        Float::below().gap(4),
        close.set(false),
    );
    row()
        .key(&*name)
        .width(width)
        .height(theme.control)
        .pad_xy(10, 0)
        .gap(8)
        .align(Align::Center)
        .paint(theme.boxed(theme.background, theme.line))
        .focused(|paint| theme.focused(paint))
        .transition(theme.ease)
        .cursor(Cursor::Pointer)
        .on_press(open.toggle())
        .role(Role::ComboBox)
        .expanded(*open.get())
        .value_text(shown)
        .child(text(label).font_size(theme.text_size).color(ink).truncate().expand(1))
        .child(chevron(12.0, theme.muted))
        .child(open.get().then_some(list))
}

/// A button that says what's chosen, and opens a list to choose from.
pub fn select<M: Clone + Send + Sync + 'static>(props: SelectProps<M>) -> Element<M> {
    component(render::<M>, props)
}
