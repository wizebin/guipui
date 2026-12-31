use guipui::access::Role;
use guipui::event::{Direction, Event, Key as Press, Modifiers, PointerId, PointerKind, Shortcut};
use guipui::file::File;
use guipui::geometry::{Point as UiPoint, Rect as UiRect};
use guipui::menu::Entry;
use guipui::platform::Platform;
use kurbo::Rect;

use super::support::{Bench, Folder};
use crate::app::commands::Command;
use crate::app::documents::{Chosen, Errand, Saving, Then};
use crate::app::{Dialog, Msg, Popup, Tool};
use crate::document::Document;
use crate::gradient::Sweep;
use crate::operate::painting::{Channel, Coat};
use crate::path::Segment;
use crate::shape::Kind;
use crate::view::menus::menus;

const SHIFT: Modifiers = Modifiers { shift: true, control: false, alt: false, meta: false };
const APPLE: bool = cfg!(target_os = "macos");
const COMMAND: Modifiers = Modifiers { shift: false, control: !APPLE, alt: false, meta: APPLE };
const ALT: Modifiers = Modifiers { shift: false, control: false, alt: true, meta: false };

const TWO: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 600"><g id="pair"><rect id="one" x="100" y="100" width="100" height="60"/><rect id="two" x="300" y="100" width="50" height="50"/></g><circle id="three" cx="600" cy="400" r="50"/></svg>"#;

impl Bench {
    fn chord(&mut self, letter: char, modifiers: Modifiers) {
        self.hold(modifiers);
        self.event(Event::Key(Press::Character(letter)));
        self.hold(Modifiers::default());
    }

    fn chosen(&self) -> Vec<String> {
        let chosen = self.app.editor.selection().iter();
        chosen.map(|key| self.app.scene.item(*key).map_or(String::new(), |item| item.name.to_string())).collect()
    }

    fn bounds(&self) -> Rect {
        self.app.chosen_bounds().expect("something with a size is selected")
    }

    fn fill_field(&mut self, key: &str, words: &str) {
        self.ui.focus_key(key);
        self.chord('a', COMMAND);
        self.typed(words);
        self.event(Event::Key(Press::Enter));
        self.ui.focus_key("canvas");
    }
}

fn close(one: Rect, other: Rect) {
    let off = [one.x0 - other.x0, one.y0 - other.y0, one.x1 - other.x1, one.y1 - other.y1];
    assert!(off.iter().all(|off| off.abs() < 0.6), "{one:?} is not {other:?}");
}

#[test]
fn every_shape_tool_draws_its_shape() {
    let mut bench = Bench::new();
    let tools = [
        (Tool::Rectangle, Kind::Rect),
        (Tool::Ellipse, Kind::Ellipse),
        (Tool::Line, Kind::Line),
        (Tool::Triangle, Kind::Polygon),
        (Tool::Polygon, Kind::Polygon),
        (Tool::Star, Kind::Polygon),
    ];
    for (index, (tool, kind)) in tools.into_iter().enumerate() {
        let letter = tool.letter().to_string();
        bench.typed(&letter);
        assert_eq!(bench.app.tool, tool);
        let x = 100.0 + 110.0 * index as f64;
        bench.drag((x, 300.0), (x + 83.0, 377.0));
        assert_eq!(bench.app.tool, Tool::Select, "ready to adjust what was drawn");
        let [only] = *bench.app.editor.selection() else { panic!("the new shape is selected") };
        assert_eq!(bench.app.scene.item(only).map(|item| item.kind), Some(kind), "{tool:?}");
    }
    assert_eq!(bench.app.scene.shapes().count(), 6);
    bench.chord('z', COMMAND);
    assert_eq!(bench.app.scene.shapes().count(), 5, "each is one step");
}

#[test]
fn shift_and_alt_hold_shapes_square_and_centred() {
    let mut bench = Bench::new();
    bench.tell(Msg::Do(Command::Snapping));
    bench.typed("r");
    bench.hold(SHIFT);
    bench.drag((100.0, 100.0), (180.0, 130.0));
    let bounds = bench.bounds();
    assert!((bounds.width() - bounds.height()).abs() < 0.01 && bounds.width() > 70.0, "{bounds:?}");
    bench.hold(ALT);
    bench.typed("e");
    bench.drag((400.0, 300.0), (440.0, 320.0));
    close(bench.bounds(), Rect::new(360.0, 280.0, 440.0, 320.0));
    bench.hold(Modifiers::default());
}

#[test]
fn the_pen_makes_corners_and_curves_and_closes() {
    let mut bench = Bench::new();
    bench.typed("p");
    bench.click(100.0, 100.0);
    bench.click(200.0, 100.0);
    bench.drag((250.0, 200.0), (250.0, 260.0));
    bench.click(100.0, 100.0);
    assert!(bench.app.pen.is_none(), "closing finishes it");
    let edited = bench.app.edited_points().map(|edited| edited.points);
    let points = edited.or_else(|| {
        bench.typed("a");
        bench.app.edited_points().map(|edited| edited.points)
    });
    let points = points.expect("the path has points");
    assert!(points.is_closed() && points.segments.iter().any(|segment| matches!(segment, Segment::Cubic { .. })));
    bench.typed("p");
    bench.click(400.0, 400.0);
    bench.click(500.0, 400.0);
    bench.event(Event::Key(Press::Enter));
    assert!(bench.app.pen.is_none());
    assert_eq!(bench.app.scene.shapes().count(), 2);
}

#[test]
fn drawing_freehand_leaves_a_smooth_path() {
    let mut bench = Bench::new();
    bench.typed("b");
    bench.down(100.0, 200.0);
    for step in 0..60 {
        let along = f64::from(step) * 5.0;
        bench.move_to(100.0 + along, 200.0 + (along / 40.0).sin() * 50.0);
    }
    bench.up(400.0, 200.0);
    assert_eq!(bench.app.scene.shapes().count(), 1);
    assert_eq!(bench.app.scene.items[0].kind, Kind::Path);
    assert!(bench.text().matches('C').count() < 20, "{}", bench.text());
}

#[test]
fn clicking_reaches_into_groups_and_dragging_moves() {
    let mut bench = Bench::with(TWO);
    bench.click(150.0, 130.0);
    assert_eq!(bench.chosen(), ["pair"]);
    bench.drag((150.0, 130.0), (170.0, 193.0));
    close(bench.bounds(), Rect::new(120.0, 163.0, 370.0, 223.0));
    bench.chord('z', COMMAND);
    close(bench.bounds(), Rect::new(100.0, 100.0, 350.0, 160.0));
    bench.click(700.0, 50.0);
    assert!(bench.chosen().is_empty());
    bench.click(150.0, 130.0);
    bench.click(150.0, 130.0);
    assert_eq!(bench.chosen(), ["one"], "a double click goes in");
    bench.hold(SHIFT);
    bench.click(320.0, 120.0);
    bench.hold(Modifiers::default());
    assert_eq!(bench.chosen(), ["one", "two"]);
    bench.event(Event::Key(Press::Escape));
    bench.event(Event::Key(Press::Escape));
    bench.drag((500.0, 300.0), (700.0, 500.0));
    assert_eq!(bench.chosen(), ["three"], "a marquee takes what it touches");
}

#[test]
fn handles_resize_and_turn() {
    let mut bench = Bench::with(TWO);
    bench.tell(Msg::Do(Command::Snapping));
    bench.click(600.0, 400.0);
    bench.drag((650.0, 450.0), (700.0, 430.0));
    close(bench.bounds(), Rect::new(550.0, 350.0, 700.0, 430.0));
    assert!(bench.text().contains("<ellipse id=\"three\""), "a stretched circle is an ellipse: {}", bench.text());
    let frame = bench.app.selection_frame().expect("there's a frame");
    let handle = bench.app.camera.to_page(bench.app.turn_place(&frame));
    let middle = frame.bounds.center();
    bench.drag((handle.x, handle.y), (middle.x + 200.0, middle.y));
    let bounds = bench.bounds();
    assert!((bounds.width() - 80.0).abs() < 2.0 && (bounds.height() - 150.0).abs() < 2.0, "{bounds:?}");
}

#[test]
fn moving_snaps_to_other_shapes_and_the_command_key_lets_go() {
    let mut bench = Bench::with(TWO);
    bench.click(600.0, 400.0);
    bench.down(600.0, 400.0);
    bench.move_to(500.0, 300.0);
    bench.move_to(398.0, 300.0);
    assert!(!bench.app.guides.is_empty(), "a guide shows what it lined up with");
    bench.up(398.0, 300.0);
    assert!((bench.bounds().center().x - 400.0).abs() < 0.01 || (bench.bounds().x0 - 350.0).abs() < 0.01);
    assert!(bench.app.guides.is_empty());
}

#[test]
fn groups_nest_and_come_apart_from_the_keyboard() {
    let mut bench = Bench::with(TWO);
    bench.chord('a', COMMAND);
    bench.chord('g', COMMAND);
    let [outer] = *bench.app.editor.selection() else { panic!("one group") };
    assert_eq!(bench.app.scene.within(outer).len(), 5);
    bench.chord('g', Modifiers { shift: true, ..COMMAND });
    assert_eq!(bench.chosen(), ["pair", "three"]);
    bench.event(Event::Key(Press::Backspace));
    assert!(bench.app.scene.items.is_empty());
    bench.chord('z', COMMAND);
    bench.chord('z', COMMAND);
    bench.chord('z', COMMAND);
    assert_eq!(bench.text(), TWO, "undoing it all brings back the very same text");
}

#[test]
fn points_handles_and_arcs_are_edited_on_the_canvas() {
    let text = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 600"><path id="it" d="M100 100 L300 100 L300 300" stroke="black" fill="none"/></svg>"#;
    let mut bench = Bench::with(text);
    bench.tell(Msg::Do(Command::Snapping));
    bench.click(200.0, 100.0);
    bench.typed("a");
    bench.drag((300.0, 100.0), (350.0, 150.0));
    assert!(bench.text().contains("M100 100 L350 150 L300 300"), "{}", bench.text());
    bench.click(225.0, 125.0);
    assert_eq!(bench.app.nodes.segment, Some(1));
    let response = bench.ui.activate_role(Role::Button, "Edge: Arc");
    bench.answer(response);
    assert!(bench.text().contains('A'), "{}", bench.text());
    let points = bench.app.edited_points().expect("it has points").points;
    let bend = points.middle(1).expect("the arc has a middle");
    bench.drag((bend.x, bend.y), (260.0, 60.0));
    let points = bench.app.edited_points().expect("it has points").points;
    assert!(points.nearest((260.0, 60.0).into()).expect("there's a nearest").2 < 1.0, "the arc goes where it's pulled");
    assert!(bench.app.field(crate::app::fields::Field::ArcWide).is_some());
}

#[test]
fn fill_outline_and_gradient_from_the_panel() {
    let mut bench = Bench::with(TWO);
    bench.click(600.0, 400.0);
    let press = |bench: &mut Bench, name: &str| {
        let response = bench.ui.activate_role(Role::Button, name);
        assert!(response.consumed, "{name} is there");
        bench.answer(response);
    };
    press(&mut bench, "Outline: Solid");
    press(&mut bench, "Fill: Radial");
    let Some(Coat::Gradient(gradient)) = bench.app.coat(Channel::Fill) else { panic!("a gradient") };
    assert!(gradient.is_radial());
    press(&mut bench, "Fill: Linear");
    press(&mut bench, "Add colour");
    bench.activate_key("well-Fill-1");
    assert!(bench.ui.layout().find("picker").is_some());
    bench.fill_field("hex", "#ff8800");
    let Some(Coat::Gradient(gradient)) = bench.app.coat(Channel::Fill) else { panic!("a gradient") };
    assert_eq!((gradient.stops.len(), gradient.stops[1].ink.hex().as_str()), (3, "#ff8800"));
    bench.tell(Msg::Pick(None));
    bench.fill_field("field-Sweep(Fill)", "90");
    let Some(Coat::Gradient(gradient)) = bench.app.coat(Channel::Fill) else { panic!("a gradient") };
    let Sweep::Linear { from, to } = gradient.sweep else { panic!("a linear one") };
    assert!((from.x - to.x).abs() < 1e-6 && to.y > from.y);
    bench.fill_field("field-StrokeWidth", "7.5");
    assert!(bench.text().contains("stroke-width=\"7.5\""));
    press(&mut bench, "Fill: None");
    assert!(bench.text().contains("fill=\"none\"") && !bench.text().contains("Gradient"));
}

#[test]
fn the_ends_of_a_gradient_are_dragged() {
    let mut bench = Bench::with(TWO);
    bench.click(600.0, 400.0);
    bench.tell(Msg::SwitchGradient { channel: Channel::Fill, radial: false });
    bench.typed("d");
    let before = bench.app.aimed().expect("there's something to aim");
    bench.drag((before.finish.x, before.finish.y), (560.0, 440.0));
    let after = bench.app.aimed().expect("it's still aimed");
    assert!(
        (after.finish - kurbo::Point::new(560.0, 440.0)).hypot() < 1.0 && (after.start - before.start).hypot() < 1.0
    );
    bench.chord('z', COMMAND);
    let undone = bench.app.aimed().expect("undone once");
    assert!((undone.finish - before.finish).hypot() < 1.0, "the whole drag is one step");
}

#[test]
fn numbers_names_and_descriptions_are_typed() {
    let mut bench = Bench::with(TWO);
    bench.click(600.0, 400.0);
    bench.fill_field("field-Left", "10");
    bench.fill_field("field-Width", "200");
    close(bench.bounds(), Rect::new(10.0, 350.0, 210.0, 450.0));
    bench.fill_field("words-Name", "Ball & chain");
    bench.fill_field("words-Description", "A round thing");
    assert!(bench.text().contains("<title>Ball &amp; chain</title><desc>A round thing</desc>"));
    bench.fill_field("field-Width", "wide");
    close(bench.bounds(), Rect::new(10.0, 350.0, 210.0, 450.0));
}

#[test]
fn copying_goes_through_the_clipboard_as_svg() {
    let mut bench = Bench::with(TWO);
    bench.click(600.0, 400.0);
    bench.chord('c', COMMAND);
    let copied = bench.clipboard.contents().expect("something was copied");
    assert!(Document::parse(&copied).expect("it's a drawing").by_id("three").is_some());
    bench.chord('v', COMMAND);
    assert_eq!(bench.app.scene.shapes().count(), 4);
    let mut other = Bench::new();
    other.clipboard.write_clipboard(&copied);
    other.chord('v', COMMAND);
    assert_eq!(other.app.scene.shapes().count(), 1);
    assert_eq!(other.app.editor.selection().len(), 1);
    other.clipboard.write_clipboard("just some words");
    other.chord('v', COMMAND);
    assert_eq!(other.app.scene.shapes().count(), 1);
    assert!(other.app.notice.is_some(), "it says why nothing came");
    bench.chord('x', COMMAND);
    assert_eq!(bench.app.scene.shapes().count(), 3);
}

#[test]
fn files_and_pictures_copied_elsewhere_are_pasted() {
    let folder = Folder::new();
    let path = folder.0.join("drawing.svg");
    std::fs::write(&path, TWO).expect("it's written");
    let mut bench = Bench::new();
    bench.clipboard.write_files(&[path]);
    bench.chord('v', COMMAND);
    assert_eq!(bench.app.scene.items.len(), 5, "a file copied in a file manager comes in as dropping it does");
    let mut bench = Bench::new();
    bench.clipboard.write_kinds("Two shapes", &[("image/svg+xml", TWO.as_bytes())]);
    bench.chord('v', COMMAND);
    assert!(!bench.app.scene.items.is_empty(), "the picture is taken over the words beside it");
    let mut bench = Bench::with(TWO);
    bench.click(600.0, 400.0);
    bench.chord('c', COMMAND);
    let picture = bench.clipboard.read_kind("image/svg+xml").expect("copied as a picture too");
    assert_eq!(bench.clipboard.contents().map(String::into_bytes), Some(picture));
}

#[test]
fn zooming_keeps_what_is_under_the_pointer_and_scrolling_pans() {
    let mut bench = Bench::with(TWO);
    let position = bench.screen(200.0, 150.0);
    bench.event(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
    let before = bench.app.camera.zoom;
    bench.hold(COMMAND);
    bench.event(Event::Scroll { delta: UiPoint::new(0.0, -100.0), position });
    bench.hold(Modifiers::default());
    assert!((bench.app.camera.zoom / before - 1.0).abs() > 0.05);
    let after = bench.screen(200.0, 150.0);
    assert!((after - position).length() < 0.5, "{after:?} was {position:?}");
    let corner = bench.app.camera.corner;
    bench.event(Event::Scroll { delta: UiPoint::new(30.0, 40.0), position });
    assert_ne!(bench.app.camera.corner, corner);
}

#[test]
fn layers_choose_hide_open_and_reorder() {
    let mut bench = Bench::with(TWO);
    let key = |bench: &Bench, name: &str| {
        let named = bench.app.scene.items.iter().find(|item| &*item.name == name);
        named.expect("it's there").key
    };
    let three = key(&bench, "three");
    bench.activate_key(&format!("layer-{}", three.0));
    assert_eq!(bench.chosen(), ["three"]);
    bench.activate_key(&format!("eye-{}", three.0));
    assert!(bench.text().contains("display=\"none\""));
    let pair = key(&bench, "pair");
    let rows = bench.app.rows().len();
    bench.activate_key(&format!("open-{}", pair.0));
    assert_ne!(bench.app.rows().len(), rows);
    if bench.app.rows().len() < rows {
        bench.activate_key(&format!("open-{}", pair.0));
    }
    let two = key(&bench, "two");
    let one = key(&bench, "one");
    let from = bench.ui.rect(&format!("layer-{}", one.0)).center();
    let to = bench.ui.rect(&format!("layer-{}", three.0));
    let pointer = PointerId::MOUSE;
    let kind = PointerKind::Mouse;
    bench.event(Event::PointerDown { pointer, position: from, kind });
    for along in [0.5, 1.0] {
        let y = from.y + (to.y + 2.0 - from.y) * along;
        bench.event(Event::PointerMove { pointer, position: UiPoint::new(from.x, y), kind });
    }
    bench.event(Event::PointerUp { pointer, position: UiPoint::new(from.x, to.y + 2.0) });
    assert_eq!(bench.app.scene.parent(one), None, "dragged out of its group and in front of the rest");
    assert_eq!(bench.app.scene.items.last().map(|item| item.key), Some(one));
    assert_eq!(bench.app.scene.parent(two), Some(pair));
}

#[test]
fn right_clicking_offers_what_can_be_done() {
    let mut bench = Bench::with(TWO);
    let position = bench.screen(150.0, 130.0);
    bench.event(Event::Secondary { position });
    assert!(matches!(bench.app.popup, Some(Popup::Context(_))));
    assert_eq!(bench.chosen(), ["pair"]);
    bench.activate_key("command-Ungroup");
    assert_eq!(bench.app.popup, None);
    assert_eq!(bench.chosen(), ["one", "two"]);
}

#[test]
fn saving_only_writes_where_it_was_told_to() {
    let folder = Folder::new();
    let path = folder.0.join("drawing.svg");
    std::fs::write(&path, TWO).expect("it's written");
    let mut bench = Bench::new();
    bench.tell(Msg::Dropped(File::at(path.as_path())));
    assert_eq!(bench.app.scene.items.len(), 5, "dropping brings it in as a group");
    bench.chord('s', COMMAND);
    assert!(
        matches!(&bench.app.errands[..], [Errand::AskSave { saving: Saving::Drawing, .. }]),
        "with no file it asks"
    );
    assert_eq!(std::fs::read_to_string(&path).expect("it's there"), TWO);

    let mut bench = Bench::new();
    bench.tell(Msg::Chosen(Chosen::Open(File::at(path.as_path()))));
    assert_eq!(bench.app.title(), "drawing.svg");
    bench.click(600.0, 400.0);
    bench.event(Event::Key(Press::Backspace));
    assert_eq!(bench.app.title(), "drawing.svg (edited)");
    bench.tell(Msg::Do(Command::Open));
    assert_eq!(bench.app.dialog, Some(Dialog::Unsaved(Then::Open)));
    bench.activate_key("cancel");
    assert!(!bench.app.may_close());
    bench.tell(Msg::CloseDialog);
    bench.chord('s', COMMAND);
    assert!(bench.app.may_close() && !std::fs::read_to_string(&path).expect("it's there").contains("circle"));

    bench.click(150.0, 130.0);
    bench.event(Event::Key(Press::Backspace));
    std::fs::write(&path, "<svg xmlns='http://www.w3.org/2000/svg'><!-- someone else's, and longer --></svg>")
        .expect("it's written");
    bench.chord('s', COMMAND);
    assert_eq!(bench.app.dialog, Some(Dialog::ChangedElsewhere));
    assert!(std::fs::read_to_string(&path).expect("it's there").contains("someone else"));
    bench.activate_key("cancel");

    bench.chord('z', COMMAND);
    bench.tell(Msg::Do(Command::SelectNone));
    bench.click(330.0, 130.0);
    bench.event(Event::Nav(Direction::Right));
    bench.app.errands.clear();
    bench.chord('e', COMMAND);
    let Some(Errand::AskSave { name, saving }) = bench.app.errands.pop() else { panic!("it asks where") };
    assert_eq!(name, "pair.svg");
    let part = folder.0.join(name);
    bench.tell(Msg::Chosen(Chosen::Save(part.clone(), saving)));
    let part = Document::read(&std::fs::read(part).expect("it's there")).expect("it's a drawing");
    assert!(part.by_id("one").is_some() && part.by_id("three").is_none());
    assert_eq!(bench.app.title(), "drawing.svg (edited)", "saving a part isn't saving the drawing");
}

#[test]
fn a_bad_file_says_so_and_changes_nothing() {
    let folder = Folder::new();
    let path = folder.0.join("bad.svg");
    std::fs::write(&path, [0xff, 0x00, 0x3c]).expect("it's written");
    let mut bench = Bench::with(TWO);
    for message in [
        Msg::Dropped(File::at(path.as_path())),
        Msg::Chosen(Chosen::Open(File::at(path))),
        Msg::Dropped(File::at(folder.0.join("gone.svg"))),
    ] {
        bench.tell(message);
        assert!(bench.app.notice.as_ref().is_some_and(|notice| notice.bad));
        assert_eq!(bench.text(), TWO);
    }
}

#[test]
fn every_control_has_a_role_and_a_name() {
    let mut bench = Bench::with(TWO);
    bench.click(600.0, 400.0);
    bench.tell(Msg::SwitchGradient { channel: Channel::Fill, radial: false });
    for message in [Msg::PickTool(Tool::Nodes), Msg::Do(Command::Shortcuts), Msg::Do(Command::PageSize)] {
        bench.tell(message);
        for node in bench.ui.access_tree() {
            let usable = matches!(node.role, Role::Button | Role::TextInput | Role::Slider | Role::MenuItem);
            assert!(!usable || !node.name.is_empty(), "{node:?}");
        }
        bench.tell(Msg::CloseMenu);
    }
}

#[test]
fn typing_in_a_field_never_reaches_the_drawing() {
    let mut bench = Bench::with(TWO);
    bench.click(600.0, 400.0);
    bench.ui.focus_key("field-Left");
    for _ in 0..8 {
        bench.event(Event::Key(Press::Backspace));
    }
    bench.typed("r");
    bench.chord('a', COMMAND);
    bench.chord('x', COMMAND);
    assert_eq!(bench.chosen(), ["three"]);
    assert_eq!((bench.app.tool, bench.text().as_str()), (Tool::Select, TWO));
}

#[test]
fn the_menus_name_only_commands_that_are_offered_and_ai_clients_see_none_of_them() {
    let mut bench = Bench::with(TWO);
    let infos = bench.ui.commands();
    let mut listed = Vec::new();
    for menu in menus() {
        for entry in menu.entries {
            if let Entry::Command(name) = entry {
                let info = infos.iter().find(|info| info.name == name);
                assert!(info.is_some_and(|info| info.private), "{name}");
                assert!(!listed.contains(&name), "{name} is there twice");
                listed.push(name);
            }
        }
    }
    assert_eq!(listed.len(), infos.iter().filter(|info| info.private).count());
}

#[test]
fn a_shortcut_can_be_changed_and_the_menu_shows_it() {
    let mut bench = Bench::with(TWO);
    bench.click(600.0, 400.0);
    bench.activate_key("menu-title-File");
    bench.activate_key("menu-menu_keyboard_shortcuts");
    assert_eq!(bench.app.dialog, Some(Dialog::Shortcuts));
    bench.ui.focus_key("shortcut-menu_bring_to_front");
    bench.ui.run(1.0);
    bench.activate_key("shortcut-menu_bring_to_front");
    bench.chord('g', COMMAND);
    assert_eq!(bench.app.editor.drawing.scene().items.len(), Bench::with(TWO).app.scene.items.len(), "it isn't used");
    bench.activate_key("clash-take");
    assert_eq!(bench.app.errands, [Errand::SaveShortcuts]);
    bench.activate_key("done");
    bench.activate_key("menu-title-Object");
    let key = Shortcut::main(Press::Character('g')).to_string();
    assert_eq!(bench.ui.visible_texts().iter().filter(|words| **words == key).count(), 1);
    bench.event(Event::Back);
    let before = bench.text();
    bench.chord('g', COMMAND);
    assert!(!bench.text().contains("<g><"), "it no longer groups");
    assert_eq!(bench.text(), before, "the circle is in front already");
}

#[test]
fn the_grid_suits_the_zoom_and_can_be_put_away() {
    let mut bench = Bench::with(TWO);
    let lines = |bench: &mut Bench| {
        let canvas = bench.app.canvas;
        let upright = |rect: &UiRect| rect.width == 1.0 && rect.height == canvas.height;
        let inside = |rect: &UiRect| rect.x >= canvas.x && rect.x < canvas.right();
        let rects = bench.ui.layout().nodes.iter().map(|node| node.rect);
        rects.filter(|rect| upright(rect) && inside(rect)).count()
    };
    for zoom in [0.02, 0.1, 0.33, 0.99, 1.0, 7.3, 64.0] {
        bench.app.camera.zoom = zoom;
        bench.app.refresh();
        bench.settle();
        let most = (bench.app.canvas.width / 10.0) as usize + 1;
        assert!((most / 10..=most).contains(&lines(&mut bench)), "at {zoom}");
    }
    bench.tell(Msg::Do(Command::Grid));
    assert_eq!(lines(&mut bench), 0);
}

#[test]
fn a_number_is_dragged_by_its_name_in_one_step() {
    let mut bench = Bench::with(TWO);
    bench.click(600.0, 400.0);
    let field = bench.ui.rect("field-Left");
    let at = |along: f32| UiPoint::new(field.x - 12.0 + along, field.y + field.height / 2.0);
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    bench.event(Event::PointerDown { pointer, position: at(0.0), kind });
    for along in [5.0, 30.0, 65.0] {
        bench.event(Event::PointerMove { pointer, position: at(along), kind });
    }
    bench.event(Event::PointerUp { pointer, position: at(65.0) });
    close(bench.bounds(), Rect::new(610.0, 350.0, 710.0, 450.0));
    bench.tell(Msg::Do(Command::Undo));
    close(bench.bounds(), Rect::new(550.0, 350.0, 650.0, 450.0));
    assert!(bench.app.editor.undo_label().is_none());
    bench.event(Event::PointerDown { pointer, position: at(0.0), kind });
    for along in [5.0, 30.0] {
        bench.event(Event::PointerMove { pointer, position: at(along), kind });
    }
    bench.event(Event::Key(Press::Escape));
    bench.event(Event::PointerUp { pointer, position: at(30.0) });
    close(bench.bounds(), Rect::new(550.0, 350.0, 650.0, 450.0));
    assert!(bench.app.editor.undo_label().is_none(), "one that's put back is no step");
}
