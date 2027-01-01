//! What's drawn apart and put down as one.

use crate::geometry::{Point, Rect};
use crate::paint::Corners;
use crate::paint::display::DrawCommand;
use crate::paint::projection::Projection;
use crate::ui::layout::EVERYWHERE;

/// How far letters go past the box they're measured in, as a part of their size.
pub(crate) const LETTER_OVERHANG: f32 = 0.25;
const CORNER_SLACK: f32 = 0.05;

pub(crate) fn grown(rect: &Rect, by: f32) -> Rect {
    Rect::new(rect.x - by, rect.y - by, rect.width + by * 2.0, rect.height + by * 2.0)
}

fn each_drawn(commands: &[DrawCommand], mut see: impl FnMut(Rect, &DrawCommand)) {
    let mut around = vec![(Projection::IDENTITY, EVERYWHERE)];
    for command in commands {
        let (transform, clip) = around.last().copied().unwrap_or((Projection::IDENTITY, EVERYWHERE));
        let shown = |rect: &Rect| transform.bounds(rect).unwrap_or(EVERYWHERE).intersect(&clip);
        let drawn = match command {
            DrawCommand::Rect { rect, .. }
            | DrawCommand::Gradient { rect, .. }
            | DrawCommand::Image { rect, .. }
            | DrawCommand::Backdrop { rect, .. } => *rect,
            DrawCommand::Text { rect, content, .. } => grown(rect, content.size * LETTER_OVERHANG),
            DrawCommand::Shadow { rect, blur, .. } => grown(rect, *blur),
            DrawCommand::Strokes { corner, strokes } => match strokes.bounds() {
                Some(bounds) => bounds.translate(*corner),
                None => continue,
            },
            DrawCommand::PushClip(rect) => {
                around.push((transform, shown(rect)));
                continue;
            }
            DrawCommand::PushTransform { transform: inner, .. } => {
                around.push((inner.then(transform), clip));
                continue;
            }
            DrawCommand::PushEffect(affected) => {
                see(shown(&grown(&affected.rect, affected.effect.reach)), command);
                around.push((transform, clip));
                continue;
            }
            DrawCommand::PushLayer(_) => {
                around.push((transform, clip));
                continue;
            }
            DrawCommand::PopClip | DrawCommand::PopTransform | DrawCommand::PopEffect | DrawCommand::PopLayer => {
                around.pop();
                continue;
            }
        };
        let drawn = shown(&drawn);
        if !drawn.is_empty() {
            see(drawn, command);
        }
    }
}

/// What holds everything drawn, and how many things there are.
pub(crate) fn extent(commands: &[DrawCommand]) -> (Rect, usize) {
    let (mut all, mut count) = (None::<Rect>, 0);
    each_drawn(commands, |rect, _| {
        all = Some(all.map_or(rect, |all| all.around(&rect)));
        count += 1;
    });
    (all.unwrap_or(Rect::ZERO), count)
}

pub(crate) fn reaches_corner(commands: &[DrawCommand], shape: &Rect, corners: &Corners) -> bool {
    let most = shape.width.min(shape.height) * 0.5;
    let tips = [
        (Point::new(shape.x, shape.y), Point::new(1.0, 1.0), corners.top_left),
        (Point::new(shape.right(), shape.y), Point::new(-1.0, 1.0), corners.top_right),
        (Point::new(shape.right(), shape.bottom()), Point::new(-1.0, -1.0), corners.bottom_right),
        (Point::new(shape.x, shape.bottom()), Point::new(1.0, -1.0), corners.bottom_left),
    ];
    let mut reaches = false;
    each_drawn(commands, |rect, command| {
        let own = match command {
            DrawCommand::Rect { rect, radius, .. }
            | DrawCommand::Gradient { rect, radius, .. }
            | DrawCommand::Image { rect, radius, .. }
            | DrawCommand::Backdrop { rect, radius, .. } => Some((rect, radius)),
            _ => None,
        };
        if own.is_some_and(|(own, radius)| own == shape && radius == corners) {
            return;
        }
        reaches |= tips.iter().any(|(tip, inward, radius)| {
            let radius = radius.min(most);
            let near = Point::new(tip.x.clamp(rect.x, rect.right()), tip.y.clamp(rect.y, rect.bottom()));
            let (across, down) = ((near.x - tip.x) * inward.x, (near.y - tip.y) * inward.y);
            across < radius && down < radius && (radius - across).hypot(radius - down) > radius + CORNER_SLACK
        });
    });
    reaches
}

/// The same with no layers or effects, for something that can't draw them. Each thing fades by itself, corners are cut
/// square, nothing behind is blurred, and everything is put over what's under it in the usual way.
pub fn flattened(commands: &[DrawCommand]) -> Vec<DrawCommand> {
    let mut flat = Vec::with_capacity(commands.len());
    for command in commands {
        flat.push(match command {
            DrawCommand::PushLayer(layered) => {
                DrawCommand::PushTransform { transform: Projection::IDENTITY, opacity: layered.opacity, still: true }
            }
            DrawCommand::PopLayer => DrawCommand::PopTransform,
            DrawCommand::PushEffect(_) | DrawCommand::PopEffect | DrawCommand::Backdrop { .. } => continue,
            command => command.clone(),
        });
    }
    flat
}
