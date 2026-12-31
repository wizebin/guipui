use guipui::access::{AccessAction, Role};
use guipui::command::Command;
use guipui::component::Callback;
use guipui::element::{column, row, text};
use guipui::event::{Event, Key, Modifiers, PointerId, PointerKind, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::ui::Ui;
use guipui_widgets::number_field::{NumberFieldProps, number_field};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Set(f64),
    LetGo,
    Save,
    Undo,
}

use Msg::{LetGo, Set};

const MOUSE: PointerId = PointerId::MOUSE;

/// An application that keeps what it's told.
struct Page {
    ui: Ui<Msg>,
    props: NumberFieldProps<Msg>,
}

impl Page {
    fn new(value: impl Into<Option<f64>>) -> Page {
        Page::with(NumberFieldProps {
            mark: "W".into(),
            ..NumberFieldProps::new("wide", "Width", value, Callback::new(Set))
        })
    }

    fn with(props: NumberFieldProps<Msg>) -> Page {
        let ui = Ui::new(Size::new(300.0, 200.0), column());
        let mut page = Page { ui, props };
        page.show();
        page
    }

    fn show(&mut self) {
        let field = number_field(self.props.clone()).width(200);
        let other = row().key("other").size(50, 20).on_press(Msg::Save);
        self.ui.set_root(column().fill().child(column().on_let_go(LetGo).child(field)).child(other).child(text("end")));
    }

    fn hear(&mut self, told: Vec<Msg>) -> Vec<Msg> {
        for message in &told {
            if let Set(value) = message {
                self.props.value = Some(*value);
            }
        }
        self.show();
        told
    }

    fn handle(&mut self, event: Event) -> Vec<Msg> {
        let told = self.ui.handle(event).messages;
        self.hear(told)
    }

    fn press(&mut self, key: Key) -> Vec<Msg> {
        let told = self.ui.press(key).messages;
        self.hear(told)
    }

    fn write(&mut self, words: &str) {
        self.ui.focus_key("wide");
        self.ui.press_shortcut(&Shortcut::main(Key::Character('a')));
        assert_eq!(self.handle(Event::Text(words.to_owned())), []);
    }

    fn down(&mut self) -> Vec<Msg> {
        self.handle(Event::PointerDown { pointer: MOUSE, position: Point::new(5.0, 14.0), kind: PointerKind::Mouse })
    }

    /// From where it was pressed.
    fn to(&mut self, along: f32) -> Vec<Msg> {
        self.handle(Event::PointerMove {
            pointer: MOUSE,
            position: Point::new(5.0 + along, 60.0),
            kind: PointerKind::Mouse,
        })
    }

    fn up(&mut self) -> Vec<Msg> {
        self.handle(Event::PointerUp { pointer: MOUSE, position: Point::new(5.0, 14.0) })
    }

    fn written(&mut self) -> String {
        self.ui.access_tree().into_iter().find(|node| node.key.as_deref() == Some("wide")).unwrap().text.unwrap()
    }
}

#[test]
fn its_mark_is_dragged_a_step_for_each_pixel() {
    let mut page = Page::new(10.5);
    assert_eq!(page.down(), []);
    assert_eq!(page.to(2.0), [], "a press that slips isn't a drag");
    assert_eq!(page.to(4.0), []);
    assert_eq!(page.to(9.0), [Set(15.5)]);
    assert_eq!(page.to(9.3), [], "less than a step");
    assert_eq!(page.to(-96.0), [Set(-89.5)]);
    assert_eq!(page.written(), "-89.5");
    assert_eq!(page.up(), [LetGo]);
    assert_eq!(page.to(50.0), []);
}

#[test]
fn shift_makes_a_drag_finer_from_where_it_is() {
    let mut page = Page::new(10.0);
    page.down();
    page.to(4.0);
    assert_eq!(page.to(14.0), [Set(20.0)]);
    page.ui.set_modifiers(Modifiers { shift: true, ..Modifiers::NONE });
    assert_eq!(page.to(17.0), [Set(20.3)]);
    page.ui.set_modifiers(Modifiers::NONE);
    assert_eq!(page.to(27.0), [Set(30.0)]);
}

#[test]
fn escape_puts_a_drag_back_and_the_rest_of_it_does_nothing() {
    let mut page = Page::new(10.0);
    page.down();
    page.to(4.0);
    page.to(24.0);
    assert_eq!(page.press(Key::Escape), [Set(10.0)]);
    assert_eq!(page.to(60.0), []);
    assert_eq!(page.up(), [LetGo]);
    page.down();
    page.to(4.0);
    assert_eq!(page.to(5.0), [Set(11.0)], "the next drag is its own");
}

#[test]
fn a_drag_goes_on_from_what_is_typed() {
    let mut page = Page::new(10.0);
    page.write("50");
    page.down();
    assert_eq!(page.to(4.0), [Set(50.0)]);
    assert_eq!(page.to(6.0), [Set(52.0)]);
    assert_eq!(page.press(Key::Escape), [Set(10.0)]);
}

#[test]
fn what_is_typed_is_taken_on_enter_and_as_the_focus_leaves() {
    let mut page = Page::new(10.0);
    page.write("12,345");
    assert_eq!(page.written(), "12,345");
    assert_eq!(page.press(Key::Enter), [Set(12.35), LetGo]);
    assert_eq!(page.written(), "12.35");
    page.write("7");
    let left = page.ui.click_key("other").messages;
    assert_eq!(page.hear(left), [Set(7.0), LetGo, Msg::Save], "before what the press does with it");
    for wrong in ["wide", "inf", "nan", ""] {
        page.write(wrong);
        assert!(!page.press(Key::Enter).iter().any(|told| matches!(told, Set(_))), "{wrong}");
        assert_eq!(page.written(), "7");
    }
}

#[test]
fn escape_takes_back_what_is_typed() {
    let mut page = Page::new(10.0);
    page.write("99");
    assert_eq!(page.press(Key::Escape), []);
    assert_eq!(page.written(), "10");
    assert!(!page.ui.handle(Event::Key(Key::Escape)).consumed, "then it's for what the field is in");
}

#[test]
fn a_value_with_more_decimals_than_show_is_left_alone() {
    let mut page = Page::new(1.0 / 3.0);
    assert_eq!(page.written(), "0.33");
    page.write("0.33");
    assert!(!page.press(Key::Enter).iter().any(|told| matches!(told, Set(_))));
    page.down();
    assert_eq!(page.to(4.0), [], "a drag that hasn't gone a step");
    assert_eq!(Page::new(-0.001).written(), "0");
}

#[test]
fn arrows_go_by_a_step_from_what_is_typed_and_stop_at_the_ends() {
    let props = NumberFieldProps::new("wide", "Width", 9.0, Callback::new(Set));
    let mut page = Page::with(NumberFieldProps { least: 0.0, most: 10.0, step: 0.5, ..props });
    page.ui.focus_key("wide");
    assert_eq!(page.press(Key::Up), [Set(9.5), LetGo]);
    page.write("3");
    assert_eq!(page.press(Key::Down), [Set(2.5), LetGo]);
    page.write("400");
    assert_eq!(page.press(Key::Enter), [Set(10.0), LetGo]);
    assert!(!page.press(Key::Up).contains(&Set(10.0)));
}

#[test]
fn without_a_value_it_can_only_be_typed() {
    let mut page = Page::new(None);
    assert_eq!(page.written(), "");
    page.down();
    assert_eq!([page.to(10.0), page.to(30.0), page.press(Key::Up)], [[], [], []]);
    page.up();
    page.write("4");
    assert_eq!(page.press(Key::Enter), [Set(4.0), LetGo]);
}

#[test]
fn a_screen_reader_steps_and_sets_it() {
    let mut page = Page::new(10.0);
    let tree = page.ui.access_tree();
    let node = tree.iter().find(|node| node.key.as_deref() == Some("wide")).unwrap();
    assert_eq!((node.role, &*node.name, node.value, node.editable), (Role::SpinButton, "Width", Some(10.0), true));
    let id = node.id;
    assert_eq!(page.ui.perform(id, &AccessAction::Increment).unwrap().messages, [Set(11.0), LetGo]);
    assert_eq!(page.ui.perform(id, &AccessAction::SetValue(0.1)).unwrap().messages, [Set(0.1), LetGo]);
}

#[test]
fn undo_is_for_the_document_right_after_a_drag() {
    let undo = Shortcut::main(Key::Character('z'));
    let props = NumberFieldProps::new("wide", "Width", 10.0, Callback::new(Set));
    let page = column().command(Command::simple("undo", "", Msg::Undo).shortcut(undo)).child(number_field(props));
    let mut ui = Ui::new(Size::new(300.0, 100.0), page);
    let field = ui.rect("wide");
    let from = Point::new(field.x - 15.0, field.center().y);
    ui.drag_mouse(from, from + Point::new(20.0, 0.0), 5);
    assert_eq!(ui.focused_key().as_deref(), Some("wide"));
    assert_eq!(ui.press_shortcut(&undo).messages, [Msg::Undo]);
    assert_eq!(ui.choose_command("undo").messages, [Msg::Undo]);
}
