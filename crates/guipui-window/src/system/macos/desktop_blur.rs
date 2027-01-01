//! Has the system blur the desktop, in views of its own that are behind the one we draw in.

use std::collections::HashMap;

use block2::RcBlock;
use guipui::geometry::Rect;
use guipui::id::NodeId;
use guipui::paint::{BlurMaterial, Corners};
use guipui::ui::desktop::DesktopBlur;
use objc2::rc::Retained;
use objc2::runtime::Bool;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSBezierPath, NSColor, NSImage, NSImageResizingMode, NSView, NSVisualEffectBlendingMode, NSVisualEffectMaterial,
    NSVisualEffectState, NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_foundation::{NSEdgeInsets, NSPoint, NSRect, NSSize};
use winit::window::Window;

use crate::system::macos::view;

struct Blurred {
    /// Cuts off what's out of sight.
    holder: Retained<NSView>,
    effect: Retained<NSVisualEffectView>,
    shown: Option<DesktopBlur>,
}

#[derive(Default)]
pub struct DesktopBlurs {
    blurred: HashMap<NodeId, Blurred>,
}

fn kind(material: BlurMaterial) -> NSVisualEffectMaterial {
    match material {
        BlurMaterial::Popover => NSVisualEffectMaterial::Popover,
        BlurMaterial::Sidebar => NSVisualEffectMaterial::Sidebar,
        BlurMaterial::Dark => NSVisualEffectMaterial::HUDWindow,
        _ => NSVisualEffectMaterial::Menu,
    }
}

/// `rect` in a view that's `height` high and counts up from its bottom.
fn placed(rect: &Rect, height: f64) -> NSRect {
    let corner = NSPoint::new(rect.x.into(), height - f64::from(rect.y + rect.height));
    NSRect::new(corner, NSSize::new(rect.width.into(), rect.height.into()))
}

/// Solid where it's to be blurred. Only its middle is stretched, so it does for every size.
fn mask(corners: Corners) -> Retained<NSImage> {
    let Corners { top_left, top_right, bottom_right, bottom_left } = corners;
    let radii = [bottom_left, bottom_right, top_right, top_left].map(f64::from);
    let edge = radii.into_iter().fold(0.0, f64::max).ceil();
    let side = edge * 2.0 + 1.0;
    let drawn = RcBlock::new(move |_rect: NSRect| {
        let path = NSBezierPath::bezierPath();
        let turns = [(0.0, 0.0), (side, 0.0), (side, side), (0.0, side)];
        let points = turns.map(|(x, y)| NSPoint::new(x, y));
        path.moveToPoint(NSPoint::new(side / 2.0, 0.0));
        for (at, radius) in [(1, radii[1]), (2, radii[2]), (3, radii[3]), (0, radii[0])] {
            path.appendBezierPathWithArcFromPoint_toPoint_radius(points[at], points[(at + 1) % 4], radius);
        }
        path.closePath();
        NSColor::blackColor().set();
        path.fill();
        Bool::YES
    });
    let image = NSImage::imageWithSize_flipped_drawingHandler(NSSize::new(side, side), false, &drawn);
    image.setCapInsets(NSEdgeInsets { top: edge, left: edge, bottom: edge, right: edge });
    image.setResizingMode(NSImageResizingMode::Stretch);
    image
}

impl Blurred {
    fn new(main: MainThreadMarker) -> Blurred {
        let holder = NSView::new(main);
        holder.setClipsToBounds(true);
        let effect = NSVisualEffectView::init(NSVisualEffectView::alloc(main));
        effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        // It would turn grey whenever another application is in front.
        effect.setState(NSVisualEffectState::Active);
        holder.addSubview(&effect);
        Blurred { holder, effect, shown: None }
    }

    fn show(&mut self, blur: DesktopBlur, height: f64) {
        let before = self.shown.replace(blur);
        if before == Some(blur) {
            return;
        }
        if before.map(|before| before.material) != Some(blur.material) {
            self.effect.setMaterial(kind(blur.material));
        }
        if before.map(|before| before.corners) != Some(blur.corners) {
            self.effect.setMaskImage(Some(&mask(blur.corners)));
        }
        let seen = blur.seen;
        self.holder.setFrame(placed(&seen, height));
        let within = Rect { x: blur.rect.x - seen.x, y: blur.rect.y - seen.y, ..blur.rect };
        self.effect.setFrame(placed(&within, seen.height.into()));
        self.effect.setAlphaValue(blur.opacity.into());
    }
}

impl DesktopBlurs {
    pub fn is_empty(&self) -> bool {
        self.blurred.is_empty()
    }

    /// `above` is what's just over them, if that isn't what we draw in, and `zoom` how much larger than usual that is.
    pub fn show(&mut self, window: &dyn Window, blurs: &[DesktopBlur], above: Option<&NSView>, zoom: f32) {
        self.blurred.retain(|id, blurred| {
            let stays = blurs.iter().any(|blur| blur.id == *id);
            if !stays {
                blurred.holder.removeFromSuperview();
            }
            stays
        });
        if blurs.is_empty() {
            return;
        }
        let Some(ours) = view(window) else { return };
        // SAFETY: only looked at on the main thread, where windows are.
        let (Some(around), Some(main)) = (unsafe { ours.superview() }, MainThreadMarker::new()) else { return };
        let height = around.bounds().size.height;
        for blur in blurs {
            let blurred = self.blurred.entry(blur.id).or_insert_with(|| {
                let blurred = Blurred::new(main);
                around.addSubview_positioned_relativeTo(
                    &blurred.holder,
                    NSWindowOrderingMode::Below,
                    Some(above.unwrap_or(&ours)),
                );
                blurred
            });
            let [rect, seen] = [blur.rect, blur.seen].map(|rect| Rect {
                x: rect.x * zoom,
                y: rect.y * zoom,
                width: rect.width * zoom,
                height: rect.height * zoom,
            });
            blurred.show(DesktopBlur { rect, seen, corners: blur.corners.scaled(zoom), ..*blur }, height);
        }
    }
}
