use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;

use guipui::component::{Action, Cx, Emitter, component};
use guipui::element::{Element, column, input, row, text};
use guipui::geometry::Size;
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum CalcEvent {
    Press(i64),
    Value(i64),
}

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Calc(CalcEvent),
}

fn ui<M: Clone + 'static>(root: Element<M>) -> Ui<M> {
    Ui::new(Size::new(400.0, 300.0), root)
}

fn keypad<M: Clone + 'static>(press: impl Fn(i64) -> Element<M>) -> Element<M> {
    column().children((0..3).map(|line| row().children((1..=3).map(|digit| press(line * 3 + digit)))))
}

fn calculator(value: i64) -> Element<CalcEvent> {
    column()
        .child(text(value.to_string()).key("display"))
        .child(keypad(|digit| text(digit.to_string()).key(digit.to_string()).on_press(move || CalcEvent::Press(digit))))
}

#[test]
fn a_component_speaks_its_own_messages_and_the_parent_maps_them() {
    let mut ui = ui(column().child(calculator(0).map(Msg::Calc)));
    assert_eq!(ui.click_key("7").messages, vec![Msg::Calc(CalcEvent::Press(7))]);
}

#[derive(Clone, PartialEq)]
struct AddingProps {
    starting_value: i64,
    out: Emitter<CalcEvent>,
}

fn adding(cx: &mut Cx, props: &AddingProps) -> Element<CalcEvent> {
    let value = cx.state("value", || props.starting_value);
    let out = props.out.clone();
    let current = *value.get();
    column().child(text(current.to_string()).key("display")).child(keypad(|digit| {
        let out = out.clone();
        let add = value.update(move |total| {
            *total += digit;
            out.send(CalcEvent::Value(*total));
        });
        text(digit.to_string()).key(digit.to_string()).on_press(add)
    }))
}

#[test]
fn local_state_can_report_out_through_an_emitter() {
    let (sender, receiver) = mpsc::channel();
    let props = AddingProps { starting_value: 10, out: Emitter::from(sender) };
    let mut ui = ui(column().child(component(adding, props).key("calc")));
    let response = ui.click_key("3");
    assert!(response.messages.is_empty(), "nothing goes through the message queue");
    ui.click_key("5");
    assert_eq!(receiver.try_iter().collect::<Vec<_>>(), vec![CalcEvent::Value(13), CalcEvent::Value(18)]);
    assert_eq!(ui.visible_texts()[0], "18", "and the display shows the total");
}

#[test]
fn handlers_can_send_straight_to_a_channel() {
    let (sender, receiver) = mpsc::channel();
    let out: Emitter<CalcEvent> = sender.into();
    let pad =
        keypad(|digit| text(digit.to_string()).key(digit.to_string()).on_press(out.emit(CalcEvent::Press(digit))));
    let mut ui = ui(column::<()>().child(pad));
    ui.click_key("2");
    ui.click_key("9");
    assert_eq!(receiver.try_iter().collect::<Vec<_>>(), vec![CalcEvent::Press(2), CalcEvent::Press(9)]);
}

#[test]
fn messages_can_be_mapped_with_something_held() {
    #[derive(Clone, Debug, PartialEq)]
    enum Outer {
        From(String, u32),
    }
    let part = |name: &str| {
        let name = name.to_owned();
        let button = column().key(format!("{name} button")).size(50, 20).on_press(7u32).on_hover(u32::from);
        column().child(button).map(move |inner| Outer::From(name.clone(), inner))
    };
    let mut ui: Ui<Outer> = Ui::new(Size::new(200.0, 100.0), column().child(part("one")).child(part("two")));
    assert_eq!(ui.activate_key("two button").messages, [Outer::From("two".to_owned(), 7)]);
    assert_eq!(ui.activate_key("one button").messages, [Outer::From("one".to_owned(), 7)]);
}

static RENDERS: AtomicUsize = AtomicUsize::new(0);

fn counting(_: &mut Cx, _: &()) -> Element<u32> {
    RENDERS.fetch_add(1, Ordering::Relaxed);
    column()
}

#[test]
fn a_component_mapped_by_something_that_holds_nothing_is_rendered_once() {
    #[derive(Clone, Debug, PartialEq)]
    struct Outer(u32);
    let root = || column().child(component(counting, ()).map(Outer));
    let mut ui: Ui<Outer> = Ui::new(Size::new(200.0, 100.0), root());
    ui.layout();
    ui.set_root(root());
    ui.layout();
    assert_eq!(RENDERS.load(Ordering::Relaxed), 1);
    assert!(ui.activate_key("nothing").messages.is_empty());
}

fn quiet(_: &mut Cx, _: &()) -> Element<&'static str> {
    input("").key("field").on_own_focus(|_| Action::Nothing)
}

#[test]
fn nothing_is_let_go_of_when_two_that_hear_the_focus_do_nothing() {
    let field = column().on_let_go("let go").child(component(quiet, ()).on_own_focus(|_| Action::Nothing));
    let mut ui = ui(column().child(field).child(row().key("other").size(50, 20).on_press("other")));
    ui.focus_key("field");
    ui.layout();
    assert_eq!(ui.click_key("other").messages, ["other"]);
}
