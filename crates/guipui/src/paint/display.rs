//! The list of things to draw that a renderer is given.

use std::iter::successors;
use std::ops::Range;

use crate::element::{MotionInput, Part, PartMotion, Shading, TextContent};
use crate::geometry::{Axis, Insets, Point, Rect, Size};
use crate::id::NodeId;
use crate::native::Natives;
use crate::paint::bent::{Step, Way};
use crate::paint::image::ImageSource;
use crate::paint::layers::{LETTER_OVERHANG, extent, grown, reaches_corner};
use crate::paint::picture::{Depth, Picture, Sight};
use crate::paint::projection::Projection;
use crate::paint::shader::Effect;
use crate::paint::stroke::Strokes;
use crate::paint::{Blend, Border, Color, Corners, Gradient, Paint, Pose, Shadow, Sides, Transform};
use crate::text::rich::Spans;
use crate::ui::layout::marks::Mark;
use crate::ui::layout::{Content, EVERYWHERE, Layout, Node, ScrollInfo};

#[derive(Clone, Debug, PartialEq)]
pub enum DrawCommand {
    Rect {
        rect: Rect,
        fill: Color,
        radius: Corners,
        border: Option<Border>,
    },
    Gradient {
        rect: Rect,
        gradient: Gradient,
        radius: Corners,
    },
    Text {
        rect: Rect,
        content: TextContent,
        color: Color,
        /// The bytes of it that are drawn, which is all of it with none. They are where they'd be in the whole.
        part: Option<Range<usize>>,
    },
    Image {
        rect: Rect,
        source: ImageSource,
        radius: Corners,
    },
    Strokes {
        /// Where their own corner goes.
        corner: Point,
        strokes: Strokes,
    },
    Shadow {
        rect: Rect,
        color: Color,
        radius: Corners,
        blur: f32,
    },
    /// Blurs what's drawn so far, on the surface or in the layer it's in.
    Backdrop {
        rect: Rect,
        radius: Corners,
        blur: f32,
        opacity: f32,
    },
    PushClip(Rect),
    PopClip,
    PushTransform {
        transform: Projection,
        opacity: f32,
        /// Whether it has stopped moving, so that letters can be drawn for just where they are.
        still: bool,
    },
    PopTransform,
    PushEffect(Box<Affected>),
    PopEffect,
    PushLayer(Box<Layered>),
    PopLayer,
}

/// Things drawn apart and then put down as one.
#[derive(Clone, Debug, PartialEq)]
pub struct Layered {
    /// All of it is in here.
    pub area: Rect,
    pub shape: Option<(Rect, Corners)>,
    pub opacity: f32,
    pub blend: Blend,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Affected {
    pub rect: Rect,
    pub effect: Effect,
    pub time: f32,
    pub pointer: Option<Point>,
}

impl Affected {
    pub fn new(rect: Rect, effect: &Effect, time: f32, pointer: Option<Point>) -> Affected {
        let within =
            |at: Point| Point::new((at.x - rect.x) / rect.width.max(1.0), (at.y - rect.y) / rect.height.max(1.0));
        let on = |at: &Point| (0.0..=1.0).contains(&at.x) && (0.0..=1.0).contains(&at.y);
        Affected { rect, effect: effect.clone(), time, pointer: pointer.map(within).filter(on) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub shown: f32,
    pub grown: f32,
    pub held: bool,
}

pub struct Interaction<'a> {
    pub focused: Option<NodeId>,
    pub hovered: Option<NodeId>,
    pub pressed: Option<NodeId>,
    /// What's being dragged, which is fainter where it came from.
    pub lifted: Option<NodeId>,
    pub age: &'a dyn Fn(NodeId) -> f32,
    pub time: f32,
    pub easing: &'a dyn Fn(NodeId) -> Option<Paint>,
    pub marked: &'a dyn Fn(usize) -> Vec<Rect>,
    pub under: &'a dyn Fn(usize) -> Vec<(Rect, Color)>,
    /// How much room a field gives its text to lie in, which is no end of it for one that scrolls sideways.
    pub wide: &'a dyn Fn(usize) -> f32,
    /// The parts of a text that are moved by themselves, and where they are.
    pub parts: &'a dyn Fn(NodeId) -> Vec<(Range<usize>, Rect)>,
    pub editing: Vec<Editing>,
    pub scrollbars: Option<Scrollbars>,
    pub bar: &'a dyn Fn(NodeId, Axis) -> Bar,
    pub pointer: Option<Point>,
    pub pressed_at: Option<(Point, f32)>,
    pub less_motion: bool,
    pub scale: f32,
    pub still: &'a dyn Fn(NodeId) -> bool,
    /// Whether to leave room for the views of `native`, which are behind the window.
    pub natives: &'a Natives,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Editing {
    pub id: NodeId,
    pub caret: Rect,
    pub carets: Vec<Rect>,
    pub selection: Vec<Rect>,
    pub scroll: Point,
    pub composed: Option<(TextContent, Rect)>,
    pub lit: bool,
}

const LONG_AFTER: f32 = 3600.0;
const LEFT_OPACITY: f32 = 0.35;
const DISABLED_OPACITY: f32 = 0.45;
const PLACEHOLDER_ALPHA: f32 = 0.45;
const SELECTION_ALPHA: f32 = 0.3;
const MARK_RADIUS: f32 = 2.0;
const CARET_WIDTH: f32 = 1.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scrollbars {
    pub thickness: f32,
    pub wide: f32,
    pub linger: Option<f32>,
    pub inset: f32,
    pub min_length: f32,
    pub thumb: Color,
    pub active: Color,
}

impl Default for Scrollbars {
    fn default() -> Scrollbars {
        Scrollbars {
            thickness: 6.0,
            wide: 10.0,
            linger: Some(0.9),
            inset: 2.0,
            min_length: 24.0,
            thumb: Color::srgba(0.5, 0.5, 0.5, 0.5),
            active: Color::srgba(0.5, 0.5, 0.5, 0.9),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hints {
    pub delay: f32,
    pub background: Color,
    pub color: Color,
    pub text_size: f32,
    pub radius: f32,
    pub max_width: f32,
}

impl Default for Hints {
    fn default() -> Hints {
        Hints {
            delay: 0.5,
            background: Color::srgb(0.1, 0.1, 0.12),
            color: Color::WHITE,
            text_size: 12.0,
            radius: 4.0,
            max_width: 280.0,
        }
    }
}

pub fn scrollbar(info: &ScrollInfo, style: &Scrollbars) -> Option<(Rect, Rect)> {
    let furthest = info.max_offset();
    if furthest <= 0.5 {
        return None;
    }
    let (axis, cross) = (info.axis, info.axis.other());
    let length = axis.main(info.viewport.size());
    let across = cross.end(&info.edge) - style.thickness - style.inset;
    let start = axis.start(&info.viewport);
    let thumb = (length * (f64::from(length) / info.content) as f32).max(style.min_length).min(length);
    let travelled = (length - thumb) * (info.offset / furthest).clamp(0.0, 1.0) as f32;
    Some((
        axis.rect(start, across, length, style.thickness),
        axis.rect(start + travelled, across, thumb, style.thickness),
    ))
}

fn selection_fill(paint: &Paint, ink: Color) -> Color {
    paint.selection.unwrap_or(ink.with_alpha(ink.alpha * SELECTION_ALPHA))
}

pub fn settled_paint<M>(
    node: &Node<M>,
    focused: Option<NodeId>,
    hovered: Option<NodeId>,
    pressed: Option<NodeId>,
) -> Paint {
    if node.disabled {
        let look = node.states.as_ref().and_then(|states| states.disabled.as_ref()).filter(|_| node.dims);
        return match look {
            Some(look) => look.over(&node.paint),
            None if node.dims => Paint { opacity: node.paint.opacity * DISABLED_OPACITY, ..node.paint },
            None => node.paint,
        };
    }
    let Some(states) = node.states.as_ref() else { return node.paint };
    let is = |state: Option<NodeId>| state == Some(node.id);
    [(is(pressed), &states.pressed), (is(focused), &states.focused), (is(hovered), &states.hovered)]
        .into_iter()
        .find_map(|(active, look)| look.as_ref().filter(|_| active))
        .map_or(node.paint, |look| look.over(&node.paint))
}

pub(crate) fn paint_of<M>(node: &Node<M>, interaction: &Interaction) -> Paint {
    let easing = node.transition.and_then(|_| (interaction.easing)(node.id));
    easing.unwrap_or_else(|| settled_paint(node, interaction.focused, interaction.hovered, interaction.pressed))
}

fn input_of<M>(node: &Node<M>, interaction: &Interaction) -> MotionInput {
    let corner = Point::new(node.rect.x, node.rect.y);
    MotionInput {
        age: (interaction.age)(node.id),
        time: interaction.time,
        focused: interaction.focused == Some(node.id),
        hovered: interaction.hovered == Some(node.id),
        pressed: interaction.pressed == Some(node.id),
        size: node.rect.size(),
        scale: interaction.scale,
        pointer: interaction.pointer.map(|pointer| pointer - corner),
        pressed_at: interaction.pressed_at.map(|(position, time)| (position - corner, time)),
        less_motion: interaction.less_motion,
    }
}

pub fn effect_of<M>(node: &Node<M>, interaction: &Interaction) -> Option<Effect> {
    Some(match node.effect.as_ref()? {
        Shading::Still(effect) => Effect::clone(effect),
        Shading::By(effect) => effect(&input_of(node, interaction)),
    })
}

pub fn pose_of<M>(node: &Node<M>, interaction: &Interaction) -> Option<Pose> {
    let moved = node.motion.as_ref().map(|motion| moved_by(&**motion, &input_of(node, interaction)));
    let pose = moved.or(node.transform.map(|transform| transform.settled()));
    if node.part_motion.is_none() {
        return pose;
    }
    let pose = pose.unwrap_or(Transform::NONE.settled());
    let settled = pose.settled && part_poses(node, interaction).iter().all(|(.., pose)| pose.settled);
    Some(Pose { settled, ..pose })
}

fn moved_by(motion: &dyn Fn(&MotionInput) -> Pose, input: &MotionInput) -> Pose {
    let rested = input.less_motion.then(|| motion(&MotionInput { age: LONG_AFTER, ..*input }));
    rested.filter(|pose| pose.settled).unwrap_or_else(|| motion(input))
}

fn part_poses<M>(node: &Node<M>, interaction: &Interaction) -> Vec<(Range<usize>, Rect, Pose)> {
    let Some(PartMotion { motion, .. }) = &node.part_motion else { return Vec::new() };
    let whole = input_of(node, interaction);
    let parts = (interaction.parts)(node.id);
    let of = parts.len();
    let posed = |(at, (part, rect)): (usize, (Range<usize>, Rect))| {
        let corner = Point::new(rect.x - node.rect.x, rect.y - node.rect.y);
        let input = MotionInput {
            size: rect.size(),
            pointer: whole.pointer.map(|pointer| pointer - corner),
            pressed_at: whole.pressed_at.map(|(position, time)| (position - corner, time)),
            ..whole
        };
        let pose = moved_by(&|input| motion(input, Part { at, of }), &input);
        (part, rect, pose)
    };
    parts.into_iter().enumerate().map(posed).collect()
}

struct Words<'a> {
    room: Rect,
    content: &'a TextContent,
    color: Color,
    shadow: Option<Shadow>,
}

impl Words<'_> {
    fn write(&self, parts: Vec<(Range<usize>, Rect, Pose)>, commands: &mut Vec<DrawCommand>) {
        if parts.iter().all(|(.., pose)| *pose == Transform::NONE.settled()) {
            commands.extend(self.shadow.map(|shadow| self.cast(shadow, None)));
            return commands.push(self.letters(None));
        }
        let marked = self.content.spans.as_ref().is_some_and(Spans::marked);
        // What's over something else fades as one with it.
        let layered = |pose: &Pose| (self.shadow.is_some() || marked) && pose.transform.opacity < 1.0;
        let push = |rect: &Rect, pose: &Pose, opacity: f32| {
            let transform = pose.transform.projection(rect);
            DrawCommand::PushTransform { transform, opacity, still: pose.settled }
        };
        // Under all the letters, as when they rest.
        if let Some(shadow) = self.shadow {
            for (part, rect, pose) in parts.iter().filter(|(.., pose)| !layered(pose)) {
                commands.extend([push(rect, pose, 1.0), self.cast(shadow, Some(part)), DrawCommand::PopTransform]);
            }
        }
        for (part, rect, pose) in &parts {
            let opacity = pose.transform.opacity.clamp(0.0, 1.0);
            if layered(pose) {
                let layer = Layered { area: self.reach(rect, marked), shape: None, opacity, blend: Blend::Normal };
                commands.extend([push(rect, pose, 1.0), DrawCommand::PushLayer(Box::new(layer))]);
                commands.extend(self.shadow.map(|shadow| self.cast(shadow, Some(part))));
                commands.extend([self.letters(Some(part)), DrawCommand::PopLayer]);
            } else {
                commands.extend([push(rect, pose, opacity), self.letters(Some(part))]);
            }
            commands.push(DrawCommand::PopTransform);
        }
    }

    /// Where a part draws. What marks it goes on under the spaces beside it, which its own `rect` leaves out.
    fn reach(&self, rect: &Rect, marked: bool) -> Rect {
        let along = if marked { Rect::new(self.room.x, rect.y, self.room.width, rect.height) } else { *rect };
        let own = grown(&rect.around(&along), self.content.size.max(rect.height) * LETTER_OVERHANG);
        self.shadow.map_or(own, |shadow| own.around(&own.translate(shadow.offset)))
    }

    fn cast(&self, shadow: Shadow, part: Option<&Range<usize>>) -> DrawCommand {
        let spans = self.content.spans.as_ref().map(Spans::in_shadow);
        DrawCommand::Text {
            rect: self.room.translate(shadow.offset),
            content: TextContent { spans, ..self.content.clone() },
            color: shadow.color,
            part: part.cloned(),
        }
    }

    fn letters(&self, part: Option<&Range<usize>>) -> DrawCommand {
        DrawCommand::Text { rect: self.room, content: self.content.clone(), color: self.color, part: part.cloned() }
    }
}

/// Where each node is moved to, worked out for only those that move something.
pub struct Moved<'a, M> {
    layout: &'a Layout<M>,
    /// In the window, or on the panel it's on.
    each: Vec<(usize, Projection)>,
    /// The panels on a picture together, from the front to the back.
    seen: Vec<PanelSeen>,
}

struct PanelSeen {
    panel: usize,
    size: Size,
    way: Way,
    /// What it's seen in.
    picture: usize,
    sight: Sight,
}

impl<M> Moved<'_, M> {
    /// Where it's moved to in the window or on the panel it's on, wherever that shows.
    pub fn inside(&self, index: usize) -> &Projection {
        let nodes = &self.layout.nodes;
        successors(Some(index), |at| nodes[*at].drawn_in())
            .filter(|at| nodes[*at].moves())
            .find_map(|at| self.each.binary_search_by_key(&at, |(mover, _)| *mover).ok())
            .map_or(&Projection::IDENTITY, |place| &self.each[place].1)
    }

    fn panel(&self, panel: usize) -> Option<&PanelSeen> {
        self.seen.iter().find(|seen| seen.panel == panel)
    }

    /// From a panel, or the window, to the window. None if nothing shows it.
    pub(crate) fn way(&self, panel: Option<usize>) -> Option<Way> {
        panel.map_or(Some(Way::default()), |panel| self.panel(panel).map(|seen| seen.way.clone()))
    }

    /// Where a point of the window is on a panel, if that's there.
    pub(crate) fn onto(&self, panel: Option<usize>, point: Point) -> Option<Point> {
        panel.map_or(Some(point), |panel| self.panel(panel)?.way.back(point))
    }

    /// As `onto`, but past the edge of something bent it goes on.
    pub(crate) fn toward(&self, panel: Option<usize>, point: Point) -> Option<Point> {
        panel.map_or(Some(point), |panel| self.panel(panel)?.way.near(point))
    }

    /// Where a point of the window is in what an element is laid out in, if that's there.
    pub(crate) fn back(&self, index: usize, point: Point) -> Option<Point> {
        let on = self.onto(self.layout.panel_of(index), point)?;
        self.inside(index).inverse()?.apply(on)
    }

    /// The box in the window round a part of what an element is laid out in.
    pub(crate) fn shown(&self, index: usize, part: &Rect) -> Option<Rect> {
        let Some(panel) = self.layout.panel_of(index) else { return self.inside(index).bounds(part) };
        let way = &self.panel(panel)?.way;
        match way.flat() {
            Some(flat) => self.inside(index).then(flat).bounds(part),
            None => way.out(&self.inside(index).bounds(part)?),
        }
    }

    pub(crate) fn middle_of(&self, panel: Option<usize>) -> Point {
        let size = panel.and_then(|panel| self.panel(panel)).map_or(Size::ZERO, |seen| seen.size);
        Point::new(size.width * 0.5, size.height * 0.5)
    }

    /// How far it is round a panel whose sides meet, across and down, and 0 where they don't.
    pub(crate) fn rounds(&self, panel: Option<usize>) -> Point {
        let seen = panel.and_then(|panel| self.panel(panel));
        seen.map_or(Point::ZERO, |PanelSeen { size, sight, .. }| {
            let [across, down] = sight.closes();
            Point::new(if across { size.width } else { 0.0 }, if down { size.height } else { 0.0 })
        })
    }

    pub(crate) fn ways_of_panels(&self) -> Vec<(usize, Way)> {
        self.seen.iter().map(|seen| (seen.panel, seen.way.clone())).collect()
    }

    /// The picture that a panel is seen in.
    pub(crate) fn seen_in(&self, panel: usize) -> Option<usize> {
        self.panel(panel).map(|seen| seen.picture)
    }

    /// The panels that show at a point in a picture, from the front to the back, and where on each that is. The point is of
    /// what the picture is on.
    pub(crate) fn panels_at(&self, picture: usize, point: Point) -> Vec<(usize, Point)> {
        let there = || self.seen.iter().filter(|seen| seen.picture == picture);
        let rect = self.layout.nodes[picture].rect;
        let at = there().next().and_then(|_| self.inside(picture).inverse()?.apply(point));
        let Some(at) = at else { return Vec::new() };
        let at = Point::new((at.x - rect.x) / rect.width, (at.y - rect.y) / rect.height);
        let mut found: Vec<(Depth, (usize, Point))> = Vec::new();
        for PanelSeen { panel, size, sight, .. } in there() {
            let Some((on, depth)) = sight.enter(at) else { continue };
            let place = found.iter().position(|(other, _)| depth.is_before(other)).unwrap_or(found.len());
            found.insert(place, (depth, (*panel, Point::new(on.x * size.width, on.y * size.height))));
        }
        found.into_iter().map(|(_, found)| found).collect()
    }

    fn follow_panels(&mut self) {
        let layout = self.layout;
        let size = |index: usize| layout.nodes[index].panel.as_ref().map(|mounted| mounted.on.size());
        let id = |index: usize| layout.nodes[index].panel.as_ref().map(|mounted| mounted.on.id());
        let mut unseen: Vec<usize> = Vec::new();
        for (index, _) in layout.marked(Mark::Panel) {
            // Only the first of those with the same one is drawn.
            if unseen.iter().all(|other| id(*other) != id(index)) {
                unseen.push(index);
            }
        }
        let mut surfaces = vec![(None, Way::default())];
        let mut next = 0;
        while let Some((surface, out)) = surfaces.get(next).cloned() {
            next += 1;
            let here = layout.all_on(surface);
            let pictures = layout.marked(Mark::Picture).rev();
            for (picture, node) in pictures.filter(|(index, node)| here.contains(index) && node.is_visible()) {
                for sight in node.picture().filter(|_| !unseen.is_empty()).map(Picture::sights).unwrap_or_default() {
                    let Some(at) = unseen.iter().position(|panel| id(*panel) == Some(sight.picture.id())) else {
                        continue;
                    };
                    let panel = unseen.remove(at);
                    let (size, rect) = (size(panel).unwrap_or_default(), node.rect);
                    let whole = Projection::scale(Point::new(1.0 / size.width, 1.0 / size.height));
                    let around = Projection::scale(Point::new(rect.width, rect.height))
                        .then(Projection::translate(Point::new(rect.x, rect.y)))
                        .then(*self.inside(picture));
                    let way = sight.steps().fold(Way::default().then(Step::Flat(whole)), Way::then);
                    let way = way.then(Step::Flat(around)).then_all(&out);
                    surfaces.push((Some(panel), way.clone()));
                    self.seen.push(PanelSeen { panel, size, way, picture, sight });
                }
            }
        }
    }
}

pub fn transforms<'a, M>(layout: &'a Layout<M>, interaction: &Interaction) -> Option<Moved<'a, M>> {
    let mut moved = Moved { layout, each: Vec::new(), seen: Vec::new() };
    for (index, node) in layout.marked(Mark::Moves) {
        let outer = node.drawn_in().map_or(Projection::IDENTITY, |parent| *moved.inside(parent));
        let own = pose_of(node, interaction).map(|pose| pose.transform.projection(&node.rect));
        moved.each.push((index, own.map_or(outer, |own| own.then(outer))));
    }
    if layout.has(Mark::Panel) {
        moved.follow_panels();
    }
    (!moved.each.is_empty()).then_some(moved)
}

#[derive(Clone, Copy)]
struct Outside {
    surface: Option<Rect>,
    clipped: Option<Rect>,
}

#[derive(Clone, Copy)]
struct Open {
    index: usize,
    outline: Option<(Rect, Corners, Border)>,
    transformed: Option<Outside>,
    faded: Option<(usize, Outside)>,
    affected: Option<Outside>,
    rounded: Option<(usize, Outside)>,
}

struct Painter {
    commands: Vec<DrawCommand>,
    surface: Option<Rect>,
    clipped: Option<Rect>,
}

impl Painter {
    fn go_in(&mut self, clip: Rect, inside: Rect, command: DrawCommand) -> Outside {
        self.clip_to(clip);
        let outside = Outside { surface: self.surface, clipped: self.clipped };
        self.commands.push(command);
        (self.surface, self.clipped) = (Some(inside), None);
        outside
    }

    fn come_out(&mut self, outside: Outside, command: DrawCommand) {
        if self.clipped.is_some() {
            self.commands.push(DrawCommand::PopClip);
        }
        self.commands.push(command);
        (self.surface, self.clipped) = (outside.surface, outside.clipped);
    }

    fn open_layer(&mut self, clip: Rect, layered: Layered) -> (usize, Outside) {
        let outside = self.go_in(clip, clip, DrawCommand::PushLayer(Box::new(layered)));
        (self.commands.len() - 1, outside)
    }

    /// A layer costs some memory and time, so it becomes something simpler wherever that comes out the same.
    fn close_layer(&mut self, (start, outside): (usize, Outside)) {
        self.come_out(outside, DrawCommand::PopLayer);
        let last = self.commands.len() - 1;
        let (before, inside) = self.commands.split_at_mut(start + 1);
        let inside = &inside[..last - start - 1];
        let Some(DrawCommand::PushLayer(layered)) = before.last_mut() else { return };
        let plain = layered.blend == Blend::Normal;
        let simpler = match &layered.shape {
            Some((shape, corners)) if plain && !reaches_corner(inside, shape, corners) => {
                Some((DrawCommand::PushClip(EVERYWHERE), DrawCommand::PopClip))
            }
            None if plain && extent(inside).1 <= 1 => {
                let fade = DrawCommand::PushTransform {
                    transform: Projection::IDENTITY,
                    opacity: layered.opacity,
                    still: true,
                };
                Some((fade, DrawCommand::PopTransform))
            }
            _ => None,
        };
        match simpler {
            Some((push, pop)) => (self.commands[start], self.commands[last]) = (push, pop),
            None => {
                let area = extent(inside).0;
                layered.area = layered.shape.map_or(area, |(shape, _)| shape.intersect(&area));
            }
        }
    }

    fn clip_to(&mut self, clip: Rect) {
        let wanted = Some(clip).filter(|clip| Some(*clip) != self.surface);
        if wanted != self.clipped {
            if self.clipped.is_some() {
                self.commands.push(DrawCommand::PopClip);
            }
            self.commands.extend(wanted.map(DrawCommand::PushClip));
            self.clipped = wanted;
        }
    }

    fn close<M>(&mut self, node: &Node<M>, open: Open, interaction: &Interaction) {
        if let Some(rounded) = open.rounded {
            self.close_layer(rounded);
        }
        if let Some((rect, radius, border)) = open.outline.filter(|(rect, ..)| may_show(rect, &node.own_clip())) {
            self.clip_to(node.own_clip());
            let fill = Color::TRANSPARENT;
            self.commands.push(DrawCommand::Rect { rect, fill, radius, border: Some(border) });
        }
        if let Some(style) = interaction.scrollbars.filter(|_| !node.bare) {
            for info in node.tracks() {
                let bar = (interaction.bar)(node.id, info.axis);
                if bar.shown <= 0.0 {
                    continue;
                }
                let style =
                    Scrollbars { thickness: style.thickness + (style.wide - style.thickness) * bar.grown, ..style };
                let Some((_, thumb)) = scrollbar(&info, &style) else { continue };
                let thumb = thumb.intersect(&info.edge);
                if thumb.is_empty() || !may_show(&thumb, &node.own_clip()) {
                    continue;
                }
                let color = if bar.held { style.active } else { style.thumb };
                self.clip_to(node.own_clip());
                self.commands.push(DrawCommand::Rect {
                    rect: thumb,
                    fill: color.with_alpha(color.alpha * bar.shown),
                    radius: Corners::all(style.thickness * 0.5),
                    border: None,
                });
            }
        }
        if let Some(outside) = open.affected {
            self.come_out(outside, DrawCommand::PopEffect);
        }
        if let Some(faded) = open.faded {
            self.close_layer(faded);
        }
        if let Some(outside) = open.transformed {
            self.come_out(outside, DrawCommand::PopTransform);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Showing {
    /// Passing over what can't be seen.
    Seen,
    #[cfg(any(debug_assertions, feature = "testing"))]
    Whole,
    /// With what's private covered.
    Redacted,
}

pub fn display_list<M>(layout: &Layout<M>, interaction: &Interaction) -> Vec<DrawCommand> {
    drawn(layout, interaction, Showing::Seen, None)
}

/// What's on a panel, in its own units.
pub(crate) fn panel_list<M>(layout: &Layout<M>, interaction: &Interaction, panel: usize) -> Vec<DrawCommand> {
    drawn(layout, interaction, Showing::Seen, Some(panel))
}

/// The same without passing over what can't be seen.
#[cfg(any(debug_assertions, feature = "testing"))]
pub(crate) fn whole_list<M>(layout: &Layout<M>, interaction: &Interaction) -> Vec<DrawCommand> {
    drawn(layout, interaction, Showing::Whole, None)
}

/// Lines aren't kept to the element they're in.
fn drawn_on<M>(node: &Node<M>) -> Rect {
    match &node.content {
        Content::Strokes(strokes) => {
            let lines = strokes.bounds().map(|all| all.translate(Point::new(node.rect.x, node.rect.y)));
            lines.map_or(node.rect, |lines| lines.around(&node.rect))
        }
        _ => node.rect,
    }
}

/// Clips are rounded to pixels, so what's right beside one may still be seen.
const BESIDE: f32 = 2.0;

pub(crate) fn may_show(rect: &Rect, clip: &Rect) -> bool {
    !clip.is_empty() && rect.inset(Insets::all(-BESIDE)).intersects(clip)
}

/// Everywhere that drawing it could change, but not what's in it, whatever state it's in. Its parts are all in this.
pub(crate) fn reach_of<M>(node: &Node<M>) -> Option<Rect> {
    if node.moves() || node.gist.has(Mark::Shades) {
        return Some(EVERYWHERE);
    }
    let own = if node.gist.strokes { drawn_on(node) } else { node.rect };
    let mut reach = Some(own).filter(|own| !own.is_empty());
    let mut add = |rect: Rect| reach = Some(reach.map_or(rect, |reach| reach.around(&rect)));
    // One around what has no height is still a line.
    if node.gist.outlined > 0.0 {
        add(node.rect.inset(Insets::all(-node.gist.outlined)));
    }
    if node.scroll.is_some() || node.across.is_some() {
        node.tracks().map(|info| info.edge).filter(|edge| !edge.is_empty()).for_each(add);
    }
    reach
}

const COVER: Color = Color::srgb(0.35, 0.35, 0.38);

pub fn redacted_list<M>(layout: &Layout<M>, interaction: &Interaction) -> Vec<DrawCommand> {
    drawn(layout, interaction, Showing::Redacted, None)
}

fn drawn<M>(layout: &Layout<M>, interaction: &Interaction, showing: Showing, panel: Option<usize>) -> Vec<DrawCommand> {
    let all = layout.all_on(panel);
    let redact = showing == Showing::Redacted;
    let mut concealed: Vec<bool> = Vec::with_capacity(if redact { layout.nodes.len() } else { 0 });
    // What it's easing from may have been drawn further out than anything it can be now.
    let further = |node: &Node<M>| {
        let outline = (interaction.easing)(node.id).and_then(|paint| paint.outline);
        outline.is_some_and(|outline| outline.gap + outline.width > node.gist.outlined)
    };
    let skips = showing == Showing::Seen && !layout.marked(Mark::Eases).any(|(_, node)| further(node));
    let surface = layout.nodes.get(all.start).map(|root| root.clip);
    let mut painter = Painter { commands: Vec::new(), surface, clipped: None };
    let mut open: Vec<Open> = Vec::new();
    let mut cuts = false;
    let moved = layout.has(Mark::Shades).then(|| transforms(layout, interaction)).flatten();
    let mut next = all.start;
    while let Some(node) = layout.nodes[..all.end].get(next) {
        let index = next;
        if let Some(past) = layout.past_hidden(index).filter(|_| skips) {
            next = past;
            continue;
        }
        next += 1;
        while let Some(last) = open.last().copied().filter(|last| Some(last.index) != node.drawn_in()) {
            open.pop();
            painter.close(&layout.nodes[last.index], last, interaction);
        }
        let clip = node.own_clip();
        let shown = !drawn_on(node).intersect(&clip).is_empty();
        let pose = pose_of(node, interaction);
        let transformed = pose.map(|pose| {
            let transform = pose.transform.projection(&node.rect);
            painter.go_in(
                node.within,
                node.own_clip(),
                DrawCommand::PushTransform { transform, opacity: 1.0, still: (interaction.still)(node.id) },
            )
        });
        let paint = paint_of(node, interaction);
        let left = if interaction.lifted == Some(node.id) { LEFT_OPACITY } else { 1.0 };
        let opacity = pose.map_or(1.0, |pose| pose.transform.opacity) * paint.opacity * left;
        let within = redact && node.parent.is_some_and(|parent| concealed[parent]);
        if paint.backdrop_blur > 0.0 && shown && !within {
            painter.clip_to(clip);
            let (rect, radius, blur) = (node.rect, paint.rounding(), paint.backdrop_blur);
            painter.commands.push(DrawCommand::Backdrop { rect, radius, blur, opacity: opacity.clamp(0.0, 1.0) });
        }
        let faded = (opacity < 1.0 || paint.blend != Blend::Normal).then(|| {
            let layered = Layered { area: Rect::ZERO, shape: None, opacity: opacity.max(0.0), blend: paint.blend };
            painter.open_layer(clip, layered)
        });
        let affected = effect_of(node, interaction).map(|effect| {
            let pointer = interaction.pointer.and_then(|pointer| match &moved {
                Some(moved) => moved.back(index, pointer),
                None => Some(pointer),
            });
            let effect = Affected::new(node.rect, &effect, interaction.time, pointer);
            painter.go_in(clip, clip, DrawCommand::PushEffect(Box::new(effect)))
        });
        let private = redact && node.semantics.as_ref().is_some_and(|semantics| semantics.private);
        if redact {
            concealed.push(within || private);
        }
        if private && !within && shown {
            painter.clip_to(clip);
            let (rect, radius) = (node.rect, node.paint.rounding());
            painter.commands.push(DrawCommand::Rect { rect, fill: COVER, radius, border: None });
        }
        if shown && !within && !private {
            painter.clip_to(clip);
            let commands = &mut painter.commands;
            if let Some(shadow) = paint.box_shadow {
                let rect = node.rect.translate(shadow.offset);
                let (color, radius) = (shadow.color, paint.rounding());
                commands.push(match shadow.blur > 0.0 {
                    true => DrawCommand::Shadow { rect, color, radius, blur: shadow.blur },
                    false => DrawCommand::Rect { rect, fill: color, radius, border: None },
                });
            }
            if let Some(gradient) = paint.gradient {
                commands.push(DrawCommand::Gradient { rect: node.rect, gradient, radius: paint.rounding() });
            }
            let fill = paint.background.filter(|_| paint.gradient.is_none());
            if fill.is_some() || paint.border.is_some() {
                let whole = [node.rect];
                let boxes = if node.pieces.is_empty() { &whole[..] } else { &node.pieces[..] };
                commands.extend(boxes.iter().map(|rect| DrawCommand::Rect {
                    rect: *rect,
                    fill: fill.unwrap_or(Color::TRANSPARENT),
                    radius: paint.rounding(),
                    border: paint.border,
                }));
            }
            match &node.content {
                Content::Text(content) => {
                    let inner = node.content_rect();
                    let corner = Point::new(inner.x, inner.y);
                    for (rect, fill) in (interaction.under)(index) {
                        commands.push(DrawCommand::Rect {
                            rect: rect.translate(corner),
                            fill,
                            radius: Corners::all(MARK_RADIUS),
                            border: None,
                        });
                    }
                    for selected in (interaction.marked)(index) {
                        commands.push(DrawCommand::Rect {
                            rect: selected.translate(corner),
                            fill: selection_fill(&paint, node.ink),
                            radius: Corners::ZERO,
                            border: None,
                        });
                    }
                    let color = paint.color.unwrap_or(node.ink);
                    let words = Words { room: inner, content, color, shadow: paint.shadow };
                    words.write(part_poses(node, interaction), commands);
                }
                Content::Input(content) if redact && content.masked => {}
                Content::Input(content) => {
                    let inner = node.content_rect();
                    let editing = interaction.editing.iter().find(|editing| editing.id == node.id);
                    let scroll = editing.map_or(Point::ZERO, |editing| editing.scroll);
                    let composed = editing.and_then(|editing| editing.composed.as_ref());
                    let size = content.text.size;
                    let top =
                        if content.multiline { inner.y } else { inner.y + ((inner.height - size) * 0.5).max(0.0) };
                    let origin = Point::new(inner.x - scroll.x, top - scroll.y);
                    let color = paint.color.unwrap_or(node.ink);
                    let faint = |alpha: f32| color.with_alpha(color.alpha * alpha);
                    let plain =
                        |rect: Rect, fill: Color| DrawCommand::Rect { rect, fill, radius: Corners::ZERO, border: None };
                    // One line only needs cutting at its ends, and letters reach below the size of their font.
                    let seen = match content.multiline {
                        true => inner,
                        false => Rect::new(inner.x, node.rect.y, inner.width, node.rect.height),
                    };
                    painter.clip_to(clip.intersect(&seen));
                    let commands = &mut painter.commands;
                    for (rect, fill) in (interaction.under)(index) {
                        let (rect, radius) = (rect.translate(origin), Corners::all(MARK_RADIUS));
                        commands.push(DrawCommand::Rect { rect, fill, radius, border: None });
                    }
                    for selected in editing.map(|editing| editing.selection.as_slice()).unwrap_or_default() {
                        commands.push(plain(selected.translate(origin), selection_fill(&paint, node.ink)));
                    }
                    let hint = content.placeholder_color.unwrap_or_else(|| faint(PLACEHOLDER_ALPHA));
                    let ink = if content.is_empty() && composed.is_none() { hint } else { color };
                    let wide = (interaction.wide)(index);
                    let shown = composed.map_or_else(|| content.shown(), |(shown, _)| shown.clone());
                    commands.push(DrawCommand::Text {
                        rect: Rect::new(origin.x, origin.y, wide, size),
                        content: shown,
                        color: ink,
                        part: None,
                    });
                    if let Some((_, part)) = composed {
                        let under = Rect::new(origin.x + part.x, origin.y + part.bottom(), part.width, 1.0);
                        commands.push(plain(under, color));
                    }
                    if let Some(editing) = editing.filter(|editing| editing.lit) {
                        for caret in [&editing.caret].into_iter().chain(&editing.carets) {
                            let caret = caret.translate(origin);
                            let rect = Rect::new(caret.x - CARET_WIDTH * 0.5, caret.y, CARET_WIDTH, caret.height);
                            commands.push(plain(rect, color));
                        }
                    }
                }
                Content::Image(source) => commands.push(DrawCommand::Image {
                    rect: node.rect,
                    source: source.clone(),
                    radius: paint.rounding(),
                }),
                Content::Strokes(strokes) => {
                    let corner = Point::new(node.rect.x, node.rect.y);
                    let bounds = strokes.bounds().map(|bounds| bounds.translate(corner));
                    if bounds.is_some_and(|bounds| !bounds.intersect(&clip).is_empty()) {
                        commands.push(DrawCommand::Strokes { corner, strokes: strokes.clone() });
                    }
                }
                Content::None => {}
            }
            if interaction.natives.have(&node.native) {
                let radius = paint.rounding();
                painter.commands.extend(cut(DrawCommand::Rect {
                    rect: node.rect,
                    fill: Color::BLACK,
                    radius,
                    border: None,
                }));
                cuts = true;
            }
        }
        let holds = || layout.nodes.get(index + 1).is_some_and(|next| next.parent == Some(index) && !next.floating);
        let rounded = node.child_clip().filter(|_| paint.rounding() != Corners::ZERO && holds()).map(|cut| {
            let shape = Some((node.rect, paint.rounding()));
            let layered = Layered { area: Rect::ZERO, shape, opacity: 1.0, blend: Blend::Normal };
            painter.open_layer(clip.intersect(&cut), layered)
        });
        let outline = paint.outline.filter(|_| !within && !private).map(|outline| {
            let reach = outline.gap + outline.width;
            let rounding = paint.rounding();
            let around = |corner: f32| if corner > 0.0 { (corner + reach).max(0.0) } else { 0.0 };
            let corners = Corners {
                top_left: around(rounding.top_left),
                top_right: around(rounding.top_right),
                bottom_right: around(rounding.bottom_right),
                bottom_left: around(rounding.bottom_left),
            };
            let border = Border { width: outline.width, colors: Sides::all(outline.color) };
            (node.rect.inset(Insets::all(-reach)), corners, border)
        });
        open.push(Open { index, outline, transformed, faded, affected, rounded });
    }
    while let Some(last) = open.pop() {
        painter.close(&layout.nodes[last.index], last, interaction);
    }
    if painter.clipped.is_some() {
        painter.commands.push(DrawCommand::PopClip);
    }
    if cuts { cut_through(painter.commands) } else { painter.commands }
}

fn cut(shape: DrawCommand) -> [DrawCommand; 3] {
    let DrawCommand::Rect { rect, .. } = &shape else { unreachable!("only a rectangle is cut") };
    let layered = Layered { area: *rect, shape: None, opacity: 1.0, blend: Blend::Erase };
    [DrawCommand::PushLayer(Box::new(layered)), shape, DrawCommand::PopLayer]
}

fn is_cut(command: &DrawCommand) -> bool {
    matches!(command, DrawCommand::PushLayer(layered) if layered.blend == Blend::Erase)
}

/// What's cut in a layer is only cut out of that, so the same is cut first from what the layer is put down on, as much as
/// the layer covers it.
fn cut_through(commands: Vec<DrawCommand>) -> Vec<DrawCommand> {
    let mut open: Vec<usize> = Vec::new();
    let mut before: Vec<(usize, Vec<DrawCommand>)> = Vec::new();
    for (index, command) in commands.iter().enumerate() {
        if is_cut(command) {
            for (depth, outer) in open.iter().enumerate() {
                let DrawCommand::PushLayer(layered) = &commands[*outer] else { continue };
                let mut copy =
                    vec![DrawCommand::PushLayer(Box::new(Layered { blend: Blend::Erase, ..(**layered).clone() }))];
                let within = open[depth + 1..].iter().map(|within| &commands[*within]);
                let within: Vec<_> = within.filter(|within| !matches!(within, DrawCommand::PushEffect(_))).collect();
                copy.extend(within.iter().copied().cloned());
                copy.extend(commands.get(index + 1).cloned());
                copy.extend(within.iter().rev().filter_map(|within| closing(within)));
                copy.push(DrawCommand::PopLayer);
                before.push((*outer, copy));
            }
        }
        match command {
            DrawCommand::PopClip | DrawCommand::PopTransform | DrawCommand::PopEffect | DrawCommand::PopLayer => {
                open.pop();
            }
            command => open.extend(closing(command).map(|_| index)),
        }
    }
    if before.is_empty() {
        return commands;
    }
    before.sort_by_key(|(place, _)| *place);
    let mut before = before.into_iter().peekable();
    let mut whole = Vec::with_capacity(commands.len() * 2);
    for (index, command) in commands.into_iter().enumerate() {
        while let Some((_, copy)) = before.next_if(|(place, _)| *place == index) {
            whole.extend(copy);
        }
        whole.push(command);
    }
    whole
}

fn closing(command: &DrawCommand) -> Option<DrawCommand> {
    Some(match command {
        DrawCommand::PushClip(_) => DrawCommand::PopClip,
        DrawCommand::PushTransform { .. } => DrawCommand::PopTransform,
        DrawCommand::PushEffect(_) => DrawCommand::PopEffect,
        DrawCommand::PushLayer(_) => DrawCommand::PopLayer,
        _ => return None,
    })
}
