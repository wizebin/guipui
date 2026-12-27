pub mod fake;
#[cfg(any(target_os = "macos", windows))]
pub mod screen;

use std::fmt::{Display as Words, Formatter, Result as Written};

use guipui::geometry::Rect;
use guipui::paint::image::Pixmap;

use crate::display::{Display, PixelRect};
use crate::picture::{blank, crop, paste, stretch};

const LONGEST: f32 = 16384.0;

#[derive(Clone, Debug, PartialEq)]
pub struct WindowInfo {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub bounds: Rect,
}

impl WindowInfo {
    pub fn name(&self) -> String {
        if self.title.is_empty() { self.app.clone() } else { format!("{}: {}", self.app, self.title) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Everything,
    Display(u32),
    Window(u32),
    Area { display: u32, area: PixelRect },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fault {
    NoPermission,
    Gone(&'static str),
    Failed(String),
}

impl Words for Fault {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> Written {
        match self {
            Fault::NoPermission => write!(formatter, "This app isn't allowed to record the screen yet."),
            Fault::Gone(what) => write!(formatter, "That {what} isn't there any more."),
            Fault::Failed(why) => write!(formatter, "The picture couldn't be taken: {why}"),
        }
    }
}

pub trait Capture: Send + Sync {
    fn allowed(&self) -> bool;
    fn displays(&self) -> Vec<Display>;
    fn windows(&self) -> Result<Vec<WindowInfo>, Fault>;
    fn display(&self, id: u32) -> Result<Pixmap, Fault>;
    fn window(&self, id: u32) -> Result<Pixmap, Fault>;

    fn area(&self, display: u32, area: &PixelRect) -> Result<Pixmap, Fault> {
        crop(&self.display(display)?, area).ok_or(Fault::Gone("area"))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub picture: Pixmap,
    pub scale: f32,
}

pub fn take(capture: &dyn Capture, displays: &[Display], target: Target) -> Result<Shot, Fault> {
    if !capture.allowed() {
        return Err(Fault::NoPermission);
    }
    let scale_of = |id: u32| displays.iter().find(|display| display.id == id).map_or(1.0, |display| display.scale);
    let shot = match target {
        Target::Everything => everything(capture, displays)?,
        Target::Display(id) => Shot { picture: capture.display(id)?, scale: scale_of(id) },
        Target::Area { display, area } => Shot { picture: capture.area(display, &area)?, scale: scale_of(display) },
        Target::Window(id) => {
            let known = capture.windows()?.into_iter().find(|window| window.id == id).ok_or(Fault::Gone("window"))?;
            let on = displays.iter().find(|display| display.bounds.contains(known.bounds.center()));
            Shot { picture: capture.window(id)?, scale: on.map_or(1.0, |display| display.scale) }
        }
    };
    if shot.picture.width == 0 || shot.picture.height == 0 {
        return Err(Fault::Failed("it came back empty".to_owned()));
    }
    Ok(shot)
}

fn everything(capture: &dyn Capture, displays: &[Display]) -> Result<Shot, Fault> {
    if let [only] = displays {
        return Ok(Shot { picture: capture.display(only.id)?, scale: only.scale });
    }
    let first = displays.first().ok_or(Fault::Gone("display"))?;
    let reach = displays.iter().fold(first.bounds, |reach, display| {
        let (left, top) = (reach.x.min(display.bounds.x), reach.y.min(display.bounds.y));
        let (right, bottom) = (reach.right().max(display.bounds.right()), reach.bottom().max(display.bounds.bottom()));
        Rect::new(left, top, right - left, bottom - top)
    });
    let sharpest = displays.iter().map(Display::density).fold(1.0, f32::max);
    let density = sharpest.min(LONGEST / reach.width.max(reach.height).max(1.0));
    let place = |at: f32| (at * density).round() as u32;
    let mut picture = blank(place(reach.width), place(reach.height));
    for display in displays {
        let (left, top) = (place(display.bounds.x - reach.x), place(display.bounds.y - reach.y));
        let (right, bottom) = (place(display.bounds.right() - reach.x), place(display.bounds.bottom() - reach.y));
        let part = stretch(capture.display(display.id)?, right - left, bottom - top);
        paste(&mut picture, &part, left, top);
    }
    let scale = displays.iter().map(|display| display.scale).fold(1.0, f32::max);
    Ok(Shot { picture, scale })
}

#[cfg(test)]
mod tests {
    use crate::capture::fake::Fake;
    use crate::capture::{Capture, Fault, Target, take};
    use crate::display::PixelRect;

    #[test]
    fn each_target_comes_out_at_its_displays_own_density() {
        let fake = Fake::pair();
        let displays = fake.displays();
        let shot = take(&fake, &displays, Target::Display(1)).expect("a display is taken");
        assert_eq!((shot.picture.width, shot.picture.height, shot.scale), (2880, 1800, 2.0));
        let shot = take(&fake, &displays, Target::Display(2)).expect("a display is taken");
        assert_eq!((shot.picture.width, shot.picture.height, shot.scale), (1920, 1080, 1.0));
        let shot = take(&fake, &displays, Target::Window(11)).expect("a window is taken");
        let window = &fake.windows().expect("windows are listed")[0];
        assert_eq!(shot.picture.width as f32, window.bounds.width * 2.0);
    }

    #[test]
    fn an_area_is_exactly_those_pixels_of_its_display() {
        let fake = Fake::pair();
        let area = PixelRect { x: 301, y: 77, width: 640, height: 361 };
        let shot = take(&fake, &fake.displays(), Target::Area { display: 1, area }).expect("an area is taken");
        let whole = fake.display(1).expect("a display is taken");
        assert_eq!((shot.picture.width, shot.picture.height), (640, 361));
        for (x, y) in [(0, 0), (639, 360), (320, 100)] {
            assert_eq!(shot.picture.pixel(x, y), whole.pixel(x + 301, y + 77));
        }
    }

    #[test]
    fn everything_lays_displays_out_as_they_are_arranged() {
        let fake = Fake::pair();
        let displays = fake.displays();
        let shot = take(&fake, &displays, Target::Everything).expect("the desktop is taken");
        assert_eq!((shot.picture.width, shot.picture.height), ((1440 + 1920) * 2, 1100 * 2));
        let first = fake.display(1).expect("a display is taken");
        assert_eq!(shot.picture.pixel(500, 700), first.pixel(500, 300), "the first is 200 units lower");
        assert_eq!(shot.picture.pixel(10, 10)[3], 0, "and nothing is above it");
    }

    #[test]
    fn nothing_is_taken_without_permission_or_from_what_has_gone() {
        let fake = Fake::pair();
        let displays = fake.displays();
        assert_eq!(take(&fake, &displays, Target::Window(99)), Err(Fault::Gone("window")));
        let refused = Fake::refused();
        assert_eq!(take(&refused, &displays, Target::Display(1)), Err(Fault::NoPermission));
    }
}
