use guipui::element::{Element, column, text};
use guipui::event::{Event, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::paint::display::DrawCommand;
use guipui::paint::shader::{Effect, Overlay, Shader};
use guipui::ui::Ui;

const PLAIN: &str = "fn effect(uv: vec2<f32>) -> vec4<f32> { return shown(uv); }";
const ROOM: Size = Size { width: 200.0, height: 100.0 };

fn plain() -> Effect {
    Effect::new(Shader::new(PLAIN))
}

fn depth(commands: &[DrawCommand]) -> (i32, i32) {
    commands.iter().fold((0, 0), |(effects, clips), command| match command {
        DrawCommand::PushEffect(_) => (effects + 1, clips),
        DrawCommand::PopEffect => (effects - 1, clips),
        DrawCommand::PushClip(_) => (effects, clips + 1),
        DrawCommand::PopClip => (effects, clips - 1),
        _ => (effects, clips),
    })
}

#[test]
fn what_is_in_an_element_is_drawn_within_its_effect() {
    let inside = column().size(50, 50).clip().effect(plain().values(&[0.5, 2.0])).child(text("in"));
    let root: Element<()> = column().child(inside).child(text("out"));
    let commands = Ui::new(ROOM, root).display_list();
    assert_eq!(depth(&commands), (0, 0));
    let at = |wanted: fn(&DrawCommand) -> bool| commands.iter().position(wanted).unwrap();
    let words = |wanted: &str| {
        let is =
            |command: &DrawCommand| matches!(command, DrawCommand::Text { content, .. } if &*content.text == wanted);
        commands.iter().position(is).unwrap()
    };
    let (start, end) = (
        at(|command| matches!(command, DrawCommand::PushEffect(_))),
        at(|command| matches!(command, DrawCommand::PopEffect)),
    );
    assert!(start < words("in") && words("in") < end && end < words("out"));
    let DrawCommand::PushEffect(affected) = &commands[start] else { unreachable!() };
    assert_eq!(affected.effect.values, [0.5, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
}

#[test]
fn only_moving_effects_keep_drawing() {
    let mut still: Ui<()> = Ui::new(ROOM, column().size(50, 50).effect(plain()));
    still.display_list();
    assert!(!still.animating());
    let mut moving: Ui<()> = Ui::new(ROOM, column().size(50, 50).effect(plain().moving()));
    moving.display_list();
    assert!(moving.animating());
    still.set_overlay(Some(plain().moving().into()));
    assert!(still.animating());
    still.set_overlay(None);
    still.display_list();
    assert!(!still.animating());
}

#[test]
fn an_effect_is_told_where_the_pointer_is_on_it() {
    let mut ui: Ui<()> = Ui::new(ROOM, column().child(column().size(50, 50).effect(plain())));
    let mut pointer_after = |event: Event| {
        ui.display_list();
        ui.handle(event);
        assert!(ui.needs_frame());
        ui.display_list().into_iter().find_map(|command| match command {
            DrawCommand::PushEffect(affected) => Some(affected.pointer),
            _ => None,
        })
    };
    let over = |x: f32| Event::PointerMove {
        pointer: PointerId::MOUSE,
        position: Point::new(x, 10.0),
        kind: PointerKind::Mouse,
    };
    assert_eq!(pointer_after(over(25.0)), Some(Some(Point::new(0.5, 0.2))));
    assert_eq!(pointer_after(over(120.0)), Some(None));
    assert_eq!(pointer_after(Event::PointerLeave), Some(None));
}

#[test]
fn presses_land_on_what_a_bent_overlay_shows() {
    let root = || column().child(column().key("left").size(100, 100).on_press("left"));
    let press = |ui: &mut Ui<&'static str>, x: f32| {
        let position = Point::new(x, 50.0);
        let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
        let mut messages = ui.handle(Event::PointerDown { pointer, position, kind }).messages;
        messages.extend(ui.handle(Event::PointerUp { pointer, position }).messages);
        messages
    };
    let mut ui = Ui::new(ROOM, root());
    assert_eq!(press(&mut ui, 150.0), Vec::<&str>::new());
    let mirrored = |at: Point, _: &[f32; 8]| Point::new(1.0 - at.x, at.y);
    ui.set_overlay(Some(Overlay { effect: plain(), bend: Some(mirrored) }));
    assert_eq!(press(&mut ui, 150.0), vec!["left"]);
    assert_eq!(press(&mut ui, 50.0), Vec::<&str>::new());
    ui.set_shades(false);
    assert_eq!(press(&mut ui, 50.0), vec!["left"], "nothing is bent where it can't be drawn");
}

#[test]
fn the_same_source_is_the_same_shader() {
    assert_eq!(Shader::new(PLAIN), Shader::new(PLAIN.to_owned()));
    assert_ne!(Shader::new(PLAIN).id(), Shader::new("other").id());
}
