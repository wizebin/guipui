use std::ops::Range;

use guipui::element::{Element, column, input, rich, rich_input, text};
use guipui::event::{Event, Key, Modifiers};
use guipui::geometry::{Point, Size};
use guipui::platform::{MemoryClipboard, Platform};
use guipui::text::TextMeasure;
use guipui::text::commands::{Motion, TextCommand};
use guipui::text::fonts::Fonts;
use guipui::text::plugin::Edits;
use guipui::text::rich::{Restyle, RichText, TextStyle};
use guipui::ui::Ui;
use guipui::ui::layout::Content;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Edited(Edits),
    Became(RichText),
    Sent,
}

fn bold() -> TextStyle {
    TextStyle::new().bold()
}

struct Bench {
    ui: Ui<Msg>,
    words: [RichText; 2],
    edits: Vec<Edits>,
    sent: usize,
}

fn field(words: &RichText, key: &str) -> Element<Msg> {
    let field = rich_input(words).key(key).width(200).on_edit(|edits: &Edits| Msg::Edited(edits.clone()));
    field.on_rich_change(|words: &RichText| Msg::Became(words.clone())).enter_submits().on_submit(Msg::Sent)
}

fn page(words: &[RichText; 2]) -> Element<Msg> {
    column().child(field(&words[0], "first")).child(field(&words[1], "second"))
}

impl Bench {
    fn new(first: RichText, second: RichText) -> Bench {
        let words = [first, second];
        let mut ui = Ui::new(Size::new(400.0, 400.0), page(&words));
        ui.set_platform(MemoryClipboard::default());
        Bench { ui, words, edits: Vec::new(), sent: 0 }
    }

    fn hear(&mut self, messages: Vec<Msg>) {
        let place = usize::from(self.ui.focused_key().as_deref() == Some("second"));
        for message in messages {
            match message {
                Msg::Edited(edits) => self.edits.push(edits),
                Msg::Became(words) => self.words[place] = words,
                Msg::Sent => self.sent += 1,
            }
        }
        self.ui.set_root(page(&self.words));
    }

    fn select(&mut self, key: &str, part: Range<usize>) {
        assert!(self.ui.select(key, part));
    }

    fn run(&mut self, command: TextCommand) {
        let messages = self.ui.run_text_command(command).messages;
        self.hear(messages);
    }

    fn handle(&mut self, event: Event) {
        let messages = self.ui.handle(event).messages;
        self.hear(messages);
    }

    fn last_edit(&self) -> &Edits {
        self.edits.last().expect("something was edited")
    }
}

#[test]
fn an_edit_says_what_went_what_came_and_where_the_cursor_is() {
    let mut bench = Bench::new("one two".into(), RichText::new());
    bench.select("first", 4..7);
    bench.handle(Event::Text("x".into()));
    assert_eq!(*bench.last_edit(), Edits::replace(4..7, "x").cursors([(5, 5)]));
    assert_eq!(bench.words[0].text(), "one x");
    bench.run(TextCommand::Delete(Motion::Left));
    assert_eq!(*bench.last_edit(), Edits::replace(4..5, "").cursors([(4, 4)]));
    bench.run(TextCommand::Undo);
    bench.run(TextCommand::Undo);
    assert_eq!(bench.words[0].text(), "one two");
    assert_eq!(*bench.last_edit(), Edits::replace(4..5, "two").cursors([(4, 7)]));
    let before = bench.edits.len();
    let messages = bench.ui.run_text_command(TextCommand::Bold).messages;
    bench.hear(messages);
    assert_eq!(bench.edits.len(), before, "a change of looks isn't an edit");
}

#[test]
fn every_edit_told_of_makes_the_same_text() {
    let mut bench = Bench::new("one two one two\none é one".into(), RichText::new());
    let mut kept = bench.words[0].text().to_owned();
    bench.select("first", 0..3);
    let commands = [
        TextCommand::SelectNext,
        TextCommand::SelectMatches,
        TextCommand::Cut,
        TextCommand::Paste,
        TextCommand::NewLine,
        TextCommand::Undo,
        TextCommand::Undo,
        TextCommand::Redo,
        TextCommand::Undo,
        TextCommand::Delete(Motion::WordRight),
    ];
    for command in commands {
        let before = bench.edits.len();
        bench.run(command);
        for edits in &bench.edits[before..] {
            for (part, with) in edits.replace.iter().rev() {
                kept.replace_range(part.clone(), with);
            }
        }
        assert_eq!(kept, bench.words[0].text(), "after {command:?}");
    }
    assert!(bench.edits.len() >= 6);
}

#[test]
fn a_place_in_the_text_follows_what_is_edited_before_it() {
    let edits = Edits { replace: vec![(2..4, "abcde".into()), (10..10, "z".into())], cursors: None };
    let carried = [0, 2, 3, 4, 9, 10, 12].map(|at| edits.carried(at));
    assert_eq!(carried, [0, 7, 7, 7, 12, 14, 16]);
}

#[test]
fn styles_go_along_with_what_is_copied() {
    let words = RichText::from("a ").styled("bold", bold()).and(" word");
    let mut bench = Bench::new(words, RichText::from("x").styled("y", TextStyle::new().italic()));
    bench.select("first", 1..8);
    bench.run(TextCommand::Copy);
    bench.select("second", 2..2);
    bench.run(TextCommand::Paste);
    let wanted = RichText::from("x").styled("y", TextStyle::new().italic()).and(" ").styled("bold", bold()).and(" w");
    assert_eq!(bench.words[1], wanted, "and nothing of what it's pasted after");
    bench.run(TextCommand::Undo);
    assert_eq!(bench.words[1].text(), "xy");
}

#[test]
fn words_copied_elsewhere_look_like_what_they_follow() {
    let mut bench = Bench::new(RichText::new().styled("bold", bold()), RichText::new());
    let clipboard = MemoryClipboard::default();
    bench.ui.set_platform(clipboard.clone());
    bench.select("first", 0..4);
    bench.run(TextCommand::Copy);
    assert!(clipboard.clone().read_kind("text/html").is_some(), "other applications have the styles too");
    clipboard.clone().write_clipboard("er");
    bench.select("first", 4..4);
    bench.run(TextCommand::Paste);
    assert_eq!(bench.words[0], RichText::new().styled("bolder", bold()));
}

#[test]
fn styles_are_left_out_of_a_plain_field_and_of_its_copies() {
    let page = |words: &str| column::<String>().child(input(words).key("plain").on_change(str::to_owned));
    let mut ui = Ui::new(Size::new(300.0, 100.0), page("plain"));
    let clipboard = MemoryClipboard::default();
    ui.set_platform(clipboard.clone());
    assert!(ui.select("plain", 0..5));
    ui.run_text_command(TextCommand::Copy);
    assert_eq!(clipboard.contents().as_deref(), Some("plain"));
    assert!(clipboard.clone().read_kind("text/html").is_none());
}

#[test]
fn selecting_focuses_shows_and_settles_on_whole_letters() {
    let long = "line\n".repeat(100);
    let page = column::<()>()
        .child(input(long.clone()).key("long").multiline().height(100))
        .child(text("read é this").key("read").selectable())
        .child(input("off").key("off").disabled(true));
    let mut ui = Ui::new(Size::new(300.0, 300.0), page);
    assert!(ui.select("long", 400..404));
    assert_eq!(ui.selection().as_deref(), Some("line"));
    let (area, caret) = (ui.rect("long"), ui.caret_area().expect("it's focused"));
    assert!(area.contains(caret.center()), "{caret:?} is outside {area:?}");
    assert!(ui.select("long", 400..9_000), "past the end is the end");
    assert_eq!(ui.selection().map(|selected| selected.len()), Some(100));
    assert!(ui.select("read", 5..6));
    assert_eq!(ui.marked_text(), Some(String::new()), "half of a letter is none of it");
    assert!(ui.select("read", 5..7));
    assert_eq!(ui.marked_text().as_deref(), Some("é"));
    assert!(!ui.select("off", 0..1) && !ui.select("missing", 0..1));
}

#[test]
fn enter_submits_only_by_itself_and_only_where_asked() {
    let mut bench = Bench::new("hello".into(), RichText::new());
    bench.select("first", 5..5);
    bench.handle(Event::Key(Key::Enter));
    assert_eq!((bench.sent, bench.words[0].text()), (1, "hello"));
    bench.handle(Event::Modifiers(Modifiers { shift: true, ..Modifiers::NONE }));
    bench.handle(Event::Key(Key::Enter));
    bench.handle(Event::Modifiers(Modifiers::NONE));
    assert_eq!((bench.sent, bench.words[0].text()), (1, "hello\n"));
    let mut plain = Ui::new(Size::new(200.0, 100.0), input("a").key("plain").multiline().on_submit(Msg::Sent));
    assert!(plain.select("plain", 1..1));
    assert_eq!(plain.handle(Event::Key(Key::Enter)).messages, [], "it starts another line");
}

fn heights(element: Element<()>, fonts: Option<&Fonts>) -> f32 {
    let mut ui = Ui::new(Size::new(300.0, 900.0), column().child(element.key("words")));
    if let Some(fonts) = fonts {
        ui.set_measure(fonts.clone());
    }
    ui.rect("words").height
}

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("fonts/ComicNeue-Bold.ttf").to_vec());
    fonts
}

#[test]
fn lines_and_paragraphs_are_as_far_apart_as_asked() {
    let fonts = fonts();
    for measure in [None, Some(&fonts)] {
        let tall =
            |words: &str, change: fn(Element<()>) -> Element<()>| heights(change(text(words).font_size(20)), measure);
        let one = tall("a", |words| words);
        assert_eq!(tall("a", |words| words.line_height(3).paragraph_space(50)), one, "one line is as tall as ever");
        assert!((tall("a\nb\nc", |words| words.line_height(2)) - one - 80.0).abs() < 0.01);
        assert!((tall("a\nb\nc", |words| words.line_height(2).paragraph_space(7)) - one - 94.0).abs() < 0.01);
        let wrapped = "word ".repeat(40);
        assert_eq!(tall(&wrapped, |words| words.paragraph_space(9)), tall(&wrapped, |words| words));
        for odd in [|words: Element<()>| words.line_height(f32::NAN), |words: Element<()>| words.line_height(-4)] {
            assert!(measure.is_none() || tall("a\nb", odd).is_finite());
        }
    }
}

#[test]
fn a_field_puts_its_cursor_where_its_lines_are() {
    let page = input::<()>("one\ntwo\nthree").key("field").multiline().width(200).font_size(20);
    let mut ui = Ui::new(Size::new(300.0, 300.0), page.line_height(2).paragraph_space(10));
    ui.set_measure(fonts());
    assert!(ui.select("field", 8..8));
    let (area, caret) = (ui.rect("field"), ui.caret_area().expect("it's focused"));
    assert!((caret.y - area.y - 100.0).abs() < 0.01, "{caret:?}");
    ui.click(Point::new(area.x + 1.0, caret.center().y));
    ui.run_text_command(TextCommand::Select(Motion::LineEnd));
    assert_eq!(ui.selection().as_deref(), Some("three"));
}

#[test]
fn text_edited_a_little_at_a_time_is_laid_out_as_if_it_were_new() {
    let mut words = RichText::from("first line that wraps about here\n\nthe third\r\nשלום עולם\nlast one\n");
    words.style(6..10, TextStyle::new().size(30).bold());
    words.style(30..40, bold());
    let used = fonts();
    let places = [0, 33, 34, 40, 45, 12, 70, 3];
    for (step, place) in places.into_iter().cycle().take(40).enumerate() {
        let at = words.text().floor_char_boundary(place.min(words.text().len()));
        words.replace(at..at, ["a", "\n", "word ", "é"][step % 4]);
        if step % 5 == 0 {
            let part = at..at + 8;
            words.change(std::slice::from_ref(&part), &Restyle::Toggle(TextStyle::new().size(24)));
        }
        let element: Element<()> = rich(words.clone()).line_height(1.5).paragraph_space(6);
        let mut ui = Ui::new(Size::new(180.0, 900.0), element);
        let Content::Text(content) = ui.layout().nodes[0].content.clone() else { unreachable!("it's text") };
        let new = fonts();
        assert_eq!(used.lines(&content, 180.0), new.lines(&content, 180.0), "at step {step}");
        assert_eq!(used.measure(&content, 180.0), new.measure(&content, 180.0));
    }
}
