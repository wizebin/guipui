use guipui::access::Role;
use guipui::element::{Element, canvas as picture, column, painted, stack};
use guipui::event::{Key as Press, PointerButton, PointerPhase};
use guipui::geometry::{Insets, Point as UiPoint, Rect as UiRect};
use guipui::paint::canvas::{Painter, Path};
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::style::{Align, Length};
use guipui_widgets::theme::Theme;
use kurbo::{Affine, BezPath, PathEl, Point, Rect, Shape, Vec2};

use crate::app::pointer::{Gesture, grip_place, message};
use crate::app::{App, Msg, Tool};
use crate::render::Frame as Drawn;
use crate::shape::Kind;
use crate::xml::Key;

const MOST_OUTLINES: usize = 40;
const GRID: Color = Color::hex(0x5b_6b8c);
const PAGE: Color = Color::hex(0x8a_94a8);
const CLOSEST: f64 = 10.0;
const PINK: Color = Color::hex(0xf4_3f8e);

#[derive(Clone, PartialEq)]
struct Traces(Vec<Trace>);

#[derive(Clone, PartialEq)]
struct Trace {
    path: BezPath,
    color: Color,
    width: f32,
}

fn paint_traces(painter: &mut Painter, traces: &Traces) {
    let place = |point: Point| UiPoint::new(point.x as f32, point.y as f32);
    for trace in &traces.0 {
        let mut path = Path::new();
        for element in trace.path.elements() {
            match *element {
                PathEl::MoveTo(to) => path.move_to(place(to)),
                PathEl::LineTo(to) => path.line_to(place(to)),
                PathEl::QuadTo(control, to) => path.quad_to(place(control), place(to)),
                PathEl::CurveTo(first, second, to) => path.curve_to(place(first), place(second), place(to)),
                PathEl::ClosePath => path.close(),
            }
        }
        painter.stroke(&path, trace.width, trace.color);
    }
}

fn at(rect: UiRect) -> Element<Msg> {
    column()
        .absolute()
        .align_x(Align::Start)
        .align_y(Align::Start)
        .size(rect.width.max(0.0), rect.height.max(0.0))
        .margin(Insets { left: rect.x, top: rect.y, ..Insets::ZERO })
        .decorative()
}

fn placed(element: Element<Msg>, rect: UiRect) -> Element<Msg> {
    element
        .absolute()
        .align_x(Align::Start)
        .align_y(Align::Start)
        .size(rect.width, rect.height)
        .margin(Insets { left: rect.x, top: rect.y, ..Insets::ZERO })
        .decorative()
}

fn traced(app: &App, traces: Vec<Trace>) -> Option<Element<Msg>> {
    let bounds = traces.iter().map(|trace| trace.path.control_box()).reduce(|one, other| one.union(other))?;
    let whole = Rect::new(0.0, 0.0, f64::from(app.canvas.width), f64::from(app.canvas.height));
    let area = bounds.inflate(4.0, 4.0).intersect(whole);
    if area.is_zero_area() {
        return None;
    }
    let shift = Affine::translate(-area.origin().to_vec2());
    let traces = traces.into_iter().map(|trace| Trace { path: shift * trace.path, ..trace }).collect();
    let rect = UiRect::new(area.x0 as f32, area.y0 as f32, area.width() as f32, area.height() as f32);
    Some(placed(painted(Traces(traces), paint_traces), rect))
}

fn dot(center: UiPoint, side: f32, round: bool, fill: Color, edge: Color) -> Element<Msg> {
    let rect = UiRect::new(center.x - side / 2.0, center.y - side / 2.0, side, side);
    let radius = if round { side / 2.0 } else { 2.0 };
    let border = Border { width: 1.5, colors: Sides::all(edge) };
    at(rect).paint(Paint { background: Some(fill), border: Some(border), radius, ..Paint::default() })
}

fn pictures(app: &App, frame: &Drawn) -> Vec<Element<Msg>> {
    let slid = app.slid_since(frame);
    let layers = [(Some(&frame.below), Vec2::ZERO), (frame.moving.as_ref(), slid), (frame.above.as_ref(), Vec2::ZERO)];
    let shown = layers.into_iter().filter_map(|(layer, by)| Some((layer?, by)));
    shown.map(|(layer, by)| placed(picture(&layer.canvas), app.camera.rect(layer.region + by))).collect()
}

fn outlines_of(app: &App, key: Key, color: Color, width: f32) -> Vec<Trace> {
    let to_screen = app.camera.affine() * Affine::translate(app.sliding());
    let shapes = app.scene.within(key).iter().filter(|item| item.kind != Kind::Group && !item.hidden);
    let paths = shapes.take(MOST_OUTLINES).filter_map(|item| Some((to_screen * item.to_page) * &**item.path.as_ref()?));
    paths.map(|path| Trace { path, color, width }).collect()
}

fn selection(theme: &Theme, app: &App) -> Vec<Element<Msg>> {
    let mut over = Vec::new();
    let chosen = app.editor.selection();
    let accent = theme.accent;
    let few = chosen.len() <= MOST_OUTLINES;
    let mut traces: Vec<Trace> =
        chosen.iter().filter(|_| few).flat_map(|key| outlines_of(app, *key, accent.with_alpha(0.8), 1.0)).collect();
    let Some(mut frame) = app.selection_frame() else { return over };
    frame.to_page = Affine::translate(app.sliding()) * frame.to_page;
    let corners = frame.corners().map(|corner| app.camera.affine() * corner);
    let mut ring = BezPath::new();
    ring.move_to(corners[0]);
    corners[1..].iter().for_each(|corner| ring.line_to(*corner));
    ring.close_path();
    let [_, across, down, ..] = frame.to_page.as_coeffs();
    if across.abs() < 1e-9 && down.abs() < 1e-9 {
        let rect = app.camera.rect(ring_page(&ring, app));
        over.push(at(rect).border(1, accent));
    } else {
        traces.push(Trace { path: ring, color: accent, width: 1.0 });
    }
    over.extend(traced(app, traces));
    let still = matches!(app.gesture, None | Some(Gesture::Press { .. } | Gesture::Resize(_) | Gesture::Turn(_)));
    if still && app.tool == Tool::Select {
        over.push(dot(app.turn_place(&frame), 10.0, true, Color::WHITE, accent));
        let grips = app.resizers(&frame).into_iter();
        over.extend(
            grips.map(|grip| dot(app.camera.to_screen(grip_place(&frame, grip)), 9.0, false, Color::WHITE, accent)),
        );
    }
    over
}

fn ring_page(ring: &BezPath, app: &App) -> Rect {
    app.camera.affine().inverse().transform_rect_bbox(ring.bounding_box())
}

fn points(theme: &Theme, app: &App) -> Vec<Element<Msg>> {
    let Some(edited) = app.edited_points() else { return Vec::new() };
    let to_screen = app.camera.affine() * edited.to_page;
    let accent = theme.accent;
    let mut traces = vec![Trace { path: to_screen * edited.points.to_bez(), color: accent, width: 1.0 }];
    if let Some(segment) = app.nodes.segment {
        let chosen = BezPath::from_path_segments(edited.points.drawn(segment).into_iter());
        traces.push(Trace { path: to_screen * chosen, color: PINK, width: 2.5 });
    }
    let place = |point: Point| {
        let point = to_screen * point;
        UiPoint::new(point.x as f32, point.y as f32)
    };
    let handles = app.shown_handles(&edited.points);
    let mut dots = Vec::new();
    for (handle, end) in &handles {
        let anchor = edited.points.anchor_of(*handle);
        if let Some(from) = edited.points.segments.get(anchor).and_then(|segment| segment.end()) {
            let mut arm = BezPath::new();
            arm.move_to(to_screen * from);
            arm.line_to(to_screen * *end);
            traces.push(Trace { path: arm, color: accent.with_alpha(0.8), width: 1.0 });
        }
        dots.push(dot(place(*end), 7.0, true, accent, Color::WHITE));
    }
    dots.extend(
        App::bends(&edited.points).into_iter().map(|(_, bend)| dot(place(bend), 8.0, true, Color::WHITE, PINK)),
    );
    dots.extend(edited.points.anchors().into_iter().map(|(anchor, point)| {
        let fill = if app.nodes.chosen.contains(&anchor) { accent } else { Color::WHITE };
        let edge = if app.nodes.chosen.contains(&anchor) { Color::WHITE } else { accent };
        dot(place(point), 8.0, edited.points.is_smooth(anchor), fill, edge)
    }));
    traced(app, traces).into_iter().chain(dots).collect()
}

fn aiming(theme: &Theme, app: &App) -> Vec<Element<Msg>> {
    let Some(aimed) = app.aimed() else { return Vec::new() };
    let mut arm = BezPath::new();
    arm.move_to(app.camera.affine() * aimed.start);
    arm.line_to(app.camera.affine() * aimed.finish);
    let traces = vec![
        Trace { path: arm.clone(), color: Color::BLACK.with_alpha(0.5), width: 3.0 },
        Trace { path: arm, color: Color::WHITE, width: 1.5 },
    ];
    let ends = [(aimed.start, false), (aimed.finish, true)];
    let ends = ends.map(|(end, round)| dot(app.camera.to_screen(end), 12.0, round, theme.accent, Color::WHITE));
    traced(app, traces).into_iter().chain(ends).collect()
}

fn pen(theme: &Theme, app: &App) -> Vec<Element<Msg>> {
    let Some(pen) = &app.pen else { return Vec::new() };
    let to_screen = app.camera.affine();
    let mut traces = vec![Trace { path: to_screen * pen.to_bez(), color: theme.accent, width: 1.5 }];
    if let (Some(end), Some(pointer), None) =
        (pen.segments.last().and_then(|segment| segment.end()), app.pointer, &app.gesture)
    {
        let mut next = BezPath::new();
        next.move_to(to_screen * end);
        next.line_to((f64::from(pointer.x), f64::from(pointer.y)));
        traces.push(Trace { path: next, color: theme.accent.with_alpha(0.5), width: 1.0 });
    }
    let handles: Vec<_> =
        pen.anchors().into_iter().last().into_iter().flat_map(|(last, _)| pen.handles_at(last)).collect();
    let dots = pen
        .anchors()
        .into_iter()
        .map(|(_, point)| dot(app.camera.to_screen(point), 8.0, false, Color::WHITE, theme.accent));
    let ends = handles.iter().map(|(_, end)| dot(app.camera.to_screen(*end), 6.0, true, theme.accent, Color::WHITE));
    let over: Vec<_> = dots.chain(ends).collect();
    traced(app, traces).into_iter().chain(over).collect()
}

fn overlays(theme: &Theme, app: &App) -> Vec<Element<Msg>> {
    let mut over = Vec::new();
    if let Some(hover) = app.hover.filter(|hover| app.gesture.is_none() && !app.editor.selection().contains(hover)) {
        over.extend(traced(app, outlines_of(app, hover, theme.accent, 1.5)));
    }
    if let Some(bounds) = app.scope.and_then(|scope| app.scene.item(scope)?.bounds) {
        let rect = app.camera.rect(bounds.inflate(6.0 / app.camera.zoom, 6.0 / app.camera.zoom));
        over.push(at(rect).border(1, theme.muted.with_alpha(0.7)));
    }
    match app.tool {
        Tool::Nodes => over.extend(points(theme, app)),
        Tool::Gradient => {
            over.extend(selection(theme, app));
            over.extend(aiming(theme, app));
        }
        _ => over.extend(selection(theme, app)),
    }
    over.extend(pen(theme, app));
    for guide in &app.guides {
        let place = app.camera.to_screen(Point::new(guide.at, guide.at));
        let rect = match guide.upright {
            true => UiRect::new(place.x.round(), 0.0, 1.0, app.canvas.height),
            false => UiRect::new(0.0, place.y.round(), app.canvas.width, 1.0),
        };
        over.push(at(rect).background(PINK));
    }
    match &app.gesture {
        Some(Gesture::Marquee { from, to, .. } | Gesture::PointMarquee { from, to }) => {
            let rect = app.camera.rect(Rect::from_points(*from, *to));
            over.push(at(rect).background(theme.accent.with_alpha(0.12)).border(1, theme.accent));
        }
        Some(Gesture::Trail { points }) => {
            let mut trail = BezPath::new();
            points.iter().enumerate().for_each(|(index, point)| match index {
                0 => trail.move_to(app.camera.affine() * *point),
                _ => trail.line_to(app.camera.affine() * *point),
            });
            over.extend(traced(app, vec![Trace { path: trail, color: theme.accent, width: 2.0 }]));
        }
        _ => {}
    }
    over
}

fn grid(app: &App) -> Vec<Element<Msg>> {
    if !app.grid {
        return Vec::new();
    }
    let step = 10f64.powf((CLOSEST / app.camera.zoom).log10().ceil());
    let apart = step * app.camera.zoom;
    // The fine lines fade in as they spread, and by the time the next ones come they're as strong as any.
    let fine = 0.08 + 0.12 * (apart / CLOSEST).log10() as f32;
    let shown = app.showing();
    let snap = |place: f32| (place * app.density).round() / app.density;
    let lines = |from: f64, to: f64| {
        let numbers = (from / step).ceil() as i64..=(to / step).floor() as i64;
        numbers.map(move |number| (number as f64 * step, if number % 10 == 0 { 0.2 } else { fine }))
    };
    let upright = lines(shown.x0, shown.x1).map(|(at_x, strength)| {
        let place = snap(app.camera.to_screen(Point::new(at_x, 0.0)).x);
        (UiRect::new(place, 0.0, 1.0, app.canvas.height), strength)
    });
    let level = lines(shown.y0, shown.y1).map(|(at_y, strength)| {
        let place = snap(app.camera.to_screen(Point::new(0.0, at_y)).y);
        (UiRect::new(0.0, place, app.canvas.width, 1.0), strength)
    });
    upright.chain(level).map(|(rect, strength)| at(rect).background(GRID.with_alpha(strength))).collect()
}

fn description(app: &App) -> String {
    let count = app.scene.shapes().count();
    let shapes = if count == 1 { "1 shape".to_owned() } else { format!("{count} shapes") };
    let chosen = match app.editor.selection() {
        [] => "nothing selected".to_owned(),
        [only] => format!("{} selected", app.scene.item(*only).map_or("one", |item| &item.name)),
        several => format!("{} selected", several.len()),
    };
    format!("Drawing with {shapes}, {chosen}")
}

pub fn canvas(theme: &Theme, app: &App) -> Element<Msg> {
    let page = app.camera.rect(app.editor.drawing.document().page());
    let scene = stack()
        .size(Length::Fill(1.0), Length::Fill(1.0))
        .clip()
        .background(Color::WHITE)
        .children(grid(app))
        // Marks what other programs will show of the drawing.
        .child(at(page).border(1, PAGE))
        .children(app.frame.iter().flat_map(|frame| pictures(app, frame)))
        .children(overlays(theme, app));
    let focus = theme.focus;
    let clear = Border { width: 1.0, colors: Sides::all(focus.with_alpha(0.0)) };
    stack()
        .key("canvas")
        .expand(1)
        .height(Length::Fill(1.0))
        .role(Role::Image)
        .label(description(app))
        .cursor(app.cursor())
        .focusable(true)
        .on_pointer(message)
        .on_button(PointerButton::Middle, |event| {
            Msg::MiddleDrag((event.phase != PointerPhase::Up).then_some(event.position))
        })
        .on_key_change(|change| (change.key == Press::Space).then_some(Msg::SpaceHeld(change.down)))
        .on_move(|event| Msg::Hover(event.local))
        .on_hover(|over| (!over).then_some(Msg::Unhover))
        .on_scroll(|event| Msg::Wheel { delta: event.delta, at: event.local, modifiers: event.modifiers })
        .on_context(Msg::Context)
        .on_nav(|direction| Some(Msg::Nudge(direction, false)))
        .on_key(|key| match key {
            Press::Escape => Some(Msg::Escape),
            Press::Enter => Some(Msg::Enter),
            _ => None,
        })
        .child(scene)
        .child(
            column()
                .absolute()
                .size(Length::Parent(1.0), Length::Parent(1.0))
                .paint(Paint { border: Some(clear), ..Paint::default() })
                .decorative(),
        )
}
