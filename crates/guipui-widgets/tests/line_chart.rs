use guipui::access::Role;
use guipui::element::{Element, column};
use guipui::event::{Direction, Event, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::paint::image::Textures;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_widgets::line_chart::{Line, LineChartProps, line_chart, round_steps, short};

fn ui(props: LineChartProps) -> Ui<()> {
    let root: Element<()> = column().size(400, 300).child(line_chart(props));
    let mut ui = Ui::new(Size::new(400.0, 300.0), root);
    ui.tick(0.0);
    ui
}

fn point_at(ui: &mut Ui<()>, position: Point) {
    ui.handle(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
}

fn said(ui: &mut Ui<()>) -> String {
    ui.by_role(Role::Chart, "Load").value_text.unwrap_or_default().to_string()
}

#[test]
fn each_line_is_read_where_it_has_a_value() {
    let one = Line::new("One", vec![(0.0, 1.0), (10.0, f64::NAN), (20.0, 3.0)]);
    let other = Line::new("Other", vec![(0.0, 5.0), (10.0, 6.0)]);
    let mut ui = ui(LineChartProps::new("load", "Load", vec![one, other]));
    assert_eq!(said(&mut ui), "20: One 3", "the newest");
    ui.focus_key("load");
    for expected in ["0: One 1, Other 5", "10: Other 6", "20: One 3", "20: One 3"] {
        ui.nav(Direction::Right);
        assert_eq!(said(&mut ui), expected);
    }
    let plot = ui.rect("load");
    point_at(&mut ui, Point::new(plot.x + plot.width * 0.45, plot.y + 20.0));
    assert_eq!(said(&mut ui), "10: Other 6");
}

#[test]
fn odd_numbers_do_no_harm() {
    let nothing = f64::NAN;
    let odd: [&[(f64, f64)]; 6] = [
        &[],
        &[(0.0, nothing)],
        &[(3.0, 0.0)],
        &[(0.0, -5.0), (1.0, -2.0)],
        &[(0.0, f64::INFINITY), (1.0, 2.0)],
        &[(0.0, 1.0e300), (1.0, -1.0e300)],
    ];
    for points in odd {
        for axes in [true, false] {
            let line = Line::new("Odd", points.to_vec());
            let props = LineChartProps { axes, filled: true, ..LineChartProps::new("load", "Load", vec![line]) };
            let mut ui = ui(props);
            point_at(&mut ui, Point::new(200.0, 100.0));
            ui.render(1.0, &Fonts::new(), &Textures::new());
        }
    }
}

#[test]
fn very_many_points_keep_their_peaks() {
    let points: Vec<(f64, f64)> =
        (0..500_000).map(|place| (f64::from(place), if place == 250_001 { 90.0 } else { 1.0 })).collect();
    let props = LineChartProps { axes: false, ..LineChartProps::new("load", "Load", vec![Line::new("Load", points)]) };
    let picture = ui(props).render(1.0, &Fonts::new(), &Textures::new());
    let drawn = |row: u32| (0..picture.width).any(|column| picture.pixel(column, row)[3] > 0);
    assert!(drawn(30) && drawn(150) && !drawn(230));
}

#[test]
fn steps_are_round_and_numbers_short() {
    assert_eq!(round_steps((0.0, 87.0), 4.0), [0.0, 25.0, 50.0, 75.0, 100.0]);
    assert_eq!(round_steps((-3.0, 4.0), 4.0), [-4.0, -2.0, 0.0, 2.0, 4.0]);
    assert_eq!(round_steps((0.0, 0.0), 4.0), [0.0, 1.0]);
    let shown = [0.0, 0.25, 2.5, 940.0, 999.7, 1284.0, 12_900.0, 4_200_000.0, -3.0].map(short);
    assert_eq!(shown, ["0", "0.25", "2.5", "940", "1,000", "1,284", "12.9K", "4.2M", "-3"]);
}

#[test]
fn the_lines_across_can_be_chosen() {
    let line = Line::new("Memory", vec![(0.0, 3.0), (10.0, 12.0)]);
    let marks = Some([0.0, 4.0, 8.0, 16.0].into());
    let mut ui = ui(LineChartProps { up_marks: marks, ..LineChartProps::new("load", "Load", vec![line]) });
    ui.run(0.1);
    let texts = ui.visible_texts();
    assert!(["0", "4", "8", "16"].iter().all(|mark| texts.iter().any(|text| text == mark)), "{texts:?}");
}
