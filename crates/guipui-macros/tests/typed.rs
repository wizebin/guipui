use guipui::command::{Command, CommandError, Field, Impact, Limits, Reply, Shape, Typed, Value};
use guipui::component::{Cx, component};
use guipui::element::{Element, column, text};
use guipui::event::{Event, Key, Modifiers, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::style::Float;
use guipui::ui::Ui;
use guipui_macros::Typed;

/// Where in the stack.
#[derive(Clone, Copy, Debug, PartialEq, Typed)]
enum Layer {
    /// Drawn first.
    Background,
    InFront,
}

#[derive(Clone, Debug, PartialEq, Typed)]
struct AddTriangle {
    /// The middle of it.
    position: Point,
    #[typed(default = Layer::InFront)]
    layer: Layer,
    description: Option<String>,
    #[typed(min = 1, max = 500, default = 40)]
    size: u16,
    tags: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Typed)]
struct ShapeId(u32);

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Add(AddTriangle, Reply<ShapeId>),
    Undo,
}

fn given(extra: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    let position = Value::record([("x", Value::Whole(3)), ("y", Value::Number(4.5))]);
    let mut fields = vec![("position", position), ("tags", Value::List(vec![]))];
    fields.extend(extra);
    Value::record(fields)
}

fn drawing() -> Element<Msg> {
    let undo = Command::simple("undo", "Takes back the last change", Msg::Undo)
        .shortcut(Shortcut::new(Key::Character('z')).control());
    column()
        .size(200, 100)
        .command(Command::new("add_triangle", "Draws a triangle", Msg::Add))
        .command(undo)
        .command(Command::simple("clear", "Removes every shape", Msg::Undo).destroys().only_if(false, "it's empty"))
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(200.0, 100.0), root)
}

#[test]
fn a_struct_says_what_it_takes() {
    let Shape::Record(fields) = AddTriangle::shape() else { panic!("not a record") };
    let told: Vec<_> = fields.iter().map(|field| (&*field.name, &*field.description, field.required)).collect();
    let wanted = [
        ("position", "The middle of it.", true),
        ("layer", "", false),
        ("description", "", false),
        ("size", "", false),
        ("tags", "", true),
    ];
    assert_eq!(told, wanted);
    assert!(
        matches!(&fields[1].shape, Shape::Choice(names) if names[..] == [("background".into(), "Drawn first.".into()), ("in_front".into(), "".into())])
    );
    assert_eq!(fields[1].default, Some(Value::Text("in_front".to_owned())));
    assert!(matches!(fields[3].shape, Shape::Whole(limits) if (limits.min, limits.max) == (Some(1.0), Some(500.0))));
}

#[test]
fn a_command_raises_the_applications_message_and_gets_its_answer() {
    let mut ui = ui(drawing());
    let (response, pending) = ui.run_command("add_triangle", &given([])).unwrap();
    let [Msg::Add(triangle, reply)] = &response.messages[..] else { panic!("{:?}", response.messages) };
    assert_eq!((triangle.position, triangle.layer, triangle.size), (Point::new(3.0, 4.5), Layer::InFront, 40));
    assert_eq!(pending.answer(), None);
    reply.progress(0.5, "halfway");
    assert_eq!(pending.progress(), Some((0.5, "halfway".to_owned())));
    pending.cancel();
    assert!(reply.cancelled());
    reply.done(ShapeId(7));
    reply.fail("too late to matter");
    assert_eq!(pending.answer(), Some(Ok(Value::Whole(7))));
}

#[test]
fn an_answer_nobody_gives_is_an_error_and_not_a_wait() {
    let mut ui = ui(drawing());
    let (response, pending) = ui.run_command("add_triangle", &given([])).unwrap();
    drop(response);
    assert_eq!(pending.answer(), Some(Err("the application gave no answer".to_owned())));
}

#[test]
fn a_wrong_argument_is_named_with_why() {
    let mut ui = ui(drawing());
    let mut why = |arguments: Value| match ui.run_command("add_triangle", &arguments) {
        Err(error) => error.to_string(),
        Ok(_) => "taken".to_owned(),
    };
    let position = Value::record([("x", Value::Whole(1)), ("y", Value::Text("up".to_owned()))]);
    let bent = Value::record([("position", position), ("tags", Value::List(vec![]))]);
    assert_eq!(why(bent), "position.y: expected a number, got text");
    assert_eq!(why(Value::empty()), "position: it's needed");
    assert_eq!(why(given([("size", Value::Whole(900))])), "size: must be at most 500, got 900");
    let layer = Value::Text("middle".to_owned());
    assert_eq!(why(given([("layer", layer)])), "layer: expected one of background, in_front, got \"middle\"");
    let tags = Value::record([
        ("position", Value::record([("x", Value::Whole(1)), ("y", Value::Whole(1))])),
        ("tags", Value::List(vec![Value::Text("ok".to_owned()), Value::Bool(true)])),
    ]);
    assert_eq!(why(tags), "tags[1]: expected text, got true or false");
    let unknown = why(given([("colour", Value::Whole(1))]));
    assert_eq!(unknown, "colour: no such field; it takes position, layer, description, size, tags");
}

#[test]
fn commands_say_what_they_do_and_why_they_cannot() {
    let mut ui = ui(drawing());
    let commands = ui.commands();
    let titles: Vec<&str> = commands.iter().map(|info| &*info.title).collect();
    assert_eq!(titles, ["Add triangle", "Undo", "Clear"]);
    assert!(!commands[0].runs_alone() && commands[1].runs_alone());
    assert_eq!((commands[2].impact, commands[2].confirm), (Impact::Destroys, true));
    let refused = ui.run_command("clear", &Value::empty()).err();
    assert_eq!(refused, Some(CommandError::Unavailable("it's empty".into())));
    assert_eq!(ui.run_command("fly", &Value::empty()).err(), Some(CommandError::Unknown));
}

#[test]
fn a_command_answers_to_its_shortcut() {
    let mut ui = ui(drawing());
    let undo = Shortcut::new(Key::Character('z')).control();
    assert_eq!(ui.press_shortcut(&undo).messages, [Msg::Undo]);
    assert_eq!(ui.modifiers(), Modifiers::NONE);
    assert!(ui.handle(Event::Key(Key::Character('z'))).messages.is_empty());
}

fn selection(cx: &mut Cx, _props: &()) -> Element<Msg> {
    let chosen = cx.state("chosen", || false);
    let holder = column().child(column().key("shape").size(20, 20).on_press(chosen.toggle()));
    if *chosen.get() { holder.command(Command::simple("delete", "Deletes it", Msg::Undo)) } else { holder }
}

#[test]
fn a_component_offers_commands_while_it_is_there() {
    let mut ui = ui(column().child(component(selection, ())));
    assert!(ui.commands().is_empty());
    ui.click_key("shape");
    assert_eq!(ui.commands().len(), 1);
    ui.set_root(column());
    assert!(ui.commands().is_empty());
}

#[test]
fn nothing_modal_can_be_got_around_with_a_command() {
    let looks = Command::simple("look", "Reads", Msg::Undo).reads();
    let sheet = column().float(Float::screen()).focus_scope().child(text("Sure?"));
    let mut ui = ui(drawing().command(looks).child(sheet));
    assert!(matches!(ui.run_command("undo", &Value::empty()), Err(CommandError::Unavailable(_))));
    assert!(ui.press_shortcut(&Shortcut::new(Key::Character('z')).control()).messages.is_empty());
    assert!(ui.run_command("look", &Value::empty()).is_ok());
}

#[derive(Clone, Debug, PartialEq, Typed)]
struct Look {
    /// A colour.
    #[typed(default = "red")]
    fill: String,
    name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Typed)]
struct AddDot {
    position: Point,
    #[typed(flatten)]
    look: Look,
    #[typed(min = 1, default = 4)]
    radius: u16,
}

#[test]
fn shared_fields_sit_among_the_rest() {
    let fields = AddDot::shape().fields();
    let told: Vec<_> = fields.iter().map(|field| (&*field.name, &*field.description, field.required)).collect();
    let wanted = [("position", "", true), ("fill", "A colour.", false), ("name", "", false), ("radius", "", false)];
    assert_eq!(told, wanted);

    let position = || ("position", Value::record([("x", Value::Whole(3)), ("y", Value::Whole(4))]));
    let read = |more: (&'static str, Value)| AddDot::read(&Value::record([position(), more]));
    let dot = read(("name", Value::Text("Sun".to_owned()))).expect("it reads");
    assert_eq!(dot.look, Look { fill: "red".to_owned(), name: Some("Sun".to_owned()) });
    assert_eq!(AddDot::read(&dot.to_value()).as_ref(), Ok(&dot), "it goes there and back");

    let refused = |more| read(more).expect_err("it's wrong").to_string();
    assert_eq!(refused(("fill", Value::Whole(1))), "fill: expected text, got a whole number");
    let takes = "no such field; it takes position, fill, name, radius";
    assert_eq!(refused(("colour", Value::Nothing)), format!("colour: {takes}"));
}

#[test]
fn a_command_read_from_a_file_has_its_arguments_checked_and_filled_in() {
    let limits = Limits { min: Some(1.0), max: Some(9.0) };
    let status = Shape::Choice(vec![("open".into(), "".into()), ("done".into(), "".into())]);
    let field = |name: String, shape, required, default| Field {
        name: name.into(),
        description: "".into(),
        shape,
        required,
        default,
    };
    let shape = Shape::Record(vec![
        field("status".to_owned(), status, true, None),
        field("times".to_owned(), Shape::Whole(limits), false, Some(Value::Whole(2))),
        field("note".to_owned(), Shape::Text, false, None),
    ]);
    let command = Command::new("set_status", "", |given: Value, _: Reply<()>| given).takes(shape);
    let mut ui = Ui::new(Size::new(100.0, 100.0), column::<Value>().command(command));
    assert_eq!(ui.commands()[0].arguments.clone().fields()[0].name, "status");
    let mut run = |given: Value| ui.run_command("set_status", &given).map(|(response, _)| response.messages);
    let text = |words: &str| Value::Text(words.to_owned());
    let filled = Value::record([("status", text("done")), ("times", Value::Whole(2))]);
    assert_eq!(run(Value::record([("status", text("done"))])).unwrap(), [filled]);
    let wrong = [
        (Value::empty(), "status: it's needed"),
        (Value::record([("status", text("lost"))]), "status: expected one of open, done, got \"lost\""),
        (Value::record([("status", text("open")), ("times", Value::Whole(10))]), "times: must be at most 9, got 10"),
        (Value::record([("state", text("open"))]), "state: no such field; it takes status, times, note"),
    ];
    for (given, why) in wrong {
        assert_eq!(run(given).unwrap_err().to_string(), why);
    }
}
