use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use guipui::event::{Event, Modifiers, PointerId, PointerKind, Response};
use guipui::geometry::{Point as UiPoint, Size};
use guipui::platform::MemoryClipboard;
use guipui::text::fonts::Fonts;
use guipui::ui::{Options, Ui};
use kurbo::Point;

use crate::app::{App, Msg};
use crate::document::Document;
use crate::drawing::Drawing;
use crate::render::{Studio, Typefaces};
use crate::view::view;

pub const VARIED: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [
  <!ENTITY brand "#336699">
]>
<!-- made by hand -->
<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink"
     xmlns:maker="http://example.com/maker" width='200mm' height="150mm"
     viewBox="-10 -20 400 300" maker:version = "2">
  <title>Varied &amp; odd</title>
  <metadata><maker:info level="3">kept <b xmlns="http://example.com/b">bold</b></maker:info></metadata>
  <style type="text/css"><![CDATA[ .soft { fill: #88aacc; stroke-width: 3 } /* note */ #big>rect{fill:red} ]]></style>
  <defs>
    <linearGradient id="base"><stop offset="0%" stop-color="&brand;"/><stop offset="1" style="stop-color:white;stop-opacity:.5"/></linearGradient>
    <linearGradient id="sky" xlink:href="#base" gradientTransform="rotate(45)" x2="100%"/>
    <radialGradient id="sun" gradientUnits="userSpaceOnUse" cx="50" cy="60" r="40"><stop stop-color="gold"/><stop offset="1" stop-color="#f80"/></radialGradient>
    <clipPath id="cut"><circle cx="60" cy="60" r="35"/></clipPath>
    <mask id="fade" x="0" y="0" width="1" height="1"><rect width="400" height="300" fill="url(#sky)"/></mask>
    <pattern id="dots" width="8" height="8" patternUnits="userSpaceOnUse"><circle cx="4" cy="4" r="2"/></pattern>
    <symbol id="leaf" viewBox="0 0 10 10"><path d="M0 5q5-5 10 0q-5 5-10 0z"/></symbol>
    <filter id="blur"><feGaussianBlur stdDeviation="2"/></filter>
  </defs>
  <g id="big" transform="translate(20,10) rotate(10)" style="fill : url(#sky) ; opacity:0.9">
    <rect id="box" x="5%" y="10" width="80" height="40" rx="6"/>
    <g transform="scale(1.5 1)"><ellipse class="soft extra" cx="60" cy="90" rx="30" ry="18"/>
      <g><polygon points="10,10 40,15 25,45"  stroke = 'black'/></g></g>
  </g>
  <path id="wave" d="M10 200c20-30 40-30 60 0s40 30 60 0 a20 30 15 0 1 40 0 h10v-20z" fill="url(#sun)"/>
  <circle cx="60" cy="60" r="50" clip-path="url(#cut)" fill="url('#dots')"/>
  <rect x="200" y="20" width="60" height="60" mask="url(#fade)" filter="url(#blur)"/>
  <use xlink:href="#leaf" x="250" y="150" width="60" height="60" fill="green"/>
  <text x="200" y="250" font-size="24">Hello <tspan font-weight="bold">there</tspan> &#169;</text>
  <line x1="0" y1="0" x2="50" y2="30" stroke="&brand;"/>
  <unknown thing="1"><inner/></unknown>
  <?keep me?>
</svg>
<!-- the end -->
"##;

pub fn drawing(text: &str) -> Drawing {
    Drawing::new(Document::parse(text).expect("the drawing parses"), Typefaces::none())
}

pub fn blank() -> Drawing {
    Drawing::new(Document::blank(400.0, 300.0), Typefaces::none())
}

pub struct Bench {
    pub app: App,
    pub ui: Ui<Msg>,
    pub clipboard: MemoryClipboard,
}

impl Bench {
    pub fn new() -> Bench {
        Bench::sized(1360.0, 860.0, Typefaces::none())
    }

    pub fn sized(width: f32, height: f32, typefaces: Typefaces) -> Bench {
        let clipboard = MemoryClipboard::default();
        let app = App::new(typefaces.clone(), Studio::here(typefaces), clipboard.clone());
        let ui = Ui::new(Size::new(width, height), view(&app));
        let options = Options { tab_moves_focus: true, ..Options::default() };
        let mut bench = Bench { app, ui: ui.with_options(options), clipboard };
        bench.settle();
        bench.ui.focus_key("canvas");
        bench
    }

    pub fn with(text: &str) -> Bench {
        let mut bench = Bench::new();
        bench.app.start(Document::parse(text).expect("the drawing parses"), None);
        bench.app.refresh();
        bench.settle();
        bench
    }

    pub fn write_fonts(mut self, fonts: &Fonts) -> Bench {
        self.ui = self.ui.with_measure(fonts.clone());
        self.settle();
        self
    }

    pub fn settle(&mut self) {
        self.ui.set_keymap(self.app.keymap.clone());
        self.ui.set_root(view(&self.app));
        let canvas = self.ui.rect("canvas");
        self.app.look_at(canvas, 2.0);
        self.ui.set_root(view(&self.app));
        self.app.scene = self.app.editor.drawing.scene();
    }

    pub fn answer(&mut self, response: Response<Msg>) -> bool {
        for message in response.messages {
            self.tell(message);
        }
        response.consumed
    }

    pub fn tell(&mut self, message: Msg) {
        if self.app.update(message) {
            self.settle();
        }
    }

    pub fn event(&mut self, event: Event) -> bool {
        let response = self.ui.handle(event);
        self.answer(response)
    }

    pub fn screen(&self, x: f64, y: f64) -> UiPoint {
        self.app.camera.to_screen(Point::new(x, y)) + UiPoint::new(self.app.canvas.x, self.app.canvas.y)
    }

    pub fn hold(&mut self, modifiers: Modifiers) {
        self.event(Event::Modifiers(modifiers));
    }

    pub fn down(&mut self, x: f64, y: f64) {
        let position = self.screen(x, y);
        self.event(Event::PointerDown { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
    }

    pub fn move_to(&mut self, x: f64, y: f64) {
        let position = self.screen(x, y);
        self.event(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
    }

    pub fn up(&mut self, x: f64, y: f64) {
        let position = self.screen(x, y);
        self.event(Event::PointerUp { pointer: PointerId::MOUSE, position });
    }

    pub fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
        self.down(from.0, from.1);
        for step in 1..=5 {
            let along = f64::from(step) / 5.0;
            self.move_to(from.0 + (to.0 - from.0) * along, from.1 + (to.1 - from.1) * along);
        }
        self.up(to.0, to.1);
    }

    pub fn click(&mut self, x: f64, y: f64) {
        self.down(x, y);
        self.up(x, y);
    }

    pub fn activate_key(&mut self, key: &str) {
        let response = self.ui.click_key(key);
        self.answer(response);
    }

    pub fn typed(&mut self, letters: &str) {
        self.event(Event::Text(letters.to_owned()));
    }

    pub fn text(&self) -> String {
        self.app.editor.drawing.document().write()
    }
}

pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new() -> Folder {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let name = format!("svg-editor-test-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).expect("the folder is new");
        Folder(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}
