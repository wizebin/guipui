//! A button that opens a menu.

use std::sync::Arc;

use guipui::component::{Cx, Function, IntoAction, component};
use guipui::element::Element;
use guipui::style::Float;

use crate::controls::{Tone, button, icon_button};
use crate::icons::{Icon, chevron, icon};
use crate::menu::{MenuItem, menu, popup};
use crate::theme::theme;

/// Begin with `MenuButtonProps::new`, and change what should be different.
pub struct MenuButtonProps<M> {
    pub name: Arc<str>,
    pub label: Arc<str>,
    /// What's in it, asked for while it's open. Choosing one closes it.
    pub items: Function<(), Vec<MenuItem<M>>>,
    /// Shows this instead of the label, which a screen reader still says.
    pub icon: Option<Icon>,
    pub tone: Tone,
    pub opens: Float,
}

impl<M> MenuButtonProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        label: impl Into<Arc<str>>,
        items: Function<(), Vec<MenuItem<M>>>,
    ) -> MenuButtonProps<M> {
        let opens = Float::below().gap(4);
        MenuButtonProps { name: name.into(), label: label.into(), items, icon: None, tone: Tone::Plain, opens }
    }
}

impl<M> Clone for MenuButtonProps<M> {
    fn clone(&self) -> MenuButtonProps<M> {
        MenuButtonProps {
            name: self.name.clone(),
            label: self.label.clone(),
            items: self.items.clone(),
            icon: self.icon,
            tone: self.tone,
            opens: self.opens,
        }
    }
}

impl<M> PartialEq for MenuButtonProps<M> {
    fn eq(&self, other: &MenuButtonProps<M>) -> bool {
        self.name == other.name
            && self.label == other.label
            && self.items == other.items
            && self.icon == other.icon
            && self.tone == other.tone
            && self.opens == other.opens
    }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &MenuButtonProps<M>) -> Element<M> {
    let theme = theme(cx);
    let open = cx.state("open", || false);
    let close = open.set(false);
    let face = match props.icon {
        Some(shape) => icon_button(&theme, &props.label, icon(shape, 18.0, theme.text)),
        None => button(&theme, &*props.label, props.tone).child(chevron(12.0, theme.muted)),
    };
    let opened = open.get().then(|| {
        let mut items = props.items.call(());
        for item in &mut items {
            if let MenuItem::Choice { action, .. } = item {
                *action = action.take().map(|chosen| (close.clone(), chosen).into_action());
            }
        }
        popup(menu(&theme, items).key(format!("{}-menu", props.name)), props.opens, close.clone())
    });
    face.key(&*props.name).expanded(*open.get()).on_press(open.toggle()).child(opened)
}

pub fn menu_button<M: Clone + Send + Sync + 'static>(props: MenuButtonProps<M>) -> Element<M> {
    component(render::<M>, props)
}
