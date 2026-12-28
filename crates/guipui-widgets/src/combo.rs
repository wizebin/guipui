//! A field with ready-made values to pick.

use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, IntoAction, component};
use guipui::element::{Element, column, row, text};
use guipui::event::Direction;
use guipui::paint::Paint;
use guipui::platform::Cursor;
use guipui::style::{Align, Float, Justify};

use crate::controls::field;
use crate::icons::chevron;
use crate::menu::{MenuItem, popup, tall_menu};
use crate::theme::theme;
use crate::words::words;

const LIST_HEIGHT: f32 = 264.0;
const SUGGESTED: usize = 8;

#[derive(Clone, Copy, Default, PartialEq)]
struct Suggesting {
    showing: bool,
    lit: Option<usize>,
}

/// Begin with `ComboProps::new`, and change what should be different.
pub struct ComboProps<M> {
    pub name: Arc<str>,
    pub value: Arc<str>,
    pub options: Vec<Arc<str>>,
    pub placeholder: Arc<str>,
    pub on_change: Callback<String, M>,
}

impl<M> ComboProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        value: impl Into<Arc<str>>,
        options: Vec<Arc<str>>,
        on_change: Callback<String, M>,
    ) -> ComboProps<M> {
        ComboProps { name: name.into(), value: value.into(), options, placeholder: "".into(), on_change }
    }
}

impl<M> Clone for ComboProps<M> {
    fn clone(&self) -> ComboProps<M> {
        ComboProps {
            name: self.name.clone(),
            value: self.value.clone(),
            options: self.options.clone(),
            placeholder: self.placeholder.clone(),
            on_change: self.on_change.clone(),
        }
    }
}

impl<M> PartialEq for ComboProps<M> {
    fn eq(&self, other: &ComboProps<M>) -> bool {
        self.name == other.name
            && self.value == other.value
            && self.options == other.options
            && self.placeholder == other.placeholder
            && self.on_change == other.on_change
    }
}

fn listed(options: &[Arc<str>], value: &str) -> Vec<usize> {
    let typed = value.trim().to_lowercase();
    let everything = || (0..options.len()).collect();
    if typed.is_empty() || options.iter().any(|option| option.to_lowercase() == typed) {
        return everything();
    }
    let holding: Vec<usize> =
        (0..options.len()).filter(|place| options[*place].to_lowercase().contains(&typed)).collect();
    if holding.is_empty() { everything() } else { holding }
}

fn suggested(options: &[Arc<str>], value: &str) -> Vec<usize> {
    let typed = value.trim().to_lowercase();
    (0..options.len()).filter(|place| options[*place].to_lowercase().contains(&typed)).collect()
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &ComboProps<M>) -> Element<M> {
    let theme = theme(cx);
    let words = words(cx);
    let open = cx.state("open", || false);
    let close = open.setter();
    let ComboProps { name, value, options, placeholder, on_change } = props.clone();
    let places = listed(&options, &value);
    let current = places.iter().copied().find(|place| *options[*place] == *value).or(places.first().copied());
    let choices = places.iter().map(|place| {
        let option = options[*place].to_string();
        let choice = MenuItem::new(option.clone(), (close.set(false), on_change.call(option)));
        let choice = choice.key(format!("{name}-{place}"));
        let choice = if options[*place] == value { choice.chosen() } else { choice };
        if current == Some(*place) { choice.autofocus() } else { choice }
    });
    let list = popup(
        tall_menu(&theme, choices.collect(), LIST_HEIGHT).key(format!("{name}-menu")),
        Float::below().gap(4),
        close.set(false),
    );
    let suggesting = cx.state("suggesting", Suggesting::default);
    let suggest = suggesting.setter();
    let offered = suggested(&options, &value);
    let Suggesting { showing, lit } = *suggesting.get();
    let showing = showing && !*open.get() && !offered.is_empty();
    let lit = lit.filter(|_| showing).map(|lit| lit.min(offered.len() - 1));
    let first = lit.map_or(0, |lit| (lit + 1).saturating_sub(SUGGESTED));
    let lines = offered.iter().enumerate().skip(first).take(SUGGESTED).map(|(order, place)| {
        let option = options[*place].to_string();
        let glow = theme.accent.with_alpha(0.25);
        let background = (lit == Some(order)).then_some(glow);
        row()
            .key(format!("{name}-suggest-{place}"))
            .pad_xy(10, 0)
            .height(theme.control - 4.0)
            .radius(theme.radius - 2.0)
            .align(Align::Center)
            .paint(Paint { background, ..Paint::default() })
            .hovered(|paint| Paint { background: Some(glow), ..paint })
            .cursor(Cursor::Pointer)
            .on_press((suggest.set(Suggesting::default()), on_change.call(option.clone())))
            .focusable(false)
            .role(Role::MenuItem)
            .selected(lit == Some(order))
            .position(order + 1, offered.len())
            .child(text(option).font_size(theme.text_size).color(theme.text))
    });
    let more = offered.len().saturating_sub(first + SUGGESTED);
    let suggestions = column()
        .key(format!("{name}-suggestions"))
        .pad(4)
        .min_width(160)
        .paint(theme.boxed(theme.raised, theme.line))
        .role(Role::Menu)
        .children(lines)
        .child((more > 0).then(|| {
            row().pad_xy(10, 4).child(text(format!("{more} more")).font_size(theme.text_size - 3.0).color(theme.muted))
        }))
        .float(Float::below().gap(4))
        .on_dismiss(suggest.set(Suggesting::default()));
    let typed = on_change.clone();
    let last = offered.len().saturating_sub(1);
    let steer = move |direction: Direction| match (direction, lit) {
        _ if !showing => None,
        (Direction::Down, None) => Some(suggest.set(Suggesting { showing: true, lit: Some(0) })),
        (Direction::Down, Some(lit)) => Some(suggest.set(Suggesting { showing: true, lit: Some((lit + 1).min(last)) })),
        (Direction::Up, Some(0)) => Some(suggest.set(Suggesting { showing: true, lit: None })),
        (Direction::Up, Some(lit)) => Some(suggest.set(Suggesting { showing: true, lit: Some(lit - 1) })),
        (Direction::Up, None) => Some(suggest.set(Suggesting::default())),
        _ => None,
    };
    let entered = match lit.map(|lit| options[offered[lit]].to_string()) {
        Some(picked) => (suggest.set(Suggesting::default()), on_change.call(picked)).into_action(),
        None if showing => suggest.set(Suggesting::default()).into_action(),
        None => open.set(true).into_action(),
    };
    let text = field(&theme, value.to_string())
        .key(&*name)
        .role(Role::ComboBox)
        .expanded(showing || *open.get())
        .placeholder(placeholder)
        .expand(1)
        .on_change(move |text: &str| {
            (suggest.set(Suggesting { showing: true, lit: None }), typed.call(text.to_owned()))
        })
        .on_nav(steer)
        .on_focus(move |focused| (!focused).then(|| suggest.set(Suggesting::default())))
        .on_submit(entered);
    let opener = row()
        .key(format!("{name}-open"))
        .size(theme.control, theme.control)
        .justify(Justify::Center)
        .align(Align::Center)
        .paint(theme.boxed(theme.background, theme.line))
        .focused(|paint| theme.focused(paint))
        .transition(theme.ease)
        .cursor(Cursor::Pointer)
        .on_press(open.toggle())
        .role(Role::Button)
        .label(words.pick_a_value.clone())
        .expanded(*open.get())
        .child(chevron(12.0, theme.muted));
    row()
        .gap(4)
        .child(text)
        .child((!options.is_empty()).then_some(opener))
        .child(open.get().then_some(list))
        .child(showing.then_some(suggestions))
}

/// A line of text with ready-made values under it. Anything can be typed.
pub fn combo<M: Clone + Send + Sync + 'static>(props: ComboProps<M>) -> Element<M> {
    component(render::<M>, props)
}
