use guipui::geometry::{Point, Rect, Size};

const MARGIN: f32 = 8.0;
const ICON_GAP: f32 = 6.0;
const BAR_GAP: f32 = 12.0;
const TOP_GAP: f32 = 56.0;

/// Places on the desktop are in the system's own units: points on macOS, physical pixels on Windows.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub id: u32,
    pub name: String,
    pub bounds: Rect,
    pub pixels: (u32, u32),
    pub scale: f32,
    pub primary: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Display {
    pub fn logical(&self) -> Size {
        Size::new(self.pixels.0 as f32 / self.scale, self.pixels.1 as f32 / self.scale)
    }

    pub fn density(&self) -> f32 {
        self.pixels.0 as f32 / self.bounds.width.max(1.0)
    }

    fn units(&self, logical: f32) -> f32 {
        logical * self.scale / self.density()
    }

    fn units_of(&self, size: Size) -> Size {
        Size::new(self.units(size.width), self.units(size.height))
    }

    pub fn local(&self, rect: &Rect) -> Rect {
        let ratio = self.density() / self.scale;
        Rect::new(
            (rect.x - self.bounds.x) * ratio,
            (rect.y - self.bounds.y) * ratio,
            rect.width * ratio,
            rect.height * ratio,
        )
    }

    pub fn on_desktop(&self, area: &PixelRect) -> Rect {
        let density = self.density();
        Rect::new(
            self.bounds.x + area.x as f32 / density,
            self.bounds.y + area.y as f32 / density,
            area.width as f32 / density,
            area.height as f32 / density,
        )
    }

    pub fn pixels_of(&self, local: &Rect) -> PixelRect {
        let (wide, tall) = self.pixels;
        let edge = |at: f32, most: u32| ((at * self.scale).round().max(0.0) as u32).min(most);
        let (left, top) = (edge(local.x, wide), edge(local.y, tall));
        let (right, bottom) = (edge(local.right(), wide), edge(local.bottom(), tall));
        PixelRect { x: left, y: top, width: right.saturating_sub(left), height: bottom.saturating_sub(top) }
    }

    pub fn place_top(&self, size: Size) -> Point {
        let size = self.units_of(size);
        Point::new(self.bounds.center().x - size.width * 0.5, self.bounds.y + self.units(TOP_GAP))
    }

    pub fn place_by_icon(&self, icon: &Rect, size: Size) -> Point {
        let size = self.units_of(size);
        let (margin, gap) = (self.units(MARGIN), self.units(ICON_GAP));
        let x = icon.center().x - size.width * 0.5;
        let above = icon.center().y > self.bounds.center().y;
        let y = if above { icon.y - gap - size.height } else { icon.bottom() + gap };
        clamped(Rect::new(x, y, size.width, size.height), &self.bounds, margin)
    }
}

fn clamped(rect: Rect, bounds: &Rect, margin: f32) -> Point {
    let x = rect.x.min(bounds.right() - margin - rect.width).max(bounds.x + margin);
    let y = rect.y.min(bounds.bottom() - margin - rect.height).max(bounds.y + margin);
    Point::new(x, y)
}

pub fn primary(displays: &[Display]) -> usize {
    displays.iter().position(|display| display.primary).unwrap_or(0)
}

/// Finds the display an icon is on and its place in desktop units, from the physical pixels `tray-icon` gives.
///
/// On macOS those are points multiplied by the scale of a display it doesn't name, so each display is tried.
pub fn locate_icon(displays: &[Display], physical: &Rect) -> Option<(usize, Rect)> {
    let tried = displays.iter().enumerate().filter_map(|(index, display)| {
        let density = display.density();
        let rect =
            Rect::new(physical.x / density, physical.y / density, physical.width / density, physical.height / density);
        let edge = (rect.y - display.bounds.y).abs().min((display.bounds.bottom() - rect.bottom()).abs());
        display.bounds.contains(rect.center()).then_some((index, rect, edge))
    });
    tried.min_by(|first, second| first.2.total_cmp(&second.2)).map(|(index, rect, _)| (index, rect))
}

pub fn place_bar(displays: &[Display], shown_on: usize, area: &PixelRect, size: Size) -> Option<(usize, Point)> {
    let home = displays.get(shown_on)?;
    let area = home.on_desktop(area);
    let (wanted, gap) = (home.units_of(size), home.units(BAR_GAP));
    let across = area.center().x - wanted.width * 0.5;
    let down = area.center().y - wanted.height * 0.5;
    let beside = [
        Point::new(across, area.bottom() + gap),
        Point::new(across, area.y - gap - wanted.height),
        Point::new(area.right() + gap, down),
        Point::new(area.x - gap - wanted.width, down),
    ];
    let clear = |corner: &Point| !Rect::new(corner.x, corner.y, wanted.width, wanted.height).intersects(&area);
    let nearby = beside
        .into_iter()
        .map(|corner| {
            clamped(Rect::new(corner.x, corner.y, wanted.width, wanted.height), &home.bounds, home.units(MARGIN))
        })
        .find(clear)
        .map(|corner| (shown_on, corner));
    nearby.or_else(|| {
        let (index, other) = displays.iter().enumerate().find(|(index, _)| *index != shown_on)?;
        Some((index, other.place_top(size)))
    })
}

#[cfg(test)]
mod tests {
    use guipui::geometry::{Point, Rect, Size};

    use super::{Display, PixelRect, locate_icon, place_bar};

    fn mac_pair() -> Vec<Display> {
        vec![
            Display {
                id: 1,
                name: "Built-in".to_owned(),
                bounds: Rect::new(0.0, 0.0, 1440.0, 900.0),
                pixels: (2880, 1800),
                scale: 2.0,
                primary: true,
            },
            Display {
                id: 2,
                name: "Side".to_owned(),
                bounds: Rect::new(1440.0, -200.0, 1920.0, 1080.0),
                pixels: (1920, 1080),
                scale: 1.0,
                primary: false,
            },
        ]
    }

    fn windows_scaled() -> Display {
        Display {
            id: 3,
            name: "Scaled".to_owned(),
            bounds: Rect::new(-2880.0, 0.0, 2880.0, 1620.0),
            pixels: (2880, 1620),
            scale: 1.5,
            primary: false,
        }
    }

    #[test]
    fn both_systems_units_come_out_as_the_same_logical_place() {
        let mac = &mac_pair()[0];
        assert_eq!(mac.logical(), Size::new(1440.0, 900.0));
        assert_eq!(mac.local(&Rect::new(10.0, 20.0, 300.0, 200.0)), Rect::new(10.0, 20.0, 300.0, 200.0));
        let windows = windows_scaled();
        assert_eq!(windows.logical(), Size::new(1920.0, 1080.0));
        assert_eq!(windows.local(&Rect::new(-2730.0, 30.0, 300.0, 150.0)), Rect::new(100.0, 20.0, 200.0, 100.0));
    }

    #[test]
    fn an_area_becomes_physical_pixels_and_never_leaves_the_display() {
        let mac = &mac_pair()[0];
        let area = mac.pixels_of(&Rect::new(10.5, 20.0, 100.0, 50.0));
        assert_eq!(area, PixelRect { x: 21, y: 40, width: 200, height: 100 });
        let over = mac.pixels_of(&Rect::new(-20.0, 850.0, 2000.0, 400.0));
        assert_eq!(over, PixelRect { x: 0, y: 1700, width: 2880, height: 100 });
    }

    #[test]
    fn the_icon_is_found_on_either_display() {
        let displays = mac_pair();
        let on_first = locate_icon(&displays, &Rect::new(2000.0, 0.0, 60.0, 48.0));
        assert_eq!(on_first, Some((0, Rect::new(1000.0, 0.0, 30.0, 24.0))));
        let on_second = locate_icon(&displays, &Rect::new(3000.0, -200.0, 30.0, 24.0));
        assert_eq!(on_second, Some((1, Rect::new(3000.0, -200.0, 30.0, 24.0))));
        assert_eq!(locate_icon(&displays, &Rect::new(90_000.0, 0.0, 30.0, 24.0)), None);
    }

    #[test]
    fn the_panel_hangs_under_a_menu_bar_and_stands_on_a_taskbar() {
        let size = Size::new(300.0, 400.0);
        let mac = &mac_pair()[0];
        assert_eq!(mac.place_by_icon(&Rect::new(1000.0, 0.0, 30.0, 24.0), size), Point::new(865.0, 30.0));
        let at_edge = mac.place_by_icon(&Rect::new(1400.0, 0.0, 30.0, 24.0), size);
        assert_eq!(at_edge.x, 1440.0 - 8.0 - 300.0, "kept on the display");
        let windows = windows_scaled();
        let corner = windows.place_by_icon(&Rect::new(-1000.0, 1572.0, 36.0, 48.0), size);
        assert_eq!(corner, Point::new(-982.0 - 225.0, 1572.0 - 9.0 - 600.0), "sizes are scaled to physical pixels");
    }

    #[test]
    fn the_recording_bar_is_never_over_what_is_recorded() {
        let displays = mac_pair();
        let size = Size::new(280.0, 48.0);
        let areas = [
            PixelRect { x: 400, y: 400, width: 800, height: 600 },
            PixelRect { x: 0, y: 900, width: 2880, height: 900 },
            PixelRect { x: 0, y: 0, width: 600, height: 1800 },
            PixelRect { x: 2000, y: 0, width: 880, height: 1800 },
        ];
        for area in areas {
            let (display, corner) = place_bar(&displays, 0, &area, size).expect("there's room");
            assert_eq!(display, 0);
            let bar = Rect::new(corner.x, corner.y, size.width, size.height);
            assert!(!bar.intersects(&displays[0].on_desktop(&area)), "{bar:?} is over {area:?}");
        }
        let whole = PixelRect { x: 0, y: 0, width: 2880, height: 1800 };
        assert_eq!(place_bar(&displays, 0, &whole, size).map(|(display, _)| display), Some(1));
        assert_eq!(place_bar(&displays[..1], 0, &whole, size), None);
    }
}
