use std::iter;

use crate::access::{AccessAction, Aim, Refusal};
use crate::command::{CommandError, CommandInfo, Impact, Pending, Value};
use crate::component::Action;
use crate::element::handlers::Handlers;
use crate::event::{Direction, Event, Key, Modifiers, Response, Shortcut};
use crate::geometry::{Point, Rect};
use crate::id::NodeId;
use crate::text::TextLayout;
use crate::text::commands::TextCommand;
use crate::ui::edit::{Taken, cleaned};
use crate::ui::layout::marks::Mark;
use crate::ui::layout::{Content, Node};
use crate::ui::{Clipboard, Ui};

const STEP: f32 = 0.05;
/// How many places across and down something are tried for one that shows.
const TRIES: usize = 7;

impl<M: Clone + 'static> Ui<M> {
    /// Does something to an element as a person would, and returns the messages it raises.
    ///
    /// What a person couldn't do is refused: anything hidden, disabled, or behind something modal. An element out
    /// of view is scrolled to first.
    pub fn perform(&mut self, id: NodeId, action: &AccessAction) -> Result<Response<M>, Refusal> {
        self.refresh();
        let index = self.layout.index.get(&id).copied().ok_or(Refusal::Gone)?;
        self.within_reach(index)?;
        let looks = matches!(
            action,
            AccessAction::ScrollIntoView
                | AccessAction::ScrollBy(_)
                | AccessAction::ScrollTo(_)
                | AccessAction::ShowRow(_)
        );
        if !looks {
            if self.layout.nodes[index].disabled {
                return Err(Refusal::Disabled);
            }
            self.bring_out(id)?;
        }
        let mut response = self.carry_out(id, action)?;
        self.report(&mut response.messages);
        response.consumed = true;
        Ok(response)
    }

    pub fn key_needs_confirmation(&mut self, pressed: &Shortcut) -> bool {
        self.refresh();
        let marked = |node: &Node<M>| node.semantics.as_ref().is_some_and(|semantics| semantics.confirm);
        let within = |id: Option<NodeId>| self.chain(id).into_iter().filter_map(|id| self.layout.get(id)).any(marked);
        let bound = self.bound(pressed);
        if bound.as_ref().is_some_and(|bound| bound.asks) {
            return true;
        }
        let shortcut = bound.map(|bound| self.layout.nodes[bound.index].id);
        let hears = |id: NodeId| {
            let handlers = self.layout.get(id).and_then(|node| node.handlers.as_ref());
            handlers.is_some_and(|handlers| handlers.key.is_some() || handlers.shortcut.is_some())
        };
        let steers = matches!(pressed.key, Key::Tab | Key::Escape) && !self.focus.is_some_and(hears);
        let back = self.goes_back().filter(|_| pressed.key == Key::Escape).map(|index| self.layout.nodes[index].id);
        within(shortcut) || within(back) || (!steers && within(self.focus))
    }

    pub fn text_needs_confirmation(&mut self, typed: &str) -> bool {
        self.refresh();
        let typing = self.focused_input().is_some();
        self.key_needs_confirmation(&Shortcut::new(Key::Space))
            || (!typing && self.presses(typed).iter().any(|pressed| self.key_needs_confirmation(pressed)))
    }

    /// Every command on offer now, from what's on screen.
    pub fn commands(&mut self) -> Vec<CommandInfo> {
        self.refresh();
        self.commands_over(self.answering())
    }

    /// As they are to what's outside the window, such as the menu of a tray, which a dialog open in it doesn't keep back.
    pub fn commands_apart(&mut self) -> Vec<CommandInfo> {
        self.refresh();
        self.commands_over(None)
    }

    /// Runs one of `commands_apart`.
    pub fn choose_command_apart(&mut self, name: &str) -> Response<M> {
        let found = self.commands_apart();
        self.run_one_of(found, name, &Value::empty()).map_or_else(|_| Response::ignored(), |(response, _)| response)
    }

    fn commands_over(&self, scope: Option<usize>) -> Vec<CommandInfo> {
        let mut found: Vec<CommandInfo> = Vec::new();
        for (index, node) in self.layout.marked(Mark::Commands) {
            let Some(handlers) = node.handlers.as_ref().filter(|handlers| !handlers.commands.is_empty()) else {
                continue;
            };
            let (confirm, private) = self.kept(Some(node.id));
            let behind = scope.is_some_and(|scope| !self.layout.is_within(index, scope));
            for command in &handlers.commands {
                let covered = behind && command.impact != Impact::Reads;
                let unavailable = if covered {
                    Some(Refusal::Blocked.to_string().into())
                } else if node.disabled {
                    Some(Refusal::Disabled.to_string().into())
                } else {
                    command.unavailable.clone()
                };
                found.retain(|other| other.name != command.name);
                found.push(CommandInfo {
                    confirm: confirm || command.asks(),
                    private: private || command.private,
                    shortcut: self.keymap.over(&command.name, command.shortcut),
                    unavailable,
                    owner: Some(node.id),
                    ..command.info()
                });
            }
        }
        found
    }

    /// Whether an element or anything it's in needs confirmation, and whether it's private.
    pub(super) fn kept(&self, id: Option<NodeId>) -> (bool, bool) {
        let chain = self.chain(id);
        let semantics = || chain.iter().filter_map(|id| self.layout.get(*id)?.semantics.as_ref());
        (semantics().any(|semantics| semantics.confirm), semantics().any(|semantics| semantics.private))
    }

    /// Does something on behalf of a program, with cutting, copying and pasting left undone. Also says whether any was
    /// wanted.
    pub fn without_clipboard<Output>(&mut self, act: impl FnOnce(&mut Ui<M>) -> Output) -> (Output, bool) {
        self.clipboard = Clipboard::Kept { wanted: false };
        let output = act(self);
        let kept = std::mem::replace(&mut self.clipboard, Clipboard::Open);
        (output, matches!(kept, Clipboard::Kept { wanted: true }))
    }

    pub(super) fn keeps_from(&mut self, command: TextCommand) -> bool {
        let Clipboard::Kept { wanted } = &mut self.clipboard else { return false };
        let uses = matches!(command, TextCommand::Cut | TextCommand::Copy | TextCommand::Paste);
        *wanted |= uses;
        uses
    }

    pub fn key_is_private(&mut self, pressed: &Shortcut) -> bool {
        self.refresh();
        self.bound(pressed).is_some_and(|bound| bound.private)
    }

    pub fn text_is_private(&mut self, typed: &str) -> bool {
        self.refresh();
        self.focused_input().is_none() && self.presses(typed).iter().any(|pressed| self.key_is_private(pressed))
    }

    pub fn text_takes(&mut self, pressed: &Shortcut) -> bool {
        self.refresh();
        if let Some((index, content)) = self.focused_input() {
            let edit = self.edits.get(&self.layout.nodes[index].id);
            let steps = |again: bool| edit.is_some_and(|edit| edit.can_step(&content.text.text, again));
            return match self.text_bound(index, &content, pressed) {
                Some(Taken::Own(TextCommand::SelectNext | TextCommand::SelectMatches)) => !content.masked,
                Some(Taken::Own(TextCommand::Undo)) => steps(false),
                Some(Taken::Own(TextCommand::Redo)) => steps(true),
                taken => taken.is_some(),
            };
        }
        match self.own_command(pressed, |command| !command.only_for_code()) {
            Some(TextCommand::Copy) => self.has_marked(),
            Some(TextCommand::SelectAll) => self.is_together(),
            Some(TextCommand::SelectNext | TextCommand::SelectMatches) if self.is_together() => false,
            Some(TextCommand::SelectNext | TextCommand::SelectMatches) => self.marked.is_some(),
            _ => false,
        }
    }

    /// Runs a command as a menu does. Copying, undoing and the like go to a text field that has the focus instead,
    /// as their keys would.
    pub fn choose_command(&mut self, name: &str) -> Response<M> {
        let shortcut = self.commands().into_iter().find(|info| *info.name == *name).and_then(|info| info.shortcut);
        if let Some(shortcut) = shortcut.filter(|shortcut| self.text_takes(shortcut)) {
            return self.press_shortcut(&shortcut);
        }
        self.run_command(name, &Value::empty()).map_or_else(|_| Response::ignored(), |(response, _)| response)
    }

    /// Runs a command by name, as a menu or a test does. `Pending` has its answer.
    pub fn run_command(&mut self, name: &str, arguments: &Value) -> Result<(Response<M>, Pending), CommandError> {
        let found = self.commands();
        self.run_one_of(found, name, arguments)
    }

    fn run_one_of(
        &mut self,
        found: Vec<CommandInfo>,
        name: &str,
        arguments: &Value,
    ) -> Result<(Response<M>, Pending), CommandError> {
        let info = found.into_iter().find(|info| *info.name == *name).ok_or(CommandError::Unknown)?;
        if let Some(why) = info.unavailable {
            return Err(CommandError::Unavailable(why));
        }
        let handlers = info.owner.and_then(|owner| self.layout.get(owner)).and_then(|node| node.handlers.as_ref());
        let command = handlers.and_then(|handlers| handlers.commands.iter().rfind(|command| *command.name == *name));
        let started = command.ok_or(CommandError::Unknown)?.start(arguments);
        let (action, pending) = started.map_err(CommandError::Argument)?;
        let mut messages = Vec::new();
        self.act(action, &mut messages);
        self.report(&mut messages);
        Ok((Response { messages, consumed: true }, pending))
    }

    /// Which of Shift, Control, Alt and Command are held now.
    pub fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    pub fn text_layout(&mut self, id: NodeId) -> Option<TextLayout> {
        self.refresh();
        let index = self.layout.index.get(&id).copied()?;
        let node = &self.layout.nodes[index];
        if let Some(entry) = &node.entry {
            let area = entry.lines_area.translate(Point::new(node.rect.x, node.rect.y));
            return Some(TextLayout {
                shown: self.shown_at(index, area),
                text: entry.text.to_string(),
                lines: entry.lines.clone(),
                area,
                anchor: entry.anchor,
                caret: entry.caret,
            });
        }
        let Content::Input(content) = &node.content else { return None };
        let content = content.clone();
        let inner = node.content_rect();
        let (caret, anchor) = self.ends(id, &content.text.text);
        let view = self.view(index, &content);
        let scroll = self.editing().filter(|editing| editing.id == id).map_or(Point::ZERO, |editing| editing.scroll);
        let size = content.text.size;
        let top = if content.multiline { inner.y } else { inner.y + ((inner.height - size) * 0.5).max(0.0) };
        let area = Rect::new(inner.x - scroll.x, top - scroll.y, inner.width, inner.height);
        Some(TextLayout {
            shown: self.shown_at(index, area),
            text: if content.is_empty() { String::new() } else { content.shown().text.to_string() },
            anchor: content.shown_index(anchor),
            caret: content.shown_index(caret),
            lines: if view.is_composing() {
                self.measure.lines(&content.shown(), inner.width)
            } else {
                view.into_lines()
            },
            area,
        })
    }

    /// Where a pointer has to press to click an element, `at` being from its corner or else its middle. It's scrolled
    /// to first, and refused if the click would land on something else.
    pub fn aim(&mut self, id: NodeId, at: Option<Point>) -> Result<Aim, Refusal> {
        self.refresh();
        let index = self.layout.index.get(&id).copied().ok_or(Refusal::Gone)?;
        self.within_reach(index)?;
        if self.layout.nodes[index].disabled {
            return Err(Refusal::Disabled);
        }
        self.bring_out(id)?;
        let index = self.layout.index.get(&id).copied().ok_or(Refusal::Gone)?;
        let node = &self.layout.nodes[index];
        let seen = node.rect.intersect(&node.own_clip());
        let point = at.map_or(seen.center(), |at| Point::new(node.rect.x + at.x, node.rect.y + at.y));
        if !seen.contains(point) {
            return Err(Refusal::Hidden);
        }
        if self.shown_rect(index).is_empty() {
            return Err(Refusal::Hidden);
        }
        let position = match at {
            Some(_) => self.drawn_at(index, point),
            None => self.middle_that_shows(index, seen),
        };
        let position = position.ok_or(Refusal::Hidden)?;
        let over = self.hit(position, Node::claims_pointer).ok_or(Refusal::Unsupported)?;
        if !self.layout.is_within(over, index) {
            let under = self.layout.is_within(index, over);
            return Err(if under { Refusal::Unsupported } else { Refusal::Blocked });
        }
        let (confirm, private) = self.kept(Some(self.layout.nodes[over].id));
        Ok(Aim { position, confirm, private })
    }

    fn within_reach(&self, index: usize) -> Result<(), Refusal> {
        let mut current = Some(index);
        while let Some(at) = current {
            let node = &self.layout.nodes[at];
            if node.semantics.as_ref().is_some_and(|semantics| semantics.hidden) {
                return Err(Refusal::Hidden);
            }
            current = node.parent;
        }
        match self.answering_on(self.layout.panel_of(index)) {
            Some(scope) if !self.layout.is_within(index, scope) => Err(Refusal::Blocked),
            _ => Ok(()),
        }
    }

    fn bring_out(&mut self, id: NodeId) -> Result<(), Refusal> {
        self.scroll_into_view(id);
        self.refresh();
        let index = self.layout.index.get(&id).copied().ok_or(Refusal::Gone)?;
        let node = &self.layout.nodes[index];
        if !self.is_shown(index) {
            return Err(Refusal::Hidden);
        }
        let holds_focus = || {
            let focusable = (index..self.layout.nodes.len()).take_while(|at| self.layout.is_within(*at, index));
            focusable.into_iter().any(|at| self.layout.nodes[at].takes_focus())
        };
        // Focus can get to these whatever is drawn over them.
        if holds_focus() {
            return Ok(());
        }
        // Nothing is over what no scene shows, which can be used all the same.
        if self.layout.panel_of(index).is_some() && self.shown_rect(index).is_empty() {
            return Ok(());
        }
        let seen = node.rect.intersect(&node.own_clip());
        let drawn = self.middle_that_shows(index, seen);
        let over = drawn.and_then(|drawn| self.hit(drawn, Node::claims_pointer));
        match over {
            Some(over) if !self.layout.is_within(over, index) && !self.layout.is_within(index, over) => {
                Err(Refusal::Blocked)
            }
            _ => Ok(()),
        }
    }

    fn carry_out(&mut self, id: NodeId, action: &AccessAction) -> Result<Response<M>, Refusal> {
        let index = self.layout.index.get(&id).copied().ok_or(Refusal::Gone)?;
        match action {
            AccessAction::Activate => self.press_node(index),
            AccessAction::Focus => {
                if !self.layout.nodes[index].takes_focus() {
                    return Err(Refusal::Unsupported);
                }
                self.set_focus(Some(id));
                Ok(Response::consumed())
            }
            AccessAction::SetValue(value) => self.set_value(index, *value),
            AccessAction::Increment => self.step(index, true),
            AccessAction::Decrement => self.step(index, false),
            AccessAction::SetText(text) => {
                let length = self.layout.nodes[index].text().map_or(0, str::len);
                self.write(index, Some((0, length)), text)
            }
            AccessAction::ReplaceSelection(text) => self.write(index, None, text),
            AccessAction::Select { anchor, caret } => {
                if let Some(entry) = &self.layout.nodes[index].entry {
                    let whole = [*anchor, *caret].iter().all(|at| entry.text.is_char_boundary(*at));
                    let hears = |handlers: &Handlers<M>| handlers.replaced.is_some();
                    if !whole || !self.layout.nodes[index].handlers.as_deref().is_some_and(hears) {
                        return Err(if whole { Refusal::Unsupported } else { Refusal::BadValue });
                    }
                    self.set_focus(Some(id));
                    return Ok(self.replace_in_entry(*caret..*caret, "", *anchor, *caret));
                }
                let Content::Input(content) = &self.layout.nodes[index].content else {
                    return Err(Refusal::Unsupported);
                };
                let whole = &content.text.text;
                let [anchor, caret] = [*anchor, *caret].map(|shown| content.text_index(shown));
                if !whole.is_char_boundary(anchor) || !whole.is_char_boundary(caret) {
                    return Err(Refusal::BadValue);
                }
                self.set_focus(Some(id));
                self.place_caret(id, caret, anchor);
                Ok(Response::consumed())
            }
            AccessAction::Submit => {
                let node = &self.layout.nodes[index];
                let submit = node.handlers.as_ref().and_then(|handlers| handlers.submit.clone());
                let submit = submit.ok_or(Refusal::Unsupported)?;
                self.set_focus(Some(id));
                self.done(self.at_once(id, submit))
            }
            AccessAction::Expand => self.unfold(index, true),
            AccessAction::Collapse => self.unfold(index, false),
            AccessAction::ScrollIntoView => {
                self.scroll_into_view(id);
                Ok(Response::consumed())
            }
            AccessAction::ScrollBy(amount) => self.scroll_from(index, *amount),
            AccessAction::ScrollTo(place) => {
                if !place.x.is_finite() || !place.y.is_finite() {
                    return Err(Refusal::BadValue);
                }
                let tracks: Vec<_> = self.layout.nodes[index].tracks().collect();
                if tracks.is_empty() {
                    return Err(Refusal::Unsupported);
                }
                for info in tracks {
                    self.scroll_region((id, info.axis), f64::from(info.axis.of(*place)) - info.offset);
                }
                Ok(Response::consumed())
            }
            AccessAction::ShowRow(row) => {
                if self.layout.nodes[index].extent.is_none() {
                    return Err(Refusal::Unsupported);
                }
                let (axis, start, _) = self.tree.row_span(id, *row).ok_or(Refusal::BadValue)?;
                let info = self.layout.nodes[index].track(axis).ok_or(Refusal::Unsupported)?;
                if self.tree.place_row(id, *row, 0.0) {
                    self.stale = true;
                } else {
                    self.scroll_region((id, axis), start - info.offset);
                }
                Ok(Response::consumed())
            }
            AccessAction::OpenMenu => {
                if self.open_text_menu(index, None) {
                    return Ok(Response::consumed());
                }
                let before = self.focus;
                let node = &self.layout.nodes[index];
                if node.takes_focus() {
                    self.set_focus(Some(id));
                }
                let opened = self.open_context(Some(id), None);
                if !opened.consumed {
                    self.set_focus(before);
                    return Err(Refusal::Unsupported);
                }
                Ok(opened)
            }
            AccessAction::Dismiss => {
                let handlers = self.chain(Some(id)).into_iter().filter_map(|id| self.layout.get(id)?.handlers.as_ref());
                let action =
                    handlers.into_iter().find_map(|handlers| handlers.back.clone().or(handlers.dismiss.clone()));
                self.done(action.ok_or(Refusal::Unsupported)?)
            }
            AccessAction::Named(name) => {
                let handlers = self.layout.nodes[index].handlers.as_ref();
                let named = handlers.and_then(|handlers| handlers.actions.iter().find(|named| *named.name == **name));
                let action = named.map(|named| named.action.clone()).ok_or(Refusal::Unsupported)?;
                self.done(action)
            }
        }
    }

    fn done(&mut self, action: Action<M>) -> Result<Response<M>, Refusal> {
        Ok(self.answer(action))
    }

    fn press_node(&mut self, index: usize) -> Result<Response<M>, Refusal> {
        let node = &self.layout.nodes[index];
        let action = node.handlers.as_ref().and_then(|handlers| handlers.press.clone());
        let types = matches!(node.content, Content::Input(_));
        if action.is_none() && !types {
            return Err(Refusal::Unsupported);
        }
        let mut messages = Vec::new();
        if node.takes_focus() {
            self.set_focus(Some(node.id));
            self.report_before(action.as_ref(), &mut messages);
        }
        if let Some(action) = action {
            self.act(action, &mut messages);
        }
        Ok(Response { messages, consumed: true })
    }

    fn set_value(&mut self, index: usize, value: f32) -> Result<Response<M>, Refusal> {
        let node = &self.layout.nodes[index];
        let handlers = node.handlers.as_deref().ok_or(Refusal::Unsupported)?;
        let range = node.semantics.as_ref().and_then(|semantics| semantics.range);
        let (min, max) = range.map_or((f32::NEG_INFINITY, f32::INFINITY), |range| (range.min, range.max));
        if !value.is_finite() || value < min || value > max {
            return Err(Refusal::BadValue);
        }
        let action = handlers.adjust.as_ref().ok_or(Refusal::Unsupported)?(&value);
        let action = self.at_once(node.id, action);
        self.done(action)
    }

    fn step(&mut self, index: usize, up: bool) -> Result<Response<M>, Refusal> {
        let node = &self.layout.nodes[index];
        let handlers = node.handlers.as_deref().ok_or(Refusal::Unsupported)?;
        let semantics = node.semantics.as_deref().ok_or(Refusal::Unsupported)?;
        let value = semantics.value.ok_or(Refusal::Unsupported)?;
        if handlers.adjust.is_some() {
            let step = semantics.range.map_or(STEP, |range| range.step);
            let (min, max) = semantics.range.map_or((f32::NEG_INFINITY, f32::INFINITY), |range| (range.min, range.max));
            let next = (if up { value + step } else { value - step }).max(min).min(max);
            return self.set_value(index, next);
        }
        let along = if up { [Direction::Right, Direction::Up] } else { [Direction::Left, Direction::Down] };
        let action = along.into_iter().find_map(|direction| self.steer(node, direction)).ok_or(Refusal::Unsupported)?;
        self.done(action)
    }

    fn unfold(&mut self, index: usize, open: bool) -> Result<Response<M>, Refusal> {
        let node = &self.layout.nodes[index];
        let expanded = node.semantics.as_ref().and_then(|semantics| semantics.expanded).ok_or(Refusal::Unsupported)?;
        if expanded == open {
            return Ok(Response::consumed());
        }
        let toward = if open { Direction::Right } else { Direction::Left };
        let steered = self.steer(node, toward);
        match steered {
            Some(action) => self.done(action),
            None => self.press_node(index),
        }
    }

    fn scroll_from(&mut self, index: usize, amount: Point) -> Result<Response<M>, Refusal> {
        if !amount.x.is_finite() || !amount.y.is_finite() {
            return Err(Refusal::BadValue);
        }
        let chain = self.scroll_chain(index);
        if chain.is_empty() {
            return Err(Refusal::Unsupported);
        }
        self.scroll_along(&chain, amount);
        Ok(Response::consumed())
    }

    fn write(&mut self, index: usize, span: Option<(usize, usize)>, text: &str) -> Result<Response<M>, Refusal> {
        let node = &self.layout.nodes[index];
        let id = node.id;
        if let Some(entry) = &node.entry {
            let part = span.unwrap_or((entry.anchor.min(entry.caret), entry.anchor.max(entry.caret)));
            if node.handlers.as_ref().is_none_or(|handlers| handlers.replaced.is_none()) {
                return Err(Refusal::Unsupported);
            }
            self.set_focus(Some(id));
            let caret = part.0 + text.len();
            return Ok(self.replace_in_entry(part.0..part.1, text, caret, caret));
        }
        let Content::Input(content) = &node.content else { return Err(Refusal::Unsupported) };
        let hears = |handlers: &Handlers<M>| handlers.change.is_some() || handlers.rich.is_some();
        if !node.handlers.as_deref().is_some_and(hears) {
            return Err(Refusal::Unsupported);
        }
        let content = content.clone();
        let written = cleaned(text, &content);
        self.set_focus(Some(id));
        self.refresh();
        let index = self.layout.index.get(&id).copied().ok_or(Refusal::Gone)?;
        self.composing = None;
        let (start, end) = span.unwrap_or_else(|| {
            let (caret, anchor) = self.ends(id, &content.text.text);
            (caret.min(anchor), caret.max(anchor))
        });
        Ok(self.replace(index, &content, start, end, &written))
    }

    /// As if the keys had been pressed.
    pub fn press_shortcut(&mut self, shortcut: &Shortcut) -> Response<M> {
        let held = self.modifiers;
        self.set_modifiers(shortcut.modifiers);
        let response = self.handle(Event::Key(shortcut.key));
        self.set_modifiers(held);
        response
    }

    /// Where a point of what an element is laid out in shows in the window, if it does.
    pub(crate) fn drawn_at(&self, index: usize, point: Point) -> Option<Point> {
        let Some(moved) = self.moved() else { return Some(point) };
        moved.shown(index, &Rect::new(point.x, point.y, 0.0, 0.0)).map(|there| there.center())
    }

    /// The middle of a part of an element, or the nearest to that which shows: half of it can be round the back of a ball.
    pub(crate) fn middle_that_shows(&self, index: usize, part: Rect) -> Option<Point> {
        let middle = part.center();
        let Some(moved) = self.moved() else { return Some(middle) };
        let places = (0..TRIES * TRIES).map(|at| {
            let along = |at: usize| (at as f32 + 0.5) / TRIES as f32;
            Point::new(part.x + part.width * along(at % TRIES), part.y + part.height * along(at / TRIES))
        });
        let mut places: Vec<Point> = places.collect();
        places.sort_by(|one, other| (*one - middle).length().total_cmp(&(*other - middle).length()));
        let panel = self.layout.panel_of(index);
        let bent = moved.way(panel)?.flat().is_none();
        // Just where it turns away, or behind more of the same, what's pressed is something else.
        let comes_back = |there: &Point| !bent || moved.back(index, *there).is_some_and(|back| part.contains(back));
        let shows = |there: &Point| panel.is_none() || comes_back(there) && self.is_seen_at(&moved, index, *there);
        iter::once(middle).chain(places).find_map(|place| {
            let there = moved.shown(index, &Rect::new(place.x, place.y, 0.0, 0.0))?.center();
            shows(&there).then_some(there)
        })
    }
}
