//! What an application asks for as it changes, which may be about something it's only about to show.

use std::ops::Range;

use crate::geometry::Axis;
use crate::ui::Ui;

#[derive(Clone, Debug)]
pub enum Wish {
    Focus(String),
    Show(String),
    Select(String, Range<usize>),
    Offset(String, f64),
    Along(String, Axis, f64),
    Row(String, usize),
    Cell(String, usize, usize),
    Start(String),
    End(String),
}

impl<M: Clone + 'static> Ui<M> {
    /// Does it to what's there now, and once more to the next interface if that comes before anything else happens.
    pub(super) fn wish(&mut self, wish: Wish) -> bool {
        let done = self.grant(&wish);
        self.wishes.push(wish);
        done
    }

    /// What handlers wished for waits until what they changed is there.
    pub(super) fn grant_asked(&mut self) {
        for wish in std::mem::take(&mut self.asked) {
            self.grant(&wish);
        }
    }

    /// One press can give several messages, each shown by itself, and only the last may show what's wished for.
    pub(super) fn grant_shown(&mut self) {
        let mut asked = std::mem::take(&mut self.asked);
        asked.retain(|wish| !self.grant(wish));
        self.asked = asked;
    }

    fn show_now(&mut self, key: &str) -> bool {
        let id = self.layout().find(key).map(|node| node.id);
        if let Some(id) = id {
            self.scroll_into_view(id);
        }
        id.is_some()
    }

    pub(super) fn grant(&mut self, wish: &Wish) -> bool {
        match wish {
            Wish::Focus(key) => self.focus_key_now(key),
            Wish::Show(key) => self.show_now(key),
            Wish::Select(key, part) => self.select_now(key, part.clone()),
            Wish::Offset(key, offset) => self.scroll_to_now(key, *offset),
            Wish::Along(key, axis, offset) => self.scroll_to_axis_now(key, *axis, *offset),
            Wish::Row(key, row) => self.scroll_to_row_now(key, *row),
            Wish::Cell(key, row, column) => {
                self.scroll_to_row_now(key, *row) && self.scroll_to_column_now(key, *column)
            }
            Wish::Start(key) => self.scroll_all(key, -1.0),
            Wish::End(key) => self.scroll_all(key, 1.0),
        }
    }
}
