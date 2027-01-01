//! Which part of a scene is seen.

use glam::{Mat2, Mat4, Vec2, Vec4};
use guipui::element::{Element, MotionInput, stack};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::{Pose, Transform};

/// As far as a side can be, as nothing comes of an endless one turned by nothing.
const FAR: f32 = 1e9;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Zoom {
    /// This many of the interface's pixels to a unit.
    Pixels(f32),
    /// This many units from top to bottom.
    Tall(f32),
}

/// Which part of a scene is seen. Until it says otherwise a unit is one of the interface's pixels, and 0, 0 is at the top
/// left, with y going down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    zoom: Zoom,
    middle: Option<Vec2>,
    limits: Option<(Vec2, Vec2)>,
    slowed: f32,
    turn: f32,
    up: bool,
    grain: Option<f32>,
}

impl Default for Camera {
    fn default() -> Camera {
        Camera { zoom: Zoom::Pixels(1.0), middle: None, limits: None, slowed: 1.0, turn: 0.0, up: false, grain: None }
    }
}

fn vec(place: impl Into<Point>) -> Vec2 {
    place.into().into()
}

impl Camera {
    /// This many units from top to bottom, however large it's shown.
    pub fn seeing(tall: f32) -> Camera {
        Camera { zoom: Zoom::Tall(tall.max(f32::MIN_POSITIVE)), ..Camera::default() }
    }

    /// This many of the interface's pixels to a unit, so that more is seen where there's more room.
    pub fn zoomed(by: f32) -> Camera {
        Camera { zoom: Zoom::Pixels(by.max(f32::MIN_POSITIVE)), ..Camera::default() }
    }

    /// Has this in the middle. Without it, 0, 0 is in the corner.
    pub fn toward(self, place: impl Into<Point>) -> Camera {
        Camera { middle: Some(vec(place)), ..self }
    }

    /// Shows nothing outside of these two corners, as the ends of a level. Where they're nearer than what's seen, they're
    /// in the middle of it.
    pub fn within(self, corner: impl Into<Point>, opposite: impl Into<Point>) -> Camera {
        let (corner, opposite) = (vec(corner), vec(opposite));
        Camera { limits: Some((corner.min(opposite), corner.max(opposite))), ..self }
    }

    /// Moves this much of the way, for what's far behind: 0 stays still, and 1 is as near as everything else.
    pub fn slowed(self, part: f32) -> Camera {
        Camera { slowed: part, ..self }
    }

    /// Has y going up, and 0, 0 at the bottom left.
    pub fn y_up(self) -> Camera {
        Camera { up: true, ..self }
    }

    /// Leans by this much, in radians.
    pub fn turned(self, angle: f32) -> Camera {
        Camera { turn: angle, ..self }
    }

    /// Keeps pixel art even and still as it scrolls: where a unit has this many of its pixels, each of them takes a whole
    /// number of the screen's, and sprites that aren't turned begin at one of them. What's seen is then a little more or less than asked for.
    pub fn whole_pixels(self, in_a_unit: f32) -> Camera {
        Camera { grain: Some(in_a_unit.max(f32::MIN_POSITIVE)), ..self }
    }

    /// Where in the scene a point of the element is, as the pointer, for one of this size on a screen of this scale.
    pub fn place_of(&self, point: impl Into<Point>, size: Size, scale: f32) -> Point {
        self.seen(size, scale).world(vec(point) * scale).into()
    }

    /// Which way in the scene a way on the screen is, as `input.arrows()`, whose y always goes down.
    pub fn way_of(&self, way: impl Into<Point>) -> Point {
        let flip = Vec2::new(1.0, if self.up { -1.0 } else { 1.0 });
        (Mat2::from_angle(self.turn) * (vec(way) * flip)).into()
    }

    /// Where in the element a place in the scene is, as for a label over someone's head.
    pub fn on_screen(&self, place: impl Into<Point>, size: Size, scale: f32) -> Point {
        (self.seen(size, scale).screen(vec(place)) / scale).into()
    }

    /// What's seen of the scene, so as not to draw what isn't.
    pub fn area(&self, size: Size, scale: f32) -> Rect {
        let seen = self.seen(size, scale);
        let corners = seen.corners(Vec2::ZERO, seen.size, |corner| seen.world(corner));
        Rect::new(corners.0.x, corners.0.y, corners.1.x - corners.0.x, corners.1.y - corners.0.y)
    }

    /// Has an interface go along with the scene: `stack().fill().motion(camera.motion())`, in a `stack` with the scene. What's
    /// in it is placed and sized in units from 0, 0, to the right and down even where the scene's y goes up.
    pub fn motion(&self) -> impl Fn(&MotionInput) -> Pose + Send + Sync + 'static + use<> {
        let camera = *self;
        move |input| camera.pose(input)
    }

    /// As `motion`, for a camera that's worked out as it moves: `.motion(move |input| look(along.get()).pose(input))`.
    pub fn pose(&self, input: &MotionInput) -> Pose {
        self.with_corner_at(Point::ZERO, input)
    }

    fn with_corner_at(&self, place: Point, input: &MotionInput) -> Pose {
        let seen = self.seen(input.size, input.scale);
        // Up or down, what's in an element goes down.
        let across = seen.turn.x_axis;
        Transform { origin: Point::ZERO, rotate: across.y.atan2(across.x), ..Transform::NONE }
            .moved(self.on_screen(place, input.size, input.scale))
            .scaled(seen.pixels / input.scale)
            .settled()
    }

    /// Shows an element in the scene, in a `stack` with it: its top left corner is at this place, and it's as large as its units
    /// say. It's turned and zoomed with everything else. Its sizes come out at whole units, so have a unit be about a pixel.
    pub fn show<M: Clone>(&self, corner: impl Into<Point>, element: Element<M>) -> Element<M> {
        let (camera, corner) = (*self, corner.into());
        stack()
            .fill()
            .motion(move |input| camera.with_corner_at(corner, input))
            .child(stack().absolute().child(element))
    }

    /// A label that stays at a place in the scene and keeps its size, in a `stack` with the scene. The middle of its bottom
    /// edge is there, so give it padding to have it higher.
    pub fn pin<M: Clone>(&self, place: impl Into<Point>, label: Element<M>) -> Element<M> {
        let (camera, place) = (*self, place.into());
        // Letters are only sharp at whole pixels.
        let whole = |at: Point, scale: f32| Point::new((at.x * scale).round(), (at.y * scale).round()) * (1.0 / scale);
        let to_place = move |input: &MotionInput| {
            Transform::NONE.moved(whole(camera.on_screen(place, input.size, input.scale), input.scale)).settled()
        };
        let over = move |input: &MotionInput| {
            let from = Point::new(input.size.width * -0.5, -input.size.height);
            Transform::NONE.moved(whole(from, input.scale)).settled()
        };
        stack().fill().motion(to_place).child(stack().absolute().child(label).motion(over))
    }

    pub(crate) fn seen(&self, size: Size, scale: f32) -> Seen {
        let size = Vec2::new(size.width, size.height).max(Vec2::splat(f32::MIN_POSITIVE)) * scale;
        let mut pixels = match self.zoom {
            Zoom::Pixels(zoom) => zoom * scale,
            Zoom::Tall(tall) => size.y / tall,
        };
        if let Some(grain) = self.grain {
            pixels = (pixels / grain).round().max(1.0) * grain;
        }
        let half = size / pixels * 0.5;
        let (sin, cos) = self.turn.sin_cos();
        let reach = Vec2::new(half.dot(Vec2::new(cos.abs(), sin.abs())), half.dot(Vec2::new(sin.abs(), cos.abs())));
        let mut middle = self.middle.unwrap_or(half);
        if let Some((low, high)) = self.limits {
            let (least, most) = (low + reach, high - reach);
            middle = Vec2::select(least.cmpgt(most), (low + high) * 0.5, middle.max(least).min(most));
        }
        // What's slowed is in line with the rest while the corner is at 0, 0.
        middle = half + (middle - half) * self.slowed;
        let flip = Vec2::new(1.0, if self.up { -1.0 } else { 1.0 });
        let turn = Mat2::from_diagonal(flip * pixels) * Mat2::from_angle(-self.turn);
        let mut moved = size * 0.5 - turn * middle;
        if self.grain.is_some() {
            moved = moved.round();
        }
        Seen { turn, moved, size, pixels, up: self.up, whole: self.grain.is_some() && self.turn == 0.0 }
    }
}

/// A camera as it is for an element of one size. It's from the scene to pixels of the screen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Seen {
    pub turn: Mat2,
    pub moved: Vec2,
    pub size: Vec2,
    pub pixels: f32,
    pub up: bool,
    /// Sprites that aren't turned begin and end at whole pixels.
    pub whole: bool,
}

impl Seen {
    pub fn screen(&self, place: Vec2) -> Vec2 {
        self.turn * place + self.moved
    }

    fn world(&self, pixel: Vec2) -> Vec2 {
        self.turn.inverse() * (pixel - self.moved)
    }

    /// The least and the most of where the corners of an area come out.
    fn corners(&self, low: Vec2, high: Vec2, to: impl Fn(Vec2) -> Vec2) -> (Vec2, Vec2) {
        let all = [low, high, Vec2::new(low.x, high.y), Vec2::new(high.x, low.y)].map(to);
        (all.into_iter().fold(all[0], Vec2::min), all.into_iter().fold(all[0], Vec2::max))
    }

    /// The pixels an area covers.
    pub fn covered(&self, area: Rect) -> (Vec2, Vec2) {
        let near = |side: f32| side.clamp(-FAR, FAR);
        let (low, high) = (Vec2::new(near(area.x), near(area.y)), Vec2::new(near(area.right()), near(area.bottom())));
        self.corners(low, high, |corner| self.screen(corner))
    }

    /// Where the whole element is zoomed into.
    pub fn zoomed(self, by: f32) -> Seen {
        let Seen { turn, moved, size, pixels, .. } = self;
        Seen { turn: turn * by, moved: moved * by, size: size * by, pixels: pixels * by, ..self }
    }

    pub fn shifted(self, by: Vec2) -> Seen {
        Seen { moved: self.screen(by), ..self }
    }

    pub fn matrix(&self) -> Mat4 {
        let to_clip = Vec2::new(2.0, -2.0) / self.size;
        let (across, down, moved) = (self.turn.x_axis * to_clip, self.turn.y_axis * to_clip, self.moved * to_clip);
        Mat4::from_cols(
            across.extend(0.0).extend(0.0),
            down.extend(0.0).extend(0.0),
            Vec4::Z,
            Vec4::new(moved.x - 1.0, moved.y + 1.0, 0.0, 1.0),
        )
    }
}

#[cfg(test)]
mod tests {
    use guipui::geometry::{Point, Rect, Size};

    use super::Camera;

    const SIZE: Size = Size::new(200.0, 100.0);

    fn near(one: Point, other: Point) {
        assert!((one - other).length() < 1e-3, "{one:?} isn't {other:?}");
    }

    #[test]
    fn a_unit_is_a_pixel_from_the_corner_until_it_says_otherwise() {
        near(Camera::default().on_screen((30.0, 20.0), SIZE, 2.0), Point::new(30.0, 20.0));
        near(Camera::default().y_up().on_screen((30.0, 20.0), SIZE, 2.0), Point::new(30.0, 80.0));
        near(Camera::seeing(10.0).toward((50.0, 7.0)).on_screen((51.0, 7.0), SIZE, 1.0), Point::new(110.0, 50.0));
    }

    #[test]
    fn what_is_under_the_pointer_is_found_however_it_looks() {
        let camera = Camera::seeing(12.0).toward((3.0, -4.0)).turned(0.7).y_up().slowed(0.4).whole_pixels(5.0);
        let place = Point::new(-2.5, 6.25);
        near(camera.place_of(camera.on_screen(place, SIZE, 1.5), SIZE, 1.5), place);
    }

    #[test]
    fn down_on_the_screen_is_found_in_the_scene() {
        for camera in [Camera::default(), Camera::default().y_up(), Camera::zoomed(3.0).y_up().turned(0.6)] {
            let from = camera.on_screen((1.0, 1.0), SIZE, 1.0);
            let moved = camera.on_screen(Point::new(1.0, 1.0) + camera.way_of((0.0, 1.0)), SIZE, 1.0) - from;
            near(moved.unit(), Point::new(0.0, 1.0));
        }
    }

    #[test]
    fn it_stays_within_its_limits_and_in_the_middle_of_small_ones() {
        let camera = Camera::seeing(10.0).within((0.0, 0.0), (100.0, 4.0)).toward((-50.0, 0.0));
        let Rect { x, y, width, height } = camera.area(SIZE, 1.0);
        near(Point::new(x, y), Point::new(0.0, -3.0));
        near(Point::new(width, height), Point::new(20.0, 10.0));
    }

    #[test]
    fn one_that_leans_stays_within_its_limits_too() {
        let camera = Camera::seeing(10.0).within((0.0, 0.0), (100.0, 90.0)).toward((0.0, 0.0)).turned(0.5);
        let Rect { x, y, .. } = camera.area(SIZE, 1.0);
        near(Point::new(x, y), Point::ZERO);
    }

    #[test]
    fn pixel_art_has_whole_pixels_wherever_it_is() {
        for step in 0..50 {
            let camera = Camera::seeing(7.3).whole_pixels(16.0).toward((step as f32 * 0.137, 0.0));
            let seen = camera.seen(SIZE, 1.5);
            assert_eq!((seen.pixels % 16.0, seen.moved.fract().length()), (0.0, 0.0));
        }
    }
}
