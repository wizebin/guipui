use crate::geometry::Rect;
use crate::id::NodeId;
use crate::paint::display::{paint_of, transforms};
use crate::paint::{BlurMaterial, Corners};
use crate::ui::Ui;
use crate::ui::layout::marks::Mark;

/// Where the desktop behind the window is seen blurred, for a host to have the system do, from
/// [`Ui::desktop_blurs`](crate::ui::Ui::desktop_blurs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DesktopBlur {
    pub id: NodeId,
    pub material: BlurMaterial,
    /// As it's shown, in the window.
    pub rect: Rect,
    pub corners: Corners,
    /// The part of it that nothing it's in cuts off.
    pub seen: Rect,
    pub opacity: f32,
}

impl<M: Clone + 'static> Ui<M> {
    /// Those in sight now, in the order they're drawn.
    pub fn desktop_blurs(&mut self) -> Vec<DesktopBlur> {
        self.refresh();
        if !self.layout.has(Mark::Blurs) {
            return Vec::new();
        }
        self.with_interaction(|interaction| {
            let moved = transforms(&self.layout, interaction);
            let shown = |index: usize, rect: &Rect| match &moved {
                Some(moved) if !rect.is_empty() => moved.inside(index).bounds(rect),
                _ => Some(*rect),
            };
            let found = self.layout.marked(Mark::Blurs).filter(|(index, _)| self.layout.panel_of(*index).is_none());
            let found = found.filter_map(|(index, node)| {
                let material = node.paint.desktop_blur?;
                let (rect, seen) = (shown(index, &node.rect)?, shown(index, &node.visible_rect())?);
                let paint = paint_of(node, interaction);
                let scale = if node.rect.width > 0.0 { rect.width / node.rect.width } else { 1.0 };
                let round = paint.rounding();
                let most = rect.width.min(rect.height) / 2.0;
                let [top_left, top_right, bottom_right, bottom_left] =
                    [round.top_left, round.top_right, round.bottom_right, round.bottom_left]
                        .map(|radius| (radius * scale).min(most));
                let corners = Corners { top_left, top_right, bottom_right, bottom_left };
                let opacity = paint.opacity.clamp(0.0, 1.0);
                Some(DesktopBlur { id: node.id, material, rect, corners, seen, opacity })
            });
            found.filter(|blur| !blur.seen.is_empty() && blur.opacity > 0.0).collect()
        })
    }
}
