//! Lists far longer than an `f32` can count the pixels of.

use guipui::element::{Element, grid, list, text, tile_list, uneven_list};
use guipui::geometry::{Point, Size};
use guipui::tracks::Tracks;
use guipui::ui::Ui;

const MANY: usize = 200_000_001;
const TALL: f32 = 27.0;

fn row(place: usize) -> Element<()> {
    text(format!("{place}")).key(format!("row-{place}"))
}

fn long_ones() -> [(&'static str, Element<()>); 4] {
    [
        ("list", list(MANY, TALL, row)),
        ("tiles", tile_list(MANY, 400, TALL, row)),
        ("grid", grid(Tracks::uniform(MANY, TALL), Tracks::uniform(1, 100.0), |place, _| row(place))),
        ("pinned", grid(Tracks::uniform(MANY, TALL), Tracks::uniform(1, 100.0), |place, _| row(place)).pin(1, 0)),
    ]
}

fn shown(rows: Element<()>) -> Ui<()> {
    Ui::new(Size::new(300.0, 200.0), rows.key("rows").fill())
}

/// Each starts where the one before it ends, on whole pixels.
fn assert_even(ui: &mut Ui<()>, name: &str, last: usize) {
    let tops: Vec<f32> = (last - 5..=last).map(|place| ui.rect(&format!("row-{place}")).y).collect();
    assert!(tops.windows(2).all(|pair| pair[1] - pair[0] == TALL), "{name}: {tops:?}");
}

#[test]
fn rows_are_even_at_the_end_of_hundreds_of_millions() {
    for (name, rows) in long_ones() {
        let mut ui = shown(rows);
        assert!(ui.scroll_to_end("rows"));
        assert_even(&mut ui, name, MANY - 1);
        assert_eq!(ui.rect(&format!("row-{}", MANY - 1)).bottom(), 200.0, "{name}");
    }
}

#[test]
fn a_pixel_is_a_pixel_however_far_down() {
    for (name, rows) in long_ones() {
        let mut ui = shown(rows);
        ui.scroll_to_row("rows", MANY / 2);
        let key = format!("row-{}", MANY / 2);
        let was = ui.rect(&key).y;
        for step in 1..=5 {
            ui.scroll_by(Point::new(50.0, 100.0), -1.0);
            assert_eq!(ui.rect(&key).y, was + step as f32, "{name}");
        }
        ui.scroll_by(Point::new(50.0, 100.0), 0.25);
        assert_eq!(ui.rect(&key).y, was + 4.75, "{name}");
    }
}

#[test]
fn rows_of_their_own_heights_are_even_too() {
    let many = 2_000_000;
    let rows = uneven_list(many, 40, |place| row(place).height(TALL));
    let mut ui = shown(rows);
    assert!(ui.scroll_to_end("rows"));
    assert_even(&mut ui, "uneven", many - 1);
    assert!(ui.scroll_to_row("rows", many / 2));
    let key = format!("row-{}", many / 2);
    let was = ui.rect(&key).y;
    ui.scroll_by(Point::new(50.0, 100.0), 1.0);
    assert_eq!(ui.rect(&key).y, was - 1.0);
}

#[test]
fn rows_stay_put_as_they_go_past_where_their_places_are_measured_from() {
    let mut ui = shown(list(MANY, TALL, row));
    ui.scroll_to("rows", 65_536.0 - 100.0);
    for _ in 0..200 {
        let place = (ui.scroll_offset("rows") / f64::from(TALL)) as usize + 2;
        let key = format!("row-{place}");
        let was = ui.rect(&key).y;
        ui.scroll_by(Point::new(50.0, 100.0), 1.0);
        assert_eq!(ui.rect(&key).y, was - 1.0);
    }
}
