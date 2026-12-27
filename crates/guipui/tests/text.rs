use guipui::element::{Element, column, row, text};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::Color;
use guipui::text::TextMeasure;
use guipui::text::fonts::Fonts;
use guipui::text::line::TextLine;
use guipui::text::rich::{TextSpan, TextStyle};
use guipui::ui::Ui;
use guipui::ui::layout::Content;

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("fonts/ComicNeue-Bold.ttf").to_vec());
    fonts
}

fn content(element: Element<()>) -> guipui::element::TextContent {
    let mut ui = Ui::new(Size::new(4000.0, 4000.0), element);
    match &ui.layout().nodes[0].content {
        Content::Text(content) => content.clone(),
        _ => panic!("not text"),
    }
}

const NAME: &str = "Current managers and owners";

#[test]
fn text_kept_to_one_line_is_cut_short_with_an_ellipsis() {
    let fonts = fonts();
    let whole = fonts.measure(&content(text(NAME)), f32::INFINITY);
    let cut = content(text(NAME).truncate());
    assert_eq!(&*fonts.fitted_text(&cut, 1000.0), NAME, "text that fits is left alone");
    let shown = fonts.fitted_text(&cut, 120.0);
    assert!(shown.starts_with("Current") && shown.ends_with('…'), "{shown}");
    let size = fonts.measure(&cut, 120.0);
    assert!(size.width <= 120.0 && size.width > 90.0, "{size:?} fills what room there is");
    assert_eq!(size.height, whole.height, "and stays on one line");
}

#[test]
fn text_can_keep_both_its_ends() {
    let fonts = fonts();
    let cut = content(text(NAME).truncate_middle());
    let shown = fonts.fitted_text(&cut, 140.0);
    let (head, tail) = shown.split_once('…').expect("an ellipsis in the middle");
    assert!(NAME.starts_with(head) && NAME.ends_with(tail) && !head.is_empty() && !tail.is_empty(), "{shown}");
    assert!(fonts.measure(&cut, 140.0).width <= 140.0);
}

#[test]
fn text_kept_to_one_line_gives_way_to_what_is_beside_it() {
    let root = column().size(200, 100).child(
        row().key("row").child(text(NAME).key("name").truncate().expand(1)).child(column().key("badge").size(60, 20)),
    );
    let mut ui: Ui<()> = Ui::new(Size::new(200.0, 100.0), root).with_measure(fonts());
    assert_eq!(ui.rect("badge").x, 140.0);
    assert_eq!(ui.rect("name").width, 140.0);
    assert!(ui.rect("row").height < 30.0, "one line tall");
    assert!(matches!(&ui.find("name").unwrap().content, Content::Text(content) if &*content.text == NAME));
}

#[test]
fn text_that_wraps_still_wraps() {
    let fonts = fonts();
    let wrapped = fonts.measure(&content(text(NAME)), 120.0);
    let line = fonts.measure(&content(text(NAME)), f32::INFINITY);
    assert!(wrapped.height > line.height * 1.5);
}

#[test]
fn lines_say_where_a_caret_can_sit_in_each() {
    let fonts = fonts();
    let words = content(text("ab\ncd ef gh\n"));
    let lines = fonts.lines(&words, f32::INFINITY);
    assert_eq!(lines.len(), 3, "an empty last line is still a line");
    let starts = |line: &TextLine| line.letters.iter().map(|letter| letter.part.start).collect::<Vec<_>>();
    assert_eq!((starts(&lines[0]), lines[0].part.clone()), (vec![0, 1], 0..2));
    assert_eq!((starts(&lines[1]), lines[1].part.clone()), ((3..11).collect(), 3..11));
    assert_eq!((lines[2].letters.len(), lines[2].part.clone(), lines[2].along(12)), (0, 12..12, 0.0));
    assert!(lines[1].top > lines[0].top && lines[0].along(2) > lines[0].along(1));
    let narrow = fonts.lines(&words, 30.0);
    assert!(narrow.len() > 3, "{} lines", narrow.len());
    let starts: Vec<usize> = narrow.iter().map(|line| line.part.start).collect();
    assert!(starts.windows(2).all(|pair| pair[0] < pair[1]), "{starts:?}");
}

#[test]
fn hinting_can_change_while_running() {
    let fonts = fonts();
    let ui: Ui<()> = Ui::new(Size::new(200.0, 40.0), text(NAME)).with_measure(fonts.clone());
    let words = content(text(NAME).font_size(13));
    let drawn = || -> Vec<Vec<u8>> {
        fonts
            .place(&words, 200.0, Point::new(0.0, 0.0), 1.0, None)
            .glyphs
            .iter()
            .map(|glyph| glyph.mask.data.clone())
            .collect()
    };
    let hinted = drawn();
    ui.set_hinting(false);
    let plain = drawn();
    assert!(hinted != plain, "letters already drawn are drawn again");
    ui.set_hinting(true);
    assert!(drawn() == hinted);
}

#[test]
fn a_weight_the_font_lacks_stays_in_the_same_font() {
    let fonts = fonts();
    fonts.load(include_bytes!("fonts/Anton-Regular.ttf").to_vec());
    let width = |weight: u16| fonts.measure(&content(text(NAME).weight(weight)), f32::INFINITY).width;
    let own = width(700);
    for weight in [100, 400, 500, 900] {
        assert_eq!(width(weight), own, "{weight}");
    }
}

#[test]
fn only_the_lines_in_view_are_placed_and_parts_keep_their_colours() {
    let fonts = fonts();
    let words: String = (0..200).map(|line| format!("line {line}\n")).collect();
    let red = Color::srgb(1.0, 0.0, 0.0);
    let content = content(text(words).spans([TextSpan::new(7..11, TextStyle::new().color(red))]));
    let place = |seen| fonts.place(&content, f32::INFINITY, Point::ZERO, 1.0, seen).glyphs;
    let (whole, top) = (place(None), place(Some(Rect::new(0.0, 0.0, 200.0, 30.0))));
    assert!(top.len() * 20 < whole.len(), "{} of {}", top.len(), whole.len());
    let colored: Vec<bool> = top.iter().map(|glyph| glyph.color == Some(red)).collect();
    let first = colored.iter().position(|colored| *colored).expect("the second line's first word is in view");
    assert_eq!(colored.iter().filter(|colored| **colored).count(), 4);
    assert!(top[first].y > top[0].y && colored[first..first + 4].iter().all(|colored| *colored));
    let below = place(Some(Rect::new(0.0, 1000.0, 200.0, 30.0)));
    assert!(below.iter().any(|glyph| (1000..1030).contains(&glyph.y)));
}
