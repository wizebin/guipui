use crate::geometry::{Point, Rect};
use crate::id::NodeId;
use crate::paint::display::{
    Affected, DrawCommand, Interaction, Moved, display_list, pose_of, redacted_list, settled_paint, transforms,
};
use crate::paint::image::{Pixmap, Textures};
use crate::paint::projection::Projection;
use crate::paint::raster::rasterize;
use crate::paint::shader::Overlay;
use crate::profile;
use crate::profile::Phase;
use crate::text::fonts::Fonts;
use crate::text::line::parts;
use crate::ui::layout::Content;
use crate::ui::layout::marks::Mark;
use crate::ui::{Fade, Ui};
use std::iter::successors;
use std::ops::Range;

const SETTLES: f64 = 0.1;

impl<M: Clone + 'static> Ui<M> {
    /// What to draw now. Pictures made by `painted` are only places in it, for the renderer to have filled.
    pub fn display_list(&mut self) -> Vec<DrawCommand> {
        self.wishes.clear();
        self.grant_asked();
        self.refresh();
        self.show_caret();
        self.ease_paints();
        self.follow_poses();
        self.undrawn = false;
        self.tree.components.states.take_moved();
        self.tree.components.states.settle();
        self.seen.values_mut().for_each(|seen| seen.settled = true);
        let timing = profile::time(Phase::List, "display list");
        let mut commands = self.with_interaction(|interaction| display_list(&self.layout, interaction));
        commands.extend(self.lifted_marks());
        commands.extend(self.touch_marks());
        commands.extend(self.hint());
        commands.extend(self.inspection());
        drop(timing);
        commands.extend(self.drawn_panel());
        if let Some(overlay) = self.shown_overlay() {
            let whole = Rect::new(0.0, 0.0, self.size.width, self.size.height);
            let affected = Affected::new(whole, &overlay.effect, self.now as f32, self.pointer_at);
            commands.insert(0, DrawCommand::PushEffect(Box::new(affected)));
            commands.push(DrawCommand::PopEffect);
        }
        commands
    }

    /// Letters in something that moves are drawn at steps of a size, and for just where they are once it has been still.
    fn follow_poses(&mut self) {
        let now = self.now;
        let poses = self.with_interaction(|interaction| {
            let posed = self.layout.marked(Mark::Moves).filter_map(|(_, node)| {
                let shown = pose_of(node, interaction)?.transform.projection(&node.rect);
                let since = match self.poses.get(&node.id) {
                    Some((before, since)) => {
                        if *before == shown {
                            *since
                        } else {
                            now
                        }
                    }
                    None => f64::NEG_INFINITY,
                };
                Some((node.id, (shown, since)))
            });
            posed.collect()
        });
        self.poses = poses;
    }

    /// One more frame once the wait is over, unless it came to rest at its own size and on whole pixels, which is sharp already.
    pub(super) fn settling(&self) -> bool {
        let whole = |along: f32| (along * self.scale()).fract() == 0.0;
        let differs = |shown: &Projection| {
            shown.upright().is_some_and(|(larger, at)| larger != 1.0 || !whole(at.x) || !whole(at.y))
        };
        self.poses.values().any(|(shown, since)| differs(shown) && self.now - since < SETTLES + 0.05)
    }

    pub(super) fn follows_pointer(&self) -> bool {
        self.shades && (self.overlay.is_some() || self.layout.has(Mark::Shades))
    }

    /// A shader over everything the window shows.
    pub fn set_overlay(&mut self, overlay: Option<Overlay>) {
        self.overlay = overlay;
        self.undrawn = true;
    }

    pub fn set_shades(&mut self, shades: bool) {
        self.shades = shades;
    }

    pub(super) fn shown_overlay(&self) -> Option<&Overlay> {
        self.overlay.as_ref().filter(|overlay| self.shades && overlay.effect.shader.problem().is_none())
    }

    pub(super) fn ease_paints(&mut self) {
        let now = self.now;
        let (focused, hovered, pressed) = (self.shown_focus(), self.hover, self.pressed());
        for (_, node) in self.layout.marked(Mark::Eases) {
            let Some(seconds) = node.transition else { continue };
            let to = settled_paint(node, focused, hovered, pressed);
            match self.fades.get_mut(&node.id) {
                Some(fade) if fade.to != to || fade.seconds != seconds => {
                    *fade = Fade { from: fade.at(now), to, started: now, seconds };
                }
                Some(_) => {}
                None => {
                    self.fades.insert(node.id, Fade { from: to, to, started: now, seconds });
                }
            }
        }
        let layout = &self.layout;
        self.fades.retain(|id, _| layout.get(*id).is_some_and(|node| node.transition.is_some()));
    }

    pub(super) fn with_interaction<Output>(&self, read: impl FnOnce(&Interaction) -> Output) -> Output {
        let seen = &self.seen;
        let now = self.now;
        let age = |id: NodeId| seen.get(&id).map_or(0.0, |seen| (now - seen.first) as f32);
        read(&Interaction {
            less_motion: self.preferences.less_motion,
            scale: self.scale(),
            focused: self.shown_focus(),
            hovered: self.hover,
            lifted: self.away(),
            pressed: self.pressed(),
            age: &age,
            time: now as f32,
            easing: &|id| self.fades.get(&id).map(|fade| fade.at(now)),
            marked: &|index| self.marking(index),
            under: &|index| self.under_text(index),
            wide: &|index| self.wide(index),
            parts: &|id| self.text_parts(id),
            editing: self.all_editing(),
            scrollbars: self.scrollbars,
            bar: &|id, axis| self.bar((id, axis)),
            pointer: self.pointer_at,
            pressed_at: self.pressed_at,
            still: &|id| self.poses.get(&id).is_none_or(|(_, since)| now - since >= SETTLES),
            natives: &self.tree.natives,
        })
    }

    fn text_parts(&self, id: NodeId) -> Vec<(Range<usize>, Rect)> {
        let found = self.layout.get(id).and_then(|node| Some((node, node.part_motion.as_ref()?)));
        let Some((node, moved)) = found else { return Vec::new() };
        let Content::Text(content) = &node.content else { return Vec::new() };
        let room = node.content_rect();
        let lines = self.measure.lines(content, room.width);
        let parts = parts(&content.text, &lines, moved.each).into_iter();
        parts.map(|(part, rect)| (part, rect.translate(Point::new(room.x, room.y)))).collect()
    }

    /// A picture of the whole interface, drawn on the CPU.
    pub fn render(&mut self, scale: f32, fonts: &Fonts, textures: &Textures) -> Pixmap {
        let commands = self.display_list();
        rasterize(&commands, self.size, scale, fonts, textures)
    }

    pub fn picture(&mut self, scale: f32, redact: bool) -> Option<Pixmap> {
        self.refresh();
        let fonts = self.measure.fonts()?;
        let list = if redact { redacted_list } else { display_list };
        let mut commands = self.with_interaction(|interaction| list(&self.layout, interaction));
        let hinted = self.hinted.map(|(id, _)| id);
        let tells = redact
            && self
                .chain(hinted)
                .into_iter()
                .filter_map(|id| self.layout.get(id))
                .any(|node| node.semantics.as_ref().is_some_and(|semantics| semantics.private));
        if !tells {
            commands.extend(self.hint());
        }
        Some(rasterize(&commands, self.size, scale, fonts, &Textures::new()))
    }

    /// How many of the screen's pixels there are to each unit, which is 1 until a window has said.
    pub fn scale(&self) -> f32 {
        self.pixel_snap.unwrap_or(1.0)
    }

    pub fn pixel_snap(&self) -> Option<f32> {
        self.pixel_snap
    }

    /// Puts every edge on a whole pixel of a screen at this scale, so thin lines stay sharp.
    pub fn set_pixel_snap(&mut self, scale: Option<f32>) {
        if self.pixel_snap != scale {
            self.pixel_snap = scale;
            self.tree.invalidate();
        }
    }

    /// The part of a node that isn't cut away, where it shows.
    fn shown_part(&self, moved: Option<&Moved<M>>, index: usize) -> Rect {
        let nodes = &self.layout.nodes;
        let Some(moved) = moved else { return nodes[index].visible_rect() };
        let above = |index: usize| nodes[index].drawn_in();
        let placed = |index: Option<usize>, part: Rect| {
            index.map_or(Some(part), |index| moved[index].bounds(&part)).unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0))
        };
        let mut part = placed(Some(index), nodes[index].rect.intersect(&nodes[index].own_clip()));
        for turned in successors(Some(index), |index| above(*index)).filter(|index| nodes[*index].moves()) {
            part = part.intersect(&placed(above(turned), nodes[turned].within));
        }
        part
    }

    pub(crate) fn is_shown(&self, index: usize) -> bool {
        let moved = self.with_interaction(|interaction| transforms(&self.layout, interaction));
        !self.shown_part(moved.as_ref(), index).is_empty()
    }

    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn all_shown(&mut self) -> Vec<usize> {
        self.refresh();
        let moved = self.with_interaction(|interaction| transforms(&self.layout, interaction));
        let all = 0..self.layout.nodes.len();
        all.filter(|index| !self.shown_part(moved.as_ref(), *index).is_empty()).collect()
    }
}
