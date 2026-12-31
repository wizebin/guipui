use std::sync::Arc;
use std::time::Duration;

use guipui::access::Role;
use guipui::event::{Event, Key, Modifiers, PointerId, PointerKind};
use guipui::file::File;
use guipui::geometry::{Point, Size};
use guipui_window::{RawButton, RawInput, RawKey};

use crate::app::{Dialog, Effect, Msg, News, Purpose, Tool};
use crate::document::Document;
use crate::export::{Kind, Stopped};
use crate::raster::CLEAR;
use crate::sample::bounce;
use crate::tests::Driver;
use crate::view::CANVAS;

fn small() -> Driver {
    Driver::new(Document::new(400, 300, 12))
}

#[test]
fn drawing_shows_up_and_can_be_undone_and_done_again() {
    let mut driver = small();
    driver.stroke(&[(50.0, 50.0), (200.0, 150.0), (350.0, 250.0)]);
    assert_ne!(driver.app().document.pixel(0, 200, 150), [255; 4]);
    assert_ne!(driver.app().stage.lock().picture.pixel(200, 150), [255; 4]);
    assert!(driver.app().unsaved());
    driver.with_command('z');
    assert!(driver.app().document.cell(0, 0).is_blank());
    assert_eq!(driver.app().stage.lock().picture.pixel(200, 150), [255; 4]);
    assert!(!driver.app().unsaved(), "back to how it was saved");
    driver.activate(Role::Button, "Redo");
    assert!(!driver.app().document.cell(0, 0).is_blank());
}

#[test]
fn a_locked_or_hidden_layer_cannot_be_drawn_on() {
    for name in ["Lock Layer 1", "Hide Layer 1"] {
        let mut driver = small();
        driver.activate(Role::Button, name);
        driver.stroke(&[(50.0, 50.0), (200.0, 150.0)]);
        assert!(driver.app().document.cell(0, 0).is_blank());
        assert!(driver.app().notice.is_some());
    }
}

#[test]
fn layers_are_added_named_moved_faded_and_removed() {
    let mut driver = small();
    driver.activate(Role::Button, "Add layer");
    assert_eq!(driver.app().layer, 1);
    driver.activate(Role::Button, "Rename");
    assert_eq!(driver.ui.focused_key().as_deref(), Some("layer-name"));
    driver.handle(Event::Text("Sky".to_owned()));
    driver.handle(Event::Key(Key::Enter));
    let name = driver.app().document.layers[1].name.clone();
    assert!(name.contains("Sky"), "{name}");
    driver.activate(Role::Button, "Move layer down");
    assert_eq!((driver.app().layer, driver.app().document.layers[0].name == name), (0, true));
    let steps_before = driver.app().document.clone();
    for share in [0.9, 0.7, 0.5] {
        driver.send(Msg::LayerOpacity(share));
    }
    assert_eq!(driver.app().document.layers[0].opacity, 128);
    driver.send(Msg::Undo);
    assert!(Arc::ptr_eq(&driver.app().document, &steps_before), "dragging the slider is one step");
    let sliders =
        driver.ui.access_tree().into_iter().filter(|node| node.role == Role::Slider && node.name == "Opacity");
    let slider =
        sliders.max_by(|one, other| one.rect.y.total_cmp(&other.rect.y)).expect("the layer's, under the brush's");
    for (share, opacity) in [(0.25, 64), (0.75, 191)] {
        let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
        let position = Point::new(slider.rect.x + slider.rect.width * share, slider.rect.y + slider.rect.height / 2.0);
        driver.handle(Event::PointerDown { pointer, position, kind });
        driver.handle(Event::PointerUp { pointer, position });
        assert!(driver.app().document.layers[0].opacity.abs_diff(opacity) < 12);
    }
    driver.send(Msg::Undo);
    assert!(driver.app().document.layers[0].opacity.abs_diff(64) < 12, "each drag is a step of its own");
    driver.send(Msg::Undo);
    assert!(Arc::ptr_eq(&driver.app().document, &steps_before));
    driver.activate(Role::Button, "Delete layer");
    assert_eq!(driver.app().document.layers.len(), 1);
}

#[test]
fn a_layer_is_dragged_past_another() {
    let mut driver = Driver::new(bounce());
    let id = driver.app().document.layers[2].id;
    let from = driver.ui.point_on(&format!("layer-{id}"));
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    driver.handle(Event::PointerDown { pointer, position: from, kind });
    for step in 1..=10 {
        driver.handle(Event::PointerMove { pointer, position: Point::new(from.x, from.y + step as f32 * 8.0), kind });
    }
    driver.handle(Event::PointerUp { pointer, position: Point::new(from.x, from.y + 80.0) });
    assert_eq!(driver.app().document.layers[0].id, id);
    driver.send(Msg::Undo);
    assert_eq!(driver.app().document.layers[2].id, id, "the whole drag is one step");
}

#[test]
fn a_frame_is_dragged_along_the_timeline() {
    let mut driver = Driver::new(bounce());
    let id = driver.app().document.frames[1].id;
    let from = driver.ui.point_on(&format!("frame-{id}"));
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    driver.handle(Event::PointerDown { pointer, position: from, kind });
    for step in 1..=20 {
        driver.handle(Event::PointerMove { pointer, position: Point::new(from.x + step as f32 * 10.6, from.y), kind });
    }
    driver.handle(Event::PointerUp { pointer, position: Point::new(from.x + 212.0, from.y) });
    assert_eq!(driver.app().document.frames[3].id, id);
    assert_eq!(driver.app().frame, 3);
    driver.send(Msg::Undo);
    assert_eq!(driver.app().document.frames[1].id, id);
}

#[test]
fn frames_are_picked_copied_pasted_held_and_deleted() {
    let mut driver = Driver::new(bounce());
    let ids: Vec<u64> = driver.app().document.frames.iter().map(|frame| frame.id).collect();
    driver.click(&format!("frame-{}", ids[2]));
    driver.handle(Event::Modifiers(Modifiers { shift: true, ..Modifiers::NONE }));
    driver.click(&format!("frame-{}", ids[4]));
    driver.handle(Event::Modifiers(Modifiers::NONE));
    assert_eq!(driver.app().selected(), 2..=4);
    driver.with_command('c');
    driver.key(RawKey::Known(Key::End));
    driver.with_command('v');
    let document = driver.app().document.clone();
    assert_eq!(document.frames.len(), 13);
    assert!(Arc::ptr_eq(document.cell(1, 10), document.cell(1, 2)));
    assert_eq!(driver.app().selected(), 10..=12);
    driver.send(Msg::HoldBy(3));
    assert!(driver.app().document.frames[10..].iter().all(|frame| frame.hold == 4));
    driver.activate(Role::Button, "Delete frames");
    assert_eq!(driver.app().document.frames.len(), 10);
    driver.letter('n');
    assert_eq!(driver.app().document.frames.len(), 11);
}

#[test]
fn the_frame_being_shown_is_scrolled_into_sight() {
    let mut document = Document::new(64, 48, 12);
    (1..200).for_each(|at| document.add_frame(at));
    let last = document.frames[199].id;
    let mut driver = Driver::new(document);
    assert!(driver.ui.find(&format!("frame-{last}")).is_none(), "only frames near the view are built");
    driver.key(RawKey::Known(Key::End));
    driver.ui.point_on(&format!("frame-{last}"));
}

#[test]
fn it_plays_in_time_and_loops() {
    let mut driver = Driver::new(bounce());
    driver.click("play");
    let started = driver.app().playing.unwrap().started;
    assert!(matches!(driver.app().effects.last(), Some(Effect::Play { rate: 12, .. })));
    let mut shown = |ticks: f64| {
        driver.session.app.play(started + Duration::from_secs_f64((ticks + 0.5) / 12.0));
        driver.session.app.frame
    };
    assert_eq!([shown(0.0), shown(1.0), shown(2.0), shown(9.0), shown(12.0), shown(13.0)], [0, 0, 1, 8, 9, 0]);
    driver.send(Msg::ToggleLoop);
    driver.session.app.play(started + Duration::from_secs(60));
    assert!(driver.app().playing.is_none());
    assert_eq!(driver.app().frame, 9);
}

#[test]
fn the_view_zooms_about_the_pointer_and_pans() {
    let mut driver = small();
    let at = driver.on_screen(100.0, 80.0);
    driver.handle(Event::Modifiers(Modifiers { control: true, ..Modifiers::NONE }));
    driver.handle(Event::Scroll { position: at, delta: Point::new(0.0, -120.0) });
    driver.handle(Event::Modifiers(Modifiers::NONE));
    let after = driver.on_screen(100.0, 80.0);
    assert!((after - at).length() < 1.5, "{after:?} was {at:?}");
    let zoom = driver.app().camera.zoom;
    driver.handle(Event::Scroll { position: at, delta: Point::new(30.0, 0.0) });
    assert!((driver.on_screen(100.0, 80.0).x - (after.x - 30.0)).abs() <= 1.0);
    assert_eq!(driver.app().camera.zoom, zoom);
    driver.letter('0');
    assert!(driver.app().camera.fits);
}

#[test]
fn holding_space_or_the_middle_button_moves_the_view_and_draws_nothing() {
    let mut driver = small();
    let space = |down: bool| RawInput::key(RawKey::Known(Key::Space), "Space", down);
    let before = driver.on_screen(0.0, 0.0);
    driver.session.raw(&mut driver.ui, &space(true));
    driver.stroke(&[(100.0, 100.0), (120.0, 100.0)]);
    driver.session.raw(&mut driver.ui, &space(false));
    assert!(!driver.app().grabbing);
    assert!(driver.on_screen(0.0, 0.0).x > before.x + 10.0);
    let position = driver.on_screen(100.0, 100.0);
    let middle = |down: bool| RawInput::button(RawButton::Middle, down, position);
    let before = driver.on_screen(0.0, 0.0);
    driver.session.raw(&mut driver.ui, &middle(true));
    driver.session.raw(&mut driver.ui, &RawInput::Pointer { position: Point::new(position.x, position.y + 25.0) });
    driver.session.raw(&mut driver.ui, &middle(false));
    driver.session.settle(&mut driver.ui);
    assert!((driver.on_screen(0.0, 0.0).y - before.y - 25.0).abs() <= 1.0);
    assert!(driver.app().document.cell(0, 0).is_blank());
}

#[test]
fn shortcuts_work_after_drawing_and_from_the_keyboard_on_the_canvas() {
    let mut driver = Driver::new(bounce());
    driver.stroke(&[(100.0, 100.0), (120.0, 100.0)]);
    driver.key(RawKey::Known(Key::Right));
    driver.letter('f');
    assert_eq!(driver.app().frame, 1);
    driver.ui.focus_key(CANVAS);
    driver.letter('e');
    assert_eq!((driver.app().tool, driver.app().frame), (Tool::Eraser, 1));
}

#[test]
fn letters_are_shortcuts_except_while_typing() {
    let mut driver = small();
    driver.letter('e');
    assert_eq!(driver.app().tool, Tool::Eraser);
    driver.click("hex");
    driver.letter('b');
    assert_eq!(driver.app().tool, Tool::Eraser);
}

#[test]
fn a_colour_is_typed_picked_and_remembered() {
    let mut driver = small();
    driver.send(Msg::HexTyped("#12ab34".to_owned()));
    assert_eq!(driver.app().color(), [0x12, 0xab, 0x34]);
    driver.stroke(&[(100.0, 100.0), (110.0, 100.0)]);
    assert_eq!(driver.app().recent[0], [0x12, 0xab, 0x34]);
    driver.activate(Role::Button, "Use #E53935");
    assert_eq!(driver.app().color(), [229, 57, 53]);
    driver.letter('i');
    driver.stroke(&[(105.0, 100.0)]);
    assert_eq!(driver.app().color(), [0x12, 0xab, 0x34]);
}

#[test]
fn closing_with_changes_asks_and_saving_first_then_closes() {
    let mut driver = small();
    driver.stroke(&[(100.0, 100.0), (110.0, 100.0)]);
    driver.send(Msg::Close);
    assert!(matches!(driver.app().dialog, Some(Dialog::Unsaved(_))));
    driver.click("cancel");
    assert!(driver.app().dialog.is_none() && driver.app().effects.is_empty());
    driver.send(Msg::Close);
    driver.click("save-first");
    let asked = driver.session.app.effects.pop();
    assert!(matches!(asked, Some(Effect::Ask { purpose: Purpose::Save, .. })));
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("mine");
    driver.send(Msg::News(News::Picked { purpose: Purpose::Save, file: Some(File::at(path)) }));
    let Some(Effect::Save { project, file }) = driver.session.app.effects.pop() else { panic!("it saves") };
    assert_eq!(file.extension().unwrap(), "flipbook");
    driver.send(Msg::News(News::Saved { document: project.document, file, result: Ok(()) }));
    assert!(matches!(driver.app().effects.last(), Some(Effect::Close)));
    assert_eq!(driver.app().title(), "mine");
}

#[test]
fn an_export_shows_how_far_it_has_got_and_stops() {
    let mut driver = Driver::new(bounce());
    driver.click("export");
    driver.activate(Role::Button, "Animated GIF");
    driver.click("export-done");
    let purpose = Purpose::Export { kind: Kind::Gif, percent: 100 };
    assert!(matches!(driver.session.app.effects.pop(), Some(Effect::Ask { purpose: asked, .. }) if asked == purpose));
    let file = File::at("nowhere.gif");
    driver.send(Msg::News(News::Picked { purpose, file: Some(file.clone()) }));
    assert!(matches!(driver.app().effects.last(), Some(Effect::Export { .. })));
    driver.handle(Event::Back);
    assert!(driver.app().dialog.is_some(), "it can't be put away while it's going");
    driver.click("export-stop");
    driver.send(Msg::News(News::Exported { file, result: Err(Stopped::Cancelled) }));
    assert!(driver.app().dialog.is_none());
}

#[test]
fn a_file_that_will_not_open_leaves_the_work_alone() {
    let mut driver = small();
    let before = driver.app().document.clone();
    driver.send(Msg::News(News::Loaded { file: File::at("a"), result: Err("The file is damaged.".to_owned()) }));
    assert!(driver.ui.visible_texts().iter().any(|text| text == "The file is damaged."));
    driver.click("ok");
    assert!(Arc::ptr_eq(&before, &driver.app().document));
}

#[test]
fn the_canvas_changes_size_and_a_silly_size_cannot_be_chosen() {
    let mut driver = small();
    driver.activate(Role::Button, "Canvas size and paper");
    driver.click("Width");
    driver.handle(Event::Key(Key::Home));
    driver.handle(Event::Text("9".to_owned()));
    assert!(driver.ui.visible_texts().iter().any(|text| text.starts_with("Each side can be")));
    driver.click("form-done");
    assert!(driver.app().dialog.is_some());
    assert_eq!(driver.app().document.size.width, 400);
    driver.activate(Role::Button, "Square");
    driver.click("form-done");
    let size = driver.app().document.size;
    assert_eq!((size.width, size.height), (1080, 1080));
    assert_eq!(driver.app().stage.lock().picture.width, 1080);
}

#[test]
fn every_control_can_be_reached_and_has_a_name() {
    let mut driver = Driver::new(bounce());
    let unnamed: Vec<String> = driver
        .ui
        .access_tree()
        .into_iter()
        .filter(|node| (node.focusable || node.pressable) && node.name.is_empty())
        .map(|node| format!("{:?} {:?}", node.role, node.key))
        .collect();
    assert!(unnamed.is_empty(), "{unnamed:?}");
    for (role, name) in [(Role::Slider, "Size"), (Role::Slider, "Hue"), (Role::Switch, "Onion skin")] {
        assert!(driver.ui.by_role(role, name).focusable);
    }
}

#[test]
fn a_smaller_window_still_fits_the_canvas() {
    let mut driver = Driver::new(bounce());
    driver.ui.resize(Size::new(1100.0, 640.0));
    driver.session.settle(&mut driver.ui);
    let stage = driver.ui.rect("stage");
    let corner = driver.on_screen(1280.0, 720.0);
    assert!(corner.x <= stage.right() && corner.y <= stage.bottom());
}

#[test]
fn filling_goes_on_the_chosen_layer_under_the_lines() {
    let mut driver = small();
    driver.stroke(&[(100.0, 100.0), (300.0, 100.0), (300.0, 200.0), (100.0, 200.0), (100.0, 100.0)]);
    driver.send(Msg::AddLayer);
    driver.send(Msg::MoveLayer(-1));
    driver.letter('g');
    driver.send(Msg::Color([229, 57, 53]));
    driver.stroke(&[(200.0, 150.0)]);
    let document = &driver.app().document;
    assert_eq!(document.cell(0, 0).pixel(200, 150), [229, 57, 53, 255]);
    assert_eq!(document.cell(0, 0).pixel(20, 20), CLEAR);
}
