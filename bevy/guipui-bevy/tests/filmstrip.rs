mod support;

use guipui::element::{Element, column, image, row, scroll, text};
use guipui::event::{Direction, Event};
use guipui::geometry::{Point, Size};
use guipui::paint::Color;
use guipui::paint::image::{ImageId, Pixmap, Textures};
use guipui::style::Length;
use support::{Filmstrip, Step};

const PLUM: Color = Color::hex(0x2a0b20);

fn portraits() -> Element<()> {
    let rows = (0..40).map(|index| {
        row()
            .key(format!("row{index}"))
            .gap(8)
            .height(Length::Px(30.0))
            .on_press(())
            .child(image(ImageId(index as u64 % 3), Size::new(24.0, 24.0)))
            .child(text(format!("Creature {index}")))
    });
    column().background(PLUM).child(scroll().key("list").expand(1).children(rows))
}

fn portrait_textures() -> Textures {
    let colors = [[255, 80, 80, 255], [80, 255, 80, 255], [80, 80, 255, 255]];
    colors
        .iter()
        .enumerate()
        .map(|(index, color)| (ImageId(index as u64), Pixmap::picture(4, 4, color.repeat(16))))
        .collect()
}

fn film() -> Filmstrip {
    Filmstrip::new(portraits(), Size::new(240.0, 200.0), 1.0, portrait_textures())
}

fn scrolling() -> Vec<Step> {
    let mut steps = Vec::new();
    for _ in 0..6 {
        steps.push(Step::Event(Event::Scroll { position: Point::new(100.0, 100.0), delta: Point::new(0.0, 17.0) }));
    }
    steps.push(Step::Event(Event::Fling { position: Point::new(100.0, 100.0), velocity: Point::new(0.0, 600.0) }));
    steps.push(Step::Frames(20));
    for _ in 0..8 {
        steps.push(Step::Event(Event::Nav(Direction::Down)));
    }
    steps
}

#[test]
fn scrolling_draws_every_frame_as_asked() {
    let mut film = film();
    film.run(scrolling());
    assert!(film.frames() > 30, "frames came back: {}", film.frames());
    assert!(film.changes().len() > 10, "the list moved: {} changes", film.changes().len());
    if let Some(folder) = std::env::var_os("GUIPUI_FILMSTRIP") {
        film.save_changes(std::path::Path::new(&folder));
        film.save_mismatches(&std::path::Path::new(&folder).join("mismatches"));
    }
    film.assert_every_frame_matches();
}

#[test]
fn a_frame_drawing_nothing_is_caught() {
    let mut film = film();
    film.faults().blank_every = 9;
    film.run(scrolling());
    assert!(!film.mismatches().is_empty(), "a blank frame every 9 went unnoticed");
}

#[test]
fn a_picture_a_frame_late_is_caught() {
    let mut film = film();
    film.faults().late_materials = true;
    film.run(scrolling());
    assert!(!film.mismatches().is_empty(), "batches showing their old picture went unnoticed");
}

#[test]
fn geometry_a_frame_late_is_caught() {
    let mut film = film();
    film.faults().late_meshes = true;
    film.run(scrolling());
    assert!(!film.mismatches().is_empty(), "batches drawing last frame's quads went unnoticed");
}
