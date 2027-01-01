use std::ops::Range;

use guipui::element::{Each, Element, MotionInput, Part, TextContent, Truncate, column, text};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::display::DrawCommand;
use guipui::paint::image::Textures;
use guipui::paint::{Color, Pose, Transform};
use guipui::platform::Preferences;
use guipui::text::TextMeasure;
use guipui::text::fonts::Fonts;
use guipui::text::rich::{Spans, TextSpan, TextStyle};
use guipui::ui::Ui;

const ROOM: Size = Size { width: 300.0, height: 200.0 };
const STEP: f32 = 0.1;

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("../../guipui-window/fonts/Inter.ttf").to_vec());
    // Some of these letters are only in the system's.
    fonts.load_system_fonts();
    fonts
}

/// One after the other, each comes up and is there.
fn rise(input: &MotionInput, part: Part) -> Pose {
    let left = 1.0 - ((input.age - part.at as f32 * STEP) / STEP).clamp(0.0, 1.0);
    let moved = Transform::NONE.moved((0.0, left * 20.0)).faded(1.0 - left);
    if left > 0.0 { moved.into() } else { moved.settled() }
}

fn drawn(words: &str, each: Each) -> Ui<()> {
    let root = column().child(text(words).font_size(40).motion_each(each, rise));
    let mut ui = Ui::new(ROOM, root).with_measure(fonts());
    ui.display_list();
    ui
}

fn parts(ui: &mut Ui<()>) -> Vec<String> {
    let part = |command: &DrawCommand| match command {
        DrawCommand::Text { content, part: Some(part), .. } => Some(content.text[part.clone()].to_string()),
        _ => None,
    };
    ui.display_list().iter().filter_map(part).collect()
}

#[test]
fn a_text_is_taken_apart_where_it_can_be() {
    let apart = |words: &str, each: Each| parts(&mut drawn(words, each));
    assert_eq!(apart("To be", Each::Letter), ["T", "o ", "b", "e"]);
    assert_eq!(apart("To  be,\nor", Each::Word), ["To  ", "be,", "or"]);
    assert_eq!(apart("To be\nor not", Each::Line), ["To be", "or not"]);
    assert_eq!(apart("سلام hi", Each::Letter), ["سلام ", "h", "i"], "a script that joins holds together");
    assert_eq!(apart("  ab cd", Each::Word), ["  ab ", "cd"]);
    assert!(apart(" ", Each::Letter).is_empty());
}

#[test]
fn its_parts_are_where_they_are_in_the_whole() {
    let fonts = fonts();
    for words in ["AVATAR office", "سلام عليكم"] {
        let content = TextContent { size: 64.0, ..TextContent::new(words) };
        let place = |part: Option<Range<usize>>| {
            let placed = fonts.place(&content, f32::INFINITY, Point::ZERO, 1.0, None, part.as_ref());
            placed.glyphs.iter().map(|glyph| (glyph.x, glyph.y)).collect::<Vec<_>>()
        };
        let mut whole = place(None);
        let mut apart: Vec<_> =
            words.char_indices().flat_map(|(at, letter)| place(Some(at..at + letter.len_utf8()))).collect();
        whole.sort_unstable();
        apart.sort_unstable();
        assert!(!whole.is_empty());
        assert_eq!(apart, whole);
    }
}

#[test]
fn each_moves_in_turn_and_it_is_plain_text_once_they_rest() {
    let mut ui = drawn("abc", Each::Letter);
    assert!(ui.animating());
    ui.tick(STEP * 1.5);
    let opacities: Vec<f32> = ui
        .display_list()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::PushTransform { opacity, .. } => Some(*opacity),
            _ => None,
        })
        .skip(1)
        .collect();
    assert_eq!(opacities.len(), 3);
    assert!(opacities[0] == 1.0 && (0.4..0.6).contains(&opacities[1]) && opacities[2] == 0.0, "{opacities:?}");
    ui.tick(1.0);
    assert!(!ui.animating());
    assert!(parts(&mut ui).is_empty());
}

#[test]
fn less_motion_has_them_there_at_once() {
    let mut ui = drawn("abc", Each::Letter);
    let less = Preferences { less_motion: true, ..ui.preferences() };
    ui.set_preferences(less);
    assert!(parts(&mut ui).is_empty() && !ui.animating());
}

#[test]
fn what_is_round_it_still_cuts_it() {
    let page = || -> Element<()> {
        let title = text("ab").font_size(40).motion_each(Each::Letter, |_: &MotionInput, part: Part| {
            Transform::NONE.moved((0.0, 60.0 * part.at as f32)).settled()
        });
        column().child(column().height(50).clip().child(title.color(Color::WHITE)))
    };
    let mut ui = Ui::new(ROOM, page()).with_measure(fonts());
    let picture = ui.render(1.0, &fonts(), &Textures::new());
    let lit = |area: Rect| {
        let (left, top) = (area.x as u32, area.y as u32);
        (top..area.bottom() as u32).any(|y| (left..area.right() as u32).any(|x| picture.pixel(x, y)[0] > 100))
    };
    assert!(lit(Rect::new(0.0, 0.0, 24.0, 50.0)));
    assert!(!lit(Rect::new(0.0, 51.0, 300.0, 100.0)), "the second is below what shows");
}

#[test]
fn they_come_one_after_the_other_however_many_there_are() {
    for of in [1, 2, 12] {
        let each = |along: f32| (0..of).map(|at| Part { at, of }.in_turn(along, 3.0)).collect::<Vec<f32>>();
        assert!(each(0.0).iter().all(|part| *part == 0.0) && each(1.0).iter().all(|part| *part == 1.0));
        assert!(each(0.5).is_sorted_by(|one, next| one >= next));
    }
}

#[test]
fn what_is_cut_in_the_middle_has_its_last_words_moved_and_not_others() {
    let words = "The quick brown fox jumps over the lazy dog and then runs away";
    let content = TextContent { size: 24.0, truncate: Truncate::Middle, ..TextContent::new(words) };
    let fonts = fonts();
    let lines = fonts.lines(&content, 300.0);
    let place = |part: Option<Range<usize>>| {
        fonts.place(&content, 300.0, Point::ZERO, 1.0, None, part.as_ref()).glyphs.iter().map(|glyph| glyph.x).collect()
    };
    let whole: Vec<i32> = place(None);
    let last: Vec<i32> = place(Some(words.len() - 4..words.len()));
    assert_eq!(last, whole[whole.len() - 4..]);
    let apart: Vec<i32> = lines[0].letters.iter().flat_map(|letter| place(Some(letter.part.clone()))).collect();
    assert_eq!(apart, whole);
}

#[test]
fn a_shadow_fades_as_one_with_its_letters() {
    let half = |_: &MotionInput, _: Part| Transform::NONE.faded(0.5).settled();
    let title = text("ab").font_size(40).shadow(Color::BLACK, Point::new(2.0, 2.0)).motion_each(Each::Letter, half);
    let mut ui: Ui<()> = Ui::new(ROOM, column().child(title)).with_measure(fonts());
    let list = ui.display_list();
    let layers = list.iter().filter(|command| matches!(command, DrawCommand::PushLayer(layer) if layer.opacity == 0.5));
    assert_eq!(layers.count(), 2);
}

#[test]
fn a_part_that_fades_has_a_layer_no_larger_than_it_needs() {
    let half = |_: &MotionInput, _: Part| Transform::NONE.faded(0.5).settled();
    let title = text("a long title").font_size(20).shadow(Color::BLACK, Point::new(2.0, 2.0));
    let root = column().child(title.motion_each(Each::Letter, half));
    let mut ui: Ui<()> = Ui::new(ROOM, root).with_measure(fonts());
    let list = ui.display_list();
    let areas = list.iter().filter_map(|command| match command {
        DrawCommand::PushLayer(layer) => Some(layer.area.width),
        _ => None,
    });
    let areas: Vec<f32> = areas.collect();
    assert!(areas.len() == 10 && areas.iter().all(|width| *width < 40.0), "{areas:?}");
}

#[test]
fn it_looks_the_same_in_parts_as_at_rest() {
    let fonts = fonts();
    let marked = TextStyle::new().highlight(Color::srgb(0.0, 0.0, 1.0)).underline();
    let words = "  HHH ab";
    let spans = Spans::from(vec![TextSpan::new(0..words.len(), marked)]);
    let shown = |title: Element<()>| {
        let root = column().padding(40).background(Color::WHITE).child(title.color(Color::BLACK));
        Ui::new(ROOM, root).with_measure(fonts.clone()).render(1.0, &fonts, &Textures::new())
    };
    let shadowed = || text(words).font_size(32).shadow(Color::srgb(1.0, 0.0, 0.0), Point::new(-12.0, 3.0));
    let highlighted = || text(words).font_size(32).spans(spans.clone());
    let same = |title: &dyn Fn() -> Element<()>, opacity: f32, each: Each| {
        let apart = move |_: &MotionInput, _: Part| Pose::from(Transform::NONE.faded(opacity));
        let (rest, moving) = (shown(title()), shown(title().motion_each(each, apart)));
        let (width, height) = (ROOM.width as u32, ROOM.height as u32);
        (0..height).all(|y| {
            (0..width)
                .all(|x| rest.pixel(x, y).iter().zip(moving.pixel(x, y)).all(|(one, other)| one.abs_diff(other) < 6))
        })
    };
    for each in [Each::Letter, Each::Word, Each::Line] {
        assert!(same(&shadowed, 1.0, each) && same(&highlighted, 1.0, each), "{each:?}");
        assert!(same(&highlighted, 0.999, each), "{each:?} in layers");
    }
}
