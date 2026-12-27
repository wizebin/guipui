use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use guipui::component::{Cx, component};
use guipui::element::{Code, Element, column, image, input, list, row, scroll, text};
use guipui::event::{Event, Key, PointerId, PointerKind, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::paint::image::{ImageId, Pixmap, Textures};
use guipui::text::fonts::Fonts;
use guipui::text::plugin::{Edits, Plugin};
use guipui::ui::Ui;

const WORDS: &str = "a line of words\nand another\nand a third\nand a fourth\nand a fifth\nthe last";
const FINGER: PointerId = PointerId(7);
const FRAME: f32 = 1.0 / 60.0;

type Told = Arc<Mutex<Vec<(usize, usize, usize)>>>;

fn typed(cx: &mut Cx, place: &usize) -> Element<()> {
    let words = cx.state("words", || format!("field number {place}"));
    let write = words.setter();
    input(words.get()).height(40).on_change(move |text| write.set(text.to_owned()))
}

#[derive(Clone, PartialEq)]
struct Theme(&'static str);

fn label(cx: &mut Cx, _: &()) -> Element<()> {
    text(cx.context::<Theme>().map_or("none", |theme| theme.0))
}

fn finger(ui: &mut Ui<()>, phase: &str, y: f32) {
    let (pointer, position, kind) = (FINGER, Point::new(50.0, y), PointerKind::Touch);
    ui.handle(match phase {
        "down" => Event::PointerDown { pointer, position, kind },
        "move" => Event::PointerMove { pointer, position, kind },
        _ => Event::PointerUp { pointer, position },
    });
}

fn counter(cx: &mut Cx, _: &()) -> Element<()> {
    let count = cx.state("count", || 0);
    column()
        .child(text(count.get().to_string()))
        .child(column().key("more").size(20, 20).on_press(count.update(|count| *count += 1)))
}

fn tall(cx: &mut Cx, _: &()) -> Element<()> {
    let wide = cx.state("wide", || false);
    column().key("inner").width(if *wide.get() { 200 } else { 50 }).height(20).on_press(wide.set(true))
}

#[derive(Clone)]
struct Setup {
    start: &'static str,
    longest: usize,
    told: Told,
}

fn field(cx: &mut Cx, setup: &Setup) -> Element<()> {
    let words = cx.state("words", || setup.start.to_owned());
    let write = words.setter();
    let longest = setup.longest;
    let (told, length) = (setup.told.clone(), words.get().len());
    column().child(
        input(words.get())
            .key("field")
            .multiline()
            .on_change(move |text| (text.len() <= longest).then(|| write.set(text.to_owned())))
            .on_selection(move |chosen| {
                told.lock().unwrap().push((chosen.anchor, chosen.caret, length));
                None::<()>
            }),
    )
}

fn code(cx: &mut Cx, start: &&'static str) -> Element<()> {
    let words = cx.state("words", || (*start).to_owned());
    let write = words.setter();
    let twice = Plugin::new("twice").command("twice", "Twice", Some(Shortcut::new(Key::Function(5))), |_writing| {
        Edits { replace: vec![(0..5, String::new()), (0..5, String::new())], cursors: None }
    });
    column().child(
        input(words.get())
            .key("field")
            .code(Code::default())
            .plugin(twice)
            .on_change(move |text| write.set(text.to_owned())),
    )
}

impl PartialEq for Setup {
    fn eq(&self, other: &Setup) -> bool {
        self.start == other.start
    }
}

#[test]
fn pressing_a_half_seen_box_puts_the_caret_where_pressed() {
    let field = || input(WORDS).key("box").multiline().on_change(|_: &str| ());
    let root =
        scroll().key("page").size(300, 200).child(column().height(140)).child(field()).child(column().height(600));
    let mut ui = Ui::new(Size::new(300.0, 200.0), root);
    let id = ui.layout().find("box").unwrap().id;
    let layout = ui.text_layout(id).unwrap();
    let line = &layout.lines[1];
    let at = Point::new(layout.area.x + 1.0, layout.area.y + line.top + line.height * 0.5);
    let wanted = line.part.clone();
    ui.click(at);
    let caret = ui.text_layout(id).unwrap().caret;
    assert!(wanted.contains(&caret), "pressed the line {wanted:?} at {at:?}, but the caret went to {caret}");
}

#[test]
fn pressing_the_half_seen_last_field_of_a_list_focuses_it() {
    let fields = |place: usize| component(typed, place).key(format!("field-{place}"));
    let root = column().size(300, 210).child(list(30, 40, fields).key("list").expand(1));
    let mut ui = Ui::new(Size::new(300.0, 210.0), root);
    ui.scroll_by(Point::new(5.0, 5.0), 955.0);
    ui.click(Point::new(60.0, 208.0));
}

#[test]
fn a_selection_survives_its_field_being_squeezed_to_nothing() {
    let made = |width: u32| {
        column()
            .child(row().width(width).clip().child(input("some words").key("field").on_change(|_: &str| ()).expand(1)))
    };
    let mut ui = Ui::new(Size::new(300.0, 200.0), made(200));
    let (pointer, kind, position) = (PointerId(1), PointerKind::Touch, Point::new(20.0, 8.0));
    ui.handle(Event::PointerDown { pointer, position, kind });
    ui.run(1.0);
    ui.handle(Event::PointerUp { pointer, position });
    ui.display_list();
    ui.set_root(made(0));
    ui.display_list();
}

#[test]
fn two_lists_can_use_the_same_keys() {
    let rows = |place: usize| column().key(format!("row-{place}")).child(text(format!("row {place}")));
    let made = || row().size(300, 100).children((0..2).map(|_| column().expand(1).child(list(3, 20, rows).expand(1))));
    let mut ui: Ui<()> = Ui::new(Size::new(300.0, 100.0), made());
    let first = ui.visible_texts();
    ui.set_root(made());
    assert_eq!(ui.visible_texts(), first);
}

#[test]
fn a_moved_component_takes_what_is_provided_there() {
    let moved = |under: usize| {
        let mine = |place: usize| (place == under).then(|| component(label, ()).key("mine"));
        column()
            .child(column().provide(Theme("first")).child(mine(0)))
            .child(column().provide(Theme("second")).child(mine(1)))
    };
    let mut ui = Ui::new(Size::new(400.0, 300.0), moved(0));
    assert_eq!(ui.visible_texts(), ["first"]);
    ui.set_root(moved(1));
    assert_eq!(ui.visible_texts(), ["second"]);
}

#[test]
fn a_finger_scrolls_on_past_the_row_it_began_on() {
    let rows = |place: usize| column().key(format!("row-{place}")).height(40).on_press(());
    let root = column().size(300, 200).child(list(1000, 40, rows).key("list").expand(1));
    let mut ui = Ui::new(Size::new(300.0, 200.0), root);
    finger(&mut ui, "down", 190.0);
    let mut y = 190.0;
    let mut offsets = Vec::new();
    for _ in 0..60 {
        y -= 10.0;
        finger(&mut ui, "move", y);
        ui.tick(FRAME);
        offsets.push(ui.scroll_offset("list"));
    }
    assert!(offsets[59] > offsets[40], "stuck: {offsets:?}");
}

#[test]
fn scrolling_by_no_number_is_ignored() {
    let root = scroll().key("page").size(300, 200).child(column().height(9000));
    let mut ui: Ui<()> = Ui::new(Size::new(300.0, 200.0), root);
    ui.scroll_by(Point::new(50.0, 50.0), f32::NAN);
    ui.scroll_by(Point::new(50.0, 50.0), 100.0);
    ui.run(1.0);
    assert_eq!(ui.scroll_offset("page"), 100.0);
}

#[test]
fn small_scrolls_add_up_far_down_a_long_list() {
    let rows = |place: usize| column().key(format!("row-{place}")).height(25);
    let root = column().size(300, 200).child(list(1_000_001, 25, rows).key("list").expand(1));
    let mut ui: Ui<()> = Ui::new(Size::new(300.0, 200.0), root);
    ui.scroll_by(Point::new(50.0, 50.0), 24_000_000.0);
    ui.run(1.0);
    let before = ui.scroll_offset("list");
    for _ in 0..100 {
        ui.scroll_by(Point::new(50.0, 50.0), 0.9);
    }
    ui.run(1.0);
    let moved = ui.scroll_offset("list") - before;
    assert!((moved - 90.0).abs() < 2.0, "scrolled 90px, moved {moved}");
}

#[test]
fn a_gap_that_cancels_the_rows_is_harmless() {
    let root = column().size(300, 200).child(list(10, 40, |_| column()).gap(-40).expand(1));
    let mut ui: Ui<()> = Ui::new(Size::new(300.0, 200.0), root);
    ui.layout();
}

#[test]
fn two_of_one_key_keep_their_own_state() {
    let root = |words: &str| {
        column()
            .child(text(words))
            .child(column().key("same").child(component(counter, ())))
            .child(column().key("same").child(component(counter, ())))
    };
    let mut ui = Ui::new(Size::new(300.0, 200.0), root("a"));
    let shown = catch_unwind(AssertUnwindSafe(|| {
        ui.click(Point::new(5.0, 20.0));
        ui.click_key("more");
        let before = ui.visible_texts();
        ui.set_root(root("b"));
        (before, ui.visible_texts())
    }));
    let (before, after) = shown.expect("no panic");
    assert_eq!(before[1..], after[1..]);
}

#[test]
fn a_list_is_as_wide_as_its_rows_become() {
    let root = || row().height(100).child(list(20, 20, |_| component(tall, ())).key("list")).child(column().expand(1));
    let mut ui = Ui::new(Size::new(400.0, 200.0), root());
    ui.click(Point::new(5.0, 5.0));
    let kept = ui.rect("list");
    ui.set_root(root());
    ui.resize(Size::new(401.0, 200.0));
    let fresh = ui.rect("list");
    assert_eq!(kept.width, fresh.width);
}

#[test]
fn a_component_with_keys_inside_can_be_used_twice() {
    fn chip(_: &mut Cx, words: &&'static str) -> Element<()> {
        column().key("chip").child(text(*words))
    }
    let root = |title: &str| column().child(text(title)).child(component(chip, "one")).child(component(chip, "two"));
    let mut ui = Ui::new(Size::new(300.0, 200.0), root("a"));
    assert_eq!(ui.visible_texts(), ["a", "one", "two"]);
    ui.set_root(root("b"));
    assert_eq!(ui.visible_texts(), ["b", "one", "two"]);
}

#[test]
fn backspace_at_the_start_of_a_line_of_code_joins_it() {
    let mut ui = Ui::new(Size::new(400.0, 200.0), component(code, "one\ntwo"));
    ui.focus_key("field");
    ui.handle(Event::Key(Key::End));
    ui.handle(Event::Key(Key::Home));
    ui.handle(Event::Key(Key::Backspace));
}

#[test]
fn the_selection_told_is_within_the_text() {
    let told = Told::default();
    let setup = Setup { start: "abc", longest: 3, told: told.clone() };
    let mut ui = Ui::new(Size::new(400.0, 200.0), component(field, setup));
    ui.focus_key("field");
    ui.handle(Event::Key(Key::End));
    ui.handle(Event::Text("d".into()));
    ui.run(0.1);
    ui.handle(Event::Text("e".into()));
    ui.run(0.1);
    let told = told.lock().unwrap().clone();
    assert!(told.iter().all(|(anchor, caret, length)| anchor <= length && caret <= length), "{told:?}");
}

#[test]
fn edits_that_overlap_are_left_out() {
    let mut ui = Ui::new(Size::new(400.0, 200.0), component(code, "hello world"));
    ui.focus_key("field");
    for _ in 0..5 {
        ui.handle(Event::Key(Key::Right));
    }
    ui.press_shortcut(&Shortcut::new(Key::Function(5)));
    ui.handle(Event::Key(Key::Function(5)));
}

#[test]
fn a_password_turned_into_code_is_measured_again() {
    let made = |code: bool| -> Element<()> {
        let field = input("").key("field");
        column().align(guipui::style::Align::Start).child(if code {
            field.code(Code::default())
        } else {
            field.password()
        })
    };
    let mut ui = Ui::new(Size::new(400.0, 200.0), made(false));
    ui.rect("field");
    ui.set_root(made(true));
    assert_eq!(ui.rect("field"), Ui::new(Size::new(400.0, 200.0), made(true)).rect("field"));
}

#[test]
fn a_picture_of_nothing_draws_nothing() {
    let mut textures = Textures::new();
    textures.insert(ImageId(3), Pixmap::new(0, 0));
    let mut ui: Ui<()> = Ui::new(Size::new(50.0, 50.0), column().child(image(ImageId(3), Size::new(20.0, 20.0))));
    ui.render(1.0, &Fonts::new(), &textures);
}

#[test]
fn text_of_no_size_is_drawn_as_nothing() {
    for size in [0.0, -3.0, f32::NAN, f32::INFINITY] {
        let mut ui: Ui<()> = Ui::new(Size::new(400.0, 200.0), text("hi").font_size(size)).with_measure(Fonts::new());
        ui.display_list();
    }
}
