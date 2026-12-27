use std::sync::Arc;

use guipui::geometry::Point;

use crate::brush::{Brush, Stroke, Tip};
use crate::color::{Shade, from_hex, to_hex};
use crate::document::{Anchor, Document};
use crate::fill::fill;
use crate::raster::{CLEAR, Flat, Pixel, Raster, Tiling, straight};
use crate::resample::resized;
use crate::sample::bounce;
use crate::stage::{Onion, Scene, SharedStage};

const INK: [u8; 3] = [200, 40, 20];

fn pen(size: f32, smoothing: f32) -> Brush {
    Brush { tip: Tip::Paint(INK), size, opacity: 255, smoothing }
}

fn draw(on: &Raster, brush: Brush, points: &[(f32, f32)]) -> Option<Raster> {
    let mut stroke = Stroke::begin(on, brush, Point::new(points[0].0, points[0].1));
    points[1..].iter().for_each(|(x, y)| stroke.extend(Point::new(*x, *y)));
    stroke.finish()
}

#[test]
fn a_fast_line_has_no_gaps_and_reaches_the_pointer_however_smooth() {
    let blank = Raster::new(300, 120);
    for smoothing in [0.0, 0.5, 1.0] {
        let drawn = draw(&blank, pen(5.0, smoothing), &[(10.0, 60.0), (150.0, 60.0), (290.0, 60.0)]).unwrap();
        assert!((10..290).all(|x| drawn.pixel(x, 60)[3] == 255), "smoothing {smoothing} left a gap");
    }
}

#[test]
fn ink_is_at_the_pointer_while_a_line_is_still_being_drawn() {
    let mut stroke = Stroke::begin(&Raster::new(300, 300), pen(4.0, 1.0), Point::new(10.0, 10.0));
    stroke.extend(Point::new(250.0, 120.0));
    assert_eq!(stroke.drawn().pixel(249, 119)[3], 255);
    stroke.extend(Point::new(40.0, 280.0));
    assert_eq!(stroke.drawn().pixel(40, 279)[3], 255);
    assert_eq!(stroke.drawn().pixel(249, 119)[3], 0, "the stretch that led to where the pointer was is taken back");
}

#[test]
fn a_see_through_line_is_no_darker_where_it_crosses_itself() {
    let brush = Brush { opacity: 128, ..pen(12.0, 0.0) };
    let drawn = draw(&Raster::new(100, 100), brush, &[(20.0, 50.0), (80.0, 50.0), (20.0, 50.0), (80.0, 50.0)]).unwrap();
    assert_eq!(drawn.pixel(50, 50)[3], 128);
}

#[test]
fn rubbing_out_leaves_nothing_behind_and_rubbing_nothing_changes_nothing() {
    let blank = Raster::new(200, 200);
    let drawn = draw(&blank, pen(6.0, 0.0), &[(30.0, 30.0), (170.0, 170.0)]).unwrap();
    let eraser = Brush { tip: Tip::Erase, ..pen(30.0, 0.0) };
    let rubbed = draw(&drawn, eraser, &[(20.0, 20.0), (180.0, 180.0)]).unwrap();
    assert!(rubbed.is_blank());
    assert!(draw(&blank, eraser, &[(20.0, 20.0), (180.0, 180.0)]).is_none());
}

#[test]
fn drawing_off_the_canvas_is_harmless() {
    let blank = Raster::new(70, 70);
    assert!(draw(&blank, pen(8.0, 0.3), &[(-500.0, -20.0), (-40.0, 900.0)]).is_none());
    let across = draw(&blank, pen(8.0, 0.0), &[(-500.0, 35.0), (900.0, 35.0)]).unwrap();
    assert_eq!((across.pixel(0, 35)[3], across.pixel(69, 35)[3]), (255, 255));
}

#[test]
fn a_fill_stops_at_a_line_and_leaves_no_seam() {
    let square = [(20.0, 20.0), (80.0, 20.0), (80.0, 80.0), (20.0, 80.0), (20.0, 20.0)];
    let mut document = Document::new(100, 100, 12);
    let lines = draw(document.cell(0, 0), pen(3.0, 0.0), &square).unwrap();
    document.set_cell(0, 0, lines);
    let seen = document.flatten(0, CLEAR);
    let blue = [20, 60, 220];
    let filled = fill(&Raster::new(100, 100), &seen, (50, 50), blue, 255, 60).unwrap();
    assert_eq!(filled.pixel(50, 50), [20, 60, 220, 255]);
    assert_eq!(filled.pixel(5, 5), CLEAR);
    document.add_layer(0);
    document.set_cell(0, 0, filled);
    let both = document.flatten(0, CLEAR);
    assert!((20..80).all(|x| both.pixel(x, 50)[3] == 255), "the fill meets the line on both sides");
    assert!(fill(&Raster::new(100, 100), &seen, (100, 0), blue, 255, 60).is_none());
}

#[test]
fn the_stage_updated_a_little_at_a_time_matches_one_made_afresh() {
    let mut document = bounce();
    let stage = SharedStage::new();
    let onion = Onion { on: true, before: 3, after: 2, strength: 120 };
    let same = |document: &Document, frame: usize, onion: Option<Onion>| {
        let scene = Scene::new(document, frame, onion, None);
        let made = stage.lock().show(scene.clone());
        let afresh = SharedStage::new();
        afresh.lock().show(scene);
        assert!(stage.lock().picture == afresh.lock().picture, "the stage fell behind");
        made
    };
    same(&document, 4, Some(onion));
    assert_eq!(same(&document, 4, Some(onion)), 0, "nothing changed, so nothing is made again");
    let line = draw(document.cell(2, 4), pen(8.0, 0.0), &[(100.0, 100.0), (120.0, 110.0)]).unwrap();
    document.set_cell(2, 4, line);
    assert!(same(&document, 4, Some(onion)) <= 4, "a short line only touches the tiles under it");
    same(&document, 5, Some(onion));
    same(&document, 5, None);
    document.layer_mut(0).visible = false;
    same(&document, 5, None);
    document.layer_mut(1).opacity = 90;
    same(&document, 5, None);
    document.move_layer(0, 2);
    same(&document, 5, Some(onion));
    document.transparent = true;
    same(&document, 5, None);
    document.resize(Tiling { width: 333, height: 777 }, Anchor::Middle);
    same(&document, 5, Some(onion));
}

#[test]
fn a_line_being_drawn_shows_on_its_own_layer() {
    let mut document = Document::new(64, 64, 12);
    document.add_layer(1);
    let top = draw(document.cell(1, 0), Brush { tip: Tip::Paint([0, 0, 0]), ..pen(20.0, 0.0) }, &[(32.0, 32.0)]);
    document.set_cell(1, 0, top.unwrap());
    let under = draw(document.cell(0, 0), pen(40.0, 0.0), &[(32.0, 32.0)]).unwrap();
    let stage = SharedStage::new();
    stage.lock().show(Scene::new(&document, 0, None, Some((0, &under))));
    assert_eq!(stage.lock().picture.pixel(32, 32), [0, 0, 0, 255]);
    assert_eq!(stage.lock().picture.pixel(32, 48), [200, 40, 20, 255]);
}

#[test]
fn onion_skins_are_tinted_by_which_way_they_are() {
    let mut document = Document::new(64, 64, 12);
    document.add_frame(1);
    document.add_frame(2);
    let dot = |x: f32| {
        draw(&Raster::new(64, 64), Brush { tip: Tip::Paint([0, 0, 0]), ..pen(10.0, 0.0) }, &[(x, 32.0)]).unwrap()
    };
    document.set_cell(0, 0, dot(12.0));
    document.set_cell(0, 2, dot(52.0));
    let stage = SharedStage::new();
    let onion = Onion { on: true, before: 1, after: 1, strength: 128 };
    stage.lock().show(Scene::new(&document, 1, Some(onion), None));
    let stage = stage.lock();
    let ([red, _, blue, _], [later_red, _, later_blue, _]) = (stage.picture.pixel(12, 32), stage.picture.pixel(52, 32));
    assert!(red > blue && later_blue > later_red);
}

#[test]
fn frames_and_layers_stay_in_step() {
    let mut document = bounce();
    let ball = document.cell(1, 3).clone();
    document.move_frame(3, 0);
    assert!(Arc::ptr_eq(document.cell(1, 0), &ball));
    let copied = document.copy_frames(0..=1);
    document.insert_frames(5, &copied);
    assert!(Arc::ptr_eq(document.cell(1, 5), &ball));
    document.remove_frames(0..=document.frames.len() - 1);
    assert_eq!(document.frames.len(), 1);
    assert!(document.layers.iter().all(|layer| layer.cells.len() == 1 && layer.cells[0].is_blank()));
}

#[test]
fn held_frames_take_up_their_ticks() {
    let document = bounce();
    assert_eq!(document.ticks(), 13);
    let shown: Vec<usize> = (0..13).map(|tick| document.frame_at_tick(tick)).collect();
    assert_eq!(shown, [0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 9, 9]);
}

#[test]
fn changing_the_canvas_keeps_the_middle_in_the_middle() {
    let mut document = Document::new(101, 77, 12);
    let dot = draw(document.cell(0, 0), pen(9.0, 0.0), &[(50.0, 38.0)]).unwrap();
    document.set_cell(0, 0, dot);
    document.resize(Tiling { width: 201, height: 177 }, Anchor::Middle);
    assert_eq!(document.cell(0, 0).pixel(100, 88)[3], 255);
    assert_eq!(document.cell(0, 0).pixel(50, 38)[3], 0);
}

#[test]
fn pictures_shrink_and_grow_without_changing_a_flat_colour() {
    let flat = Flat::new(97, 61, [90, 120, 30, 255]);
    for (width, height) in [(1, 1), (13, 200), (96, 61), (400, 7)] {
        let other = resized(&flat, width, height);
        assert!(other.pixels.iter().all(|pixel| *pixel == [90, 120, 30, 255]), "{width} x {height}");
    }
}

#[test]
fn shrinking_a_picture_a_long_way_gives_its_average() {
    let mut stripes = Flat::new(1000, 600, [0, 0, 0, 255]);
    for (index, pixel) in stripes.pixels.iter_mut().enumerate() {
        if index % 4 == 0 {
            *pixel = [200, 200, 200, 255];
        }
    }
    for (width, height) in [(1, 1), (3, 2), (10, 6), (25, 15)] {
        let small = resized(&stripes, width, height);
        let near = |pixel: &Pixel| pixel[0].abs_diff(50) <= 2 && pixel[3] == 255;
        assert!(small.pixels.iter().all(near), "{width} x {height}: {:?}", small.pixels[0]);
    }
}

#[test]
fn colours_survive_being_taken_apart() {
    for color in [[0, 0, 0], [255, 255, 255], [12, 200, 90], [255, 0, 1], [90, 90, 90], [3, 7, 250]] {
        assert_eq!(Shade::of(color).rgb(), color);
        assert_eq!(from_hex(&to_hex(color)), Some(color));
        assert_eq!(straight([color[0], color[1], color[2], 255])[..3], color);
    }
    assert_eq!(from_hex("#f80"), Some([255, 136, 0]));
    assert_eq!(from_hex("#ff80"), None);
    assert_eq!(from_hex("é1"), None);
    let blue = Shade::of([0, 0, 255]);
    assert_eq!(blue.moved_to([128, 128, 128]).hue, blue.hue, "grey doesn't lose the hue");
}
