//! The keyboard on a phone's screen types into a copy of the field, and what's done to that is done to ours. It's how it
//! can correct what was typed before, and write what was spoken.

use guipui::id::NodeId;
use guipui::ui::edit::Typing;

use crate::typed::{Typed, between, units};

/// Some words and what's selected of them, in UTF-16.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub text: String,
    pub selected: [u32; 2],
}

#[derive(Default)]
pub struct Mirror {
    pub following: Option<NodeId>,
    one_line: bool,
    agreed: Held,
    /// What the copy last held. It's a while before that's what it was last given.
    seen: Held,
}

/// What the copy is to be told.
pub struct Told {
    pub new: bool,
    pub held: Option<Held>,
}

impl Mirror {
    pub fn follow(&mut self, typing: &Typing) -> Told {
        let new = self.following.replace(typing.id) != Some(typing.id);
        self.one_line = !typing.multiline;
        let ends = [typing.caret.min(typing.anchor), typing.caret.max(typing.anchor)];
        let now = Held { text: typing.text.clone(), selected: ends.map(|end| units(&typing.text, end)) };
        let held = (new || now != self.agreed).then(|| now.clone());
        self.agreed = now;
        Told { new, held }
    }

    /// Whether it was following one. What the copy held may have been a password, so it's to be emptied.
    pub fn stop(&mut self) -> bool {
        self.agreed = Held::default();
        self.following.take().is_some()
    }

    /// What was typed since last asked, and whether Enter was pressed at the end of it.
    pub fn typed(&mut self, now: Held) -> Option<(Typed, bool)> {
        self.following?;
        if now == self.seen {
            return None;
        }
        self.seen = now.clone();
        if now == self.agreed {
            return None;
        }
        let mut typed = between(&self.agreed.text, &now.text, now.selected);
        let entered = self.one_line && typed.with.ends_with('\n');
        if self.one_line {
            typed.with = typed.with.trim_end_matches('\n').replace('\n', " ");
        }
        if entered {
            typed.caret = typed.start + typed.with.len();
            typed.anchor = typed.caret;
        }
        self.agreed = now;
        Some((typed, entered))
    }
}

#[cfg(test)]
mod tests {
    use guipui::element::{Element, input};
    use guipui::geometry::Size;
    use guipui::ui::Ui;

    use super::{Held, Mirror};
    use crate::typed::Typed;

    fn held(text: &str) -> Held {
        let end = text.len() as u32;
        Held { text: text.to_owned(), selected: [end, end] }
    }

    fn following(value: &str) -> Mirror {
        let field: Element<()> = input(value).key("field");
        let mut ui = Ui::new(Size::new(100.0, 100.0), field);
        ui.focus_key("field");
        let mut mirror = Mirror::default();
        let told = mirror.follow(&ui.typing().unwrap());
        assert!(told.new && told.held.unwrap().text == value);
        assert!(mirror.follow(&ui.typing().unwrap()).held.is_none());
        mirror
    }

    #[test]
    fn a_word_is_corrected() {
        let mut mirror = following("teh");
        let (typed, entered) = mirror.typed(held("the ")).unwrap();
        assert_eq!(typed, Typed { start: 1, end: 3, with: "he ".to_owned(), anchor: 4, caret: 4 });
        assert!(!entered && mirror.typed(held("the ")).is_none());
    }

    #[test]
    fn enter_leaves_nothing_in_a_field_of_one_line() {
        let (typed, entered) = following("cat").typed(held("cats\n")).unwrap();
        assert_eq!((typed.with.as_str(), typed.caret, entered), ("s", 4, true));
    }

    #[test]
    fn what_the_copy_held_before_isnt_typed_again() {
        let mut mirror = following("one");
        mirror.typed(held("one two"));
        mirror.agreed = held("");
        assert_eq!(mirror.typed(held("one two")), None, "it hasn't been emptied yet");
        assert_eq!(mirror.typed(held("")), None);
        assert_eq!(mirror.typed(held("a")).unwrap().0.with, "a");
        assert!(mirror.stop() && !mirror.stop());
        assert!(mirror.typed(held("ab")).is_none(), "nothing has the focus");
    }
}
