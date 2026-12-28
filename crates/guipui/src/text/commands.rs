//! What keys do in text, by name.

use std::sync::{Arc, LazyLock};

use crate::command::{Command, CommandInfo};
use crate::event::Shortcut;
use crate::platform::is_apple;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    Start,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextCommand {
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    SelectNext,
    SelectMatches,
    Move(Motion),
    Select(Motion),
    Delete(Motion),
    CursorAbove,
    CursorBelow,
    NewLine,
    Bold,
    Italic,
    Underline,
    // The rest are only for fields of code.
    Indent,
    Outdent,
    Comment,
    LineAbove,
    LineBelow,
    MoveLinesUp,
    MoveLinesDown,
    CopyLinesUp,
    CopyLinesDown,
    DeleteLines,
    SelectLine,
    Close,
}

type Row = (TextCommand, &'static str, &'static str, &'static str, &'static str);

const COMMANDS: [Row; 52] = {
    use Motion::*;
    use TextCommand::*;
    [
        (Undo, "text.undo", "Undo", "cmd+z, ctrl+z", "ctrl+z"),
        (Redo, "text.redo", "Redo", "shift+cmd+z, ctrl+shift+z, cmd+y, ctrl+y", "ctrl+y, ctrl+shift+z"),
        (Cut, "text.cut", "Cut", "cmd+x, ctrl+x", "ctrl+x, shift+delete"),
        (Copy, "text.copy", "Copy", "cmd+c, ctrl+c", "ctrl+c"),
        (Paste, "text.paste", "Paste", "cmd+v, ctrl+v", "ctrl+v"),
        (SelectAll, "text.select_all", "Select all", "cmd+a", "ctrl+a"),
        (SelectNext, "text.select_next", "Select next match", "cmd+d, ctrl+d", "ctrl+d"),
        (SelectMatches, "text.select_matches", "Select every match", "shift+cmd+l, ctrl+shift+l", "ctrl+shift+l"),
        (Move(Left), "text.left", "Left", "left, ctrl+b", "left"),
        (Move(Right), "text.right", "Right", "right, ctrl+f", "right"),
        (Move(Up), "text.up", "Up", "up", "up"),
        (Move(Down), "text.down", "Down", "down", "down"),
        (Move(WordLeft), "text.word_left", "Word left", "alt+left, ctrl+left", "ctrl+left, alt+left"),
        (Move(WordRight), "text.word_right", "Word right", "alt+right, ctrl+right", "ctrl+right, alt+right"),
        (Move(LineStart), "text.line_start", "Start of line", "cmd+left, home, ctrl+a", "home"),
        (Move(LineEnd), "text.line_end", "End of line", "cmd+right, end, ctrl+e", "end"),
        (Move(Start), "text.start", "Start of text", "cmd+up, cmd+home", "ctrl+home"),
        (Move(End), "text.end", "End of text", "cmd+down, cmd+end", "ctrl+end"),
        (Select(Left), "text.select_left", "Select left", "shift+left", "shift+left"),
        (Select(Right), "text.select_right", "Select right", "shift+right", "shift+right"),
        (Select(Up), "text.select_up", "Select up", "shift+up", "shift+up"),
        (Select(Down), "text.select_down", "Select down", "shift+down", "shift+down"),
        (
            Select(WordLeft),
            "text.select_word_left",
            "Select word left",
            "alt+shift+left, ctrl+shift+left",
            "ctrl+shift+left, alt+shift+left",
        ),
        (
            Select(WordRight),
            "text.select_word_right",
            "Select word right",
            "alt+shift+right, ctrl+shift+right",
            "ctrl+shift+right, alt+shift+right",
        ),
        (
            Select(LineStart),
            "text.select_line_start",
            "Select to start of line",
            "shift+cmd+left, shift+home",
            "shift+home",
        ),
        (Select(LineEnd), "text.select_line_end", "Select to end of line", "shift+cmd+right, shift+end", "shift+end"),
        (
            Select(Start),
            "text.select_start",
            "Select to start of text",
            "shift+cmd+up, shift+cmd+home",
            "ctrl+shift+home",
        ),
        (Select(End), "text.select_end", "Select to end of text", "shift+cmd+down, shift+cmd+end", "ctrl+shift+end"),
        (Delete(Left), "text.delete_left", "Delete left", "backspace, shift+backspace", "backspace, shift+backspace"),
        (Delete(Right), "text.delete_right", "Delete right", "delete", "delete"),
        (
            Delete(WordLeft),
            "text.delete_word_left",
            "Delete word left",
            "alt+backspace, ctrl+backspace",
            "ctrl+backspace, alt+backspace",
        ),
        (
            Delete(WordRight),
            "text.delete_word_right",
            "Delete word right",
            "alt+delete, ctrl+delete",
            "ctrl+delete, alt+delete",
        ),
        (Delete(LineStart), "text.delete_to_line_start", "Delete to start of line", "cmd+backspace", "none"),
        (Delete(LineEnd), "text.delete_to_line_end", "Delete to end of line", "cmd+delete, ctrl+k", "none"),
        (CursorAbove, "text.cursor_above", "Add cursor above", "alt+cmd+up, ctrl+alt+up", "ctrl+alt+up"),
        (CursorBelow, "text.cursor_below", "Add cursor below", "alt+cmd+down, ctrl+alt+down", "ctrl+alt+down"),
        (NewLine, "text.new_line", "New line", "enter, shift+enter", "enter, shift+enter"),
        (Bold, "text.bold", "Bold", "cmd+b", "ctrl+b"),
        (Italic, "text.italic", "Italic", "cmd+i", "ctrl+i"),
        (Underline, "text.underline", "Underline", "cmd+u", "ctrl+u"),
        (Indent, "text.indent", "Indent", "tab, cmd+]", "tab, ctrl+]"),
        (Outdent, "text.outdent", "Outdent", "shift+tab, cmd+[", "shift+tab, ctrl+["),
        (Comment, "text.comment", "Comment lines", "cmd+/, ctrl+/", "ctrl+/"),
        (LineBelow, "text.line_below", "New line below", "cmd+enter", "ctrl+enter"),
        (LineAbove, "text.line_above", "New line above", "shift+cmd+enter", "ctrl+shift+enter"),
        (MoveLinesUp, "text.move_lines_up", "Move lines up", "alt+up", "alt+up"),
        (MoveLinesDown, "text.move_lines_down", "Move lines down", "alt+down", "alt+down"),
        (CopyLinesUp, "text.copy_lines_up", "Copy lines up", "alt+shift+up", "alt+shift+up"),
        (CopyLinesDown, "text.copy_lines_down", "Copy lines down", "alt+shift+down", "alt+shift+down"),
        (DeleteLines, "text.delete_lines", "Delete lines", "shift+cmd+k", "ctrl+shift+k"),
        (SelectLine, "text.select_line", "Select line", "cmd+l", "ctrl+l"),
        (Close, "", "Close", "escape", "escape"),
    ]
};

static USUAL: LazyLock<Vec<(TextCommand, Vec<Shortcut>)>> = LazyLock::new(|| {
    let read = |words: &str| words.split(", ").filter_map(|words| words.parse().ok()).collect();
    COMMANDS.iter().map(|row| (row.0, read(if is_apple() { row.3 } else { row.4 }))).collect()
});

impl TextCommand {
    pub fn all() -> impl Iterator<Item = TextCommand> {
        COMMANDS.iter().filter(|row| !row.1.is_empty()).map(|row| row.0)
    }

    fn row(self) -> &'static Row {
        COMMANDS.iter().find(|row| row.0 == self).unwrap_or(&COMMANDS[COMMANDS.len() - 1])
    }

    pub fn name(self) -> &'static str {
        self.row().1
    }

    pub fn title(self) -> &'static str {
        self.row().2
    }

    pub fn named(name: &str) -> Option<TextCommand> {
        TextCommand::all().find(|command| command.name() == name)
    }

    pub fn shortcuts(self) -> &'static [Shortcut] {
        USUAL.iter().find(|(command, _)| *command == self).map_or(&[], |(_, shortcuts)| shortcuts)
    }

    pub fn only_for_code(self) -> bool {
        use TextCommand::*;
        matches!(self, Indent | Outdent | Comment | LineAbove | LineBelow | MoveLinesUp | MoveLinesDown)
            || matches!(self, CopyLinesUp | CopyLinesDown | DeleteLines | SelectLine)
    }

    pub fn infos() -> Vec<CommandInfo> {
        let info = |command: TextCommand| {
            let named = Command::<()>::simple(command.name(), "", ()).title(command.title());
            let shortcuts = command.shortcuts().iter();
            let named = match command.shortcuts().first() {
                Some(first) => shortcuts.skip(1).fold(named.shortcut(*first), |named, also| named.also(*also)),
                None => named,
            };
            named.info()
        };
        TextCommand::all().map(info).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SeenKey {
    pub shortcut: Shortcut,
    /// What it did, by the name of the command. None if it typed something, moved the focus or did nothing.
    pub command: Option<Arc<str>>,
}
