use guipui::element::{Element, column, painted, strokes};
use guipui::geometry::{Point, Size};
use guipui::paint::Color;
use guipui::paint::canvas::{Painter, Path};
use guipui::paint::display::DrawCommand;
use guipui::paint::image::{Pixmap, Textures};
use guipui::paint::stroke::Stroke;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;

const SIZE: Size = Size::new(120.0, 100.0);

fn wire() -> Path {
    let mut wire = Path::new();
    wire.move_to(Point::new(10.0, 12.0));
    wire.curve_to(Point::new(90.0, 5.0), Point::new(20.0, 95.0), Point::new(108.0, 84.0));
    wire
}

fn stroked(painter: &mut Painter, color: &Color) {
    painter.stroke(&wire(), 7.0, *color);
}

fn shown(content: Element<()>) -> Pixmap {
    let root = column().size(120, 100).background(Color::WHITE).child(content);
    Ui::new(SIZE, root).render(2.0, &Fonts::new(), &Textures::new())
}

// A painted edge is off by up to a third of a pixel, which is a lot in dark colours.
#[test]
fn a_curve_is_as_a_painted_one() {
    for alpha in [1.0, 0.5] {
        let color = Color::BLACK.with_alpha(alpha);
        let drawn = shown(strokes([Stroke::new(&wire(), 7.0, color)]));
        let painted = shown(painted(color, stroked).fill());
        let difference = drawn.difference(&painted, 90);
        assert_eq!(difference.differing, 0, "{difference:?}");
    }
}

#[test]
fn one_past_the_edges_of_its_element_is_drawn_and_one_out_of_view_is_not() {
    let count = |x: f32| {
        let line = Path::through(&[Point::new(x, 50.0), Point::new(x + 20.0, 60.0)]);
        let lines = strokes([Stroke::new(&line, 2.0, Color::BLACK)]).absolute().size(5, 5);
        let commands = Ui::<()>::new(SIZE, column().fill().child(lines)).display_list();
        commands.iter().filter(|command| matches!(command, DrawCommand::Strokes { .. })).count()
    };
    assert_eq!(count(60.0), 1);
    assert_eq!(count(-10.0), 1);
    assert_eq!(count(300.0), 0);
}

#[test]
fn a_line_knows_how_near_a_point_is() {
    let line = Stroke::new(&Path::through(&[Point::new(0.0, 0.0), Point::new(10.0, 0.0)]), 2.0, Color::BLACK);
    assert_eq!(line.distance(Point::new(5.0, 4.0)), 4.0);
    assert_eq!(line.distance(Point::new(13.0, 4.0)), 5.0);
    assert!(Stroke::new(&wire(), 2.0, Color::BLACK).distance(Point::new(58.0, 48.0)) < 4.0);
    assert_eq!(Stroke::new(&Path::new(), 2.0, Color::BLACK).distance(Point::ZERO), f32::INFINITY);
}

#[test]
fn it_is_as_large_as_its_lines_unless_told() {
    let line = Stroke::new(&Path::through(&[Point::new(10.0, 10.0), Point::new(49.0, 29.0)]), 2.0, Color::BLACK);
    let mut ui = Ui::<()>::new(SIZE, column().fill().child(strokes([line]).key("lines").shrink(0)));
    assert_eq!(ui.rect("lines").height, 30.0);
}
