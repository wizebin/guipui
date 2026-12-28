//! What an application asks for as it changes, which may be about something it's only about to show.

use std::ops::Range;

use crate::ui::Ui;

#[derive(Clone)]
pub(super) enum Wish {
    Focus(String),
    Select(String, Range<usize>),
    Offset(String, f32),
    Row(String, usize),
    Start(String),
    End(String),
}

impl<M: Clone> Ui<M> {
    /// Does it to what's there now, and once more to the next interface if that comes before anything else happens.
    pub(super) fn wish(&mut self, wish: Wish) -> bool {
        let done = self.grant(&wish);
        self.wishes.push(wish);
        done
    }

    pub(super) fn grant(&mut self, wish: &Wish) -> bool {
        match wish {
            Wish::Focus(key) => self.focus_key_now(key),
            Wish::Select(key, part) => self.select_now(key, part.clone()),
            Wish::Offset(key, offset) => self.scroll_to_now(key, *offset),
            Wish::Row(key, row) => self.scroll_to_row_now(key, *row),
            Wish::Start(key) => self.scroll_all(key, -1.0),
            Wish::End(key) => self.scroll_all(key, 1.0),
        }
    }
}
