use guipui::element::{Element, column};
use guipui::event::{Event, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::paint::display::DrawCommand;
use guipui::paint::{Color, Paint};
use guipui::ui::Ui;

const REST: Color = Color::srgb(0.0, 0.0, 0.0);
const LIT: Color = Color::srgb(1.0, 1.0, 1.0);

fn button(seconds: Option<f32>, rest: Color) -> Element<()> {
    let button = column()
        .key("button")
        .size(100, 40)
        .background(rest)
        .hovered(|paint| Paint { background: Some(LIT), ..paint })
        .on_press(());
    column().size(400, 300).child(match seconds {
        Some(seconds) => button.transition(seconds),
        None => button,
    })
}

fn fill(ui: &mut Ui<()>) -> f32 {
    let commands = ui.display_list();
    let mut fills = commands.iter().filter_map(|command| match command {
        DrawCommand::Rect { fill, .. } => Some(fill.red),
        _ => None,
    });
    fills.next_back().expect("the button is drawn")
}

fn point_at(ui: &mut Ui<()>, x: f32) {
    let position = Point::new(x, 20.0);
    ui.handle(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
}

#[test]
fn paint_changes_at_once_unless_asked_to_ease() {
    let mut ui = Ui::new(Size::new(400.0, 300.0), button(None, REST));
    assert_eq!(fill(&mut ui), 0.0);
    point_at(&mut ui, 50.0);
    assert_eq!(fill(&mut ui), 1.0);
}

#[test]
fn an_element_eases_into_and_out_of_its_hovered_paint() {
    let mut ui = Ui::new(Size::new(400.0, 300.0), button(Some(0.2), REST));
    assert_eq!(fill(&mut ui), 0.0);
    assert!(!ui.needs_frame(), "nothing moves until something changes");
    point_at(&mut ui, 50.0);
    assert_eq!(fill(&mut ui), 0.0, "it starts from how it looked");
    assert!(ui.needs_frame());
    ui.run(0.1);
    let midway = fill(&mut ui);
    assert!(midway > 0.5 && midway < 1.0, "most of the way there halfway through: {midway}");
    point_at(&mut ui, 300.0);
    assert_eq!(fill(&mut ui), midway);
    ui.run(0.25);
    assert_eq!(fill(&mut ui), 0.0);
    assert!(!ui.needs_frame(), "and once it's there, there's nothing more to draw");
}

#[test]
fn an_element_eases_to_new_colours_it_is_given() {
    let mut ui = Ui::new(Size::new(400.0, 300.0), button(Some(0.2), REST));
    assert_eq!(fill(&mut ui), 0.0);
    ui.set_root(button(Some(0.2), Color::srgb(0.5, 0.5, 0.5)));
    assert_eq!(fill(&mut ui), 0.0);
    ui.run(0.3);
    assert_eq!(fill(&mut ui), 0.5);
}

#[test]
fn a_change_eases_as_time_goes_by_whether_or_not_it_is_drawn() {
    let faded = |color| column().size(400, 300).background(color).transition(0.1);
    let mut ui = Ui::new(Size::new(400.0, 300.0), faded(REST));
    assert_eq!(fill(&mut ui), 0.0);
    ui.set_root(faded(LIT));
    ui.run(1.0);
    assert_eq!(fill(&mut ui), 1.0);
}
