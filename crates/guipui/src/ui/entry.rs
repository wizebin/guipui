//! Typing in an element of the app's own, which says what's in it with a `TextEntry`.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use crate::element::Replaced;
use crate::event::Response;
use crate::geometry::Point;
use crate::platform::Keyboard;
use crate::ui::Ui;
use crate::ui::edit::Typing;

/// About how wide one is, in points.
const A_LETTER: f32 = 9.0;

impl<M: Clone + 'static> Ui<M> {
    pub(super) fn focused_entry(&self) -> Option<usize> {
        self.focused_index().filter(|index| {
            let node = &self.layout.nodes[*index];
            node.entry.is_some() && !node.disabled
        })
    }

    pub(super) fn typing_entry(&self) -> Option<Typing> {
        let index = self.focused_entry()?;
        let node = &self.layout.nodes[index];
        let entry = node.entry.as_ref()?;
        Some(Typing {
            id: node.id,
            text: entry.text.to_string(),
            anchor: entry.anchor,
            caret: entry.caret,
            multiline: entry.multiline,
            masked: false,
            verbatim: false,
            keyboard: Keyboard::Words,
            several: false,
            area: self.shown_rect(index),
        })
    }

    pub(super) fn compose_entry(&mut self, composing: &str) -> Response<M> {
        let node = self.focused_entry().map(|index| &self.layout.nodes[index]);
        let compose = node.and_then(|node| node.handlers.as_ref()?.compose.clone());
        let mut messages = Vec::new();
        if let Some(compose) = compose {
            self.act(compose(composing), &mut messages);
        }
        Response { messages, consumed: true }
    }

    /// How its text is laid out is its own to know, so it's told a letter at a time.
    pub(super) fn slide_in_entry(&mut self, by: Point) -> Response<M> {
        let Some(typing) = self.typing_entry() else { return Response::ignored() };
        let slid = self.slid.unwrap_or_default().x + by.x;
        let steps = (slid / A_LETTER).trunc();
        self.slid = Some(Point::new(slid - steps * A_LETTER, 0.0));
        let steps = steps as isize;
        if steps == 0 {
            return Response::consumed();
        }
        let ends: Vec<usize> =
            typing.text.grapheme_indices(true).map(|(at, _)| at).chain([typing.text.len()]).collect();
        let now = ends.partition_point(|end| *end < typing.caret);
        let caret = ends[now.saturating_add_signed(steps).min(ends.len() - 1)];
        self.replace_in_entry(caret..caret, "", caret, caret)
    }

    pub(super) fn replace_in_entry(
        &mut self,
        part: Range<usize>,
        with: &str,
        anchor: usize,
        caret: usize,
    ) -> Response<M> {
        let Some(node) = self.focused_entry().map(|index| &self.layout.nodes[index]) else {
            return Response::ignored();
        };
        let (Some(entry), Some(handlers)) = (&node.entry, &node.handlers) else { return Response::ignored() };
        if entry.text.get(part.clone()).is_none() {
            return Response::ignored();
        }
        if let Some(replaced) = handlers.replaced.clone() {
            let mut messages = Vec::new();
            let what = Replaced { part, with: with.to_owned(), anchor, caret };
            self.act(replaced(&what), &mut messages);
            return Response { messages, consumed: true };
        }
        let picked = entry.anchor.min(entry.caret)..entry.anchor.max(entry.caret);
        if with.is_empty() || part != picked { Response::ignored() } else { self.typed(with) }
    }
}
