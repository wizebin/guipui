use guipui::command::Typed;
use guipui::event::Shortcut;
use guipui_macros::Typed;
use serde_json::{Value as Json, json};

use crate::json::{quoted, schema};

pub(crate) const READ: &str = "ui_read";
pub(crate) const FIND: &str = "ui_find";
pub(crate) const ACT: &str = "ui_act";
pub(crate) const SET_TEXT: &str = "ui_set_text";
pub(crate) const PRESS_KEYS: &str = "ui_press_keys";
pub(crate) const WAIT: &str = "ui_wait";
pub(crate) const PICTURE: &str = "ui_picture";
pub(crate) const PROFILE: &str = "ui_profile";

#[derive(Typed)]
pub(crate) struct Read {
    /// Only this element and what's in it, by id, with all of its text.
    pub id: Option<String>,
    /// The line to start from, for the next part of a long outline.
    #[typed(default = 0)]
    pub start: usize,
    #[typed(min = 1, max = 1000, default = 200)]
    pub limit: usize,
    /// Also what's behind an open dialog, though it can't be used until the dialog goes.
    #[typed(default = false)]
    pub behind: bool,
}

#[derive(Typed)]
pub(crate) struct Find {
    /// As in the outline, like "button" or "text input".
    pub role: Option<String>,
    /// Words that are in its name, text, value or description, in any case.
    pub words: Option<String>,
    #[typed(default = 0)]
    pub start: usize,
    #[typed(min = 1, max = 200, default = 50)]
    pub limit: usize,
}

#[derive(Typed)]
pub(crate) struct Act {
    /// The element's id in the outline.
    pub id: String,
    /// One of press, focus, set_value, increment, decrement, expand, collapse, submit, open_menu, dismiss, show,
    /// scroll, scroll_to_row, or an action the element lists as its own. Or click or double_click, for what only a
    /// pointer can do, as on a canvas.
    pub action: String,
    /// For set_value.
    pub value: Option<f32>,
    /// For scroll_to_row, counted from 0.
    pub row: Option<usize>,
    /// For click and double_click, how far right of the element's left edge. Its middle, unless x and y are
    /// given. Units are the pixels of a picture at scale 1.
    pub x: Option<f32>,
    /// For click and double_click, how far below the element's top edge.
    pub y: Option<f32>,
    /// For scroll, how far right.
    #[typed(default = 0.0)]
    pub across: f32,
    /// For scroll, how far down.
    #[typed(default = 0.0)]
    pub down: f32,
}

#[derive(Typed)]
pub(crate) struct SetText {
    pub id: String,
    /// Replaces everything in it.
    pub text: String,
    /// Presses Enter afterwards.
    #[typed(default = false)]
    pub submit: bool,
}

#[derive(Typed)]
pub(crate) struct PressKeys {
    /// Pressed in order, like "tab", "ctrl+s", "shift+left" or "f2". On a Mac, "cmd" is the command key.
    #[typed(default = Vec::new())]
    pub keys: Vec<String>,
    /// Typed after them, into whatever has focus.
    pub text: Option<String>,
}

#[derive(Typed)]
pub(crate) struct Wait {
    /// Until these words are somewhere in the interface.
    pub words: Option<String>,
    /// Until these words are nowhere in it.
    pub gone: Option<String>,
    /// With no words given, it waits for anything to change.
    #[typed(min = 0, max = 60, default = 10.0)]
    pub seconds: f32,
}

#[derive(Typed)]
pub(crate) struct Picture {
    /// Pixels to each unit of the interface.
    #[typed(min = 0.25, max = 2, default = 1.0)]
    pub scale: f32,
}

#[derive(Typed)]
pub(crate) struct Profile {
    /// One of start, which forgets anything recorded before, report, or stop, which reports too.
    pub action: String,
}

fn tool(name: &str, title: &str, description: &str, input: Json, reads: bool) -> Json {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": input,
        "annotations": { "readOnlyHint": reads, "destructiveHint": !reads, "openWorldHint": false },
    })
}

pub(crate) fn built_in(read_only: bool) -> Vec<Json> {
    let mut tools = vec![
        tool(
            ACT,
            "Use an element",
            if read_only {
                "Scrolls: action is show, scroll or scroll_to_row. Nothing else is allowed."
            } else {
                "Does something to one element, as a person at the window would, and says what changed."
            },
            schema(&Act::shape()),
            read_only,
        ),
        tool(
            FIND,
            "Find elements",
            "Lists the elements with a role or some words in them. Rows of a long list that are far out of view \
             aren't there until it's scrolled.",
            schema(&Find::shape()),
            true,
        ),
        tool(
            PICTURE,
            "See the window",
            "A picture of the interface. Passwords and private parts are covered.",
            schema(&Picture::shape()),
            true,
        ),
        tool(
            PROFILE,
            "Time the interface",
            "Finds what's slow. Start it, use the interface, then ask for the report: work per frame, time by phase, \
             each component's renders and why, and the slowest frames.",
            schema(&Profile::shape()),
            true,
        ),
        tool(
            READ,
            "Read the interface",
            "The interface as an outline, a line to an element: role, name, [id], then its state. Start with this.",
            schema(&Read::shape()),
            true,
        ),
        tool(
            WAIT,
            "Wait",
            "Waits for words to come or go, or for anything to change, and says what changed.",
            schema(&Wait::shape()),
            true,
        ),
    ];
    if !read_only {
        tools.push(tool(
            PRESS_KEYS,
            "Press keys",
            "Presses keys, then types. Use the other tools where they will do. Copying and pasting aren't allowed.",
            schema(&PressKeys::shape()),
            false,
        ));
        tools.push(tool(
            SET_TEXT,
            "Fill in text",
            "Replaces the text in a field, and says what changed.",
            schema(&SetText::shape()),
            false,
        ));
    }
    tools
}

pub(crate) fn is_built_in(name: &str) -> bool {
    [READ, FIND, ACT, SET_TEXT, PRESS_KEYS, WAIT, PICTURE, PROFILE].contains(&name)
}

pub(crate) fn shortcut(words: &str) -> Result<Shortcut, String> {
    words.parse().map_err(|_| format!("there's no key called {}", quoted(words, 40)))
}

#[cfg(test)]
mod tests {
    use super::shortcut;
    use guipui::event::{Key, Shortcut};

    #[test]
    fn keys_are_read_as_people_write_them() {
        assert_eq!(shortcut("Ctrl+Shift+S"), Ok(Shortcut::new(Key::Character('s')).control().shift()));
        assert_eq!(shortcut("ctrl++"), Ok(Shortcut::new(Key::Character('+')).control()));
        assert_eq!((shortcut("F2"), shortcut("f")), (Ok(Key::Function(2).into()), Ok(Key::Character('f').into())));
        assert!(shortcut("hyper+k").is_err() && shortcut("bogus").is_err() && shortcut("").is_err());
    }
}
