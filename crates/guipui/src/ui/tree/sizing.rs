use crate::geometry::{Axis, Insets, Rect, Size};
use crate::style::{Align, Length, Style};

pub(super) fn content_inset(style: &Style, border: f32) -> Insets {
    let padding = style.padding;
    Insets {
        top: padding.top + border,
        right: padding.right + border,
        bottom: padding.bottom + border,
        left: padding.left + border,
    }
}

pub(super) fn resolve(length: Length, available: f32, screen: f32) -> Option<f32> {
    match length {
        Length::Px(pixels) => Some(pixels),
        Length::Screen(fraction) => Some(screen * fraction),
        Length::Parent(fraction) if available.is_finite() => Some(available * fraction),
        _ => None,
    }
}

pub(super) fn with_aspect(style: &Style, width: Option<f32>, height: Option<f32>) -> (Option<f32>, Option<f32>) {
    match (style.aspect, width, height) {
        (Some(ratio), Some(width), None) => (Some(width), Some(width / ratio)),
        (Some(ratio), None, Some(height)) => (Some(height * ratio), Some(height)),
        _ => (width, height),
    }
}

pub(super) fn tiles_across(across: f32, min: f32, gap: f32) -> usize {
    if across.is_finite() { (((across + gap) / (min + gap).max(1.0)).floor() as usize).max(1) } else { 1 }
}

/// How tall a row is thought to be until it's been seen.
pub(super) fn guessed(extent: f32) -> f32 {
    if extent.is_nan() { 1.0 } else { extent.clamp(1.0, 1.0e6) }
}

pub(super) fn list_length(count: usize, extent: f32, gap: f32) -> f64 {
    count as f64 * f64::from(extent) + count.saturating_sub(1) as f64 * f64::from(gap)
}

/// From the start of a row to the start of the next.
pub(super) fn pitch(extent: f32, gap: f32) -> f64 {
    f64::from(extent) + f64::from(gap)
}

pub(super) fn length_on(style: &Style, axis: Axis) -> Length {
    match axis {
        Axis::Horizontal => style.width,
        Axis::Vertical => style.height,
    }
}

pub(super) fn bounds_on(style: &Style, axis: Axis) -> (Option<Length>, Option<Length>) {
    match axis {
        Axis::Horizontal => (style.min_width, style.max_width),
        Axis::Vertical => (style.min_height, style.max_height),
    }
}

pub(super) fn clamp_on(style: &Style, axis: Axis, value: f32, parent: f32, screen: Size) -> f32 {
    let (min, max) = bounds_on(style, axis);
    let screen = axis.main(screen);
    let capped = max.and_then(|max| resolve(max, parent, screen)).map_or(value, |max| value.min(max));
    min.and_then(|min| resolve(min, parent, screen)).map_or(capped, |min| capped.max(min))
}

pub(super) fn align_on(style: &Style, axis: Axis) -> Option<Align> {
    match axis {
        Axis::Horizontal => style.align_x,
        Axis::Vertical => style.align_y,
    }
}

pub(super) fn margins_on(style: &Style, axis: Axis) -> (f32, f32) {
    match axis {
        Axis::Horizontal => (style.margin.left, style.margin.right),
        Axis::Vertical => (style.margin.top, style.margin.bottom),
    }
}

pub(super) fn margin_total(style: &Style, axis: Axis) -> f32 {
    let (before, after) = margins_on(style, axis);
    before + after
}

pub(super) fn snapped(rect: Rect, scale: f32) -> Rect {
    let edge = |along: f32| (along * scale).round() / scale;
    let (left, top) = (edge(rect.x), edge(rect.y));
    Rect::new(left, top, edge(rect.right()) - left, edge(rect.bottom()) - top)
}
