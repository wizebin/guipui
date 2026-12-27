use guipui::access::Role;
use guipui::command::{CommandError, Typed, Value};
use guipui::event::{Event, Key as Press, Modifiers};

use super::support::Bench;
use crate::app::assistant::{Bounds, Contents, Listed};
use crate::app::{Dialog, Msg};

type Fields<'a> = Vec<(&'a str, Value)>;

fn words(words: &str) -> Value {
    Value::Text(words.to_owned())
}

fn place(x: f64, y: f64) -> Value {
    Value::record([("x", Value::Number(x)), ("y", Value::Number(y))])
}

fn these(ids: &[u64]) -> Value {
    ids.to_vec().to_value()
}

impl Bench {
    fn ask<Answer: Typed>(&mut self, name: &str, fields: Fields) -> Result<Answer, String> {
        let started = self.ui.run_command(name, &Value::record(fields));
        let (response, pending) = started.map_err(|why| why.to_string())?;
        self.answer(response);
        let answer = pending.answer().expect("it's answered at once")?;
        Ok(Answer::read(&answer).expect("the answer is what it should be"))
    }

    fn contents(&mut self) -> Contents {
        self.ask("list_shapes", vec![]).expect("it can always be read")
    }

    fn listed(&mut self, id: u64) -> Listed {
        self.contents().shapes.into_iter().find(|shape| shape.id == id).expect("it's in the drawing")
    }

    fn triangle(&mut self, more: Fields) -> Result<u64, String> {
        let mut fields = vec![("position", place(200.0, 150.0))];
        fields.extend(more);
        self.ask("add_triangle", fields)
    }
}

#[test]
fn a_triangle_goes_where_it_was_asked_for_in_one_step() {
    let mut bench = Bench::new();
    let under = bench.triangle(vec![]).expect("it's added");
    let group: u64 =
        bench.ask("group_shapes", vec![("ids", these(&[under])), ("name", words("Trees"))]).expect("grouped");
    let pine = bench.triangle(vec![
        ("height", Value::Whole(40)),
        ("name", words("Pine")),
        ("description", words("A pine on a hill")),
        ("parent_group", Value::Whole(group.into())),
        ("layer", words("back")),
        ("fill", words("seagreen")),
        ("outline", words("#112233")),
    ]);
    let pine = pine.expect("it's added");

    let shown = bench.listed(pine);
    assert_eq!(shown.name.as_deref(), Some("Pine"));
    assert_eq!(shown.description.as_deref(), Some("A pine on a hill"));
    assert_eq!(shown.group, Some(group));
    assert_eq!(shown.bounds, Some(Bounds { x: 150.0, y: 130.0, width: 100.0, height: 40.0 }));
    assert_eq!((shown.fill.as_deref(), shown.outline.as_deref()), (Some("#2e8b57"), Some("#112233")));
    let order: Vec<u64> = bench.contents().shapes.iter().map(|shape| shape.id).collect();
    assert_eq!(order, [group, pine, under], "the back of its group");
    let source: String = bench.ask("read_svg", vec![]).expect("it's read");
    assert!(source.contains("<desc>A pine on a hill</desc>"), "{source}");

    let undone: String = bench.ask("undo", vec![]).expect("there's a step");
    assert_eq!(undone, "add");
    assert_eq!(bench.contents().shapes.len(), 2);
    let again: String = bench.ask("redo", vec![]).expect("there's a step");
    assert_eq!((again.as_str(), bench.listed(pine).group), ("add", Some(group)));
}

#[test]
fn every_kind_of_shape_can_be_added_and_seen() {
    let mut bench = Bench::new();
    let at = || ("position", place(100.0, 100.0));
    let (radius, width) = (("radius", Value::Whole(30)), ("width", Value::Whole(60)));
    let wanted: [(&str, Fields, &str); 7] = [
        ("add_triangle", vec![at()], "polygon"),
        ("add_rectangle", vec![at(), width.clone(), ("height", Value::Whole(20))], "rect"),
        ("add_ellipse", vec![at(), width], "circle"),
        ("add_line", vec![("from", place(0.0, 0.0)), ("to", place(50.0, 50.0))], "line"),
        ("add_polygon", vec![at(), radius.clone(), ("sides", Value::Whole(6))], "polygon"),
        ("add_star", vec![at(), radius], "polygon"),
        ("add_path", vec![("data", words("M10 10 L90 10 L50 80 Z"))], "path"),
    ];
    for (name, fields, kind) in wanted {
        let id: u64 = bench.ask(name, fields).expect(name);
        let shape = bench.listed(id);
        assert_eq!(shape.kind, kind, "{name}");
        let painted = [shape.fill, shape.outline].into_iter().flatten().any(|coat| coat != "none");
        assert!(painted, "{name} can't be seen");
    }
    let sides = ("sides", Value::Whole(3));
    let upright: u64 = bench.ask("add_polygon", vec![at(), ("radius", Value::Whole(100)), sides]).expect("it's added");
    let bounds = bench.listed(upright).bounds.expect("it has a size");
    assert_eq!((bounds.y, bounds.height), (0.0, 150.0), "it points up");
}

#[test]
fn shapes_are_changed_and_put_back() {
    let mut bench = Bench::new();
    let [one, two] = [bench.triangle(vec![]), bench.triangle(vec![])].map(|made| made.expect("it's added"));
    let both = || ("ids", these(&[one, two]));
    let before = bench.contents();
    let bounds = |x: f64, y: f64, width: f64, height: f64| Bounds { x, y, width, height };

    let changes: [(&str, Fields); 7] = [
        ("move_shapes", vec![("ids", these(&[one])), ("across", Value::Whole(-50)), ("down", Value::Whole(30))]),
        ("align_shapes", vec![both(), ("edge", words("top"))]),
        ("fit_shapes", vec![both(), ("bounds", bounds(10.0, 20.0, 300.0, 50.0).to_value())]),
        ("rotate_shapes", vec![both(), ("degrees", Value::Whole(90))]),
        (
            "paint_shapes",
            vec![both(), ("fill", words("none")), ("outline", words("teal")), ("opacity", Value::Number(0.5))],
        ),
        ("reorder_shapes", vec![("ids", these(&[one])), ("to", words("front"))]),
        ("describe_shape", vec![("id", Value::Whole(one.into())), ("name", words("First"))]),
    ];
    let count = changes.len();
    for (name, fields) in changes {
        let was = bench.contents();
        bench.ask::<()>(name, fields).expect(name);
        assert_ne!(bench.contents(), was, "{name} did nothing");
    }
    let first = bench.listed(one);
    assert_eq!((first.name.as_deref(), first.outline.as_deref()), (Some("First"), Some("#008080")));
    for _ in 0..count {
        bench.ask::<String>("undo", vec![]).expect("each is one step");
    }
    assert_eq!(bench.contents(), before);

    let copies: Vec<u64> = bench.ask("duplicate_shapes", vec![both()]).expect("they're copied");
    let selected: Vec<u64> = bench.ask("select_shapes", vec![("ids", these(&copies))]).expect("they're selected");
    assert_eq!((selected, bench.contents().selected), (copies.clone(), copies.clone()));
    bench.ask::<()>("delete_shapes", vec![("ids", these(&copies))]).expect("they're deleted");
    assert_eq!(bench.contents().shapes, before.shapes);
}

#[test]
fn what_cant_be_done_says_why_and_changes_nothing() {
    let mut bench = Bench::new();
    let one = bench.triangle(vec![]).expect("it's added");
    let before = bench.contents();
    let refused = |bench: &mut Bench, name: &str, fields: Fields| bench.ask::<Value>(name, fields).expect_err(name);

    let colour = refused(&mut bench, "add_triangle", vec![("position", place(0.0, 0.0)), ("fill", words("greenish"))]);
    assert!(colour.contains("isn't a colour"), "{colour}");
    let group = [("position", place(0.0, 0.0)), ("parent_group", Value::Whole(one.into()))];
    assert!(refused(&mut bench, "add_triangle", group.into()).contains("isn't a group"));
    assert_eq!(refused(&mut bench, "add_triangle", vec![]), "position: it's needed");
    let sides = vec![("position", place(0.0, 0.0)), ("radius", Value::Whole(9)), ("sides", Value::Whole(2))];
    assert_eq!(refused(&mut bench, "add_polygon", sides), "sides: must be at least 3, got 2");
    assert!(refused(&mut bench, "add_path", vec![("data", words("M nonsense"))]).contains("path data"));
    assert!(refused(&mut bench, "delete_shapes", vec![("ids", these(&[one, 999_999_999]))]).contains("999999999"));
    let half = vec![("ids", these(&[one])), ("fill", words("red")), ("outline", words("reddish"))];
    refused(&mut bench, "paint_shapes", half);
    assert_eq!(bench.contents(), before, "half of a change isn't kept");
}

#[test]
fn a_person_in_the_middle_of_something_isnt_interrupted() {
    let mut bench = Bench::new();
    bench.typed("r");
    bench.down(100.0, 100.0);
    bench.move_to(180.0, 160.0);
    assert!(bench.triangle(vec![]).expect_err("someone is drawing").contains("in the middle"));
    assert!(!bench.contents().shapes.is_empty(), "looking is fine");
    bench.up(180.0, 160.0);
    bench.triangle(vec![]).expect("they're done");

    bench.app.dialog = Some(Dialog::PageSize);
    bench.settle();
    let started = bench.ui.run_command("undo", &Value::empty()).map(|_| ());
    assert!(matches!(started, Err(CommandError::Unavailable(_))), "a dialog is open: {started:?}");
}

#[test]
fn closing_with_the_client_keeps_unsaved_work() {
    let mut bench = Bench::new();
    bench.tell(Msg::Clients { names: vec!["Helper".to_owned()], finished: false });
    assert!(bench.ui.visible_texts().iter().any(|text| text == "Connected: Helper"));
    bench.triangle(vec![]).expect("it's added");
    bench.tell(Msg::Clients { names: vec![], finished: true });
    assert!(bench.app.errands.is_empty() && matches!(bench.app.dialog, Some(Dialog::Unsaved(_))), "it asks first");
    let discard = bench.ui.by_role(Role::Button, "Don't save");
    assert!(discard.confirm, "an AI can't throw work away by itself");
}

#[test]
fn keys_still_work_beside_the_commands() {
    let mut bench = Bench::new();
    bench.triangle(vec![]).expect("it's added");
    let apple = cfg!(target_os = "macos");
    bench.hold(Modifiers { meta: apple, control: !apple, ..Modifiers::default() });
    bench.event(Event::Key(Press::Character('z')));
    assert!(bench.contents().shapes.is_empty());
}
