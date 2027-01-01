use std::iter::successors;

use crate::command::{Command as Offer, Value};
use crate::component::Action;
use crate::event::{Direction, Event, Key, Modifiers, Response, Shortcut, steer};
use crate::geometry::Axis;
use crate::keymap::Keymap;
use crate::text::commands::{SeenKey, TextCommand};
use crate::ui::layout::marks::Mark;
use crate::ui::layout::{Node, ScrollInfo};
use crate::ui::{Bound, Ui};

/// How much of what shows a page goes by, so the last of it can still be seen.
const PAGE_STEP: f32 = 0.875;

impl<M: Clone + 'static> Ui<M> {
    pub fn set_modifiers(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
    }

    /// Presses the element with this key, wherever it is.
    pub fn activate_key(&mut self, key: &str) -> Response<M> {
        let found = self.layout().find(key).filter(|node| !node.disabled);
        let action = found.and_then(|node| node.handlers.as_ref()?.press.clone());
        let Some(action) = action else { return Response::ignored() };
        let mut messages = Vec::new();
        self.act(action, &mut messages);
        Response { messages, consumed: true }
    }

    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
    }

    pub fn keymap(&self) -> &Keymap {
        &self.keymap
    }

    /// Whether something is waiting to be told a shortcut, and should have whatever is pressed.
    pub fn takes_shortcuts(&self) -> bool {
        let focused = self.focused_index().map(|index| &self.layout.nodes[index]).filter(|node| !node.disabled);
        focused.and_then(|node| node.handlers.as_ref()).is_some_and(|handlers| handlers.shortcut.is_some())
    }

    pub(super) fn take_shortcut(&mut self, pressed: Shortcut) -> Response<M> {
        let node = self.focused_index().map(|index| &self.layout.nodes[index]);
        let told = node.and_then(|node| node.handlers.as_ref()?.shortcut.clone());
        let mut messages = Vec::new();
        if let Some(told) = told {
            self.act(told(&pressed), &mut messages);
        }
        Response { messages, consumed: true }
    }

    pub(super) fn presses(&self, typed: &str) -> Vec<Shortcut> {
        let mut letters = typed.chars();
        let (Some(letter), None) = (letters.next(), letters.next()) else { return Vec::new() };
        if letter == ' ' {
            return vec![Shortcut { key: Key::Space, modifiers: self.modifiers }];
        }
        let key = Key::Character(letter.to_lowercase().next().unwrap_or(letter));
        let pressed = Shortcut { key, modifiers: self.modifiers };
        // A sign such as `?` needs Shift on some keyboards, which isn't part of what was meant.
        let bare = Shortcut { modifiers: Modifiers { shift: false, ..self.modifiers }, ..pressed };
        if letter.is_alphabetic() || bare == pressed { vec![pressed] } else { vec![pressed, bare] }
    }

    pub(super) fn typed(&mut self, typed: &str) -> Response<M> {
        let focused = self.focused_index().map(|index| &self.layout.nodes[index]).filter(|node| !node.disabled);
        let handlers = focused.and_then(|node| node.handlers.as_ref());
        let takes_text = handlers.is_some_and(|handlers| handlers.text.is_some());
        let has_press = handlers.is_some_and(|handlers| handlers.press.is_some());
        if !takes_text {
            for pressed in self.presses(typed) {
                let response = self.press_bound(pressed);
                if response.consumed {
                    return response;
                }
            }
            if typed == " " && has_press {
                return self.activate_focus();
            }
        }
        let handler = self
            .chain(self.focus)
            .into_iter()
            .filter_map(|id| self.layout.get(id).filter(|node| !node.disabled))
            .find_map(|node| node.handlers.as_ref()?.text.clone());
        handler.map_or_else(Response::ignored, |handler| self.answer(handler(typed)))
    }

    pub(crate) fn seeing(
        &mut self,
        pressed: Option<Shortcut>,
        act: impl FnOnce(&mut Self) -> Response<M>,
    ) -> Response<M> {
        let Some(shortcut) = pressed else { return act(self) };
        let within = self.chain(self.focused_index().map(|index| self.layout.nodes[index].id));
        let hears = |node: &&Node<M>| within.is_empty() || within.contains(&node.id);
        let told = |node: &Node<M>| node.handlers.as_ref()?.keys.clone();
        let listening: Vec<_> =
            self.layout.marked(Mark::Keys).map(|(_, node)| node).filter(hears).filter_map(told).collect();
        self.did = None;
        let mut response = act(self);
        let seen = SeenKey { shortcut, command: self.did.take() };
        for told in listening {
            self.act(told(&seen), &mut response.messages);
        }
        response
    }

    pub(super) fn key(&mut self, key: Key) -> Response<M> {
        self.press_bound(Shortcut { key, modifiers: self.modifiers })
    }

    fn paste_into_own(&mut self, pressed: &Shortcut) -> Option<Response<M>> {
        let paste = TextCommand::Paste;
        let keys = self.keymap.all(paste.name()).unwrap_or(paste.shortcuts());
        if !keys.contains(pressed) {
            return None;
        }
        let nodes = self.chain(self.focus).into_iter().filter_map(|id| self.layout.get(id));
        let told = nodes.filter(|node| !node.disabled).find_map(|node| node.handlers.as_ref()?.paste.clone())?;
        if self.keeps_from(paste) {
            return Some(Response::ignored());
        }
        self.did = Some(paste.name().into());
        let pasted = self.platform.read_clipboard();
        Some(pasted.map_or_else(Response::consumed, |text| self.answer(told(&text))))
    }

    fn press_bound(&mut self, pressed: Shortcut) -> Response<M> {
        if let Some(response) = self.paste_into_own(&pressed) {
            return response;
        }
        let key = pressed.key;
        for id in self.chain(self.focus) {
            let node = self.layout.get(id).filter(|node| !node.disabled);
            let handler = node.and_then(|node| node.handlers.as_ref()?.key.clone());
            if let Some(action) = handler.and_then(|handler| handler(&key)) {
                return self.answer(action);
            }
        }
        let chord = self.modifiers.control || self.modifiers.meta;
        if key == Key::Tab && !chord && self.options.tab_moves_focus && self.tab(!self.modifiers.shift) {
            return Response::consumed();
        }
        let Some(Bound { action, name, .. }) = self.bound(&pressed) else {
            if pressed == Shortcut::new(Key::Function(10)).shift() {
                return self.menu();
            }
            return if self.page_key(&pressed) { Response::consumed() } else { Response::ignored() };
        };
        // Whatever has the focus and uses the arrows, as a slider does, has them before a command that does.
        if let Some(Event::Nav(direction)) = steer(key).filter(|_| pressed.modifiers == Modifiers::NONE)
            && let Some(action) = self.steered(direction)
        {
            return self.answer(action);
        }
        self.did = name;
        let mut messages = Vec::new();
        self.act(action, &mut messages);
        Response { messages, consumed: true }
    }

    /// What the focused element, or what it's in, does with an arrow.
    pub(super) fn steered(&self, direction: Direction) -> Option<Action<M>> {
        let nodes = &self.layout.nodes;
        let up = |index: &usize| nodes[*index].drawn_in();
        let chain = successors(self.focused_index(), up).map(|index| &nodes[index]);
        chain.filter(|node| !node.disabled).find_map(|node| self.steer(node, direction))
    }

    fn page_key(&mut self, pressed: &Shortcut) -> bool {
        let far = match pressed.key {
            Key::PageUp => |info: &ScrollInfo| f64::from(-info.viewport.height * PAGE_STEP),
            Key::PageDown => |info: &ScrollInfo| f64::from(info.viewport.height * PAGE_STEP),
            Key::Home => |info: &ScrollInfo| -info.offset,
            Key::End => |info: &ScrollInfo| info.max_offset() - info.offset,
            _ => return false,
        };
        let typing = self.focused_input().is_some_and(|(_, content)| content.multiline);
        if pressed.modifiers != Modifiers::NONE || typing {
            return false;
        }
        let scrolls = |(_, info): &(usize, ScrollInfo)| info.axis == Axis::Vertical && info.max_offset() > 0.5;
        let around = |index| self.scroll_chain(index).into_iter().find(scrolls);
        let pointed = || around(self.hover.and_then(|id| self.layout.index.get(&id).copied())?);
        let answering = self.answering();
        let reachable = |index: usize| answering.is_none_or(|scope| self.layout.is_within(index, scope));
        let here = self.layout.all_on(self.focused_index().and_then(|index| self.layout.panel_of(index)));
        let any = || here.filter(|index| reachable(*index)).find_map(around);
        let found = match self.focused_index() {
            Some(focused) => around(focused),
            None => pointed().filter(|(index, _)| reachable(*index)).or_else(any),
        };
        let Some((region, info)) = found else { return false };
        let track = self.track(region, &info);
        self.scrolls.entry(track).or_default().velocity = 0.0;
        self.scroll_region(track, far(&info));
        true
    }

    pub(super) fn is_chosen(&self, pressed: &Shortcut) -> bool {
        let chosen = |command: &Offer<M>| self.keymap.all(&command.name).is_some_and(|keys| keys.contains(pressed));
        self.keymap.has(pressed) && self.bound_where(pressed, false, chosen).is_some()
    }

    pub(super) fn bound(&self, pressed: &Shortcut) -> Option<Bound<M>> {
        let chosen = |command: &Offer<M>| self.keymap.all(&command.name).is_some_and(|keys| keys.contains(pressed));
        let first = self.keymap.has(pressed).then(|| self.bound_where(pressed, false, chosen)).flatten();
        first.or_else(|| self.bound_where(pressed, true, |command| command.answers_to(pressed, &self.keymap)))
    }

    fn bound_where(&self, pressed: &Shortcut, fixed: bool, wanted: impl Fn(&Offer<M>) -> bool) -> Option<Bound<M>> {
        let answering = self.answering();
        self.layout.marked(Mark::Commands).rev().filter(|(_, node)| !node.disabled).find_map(|(index, node)| {
            let handlers = node.handlers.as_ref()?;
            if answering.is_some_and(|scope| !self.layout.is_within(index, scope)) {
                return None;
            }
            let shortcut = handlers.shortcuts.iter().find(|(shortcut, _)| shortcut == pressed);
            if let Some((_, action)) = shortcut.filter(|_| fixed) {
                return Some(Bound {
                    index,
                    action: action.clone(),
                    asks: false,
                    private: self.kept(Some(node.id)).1,
                    name: None,
                });
            }
            let usable = |command: &&Offer<M>| wanted(command) && command.unavailable.is_none();
            let command = handlers.commands.iter().find(usable)?;
            let (action, _) = command.start(&Value::empty()).ok()?;
            let name = Some(command.name.clone());
            Some(Bound {
                index,
                action,
                asks: command.asks(),
                private: command.private || self.kept(Some(node.id)).1,
                name,
            })
        })
    }
}
