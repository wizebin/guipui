mod drawing;
mod files;
mod interface;
mod shots;
mod timing;

use guipui::access::Role;
use guipui::event::{Event, Key, PointerId, PointerKind, Response};
use guipui::geometry::{Point, Size};
use guipui::ui::Ui;
use guipui_window::{RawInput, RawKey};

use crate::app::{App, Msg};
use crate::document::Document;
use crate::session::Session;
use crate::view::{STAGE, view};

struct Driver {
    session: Session,
    ui: Ui<Msg>,
}

impl Driver {
    fn new(document: Document) -> Driver {
        let app = App::new(document);
        let ui = Ui::new(Size::new(1360.0, 860.0), view(&app));
        let mut driver = Driver { session: Session::new(app), ui };
        driver.session.start(&mut driver.ui);
        driver.session.settle(&mut driver.ui);
        driver
    }

    fn app(&self) -> &App {
        &self.session.app
    }

    fn answer(&mut self, response: Response<Msg>) {
        for message in response.messages {
            self.session.on_message(&mut self.ui, message);
        }
        self.session.settle(&mut self.ui);
    }

    fn send(&mut self, message: Msg) {
        self.session.on_message(&mut self.ui, message);
        self.session.settle(&mut self.ui);
    }

    fn handle(&mut self, event: Event) {
        let response = self.ui.handle(event);
        self.answer(response);
    }

    fn click(&mut self, key: &str) {
        let at = self.ui.point_on(key);
        self.handle(Event::PointerDown { pointer: PointerId::MOUSE, position: at, kind: PointerKind::Mouse });
        self.handle(Event::PointerUp { pointer: PointerId::MOUSE, position: at });
    }

    fn activate(&mut self, role: Role, name: &str) {
        let response = self.ui.activate_role(role, name);
        self.answer(response);
    }

    fn on_screen(&mut self, x: f32, y: f32) -> Point {
        let stage = self.ui.rect(STAGE);
        let app = &self.session.app;
        let corner = app.camera.corner(app.stage_size);
        Point::new(stage.x + corner.x + x * app.camera.zoom, stage.y + corner.y + y * app.camera.zoom)
    }

    fn stroke(&mut self, points: &[(f32, f32)]) {
        let places: Vec<Point> = points.iter().map(|(x, y)| self.on_screen(*x, *y)).collect();
        let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
        self.handle(Event::PointerDown { pointer, position: places[0], kind });
        for position in &places[1..] {
            self.handle(Event::PointerMove { pointer, position: *position, kind });
        }
        self.handle(Event::PointerUp { pointer, position: places[places.len() - 1] });
    }

    fn key(&mut self, key: RawKey, text: Option<&str>) {
        for down in [true, false] {
            let text = text.filter(|_| down).map(str::to_owned);
            self.session.raw(&mut self.ui, &RawInput::Key { key, down, repeat: false, text, place: String::new() });
        }
        self.session.settle(&mut self.ui);
    }

    fn letter(&mut self, letter: char) {
        self.key(RawKey::Known(Key::Character(letter)), Some(&letter.to_string()));
    }

    fn with_command(&mut self, letter: char) {
        let held = if cfg!(target_os = "macos") { RawKey::Meta } else { RawKey::Control };
        let input = |down: bool| RawInput::Key { key: held, down, repeat: false, text: None, place: String::new() };
        self.session.raw(&mut self.ui, &input(true));
        self.letter(letter);
        self.session.raw(&mut self.ui, &input(false));
    }
}
