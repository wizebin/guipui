use std::collections::HashMap;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(any(target_arch = "wasm32", test))]
use guipui::geometry::Size;
use guipui::geometry::{Point, Rect};
use guipui::paint::Color;
use guipui::paint::canvas::{Canvas, Painter, Path};
use guipui::paint::image::Pixmap;

use crate::capture::{Capture, Fault, WindowInfo};
use crate::display::{Display, PixelRect};
use crate::picture::crop;

const TITLE_BAR: f32 = 30.0;
const MENU_BAR: f32 = 26.0;
const STEPS: f32 = 48.0;
/// Drawing a larger page at twice the density would hold it up.
#[cfg(any(target_arch = "wasm32", test))]
const MOST_DENSE: f32 = 2_600_000.0;
/// The windows' insides overlap when they're drawn any smaller.
#[cfg(any(target_arch = "wasm32", test))]
const SMALLEST: f32 = 0.7;

pub struct Fake {
    displays: Vec<Display>,
    windows: Vec<WindowInfo>,
    allowed: bool,
    moving: bool,
    taken: AtomicU32,
    drawn: Mutex<HashMap<u32, Arc<Pixmap>>>,
}

struct Pen<'a, 'b> {
    painter: &'a mut Painter<'b>,
    origin: Point,
    density: f32,
}

impl Pen<'_, '_> {
    fn point(&self, at: Point) -> Point {
        Point::new((at.x - self.origin.x) * self.density, (at.y - self.origin.y) * self.density)
    }

    fn rect(&mut self, rect: Rect, radius: f32, color: Color) {
        let corner = self.point(Point::new(rect.x, rect.y));
        let shape = Rect::new(corner.x, corner.y, rect.width * self.density, rect.height * self.density);
        self.painter.rect(shape, radius * self.density, color);
    }

    fn circle(&mut self, center: Point, radius: f32, color: Color) {
        let center = self.point(center);
        self.painter.circle(center, radius * self.density, color);
    }

    fn line(&mut self, points: &[Point], width: f32, color: Color) {
        let points: Vec<Point> = points.iter().map(|at| self.point(*at)).collect();
        self.painter.path(&points, width * self.density, color);
    }
}

fn display(id: u32, name: &str, bounds: Rect, scale: f32) -> Display {
    let pixels = ((bounds.width * scale) as u32, (bounds.height * scale) as u32);
    Display { id, name: name.to_owned(), bounds, pixels, scale, primary: id == 1 }
}

fn window(id: u32, app: &str, title: &str, bounds: Rect) -> WindowInfo {
    WindowInfo { id, app: app.to_owned(), title: title.to_owned(), bounds }
}

impl Fake {
    fn new(displays: Vec<Display>, windows: Vec<WindowInfo>) -> Fake {
        Fake { displays, windows, allowed: true, moving: false, taken: AtomicU32::new(0), drawn: Mutex::default() }
    }

    pub fn pair() -> Fake {
        Fake::new(
            vec![
                display(1, "Laptop", Rect::new(0.0, 0.0, 1440.0, 900.0), 2.0),
                display(2, "Desk", Rect::new(1440.0, -200.0, 1920.0, 1080.0), 1.0),
            ],
            vec![
                window(11, "Garden", "Watering plan", Rect::new(180.0, 150.0, 620.0, 420.0)),
                window(12, "Weather", "This week", Rect::new(660.0, 320.0, 560.0, 400.0)),
                window(13, "Notes", "Shopping", Rect::new(1700.0, 40.0, 700.0, 520.0)),
            ],
        )
    }

    pub fn over(displays: Vec<Display>) -> Fake {
        let Some(first) = displays.iter().find(|display| display.primary).or(displays.first()) else {
            return Fake::single();
        };
        let mut windows = Fake::pair().windows;
        for window in &mut windows {
            window.bounds = window.bounds.translate(Point::new(first.bounds.x, first.bounds.y));
        }
        Fake::new(displays, windows)
    }

    /// A desktop with one display as large as a page.
    #[cfg(any(target_arch = "wasm32", test))]
    pub fn filling(size: Size) -> Fake {
        let bounds = Rect::new(0.0, 0.0, size.width, size.height);
        let scale = if size.width * size.height > MOST_DENSE { 1.0 } else { 2.0 };
        let mut fake = Fake::over(vec![display(1, "Laptop", bounds, scale)]).moving();
        let ratio = (size.width / 1440.0).min(size.height / 900.0).clamp(SMALLEST, 1.0);
        for window in &mut fake.windows {
            let Rect { x, y, width, height } = window.bounds;
            window.bounds = Rect::new(x * ratio, y * ratio, width * ratio, height * ratio);
        }
        fake
    }

    pub fn single() -> Fake {
        let Fake { mut displays, mut windows, .. } = Fake::pair();
        displays.truncate(1);
        windows.truncate(2);
        Fake::new(displays, windows)
    }

    pub fn moving(self) -> Fake {
        Fake { moving: true, ..self }
    }

    #[cfg(test)]
    pub fn refused() -> Fake {
        Fake { allowed: false, ..Fake::pair() }
    }

    fn still(&self, id: u32) -> Result<Arc<Pixmap>, Fault> {
        let mut drawn = self.drawn.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(picture) = drawn.get(&id) {
            return Ok(picture.clone());
        }
        let display = self.displays.iter().find(|display| display.id == id).ok_or(Fault::Gone("display"))?;
        let canvas = Canvas::new(display.pixels.0, display.pixels.1);
        let origin = Point::new(display.bounds.x, display.bounds.y);
        canvas.draw(|painter| {
            let mut pen = Pen { painter, origin, density: display.density() };
            wallpaper(&mut pen, display);
            for window in self.windows.iter().rev() {
                shown_window(&mut pen, window);
            }
        });
        let picture = canvas.picture();
        drawn.insert(id, picture.clone());
        Ok(picture)
    }
}

impl Capture for Fake {
    fn allowed(&self) -> bool {
        self.allowed
    }

    fn displays(&self) -> Vec<Display> {
        self.displays.clone()
    }

    fn windows(&self) -> Result<Vec<WindowInfo>, Fault> {
        if self.allowed { Ok(self.windows.clone()) } else { Err(Fault::NoPermission) }
    }

    fn display(&self, id: u32) -> Result<Pixmap, Fault> {
        self.still(id).map(|picture| (*picture).clone())
    }

    fn window(&self, id: u32) -> Result<Pixmap, Fault> {
        let known = self.windows.iter().find(|window| window.id == id).ok_or(Fault::Gone("window"))?;
        let on = self.displays.iter().find(|display| display.bounds.contains(known.bounds.center()));
        let density = on.map_or(1.0, Display::density);
        let canvas = Canvas::new((known.bounds.width * density) as u32, (known.bounds.height * density) as u32);
        let origin = Point::new(known.bounds.x, known.bounds.y);
        canvas.draw(|painter| shown_window(&mut Pen { painter, origin, density }, known));
        Ok((*canvas.picture()).clone())
    }

    fn area(&self, id: u32, area: &PixelRect) -> Result<Pixmap, Fault> {
        let picture = crop(&*self.still(id)?, area).ok_or(Fault::Gone("area"))?;
        if !self.moving {
            return Ok(picture);
        }
        let turn = self.taken.fetch_add(1, Ordering::Relaxed) as f32 / STEPS * TAU;
        let middle = Point::new(area.width as f32 * 0.5, area.height as f32 * 0.5);
        let reach = middle.x.min(middle.y) * 0.6;
        let canvas = Canvas::new(area.width, area.height);
        canvas.draw(|painter| {
            painter.picture(&picture, Point::ZERO);
            let at = Point::new(middle.x + turn.cos() * reach, middle.y + turn.sin() * reach);
            painter.circle(at, reach * 0.2, Color::hex(0xff_7a59));
        });
        Ok((*canvas.picture()).clone())
    }
}

fn wallpaper(pen: &mut Pen, display: &Display) {
    let (wide, tall) = (display.pixels.0 as f32, display.pixels.1 as f32);
    let sky = |from: Color, to: Color| move |at: Point| from.mix(to, (at.y / tall).clamp(0.0, 1.0));
    let whole = Path::polygon(&[Point::ZERO, Point::new(wide, 0.0), Point::new(wide, tall), Point::new(0.0, tall)]);
    pen.painter.fill_with(&whole, sky(Color::hex(0x24_3b6b), Color::hex(0xf0_a58f)));
    let hills =
        [(0.62, 0.10, Color::hex(0x6a_5a8c)), (0.74, 0.08, Color::hex(0x4a_4778)), (0.86, 0.06, Color::hex(0x2c_3159))];
    for (place, (level, swell, color)) in hills.into_iter().enumerate() {
        let height = |across: f32| tall * (level + swell * ((across * 1.3 + place as f32 * 0.37) * TAU).sin());
        let mut hill = Path::new();
        hill.move_to(Point::new(0.0, tall));
        for step in 0..=60 {
            let across = step as f32 / 60.0;
            hill.line_to(Point::new(wide * across, height(across)));
        }
        hill.line_to(Point::new(wide, tall));
        hill.close();
        pen.painter.fill(&hill, color);
    }
    let bounds = display.bounds;
    pen.rect(Rect::new(bounds.x, bounds.y, bounds.width, MENU_BAR), 0.0, Color::hex(0x10_1830).with_alpha(0.7));
    for (place, width) in [34.0, 46.0, 40.0, 52.0].into_iter().enumerate() {
        let left = bounds.x + 20.0 + place as f32 * 70.0;
        pen.rect(Rect::new(left, bounds.y + 10.0, width, 6.0), 3.0, Color::WHITE.with_alpha(0.85));
    }
}

fn shown_window(pen: &mut Pen, window: &WindowInfo) {
    let bounds = window.bounds;
    let (left, top) = (bounds.x, bounds.y);
    pen.rect(bounds, 10.0, Color::hex(0xf7_f8fb));
    pen.rect(Rect::new(left, top, bounds.width, TITLE_BAR), 10.0, Color::hex(0xe3_e6ee));
    pen.rect(Rect::new(left, top + TITLE_BAR - 10.0, bounds.width, 10.0), 0.0, Color::hex(0xe3_e6ee));
    for (place, color) in [0xff_6058, 0xff_bd2e, 0x28_c840].into_iter().enumerate() {
        pen.circle(Point::new(left + 18.0 + place as f32 * 20.0, top + 15.0), 6.0, Color::hex(color));
    }
    pen.rect(Rect::new(bounds.center().x - 50.0, top + 12.0, 100.0, 6.0), 3.0, Color::hex(0x9a_a2b5));
    let inside = Rect::new(left + 24.0, top + 54.0, bounds.width - 48.0, bounds.height - 78.0);
    match window.id % 3 {
        2 => plan(pen, &inside),
        0 => forecast(pen, &inside),
        _ => notes(pen, &inside),
    }
}

fn plan(pen: &mut Pen, inside: &Rect) {
    pen.rect(Rect::new(inside.x, inside.y, 180.0, 12.0), 6.0, Color::hex(0x2b_3350));
    let colors = [0x4c_af7d, 0x5b_8def, 0xf2_b04a, 0xe0_6c8f, 0x8c_74e8, 0x3f_b5c4];
    let (wide, tall) = ((inside.width - 32.0) / 3.0, (inside.height - 56.0) / 2.0);
    for (place, color) in colors.into_iter().enumerate() {
        let (column, row) = ((place % 3) as f32, (place / 3) as f32);
        let (x, y) = (inside.x + column * (wide + 16.0), inside.y + 32.0 + row * (tall + 16.0));
        let color = Color::hex(color);
        pen.rect(Rect::new(x, y, wide, tall), 10.0, color.mix(Color::WHITE, 0.78));
        pen.circle(Point::new(x + 28.0, y + 30.0), 13.0, color);
        pen.rect(Rect::new(x + 52.0, y + 22.0, wide * 0.42, 7.0), 3.5, Color::hex(0x4a_5270));
        pen.rect(Rect::new(x + 52.0, y + 36.0, wide * 0.28, 5.0), 2.5, Color::hex(0xa0_a7ba));
        pen.rect(Rect::new(x + 16.0, y + tall - 24.0, wide - 32.0, 8.0), 4.0, Color::WHITE);
        let done = (wide - 32.0) * (0.3 + 0.12 * place as f32);
        pen.rect(Rect::new(x + 16.0, y + tall - 24.0, done, 8.0), 4.0, color);
    }
}

fn forecast(pen: &mut Pen, inside: &Rect) {
    pen.rect(Rect::new(inside.x, inside.y, 140.0, 12.0), 6.0, Color::hex(0x2b_3350));
    let base = inside.bottom() - 20.0;
    let step = inside.width / 7.0;
    let warmth = [0.42, 0.55, 0.5, 0.72, 0.86, 0.7, 0.6];
    let top_of = |share: f32| base - share * (inside.height - 70.0);
    for (day, share) in warmth.into_iter().enumerate() {
        let (left, top) = (inside.x + day as f32 * step + step * 0.25, top_of(share));
        pen.rect(Rect::new(left, top, step * 0.5, base - top), 6.0, Color::hex(0x5b_8def).with_alpha(0.35));
        pen.rect(Rect::new(left, base + 8.0, step * 0.5, 5.0), 2.5, Color::hex(0xa0_a7ba));
    }
    let line: Vec<Point> = warmth
        .into_iter()
        .enumerate()
        .map(|(day, share)| Point::new(inside.x + (day as f32 + 0.5) * step, top_of(share)))
        .collect();
    pen.line(&line, 3.0, Color::hex(0xf2_7a54));
    for at in line {
        pen.circle(at, 5.0, Color::hex(0xf2_7a54));
    }
}

fn notes(pen: &mut Pen, inside: &Rect) {
    for (place, share) in [0.4, 0.8, 0.65, 0.72, 0.3, 0.55, 0.6, 0.25].into_iter().enumerate() {
        let y = inside.y + place as f32 * 44.0;
        pen.rect(Rect::new(inside.x, y, 18.0, 18.0), 5.0, Color::hex(0xd5_d9e2));
        pen.rect(Rect::new(inside.x + 32.0, y + 5.0, (inside.width - 32.0) * share, 8.0), 4.0, Color::hex(0x6b_7390));
    }
}
