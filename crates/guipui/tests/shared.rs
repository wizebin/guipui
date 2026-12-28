use std::path::PathBuf;
use std::sync::Arc;

use guipui::element::TextContent;
use guipui::element::{Element, canvas, column, row, text};
use guipui::event::{Event, PointerId, PointerKind};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::Color;
use guipui::paint::canvas::Canvas;
use guipui::paint::display::DrawCommand;
use guipui::platform::{MemoryClipboard, Platform};
use guipui::text::words::IntoText;
use guipui::ui::Ui;

#[test]
fn an_arc_of_words_is_shown_without_being_copied() {
    let words: Arc<str> = "shared".into();
    assert!(Arc::ptr_eq(&words.clone().into_text(), &words) && Arc::ptr_eq(&(&words).into_text(), &words));
    let made: Vec<Element<()>> = vec![text(Arc::<str>::from("a")), text("a".to_owned()), text("a"), text('a')];
    let mut ui = Ui::new(Size::new(100.0, 100.0), column().children(made));
    assert_eq!(ui.visible_texts(), ["a"; 4]);
}

#[test]
fn what_text_is_measured_with_can_be_asked() {
    let ui = Ui::new(Size::new(100.0, 100.0), row::<()>());
    assert_eq!(ui.measure().measure(&TextContent::new("four"), f32::INFINITY).width, 32.0);
}

#[test]
fn copied_files_are_found_again_and_replaced_by_words() {
    let mut clipboard = MemoryClipboard::default();
    let files = [PathBuf::from("/tmp/one"), PathBuf::from("/tmp/two")];
    assert!(clipboard.write_files(&files));
    assert_eq!(clipboard.read_files(), files);
    assert_eq!(clipboard.read_clipboard().as_deref(), Some("/tmp/one\n/tmp/two"));
    clipboard.write_clipboard("words");
    assert!(clipboard.read_files().is_empty());
}

#[test]
fn an_outline_takes_no_room_and_is_drawn_over_what_is_inside() {
    let picture = Canvas::new(40, 40);
    let ringed = |root: Element<()>| root.size(40, 40).radius(8).child(canvas(&picture)).key("picture");
    let root = column()
        .align(guipui::style::Align::Start)
        .child(ringed(row()).outline(2, Color::WHITE).outline_gap(3))
        .child(row().key("next").size(10, 10).background(Color::BLACK));
    let mut ui = Ui::new(Size::new(200.0, 200.0), root);
    assert_eq!(ui.find("next").unwrap().rect.y, 40.0);
    let commands = ui.display_list();
    let drawn = |wanted: &dyn Fn(&DrawCommand) -> bool| commands.iter().position(wanted).unwrap();
    let ring = drawn(&|command| {
        matches!(command, DrawCommand::Rect { rect, border: Some(border), radius, .. }
            if *rect == Rect::new(-5.0, -5.0, 50.0, 50.0) && border.width == 2.0 && radius.top_left == 13.0)
    });
    assert!(ring > drawn(&|command| matches!(command, DrawCommand::Image { .. })));
}

#[test]
fn an_outline_can_come_with_the_pointer() {
    let root = row::<()>().key("one").size(20, 20).on_press(()).hovered(|paint| paint.outline(2, Color::WHITE));
    let mut ui = Ui::new(Size::new(100.0, 100.0), root);
    let rings = |ui: &mut Ui<()>| {
        let ring = |command: &&DrawCommand| matches!(command, DrawCommand::Rect { border: Some(_), .. });
        ui.display_list().iter().filter(ring).count()
    };
    assert_eq!(rings(&mut ui), 0);
    ui.handle(Event::PointerMove {
        pointer: PointerId::MOUSE,
        position: Point::new(5.0, 5.0),
        kind: PointerKind::Mouse,
    });
    assert_eq!(rings(&mut ui), 1);
}
