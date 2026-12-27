use std::collections::HashSet;
use std::sync::Arc;

use guipui::event::{Modifiers, PointerEvent, PointerPhase};
use guipui::geometry::Point as UiPoint;
use guipui::platform::Cursor;
use kurbo::{Affine, Point, Rect, Size, Vec2};

use super::commands::Command;
use super::points::PointDrag;
use super::{App, Msg, Popup, Tool};
use crate::document::Document;
use crate::gradient::Sweep;
use crate::operate::arrange::{duplicate, move_by, rotate, transform};
use crate::operate::details::Details;
use crate::operate::masking::is_masked;
use crate::operate::painting::{Channel, Coat, coat};
use crate::operate::shapes::{Figure, Look, add_shape};
use crate::operate::{Outcome, Spot};
use crate::path::{Handle, PathData, Segment, Side, through_trail};
use crate::scene::Frame;
use crate::shape::Kind;
use crate::snap::{Rails, constrain};
use crate::values::{Ink, inverse};
use crate::xml::Key;

const SLOP: f32 = 3.0;
const REACH: f64 = 5.0;
const GRIP_REACH: f32 = 8.0;
const SNAP_REACH: f64 = 6.0;
pub const TURN_HANDLE: f64 = 26.0;
const CLICKED_SIZE: f64 = 100.0;
const ANGLES: f64 = 24.0;
const SMALLEST_SCALE: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grip {
    Resize(f64, f64),
    Turn,
}

pub const RESIZERS: [(f64, f64); 8] =
    [(0.0, 0.0), (0.5, 0.0), (1.0, 0.0), (1.0, 0.5), (1.0, 1.0), (0.5, 1.0), (0.0, 1.0), (0.0, 0.5)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SweepEnd {
    Start,
    Finish,
}

pub struct Moving {
    pub base: Document,
    pub from: Point,
    pub bounds: Rect,
    pub rails: Rails,
    pub by: Vec2,
}

pub struct Resizing {
    pub base: Document,
    pub grip: (f64, f64),
    pub frame: Frame,
    pub held: Vec2,
    pub rails: Rails,
}

pub struct Turning {
    pub base: Document,
    pub middle: Point,
    pub from: f64,
    pub degrees: f64,
}

pub struct Drawn {
    pub base: Document,
    pub from: Point,
    pub at: UiPoint,
    pub rails: Rails,
}

pub enum Gesture {
    Pan { last: UiPoint },
    Press { at: UiPoint, from: Point, key: Key, narrow: bool, into: Option<Key> },
    Marquee { from: Point, to: Point, kept: Vec<Key> },
    Move(Box<Moving>),
    Resize(Box<Resizing>),
    Turn(Box<Turning>),
    Draw(Box<Drawn>),
    Trail { points: Vec<Point> },
    PenPull,
    Points(Box<PointDrag>),
    PointMarquee { from: Point, to: Point },
    Aim { base: Document, key: Key, channel: Channel, end: SweepEnd },
}

pub struct Aimed {
    pub key: Key,
    pub channel: Channel,
    pub start: Point,
    pub finish: Point,
    placement: Affine,
}

pub fn grip_place(frame: &Frame, (across, down): (f64, f64)) -> Point {
    let bounds = frame.bounds;
    frame.to_page * Point::new(bounds.x0 + bounds.width() * across, bounds.y0 + bounds.height() * down)
}

fn near(one: UiPoint, other: UiPoint, reach: f32) -> bool {
    (one - other).length() <= reach
}

impl App {
    pub fn selection_frame(&self) -> Option<Frame> {
        self.scene.frame(self.editor.selection())
    }

    pub fn turn_place(&self, frame: &Frame) -> UiPoint {
        let top = grip_place(frame, (0.5, 0.0));
        let screen = self.camera.to_screen(top);
        let up = top - grip_place(frame, (0.5, 1.0));
        let up = if up.hypot() > 1e-9 { up.normalize() } else { Vec2::new(0.0, -1.0) };
        UiPoint::new(screen.x + (up.x * TURN_HANDLE) as f32, screen.y + (up.y * TURN_HANDLE) as f32)
    }

    pub fn resizers(&self, frame: &Frame) -> Vec<(f64, f64)> {
        let [start, right, _, below] = frame.corners().map(|corner| self.camera.to_screen(corner));
        let (width, height) = ((right - start).length(), (below - start).length());
        let shown = |(across, down): &(f64, f64)| {
            let flat =
                (frame.bounds.width() < 1e-6 && *across != 0.5) || (frame.bounds.height() < 1e-6 && *down != 0.5);
            let crowded = (*across == 0.5 && width < 28.0) || (*down == 0.5 && height < 28.0);
            !flat && !(crowded && frame.bounds.width() >= 1e-6 && frame.bounds.height() >= 1e-6)
        };
        RESIZERS.into_iter().filter(shown).collect()
    }

    fn grip_at(&self, at: UiPoint) -> Option<Grip> {
        let frame = self.selection_frame()?;
        if near(self.turn_place(&frame), at, GRIP_REACH) {
            return Some(Grip::Turn);
        }
        let mut grips = self.resizers(&frame);
        grips.sort_by_key(|(across, down)| u8::from(*across == 0.5) + u8::from(*down == 0.5));
        let on = |grip: &(f64, f64)| near(self.camera.to_screen(grip_place(&frame, *grip)), at, GRIP_REACH);
        grips.into_iter().find(on).map(|(across, down)| Grip::Resize(across, down))
    }

    pub fn aimed(&self) -> Option<Aimed> {
        let [key] = *self.editor.selection() else { return None };
        let item = self.scene.item(key).filter(|item| item.kind != Kind::Group)?;
        let bounds = self.scene.frame(&[key])?.bounds;
        [Channel::Fill, Channel::Stroke].into_iter().find_map(|channel| {
            let Coat::Gradient(gradient) = self.coat(channel)? else { return None };
            let placement = item.to_page * gradient.placement(bounds);
            let (start, finish) = match gradient.sweep {
                Sweep::Linear { from, to } => (from, to),
                Sweep::Radial { center, radius, .. } => (center, center + Vec2::new(radius, 0.0)),
            };
            Some(Aimed { key, channel, start: placement * start, finish: placement * finish, placement })
        })
    }

    pub(super) fn reach(&self) -> f64 {
        REACH / self.camera.zoom
    }

    fn rails(&self, moving: &[Key]) -> Rails {
        if !self.snapping {
            return Rails::default();
        }
        Rails::gather(&self.scene, self.editor.drawing.document().page(), moving, self.showing())
    }

    pub(super) fn snapped(&mut self, rails: &Rails, point: Point, modifiers: Modifiers) -> Point {
        if modifiers.control || modifiers.meta {
            self.guides.clear();
            return point;
        }
        let (snapped, guides) = rails.snap_point(point, SNAP_REACH / self.camera.zoom);
        self.guides = guides;
        snapped
    }

    pub(super) fn press(&mut self, at: UiPoint, modifiers: Modifiers, twice: bool) {
        self.finish_gesture();
        self.notice = None;
        self.pointer = Some(at);
        if self.space_held || self.tool == Tool::Pan {
            self.gesture = Some(Gesture::Pan { last: at });
            return;
        }
        match self.tool {
            Tool::Pan => {}
            Tool::Select => self.press_select(at, modifiers, twice),
            Tool::Nodes => self.press_points(at, modifiers, twice),
            Tool::Gradient => self.press_gradient(at, modifiers),
            Tool::Pen => self.press_pen(at, modifiers, twice),
            Tool::Pencil => self.gesture = Some(Gesture::Trail { points: vec![self.page_point(at)] }),
            _ => {
                let rails = self.rails(&[]);
                let from = self.snapped(&rails, self.page_point(at), modifiers);
                let base = self.editor.drawing.document().clone();
                self.gesture = Some(Gesture::Draw(Box::new(Drawn { base, from, at, rails })));
            }
        }
    }

    fn press_select(&mut self, at: UiPoint, modifiers: Modifiers, twice: bool) {
        let from = self.page_point(at);
        let grip = self.grip_at(at).filter(|_| !twice);
        if let (Some(grip), Some(frame)) = (grip, self.selection_frame()) {
            let chosen = self.editor.selection().to_vec();
            let base = self.editor.drawing.document().clone();
            self.gesture = Some(match grip {
                Grip::Turn => {
                    let middle = grip_place(&frame, (0.5, 0.5));
                    let from = (from - middle).atan2();
                    Gesture::Turn(Box::new(Turning { base, middle, from, degrees: 0.0 }))
                }
                Grip::Resize(across, down) => {
                    let grip = (across, down);
                    let held = grip_place(&frame, grip) - from;
                    let rails = self.rails(&chosen);
                    Gesture::Resize(Box::new(Resizing { base, grip, frame, held, rails }))
                }
            });
            self.begin(chosen, false);
            return;
        }
        let deep = modifiers.control || modifiers.meta;
        let Some(hit) = self.scene.hit(from, self.reach()) else {
            let kept = if modifiers.shift { self.editor.selection().to_vec() } else { Vec::new() };
            if twice {
                self.scope = None;
            }
            self.editor.select(kept.clone());
            self.gesture = Some(Gesture::Marquee { from, to: from, kept });
            return;
        };
        if deep {
            self.scope = self.scene.parent(hit);
        } else if self.scope.is_some_and(|scope| !self.scene.contains(scope, hit)) {
            self.scope = None;
        }
        let key = self.scene.outermost(hit, self.scope).unwrap_or(hit);
        let mut chosen = self.editor.selection().to_vec();
        let had = chosen.contains(&key);
        match (modifiers.shift, had) {
            (true, true) => {
                chosen.retain(|other| *other != key);
                self.editor.select(chosen);
                return;
            }
            (true, false) => {
                chosen.push(key);
                self.editor.select(chosen);
            }
            (false, true) => {}
            (false, false) => self.editor.select([key]),
        }
        self.gesture =
            Some(Gesture::Press { at, from, key, narrow: had, into: (twice && !modifiers.shift).then_some(hit) });
    }

    fn press_gradient(&mut self, at: UiPoint, modifiers: Modifiers) {
        if let Some(aimed) = self.aimed() {
            let ends = [(SweepEnd::Finish, aimed.finish), (SweepEnd::Start, aimed.start)];
            let held = ends.into_iter().find(|(_, place)| near(self.camera.to_screen(*place), at, GRIP_REACH));
            if let Some((end, _)) = held {
                let base = self.editor.drawing.document().clone();
                self.gesture = Some(Gesture::Aim { base, key: aimed.key, channel: aimed.channel, end });
                self.begin([aimed.key], false);
                return;
            }
        }
        let hit = self.scene.hit(self.page_point(at), self.reach());
        if !modifiers.shift {
            self.editor.select(hit);
        }
    }

    fn slides_freely(&self, keys: &[Key]) -> bool {
        // A mask above it stays put while it moves, so its picture can't just be slid along.
        !keys.iter().any(|key| {
            let trail = self.editor.drawing.document().trail(*key);
            let above = &trail[..trail.len().saturating_sub(1)];
            above.iter().any(|element| is_masked(&self.editor.drawing, element) || element.get("filter").is_some())
        })
    }

    fn start_moving(&mut self, from: Point, copy: bool) -> Outcome<()> {
        let mut chosen = self.editor.selection().to_vec();
        let before = self.editor.drawing.document().clone();
        if copy {
            chosen = duplicate(&mut self.editor.drawing, &chosen, Vec2::ZERO)?;
            self.editor.select(chosen.clone());
            self.scene = self.editor.drawing.scene();
        }
        let slides = self.slides_freely(&chosen);
        let bounds = self.scene.bounds_of(&chosen).unwrap_or(Rect::from_origin_size(from, Size::ZERO));
        let rails = self.rails(&chosen);
        let base = self.editor.drawing.document().clone();
        self.begin(chosen, slides);
        if let Some(live) = &mut self.live {
            live.before = before;
        }
        self.gesture = Some(Gesture::Move(Box::new(Moving { base, from, bounds, rails, by: Vec2::ZERO })));
        Ok(())
    }

    pub(super) fn drag(&mut self, at: UiPoint, modifiers: Modifiers) {
        self.pointer = Some(at);
        let to = self.page_point(at);
        if let Some(Gesture::Press { at: start, from, .. }) = &self.gesture {
            if near(*start, at, SLOP) {
                return;
            }
            let from = *from;
            if let Err(refusal) = self.start_moving(from, modifiers.alt) {
                self.gesture = None;
                return self.complain(refusal.to_string());
            }
        }
        let Some(mut gesture) = self.gesture.take() else { return };
        let done = self.follow(&mut gesture, at, to, modifiers);
        self.gesture = Some(gesture);
        self.report(done);
    }

    fn follow(&mut self, gesture: &mut Gesture, at: UiPoint, to: Point, modifiers: Modifiers) -> Outcome<()> {
        let chosen = self.editor.selection().to_vec();
        match gesture {
            Gesture::Pan { last } => {
                self.camera.pan(UiPoint::new(last.x - at.x, last.y - at.y));
                *last = at;
            }
            Gesture::Press { .. } => {}
            Gesture::Marquee { from, to: far, kept } => {
                *far = to;
                let touched = self.scene.touching(Rect::from_points(*from, to));
                let scope = self.scope;
                let tops = touched.into_iter().filter_map(|key| self.scene.outermost(key, scope));
                let keys: Vec<Key> = tops.chain(kept.iter().copied()).collect();
                self.editor.select(keys);
            }
            Gesture::Move(moving) => {
                let by = to - moving.from;
                let by = if modifiers.shift { constrain(by, 4.0) } else { by };
                let free = modifiers.control || modifiers.meta;
                let (snap, guides) = match free {
                    true => (Vec2::ZERO, Vec::new()),
                    false => moving.rails.snap_rect(moving.bounds + by, SNAP_REACH / self.camera.zoom),
                };
                // Snapping mustn't push it off the line that Shift holds it to.
                let snap = match modifiers.shift {
                    true if by.x == 0.0 || by.x.abs() < by.y.abs() => Vec2::new(0.0, snap.y),
                    true => Vec2::new(snap.x, 0.0),
                    false => snap,
                };
                self.guides = guides;
                moving.by = by + snap;
                if self.live.as_ref().is_some_and(|live| !live.slides) {
                    self.editor.drawing.replace(moving.base.clone());
                    move_by(&mut self.editor.drawing, &chosen, moving.by)?;
                }
            }
            Gesture::Resize(resizing) => {
                let by = self.resize_by(resizing, to, modifiers);
                if let Some(by) = by {
                    self.editor.drawing.replace(resizing.base.clone());
                    transform(&mut self.editor.drawing, &chosen, by, false)?;
                }
            }
            Gesture::Turn(turning) => {
                let turn = ((to - turning.middle).atan2() - turning.from).to_degrees();
                let step = 360.0 / ANGLES;
                turning.degrees = if modifiers.shift { (turn / step).round() * step } else { turn };
                self.editor.drawing.replace(turning.base.clone());
                rotate(&mut self.editor.drawing, &chosen, turning.degrees, Some(turning.middle))?;
            }
            Gesture::Draw(drawn) => {
                if near(drawn.at, at, SLOP) && self.live.is_none() {
                    return Ok(());
                }
                let rails = std::mem::take(&mut drawn.rails);
                let to = self.snapped(&rails, to, modifiers);
                drawn.rails = rails;
                self.draw_figure(drawn, to, modifiers)?;
            }
            Gesture::Trail { points } => points.push(to),
            Gesture::PenPull => self.pull_pen(to, modifiers),
            Gesture::Points(drag) => self.drag_points(drag, to, modifiers)?,
            Gesture::PointMarquee { from, to: far } => {
                *far = to;
                self.choose_points_in(Rect::from_points(*from, to));
            }
            Gesture::Aim { base, key, channel, end } => {
                let (key, channel, end) = (*key, *channel, *end);
                self.editor.drawing.replace(base.clone());
                self.aim(key, channel, end, to, modifiers)?;
            }
        }
        Ok(())
    }

    fn resize_by(&mut self, resizing: &Resizing, to: Point, modifiers: Modifiers) -> Option<Affine> {
        let Resizing { grip: (across, down), frame, held, rails, .. } = resizing;
        let mut place = to + *held;
        let upright = frame.to_page.as_coeffs()[1].abs() < 1e-9 && frame.to_page.as_coeffs()[2].abs() < 1e-9;
        if upright {
            place = self.snapped(rails, place, modifiers);
            self.guides.retain(|guide| if guide.upright { *across != 0.5 } else { *down != 0.5 });
        }
        let back = inverse(frame.to_page)?;
        let place = back * place;
        let on = |across: f64, down: f64| {
            Point::new(frame.bounds.x0 + frame.bounds.width() * across, frame.bounds.y0 + frame.bounds.height() * down)
        };
        let still = if modifiers.alt { on(0.5, 0.5) } else { on(1.0 - across, 1.0 - down) };
        let start = on(*across, *down);
        let ratio = |place: f64, start: f64, still: f64, moves: bool| match moves && (start - still).abs() > 1e-9 {
            true => {
                let ratio = (place - still) / (start - still);
                if ratio.abs() < SMALLEST_SCALE { SMALLEST_SCALE.copysign(ratio) } else { ratio }
            }
            false => 1.0,
        };
        let mut wider = ratio(place.x, start.x, still.x, *across != 0.5);
        let mut taller = ratio(place.y, start.y, still.y, *down != 0.5);
        if modifiers.shift {
            match (*across == 0.5, *down == 0.5) {
                (true, _) => wider = taller.abs(),
                (_, true) => taller = wider.abs(),
                _ => {
                    let most = wider.abs().max(taller.abs());
                    (wider, taller) = (most.copysign(wider), most.copysign(taller));
                }
            }
        }
        let still = still.to_vec2();
        let local = Affine::translate(still) * Affine::scale_non_uniform(wider, taller) * Affine::translate(-still);
        Some(frame.to_page * local * back)
    }

    fn figure(&self, from: Point, to: Point, modifiers: Modifiers) -> Figure {
        let mut along = to - from;
        let boxed = matches!(self.tool, Tool::Rectangle | Tool::Ellipse | Tool::Triangle);
        if modifiers.shift && boxed {
            let ratio = if self.tool == Tool::Triangle { 3.0_f64.sqrt() / 2.0 } else { 1.0 };
            let side = along.x.abs().max(along.y.abs() / ratio);
            along = Vec2::new(side.copysign(along.x), (side * ratio).copysign(along.y));
        } else if modifiers.shift {
            along = constrain(along, ANGLES);
        }
        let start = if modifiers.alt && boxed { from - along } else { from };
        let area = Rect::from_points(start, from + along);
        let turn = along.atan2();
        let radius = along.hypot();
        match self.tool {
            Tool::Ellipse => Figure::Ellipse { center: area.center(), radii: area.size().to_vec2() / 2.0 },
            Tool::Line => Figure::Line { from, to: from + along },
            Tool::Triangle => {
                let (tip, base) = if along.y < 0.0 && !modifiers.alt { (area.y1, area.y0) } else { (area.y0, area.y1) };
                let (tip, base) = if along.y < 0.0 { (base, tip) } else { (tip, base) };
                let corners = [Point::new(area.center().x, tip), Point::new(area.x1, base), Point::new(area.x0, base)];
                Figure::Triangle { corners }
            }
            Tool::Polygon => Figure::Polygon { center: from, radius, sides: self.style.sides, turn },
            Tool::Star => Figure::Star { center: from, radius, tips: self.style.tips, inner: self.style.inner, turn },
            _ => Figure::Rectangle { area, corner: 0.0 },
        }
    }

    pub(super) fn new_look(&self, open: bool) -> Look {
        let bare = self.style.stroke == Coat::Bare;
        let stroke = match (&self.style.stroke, &self.style.fill) {
            (Coat::Bare, Coat::Solid(ink)) if open => Coat::Solid(*ink),
            (Coat::Bare, _) if open => Coat::Solid(Ink::BLACK),
            (stroke, _) => stroke.clone(),
        };
        let fill = if open { Coat::Bare } else { self.style.fill.clone() };
        let shown = !bare || open;
        Look { fill: Some(fill), stroke: shown.then_some(stroke), stroke_width: shown.then_some(self.style.width) }
    }

    fn add_figure(&mut self, figure: &Figure, open: bool) -> Outcome<Key> {
        let look = self.new_look(open);
        let spot = Spot { parent: self.scope, ..Spot::default() };
        add_shape(&mut self.editor.drawing, figure, &look, &Details::default(), spot)
    }

    fn draw_figure(&mut self, drawn: &Drawn, to: Point, modifiers: Modifiers) -> Outcome<()> {
        let figure = self.figure(drawn.from, to, modifiers);
        if self.live.is_none() {
            self.begin([], false);
        }
        self.editor.drawing.replace(drawn.base.clone());
        // Nothing to draw yet when it's still flat, which isn't worth complaining about.
        if let Ok(key) = self.add_figure(&figure, self.tool == Tool::Line) {
            if let Some(live) = &mut self.live {
                live.moving = Arc::new(HashSet::from([key]));
            }
            self.editor.select([key]);
        }
        Ok(())
    }

    pub(super) fn release(&mut self, at: UiPoint, modifiers: Modifiers) {
        self.drag(at, modifiers);
        self.finish_gesture();
    }

    pub(super) fn finish_gesture(&mut self) {
        let Some(gesture) = self.gesture.take() else { return };
        match gesture {
            Gesture::Pan { .. } | Gesture::Marquee { .. } | Gesture::PointMarquee { .. } | Gesture::PenPull => {}
            Gesture::Press { into: Some(hit), key, .. } if hit != key => {
                self.scope = Some(key);
                self.editor.select([self.scene.outermost(hit, self.scope).unwrap_or(hit)]);
            }
            Gesture::Press { into: Some(_), key, .. }
                if self.scene.item(key).is_some_and(|item| item.kind.has_points()) =>
            {
                self.editor.select([key]);
                self.pick_tool(Tool::Nodes);
            }
            Gesture::Press { key, narrow, .. } => {
                if narrow {
                    self.editor.select([key]);
                }
            }
            Gesture::Move(moving) => {
                if let Some(live) = self.live.as_ref().filter(|live| live.slides) {
                    self.slid = Some((live.session, moving.by));
                    let chosen = self.editor.selection().to_vec();
                    if moving.by != Vec2::ZERO {
                        let done = move_by(&mut self.editor.drawing, &chosen, moving.by);
                        self.report(done);
                    }
                }
                self.finish_live("move");
            }
            Gesture::Resize(_) => self.finish_live("resize"),
            Gesture::Turn(_) => self.finish_live("rotate"),
            Gesture::Draw(drawn) => {
                let label = format!("draw {}", self.tool.name().to_lowercase());
                if self.live.is_none() {
                    let reach = Vec2::new(CLICKED_SIZE, CLICKED_SIZE);
                    let round = matches!(self.tool, Tool::Polygon | Tool::Star);
                    let far = if round { Vec2::new(0.0, -CLICKED_SIZE / 2.0) } else { reach };
                    let done = self.draw_figure(&drawn, drawn.from + far, Modifiers::NONE);
                    self.report(done);
                }
                self.finish_live(&label);
                self.tool = Tool::Select;
            }
            Gesture::Trail { points } => self.finish_trail(&points),
            Gesture::Points(_) => self.finish_live("move points"),
            Gesture::Aim { .. } => self.finish_live("aim gradient"),
        }
        self.guides.clear();
    }

    fn finish_trail(&mut self, points: &[Point]) {
        let data = through_trail(points, 1.2 / self.camera.zoom);
        if data.segments.len() < 2 {
            return;
        }
        self.add_path(&data, "draw freehand");
    }

    fn add_path(&mut self, data: &PathData, label: &str) {
        let look = self.new_look(!data.is_closed());
        let spot = Spot { parent: self.scope, ..Spot::default() };
        let figure = Figure::Path { data: data.write() };
        let made = self.editor.perform(label, |drawing| add_shape(drawing, &figure, &look, &Details::default(), spot));
        match made {
            Ok(key) => self.editor.select([key]),
            Err(refusal) => self.complain(refusal.to_string()),
        }
    }

    fn press_pen(&mut self, at: UiPoint, modifiers: Modifiers, twice: bool) {
        let rails = self.rails(&[]);
        let mut to = self.snapped(&rails, self.page_point(at), modifiers);
        self.guides.clear();
        if twice {
            return self.finish_pen(false);
        }
        let first = self.pen.as_ref().and_then(|pen| pen.segments.first()?.end());
        if let Some(first) = first
            && self.pen.as_ref().is_some_and(|pen| pen.segments.len() > 2)
            && near(self.camera.to_screen(first), at, GRIP_REACH)
        {
            return self.finish_pen(true);
        }
        let pen = self.pen.get_or_insert_default();
        match pen.segments.last().and_then(Segment::end) {
            None => pen.segments.push(Segment::Move(to)),
            Some(last) => {
                if modifiers.shift {
                    to = last + constrain(to - last, ANGLES);
                }
                // The handle pulled out of the last point is kept as a segment that goes nowhere until now.
                let leaving = pen.handle(Handle { segment: pen.segments.len() - 1, side: Side::Leaving });
                match (pen.segments.last(), leaving) {
                    (Some(Segment::Cubic { second, to: end, .. }), Some(first))
                        if second == end
                            && first != *end
                            && pen.segments.len() > 1
                            && pen.start_of(pen.segments.len() - 1) == *end =>
                    {
                        pen.segments.pop();
                        pen.segments.push(Segment::Cubic { first, second: to, to });
                    }
                    _ => pen.segments.push(Segment::Line(to)),
                }
            }
        }
        self.gesture = Some(Gesture::PenPull);
    }

    fn pull_pen(&mut self, to: Point, modifiers: Modifiers) {
        let zoom = self.camera.zoom;
        let Some(pen) = &mut self.pen else { return };
        // The stub that holds the leaving handle goes, to be made again.
        if let [.., before, Segment::Cubic { second, to: end, .. }] = pen.segments[..]
            && second == end
            && before.end() == Some(end)
        {
            pen.segments.pop();
        }
        let Some(place) = pen.segments.last().and_then(Segment::end) else { return };
        let pull = to - place;
        if pull.hypot() * zoom < f64::from(SLOP) {
            return;
        }
        let pull = if modifiers.shift { constrain(pull, ANGLES) } else { pull };
        let last = pen.segments.len() - 1;
        let from = pen.start_of(last);
        match &mut pen.segments[last] {
            Segment::Cubic { second, .. } => *second = place - pull,
            line @ Segment::Line(_) => *line = Segment::Cubic { first: from, second: place - pull, to: place },
            _ => {}
        }
        pen.segments.push(Segment::Cubic { first: place + pull, second: place, to: place });
    }

    pub(super) fn finish_pen(&mut self, closed: bool) {
        let Some(mut pen) = self.pen.take() else { return };
        let count = pen.segments.len();
        let stub = match pen.segments[..] {
            [.., before, Segment::Cubic { first, second, to }] if second == to && before.end() == Some(to) => {
                Some(first)
            }
            _ => None,
        };
        let start = pen.segments.first().and_then(Segment::end);
        if let Some(first) = stub {
            pen.segments.pop();
            if let Some(start) = start.filter(|_| closed) {
                pen.segments.push(Segment::Cubic { first, second: start, to: start });
            }
        }
        if closed {
            pen.segments.push(Segment::Close);
        }
        self.gesture = None;
        if pen.segments.len() > 1 && count > 1 {
            self.add_path(&pen, "draw path");
        }
    }

    fn aim(&mut self, key: Key, channel: Channel, end: SweepEnd, to: Point, modifiers: Modifiers) -> Outcome<()> {
        self.scene = self.editor.drawing.scene();
        let Some(aimed) = self.aimed() else { return Ok(()) };
        let Some(Coat::Gradient(mut gradient)) = self.coat(channel) else { return Ok(()) };
        let Some(back) = inverse(aimed.placement) else { return Ok(()) };
        let other = if end == SweepEnd::Start { aimed.finish } else { aimed.start };
        let turns = !gradient.is_radial() || end == SweepEnd::Finish;
        let to = if modifiers.shift && turns { other + constrain(to - other, ANGLES) } else { to };
        let place = back * to;
        match (&mut gradient.sweep, end) {
            (Sweep::Linear { from, .. }, SweepEnd::Start) => *from = place,
            (Sweep::Linear { to, .. }, SweepEnd::Finish) => *to = place,
            (Sweep::Radial { center, focus, .. }, SweepEnd::Start) => {
                *focus += place - *center;
                *center = place;
            }
            (Sweep::Radial { center, radius, .. }, SweepEnd::Finish) => {
                *radius = (place - *center).hypot().max(1e-4);
            }
        }
        coat(&mut self.editor.drawing, &[key], channel, &Coat::Gradient(gradient))
    }

    pub(super) fn open_context(&mut self, window: UiPoint) {
        self.finish_gesture();
        let at = UiPoint::new(window.x - self.canvas.x, window.y - self.canvas.y);
        if self.tool == Tool::Select
            && let Some(hit) = self.scene.hit(self.page_point(at), self.reach())
        {
            let key = self.scene.outermost(hit, self.scope).or_else(|| self.scene.outermost(hit, None)).unwrap_or(hit);
            if !self.editor.selection().contains(&key) {
                self.editor.select([key]);
            }
        }
        self.popup = Some(Popup::Context(window));
    }

    pub(super) fn hover_at(&mut self, at: UiPoint) -> bool {
        let before = (self.hover, self.cursor());
        self.pointer = Some(at);
        let looks = matches!(self.tool, Tool::Select | Tool::Nodes | Tool::Gradient);
        self.hover = if looks && self.grip_at(at).is_none() {
            let hit = self.scene.hit(self.page_point(at), self.reach());
            match self.tool {
                Tool::Select => hit.and_then(|hit| self.scene.outermost(hit, self.scope).or(Some(hit))),
                _ => hit,
            }
        } else {
            None
        };
        before != (self.hover, self.cursor()) || self.pen.is_some()
    }

    pub fn cursor(&self) -> Cursor {
        match &self.gesture {
            Some(Gesture::Pan { .. }) => return Cursor::Grabbing,
            Some(Gesture::Move(_) | Gesture::Points(_) | Gesture::Aim { .. }) => return Cursor::Move,
            Some(Gesture::Turn(_)) => return Cursor::Grabbing,
            Some(Gesture::Resize(resizing)) => return self.grip_cursor(&resizing.frame, resizing.grip),
            _ => {}
        }
        if self.space_held || self.tool == Tool::Pan {
            return Cursor::Grab;
        }
        if self.tool.draws() {
            return Cursor::Crosshair;
        }
        let Some(at) = self.pointer else { return Cursor::Default };
        if self.tool == Tool::Select {
            match (self.grip_at(at), self.selection_frame()) {
                (Some(Grip::Turn), _) => return Cursor::Grab,
                (Some(Grip::Resize(across, down)), Some(frame)) => return self.grip_cursor(&frame, (across, down)),
                _ => {}
            }
            if self.hover.is_some_and(|key| self.editor.selection().contains(&key)) {
                return Cursor::Move;
            }
        }
        if self.hover.is_some() { Cursor::Pointer } else { Cursor::Default }
    }

    fn grip_cursor(&self, frame: &Frame, grip: (f64, f64)) -> Cursor {
        let along = grip_place(frame, grip) - grip_place(frame, (1.0 - grip.0, 1.0 - grip.1));
        let eighth = (along.atan2() / std::f64::consts::FRAC_PI_4).round().rem_euclid(4.0) as u8;
        match eighth {
            0 => Cursor::ResizeHorizontal,
            1 => Cursor::ResizeFalling,
            2 => Cursor::ResizeVertical,
            _ => Cursor::ResizeRising,
        }
    }

    pub fn context_commands(&self) -> Vec<Command> {
        let listed: &[Command] = if self.tool == Tool::Nodes {
            &[Command::SmoothPoints, Command::SharpenPoints, Command::DeletePoints, Command::ToggleClosed]
        } else if self.editor.selection().is_empty() {
            &[Command::Paste, Command::SelectAll, Command::ShowAll, Command::ZoomPage, Command::PageSize]
        } else {
            &[
                Command::Cut,
                Command::Copy,
                Command::Paste,
                Command::Duplicate,
                Command::Delete,
                Command::Group,
                Command::Ungroup,
                Command::Mask,
                Command::Clip,
                Command::ReleaseMask,
                Command::ToFront,
                Command::Forward,
                Command::Backward,
                Command::ToBack,
                Command::ConvertToPath,
                Command::Hide,
                Command::SaveSelection,
            ]
        };
        listed.iter().copied().filter(|command| self.can(*command)).collect()
    }
}

pub fn message(event: &PointerEvent) -> Msg {
    let (at, modifiers) = (event.local, event.modifiers);
    match event.phase {
        PointerPhase::Down => Msg::Down { at, modifiers, twice: event.clicks.is_multiple_of(2) },
        PointerPhase::Move => Msg::Drag(at, modifiers),
        PointerPhase::Up => Msg::Up(at, modifiers),
    }
}
