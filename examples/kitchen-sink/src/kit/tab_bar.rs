use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use guipui::access::Role;
use guipui::animation::{Animated, Feel};
use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, painted, row, stack};
use guipui::geometry::{Insets, Point};
use guipui::paint::canvas::{Painter, Path};
use guipui::paint::{Border, Color, Paint, Sides, Transform};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_macros::component;

use guipui_widgets::icons::{Icon, icon};

use crate::kit::arc::arc;

pub const TAB_BAR_HEIGHT: f32 = LIFT + BAR;
const BAR: f32 = 92.0;
const LIFT: f32 = 18.0;
const CIRCLE: f32 = 28.0;
const NOTCH: f32 = 37.0;
const SHOULDER: f32 = 32.0;
const SUNK: f32 = 14.0;
const RESTING: f32 = 38.0;
const ICON: f32 = 24.0;
const RING: f32 = 46.0;
const HOME: Color = Color::hex(0xec_ecee);

fn top_edge(middle: f32, width: f32) -> Vec<Point> {
    let reach = NOTCH + SHOULDER;
    let across = (reach * reach - (SHOULDER - SUNK).powi(2)).sqrt();
    let turn = (SUNK - SHOULDER).atan2(across) / std::f32::consts::TAU;
    let mut edge = vec![Point::ZERO];
    edge.extend(arc(Point::new(middle - across, SHOULDER), SHOULDER, -0.25, turn));
    edge.extend(arc(Point::new(middle, SUNK), NOTCH, 0.5 + turn, -turn));
    edge.extend(arc(Point::new(middle + across, SHOULDER), SHOULDER, 0.5 - turn, 0.75));
    edge.push(Point::new(width, 0.0));
    edge
}

fn paint_bar(painter: &mut Painter, face: &Color) {
    let size = painter.size();
    let mut outline = top_edge(size.width * 0.5, size.width);
    outline.extend([Point::new(size.width, size.height), Point::new(0.0, size.height)]);
    painter.fill(&Path::polygon(&outline), *face);
}

fn shifted(translate: Point, opacity: f32) -> Transform {
    Transform { translate, opacity, ..Transform::default() }
}

fn ring_round<M: Clone>(shown: &Arc<AtomicBool>, color: Color) -> Element<M> {
    let shown = shown.clone();
    let border = Border { width: 2.0, colors: Sides::all(color) };
    stack()
        .absolute()
        .size(RING, RING)
        .margin(Insets::all((ICON - RING) * 0.5))
        .paint(Paint { border: Some(border), radius: RING * 0.5, ..Paint::default() })
        .motion(move |_| shifted(Point::ZERO, if shown.load(Ordering::Relaxed) { 1.0 } else { 0.0 }).settled())
}

fn tab<M: Clone + Send + Sync + 'static>(key: String, shape: Icon, inks: (Color, Color), lift: Animated) -> Element<M> {
    let (ink, faint) = inks;
    let layer = |color: Color| icon(shape, ICON, color).absolute();
    let focused = Arc::new(AtomicBool::new(false));
    let ring = ring_round(&focused, ink);
    let picture = stack()
        .size(ICON, ICON)
        .motion(lift.motion(|raised| shifted(Point::new(0.0, (SUNK - RESTING) * raised), 1.0)))
        .child(layer(faint).motion(lift.motion(|raised| shifted(Point::ZERO, 1.0 - raised.clamp(0.0, 1.0)))))
        .child(layer(ink).motion(lift.motion(|raised| shifted(Point::ZERO, raised.clamp(0.0, 1.0)))))
        .child(ring);
    row()
        .key(key)
        .expand(1)
        .height(Length::Fill(1.0))
        .padding(Insets { top: LIFT + RESTING - ICON * 0.5, ..Insets::ZERO })
        .align(Align::Start)
        .justify(Justify::Center)
        .motion(move |input| {
            focused.store(input.focused, Ordering::Relaxed);
            Transform::default().settled()
        })
        .cursor(Cursor::Pointer)
        .child(picture)
}

#[component]
pub fn tab_bar<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    tabs: Vec<(Icon, Arc<str>)>,
    selected: usize,
    #[prop(default = 360.0)] width: f32,
    #[prop(default = Color::WHITE)] face: Color,
    #[prop(default = Color::hex(0x14_1416))] ink: Color,
    #[prop(default = Color::hex(0xc3_c3c8))] faint: Color,
    #[prop(default = Callback::Nothing)] on_select: Callback<usize, M>,
) -> Element<M> {
    let pitch = width / tabs.len().max(1) as f32;
    let slide = cx.animated("slide", selected as f32);
    slide.aim(selected as f32, Feel::BOUNCY);
    let raised = |place: usize| if place == selected { 1.0 } else { 0.0 };
    let lifts = cx.animated_many("lifts", tabs.len(), raised);
    for (place, lift) in lifts.iter().enumerate() {
        lift.aim(raised(place), Feel::BOUNCY);
    }
    let along = move |place: f32| shifted(Point::new(pitch * (place + 0.5), 0.0), 1.0);
    let bar = painted(face, paint_bar)
        .key(format!("{name}-bar"))
        .absolute()
        .size(width * 2.0, BAR)
        .margin(Insets { left: -width, ..Insets::ZERO })
        .decorative()
        .motion(slide.motion(along));
    let circle = column()
        .key(format!("{name}-circle"))
        .absolute()
        .size(CIRCLE * 2.0, CIRCLE * 2.0)
        .margin(Insets { left: -CIRCLE, top: LIFT + SUNK - CIRCLE, ..Insets::ZERO })
        .radius(CIRCLE)
        .background(face)
        .motion(slide.motion(along));
    let buttons = tabs.into_iter().zip(lifts).enumerate().map(|(place, ((shape, label), lift))| {
        tab(format!("{name}-{place}"), shape, (ink, faint), lift)
            .on_press(on_select.call(place))
            .role(Role::Tab)
            .label(label.to_string())
            .selected(place == selected)
    });
    let home = row()
        .absolute()
        .size(width * 0.38, 5)
        .radius(2.5)
        .align_x(Align::Center)
        .align_y(Align::End)
        .margin(Insets { bottom: 9.0, ..Insets::ZERO })
        .background(HOME);
    stack()
        .key(name)
        .size(width, TAB_BAR_HEIGHT)
        .child(
            stack()
                .absolute()
                .size(width, BAR)
                .margin(Insets { top: LIFT, ..Insets::ZERO })
                .clip()
                .child(bar)
                .child(home),
        )
        .child(circle)
        .child(row().size(width, TAB_BAR_HEIGHT).role(Role::TabList).children(buttons))
}

#[cfg(test)]
mod tests {
    use super::{NOTCH, SUNK, top_edge};

    #[test]
    fn the_top_edge_is_smooth_and_as_deep_as_the_notch() {
        let edge = top_edge(200.0, 400.0);
        let deepest = edge.iter().map(|point| point.y).fold(0.0, f32::max);
        assert!((deepest - (SUNK + NOTCH)).abs() < 0.5);
        let heading = |pair: &[guipui::geometry::Point]| (pair[1].y - pair[0].y).atan2(pair[1].x - pair[0].x);
        let headings: Vec<f32> =
            edge.windows(2).filter(|pair| (pair[1] - pair[0]).length() > 0.01).map(heading).collect();
        for turn in headings.windows(2) {
            assert!((turn[1] - turn[0]).abs() < 0.3, "no corner anywhere along it: {turn:?}");
        }
        let mirrored = edge
            .iter()
            .rev()
            .zip(&edge)
            .all(|(right, left)| (400.0 - right.x - left.x).abs() < 0.1 && (right.y - left.y).abs() < 0.1);
        assert!(mirrored);
    }
}
