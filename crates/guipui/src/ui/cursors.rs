//! Several cursors at once, in one text or across the fields of a `cursor_group`. The first of a text's cursors is its
//! main one, which was placed last and is the one kept in view.

use unicode_segmentation::UnicodeSegmentation;

use crate::element::InputContent;
use crate::event::Response;
use crate::geometry::Rect;
use crate::id::NodeId;
use crate::text::plugin::Edits;
use crate::text::rich::{Restyle, RichText, Selected, TextStyle};
use crate::ui::Ui;
use crate::ui::edit::{Was, cleaned, word_round, words};
use crate::ui::layout::Content;

const UNDO_DEPTH: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Span {
    pub anchor: usize,
    pub caret: usize,
}

impl Span {
    pub fn new(anchor: usize, caret: usize) -> Span {
        Span { anchor, caret }
    }

    pub fn at(index: usize) -> Span {
        Span::new(index, index)
    }

    pub fn start(&self) -> usize {
        self.anchor.min(self.caret)
    }

    pub fn end(&self) -> usize {
        self.anchor.max(self.caret)
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.caret
    }

    pub fn carried(&self, parts: &[Part]) -> Span {
        Span::new(carried(self.anchor, parts), carried(self.caret, parts))
    }

    fn meets(&self, other: &Span) -> bool {
        let (from, to) = (self.start().max(other.start()), self.end().min(other.end()));
        from < to || (from == to && (self.is_empty() || other.is_empty()))
    }

    fn with(&self, other: &Span) -> Span {
        let (start, end) = (self.start().min(other.start()), self.end().max(other.end()));
        let backwards = self.caret < self.anchor || other.caret < other.anchor;
        if backwards { Span::new(end, start) } else { Span::new(start, end) }
    }
}

pub(super) fn joined(spans: Vec<Span>) -> Vec<Span> {
    let mut ordered: Vec<(bool, Span)> =
        spans.into_iter().enumerate().map(|(place, span)| (place == 0, span)).collect();
    ordered.sort_by_key(|(_, span)| (span.start(), span.end()));
    let mut kept: Vec<(bool, Span)> = Vec::new();
    for (main, span) in ordered {
        match kept.last_mut() {
            Some((also, last)) if last.meets(&span) => (*also, *last) = (*also || main, last.with(&span)),
            _ => kept.push((main, span)),
        }
    }
    let main = kept.iter().position(|(main, _)| *main).unwrap_or(0);
    let mut spans: Vec<Span> = kept.into_iter().map(|(_, span)| span).collect();
    if main > 0 {
        let main = spans.remove(main);
        spans.insert(0, main);
    }
    spans
}

pub(super) struct Part {
    pub start: usize,
    pub end: usize,
    pub with: String,
}

impl Part {
    pub fn over(span: &Span, with: &str) -> Part {
        Part { start: span.start(), end: span.end(), with: with.to_owned() }
    }

    fn does_something(&self) -> bool {
        self.start < self.end || !self.with.is_empty()
    }

    fn is_letter(&self) -> bool {
        self.start == self.end && self.with.chars().count() == 1 && !self.with.contains(char::is_whitespace)
    }
}

pub(super) fn carried(at: usize, parts: &[Part]) -> usize {
    let (mut added, mut gone) = (0, 0);
    for part in parts.iter().filter(|part| part.start <= at) {
        added += part.with.len();
        gone += part.end.min(at) - part.start;
    }
    at + added - gone
}

pub(super) struct Work {
    pub index: usize,
    pub content: InputContent,
    pub parts: Vec<Part>,
    pub after: Option<Vec<Span>>,
    /// How what's put in looks, where it's just this text.
    pub styled: Option<RichText>,
}

fn told(parts: &[Part], after: &[Span]) -> Edits {
    let mut order: Vec<&Part> = parts.iter().filter(|part| part.does_something()).collect();
    order.sort_by_key(|part| (part.start, part.end));
    let mut done = 0;
    let replaced = order.into_iter().map(|part| {
        let start = part.start.max(done);
        done = part.end.max(start);
        (start..done, part.with.clone())
    });
    let replace = replaced.collect();
    Edits { replace, cursors: Some(after.iter().map(|span| (span.anchor, span.caret)).collect()) }
}

/// What turns one text into the other, as one replacement.
fn difference(from: &str, to: &str) -> Part {
    let same = |one: &str, other: &str| {
        let alike = one.chars().zip(other.chars()).take_while(|(one, other)| one == other);
        alike.map(|(letter, _)| letter.len_utf8()).sum::<usize>()
    };
    let start = same(from, to);
    let (rest, other) = (from[start..].chars().rev(), to[start..].chars().rev());
    let back: usize =
        rest.zip(other).take_while(|(one, other)| one == other).map(|(letter, _)| letter.len_utf8()).sum();
    Part { start, end: from.len() - back, with: to[start..to.len() - back].to_owned() }
}

fn applied(text: &str, parts: &[Part]) -> (String, Vec<Span>) {
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by_key(|place| (parts[*place].start, parts[*place].end));
    let (mut changed, mut done) = (String::new(), 0);
    let mut after = vec![Span::at(0); parts.len()];
    for place in order {
        let part = &parts[place];
        let start = part.start.max(done);
        changed.push_str(&text[done..start]);
        changed.push_str(&part.with);
        after[place] = Span::at(changed.len());
        done = part.end.max(start);
    }
    changed.push_str(&text[done..]);
    (changed, after)
}

fn restyled(words: &RichText, parts: &[Part], next: Option<&TextStyle>, styled: Option<&RichText>) -> RichText {
    let mut words = words.clone();
    let mut order: Vec<&Part> = parts.iter().collect();
    order.sort_by_key(|part| (part.start, part.end));
    let (mut done, mut added, mut gone) = (0, 0, 0);
    for part in order {
        let start = part.start.max(done);
        let end = part.end.max(start);
        let at = start + added - gone;
        words.replace(at..end + added - gone, &part.with);
        if let Some(next) = next {
            words.restyle(at..at + part.with.len(), |style| *style = next.clone());
        }
        if let Some(styled) = styled.filter(|styled| styled.text() == part.with) {
            words.restyle_as(at, styled);
        }
        (done, added, gone) = (end, added + part.with.len(), gone + end - start);
    }
    words
}

fn is_word(letter: char) -> bool {
    letter.is_alphanumeric() || letter == '_'
}

fn word_touching(text: &str, index: usize) -> Option<Span> {
    let ends = words(text).map(|(start, word)| (start, start + word.len()));
    let mut touching = ends.filter(|(start, end)| (*start..=*end).contains(&index));
    touching.find(|(start, end)| text[*start..*end].contains(is_word)).map(|(start, end)| Span::new(start, end))
}

fn matches(text: &str, wanted: &str, whole_words: bool) -> Vec<Span> {
    let apart = |start: usize, end: usize| {
        !text[..start].chars().next_back().is_some_and(is_word) && !text[end..].chars().next().is_some_and(is_word)
    };
    let found = text.match_indices(wanted).map(|(start, found)| (start, start + found.len()));
    found.filter(|(start, end)| !whole_words || apart(*start, *end)).map(|(start, end)| Span::new(start, end)).collect()
}

fn pick_words(text: &str, spans: &mut [Span]) -> Option<bool> {
    if spans.iter().all(|span| !span.is_empty()) {
        return None;
    }
    let mut picked = false;
    for span in spans.iter_mut().filter(|span| span.is_empty()) {
        if let Some(word) = word_touching(text, span.caret) {
            (*span, picked) = (word, true);
        }
    }
    Some(picked)
}

fn next_match(found: &[Span], spans: &[Span]) -> (Option<Span>, Option<Span>) {
    let after = spans.first().map_or(0, Span::end);
    let mut free = found.iter().filter(|found| !spans.iter().any(|span| span.meets(found)));
    (free.clone().find(|found| found.start() >= after).copied(), free.next().copied())
}

impl<M: Clone + 'static> Ui<M> {
    pub(super) fn sites(&self, index: usize, content: &InputContent) -> Vec<(usize, InputContent)> {
        let own = self.layout.nodes[index].id;
        let mut linked: Vec<(usize, InputContent)> = self
            .linked
            .iter()
            .filter(|id| **id != own)
            .filter_map(|id| self.input_at(*self.layout.index.get(id)?))
            .collect();
        linked.sort_by_key(|(index, _)| *index);
        linked.insert(0, (index, content.clone()));
        linked
    }

    fn input_at(&self, index: usize) -> Option<(usize, InputContent)> {
        let node = &self.layout.nodes[index];
        match &node.content {
            Content::Input(content) if !node.disabled && !content.masked => Some((index, content.clone())),
            _ => None,
        }
    }

    fn group(&self, index: usize, content: &InputContent) -> Vec<(usize, InputContent)> {
        if content.group.is_none() || content.masked {
            return Vec::new();
        }
        let same = |at: usize| self.input_at(at).filter(|(_, other)| other.group == content.group);
        (index + 1..self.layout.nodes.len()).chain(0..index).filter_map(same).collect()
    }

    pub(super) fn spans_at(&self, index: usize, content: &InputContent) -> Vec<Span> {
        self.spans(self.layout.nodes[index].id, &content.text.text)
    }

    pub(super) fn has_several(&self, index: usize, content: &InputContent) -> bool {
        let sites = self.sites(index, content);
        sites.len() > 1 || sites.iter().any(|(at, content)| self.spans_at(*at, content).len() > 1)
    }

    pub(super) fn unlink(&mut self) {
        for id in std::mem::take(&mut self.linked) {
            if let Some(edit) = self.edits.get_mut(&id) {
                edit.keep_main();
            }
            self.undrawn = true;
        }
    }

    pub(super) fn leave_field(&mut self, next: Option<NodeId>) {
        if self.focus == next {
            return;
        }
        self.unlink();
        self.composing = None;
        if let Some(edit) = self.focus.and_then(|left| self.edits.get_mut(&left)) {
            edit.keep_main();
        }
    }

    pub(super) fn drop_cursors(&mut self) -> bool {
        if let Some((index, content)) = self.focused_input()
            && self.has_several(index, &content)
        {
            let id = self.layout.nodes[index].id;
            let main = self.spans_at(index, &content)[0];
            self.place_caret(id, main.caret, main.anchor);
            return true;
        }
        let dropped = self.marked.as_mut().is_some_and(|marked| !std::mem::take(&mut marked.others).is_empty());
        self.undrawn |= dropped;
        dropped
    }

    pub(super) fn adds_cursor(&self, index: usize, content: &InputContent) -> bool {
        let Some((focused, first)) = self.focused_input().filter(|_| self.modifiers.alt && !self.modifiers.shift)
        else {
            return false;
        };
        let linkable = content.group.is_some() && content.group == first.group && !first.masked;
        !content.masked && (focused == index || linkable)
    }

    pub(super) fn toggle_cursor(&mut self, index: usize, content: &InputContent, under: usize) {
        let id = self.layout.nodes[index].id;
        let focused = self.focus == Some(id);
        if !focused && !self.linked.contains(&id) {
            self.link(id, vec![Span::at(under)]);
            return;
        }
        let mut spans = self.spans_at(index, content);
        match spans.iter().position(|span| *span == Span::at(under)) {
            Some(place) if spans.len() > 1 => drop(spans.remove(place)),
            Some(_) if !focused => {
                self.linked.retain(|linked| *linked != id);
                self.undrawn = true;
                return;
            }
            Some(_) => {}
            None => spans.insert(0, Span::at(under)),
        }
        self.place_all(id, spans);
    }

    fn link(&mut self, id: NodeId, spans: Vec<Span>) {
        self.linked.push(id);
        self.place_all(id, spans);
    }

    pub(super) fn select_next(&mut self, index: usize, content: &InputContent) -> bool {
        if content.masked {
            return false;
        }
        if let Some(picked) = self.pick_words_at(index, content) {
            return picked;
        }
        let id = self.layout.nodes[index].id;
        let text = &content.text.text;
        let mut spans = self.spans_at(index, content);
        let wanted = &text[spans[0].start()..spans[0].end()];
        let (after, first) = next_match(&matches(text, wanted, self.whole_words), &spans);
        if let Some(found) = after {
            spans.insert(0, found);
            self.place_all(id, spans);
            self.reveals_caret = true;
            return true;
        }
        for (other, content) in self.group(index, content) {
            let other_id = self.layout.nodes[other].id;
            let linked = self.linked.contains(&other_id);
            let mut taken = if linked { self.spans_at(other, &content) } else { Vec::new() };
            let (_, found) = next_match(&matches(&content.text.text, wanted, self.whole_words), &taken);
            if let Some(found) = found {
                taken.insert(0, found);
                if linked {
                    self.place_all(other_id, taken)
                } else {
                    self.link(other_id, taken)
                }
                if self.fits_in_view(other_id) {
                    self.scroll_into_view(other_id);
                }
                self.show_caret_in(other_id);
                return true;
            }
        }
        if let Some(found) = first {
            spans.insert(0, found);
            self.place_all(id, spans);
            self.reveals_caret = true;
        }
        true
    }

    pub(super) fn select_matches(&mut self, index: usize, content: &InputContent) -> bool {
        if content.masked || self.pick_words_at(index, content) == Some(false) {
            return false;
        }
        let id = self.layout.nodes[index].id;
        let text = &content.text.text;
        let main = self.spans_at(index, content)[0];
        let wanted = &text[main.start()..main.end()];
        let mut spans = matches(text, wanted, self.whole_words);
        spans.insert(0, main);
        self.place_all(id, spans);
        for (other, content) in self.group(index, content) {
            let found = matches(&content.text.text, wanted, self.whole_words);
            let other = self.layout.nodes[other].id;
            if !found.is_empty() {
                self.linked.retain(|linked| *linked != other);
                self.link(other, found);
            }
        }
        true
    }

    fn pick_words_at(&mut self, index: usize, content: &InputContent) -> Option<bool> {
        let mut answer = None;
        for (at, content) in self.sites(index, content) {
            let mut spans = self.spans_at(at, &content);
            if let Some(picked) = pick_words(&content.text.text, &mut spans) {
                answer = Some(answer.unwrap_or(false) || picked);
                self.place_all(self.layout.nodes[at].id, spans);
            }
        }
        self.whole_words |= answer == Some(true);
        answer
    }

    pub(super) fn mark_matches(&mut self, all: bool) -> bool {
        let Some(marked) = self.marked.as_ref().filter(|marked| marked.together.is_none()) else { return false };
        let Some(text) = self.layout.get(marked.id()).and_then(|node| node.text()).map(str::to_owned) else {
            return false;
        };
        let mut spans = marked.spans();
        if spans.iter().any(|span| text.get(span.start()..span.end()).is_none()) {
            return false;
        }
        let picked = pick_words(&text, &mut spans);
        self.whole_words |= picked == Some(true);
        if picked != Some(false) && (all || picked.is_none()) {
            let found = matches(&text, &text[spans[0].start()..spans[0].end()], self.whole_words);
            if all {
                spans.extend(found);
            } else if let (Some(found), _) | (None, Some(found)) = next_match(&found, &spans) {
                spans.insert(0, found);
            }
        }
        if let Some(marked) = self.marked.as_mut() {
            marked.place(spans);
        }
        self.undrawn = true;
        if !all {
            self.show_mark();
        }
        picked != Some(false)
    }

    fn show_mark(&mut self) {
        let Some((id, caret)) = self.marked.as_ref().map(|marked| (marked.id(), marked.caret())) else { return };
        self.reveal(id, |ui, index| {
            let rect = ui.layout.nodes[index].content_rect();
            let Some(view) = ui.text_view(index) else { return rect };
            let (number, along) = view.place(caret);
            let line = &view.lines[number];
            Rect::new(rect.x + along, rect.y + line.top, 0.0, line.height)
        });
    }

    pub(super) fn change_all(&mut self, works: Vec<Work>) -> Response<M> {
        let (works, still): (Vec<Work>, Vec<Work>) =
            works.into_iter().partition(|work| work.parts.iter().any(Part::does_something));
        for Work { index, after, .. } in still {
            if let Some(after) = after {
                self.place_all(self.layout.nodes[index].id, after);
            }
        }
        for work in &works {
            self.settle_trial(self.layout.nodes[work.index].id);
        }
        let typing = works.iter().flat_map(|work| &work.parts).all(Part::is_letter);
        let goes_on = |work: &Work| {
            let edit = self.edits.get(&self.layout.nodes[work.index].id);
            edit.is_some_and(|edit| edit.typed_to == Some(work.parts[0].start))
        };
        let goes_on = typing && works.iter().all(goes_on);
        if !goes_on {
            self.edit_step += 1;
        }
        let step = self.edit_step;
        let mut messages = Vec::new();
        self.reveals_caret |= !works.is_empty();
        for Work { index, content, parts, after: ends, styled } in works {
            let node = &self.layout.nodes[index];
            let id = node.id;
            let change = node.handlers.as_ref().and_then(|handlers| handlers.change.clone());
            let text = &content.text.text;
            let words = RichText::of(text, content.text.spans.as_ref().filter(|_| content.rich));
            let was = Was { words, spans: self.spans(id, text), step };
            let (changed, after) = applied(text, &parts);
            let rich = node.handlers.as_ref().and_then(|handlers| handlers.rich.clone()).filter(|_| content.rich);
            let next = self.edits.get(&id).and_then(|edit| edit.next.clone());
            let rich = rich.map(|rich| (rich, restyled(&was.words, &parts, next.as_ref(), styled.as_ref())));
            let edited = node.handlers.as_ref().and_then(|handlers| handlers.edited.clone());
            let edit = self.edit_mut(id);
            if changed != **text {
                edit.try_out(text, was.spans.clone());
            }
            let after = joined(ends.unwrap_or(after));
            let edits = edited.map(|edited| (edited, told(&parts, &after)));
            let edit = self.place_edited(id, after);
            if !goes_on {
                edit.undone.push(was);
                edit.shorten(UNDO_DEPTH);
            }
            edit.redone.clear();
            edit.typed_to = typing.then_some(edit.caret);
            edit.offer(text, &changed);
            if let Some((edited, edits)) = edits {
                self.act(edited(&edits), &mut messages);
            }
            if let Some(change) = change {
                self.act(change(&changed), &mut messages);
            }
            if let Some((rich, words)) = rich {
                self.act(rich(&words), &mut messages);
            }
        }
        Response { messages, consumed: true }
    }

    /// With nothing picked it's for what's typed next.
    pub(super) fn restyle(&mut self, sites: Vec<(usize, InputContent)>, change: &Restyle) -> Response<M> {
        let mut messages = Vec::new();
        self.edit_step += 1;
        for (index, content) in sites.into_iter().filter(|(_, content)| content.rich) {
            let node = &self.layout.nodes[index];
            let (id, text) = (node.id, &content.text.text);
            let rich = node.handlers.as_ref().and_then(|handlers| handlers.rich.clone());
            let was = RichText::of(text, content.text.spans.as_ref());
            let spans = self.spans(id, text);
            let step = self.edit_step;
            self.settle_trial(id);
            let edit = self.edit_mut(id);
            if spans.iter().all(Span::is_empty) {
                let now = edit.next.clone().unwrap_or_else(|| was.style_of(spans[0].caret..spans[0].caret));
                edit.next = Some(change.next(&now));
                continue;
            }
            let mut words = was.clone();
            let parts: Vec<_> = spans.iter().map(|span| span.start()..span.end()).collect();
            words.change(&parts, change);
            if words == was {
                continue;
            }
            edit.undone.push(Was { words: was, spans, step });
            edit.shorten(UNDO_DEPTH);
            edit.redone.clear();
            edit.typed_to = None;
            edit.offer(text, text);
            if let Some(rich) = rich {
                self.act(rich(&words), &mut messages);
            }
        }
        Response { messages, consumed: true }
    }

    pub(super) fn restyle_picked(&mut self, change: &Restyle) -> Response<M> {
        self.refresh();
        let Some((index, content)) = self.menu_input().or_else(|| self.focused_input()) else {
            return Response::ignored();
        };
        self.restyle(self.sites(index, &content), change)
    }

    pub(super) fn tell_selection(&mut self, messages: &mut Vec<M>) {
        let Some((index, content)) = self.focused_input() else {
            self.told_selection = None;
            return;
        };
        let node = &self.layout.nodes[index];
        let Some(told) = node.handlers.as_ref().and_then(|handlers| handlers.selected.clone()) else { return };
        let id = node.id;
        let (caret, anchor) = self.ends(id, &content.text.text);
        let now = Selected { anchor, caret, next: self.edits.get(&id).and_then(|edit| edit.next.clone()) };
        if self.told_selection.as_ref().is_none_or(|(known, before)| *known != id || *before != now) {
            self.told_selection = Some((id, now.clone()));
            self.act(told(&now), messages);
        }
    }

    pub(super) fn step_history(&mut self, index: usize, again: bool) -> Response<M> {
        let id = self.layout.nodes[index].id;
        for id in self.edits.keys().copied().collect::<Vec<NodeId>>() {
            self.settle_trial(id);
        }
        // With nothing to take back here, it's for what the field is in, such as a document.
        let Some(step) = self.edits.get(&id).and_then(|edit| edit.next_step(again)) else { return Response::ignored() };
        let same = |id: &NodeId| self.edits.get(id).and_then(|edit| edit.next_step(again)) == Some(step);
        let fields: Vec<usize> =
            (0..self.layout.nodes.len()).filter(|index| same(&self.layout.nodes[*index].id)).collect();
        let mut messages = Vec::new();
        for index in fields {
            self.step_field(index, again, &mut messages);
        }
        Response { messages, consumed: true }
    }

    fn step_field(&mut self, index: usize, again: bool, messages: &mut Vec<M>) {
        let node = &self.layout.nodes[index];
        let Content::Input(content) = &node.content else { return };
        let id = node.id;
        let change = node.handlers.as_ref().and_then(|handlers| handlers.change.clone());
        let edited = node.handlers.as_ref().and_then(|handlers| handlers.edited.clone());
        let rich = node.handlers.as_ref().and_then(|handlers| handlers.rich.clone()).filter(|_| content.rich);
        let words = RichText::of(&content.text.text, content.text.spans.as_ref().filter(|_| content.rich));
        let text = content.text.text.to_string();
        let spans = self.spans(id, &text);
        let edit = self.edit_mut(id);
        let (from, onto) =
            if again { (&mut edit.redone, &mut edit.undone) } else { (&mut edit.undone, &mut edit.redone) };
        let Some(was) = from.pop() else { return };
        onto.push(Was { words, spans, step: was.step });
        edit.offer(&text, was.words.text());
        let edits = edited.filter(|_| text != was.words.text());
        let edits = edits.map(|edited| (edited, told(&[difference(&text, was.words.text())], &was.spans)));
        self.place_all(id, was.spans);
        self.reveals_caret = true;
        if let Some((edited, edits)) = edits {
            self.act(edited(&edits), messages);
        }
        if let Some(change) = change {
            self.act(change(was.words.text()), messages);
        }
        if let Some(rich) = rich {
            self.act(rich(&was.words), messages);
        }
    }

    fn in_order(&self, sites: &[(usize, InputContent)]) -> Vec<(usize, usize, Span)> {
        let mut all: Vec<(usize, usize, Span)> = Vec::new();
        for (site, (index, content)) in sites.iter().enumerate() {
            all.extend(self.spans_at(*index, content).into_iter().enumerate().map(|(place, span)| (site, place, span)));
        }
        all.sort_by_key(|(site, _, span)| (sites[*site].0, span.start()));
        all
    }

    pub(super) fn picked_text(&self, sites: &[(usize, InputContent)]) -> String {
        let all = self.in_order(sites).into_iter().filter(|(_, _, span)| !span.is_empty());
        let pieces: Vec<&str> = all.map(|(site, _, span)| &sites[site].1.text.text[span.start()..span.end()]).collect();
        pieces.join("\n")
    }

    /// The same with its styles, for as long as all of it is from fields that have any.
    pub(super) fn picked_styles(&self, sites: &[(usize, InputContent)]) -> Option<RichText> {
        if sites.iter().any(|(_, content)| !content.rich) {
            return None;
        }
        let picked = self.in_order(sites).into_iter().filter(|(_, _, span)| !span.is_empty());
        let mut all: Option<RichText> = None;
        for (site, _, span) in picked {
            let content = &sites[site].1.text;
            let piece = RichText::of(&content.text, content.spans.as_ref()).slice(span.start()..span.end());
            all = Some(match all {
                Some(before) => {
                    let mut words = before.and("\n");
                    let start = words.text().len();
                    words = words.and(piece.text());
                    words.restyle_as(start, &piece);
                    words
                }
                None => piece,
            });
        }
        all
    }

    pub(super) fn paste_works(
        &self,
        sites: Vec<(usize, InputContent)>,
        pasted: &str,
        styled: Option<RichText>,
    ) -> Vec<Work> {
        let order = self.in_order(&sites);
        let lines: Vec<&str> = pasted.lines().collect();
        let shared = order.len() > 1 && lines.len() == order.len();
        let mut works: Vec<Work> = Vec::new();
        for (site, (index, content)) in sites.into_iter().enumerate() {
            let part = |(place, span): (usize, Span)| {
                let mine = order.iter().position(|(other, at, _)| (*other, *at) == (site, place));
                let with = mine.filter(|_| shared).map_or(pasted, |line| lines[line]);
                Part::over(&span, &cleaned(with, &content))
            };
            let parts = self.spans_at(index, &content).into_iter().enumerate().map(part).collect();
            works.push(Work { index, content, parts, after: None, styled: styled.clone() });
        }
        works
    }

    /// What a host's own field had done to it, done at every cursor. That field only knows of the main one, so what
    /// changed is worked out from how it was selected. None if it changed somewhere else.
    pub(super) fn typed_everywhere(
        &self,
        index: usize,
        content: &InputContent,
        changed: &str,
        caret: usize,
    ) -> Option<Vec<Work>> {
        let text = &content.text.text;
        let main = self.spans_at(index, content)[0];
        let rest = changed.get(caret..)?;
        let end = text.len().checked_sub(rest.len()).filter(|end| *end >= main.end())?;
        if text.get(end..)? != rest {
            return None;
        }
        let before = changed[..caret].char_indices().zip(text[..main.start()].chars());
        let head = before.take_while(|((_, one), other)| one == other).last();
        let head = head.map_or(0, |((at, letter), _)| at + letter.len_utf8());
        let with = &changed[head..caret];
        let back = text[head..main.start()].graphemes(true).count();
        let on = text[main.end()..end].graphemes(true).count();
        let part = |text: &str, span: Span| {
            let start = text[..span.start()].grapheme_indices(true).rev().take(back).last();
            let end = text[span.end()..].graphemes(true).take(on).map(str::len).sum::<usize>() + span.end();
            Part { start: start.map_or(span.start(), |(start, _)| start), end, with: with.to_owned() }
        };
        let work = |(index, content): (usize, InputContent)| {
            let spans = self.spans_at(index, &content);
            let parts = spans.into_iter().map(|span| part(&content.text.text, span)).collect();
            Work { index, content, parts, after: None, styled: None }
        };
        Some(self.sites(index, content).into_iter().map(work).collect())
    }

    /// What each cursor of a field has selected, from the top down, or the text that's selected outside one.
    pub fn selections(&mut self) -> Vec<String> {
        self.refresh();
        let Some((index, content)) = self.focused_input() else { return self.marked_text().into_iter().collect() };
        let sites = self.sites(index, &content);
        let text = |(site, _, span): (usize, usize, Span)| sites[site].1.text.text[span.start()..span.end()].to_owned();
        self.in_order(&sites).into_iter().map(text).collect()
    }

    pub(super) fn word_or_all(text: &str, under: usize, count: u32) -> Span {
        let (start, end) = if count == 2 { word_round(text, under) } else { (0, text.len()) };
        Span::new(start, end)
    }
}
