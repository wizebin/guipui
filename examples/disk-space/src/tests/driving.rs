use std::fs;

use guipui::access::Role;
use guipui::event::{Direction, Event, Key, Modifiers, PointerId, PointerKind};
use guipui::geometry::Size;

use crate::app::Msg;
use crate::privacy::Privacy;
use crate::tests::support::{Driver, Folder};
use crate::tree::{Measure, ROOT};

fn sample() -> Folder {
    let folder = Folder::new();
    folder.file("video/holiday.mp4", 400_000);
    folder.file("video/clip.mp4", 100_000);
    folder.file("code/main.rs", 60_000);
    folder.file("code/target/debug/build.o", 200_000);
    folder.file("readme.md", 40_000);
    for number in 0..200 {
        folder.file(&format!("many/{number:03}.log"), 5000);
    }
    folder
}

#[test]
fn a_folder_is_read_and_shown() {
    let folder = sample();
    let mut driver = Driver::new();
    assert!(driver.shows("What's taking up the space?"));
    driver.send(Msg::Open(folder.path.clone()));
    for words in ["Projects", "video", "many", ".mp4", "205 files read in"] {
        assert!(driver.shows(words), "{words}");
    }
    assert!(!driver.loaded().map.tiles.is_empty(), "the map knows its size");
}

#[test]
fn pressing_the_map_selects_in_the_tree_and_pressing_twice_zooms() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    let place = driver.on_map("code/target/debug/build.o");
    let pressed = driver.ui.click(place);
    driver.answer(pressed);
    assert_eq!(driver.selected(), "code/target/debug/build.o");
    let row = driver.ui.by_role(Role::ListItem, "build.o, 201 KB");
    assert_eq!(row.selected, Some(true));
    let again = driver.ui.click(place);
    driver.answer(again);
    assert_eq!(driver.loaded().zoom, driver.node("code"), "one step in toward what was pressed");
    driver.press(Role::Button, "Zoom to Projects");
    assert_eq!(driver.loaded().zoom, ROOT);
}

#[test]
fn a_file_far_down_the_tree_is_scrolled_to() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    let place = driver.on_map("many/180.log");
    let pressed = driver.ui.click(place);
    driver.answer(pressed);
    let selected = driver.selected();
    assert!(selected.starts_with("many/"));
    let row = driver.ui.rect(&format!("row-{selected}"));
    let tree = driver.ui.rect("tree");
    assert!(row.y >= tree.y && row.bottom() <= tree.bottom());
}

#[test]
fn the_tree_works_from_the_keyboard() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    driver.ui.focus_key("row-video");
    let opened = driver.ui.nav(Direction::Right);
    driver.answer(opened);
    assert!(driver.shows("holiday.mp4"));
    let down = driver.ui.nav(Direction::Down);
    driver.answer(down);
    assert_eq!(driver.selected(), "video/holiday.mp4", "what has focus is selected");
    driver.ui.focus_key("row-video");
    let shut = driver.ui.nav(Direction::Left);
    driver.answer(shut);
    assert_eq!(driver.loaded().rows.len(), 5, "the folder itself and the four things in it");
}

#[test]
fn arrows_move_over_the_map() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    driver.ui.focus_key("map");
    let first = driver.ui.nav(Direction::Right);
    driver.answer(first);
    let start = driver.selected();
    assert!(!start.is_empty());
    let moved = [Direction::Left, Direction::Right, Direction::Up, Direction::Down].into_iter().any(|way| {
        let response = driver.ui.nav(way);
        driver.answer(response);
        driver.selected() != start
    });
    assert!(moved);
}

#[test]
fn searching_lights_and_goes_from_biggest_to_smaller() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    driver.ui.focus_key("search");
    let typed = driver.ui.type_text("mp4");
    driver.answer(typed);
    assert!(driver.shows("2 files, "));
    for expected in ["video/holiday.mp4", "video/clip.mp4", "video/holiday.mp4"] {
        driver.press(Role::Button, "Next");
        assert_eq!(driver.selected(), expected);
    }
    assert!(driver.shows("1 of 2"));
    let back = driver.ui.handle(Event::Back);
    driver.answer(back);
    assert!(driver.app.query.is_empty() && driver.loaded().highlight.is_none());
}

#[test]
fn the_legend_lights_a_kind() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    let full = driver.loaded().colors.clone();
    driver.click_key("kind-log");
    let highlight = driver.loaded().highlight.clone().expect("something is lit");
    assert_eq!(highlight.total.files, 200);
    assert!(highlight.is_lit(driver.node("many")) && !highlight.is_lit(driver.node("video")));
    assert_ne!(*driver.loaded().colors, *full);
    driver.click_key("kind-log");
    assert_eq!(*driver.loaded().colors, *full);
}

#[test]
fn small_files_can_be_ignored_and_sizes_switched() {
    let folder = sample();
    folder.hollow("hollow.img", 9_000_000);
    let mut driver = Driver::reading(&folder.path);
    driver.click_key("smallest");
    driver.click_key("smallest-1");
    assert!(driver.shows("201 files ("), "the logs, and the hollow one");
    assert_eq!(driver.loaded().arranged.whole().files, 5);
    driver.click_key("measure");
    driver.click_key("measure-1");
    assert_eq!(driver.app.choices.measure, Measure::Apparent);
    assert_eq!(driver.loaded().arranged.whole().files, 6);
}

#[test]
fn reloading_keeps_the_place_and_sees_a_file_that_grew() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    driver.send(Msg::Expand(driver.node("code"), true));
    driver.send(Msg::Pick(driver.node("code/main.rs")));
    driver.send(Msg::Zoom(driver.node("code")));
    folder.file("code/main.rs", 900_000);
    driver.press(Role::Button, "Reload");
    assert_eq!(driver.selected(), "code/main.rs");
    assert_eq!(driver.loaded().zoom, driver.node("code"));
    assert!(driver.shows("main.rs"));
    let size =
        |driver: &Driver, inside: &str| driver.loaded().arranged.size(&driver.loaded().tree, driver.node(inside));
    assert!(size(&driver, "code/main.rs") >= 900_000);
    folder.file("code/main.rs", 1_900_000);
    driver.send(Msg::Rescan(driver.node("code")));
    assert!(size(&driver, "code/main.rs") >= 1_900_000);
    assert_eq!(driver.selected(), "code/main.rs");
    fs::remove_dir_all(folder.path.join("code")).expect("it's ours");
    driver.press(Role::Button, "Reload");
    assert_eq!((driver.loaded().selected, driver.loaded().zoom), (ROOT, ROOT), "the nearest folder still there");
}

#[test]
fn stopping_a_reload_keeps_what_was_there() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    driver.app.update(Msg::Reload);
    driver.app.update(Msg::Stop);
    driver.settle();
    assert!(driver.app.underway.is_none() && driver.app.problem.is_none());
    assert_eq!(driver.loaded().tree.file_count(), 205);
}

#[test]
fn a_right_press_offers_what_can_be_done() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    let position = driver.on_map("video/holiday.mp4");
    let asked = driver.ui.handle(Event::Secondary { position });
    driver.answer(asked);
    assert_eq!(driver.selected(), "video/holiday.mp4");
    driver.press(Role::MenuItem, "Highlight .mp4");
    assert!(driver.app.menu.is_none());
    assert_eq!(driver.loaded().highlight.as_ref().map(|highlight| highlight.total.files), Some(2));
}

#[test]
fn pointing_shows_details_without_selecting() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    let position = driver.on_map("video/holiday.mp4");
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    let moved = driver.ui.handle(Event::PointerMove { pointer, position, kind });
    driver.answer(moved);
    assert!(driver.shows("holiday.mp4") && driver.selected().is_empty());
    let left = driver.ui.handle(Event::PointerLeave);
    driver.answer(left);
    assert!(driver.loaded().pointed_at.is_none());
}

#[test]
fn shortcuts_work_with_control_or_command() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    driver.send(Msg::Pick(driver.node("code")));
    let command = Modifiers { meta: true, ..Modifiers::NONE };
    driver.ui.handle(Event::Modifiers(command));
    let zoomed = driver.ui.press(Key::Down);
    driver.answer(zoomed);
    assert_eq!(driver.loaded().zoom, driver.node("code"));
    let find = driver.ui.press(Key::Character('f'));
    driver.answer(find);
    assert_eq!(driver.ui.focused_key().as_deref(), Some("search"));
}

#[test]
fn private_folders_can_be_included_on_purpose() {
    let home = Folder::named("someone");
    home.file("Documents/letter.txt", 5000);
    home.file("code/main.rs", 5000);
    let mut driver = Driver::sized(Size::new(1200.0, 800.0), Privacy::guarding(&home.path));
    driver.send(Msg::Open(home.path.clone()));
    driver.press(Role::Button, "1 folder not read");
    assert!(driver.shows("Private, and the system would ask first"));
    driver.press(Role::Button, "Include them, asking for each");
    assert_eq!(driver.loaded().tree.file_count(), 2);
    assert!(driver.loaded().tree.skipped.is_empty());
}

#[test]
fn a_folder_that_is_gone_says_so_and_keeps_the_old_view() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    driver.send(Msg::Open(folder.path.join("nowhere")));
    assert!(driver.shows("That folder isn't there any more."));
    driver.press(Role::Button, "Dismiss");
    assert!(driver.app.problem.is_none() && driver.shows("video"));
}

#[test]
fn everything_that_can_be_worked_has_a_name() {
    let folder = sample();
    let mut driver = Driver::reading(&folder.path);
    driver.send(Msg::Search("log".to_owned()));
    let nameless: Vec<_> =
        driver.ui.access_tree().into_iter().filter(|node| node.focusable && node.name.trim().is_empty()).collect();
    assert!(nameless.is_empty(), "{nameless:?}");
    let divider = driver.ui.layout().find("divider").map(|node| node.focusable);
    assert_eq!(divider, Some(true));
}

#[test]
fn it_rests_once_the_button_that_chose_the_folder_has_gone() {
    let folder = sample();
    let mut driver = Driver::new();
    driver.ui.click_key("choose");
    driver.send(Msg::Open(folder.path.clone()));
    driver.ui.run(3.0);
    driver.ui.display_list();
    assert!(!driver.ui.needs_frame());
}
