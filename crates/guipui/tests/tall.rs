use guipui::element::{Code, Element, column, input, scroll, text};
use guipui::event::{Event, Key, PointerId, PointerKind, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::text::commands::TextCommand;
use guipui::ui::{Options, Ui};

fn lines(count: usize) -> String {
    (0..count).map(|line| format!("Line {line}")).collect::<Vec<_>>().join("\n")
}

fn page(field: Element<()>) -> Ui<()> {
    let field = field.key("field").on_change(|_| ()).shrink(0);
    let above = column().height(40).shrink(0).child(text("Above").key("above").focusable(true));
    Ui::new(Size::new(300.0, 200.0), scroll().key("page").size(300, 200).child(above).child(field))
}

fn fields() -> [Element<()>; 2] {
    [input(lines(100)).multiline(), input(lines(100)).code(Code::default())]
}

fn down(ui: &mut Ui<()>) -> f32 {
    ui.display_list();
    ui.scroll_of("page").unwrap().offset
}

#[test]
fn a_press_in_text_taller_than_its_view_leaves_it_where_it_is() {
    for field in fields() {
        let mut ui = page(field);
        ui.scroll_to_end("page");
        let end = down(&mut ui);
        assert!(end > 1000.0);
        for _ in 0..3 {
            ui.click(Point::new(60.0, 100.0));
            assert_eq!(down(&mut ui), end);
            let caret = ui.caret_area().unwrap();
            assert!((caret.y..caret.bottom()).contains(&100.0), "{caret:?} is where it was pressed");
            ui.tick(1.0);
        }
        ui.scroll_to_start("page");
        ui.click(Point::new(60.0, 150.0));
        assert_eq!(down(&mut ui), 0.0);
    }
}

#[test]
fn a_finger_in_tall_text_leaves_it_where_it_is() {
    for field in fields() {
        for held in [0.05, 1.0] {
            let mut ui = page(field.clone());
            ui.scroll_to_end("page");
            let end = down(&mut ui);
            let (pointer, position, kind) = (PointerId(1), Point::new(60.0, 100.0), PointerKind::Touch);
            ui.handle(Event::PointerDown { pointer, position, kind });
            ui.tick(held);
            ui.handle(Event::PointerUp { pointer, position });
            assert!(ui.focused().is_some());
            assert_eq!(down(&mut ui), end);
        }
    }
}

#[test]
fn going_back_to_tall_text_by_key_shows_the_caret() {
    for field in fields() {
        let mut ui = page(field);
        ui.set_options(Options { tab_moves_focus: true, ..Options::default() });
        ui.scroll_to_end("page");
        ui.click(Point::new(60.0, 100.0));
        ui.focus_key("above");
        assert_eq!(down(&mut ui), 0.0);
        ui.press(Key::Tab);
        assert_eq!(ui.focused_key().as_deref(), Some("field"));
        assert!(down(&mut ui) > 0.0);
        let caret = ui.caret_area().unwrap();
        assert!(caret.y >= 0.0 && caret.bottom() <= 200.0, "{caret:?}");
    }
}

#[test]
fn a_short_field_half_out_of_view_still_comes_into_it() {
    let field = input("short").key("field").on_change(|_| ()).height(40).shrink(0);
    let blank = || column().height(180).shrink(0);
    let page = scroll().key("page").size(300, 200).child(blank()).child(field).child(blank());
    let mut ui = Ui::new(Size::new(300.0, 200.0), page);
    ui.click(Point::new(60.0, 190.0));
    assert!(ui.rect("field").bottom() <= 200.0);
}

#[test]
fn tall_text_not_yet_written_in_is_shown_from_its_start() {
    for field in fields() {
        let mut ui = page(field);
        ui.focus_key("field");
        assert!(down(&mut ui) <= 40.0);
    }
}

fn select_next(ui: &mut Ui<()>) {
    ui.press_shortcut(&Shortcut::main(Key::Character('d')));
}

fn in_view(ui: &mut Ui<()>) -> bool {
    ui.display_list();
    let caret = ui.caret_area().unwrap();
    caret.y >= 0.0 && caret.bottom() <= 200.0
}

fn far_apart() -> String {
    format!("{}\nneedle\n{}\nneedle\n{}", lines(3), lines(60), lines(60))
}

#[test]
fn the_next_match_and_a_cursor_below_are_scrolled_to() {
    for field in [input(far_apart()).multiline(), input(far_apart()).code(Code::default())] {
        let mut ui = page(field);
        ui.click(Point::new(5.0, 40.0 + 3.5 * 20.0));
        select_next(&mut ui);
        assert_eq!(down(&mut ui), 0.0);
        select_next(&mut ui);
        assert!(in_view(&mut ui) && down(&mut ui) > 1000.0);
        let there = down(&mut ui);
        select_next(&mut ui);
        assert_eq!(down(&mut ui), there, "there are no more");

        ui.scroll_to_start("page");
        ui.click(Point::new(5.0, 180.0));
        for _ in 0..5 {
            ui.run_text_command(TextCommand::CursorBelow);
        }
        assert!(in_view(&mut ui) && down(&mut ui) > 60.0);
    }
}

#[test]
fn a_match_in_another_field_or_in_text_to_select_is_scrolled_to() {
    let field = |key: &str| input(far_apart()).multiline().key(key).cursor_group("both").on_change(|_| ()).shrink(0);
    let both = scroll().key("page").size(300, 200).child(field("one")).child(field("two"));
    let mut ui: Ui<()> = Ui::new(Size::new(300.0, 200.0), both);
    ui.click(Point::new(5.0, 70.0));
    for _ in 0..4 {
        select_next(&mut ui);
    }
    let second = ui.rect("two").y;
    assert!(second < -1000.0, "{second}");

    let words = text(far_apart()).selectable().key("words").shrink(0);
    let mut ui: Ui<()> = Ui::new(Size::new(300.0, 200.0), scroll().key("page").size(300, 200).child(words));
    ui.click(Point::new(5.0, 70.0));
    select_next(&mut ui);
    assert_eq!(down(&mut ui), 0.0);
    select_next(&mut ui);
    assert!(down(&mut ui) > 1000.0);
}
