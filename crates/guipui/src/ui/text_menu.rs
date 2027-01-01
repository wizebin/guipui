use crate::element::{Element, InputContent};
use crate::geometry::{Point, Rect};
use crate::id::NodeId;
use crate::platform::is_apple;
use crate::style::Float;
use crate::text::commands::TextCommand;
use crate::text::menu::{TextMenu, TextMenuItem, text_menu};
use crate::ui::cursors::Span;
use crate::ui::edit::Marked;
use crate::ui::edit::{Edit, word_round};
use crate::ui::layout::{Content, Node};
use crate::ui::{MenuLook, Ui};

/// About a line, over where a finger pressed.
const FINGER: f32 = 24.0;

pub(super) struct Opened {
    target: NodeId,
    /// In the window, or on the panel that has what it's for.
    at: Point,
    around: Option<Rect>,
    pub focus: Option<NodeId>,
}

impl<M: Clone + 'static> Ui<M> {
    /// Changes how the menu on text looks, or with `None` leaves right clicks on text to the application.
    pub fn set_text_menu(&mut self, draw: Option<impl Fn(&TextMenu) -> Element<M> + Send + Sync + 'static>) {
        self.text_menu_look = draw.map_or(MenuLook::Off, |draw| MenuLook::Own(Box::new(draw)));
        self.text_menu = None;
        self.redraw_text_menu = true;
    }

    pub(super) fn menu_target(&self) -> Option<NodeId> {
        self.text_menu.as_ref().map(|opened| opened.target)
    }

    pub(super) fn menu_input(&self) -> Option<(usize, InputContent)> {
        let index = self.layout.index.get(&self.text_menu.as_ref()?.target).copied()?;
        match &self.layout.nodes[index].content {
            Content::Input(content) => Some((index, content.clone())),
            _ => None,
        }
    }

    pub(super) fn close_text_menu(&mut self) {
        if let Some(opened) = self.text_menu.take() {
            self.focus = opened.focus.or(self.focus);
            (self.redraw_text_menu, self.stale) = (true, true);
            self.refresh();
        }
    }

    pub(super) fn open_text_menu_keeping(&mut self, index: usize, at: Option<Point>) {
        if self.open_text_menu(index, None)
            && let (Some(at), Some(opened)) = (at, self.text_menu.as_mut())
        {
            opened.at = at;
        }
    }

    pub(super) fn open_text_menu(&mut self, index: usize, position: Option<Point>) -> bool {
        let node = &self.layout.nodes[index];
        let id = node.id;
        if matches!(self.text_menu_look, MenuLook::Off) || !node.has_text_menu() {
            return false;
        }
        let own = |id: &NodeId| self.layout.get(*id)?.handlers.as_ref()?.context.as_ref();
        let input = matches!(node.content, Content::Input(_));
        // A field's own menu matters more than the one of whatever it's in, but not than one of its own.
        let taken = if input { own(&id).is_some() } else { self.chain(Some(id)).iter().any(|id| own(id).is_some()) };
        if taken {
            return false;
        }
        let (middle, place) =
            (self.shown_inside(index).center(), position.map(|position| self.beside(index, position)));
        let mut index = index;
        if input {
            self.point_at_input(index, position);
            let Some(now) = self.focus_at(index) else { return false };
            index = now;
        } else {
            self.point_at_text(index, position);
        }
        let caret = || {
            let editing = self.editing()?;
            let inner = self.layout.nodes[index].content_rect();
            let under = Point::new(inner.x + editing.caret.x, inner.y + editing.caret.bottom()) - editing.scroll;
            Some(self.part_inside(index, Rect::new(under.x, under.y, 0.0, 0.0)).center())
        };
        let at = place.or_else(|| caret().filter(|_| input)).unwrap_or(middle);
        self.text_menu = Some(Opened { target: id, at, around: None, focus: input.then_some(id) });
        self.redraw_text_menu = true;
        self.stale = true;
        self.keep_menu_clear();
        true
    }

    /// What a finger selected may move under the menu, as when the keyboard opens.
    pub(super) fn keep_menu_clear(&mut self) {
        let Some(opened) = self.text_menu.as_ref().filter(|_| self.by_finger) else { return };
        let around = self.reach_of_handles().unwrap_or(Rect::new(opened.at.x, opened.at.y - FINGER, 0.0, FINGER));
        if let Some(opened) = self.text_menu.as_mut().filter(|opened| opened.around != Some(around)) {
            opened.around = Some(around);
            (self.redraw_text_menu, self.stale) = (true, true);
        }
    }

    fn point_at_input(&mut self, index: usize, position: Option<Point>) {
        let Content::Input(content) = &self.layout.nodes[index].content else { return };
        let (content, id) = (content.clone(), self.layout.nodes[index].id);
        let Some(position) = position else { return };
        let under = self.index_under(index, &content, position);
        let holds = |span: &Span| !span.is_empty() && (span.start()..=span.end()).contains(&under);
        if self.spans(id, &content.text.text).iter().any(holds) {
            return;
        }
        if is_apple() && !content.masked && !content.is_empty() {
            let (start, end) = word_round(&content.text.text, under);
            self.place_caret(id, end, start);
        } else {
            self.place_caret(id, under, under);
        }
    }

    fn point_at_text(&mut self, index: usize, position: Option<Point>) {
        let (Some(view), id) = (self.text_view(index), self.layout.nodes[index].id) else { return };
        let marked = self.marked.as_ref().filter(|marked| marked.together.is_none() && marked.id() == id);
        let marked = marked.map(Marked::ends).or_else(|| self.span_together(index));
        let under = position.map(|position| self.mark_under(index, &view, position));
        let kept =
            marked.is_some_and(|(start, end)| start < end && under.is_none_or(|under| (start..=end).contains(&under)));
        if !kept {
            let whole = (0, view.shown.text.len());
            let (start, end) = under.map_or(whole, |under| word_round(&view.shown.text, under));
            self.mark(id, start, end);
        }
    }

    fn text_menu_items(&self, target: NodeId) -> Vec<TextMenuItem> {
        let item = |command, enabled, apart| TextMenuItem { command, enabled, apart };
        let Some((index, content)) = self.menu_input() else {
            let selected = self.has_marked();
            return vec![item(TextCommand::Copy, selected, false), item(TextCommand::SelectAll, true, false)];
        };
        let copies = !content.masked && !self.picked_text(&self.sites(index, &content)).is_empty();
        let edit = self.edits.get(&target);
        vec![
            item(TextCommand::Undo, edit.is_some_and(Edit::can_undo), false),
            item(TextCommand::Redo, edit.is_some_and(Edit::can_redo), false),
            item(TextCommand::Cut, copies, true),
            item(TextCommand::Copy, copies, false),
            item(TextCommand::Paste, true, false),
            item(TextCommand::SelectAll, !content.is_empty(), true),
        ]
    }

    fn offered(&self) -> Option<TextMenu> {
        let opened = self.text_menu.as_ref()?;
        let ink = self.layout.get(opened.target)?.ink;
        Some(TextMenu { at: opened.at, items: self.text_menu_items(opened.target), ink, around: opened.around })
    }

    /// What it's on may have changed under it.
    pub(super) fn follow_text_menu(&mut self) {
        let target = self.text_menu.as_ref().and_then(|opened| self.layout.get(opened.target));
        if !target.is_some_and(Node::has_text_menu) {
            self.text_menu = None;
        }
        let offered = self.offered();
        if offered != self.shown_menu {
            (self.shown_menu, self.redraw_text_menu) = (offered, true);
        }
    }

    pub(super) fn drawn_text_menu(&self) -> Option<Element<M>> {
        let menu = self.shown_menu.as_ref()?;
        let drawn = match &self.text_menu_look {
            MenuLook::Usual => text_menu(menu),
            MenuLook::Own(draw) => draw(menu),
            MenuLook::Off => return None,
        };
        let place = drawn.style.float.unwrap_or(menu.around.map_or(Float::at(menu.at), Float::around));
        Some(drawn.float(place))
    }

    pub(super) fn text_command(&mut self, command: TextCommand, messages: &mut Vec<M>) {
        if self.keeps_from(command) {
            return;
        }
        let input = self.menu_input();
        let Some(opened) = self.text_menu.take() else {
            messages.extend(self.run_text_command(command).messages);
            return;
        };
        self.redraw_text_menu = true;
        self.stale = true;
        if let Some((index, content)) = input {
            self.focus = Some(opened.target);
            // The answer is typed in once it comes.
            if command == TextCommand::Paste && self.platform.ask_to_paste() {
                return;
            }
            messages.extend(self.edit_command(index, &content, command).messages);
            return;
        }
        match command {
            TextCommand::Copy => {
                if let Some(text) = self.marked_text() {
                    self.platform.write_clipboard(&text);
                }
            }
            TextCommand::SelectAll => {
                let target = self.layout.index.get(&opened.target).copied();
                if target.is_some_and(|index| self.mark_group(index)) {
                    return;
                }
                let length = self.layout.get(opened.target).and_then(|node| Some(node.text()?.len()));
                self.mark(opened.target, 0, length.unwrap_or(0));
            }
            _ => {}
        }
    }
}
