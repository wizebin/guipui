//! Finding a command by typing part of its name.

use std::sync::Arc;

use guipui::access::Role;
use guipui::command::CommandInfo;
use guipui::component::{Action, Callback, Cx, component};
use guipui::element::{Element, column, row, scroll, text};
use guipui::event::Direction;
use guipui::paint::Paint;
use guipui::platform::Cursor;
use guipui::style::Align;

use crate::controls::field;
use crate::dialog::dialog;
use crate::theme::{Theme, theme};
use crate::words::words;

const LIST_HEIGHT: f32 = 320.0;

/// Begin with `PaletteProps::new`, and change what should be different.
pub struct PaletteProps<M> {
    pub commands: Vec<CommandInfo>,
    /// Given the name to run. Take the palette away first, as nothing behind it can be used while it's open.
    pub on_pick: Callback<Arc<str>, M>,
    pub on_close: Callback<(), M>,
}

impl<M> PaletteProps<M> {
    pub fn new(
        commands: Vec<CommandInfo>,
        on_pick: Callback<Arc<str>, M>,
        on_close: Callback<(), M>,
    ) -> PaletteProps<M> {
        PaletteProps { commands, on_pick, on_close }
    }
}

impl<M> Clone for PaletteProps<M> {
    fn clone(&self) -> PaletteProps<M> {
        PaletteProps { commands: self.commands.clone(), on_pick: self.on_pick.clone(), on_close: self.on_close.clone() }
    }
}

impl<M> PartialEq for PaletteProps<M> {
    fn eq(&self, other: &PaletteProps<M>) -> bool {
        let shown = |info: &CommandInfo| {
            (info.name.clone(), info.title.clone(), info.unavailable.clone(), info.confirm, info.private)
        };
        self.on_pick == other.on_pick
            && self.on_close == other.on_close
            && self.commands.iter().map(shown).eq(other.commands.iter().map(shown))
    }
}

fn line<M: Clone>(theme: &Theme, info: &CommandInfo, lit: bool, place: (usize, usize), run: Action<M>) -> Element<M> {
    let glow = theme.accent.with_alpha(0.25);
    let why = info.unavailable.clone();
    let ink = if why.is_some() { theme.muted } else { theme.text };
    let line = row()
        .key(format!("command-{}", info.name))
        .pad_xy(10, 6)
        .gap(10)
        .radius(theme.radius - 2.0)
        .align(Align::Center)
        .paint(Paint { background: lit.then_some(glow), ..Paint::default() })
        .hovered(|paint| Paint { background: Some(glow), ..paint })
        .cursor(Cursor::Pointer)
        .on_press(run)
        .focusable(false)
        .role(Role::Choice)
        .selected(lit)
        .position(place.0 + 1, place.1)
        .disabled(why.is_some())
        .disabled_look(|paint| paint)
        .child(text(info.title.to_string()).font_size(theme.text_size).color(ink))
        .child(
            text(why.unwrap_or_else(|| info.description.clone()).to_string())
                .font_size(theme.text_size - 3.0)
                .color(theme.muted)
                .expand(1),
        )
        .child(info.shortcut.map(|shortcut| {
            text(shortcut.to_string()).font_size(theme.text_size - 1.0).color(theme.muted).decorative()
        }));
    if info.private {
        return kept(line, info);
    }
    let description = info.unavailable.clone().unwrap_or_else(|| info.description.clone());
    kept(line.label(info.title.to_string()).description(description.to_string()), info)
}

fn kept<M: Clone>(element: Element<M>, info: &CommandInfo) -> Element<M> {
    let element = if info.confirm { element.needs_confirmation() } else { element };
    if info.private { element.private() } else { element }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &PaletteProps<M>) -> Element<M> {
    let theme = theme(cx);
    let words = words(cx);
    let typed = cx.state("typed", String::new);
    let lit = cx.state("lit", || 0usize);
    let sought = typed.get().trim().to_lowercase();
    let holds = |info: &&CommandInfo| info.runs_alone() && info.title.to_lowercase().contains(&sought);
    let found: Vec<&CommandInfo> = props.commands.iter().filter(holds).collect();
    let last = found.len().saturating_sub(1);
    let chosen = (*lit.get()).min(last);
    let (write, light) = (typed.setter(), lit.setter());
    let lines = found.iter().enumerate().map(|(place, info)| {
        let run = props.on_pick.call(info.name.clone());
        line(&theme, info, place == chosen, (place, found.len()), run)
    });
    let steer = move |direction: Direction| match direction {
        Direction::Down => Some(light.set((chosen + 1).min(last))),
        Direction::Up => Some(light.set(chosen.saturating_sub(1))),
        _ => None,
    };
    let start = lit.setter();
    let search = field(&theme, typed.get().clone())
        .key("palette-search")
        .placeholder(words.find_a_command.clone())
        .autofocus()
        .on_change(move |text: &str| (write.set(text.to_owned()), start.set(0)))
        .on_nav(steer);
    let search = match found.get(chosen).filter(|info| info.unavailable.is_none()) {
        Some(info) => kept(search.on_submit(props.on_pick.call(info.name.clone())), info),
        None => search,
    };
    let none = found.is_empty().then(|| {
        row().pad(10).child(text(words.no_such_command.clone()).font_size(theme.text_size).color(theme.muted))
    });
    let body = vec![
        search,
        column()
            .role(Role::ListBox)
            .label(words.commands.clone())
            .child(scroll().max_height(LIST_HEIGHT).children(lines))
            .child(none),
    ];
    dialog(&theme, words.commands.clone(), body, props.on_close.call(()))
}

/// A dialog with a box to type in, and the commands that match. Show it only while it's open.
pub fn palette<M: Clone + Send + Sync + 'static>(props: PaletteProps<M>) -> Element<M> {
    component(render::<M>, props)
}
