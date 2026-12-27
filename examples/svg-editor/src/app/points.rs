use std::collections::BTreeSet;

use guipui::event::Modifiers;
use guipui::geometry::Point as UiPoint;
use kurbo::{Affine, Point, Rect, Vec2};

use super::pointer::Gesture;
use super::{App, Tool};
use crate::document::Document;
use crate::operate::Outcome;
use crate::operate::shapes::{points_of, set_points};
use crate::path::{Handle, PathData, Segment};
use crate::shape::Kind;
use crate::snap::{Rails, constrain};
use crate::values::{enlargement, inverse};
use crate::xml::Key;

const POINT_REACH: f32 = 7.0;

pub struct Edited {
    pub key: Key,
    pub points: PathData,
    pub to_page: Affine,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Grabbed {
    Anchors,
    Handle { handle: Handle, smooth: bool },
    Bend(usize),
}

pub struct PointDrag {
    base: Document,
    points: PathData,
    grabbed: Grabbed,
    from: Point,
    start: Point,
    rails: Rails,
}

impl App {
    pub fn edited_points(&self) -> Option<Edited> {
        let [key] = *self.editor.selection() else { return None };
        let item = self.scene.item(key).filter(|item| item.kind.has_points())?;
        Some(Edited { key, points: points_of(&self.editor.drawing, key).ok()?, to_page: item.to_page })
    }

    pub fn shown_handles(&self, points: &PathData) -> Vec<(Handle, Point)> {
        let mut anchors = self.nodes.chosen.clone();
        if let Some(segment) = self.nodes.segment {
            let ends = points.anchors().into_iter().map(|(anchor, _)| anchor);
            anchors.extend(ends.filter(|anchor| {
                let (arriving, leaving) = points.around(*anchor);
                arriving == Some(segment) || leaving == Some(segment)
            }));
        }
        let mut handles: Vec<(Handle, Point)> = anchors.iter().flat_map(|anchor| points.handles_at(*anchor)).collect();
        handles.sort_by_key(|(handle, _)| *handle);
        handles.dedup_by_key(|(handle, _)| *handle);
        handles
    }

    pub fn bends(points: &PathData) -> Vec<(usize, Point)> {
        let segments = points.segments.iter().enumerate();
        let arcs = segments.filter(|(_, segment)| matches!(segment, Segment::Arc { .. }));
        arcs.filter_map(|(index, _)| Some((index, points.middle(index)?))).collect()
    }

    pub(super) fn press_points(&mut self, at: UiPoint, modifiers: Modifiers, twice: bool) {
        let from = self.page_point(at);
        if let Some(edited) = self.edited_points()
            && self.press_on_points(&edited, at, modifiers, twice)
        {
            return;
        }
        if let Some(hit) = self.scene.hit(from, self.reach())
            && !self.editor.selection().contains(&hit)
        {
            self.nodes.clear();
            self.editor.select([hit]);
            if self.scene.item(hit).is_some_and(|item| matches!(item.kind, Kind::Rect | Kind::Circle | Kind::Ellipse)) {
                self.say("Convert this shape to a path to edit its points".to_owned());
            }
            return;
        }
        if !modifiers.shift {
            self.nodes.clear();
        }
        if twice {
            return self.pick_tool(Tool::Select);
        }
        self.gesture = Some(Gesture::PointMarquee { from, to: from });
    }

    fn press_on_points(&mut self, edited: &Edited, at: UiPoint, modifiers: Modifiers, twice: bool) -> bool {
        let Edited { points, to_page, .. } = edited;
        let to_page = *to_page;
        let near = |place: Point| (self.camera.to_screen(to_page * place) - at).length() <= POINT_REACH;
        if let Some((handle, place)) = self.shown_handles(points).into_iter().find(|(_, place)| near(*place)) {
            let smooth = !modifiers.alt && points.is_smooth(points.anchor_of(handle));
            self.grab(edited, Grabbed::Handle { handle, smooth }, place, at);
            return true;
        }
        if let Some((anchor, place)) = points.anchors().into_iter().rev().find(|(_, place)| near(*place)) {
            let had = self.nodes.chosen.contains(&anchor);
            match (modifiers.shift, had) {
                (true, true) => {
                    self.nodes.chosen.remove(&anchor);
                    return true;
                }
                (true, false) => drop(self.nodes.chosen.insert(anchor)),
                (false, false) => self.nodes.chosen = BTreeSet::from([anchor]),
                (false, true) => {}
            }
            self.nodes.segment = None;
            self.grab(edited, Grabbed::Anchors, place, at);
            return true;
        }
        if let Some((segment, place)) = App::bends(points).into_iter().find(|(_, place)| near(*place)) {
            self.nodes.chosen.clear();
            self.nodes.segment = Some(segment);
            self.grab(edited, Grabbed::Bend(segment), place, at);
            return true;
        }
        let Some(back) = inverse(to_page) else { return false };
        let reach = self.reach() / enlargement(to_page);
        let on_edge = points.nearest(back * self.page_point(at)).filter(|(_, _, distance)| *distance <= reach);
        let Some((segment, along, _)) = on_edge else { return false };
        if twice {
            let mut changed = points.clone();
            if let Some(anchor) = changed.split(segment, along) {
                let key = edited.key;
                let done = self.editor.perform("add point", |drawing| set_points(drawing, key, &changed));
                self.report(done);
                self.nodes.chosen = BTreeSet::from([anchor]);
                self.nodes.segment = None;
            }
        } else {
            self.nodes.chosen.clear();
            self.nodes.segment = Some(segment);
        }
        true
    }

    fn grab(&mut self, edited: &Edited, grabbed: Grabbed, place: Point, at: UiPoint) {
        let base = self.editor.drawing.document().clone();
        let mut rails = Rails::default();
        if self.snapping {
            let page = base.page();
            rails = Rails::gather(&self.scene, page, &[edited.key], self.showing());
        }
        let (from, start) = (self.page_point(at), edited.to_page * place);
        let drag = PointDrag { base, points: edited.points.clone(), grabbed, from, start, rails };
        self.gesture = Some(Gesture::Points(Box::new(drag)));
        self.begin([edited.key], false);
    }

    pub(super) fn drag_points(&mut self, drag: &PointDrag, to: Point, modifiers: Modifiers) -> Outcome<()> {
        let Some(edited) = self.edited_points() else { return Ok(()) };
        let Some(back) = inverse(edited.to_page) else { return Ok(()) };
        let by = to - drag.from;
        if by == Vec2::ZERO {
            return Ok(());
        }
        let by = if modifiers.shift { constrain(by, 4.0) } else { by };
        let place = match drag.grabbed {
            Grabbed::Anchors if !modifiers.shift => self.snapped(&drag.rails, drag.start + by, modifiers),
            _ => drag.start + by,
        };
        let mut points = drag.points.clone();
        match drag.grabbed {
            Grabbed::Anchors => points.move_anchors(&self.nodes.chosen, back * place - back * drag.start),
            Grabbed::Handle { handle, smooth } => points.move_handle(handle, back * place, smooth && !modifiers.alt),
            Grabbed::Bend(segment) => points.bend_arc(segment, back * place),
        }
        self.editor.drawing.replace(drag.base.clone());
        set_points(&mut self.editor.drawing, edited.key, &points)
    }

    pub(super) fn choose_points_in(&mut self, area: Rect) {
        let Some(edited) = self.edited_points() else { return };
        let inside = edited.points.anchors().into_iter().filter(|(_, place)| area.contains(edited.to_page * *place));
        self.nodes.chosen = inside.map(|(anchor, _)| anchor).collect();
        self.nodes.segment = None;
    }

    pub(super) fn nudge_points(&mut self, by: Vec2) -> Outcome<()> {
        let Some(edited) = self.edited_points() else { return Ok(()) };
        let Some(back) = inverse(edited.to_page) else { return Ok(()) };
        let mut points = edited.points;
        points.move_anchors(&self.nodes.chosen, back * by.to_point() - back * Point::ZERO);
        self.editor.adjust("move points", "nudge points", |drawing| set_points(drawing, edited.key, &points))
    }

    pub(super) fn delete_points(&mut self) -> Outcome<()> {
        let Some(edited) = self.edited_points() else { return Ok(()) };
        let mut points = edited.points;
        points.delete_anchors(&self.nodes.chosen);
        if points.segments.len() < 2 {
            return App::unsuitable("A path needs at least two points. Delete the whole shape instead");
        }
        self.nodes.clear();
        self.editor.perform("delete points", |drawing| set_points(drawing, edited.key, &points))
    }

    pub(super) fn reshape(
        &mut self,
        label: &str,
        change: impl FnOnce(&mut PathData, &BTreeSet<usize>, Option<usize>),
    ) -> Outcome<()> {
        let Some(edited) = self.edited_points() else { return App::unsuitable("Pick one shape that has points first") };
        let mut points = edited.points;
        let count = points.segments.len();
        change(&mut points, &self.nodes.chosen, self.nodes.segment);
        self.editor.perform(label, |drawing| set_points(drawing, edited.key, &points))?;
        let still = |anchor: &usize| points.segments.get(*anchor).is_some_and(|segment| segment.end().is_some());
        if points.segments.len() != count {
            self.nodes.clear();
        } else {
            self.nodes.chosen.retain(still);
        }
        Ok(())
    }
}
