use crate::geometry::{Point, Rect};
use crate::id::NodeId;
use crate::paint::bent::Way;
use crate::paint::display::{
    Affected, DrawCommand, Interaction, display_list, panel_list, pose_of, redacted_list, settled_paint,
};
use crate::paint::image::{Pixmap, Textures};
use crate::paint::panel::Panel;
use crate::paint::projection::Projection;
use crate::paint::raster::rasterize;
use crate::paint::shader::Overlay;
use crate::profile;
use crate::profile::Phase;
use crate::text::fonts::Fonts;
use crate::text::line::parts;
use crate::ui::layout::marks::Mark;
use crate::ui::layout::{Content, Node};
use crate::ui::{Fade, Ui};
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
        commands.extend(self.drawn_over(None));
        self.show_panels();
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

    /// What the interface itself puts over the window or a panel.
    fn drawn_over(&self, panel: Option<usize>) -> Vec<DrawCommand> {
        [self.lifted_marks(panel), self.touch_marks(panel), self.hint(panel), self.inspection(panel)].concat()
    }

    fn show_panels(&mut self) {
        let mut shown: Vec<Panel> = Vec::new();
        for (index, node) in self.layout.marked(Mark::Panel) {
            let Some(on) = node.panel.as_ref().map(|mounted| &mounted.on) else { continue };
            if shown.contains(on) {
                log::warn!("a `Panel` shows only the first `panel` that's given it, and not {:?} too", node.key);
                continue;
            }
            let mut commands = self.with_interaction(|interaction| {
                panel_list(
                    &self.layout,
                    &Interaction { scale: on.scale(), editing: interaction.editing.clone(), ..*interaction },
                    index,
                )
            });
            commands.extend(self.drawn_over(Some(index)));
            on.show(commands, self.measure.fonts(), self.measured, self.panels.by);
            shown.push(on.clone());
        }
        self.panels.become_these(shown);
    }

    /// What has something on it, for a host that has to find the pictures in there. Ask after `display_list`.
    pub fn panels(&self) -> &[Panel] {
        self.panels.all()
    }

    pub(super) fn panels_now(&self) -> Vec<(usize, Way, bool)> {
        if !self.layout.has(Mark::Panel) {
            return Vec::new();
        }
        let reached = |panel: usize| self.layout.nodes[panel].panel.as_ref().is_some_and(|mounted| mounted.reached);
        let places = self.moved().map(|moved| moved.ways_of_panels()).unwrap_or_default();
        places.into_iter().map(|(panel, place)| (panel, place, reached(panel))).collect()
    }

    /// Whether what shows a panel has moved it since the pointer was last looked for there.
    pub(super) fn panels_moved(&self) -> bool {
        let any = self.layout.has(Mark::Panel) || !self.panel_places.is_empty();
        any && !self.is_pressing() && self.panels_now() != self.panel_places
    }

    fn is_pressing(&self) -> bool {
        !self.presses.is_empty() || self.lifted.is_some()
    }

    /// A panel can go by under a pointer that stays where it is.
    pub(super) fn follow_panels(&mut self) {
        if !self.panels_moved() {
            return;
        }
        self.panel_places = self.panels_now();
        if let Some(at) = self.pointer_at.filter(|_| !self.by_finger) {
            self.hover = self.hit(at, Node::claims_pointer).map(|index| self.layout.nodes[index].id);
        }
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
            commands.extend(self.hint(None));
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

    pub(crate) fn is_shown(&self, index: usize) -> bool {
        !self.shown_inside(index).is_empty()
    }

    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn all_shown(&mut self) -> Vec<usize> {
        self.refresh();
        (0..self.layout.nodes.len()).filter(|index| !self.shown_inside(*index).is_empty()).collect()
    }
}
