//! A menu bar, for where the system has none.

use guipui::access::Role;
use guipui::command::Command;
use guipui::component::{Cx, component};
use guipui::element::{Element, row, text};
use guipui::keymap::Keymap;
use guipui::menu::{Entry, Menu};
use guipui::paint::{Color, Paint};
use guipui::platform::Cursor;
use guipui::style::{Align, Float};

use crate::menu::{MenuItem, menu, popup};
use crate::theme::{Theme, theme};
use crate::words::words;

/// Begin with `MenuBarProps::new`, and change what should be different.
pub struct MenuBarProps<M> {
    pub menus: Vec<Menu>,
    pub commands: Vec<Command<M>>,
    pub keymap: Keymap,
}

impl<M> MenuBarProps<M> {
    pub fn new(menus: Vec<Menu>, commands: Vec<Command<M>>, keymap: Keymap) -> MenuBarProps<M> {
        MenuBarProps { menus, commands, keymap }
    }
}

impl<M: Clone> Clone for MenuBarProps<M> {
    fn clone(&self) -> MenuBarProps<M> {
        MenuBarProps { menus: self.menus.clone(), commands: self.commands.clone(), keymap: self.keymap.clone() }
    }
}

/// What a command does can't be compared, so it's drawn again whenever what holds it is.
impl<M> PartialEq for MenuBarProps<M> {
    fn eq(&self, _other: &MenuBarProps<M>) -> bool {
        false
    }
}

fn items<M: Clone + Send + Sync + 'static>(
    props: &MenuBarProps<M>,
    menu: &Menu,
    close: &guipui::component::Update,
) -> Vec<MenuItem<M>> {
    let mut found = Vec::new();
    for entry in &menu.entries {
        match entry {
            Entry::Command(name) => {
                let Some(command) = props.commands.iter().rfind(|command| command.name == *name) else { continue };
                let action = command.action();
                let usable = action.is_some();
                let item = MenuItem::new(command.title.to_string(), (close.clone(), action));
                let item = if usable { item } else { item.disabled() };
                let item = if command.checked == Some(true) { item.chosen() } else { item };
                let item = if command.info().confirm { item.needs_confirmation() } else { item };
                let item = if command.private { item.private() } else { item };
                let shortcut = props.keymap.over(name, command.shortcut);
                let item = item.key(format!("menu-{name}"));
                found.push(match shortcut {
                    Some(shortcut) => item.aside(shortcut.to_string()),
                    None => item,
                });
            }
            Entry::Menu(inner) => {
                found.push(MenuItem::Heading(inner.title.to_string()));
                found.extend(items(props, inner, close));
            }
            _ => found.push(MenuItem::Separator),
        }
    }
    found
}

fn title<M: Clone + Send + Sync + 'static>(theme: Theme, name: &str, open: bool) -> Element<M> {
    let over = theme.text.with_alpha(0.1);
    row()
        .key(format!("menu-title-{name}"))
        .height(theme.control - 6.0)
        .pad_xy(10, 0)
        .align(Align::Center)
        .paint(theme.boxed(if open { over } else { Color::TRANSPARENT }, Color::TRANSPARENT))
        .hovered(move |paint| Paint { background: Some(over), ..paint })
        .focused(move |paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .role(Role::Button)
        .label(name)
        .expanded(open)
        .child(text(name).font_size(theme.text_size).color(theme.text))
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &MenuBarProps<M>) -> Element<M> {
    let theme = theme(cx);
    let words = words(cx);
    let open = cx.state("open", || None::<usize>);
    let set = open.setter();
    let titles = props.menus.iter().enumerate().map(|(place, shown)| {
        let own = *open.get() == Some(place);
        let any = open.get().is_some();
        let list = own.then(|| {
            let list = menu(&theme, items(props, shown, &set.set(None)));
            popup(list.label(shown.title.to_string()), Float::below().gap(2), set.set(None))
        });
        title(theme, &shown.title, own)
            .on_press(set.set((!own).then_some(place)))
            .on_hover(move |over| (over && any && !own).then(|| set.set(Some(place))))
            .child(list)
    });
    row().role(Role::Toolbar).label(words.menus.clone()).gap(2).align(Align::Center).children(titles)
}

/// Draws the same menus the system would, where `NATIVE_MENUS` is false.
pub fn menu_bar<M: Clone + Send + Sync + 'static>(props: MenuBarProps<M>) -> Element<M> {
    component(render::<M>, props)
}
