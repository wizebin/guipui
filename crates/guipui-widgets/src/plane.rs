//! Things placed on a surface that's moved about and zoomed, such as a map, a board or a graph.

use std::sync::{Arc, Mutex, PoisonError};

use guipui::access::Role;
use guipui::component::{Action, Callback, Cx, Function, IntoAction, component};
use guipui::element::{Element, column, painted, stack};
use guipui::event::{Direction, Key, Pinch, PointerEvent, PointerPhase, ScrollEvent, Shortcut};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::canvas::Painter;
use guipui::paint::{Color, Transform};
use guipui::platform::Cursor;
use guipui::style::Align;

use crate::theme::{Theme, theme};

/// Around everything when it's all shown.
const MARGIN: f32 = 40.0;
const SMALLEST: f32 = 1.0e-4;
/// How far an arrow goes, and how much a key zooms.
const STEP: f32 = 60.0;
const CLOSER: f32 = 1.25;
/// How far a wheel turns to zoom by about 2.7 times.
const TURN: f32 = 400.0;
/// How far past the edges things are made already.
const SPARE: f32 = 60.0;
const DOTS: f32 = 24.0;
const MAP: Size = Size::new(180.0, 120.0);
/// A smaller plane has no room for a map of it.
const MAP_NEEDS: Size = Size::new(480.0, 340.0);

/// Which part of a plane is shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    /// Where the plane's own zero is, from the corner of the element.
    pub corner: Point,
    /// How many times larger things are shown.
    pub zoom: f32,
}

impl Default for View {
    fn default() -> View {
        View { corner: Point::ZERO, zoom: 1.0 }
    }
}

/// Zooming is within these, and never all the way to nothing, from which there's no way back.
fn limited(zoom: f32, (least, most): (f32, f32)) -> f32 {
    let least = least.max(SMALLEST);
    if zoom.is_nan() { least } else { zoom.clamp(least, most.max(least)) }
}

impl View {
    /// From a place on the plane to one on the element.
    pub fn shown(&self, at: Point) -> Point {
        Point::new(self.corner.x + at.x * self.zoom, self.corner.y + at.y * self.zoom)
    }

    /// From a place on the element, such as an event's `local`, to one on the plane.
    pub fn place(&self, at: Point) -> Point {
        Point::new((at.x - self.corner.x) / self.zoom, (at.y - self.corner.y) / self.zoom)
    }

    /// The part of the plane that's in view.
    pub fn seen(&self, size: Size) -> Rect {
        let corner = self.place(Point::ZERO);
        Rect::new(corner.x, corner.y, size.width / self.zoom, size.height / self.zoom)
    }

    pub fn moved(self, by: Point) -> View {
        View { corner: self.corner + by, ..self }
    }

    /// Closer by a factor, within limits, with what's at `still` on the element staying there.
    pub fn zoomed(self, by: f32, still: Point, limits: (f32, f32)) -> View {
        let zoom = limited(self.zoom * by, limits);
        let place = self.place(still);
        View { corner: Point::new(still.x - place.x * zoom, still.y - place.y * zoom), zoom }
    }

    /// The same zoom, with this place in the middle.
    pub fn centred(self, place: Point, size: Size) -> View {
        let half = Point::new(size.width * 0.5, size.height * 0.5);
        View { corner: Point::new(half.x - place.x * self.zoom, half.y - place.y * self.zoom), ..self }
    }

    /// All of an area with a little room around it, though never larger than it is.
    pub fn fitting(area: Rect, size: Size, limits: (f32, f32)) -> View {
        let part = |room: f32, length: f32| (room - MARGIN * 2.0).max(room * 0.5) / length.max(1.0);
        let zoom = part(size.width, area.width).min(part(size.height, area.height));
        View { corner: Point::ZERO, zoom: limited(zoom.min(1.0), limits) }.centred(area.center(), size)
    }
}

/// Begin with `PlaneProps::new`, and change what should be different.
pub struct PlaneProps<M> {
    pub name: Arc<str>,
    /// Where each thing is on the plane, and how large. Those further on are over those before.
    pub areas: Arc<[Rect]>,
    /// Makes one, which is asked only of those near the view. It's laid out at its size on the plane, however large it's
    /// shown.
    pub item: Function<usize, Element<M>>,
    /// What each is known by, so that it keeps what it remembers as others come before it. It's its place otherwise.
    pub item_key: Option<Function<usize, Arc<str>>>,
    /// What goes under them, such as `strokes` between them, placed as they are and given the part that's in view.
    pub under: Option<Function<Rect, Element<M>>>,
    /// The same over them, such as a frame dragged around some.
    pub over: Option<Function<Rect, Element<M>>>,
    /// What's shown, if the application says so. Otherwise the plane remembers it.
    pub view: Option<View>,
    /// What a plane that remembers it shows until it's moved, which is everything if this doesn't say.
    pub starts_at: Option<View>,
    /// Told as it's moved or zoomed.
    pub on_view: Callback<View, M>,
    /// The least and the most it can be zoomed.
    pub zooms: (f32, f32),
    /// Whether dragging where nothing is moves it. An `on_pointer` on the plane takes the place of this.
    pub drags: bool,
    /// Whether a wheel zooms. It moves the plane otherwise, as two fingers on a trackpad always do, and zooms with Control or
    /// Cmd. An `on_scroll` on the plane hears it first, and leaves it to this by returning `None`.
    pub wheel_zooms: bool,
    /// Draws dots on it that move with it, so that it's seen to move where it's empty.
    pub dots: bool,
    /// Shows a small map of it all in a corner, where there's room.
    pub overview: bool,
    /// The color of each thing on that map, as for those that are selected.
    pub overview_color: Option<Function<usize, Color>>,
}

impl<M> PlaneProps<M> {
    pub fn new(name: impl Into<Arc<str>>, areas: Arc<[Rect]>, item: Function<usize, Element<M>>) -> PlaneProps<M> {
        PlaneProps {
            name: name.into(),
            areas,
            item,
            item_key: None,
            under: None,
            over: None,
            view: None,
            starts_at: None,
            on_view: Callback::Nothing,
            zooms: (0.05, 4.0),
            drags: true,
            wheel_zooms: false,
            dots: true,
            overview: false,
            overview_color: None,
        }
    }
}

impl<M> Clone for PlaneProps<M> {
    fn clone(&self) -> PlaneProps<M> {
        PlaneProps {
            name: self.name.clone(),
            areas: self.areas.clone(),
            item: self.item.clone(),
            item_key: self.item_key.clone(),
            under: self.under.clone(),
            over: self.over.clone(),
            on_view: self.on_view.clone(),
            overview_color: self.overview_color.clone(),
            ..*self
        }
    }
}

impl<M> PartialEq for PlaneProps<M> {
    fn eq(&self, other: &PlaneProps<M>) -> bool {
        self.name == other.name
            && (Arc::ptr_eq(&self.areas, &other.areas) || self.areas == other.areas)
            && self.item == other.item
            && self.item_key == other.item_key
            && self.under == other.under
            && self.over == other.over
            && self.view == other.view
            && self.starts_at == other.starts_at
            && self.on_view == other.on_view
            && self.zooms == other.zooms
            && self.drags == other.drags
            && self.wheel_zooms == other.wheel_zooms
            && self.dots == other.dots
            && self.overview == other.overview
            && self.overview_color == other.overview_color
    }
}

/// Where the view has got to, and where on the element it was last dragged to. That may be further than what was last drawn
/// when several events come at once.
#[derive(Clone, Default)]
struct Now(Arc<Mutex<(View, Point)>>);

impl Now {
    fn get(&self) -> View {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).0
    }

    fn set(&self, view: View) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).0 = view;
    }

    /// Takes hold somewhere, and says how far that is from the last.
    fn hold(&self, at: Point) -> Point {
        let mut now = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        at - std::mem::replace(&mut now.1, at)
    }
}

#[derive(Clone, PartialEq)]
struct Dots {
    gap: f32,
    color: Color,
}

fn paint_dots(painter: &mut Painter, dots: &Dots) {
    let size = painter.size();
    for down in 0..(size.height / dots.gap).ceil() as usize {
        for across in 0..(size.width / dots.gap).ceil() as usize {
            painter.rect(Rect::new(across as f32 * dots.gap, down as f32 * dots.gap, 1.5, 1.5), 0.0, dots.color);
        }
    }
}

fn put<M: Clone>(element: Element<M>, corner: Point) -> Element<M> {
    element.absolute().margin(Insets { left: corner.x, top: corner.y, ..Insets::ZERO })
}

/// Larger than the plane and moved by less than a gap, so that it isn't painted again as the plane is moved.
fn dotted<M: Clone>(theme: &Theme, view: View, size: Size) -> Element<M> {
    let mut gap = DOTS * view.zoom;
    while gap < DOTS * 0.7 {
        gap *= 2.0;
    }
    while gap > DOTS * 1.4 {
        gap *= 0.5;
    }
    let color = theme.muted.with_alpha(0.25);
    let corner = Point::new(view.corner.x.rem_euclid(gap) - gap, view.corner.y.rem_euclid(gap) - gap);
    let drawn = painted(Dots { gap, color }, paint_dots);
    put(drawn.size((size.width + gap * 2.0).ceil(), (size.height + gap * 2.0).ceil()).decorative(), corner)
}

#[derive(Clone, PartialEq)]
struct Map {
    areas: Arc<[Rect]>,
    view: View,
    color: Color,
    colors: Option<Arc<[Color]>>,
}

fn on_map(view: &View, area: &Rect) -> Rect {
    let corner = view.shown(Point::new(area.x, area.y));
    Rect::new(corner.x, corner.y, area.width * view.zoom, area.height * view.zoom)
}

fn paint_map(painter: &mut Painter, map: &Map) {
    for (place, area) in map.areas.iter().enumerate() {
        let Rect { x, y, width, height } = on_map(&map.view, area);
        let color = map.colors.as_ref().map_or(map.color, |colors| colors[place]);
        painter.rect(Rect::new(x, y, width.max(1.5), height.max(1.5)), 1.0, color);
    }
}

fn overview<M: Clone + Send + Sync + 'static>(
    props: &PlaneProps<M>,
    theme: &Theme,
    (all, view, size): (Rect, View, Size),
    go: impl Fn(View) -> Action<M> + Clone + Send + Sync + 'static,
) -> Element<M> {
    let room = Size::new(MAP.width + MARGIN * 1.6, MAP.height + MARGIN * 1.6);
    let map = View::fitting(all, room, (0.0, 1.0));
    let map = map.moved(Point::new(-MARGIN * 0.8, -MARGIN * 0.8));
    let seen = on_map(&map, &view.seen(size)).intersect(&Rect::new(0.0, 0.0, MAP.width, MAP.height));
    let follow = move |event: &PointerEvent| {
        (event.phase != PointerPhase::Up).then(|| go(view.centred(map.place(event.local), size)))
    };
    let frame = column().size(seen.width, seen.height).radius(2).border(1, theme.accent);
    let frame = frame.background(theme.accent.with_alpha(0.06));
    let colors = props.overview_color.as_ref();
    let colors = colors.map(|color| (0..props.areas.len()).map(|place| color.call(place)).collect());
    let drawing = Map { areas: props.areas.clone(), view: map, color: theme.muted, colors };
    stack()
        .key(format!("{}-overview", props.name))
        .absolute()
        .align_x(Align::End)
        .align_y(Align::End)
        .margin(Insets::all(12.0))
        .size(MAP.width, MAP.height)
        .paint(theme.boxed(theme.surface, theme.line))
        .clip()
        .cursor(Cursor::Pointer)
        .decorative()
        .on_pointer(follow)
        .child(painted(drawing, paint_map).absolute().size(MAP.width, MAP.height))
        .child((!seen.is_empty()).then(|| put(frame, Point::new(seen.x, seen.y))))
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &PlaneProps<M>) -> Element<M> {
    let theme = theme(cx);
    let kept = cx.state("view", || None::<View>);
    let sized = cx.state("size", || Size::ZERO);
    let held = cx.state("held", || false);
    let focused = cx.state("focused", || false);
    let now = cx.memo("now", (), Now::default);
    let (size, zooms) = (*sized.get(), props.zooms);
    let all = props.areas.iter().copied().reduce(|all, next| all.around(&next)).unwrap_or(Rect::ZERO);
    let whole = View::fitting(all, size, zooms);
    let view = props.view.or(*kept.get()).or(props.starts_at).unwrap_or(whole);
    let view = View { zoom: limited(view.zoom, (SMALLEST, 1.0 / SMALLEST)), ..view };
    now.set(view);

    let (keep, told, on_view) = (kept.setter(), now.clone(), props.on_view.clone());
    let change = move |view: View| (keep.set(Some(view)), on_view.call(view)).into_action();
    let zoom = |by: f32| change(view.zoomed(by, Point::new(size.width * 0.5, size.height * 0.5), zooms));
    let (closer, further, everything) = (zoom(CLOSER), zoom(1.0 / CLOSER), change(whole));
    let go = move |view: View| {
        told.set(view);
        change(view)
    };
    let (scroll, scrolled) = (go.clone(), now.clone());
    let wheel_zooms = props.wheel_zooms;
    let on_scroll = move |event: &ScrollEvent| {
        let view = scrolled.get();
        let zooms_it = event.modifiers.meta || (wheel_zooms && event.notched && !event.modifiers.shift);
        Some(scroll(match zooms_it {
            true => view.zoomed((-event.delta.y / TURN).exp(), event.local, zooms),
            false => view.moved(Point::new(-event.delta.x, -event.delta.y)),
        }))
    };
    let (pinch, pinched) = (go.clone(), now.clone());
    let on_pinch = move |event: &Pinch| pinch(pinched.get().zoomed(event.by, event.position, zooms).moved(event.moved));
    let (steer, steered) = (go.clone(), now.clone());
    let has_focus = *focused.get();
    let on_nav = move |direction: Direction| {
        let by = match direction {
            Direction::Left => Point::new(STEP, 0.0),
            Direction::Right => Point::new(-STEP, 0.0),
            Direction::Up => Point::new(0.0, STEP),
            Direction::Down => Point::new(0.0, -STEP),
        };
        has_focus.then(|| steer(steered.get().moved(by)))
    };

    let visible = size.width > 0.0 && size.height > 0.0;
    let near = view.seen(size);
    let spare = SPARE / view.zoom;
    let near = Rect::new(near.x - spare, near.y - spare, near.width + spare * 2.0, near.height + spare * 2.0);
    let known = |place: usize| {
        let key = props.item_key.as_ref().map(|key| key.call(place));
        key.map_or_else(|| format!("{}-{place}", props.name), |key| format!("{}-{key}", props.name))
    };
    let shown = props.areas.iter().enumerate().filter(|(_, area)| area.intersects(&near) && visible);
    let items = shown.map(|(place, area)| {
        let item = column().key(known(place)).size(area.width, area.height).child(props.item.call(place).expand(1));
        put(item, Point::new(area.x, area.y))
    });
    let layer = |key: &str, make: &Option<Function<Rect, Element<M>>>| {
        let made = make.as_ref().filter(|_| visible)?;
        Some(stack().absolute().size(0, 0).key(key).child(put(made.call(near), Point::ZERO)))
    };
    let world = stack()
        .key("world")
        .absolute()
        .size(0, 0)
        .transform(Transform {
            translate: view.corner,
            scale: Point::new(view.zoom, view.zoom),
            origin: Point::ZERO,
            ..Transform::default()
        })
        .child(layer("under", &props.under))
        .children(items)
        .child(layer("over", &props.over));

    let shows_map = props.overview && !props.areas.is_empty();
    let shows_map = shows_map && size.width >= MAP_NEEDS.width && size.height >= MAP_NEEDS.height;
    let (resize, has_it) = (sized.setter(), focused.setter());
    let plane = stack()
        .key(&*props.name)
        .fill()
        .clip()
        .role(Role::Canvas)
        .focusable(true)
        .focused(move |paint| paint.outline(2, theme.focus))
        .on_focus(move |has| has_it.set(has))
        .on_layout(move |area: Rect| {
            let measured = Size::new(area.width, area.height);
            (measured != size).then(|| resize.set(measured))
        })
        .on_scroll(on_scroll)
        .on_pinch(on_pinch)
        .on_nav(on_nav)
        .shortcut(Shortcut::main(Key::Character('=')), closer)
        .shortcut(Shortcut::main(Key::Character('-')), further)
        .shortcut(Shortcut::main(Key::Character('0')), everything)
        .child((props.dots && visible).then(|| dotted(&theme, view, size)))
        .child(world)
        .child(shows_map.then(|| overview(props, &theme, (all, view, size), go.clone())));
    if !props.drags {
        return plane;
    }
    let (hold, holding) = (held.setter(), *held.get());
    let follow = move |event: &PointerEvent| {
        let by = now.hold(event.local);
        match event.phase {
            PointerPhase::Down => hold.set(true).into_action(),
            PointerPhase::Move => go(now.get().moved(by)),
            PointerPhase::Up => hold.set(false).into_action(),
        }
    };
    plane.on_pointer(follow).cursor(if holding { Cursor::Grabbing } else { Cursor::Grab })
}

/// Fills the room it's given. Dragging and two fingers move it, a pinch or Control and the wheel zoom, and with the focus
/// so do the arrows and Cmd or Ctrl with `=`, `-` and `0`, which shows everything. Give it a `.label` for a screen reader.
pub fn plane<M: Clone + Send + Sync + 'static>(props: PlaneProps<M>) -> Element<M> {
    component(render::<M>, props)
}
