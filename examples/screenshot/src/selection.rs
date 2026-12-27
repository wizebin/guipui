use guipui::geometry::{Point, Rect, Size};
use guipui::platform::Cursor;

const CLICK: f32 = 3.0;
const FIRST: Size = Size::new(480.0, 320.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::Left, Edge::Top, Edge::Right, Edge::Bottom];

    pub fn name(self) -> &'static str {
        match self {
            Edge::Left => "Left edge",
            Edge::Top => "Top edge",
            Edge::Right => "Right edge",
            Edge::Bottom => "Bottom edge",
        }
    }

    fn across(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    New,
    Move,
    Side(Edge),
    Corner(Edge, Edge),
}

impl Grip {
    pub const CORNERS: [Grip; 4] = [
        Grip::Corner(Edge::Left, Edge::Top),
        Grip::Corner(Edge::Right, Edge::Top),
        Grip::Corner(Edge::Left, Edge::Bottom),
        Grip::Corner(Edge::Right, Edge::Bottom),
    ];

    pub fn cursor(self) -> Cursor {
        match self {
            Grip::New => Cursor::Crosshair,
            Grip::Move => Cursor::Move,
            Grip::Side(edge) if edge.across() => Cursor::ResizeHorizontal,
            Grip::Side(_) => Cursor::ResizeVertical,
            Grip::Corner(Edge::Left, Edge::Top) | Grip::Corner(Edge::Right, Edge::Bottom) => Cursor::ResizeFalling,
            Grip::Corner(..) => Cursor::ResizeRising,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    grip: Grip,
    from: Point,
    before: Rect,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selection {
    bounds: Size,
    scale: f32,
    area: Option<Rect>,
    drag: Option<Drag>,
}

impl Selection {
    pub fn new(bounds: Size, scale: f32) -> Selection {
        Selection { bounds, scale, area: None, drag: None }
    }

    pub fn area(&self) -> Option<Rect> {
        self.area
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    fn snapped(&self, at: f32, most: f32) -> f32 {
        ((at * self.scale).round() / self.scale).clamp(0.0, most)
    }

    fn between(&self, from: Point, to: Point) -> Rect {
        let (left, right) = (from.x.min(to.x), from.x.max(to.x));
        let (top, bottom) = (from.y.min(to.y), from.y.max(to.y));
        let (left, right) = (self.snapped(left, self.bounds.width), self.snapped(right, self.bounds.width));
        let (top, bottom) = (self.snapped(top, self.bounds.height), self.snapped(bottom, self.bounds.height));
        Rect::new(left, top, right - left, bottom - top)
    }

    fn moved(&self, rect: Rect, by: Point) -> Rect {
        let x = self.snapped(rect.x + by.x, self.bounds.width - rect.width);
        let y = self.snapped(rect.y + by.y, self.bounds.height - rect.height);
        Rect::new(x, y, rect.width, rect.height)
    }

    fn stretched(&self, rect: Rect, edges: &[Edge], by: Point) -> Rect {
        let (mut from, mut to) = (Point::new(rect.x, rect.y), Point::new(rect.right(), rect.bottom()));
        for edge in edges {
            match edge {
                Edge::Left => from.x += by.x,
                Edge::Right => to.x += by.x,
                Edge::Top => from.y += by.y,
                Edge::Bottom => to.y += by.y,
            }
        }
        self.between(from, to)
    }

    pub fn grab(&mut self, grip: Grip, at: Point) {
        let before = self.area.unwrap_or(Rect::new(at.x, at.y, 0.0, 0.0));
        self.drag = Some(Drag { grip, from: at, before });
    }

    pub fn drag(&mut self, at: Point) {
        let Some(Drag { grip, from, before }) = self.drag else { return };
        let by = at - from;
        self.area = Some(match grip {
            Grip::New => self.between(from, at),
            Grip::Move => self.moved(before, by),
            Grip::Side(edge) => self.stretched(before, &[edge], by),
            Grip::Corner(across, down) => self.stretched(before, &[across, down], by),
        });
    }

    pub fn release(&mut self, at: Point) {
        self.drag(at);
        let Some(drag) = self.drag.take() else { return };
        let size = self.area.map_or(Size::ZERO, |area| area.size());
        if drag.grip == Grip::New && size.width < CLICK && size.height < CLICK {
            self.area = None;
        } else if size.width <= 0.0 || size.height <= 0.0 {
            self.area = Some(drag.before);
        }
    }

    pub fn nudge(&mut self, edge: Option<Edge>, across: i32, down: i32) {
        let Some(area) = self.area else {
            let size = Size::new(FIRST.width.min(self.bounds.width), FIRST.height.min(self.bounds.height));
            let corner = Point::new((self.bounds.width - size.width) * 0.5, (self.bounds.height - size.height) * 0.5);
            self.area = Some(self.between(corner, Point::new(corner.x + size.width, corner.y + size.height)));
            return;
        };
        let by = Point::new(across as f32 / self.scale, down as f32 / self.scale);
        let after = match edge {
            None => self.moved(area, by),
            Some(edge) => {
                let limit = |by: f32, length: f32, near: bool| {
                    let most = length - 1.0 / self.scale;
                    if near { by.min(most) } else { by.max(-most) }
                };
                let near = matches!(edge, Edge::Left | Edge::Top);
                let by = Point::new(limit(by.x, area.width, near), limit(by.y, area.height, near));
                self.stretched(area, &[edge], by)
            }
        };
        self.area = Some(after);
    }
}

#[cfg(test)]
mod tests {
    use guipui::geometry::{Point, Rect, Size};

    use super::{Edge, Grip, Selection};

    fn drawn(scale: f32) -> Selection {
        let mut selection = Selection::new(Size::new(1000.0, 800.0), scale);
        selection.grab(Grip::New, Point::new(300.0, 400.0));
        selection.drag(Point::new(200.0, 300.0));
        selection.release(Point::new(100.0, 200.0));
        selection
    }

    #[test]
    fn dragging_any_way_makes_an_area_and_a_click_clears_it() {
        let mut selection = drawn(1.0);
        assert_eq!(selection.area(), Some(Rect::new(100.0, 200.0, 200.0, 200.0)));
        selection.grab(Grip::New, Point::new(500.0, 500.0));
        selection.release(Point::new(501.0, 500.0));
        assert_eq!(selection.area(), None);
    }

    #[test]
    fn it_moves_within_the_display_and_keeps_its_size() {
        let mut selection = drawn(1.0);
        selection.grab(Grip::Move, Point::new(150.0, 250.0));
        selection.release(Point::new(5000.0, -5000.0));
        assert_eq!(selection.area(), Some(Rect::new(800.0, 0.0, 200.0, 200.0)));
    }

    #[test]
    fn an_edge_dragged_past_the_other_turns_the_area_over() {
        let mut selection = drawn(1.0);
        selection.grab(Grip::Side(Edge::Left), Point::new(100.0, 250.0));
        selection.release(Point::new(350.0, 700.0));
        assert_eq!(selection.area(), Some(Rect::new(300.0, 200.0, 50.0, 200.0)));
        selection.grab(Grip::Corner(Edge::Right, Edge::Bottom), Point::new(350.0, 400.0));
        selection.release(Point::new(360.0, 420.0));
        assert_eq!(selection.area(), Some(Rect::new(300.0, 200.0, 60.0, 220.0)));
        selection.grab(Grip::Side(Edge::Right), Point::new(360.0, 300.0));
        selection.release(Point::new(300.0, 300.0));
        assert_eq!(selection.area().map(|area| area.width), Some(60.0), "never left with nothing in it");
    }

    #[test]
    fn it_lands_on_whole_physical_pixels() {
        let mut selection = Selection::new(Size::new(1000.0, 800.0), 1.5);
        selection.grab(Grip::New, Point::new(10.2, 10.2));
        selection.release(Point::new(99.9, 77.7));
        let area = selection.area().expect("an area was drawn");
        for side in [area.x, area.y, area.right(), area.bottom()] {
            assert!((side * 1.5 - (side * 1.5).round()).abs() < 1e-3, "{side} is between pixels");
        }
    }

    #[test]
    fn arrows_start_it_move_it_and_resize_it_by_physical_pixels() {
        let mut selection = Selection::new(Size::new(1000.0, 800.0), 2.0);
        selection.nudge(None, 1, 0);
        assert_eq!(selection.area(), Some(Rect::new(260.0, 240.0, 480.0, 320.0)));
        selection.nudge(None, 1, -10);
        assert_eq!(selection.area(), Some(Rect::new(260.5, 235.0, 480.0, 320.0)));
        selection.nudge(Some(Edge::Right), 10, 5);
        assert_eq!(selection.area(), Some(Rect::new(260.5, 235.0, 485.0, 320.0)));
        selection.nudge(Some(Edge::Left), 5000, 0);
        assert_eq!(selection.area().map(|area| area.width), Some(0.5), "one pixel is the least");
    }
}
