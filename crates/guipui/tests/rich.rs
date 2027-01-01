use guipui::access::{AccessAction, Role};
use guipui::component::{Cx, component};
use guipui::element::{Element, TextContent, column, input, rich, row, text};
use guipui::event::{Event, Key, Modifiers};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::Color;
use guipui::paint::image::Textures;
use guipui::style::Align;
use guipui::text::TextMeasure;
use guipui::text::fonts::Fonts;
use guipui::text::rich::{RichText, TextStyle};
use guipui::ui::layout::Content;
use guipui::ui::{Options, Ui};

const RED: Color = Color::srgb(1.0, 0.0, 0.0);
const HEBREW: &str = "\u{5e9}\u{5dc}\u{5d5}\u{5dd}";

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("fonts/ComicNeue-Bold.ttf").to_vec());
    fonts
}

fn content(element: Element<()>) -> TextContent {
    let mut ui = Ui::new(Size::new(4000.0, 4000.0), element);
    match &ui.layout().nodes[0].content {
        Content::Text(content) => content.clone(),
        _ => panic!("not text"),
    }
}

fn bold() -> TextStyle {
    TextStyle::new().bold()
}

#[test]
fn a_line_is_as_tall_as_its_largest_words_and_they_share_a_baseline() {
    let fonts = fonts();
    let mixed = content(rich(RichText::from("small ").styled("LARGE", TextStyle::new().size(40)).and(" small\nlast")));
    let lines = fonts.lines(&mixed, f32::INFINITY);
    assert_eq!(lines.len(), 2);
    assert!((lines[0].height - 40.0).abs() < 0.01 && (lines[1].height - 16.0).abs() < 0.01, "{lines:?}");
    let plain = fonts.measure(&content(text("last")), f32::INFINITY).height;
    let whole = fonts.measure(&mixed, f32::INFINITY).height;
    assert!(whole > 40.0 + plain && whole < 40.0 * 1.2 + plain * 1.3, "{whole}");
    assert!((lines[1].top + lines[1].height - whole).abs() < 0.1, "the last line ends where the text does");
    let (small, large) = (lines[0].caret(2), lines[0].caret(8));
    assert_eq!(small.1, 16.0, "a caret is as tall as the letters beside it");
    assert_eq!(large, (lines[0].top, lines[0].height));
    assert!(small.0 > large.0 && small.0 + small.1 < large.0 + large.1);
}

#[test]
fn only_what_changes_the_letters_has_them_measured_afresh() {
    let fonts = fonts();
    let width = |style: TextStyle| {
        fonts.measure(&content(rich(RichText::from("some ").styled("words", style))), f32::INFINITY).width
    };
    let plain = fonts.measure(&content(text("some words")), f32::INFINITY).width;
    assert_eq!(width(TextStyle::new().color(RED).underline()), plain);
    assert!(width(TextStyle::new().size(30)) > plain * 1.3);
}

#[test]
fn underlines_strikes_and_highlights_are_drawn_with_the_words() {
    let fonts = fonts();
    let marked = TextStyle::new().underline().strike().highlight(RED);
    let words = content(rich(RichText::from("plain ").styled("marked words here", marked).and(" plain")));
    let placed = fonts.place(&words, f32::INFINITY, Point::ZERO, 2.0, None, None);
    assert_eq!((placed.behind.len(), placed.over.len()), (1, 2));
    let line = &fonts.lines(&words, f32::INFINITY)[0];
    let under = placed.over[0].0;
    assert!((under.x - line.along(6)).abs() < 0.6 && (under.right() - line.along(23)).abs() < 0.6);
    assert!(under.y > line.baseline && placed.over[1].0.y < line.baseline);
    let wrapped = fonts.place(&words, 100.0, Point::ZERO, 2.0, None, None);
    assert!(wrapped.behind.len() > 1, "each line has its own");
}

#[test]
fn a_shadow_of_coloured_words_is_all_in_its_own_colour() {
    let words =
        rich(RichText::from("a ").styled("b", TextStyle::new().color(RED))).shadow(Color::BLACK, Point::new(1.0, 1.0));
    let mut ui: Ui<()> = Ui::new(Size::new(100.0, 40.0), words);
    let colored: Vec<bool> = ui
        .display_list()
        .iter()
        .filter_map(|command| match command {
            guipui::paint::display::DrawCommand::Text { content, .. } => {
                Some(content.spans.as_ref().is_some_and(|spans| spans.iter().any(|span| span.style.color.is_some())))
            }
            _ => None,
        })
        .collect();
    assert_eq!(colored, [false, true]);
}

#[test]
fn where_spans_meet_the_later_has_the_last_word_and_keeps_the_rest() {
    let mut words = RichText::from("one two three");
    words.style(0..7, bold());
    words.style(4..13, TextStyle::new().color(RED));
    let styles: Vec<_> =
        words.spans().iter().map(|span| (span.part.clone(), span.style.weight, span.style.color)).collect();
    assert_eq!(styles, [(0..4, Some(700), None), (4..7, Some(700), Some(RED)), (7..13, None, Some(RED))]);
    assert_eq!(words.style_of(4..7), bold().color(RED));
    assert_eq!(words.style_of(0..13), TextStyle::new(), "nothing is true of all of it");
    assert_eq!(words.style_of(0..5).weight, Some(700));
}

#[test]
fn styles_go_with_their_words_as_the_text_is_edited() {
    let mut words = RichText::from("one ").styled("two", bold()).and(" three");
    let shown = |words: &RichText| {
        words.spans().iter().map(|span| words.text()[span.part.clone()].to_owned()).collect::<Vec<String>>()
    };
    words.replace(0..3, "a longer");
    assert_eq!((words.text(), shown(&words)), ("a longer two three", vec!["two".to_owned()]));
    words.replace(12..12, "!");
    assert_eq!(shown(&words), ["two!"], "typing carries on in the same style");
    words.replace(9..9, "x");
    assert_eq!(shown(&words), ["two!"], "but not before it");
    words.replace(8..11, "");
    assert_eq!((words.text(), shown(&words)), ("a longerwo! three", vec!["wo!".to_owned()]));
    words.replace(0..99, "");
    assert_eq!((words.text(), words.spans().len()), ("", 0));
}

#[test]
fn typing_after_a_link_is_not_part_of_it() {
    let mut words = RichText::new().styled("here", TextStyle::new().link("somewhere"));
    words.replace(4..4, " and on");
    assert_eq!(words.spans()[0].part, 0..4);
    words.replace(2..2, "a");
    assert_eq!(words.spans()[0].part, 0..5, "inside it is");
}

#[test]
fn a_style_can_be_taken_from_part_of_a_stretch() {
    let mut words = RichText::new().styled("abcdef", bold().color(RED));
    words.restyle(2..4, |style| style.weight = None);
    assert_eq!(words.style_of(2..4), TextStyle::new().color(RED));
    assert_eq!((words.style_of(0..2), words.style_of(4..6)), (bold().color(RED), bold().color(RED)));
    words.restyle(0..6, |style| style.color = None);
    assert_eq!(words.spans().iter().map(|span| span.part.clone()).collect::<Vec<_>>(), [0..2, 4..6]);
}

#[test]
fn words_read_from_the_right_have_their_carets_there() {
    let fonts = fonts();
    let words = content(text(format!("ab {HEBREW} cd")));
    let line = &fonts.lines(&words, f32::INFINITY)[0];
    assert!(!line.leftward, "the first letter decides the paragraph");
    let (first, last) = (line.letter_at(3).expect("a letter").clone(), line.letter_at(9).expect("a letter").clone());
    assert!(first.leftward && first.left > last.left, "it's read from its right");
    assert_eq!(line.along(3), first.right());
    assert_eq!(line.nearest(first.right() - 0.1), 3);
    assert_eq!(line.nearest(first.left + 0.1), 5);
    assert_eq!(line.stretches(3, 11).len(), 1);
    let across = line.stretches(0, 5);
    assert_eq!(across.len(), 2, "what's selected in reading order can be apart on the screen: {across:?}");
    let whole = &fonts.lines(&content(text(HEBREW)), 300.0)[0];
    assert!(whole.leftward && whole.right() > 299.0, "it starts from the right: {whole:?}");
}

fn page(cx: &mut Cx, starts_as: &&'static str) -> Element<()> {
    let value = cx.state("value", || starts_as.to_string());
    let keep = value.setter();
    column()
        .pad(10)
        .child(input(value.get().clone()).key("field").width(200).on_change(move |text| keep.set(text.to_owned())))
}

#[test]
fn an_arrow_goes_the_way_it_points() {
    let mut ui = Ui::new(Size::new(220.0, 60.0), component(page, HEBREW)).with_measure(fonts());
    ui.focus_key("field");
    let caret = |ui: &mut Ui<()>| ui.caret_area().expect("it's being typed in").x;
    ui.handle(Event::Key(Key::Home));
    let start = caret(&mut ui);
    assert!(start > 150.0, "a field of it starts at the right: {start}");
    ui.handle(Event::Key(Key::Left));
    let next = caret(&mut ui);
    assert!(next < start, "{next} {start}");
    ui.handle(Event::Key(Key::Right));
    assert_eq!(caret(&mut ui), start);
    ui.handle(Event::Key(Key::Left));
    ui.handle(Event::Key(Key::Backspace));
    let left = ui.typing().expect("it's being typed in").text;
    assert_eq!(left, HEBREW[2..], "backspace takes the letter before");
    ui.handle(Event::Modifiers(Modifiers { shift: true, ..Modifiers::NONE }));
    ui.handle(Event::Key(Key::Left));
    assert_eq!(ui.selection().as_deref(), Some(&HEBREW[2..4]));
}

#[test]
fn text_cut_short_keeps_its_styles_on_the_right_words() {
    let fonts = fonts();
    let words = rich(RichText::from("Current managers and ").styled("owners", TextStyle::new().color(RED)));
    let middle = content(words.truncate_middle());
    let placed = fonts.place(&middle, 140.0, Point::ZERO, 1.0, None, None);
    let red = placed.glyphs.iter().filter(|glyph| glyph.color == Some(RED)).count();
    assert_eq!(red, 6, "all of the last word, and none of the rest");
}

#[test]
fn it_draws() {
    let Some(path) = std::env::var_os("GUIPUI_RICH_SHOT") else { return };
    let fonts = fonts();
    if let Some(also) = std::env::var_os("GUIPUI_RICH_FONT") {
        fonts.load(std::fs::read(also).expect("a font"));
    }
    let words = RichText::from("Some words are ")
        .styled("larger", TextStyle::new().size(34))
        .and(", some ")
        .styled("red", TextStyle::new().color(RED))
        .and(", some ")
        .styled("struck out", TextStyle::new().strike())
        .and(" and some are ")
        .styled("links to elsewhere", TextStyle::new().underline().color(Color::hex(0x3b_82f6)))
        .and(", with ")
        .styled("a highlight that wraps on to the next line", TextStyle::new().highlight(Color::hex(0xff_e27a)))
        .and(format!(". {HEBREW} {HEBREW}, 123."));
    let page = column().size(420, 220).pad(16).gap(12).background(Color::WHITE);
    let page = page
        .child(rich(words).color(Color::BLACK))
        .child(text(format!("{HEBREW} {HEBREW} abc {HEBREW}")).width(380).color(Color::BLACK));
    let mut ui: Ui<()> = Ui::new(Size::new(420.0, 220.0), page).with_measure(fonts.clone());
    ui.render(2.0, &fonts, &Textures::new()).save_png(path).expect("the picture saves");
}

fn icon(key: &str) -> Element<String> {
    column().key(key).size(20, 24)
}

fn shown(ui: &mut Ui<String>, key: &str) -> Rect {
    ui.layout().find(key).unwrap_or_else(|| panic!("no {key}")).rect
}

fn in_words(width: f32, words: Element<String>) -> Ui<String> {
    let page = column().align(Align::Start).child(words.key("words"));
    Ui::new(Size::new(width, 300.0), page).with_measure(fonts())
}

#[test]
fn elements_lie_among_the_words_and_wrap_with_them() {
    let words = || text("Press ").child(icon("one")).child(" and then ").child(icon("two")).child(" to go on");
    let mut wide = in_words(600.0, words());
    let (one, two, whole) = (shown(&mut wide, "one"), shown(&mut wide, "two"), shown(&mut wide, "words"));
    assert_eq!((one.width, one.height, one.y), (20.0, 24.0, two.y));
    assert!(one.x > 30.0 && two.x > one.right() + 40.0 && whole.right() > two.right() + 30.0, "{one:?} {two:?}");
    assert!((whole.height - 24.0).abs() < 0.5, "the line grows to hold them: {whole:?}");
    let mut narrow = in_words(120.0, words());
    let (one, two) = (shown(&mut narrow, "one"), shown(&mut narrow, "two"));
    assert!(two.y >= one.bottom(), "{one:?} {two:?}");
    let said = &wide.access_tree().into_iter().find(|node| node.key.as_deref() == Some("words")).unwrap().name;
    assert_eq!(said, "Press  and then  to go on");
}

#[test]
fn an_element_among_words_that_grows_moves_the_rest() {
    let chip = |cx: &mut Cx, _: &()| -> Element<()> {
        let wide = cx.state("wide", || false);
        let widen = wide.setter();
        row().key("chip").size(if *wide.get() { 80 } else { 20 }, 10).on_press(widen.set(true))
    };
    let words = text("a ").child(component(chip, ())).child(" b ").child(row().key("after").size(5, 5));
    let mut ui: Ui<()> = Ui::new(Size::new(400.0, 100.0), words).with_measure(fonts());
    let at = |ui: &mut Ui<()>, key: &str| ui.layout().find(key).expect("it's there").rect;
    let (chip, before) = (at(&mut ui, "chip"), at(&mut ui, "after").x);
    ui.click(chip.center());
    assert!((at(&mut ui, "after").x - before - 60.0).abs() < 1.0);
}

#[test]
fn an_element_in_what_was_cut_is_not_shown() {
    let words = text("Some words that go on ").child(icon("cut")).truncate().width(80);
    let mut ui = in_words(300.0, words);
    assert!(ui.layout().find("cut").is_none());
    let words = text("Some words that go on and on ").child(icon("kept")).truncate_middle().width(120);
    let kept = shown(&mut in_words(300.0, words), "kept");
    assert!(kept.right() <= 121.0 && kept.x > 80.0, "{kept:?}");
}

#[test]
fn words_put_in_words_join_them() {
    let words = content(text("Some ").child(text("bold").weight(700).color(RED)).child(" ones"));
    assert_eq!(&*words.text, "Some bold ones");
    let spans = words.spans.expect("it's particular");
    assert_eq!((spans.len(), spans[0].part.clone()), (1, 5..9));
    assert_eq!(spans[0].style, bold().color(RED));
}

fn linked() -> Element<String> {
    let style = TextStyle::new().link("over there").underline();
    let words = RichText::from("Go and look ").styled("at the ", style.clone()).styled("other side", style.bold());
    rich(words.and(" or ").styled("stay", TextStyle::new().link("here"))).on_link(str::to_owned)
}

#[test]
fn links_are_pressed_where_their_words_are() {
    let mut ui = in_words(130.0, linked());
    let links: Vec<_> = ui.access_tree().into_iter().filter(|node| node.role == Role::Link).collect();
    let names: Vec<&str> = links.iter().map(|link| link.name.as_str()).collect();
    assert_eq!(names, ["at the other side", "stay"]);
    let node = ui.layout().get(links[0].id).expect("it's there");
    assert!(node.pieces.len() > 1, "it goes on to another line");
    let (pieces, whole) = (node.pieces.clone(), node.rect);
    for piece in pieces.iter().filter(|piece| piece.width > 1.0) {
        assert_eq!(ui.click(piece.center()).messages, ["over there"]);
        ui.tick(1.0);
    }
    let beside = Point::new(whole.x + 1.0, whole.y + 1.0);
    if !pieces.iter().any(|piece| piece.contains(beside)) {
        assert!(ui.click(beside).messages.is_empty(), "the words before it aren't the link");
    }
}

#[test]
fn links_are_followed_from_the_keyboard() {
    let options = Options { tab_moves_focus: true, ..Options::default() };
    let mut ui = in_words(400.0, linked()).with_options(options);
    ui.press(Key::Tab);
    ui.press(Key::Tab);
    assert_eq!(ui.activate().messages, ["here"]);
    let id = ui.focused().expect("the link has the focus");
    assert_eq!(ui.perform(id, &AccessAction::Activate).expect("it's a link").messages, ["here"]);
}
