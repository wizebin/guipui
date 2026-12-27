use guipui::element::{Code, Element, column, input, scroll, text};
use guipui::event::{Event, Key, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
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
