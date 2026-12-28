//! A page for changing what keys do.

use std::sync::Arc;

use guipui::command::CommandInfo;
use guipui::component::{Action, Callback, Cx, IntoAction, component};
use guipui::element::{Element, column, row, text};
use guipui::event::{Key, Modifiers, Shortcut};
use guipui::keymap::Keymap;
use guipui::style::{Align, Justify, Length};

use crate::controls::{Tone, button};
use crate::theme::{Theme, theme};
use crate::words::{Words, filled, words};

/// Begin with `ShortcutsProps::new`, and change what should be different.
pub struct ShortcutsProps<M> {
    pub commands: Vec<CommandInfo>,
    pub keymap: Keymap,
    /// Given the changed one to pass to `Ui::set_keymap`, and to save.
    pub on_change: Callback<Keymap, M>,
}

impl<M> ShortcutsProps<M> {
    pub fn new(commands: Vec<CommandInfo>, keymap: Keymap, on_change: Callback<Keymap, M>) -> ShortcutsProps<M> {
        ShortcutsProps { commands, keymap, on_change }
    }
}

impl<M> Clone for ShortcutsProps<M> {
    fn clone(&self) -> ShortcutsProps<M> {
        ShortcutsProps {
            commands: self.commands.clone(),
            keymap: self.keymap.clone(),
            on_change: self.on_change.clone(),
        }
    }
}

impl<M> PartialEq for ShortcutsProps<M> {
    fn eq(&self, other: &ShortcutsProps<M>) -> bool {
        let shown = |info: &CommandInfo| (info.name.clone(), info.title.clone(), info.usual_shortcut);
        self.keymap == other.keymap
            && self.on_change == other.on_change
            && self.commands.iter().map(shown).eq(other.commands.iter().map(shown))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Choosing {
    Waiting(Arc<str>),
    Taken { command: Arc<str>, shortcut: Shortcut, by: Arc<str>, title: Arc<str> },
}

impl Choosing {
    fn command(&self) -> &str {
        match self {
            Choosing::Waiting(command) | Choosing::Taken { command, .. } => command,
        }
    }
}

fn changed(keymap: &Keymap, changes: &[(&CommandInfo, Option<Shortcut>)]) -> Keymap {
    let mut keymap = keymap.clone();
    for (info, shortcut) in changes {
        if *shortcut == info.usual_shortcut {
            keymap.reset(&info.name);
        } else {
            keymap.set(&info.name, *shortcut);
        }
    }
    keymap
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &ShortcutsProps<M>) -> Element<M> {
    let theme = theme(cx);
    let said = words(cx);
    let choosing = cx.state("choosing", || None::<Choosing>);
    let set = choosing.setter();
    let commands: Arc<Vec<CommandInfo>> =
        Arc::new(props.commands.iter().filter(|info| info.runs_alone()).cloned().collect());
    let lines = commands.iter().map(|info| {
        let now = props.keymap.over(&info.name, info.usual_shortcut);
        let state = choosing.get().as_ref().filter(|choosing| choosing.command() == &*info.name);
        let words = match (state, now) {
            (Some(Choosing::Waiting(_)), _) => said.press_the_keys.to_string(),
            (Some(Choosing::Taken { shortcut, .. }), _) => shortcut.to_string(),
            (None, Some(shortcut)) => shortcut.to_string(),
            (None, None) => said.no_shortcut.to_string(),
        };
        let waiting = matches!(state, Some(Choosing::Waiting(_)));
        let tone = if state.is_some() { Tone::Primary } else { Tone::Plain };
        let mut chooser = button(&theme, words.clone(), tone)
            .key(format!("shortcut-{}", info.name))
            .width(150)
            .label(format!("{}: {words}", info.title))
            .on_press(set.set(Some(Choosing::Waiting(info.name.clone()))));
        if waiting {
            let told = taker(props, &commands, info, set);
            chooser = chooser
                .hint(said.how_to_choose_a_shortcut.clone())
                .on_focus(move |focused| (!focused).then(|| set.set(None)))
                .on_shortcut(told);
        }
        let reset = props.keymap.get(&info.name).is_some().then(|| {
            let back = props.on_change.call(changed(&props.keymap, &[(info, info.usual_shortcut)]));
            button(&theme, said.reset.clone(), Tone::Quiet)
                .key(format!("reset-{}", info.name))
                .label(filled(&said.reset_named, &[&info.title]))
                .on_press(back)
        });
        let line = row()
            .width(Length::Fill(1.0))
            .gap(8)
            .align(Align::Center)
            .child(text(info.title.to_string()).font_size(theme.text_size).color(theme.text).expand(1))
            .child(reset)
            .child(chooser);
        column()
            .key(info.name.to_string())
            .gap(4)
            .child(line)
            .child(state.and_then(|state| clash(&theme, &said, props, &commands, state, set)))
    });
    column().gap(6).children(lines.collect::<Vec<_>>())
}

type Set = guipui::component::Setter<Option<Choosing>>;

fn taker<M: Clone + Send + Sync + 'static>(
    props: &ShortcutsProps<M>,
    commands: &Arc<Vec<CommandInfo>>,
    info: &CommandInfo,
    set: Set,
) -> impl Fn(Shortcut) -> Action<M> + Send + Sync + 'static {
    let (commands, info) = (commands.clone(), info.clone());
    let (keymap, change) = (props.keymap.clone(), props.on_change.clone());
    move |pressed: Shortcut| {
        let bare = pressed.modifiers == Modifiers::NONE;
        let save = |shortcut| (set.set(None), change.call(changed(&keymap, &[(&info, shortcut)]))).into_action();
        match pressed.key {
            Key::Escape if bare => return set.set(None).into_action(),
            Key::Backspace | Key::Delete if bare => return save(None),
            _ => {}
        }
        let has = |other: &&CommandInfo| {
            other.name != info.name && keymap.over(&other.name, other.usual_shortcut) == Some(pressed)
        };
        match commands.iter().find(has) {
            None => save(Some(pressed)),
            Some(other) => set
                .set(Some(Choosing::Taken {
                    command: info.name.clone(),
                    shortcut: pressed,
                    by: other.name.clone(),
                    title: other.title.clone(),
                }))
                .into_action(),
        }
    }
}

fn clash<M: Clone + Send + Sync + 'static>(
    theme: &Theme,
    said: &Words,
    props: &ShortcutsProps<M>,
    commands: &[CommandInfo],
    state: &Choosing,
    set: Set,
) -> Option<Element<M>> {
    let Choosing::Taken { command, shortcut, by, title } = state else { return None };
    let named = |name: &Arc<str>| commands.iter().find(|info| info.name == *name);
    let keymap = changed(&props.keymap, &[(named(by)?, None), (named(command)?, Some(*shortcut))]);
    let words = filled(&said.shortcut_is_taken, &[&shortcut.to_string(), title]);
    Some(
        row()
            .gap(8)
            .align(Align::Center)
            .justify(Justify::End)
            .child(text(words).key("clash").font_size(theme.text_size - 1.0).color(theme.muted))
            .child(button(theme, said.cancel.clone(), Tone::Quiet).key("clash-cancel").on_press(set.set(None)))
            .child(
                button(theme, said.take_the_shortcut.clone(), Tone::Plain)
                    .key("clash-take")
                    .on_press((set.set(None), props.on_change.call(keymap))),
            ),
    )
}

/// Every command with its keys, to press others for. The changed `Keymap` is told to the application.
pub fn shortcuts<M: Clone + Send + Sync + 'static>(props: ShortcutsProps<M>) -> Element<M> {
    component(render::<M>, props)
}
