use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, Ordering};

use guipui::element::{Element, canvas, column, painted};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::Color;
use guipui::paint::canvas::{Canvas, Painter, Path};
use guipui::paint::display::DrawCommand;
use guipui::paint::image::{ImageSource, Pixmap, Textures};
use guipui::paint::picture::Picture;
use guipui::paint::raster::PixelRect;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;

const RED: Color = Color::srgb(1.0, 0.0, 0.0);
const BLUE_PIXEL: [u8; 4] = [0, 0, 255, 255];
const BLUE: Color = Color::srgb(0.0, 0.0, 1.0);

fn render(root: Element<()>, size: Size, scale: f32) -> Pixmap {
    Ui::new(size, root).render(scale, &Fonts::new(), &Textures::new())
}

#[test]
fn a_canvas_shows_what_was_drawn_into_it() {
    let drawn = Canvas::new(40, 30);
    drawn.draw(|painter| {
        painter.clear(BLUE);
        painter.rect(Rect::new(10.0, 10.0, 10.0, 10.0), 0.0, RED);
    });
    let shown = render(column().pad(5).child(canvas(&drawn)), Size::new(50.0, 40.0), 1.0);
    assert_eq!(shown.pixel(2, 2), [0, 0, 0, 0], "outside the canvas");
    assert_eq!(shown.pixel(6, 6), [0, 0, 255, 255]);
    assert_eq!(shown.pixel(20, 20), [255, 0, 0, 255]);
    assert_eq!(shown.pixel(44, 34), [0, 0, 255, 255]);
}

#[test]
fn drawing_again_changes_the_revision_so_the_interface_draws_again() {
    let drawn = Canvas::new(8, 8);
    let before: Element<()> = canvas(&drawn);
    drawn.draw(|painter| painter.clear(RED));
    let after: Element<()> = canvas(&drawn);
    assert_eq!(drawn.revision(), 1);
    let mut ui = Ui::new(Size::new(8.0, 8.0), before);
    ui.display_list();
    assert!(!ui.needs_frame());
    ui.set_root(after);
    assert!(ui.needs_frame());
    assert_eq!(ui.render(1.0, &Fonts::new(), &Textures::new()).pixel(4, 4), [255, 0, 0, 255]);
}

static PAINTS: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];

fn paint_line(painter: &mut Painter, slot: &usize) {
    PAINTS[*slot].fetch_add(1, Ordering::Relaxed);
    let size = painter.size();
    painter.clear(BLUE);
    painter.line(Point::new(0.0, size.height * 0.5), Point::new(size.width, size.height * 0.5), 4.0, RED);
}

fn paint_shade(painter: &mut Painter, (slot, shade): &(usize, u8)) {
    PAINTS[*slot].fetch_add(1, Ordering::Relaxed);
    painter.clear(Color::srgb(f32::from(*shade) / 255.0, 0.0, 0.0));
}

fn canvas_ids(ui: &mut Ui<()>) -> Vec<u64> {
    ui.display_list()
        .iter()
        .filter_map(|command| match command {
            DrawCommand::Image { source: ImageSource::Picture { picture, .. }, .. } => Some(picture.id()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_painted_canvas_is_painted_at_the_pixels_it_is_shown_at_and_only_when_it_must_be() {
    let root = || -> Element<()> { column().child(painted(0, paint_line).size(30, 20)) };
    let mut ui = Ui::new(Size::new(30.0, 20.0), root());
    let shown = ui.render(2.0, &Fonts::new(), &Textures::new());
    assert_eq!(shown.pixel(30, 20), [255, 0, 0, 255], "the line, drawn in logical pixels");
    assert_eq!(shown.pixel(30, 4), [0, 0, 255, 255]);
    ui.render(2.0, &Fonts::new(), &Textures::new());
    assert_eq!(PAINTS[0].load(Ordering::Relaxed), 1, "nothing changed, so it isn't painted again");
    ui.render(1.0, &Fonts::new(), &Textures::new());
    assert_eq!(PAINTS[0].load(Ordering::Relaxed), 2, "a new density paints it again");
}

#[test]
fn rebuilding_with_the_same_deps_keeps_the_painted_picture() {
    let root = |handled: bool| -> Element<()> {
        let shown = painted((1, 7), paint_shade).size(10, 10);
        column().child(if handled { shown.on_press(()) } else { shown })
    };
    let mut ui = Ui::new(Size::new(10.0, 10.0), root(false));
    ui.render(1.0, &Fonts::new(), &Textures::new());
    let first = canvas_ids(&mut ui);
    ui.set_root(root(false));
    ui.render(1.0, &Fonts::new(), &Textures::new());
    assert_eq!(canvas_ids(&mut ui), first, "the canvas already shown is kept");
    ui.set_root(root(true));
    ui.render(1.0, &Fonts::new(), &Textures::new());
    assert_eq!(canvas_ids(&mut ui), first, "even when the element's handlers change");
    assert_eq!(PAINTS[1].load(Ordering::Relaxed), 1);
}

#[test]
fn different_deps_paint_again() {
    let root = |shade: u8| -> Element<()> { column().child(painted((2, shade), paint_shade).size(10, 10)) };
    let mut ui = Ui::new(Size::new(10.0, 10.0), root(0));
    ui.render(1.0, &Fonts::new(), &Textures::new());
    ui.set_root(root(255));
    let shown = ui.render(1.0, &Fonts::new(), &Textures::new());
    assert_eq!(shown.pixel(5, 5), [255, 0, 0, 255]);
    assert_eq!(PAINTS[2].load(Ordering::Relaxed), 2);
}

#[test]
fn a_painted_canvas_taken_away_and_brought_back_paints_again() {
    let root =
        |shown: bool| -> Element<()> { column().children(shown.then(|| painted((3, 1), paint_shade).size(10, 10))) };
    let mut ui = Ui::new(Size::new(10.0, 10.0), root(true));
    ui.render(1.0, &Fonts::new(), &Textures::new());
    ui.set_root(root(false));
    ui.render(1.0, &Fonts::new(), &Textures::new());
    ui.set_root(root(true));
    ui.render(1.0, &Fonts::new(), &Textures::new());
    assert_eq!(PAINTS[3].load(Ordering::Relaxed), 2);
}

#[test]
fn shapes_blend_over_what_is_there_and_pictures_are_blitted() {
    let sprite = Canvas::new(4, 4);
    sprite.draw(|painter| painter.clear(RED));
    let scene = Canvas::new(20, 20);
    scene.draw(|painter| {
        painter.clear(Color::WHITE);
        painter.rect(Rect::new(0.0, 0.0, 10.0, 20.0), 0.0, Color::BLACK.with_alpha(0.5));
        painter.picture(&sprite.pixmap(), Point::new(12.0, 2.0));
        painter.picture_in(&sprite.pixmap(), Rect::new(12.0, 10.0, 8.0, 8.0));
        painter.circle(Point::new(5.0, 5.0), 3.0, BLUE);
    });
    let picture = scene.pixmap();
    let grey = picture.pixel(2, 15);
    assert!(grey[0] > 170 && grey[0] < 200 && grey[3] == 255, "half black over white in linear light: {grey:?}");
    assert_eq!(picture.pixel(13, 3), [255, 0, 0, 255]);
    assert_eq!(picture.pixel(17, 3), [255, 255, 255, 255]);
    assert_eq!(picture.pixel(16, 14), [255, 0, 0, 255], "stretched to twice its size");
    assert_eq!(picture.pixel(5, 5), [0, 0, 255, 255]);
    let clear = Canvas::new(4, 4);
    clear.draw(|painter| painter.rect(Rect::new(0.0, 0.0, 4.0, 4.0), 0.0, RED.with_alpha(0.5)));
    assert_eq!(clear.pixmap().pixel(2, 2), [255, 0, 0, 128], "over nothing, the colour is kept straight");
}

#[test]
fn paths_fill_and_stroke_where_they_run_at_any_scale() {
    let mut curved = Path::new();
    curved.move_to(Point::new(5.0, 35.0));
    curved.curve_to(Point::new(5.0, 5.0), Point::new(35.0, 5.0), Point::new(35.0, 35.0));
    curved.close();
    for scale in [1.0, 2.0] {
        let shown = render(
            painted(0, |painter: &mut Painter, _| {
                let corners = [Point::new(5.0, 5.0), Point::new(35.0, 5.0), Point::new(5.0, 35.0)];
                painter.fill(&Path::polygon(&corners), RED);
                let mut line = Path::new();
                line.move_to(Point::new(20.0, 35.0));
                line.line_to(Point::new(35.0, 35.0));
                painter.stroke(&line, 4.0, BLUE);
            }),
            Size::new(40.0, 40.0),
            scale,
        );
        let at = |x: f32, y: f32| shown.pixel((x * scale) as u32, (y * scale) as u32);
        assert_eq!(at(10.0, 10.0), [255, 0, 0, 255]);
        assert_eq!(at(33.0, 25.0), [0, 0, 0, 0], "past the slanted side");
        assert_eq!(at(28.0, 35.0), [0, 0, 255, 255]);
    }
    let drawn = Canvas::new(40, 40);
    let shade = |point: Point| if point.x < 20.0 { RED } else { BLUE };
    drawn.draw(|painter| painter.fill_with(&curved, shade));
    let shown = drawn.pixmap();
    assert_eq!(shown.pixel(15, 30), [255, 0, 0, 255]);
    assert_eq!(shown.pixel(25, 30), [0, 0, 255, 255]);
    assert_eq!(shown.pixel(20, 8), [0, 0, 0, 0], "above the curve");
}

#[test]
fn a_path_running_off_the_canvas_or_holding_nothing_is_harmless() {
    let drawn = Canvas::new(10, 10);
    drawn.draw(|painter| {
        painter.fill(&Path::new(), RED);
        painter
            .fill(&Path::polygon(&[Point::new(-50.0, -50.0), Point::new(-40.0, -50.0), Point::new(-40.0, -40.0)]), RED);
        painter.fill(
            &Path::polygon(&[
                Point::new(-90.0, -90.0),
                Point::new(90.0, -90.0),
                Point::new(90.0, 90.0),
                Point::new(-90.0, 90.0),
            ]),
            RED,
        );
    });
    assert_eq!(drawn.pixmap().pixel(0, 0), [255, 0, 0, 255]);
    assert_eq!(drawn.pixmap().pixel(9, 9), [255, 0, 0, 255]);
}

#[test]
fn it_knows_which_parts_were_drawn_on() {
    let part = |left, top, right, bottom| PixelRect { left, top, right, bottom };
    let drawn = Canvas::new(40, 30);
    drawn.draw(|painter| painter.rect(Rect::new(10.0, 10.0, 5.0, 5.0), 0.0, RED));
    let before = drawn.revision();
    drawn.draw(|painter| painter.rect(Rect::new(-10.0, 20.0, 12.0, 50.0), 0.0, RED));
    drawn.write(38, 0, &Pixmap::picture(4, 2, BLUE_PIXEL.repeat(8)));
    assert_eq!(drawn.written_since(before), Some(vec![part(0, 19, 3, 30), part(38, 0, 40, 2)]));
    assert_eq!(drawn.written_since(0).map(|parts| parts.len()), Some(3));
    assert_eq!(drawn.written_since(drawn.revision()), Some(Vec::new()));
    assert_eq!((drawn.pixmap().pixel(39, 1), drawn.pixmap().pixel(37, 1)), (BLUE_PIXEL, [0; 4]));
    let revision = drawn.revision();
    drawn.draw(|painter| painter.circle(Point::new(-50.0, 5.0), 3.0, RED));
    drawn.write(40, 0, &Pixmap::picture(1, 1, BLUE_PIXEL.to_vec()));
    assert_eq!(drawn.revision(), revision, "what's outside of it changes nothing");
    drawn.draw(|painter| painter.pixels().data[0] = 9);
    assert_eq!(drawn.written_since(revision), Some(vec![part(0, 0, 40, 30)]), "anything may have been done to them");
    (0..400).for_each(|_| drawn.draw(|painter| painter.clear(RED)));
    assert_eq!(drawn.written_since(revision), None, "that's too long ago");
}

#[test]
fn a_canvas_is_a_picture_and_a_picture_may_be_a_canvas() {
    let drawn = Canvas::from(Pixmap::picture(1, 1, BLUE_PIXEL.to_vec()));
    let picture = Picture::from(&drawn);
    assert_eq!((picture.size(), picture.id()), (Size::new(1.0, 1.0), drawn.id()));
    assert_eq!(Canvas::of(&picture), Some(drawn.clone()));
    assert_eq!(Canvas::of(&Picture::new(1)), None);
    drawn.draw(|painter| painter.clear(RED));
    assert_eq!(picture.revision(), drawn.revision());
}

#[test]
fn parts_that_overlap_are_sent_as_one() {
    let drawn = Canvas::new(40, 30);
    let before = drawn.revision();
    (0..4).for_each(|_| drawn.draw(|painter| painter.clear(RED)));
    assert_eq!(drawn.written_since(before), Some(vec![PixelRect { left: 0, top: 0, right: 40, bottom: 30 }]));
    assert_eq!(drawn.written_since(drawn.revision()), Some(Vec::new()));
}

#[test]
fn drawing_that_is_cut_short_is_still_shown() {
    let drawn = Canvas::new(40, 30);
    let before = drawn.revision();
    let cut = catch_unwind(AssertUnwindSafe(|| {
        drawn.draw(|painter| {
            painter.clear(RED);
            panic!("cut short");
        });
    }));
    assert!(cut.is_err());
    assert_eq!(drawn.written_since(before), Some(vec![PixelRect { left: 0, top: 0, right: 40, bottom: 30 }]));
}
