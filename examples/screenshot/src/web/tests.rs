use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::Duration;

use gif::DecodeOptions;
use guipui::access::Role;
use guipui::event::{Event, Key, PointerId, PointerKind, Response};
use guipui::geometry::{Point, Rect, Size};
use guipui::ui::Ui;
use guipui_window::app::{App as Shown, Handle};

use crate::app::{Msg, Stage};
use crate::files::is_gif;
use crate::view::page::icon_place;
use crate::web::Page;

/// The page with no browser. What it sends itself is waited for instead.
struct Visitor {
    page: Page,
    ui: Ui<Msg>,
    sent: Receiver<Msg>,
}

impl Visitor {
    fn new(size: Size) -> Visitor {
        let (post, sent) = Handle::apart();
        let mut page = Page::new(post);
        let mut ui = Ui::new(size, page.view());
        page.opened(&mut ui);
        page.show(&mut ui);
        Visitor { page, ui, sent }
    }

    fn take(&mut self, message: Msg) {
        self.page.update(message, &mut self.ui);
        self.page.show(&mut self.ui);
    }

    fn wait_until(&mut self, done: impl Fn(&Page) -> bool) {
        while !done(&self.page) {
            let message = self.sent.recv_timeout(Duration::from_secs(20)).expect("something is sent");
            self.take(message);
        }
    }

    fn answer(&mut self, response: Response<Msg>) {
        response.messages.into_iter().for_each(|message| self.take(message));
    }

    fn press(&mut self, role: Role, name: &str) {
        let pressed = self.ui.activate_role(role, name);
        self.answer(pressed);
    }

    /// As the window does: what no element took as a key may still press or go back.
    fn key(&mut self, key: Key) {
        let pressed = self.ui.press(key);
        let taken = pressed.consumed;
        self.answer(pressed);
        let steered = match key {
            Key::Enter => Event::Activate,
            Key::Escape => Event::Back,
            _ => return,
        };
        if !taken {
            let response = self.ui.handle(steered);
            self.answer(response);
        }
    }

    fn drag(&mut self, from: Point, to: Point) {
        let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
        let events = [
            Event::PointerDown { pointer, position: from, kind },
            Event::PointerMove { pointer, position: to, kind },
            Event::PointerUp { pointer, position: to },
        ];
        for event in events {
            let response = self.ui.handle(event);
            self.answer(response);
        }
    }

    fn shows(&mut self, words: &str) -> bool {
        self.ui.visible_texts().iter().any(|text| text.contains(words))
    }

    fn has(&mut self, name: &str) -> bool {
        self.ui.access_tree().iter().any(|node| node.name == name)
    }

    fn newest(&self) -> &Path {
        self.page.app.shown.as_deref().expect("something was taken")
    }
}

const USUAL: Size = Size::new(1120.0, 780.0);

#[test]
fn it_opens_on_the_panel_with_only_what_a_page_can_do() {
    let mut visitor = Visitor::new(USUAL);
    assert!(visitor.shows("This desktop is made up"));
    for name in ["Quit", "Change", "Copy", "Ask macOS"] {
        assert!(!visitor.has(name), "{name}");
    }
    visitor.key(Key::Escape);
    assert_eq!(visitor.page.app.stage, Stage::Hidden);
    visitor.press(Role::Button, "Screenshot");
    assert_eq!(visitor.page.app.stage, Stage::Panel, "the icon opens it again");
}

#[test]
fn an_area_and_a_window_are_taken_and_held_to_be_downloaded() {
    let mut visitor = Visitor::new(USUAL);
    visitor.press(Role::Button, "Area");
    visitor.drag(Point::new(100.0, 100.0), Point::new(400.0, 300.0));
    assert_eq!(visitor.ui.focused_key().as_deref(), Some("confirm"));
    visitor.key(Key::Enter);
    visitor.wait_until(|page| page.app.stage == Stage::Panel);
    assert!(visitor.shows("600 \u{d7} 400 pixels") && visitor.has("Download"));
    visitor.press(Role::Button, "Window");
    visitor.press(Role::Button, "Garden: Watering plan");
    visitor.wait_until(|page| page.app.stage == Stage::Panel);
    assert_eq!(visitor.page.kept.files().len(), 2);
    let file = visitor.page.kept.files()[visitor.newest()].clone();
    assert!(file.starts_with(b"\x89PNG"));
    for _ in 0..6 {
        visitor.press(Role::Button, "Everything");
        visitor.wait_until(|page| page.app.stage == Stage::Panel);
    }
    assert_eq!(visitor.page.kept.files().len(), 5, "only the recent ones are held");
}

#[test]
fn a_countdown_runs_and_then_takes_it() {
    let mut visitor = Visitor::new(USUAL);
    visitor.press(Role::Button, "Wait 3 seconds");
    visitor.press(Role::Button, "Everything");
    visitor.wait_until(|page| matches!(page.app.stage, Stage::Countdown { left, .. } if left < 2.9));
    visitor.press(Role::Button, "Now");
    visitor.wait_until(|page| page.app.shown.is_some());
    assert!(visitor.page.counting.is_none());
}

#[test]
fn a_gif_is_recorded_a_frame_at_a_time() {
    let mut visitor = Visitor::new(USUAL);
    let begin = |visitor: &mut Visitor| {
        visitor.press(Role::Tab, "GIF");
        visitor.press(Role::Button, "Choose an area to record");
        visitor.drag(Point::new(100.0, 100.0), Point::new(220.0, 180.0));
        visitor.press(Role::Button, "Record GIF");
        let far = Duration::from_millis(400);
        visitor.wait_until(|page| matches!(page.app.stage, Stage::Recording { elapsed, .. } if elapsed > far));
    };
    begin(&mut visitor);
    visitor.press(Role::Button, "Stop");
    visitor.wait_until(|page| page.app.shown.is_some());
    assert!(is_gif(visitor.newest()));
    let file = visitor.page.kept.files()[visitor.newest()].clone();
    let mut decoder = DecodeOptions::new().read_info(&file[..]).expect("it's a GIF");
    assert_eq!((decoder.width(), decoder.height()), (120, 80));
    let mut frames = 0;
    while decoder.read_next_frame().expect("the frame reads").is_some() {
        frames += 1;
    }
    assert!(frames > 1, "{frames} frames");

    begin(&mut visitor);
    visitor.press(Role::Button, "Throw the recording away");
    visitor.wait_until(|page| !page.app.finishing);
    assert_eq!(visitor.page.kept.files().len(), 1);
    assert!(visitor.shows("thrown away"));
}

#[test]
fn the_desktop_follows_the_size_of_the_page() {
    let mut visitor = Visitor::new(USUAL);
    visitor.press(Role::Button, "Area");
    for size in [Size::new(390.0, 700.0), Size::new(2560.0, 1300.0), Size::new(60.0, 40.0)] {
        visitor.ui.resize(size);
        assert!(visitor.page.idle(&mut visitor.ui));
        visitor.page.show(&mut visitor.ui);
        assert_eq!(visitor.page.app.displays[0].logical(), size);
        assert_eq!(visitor.page.app.stage, Stage::Panel, "what was being chosen was on the old one");
        let icon = visitor.ui.rect("icon");
        assert_eq!(icon, Rect { ..icon_place(size) });
    }
}
