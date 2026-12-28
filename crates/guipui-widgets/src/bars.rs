//! What goes around a page on a phone: its title, the way back, and the places to go.

use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Action, Cx, IntoAction, Screen, component};
use guipui::element::{Element, column, row, spacer, stack, text};
use guipui::geometry::{Axis, Edge, Insets, Rect};
use guipui::group::Group;
use guipui::paint::{Border, Color, Paint, Sides};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};

use crate::icons::{Icon, icon};
use crate::theme::{Theme, theme};

const BAR: f32 = 52.0;
const TITLE: f32 = 40.0;
const TARGET: f32 = 48.0;
/// The least a side has to have for buttons to go there.
const STRIP: f32 = 56.0;
const APART: f32 = 12.0;
/// As much as an iPhone Duo's clock and camera take, for when the system doesn't say.
const CLOCK: f32 = 174.0;
/// How far in from the edge of the screen its middle is, which isn't the middle of the strip.
const CLOCK_IN: f32 = 48.0;
/// The least that's worth having beside a clock at the top.
const BESIDE: f32 = 240.0;

/// A button in one of the bars. With no room for words beside it, they're its hint and what a screen reader says.
pub struct BarItem<M> {
    pub label: Arc<str>,
    pub icon: Icon,
    pub action: Action<M>,
}

impl<M> BarItem<M> {
    pub fn new<Marker>(label: impl Into<Arc<str>>, icon: Icon, action: impl IntoAction<M, Marker>) -> BarItem<M> {
        BarItem { label: label.into(), icon, action: action.into_action() }
    }
}

/// Begin with `BarsProps::new`, and change what should be different.
pub struct BarsProps<M> {
    pub title: Arc<str>,
    /// Come first, as the way back does.
    pub leading: Vec<BarItem<M>>,
    /// For what can be done to the page.
    pub trailing: Vec<BarItem<M>>,
    /// The places to go.
    pub tabs: Vec<BarItem<M>>,
    /// Which of the tabs this page is.
    pub chosen: Option<usize>,
}

impl<M> BarsProps<M> {
    pub fn new(title: impl Into<Arc<str>>) -> BarsProps<M> {
        BarsProps { title: title.into(), leading: Vec::new(), trailing: Vec::new(), tabs: Vec::new(), chosen: None }
    }
}

struct Whole<M> {
    props: BarsProps<M>,
    page: Element<M>,
}

/// What's in it can't be compared, so it's made again whenever its caller is.
impl<M> PartialEq for Whole<M> {
    fn eq(&self, _: &Whole<M>) -> bool {
        false
    }
}

/// The side of the screen that a folding phone has its clock at, and what's left of it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Strip {
    edge: Edge,
    width: f32,
    /// Across the strip, where the clock's middle is.
    middle: f32,
    top: f32,
    bottom: f32,
}

/// The longest part of a stretch that nothing is over.
fn left_free(over: impl Iterator<Item = (f32, f32)>, whole: (f32, f32)) -> (f32, f32) {
    let mut over: Vec<(f32, f32)> = over.collect();
    over.sort_by(|one, other| one.0.total_cmp(&other.0));
    let mut free = (whole.0, whole.0);
    let mut from = whole.0;
    for (until, next) in over.into_iter().chain([(whole.1, whole.1)]) {
        if until - from > free.1 - free.0 {
            free = (from, until);
        }
        from = from.max(next);
    }
    free
}

/// What there is beside a clock that's in a corner, for the bar to be there and not under it.
fn beside_clock(screen: &Screen) -> Option<(f32, f32)> {
    let band = Rect::new(0.0, 0.0, screen.size.width, screen.safe_area.top);
    let mut over =
        screen.covered.iter().filter(|rect| rect.intersects(&band)).map(|rect| (rect.x, rect.right())).peekable();
    if band.height < BAR || over.peek().is_none() {
        return None;
    }
    let free = left_free(over, (0.0, band.width));
    (free.1 - free.0 >= BESIDE).then_some(free)
}

/// A phone on its side has as much at both sides, and its bars where they always are.
fn strip_of(screen: &Screen, wants: f32) -> Option<Strip> {
    let Screen { size, safe_area: safe, covered, keyboard } = screen;
    let (edge, width, x) = if safe.right > safe.left {
        (Edge::Right, safe.right, size.width - safe.right)
    } else {
        (Edge::Left, safe.left, 0.0)
    };
    if width < STRIP || safe.left == safe.right {
        return None;
    }
    let whole = Rect::new(x, 0.0, width, size.height + keyboard);
    let mut over: Vec<(f32, f32)> =
        covered.iter().filter(|rect| rect.intersects(&whole)).map(|rect| (rect.y, rect.bottom())).collect();
    if over.is_empty() {
        over.push((0.0, CLOCK));
    }
    let (top, bottom) = left_free(over.into_iter(), (0.0, whole.height));
    let middle = CLOCK_IN.clamp(TARGET * 0.5 + 1.0, width - TARGET * 0.5 - 1.0);
    let middle = if edge == Edge::Right { width - middle } else { middle };
    let (top, bottom) = (top.max(safe.top) + APART, bottom.min(whole.height - safe.bottom.max(APART)));
    // It stays there while the keyboard is up, with less of it in sight.
    (bottom - top >= wants).then_some(Strip { edge, width, middle, top, bottom: bottom.min(size.height - APART) })
}

fn target<M: Clone>(theme: &Theme, item: &BarItem<M>) -> Element<M> {
    let theme = *theme;
    row()
        .key(&*item.label)
        .label(item.label.to_string())
        .hint(item.label.to_string())
        .size(TARGET, TARGET)
        .shrink(0)
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(Paint {
            border: Some(Border { width: 2.0, colors: Sides::all(Color::TRANSPARENT) }),
            ..Paint::default()
        })
        .radius(TARGET * 0.5)
        .hovered(move |paint| Paint { background: Some(theme.accent.with_alpha(0.12)), ..paint })
        .focused(move |paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .on_press(item.action.clone())
}

fn button<M: Clone>(theme: &Theme, item: &BarItem<M>) -> Element<M> {
    target(theme, item).child(icon(item.icon, 22.0, theme.text))
}

fn tabs<M: Clone>(theme: &Theme, props: &BarsProps<M>, axis: Axis) -> Vec<Element<M>> {
    let count = props.tabs.len();
    let made = props.tabs.iter().enumerate().map(|(place, item)| {
        let chosen = props.chosen == Some(place);
        let ink = if chosen { theme.accent } else { theme.muted };
        let picture = icon(item.icon, 22.0, ink);
        let drawn = match axis {
            Axis::Vertical if chosen => target(theme, item).background(theme.accent.with_alpha(0.16)).child(picture),
            Axis::Vertical => target(theme, item).child(picture),
            Axis::Horizontal => {
                let words = text(item.label.to_string()).font_size(11).color(ink).truncate();
                let both = column().align(Align::Center).gap(2).child(picture).child(words);
                target(theme, item).width(Length::Fill(1.0)).shrink(1).child(both)
            }
        };
        drawn.role(Role::Tab).selected(chosen).position(place + 1, count)
    });
    made.collect()
}

/// Buttons that belong together, one under another.
fn pill<M>(theme: &Theme, items: Vec<Element<M>>) -> Element<M> {
    column()
        .shrink(0)
        .radius(TARGET * 0.5 + 1.0)
        .background(theme.raised)
        .border(1, theme.line)
        .group(Group::list(Axis::Vertical))
        .children(items)
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, whole: &Whole<M>) -> Element<M> {
    let theme = theme(cx);
    let screen = cx.whole_screen();
    let Whole { props, page } = whole;
    let safe = screen.safe_area;
    let groups = [&props.leading, &props.trailing, &props.tabs].map(Vec::len);
    let wants: f32 = groups.iter().filter(|count| **count > 0).map(|count| *count as f32 * TARGET + 2.0 + APART).sum();
    let buttons = |items: &[BarItem<M>]| items.iter().map(|item| button(&theme, item)).collect::<Vec<_>>();
    let page_in = |inside: Insets, page: &Element<M>| {
        // The page isn't to keep clear of what it's been kept clear of.
        let kept = Screen { safe_area: inside, covered: Vec::new(), ..screen.clone() };
        column().expand(1).provide(kept).child(page.clone().expand(1))
    };
    let whole = column().fill().color(theme.text);
    let title = text(props.title.to_string()).weight(600).color(theme.text).role(Role::Heading).truncate();

    if let Some(strip) = strip_of(&screen, wants) {
        let height = strip.bottom - strip.top;
        // The keyboard may leave no room for the last of them.
        let mut left = height;
        let mut fits = |count: usize| {
            left -= count as f32 * TARGET + 2.0 + APART;
            count > 0 && left >= -APART
        };
        let (leading, trailing, has_tabs) = (fits(groups[0]), fits(groups[1]), fits(groups[2]));
        let places = pill(&theme, tabs(&theme, props, Axis::Vertical)).role(Role::TabList);
        let rail = column()
            .key("bars")
            .width(strip.width)
            .shrink(0)
            .align(Align::Center)
            .gap(APART)
            .padding(Insets {
                top: strip.top,
                bottom: (screen.size.height - strip.bottom).max(0.0),
                left: (strip.middle * 2.0 - strip.width).max(0.0),
                right: (strip.width - strip.middle * 2.0).max(0.0),
            })
            .child(leading.then(|| pill(&theme, buttons(&props.leading))))
            .child(trailing.then(|| pill(&theme, buttons(&props.trailing))))
            .child(spacer())
            .child(has_tabs.then_some(places));
        let named = !props.title.is_empty();
        let heading = named.then(|| {
            row()
                .height(TITLE + safe.top)
                .shrink(0)
                .align(Align::Center)
                .padding(Insets { top: safe.top, left: 16.0, right: 16.0, bottom: 0.0 })
                .child(title.font_size(16))
        });
        let inside = Insets { top: if named { 0.0 } else { safe.top }, bottom: safe.bottom, ..Insets::ZERO };
        let middle = column().expand(1).child(heading).child(page_in(inside, page));
        let across = row().fill();
        return whole.child(if strip.edge == Edge::Right {
            across.padding(Insets { left: safe.left, ..Insets::ZERO }).child(middle).child(rail)
        } else {
            across.padding(Insets { right: safe.right, ..Insets::ZERO }).child(rail).child(middle)
        });
    }

    let clear = Color::TRANSPARENT;
    let line =
        |top: Color, bottom: Color| Border { width: 1.0, colors: Sides { top, left: clear, right: clear, bottom } };
    let bar = |edge: Border| Paint { background: Some(theme.surface), border: Some(edge), ..Paint::default() };
    let has_top = groups[0] + groups[1] > 0 || !props.title.is_empty();
    let (height, over, from, until) = match beside_clock(&screen) {
        Some((from, until)) => (safe.top, 0.0, from.max(safe.left), (screen.size.width - until).max(safe.right)),
        None => (BAR + safe.top, safe.top, safe.left, safe.right),
    };
    let top = has_top.then(|| {
        row()
            .height(height)
            .shrink(0)
            .align(Align::Center)
            .gap(4)
            .paint(bar(line(clear, theme.line)))
            .padding(Insets { top: over, left: from + 4.0, right: until + 4.0, bottom: 0.0 })
            .children(buttons(&props.leading))
            .child(title.font_size(16).expand(1).margin(Insets { left: 12.0, ..Insets::ZERO }))
            .children(buttons(&props.trailing))
    });
    // It would only be in the way of what's typed.
    let has_bottom = groups[2] > 0 && screen.keyboard == 0.0;
    let bottom = has_bottom.then(|| {
        row()
            .key("bars")
            .role(Role::TabList)
            .height(BAR + safe.bottom)
            .shrink(0)
            .paint(bar(line(theme.line, clear)))
            .padding(Insets { top: 0.0, left: safe.left, right: safe.right, bottom: safe.bottom })
            .group(Group::list(Axis::Horizontal))
            .children(tabs(&theme, props, Axis::Horizontal))
    });
    let inside = Insets {
        top: if has_top { 0.0 } else { safe.top },
        bottom: if has_bottom { 0.0 } else { safe.bottom },
        ..Insets::ZERO
    };
    let sides = Insets { left: safe.left, right: safe.right, ..Insets::ZERO };
    whole.child(top).child(stack().expand(1).padding(sides).child(page_in(inside, page).fill())).child(bottom)
}

/// `page` with a bar over it and its tabs under it. On a folding phone all but the title go in the strip that has the
/// clock, and the page has the rest. It fills the window, which should have `Window::fills_edges`,
/// and it has no background of its own.
///
/// Inside the page `cx.safe_area()` is what's still to be kept clear of, such as the home bar with no tabs over it.
pub fn bars<M: Clone + Send + Sync + 'static>(props: BarsProps<M>, page: Element<M>) -> Element<M> {
    component(render::<M>, Whole { props, page })
}
