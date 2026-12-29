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
const PICTURE: f32 = 22.0;
const DOT: f32 = 8.0;
/// As much as an iPhone Duo's clock and camera take, for when the system doesn't say.
const CLOCK: f32 = 174.0;
/// How far in from the edge of the screen its middle is, which isn't the middle of the strip.
const CLOCK_IN: f32 = 48.0;
/// Over what's beside a clock in a corner, for the screen's own corners are round.
const CORNER: f32 = 8.0;
/// The least that's worth having beside a clock at the top.
const BESIDE: f32 = 240.0;

/// A button in one of the bars. With no room for words beside it, they're its hint and what a screen reader says.
pub struct BarItem<M> {
    pub label: Arc<str>,
    pub icon: Icon,
    pub action: Action<M>,
    /// What's waiting there, such as "3 unread". It's a dot on the picture, and a screen reader says it.
    pub mark: Option<Arc<str>>,
}

impl<M> BarItem<M> {
    pub fn new<Marker>(label: impl Into<Arc<str>>, icon: Icon, action: impl IntoAction<M, Marker>) -> BarItem<M> {
        BarItem { label: label.into(), icon, action: action.into_action(), mark: None }
    }

    pub fn marked(self, mark: Option<impl Into<Arc<str>>>) -> BarItem<M> {
        BarItem { mark: mark.map(Into::into), ..self }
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
    /// What's kept clear over the page beside it.
    over: f32,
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

/// A bar over the page, and what's kept clear around what's in it.
struct Top {
    height: f32,
    clear: Insets,
}

/// With a clock in a corner it's beside that and not under it, and as tall.
fn top_of(screen: &Screen) -> Top {
    let safe = screen.safe_area;
    let under = Top { height: BAR + safe.top, clear: Insets { bottom: 0.0, ..safe } };
    let band = Rect::new(0.0, 0.0, screen.size.width, safe.top);
    let over: Vec<&Rect> = screen.covered.iter().filter(|rect| rect.intersects(&band)).collect();
    let Some(clock) =
        over.iter().max_by(|one, other| (one.width * one.height).total_cmp(&(other.width * other.height)))
    else {
        return under;
    };
    let (from, until) = left_free(over.iter().map(|rect| (rect.x, rect.right())), (0.0, band.width));
    if band.height < BAR || until - from < BESIDE {
        return under;
    }
    let height = over.iter().map(|rect| rect.bottom()).fold(safe.top, f32::max);
    // One that's upright has the time over the rest, level with the bar as it is.
    let lower =
        if clock.width > clock.height { (CLOCK_IN * 2.0 - safe.top).clamp(0.0, safe.top - TARGET) } else { 0.0 };
    let clear = Insets {
        top: lower,
        bottom: height - safe.top,
        left: from.max(safe.left),
        right: (screen.size.width - until).max(safe.right),
    };
    Top { height, clear }
}

/// A clock that's a column in a corner has a strip as well, or everything beside it would have to begin under it. One
/// that's wider than it's tall leaves room for a bar beside it.
fn strip_under(screen: &Screen) -> Option<(Edge, Rect)> {
    let Screen { size, safe_area: safe, covered, keyboard } = screen;
    let hangs = |rect: &&Rect| rect.y <= 0.0 && rect.height > rect.width && rect.width >= STRIP;
    let clock = covered.iter().filter(hangs).find(|rect| rect.x <= 0.0 || rect.right() >= size.width)?;
    if safe.top == 0.0 || size.width - clock.width < BESIDE {
        return None;
    }
    let edge = if clock.x <= 0.0 { Edge::Left } else { Edge::Right };
    Some((edge, Rect::new(clock.x, 0.0, clock.width, size.height + keyboard)))
}

/// A phone on its side has as much at both sides, and its bars where they always are.
fn strip_of(screen: &Screen, wants: f32) -> Option<Strip> {
    let Screen { size, safe_area: safe, covered, keyboard } = screen;
    let height = size.height + keyboard;
    let (edge, whole, over) = if safe.right.max(safe.left) >= STRIP && safe.left != safe.right {
        let (edge, x, width) = if safe.right > safe.left {
            (Edge::Right, size.width - safe.right, safe.right)
        } else {
            (Edge::Left, 0.0, safe.left)
        };
        (edge, Rect::new(x, 0.0, width, height), safe.top)
    } else {
        let (edge, whole) = strip_under(screen)?;
        (edge, whole, CORNER)
    };
    let width = whole.width;
    let mut taken: Vec<(f32, f32)> =
        covered.iter().filter(|rect| rect.intersects(&whole)).map(|rect| (rect.y, rect.bottom())).collect();
    if taken.is_empty() {
        taken.push((0.0, CLOCK));
    }
    let (top, bottom) = left_free(taken.into_iter(), (0.0, whole.height));
    let middle = CLOCK_IN.clamp(TARGET * 0.5 + 1.0, width - TARGET * 0.5 - 1.0);
    let middle = if edge == Edge::Right { width - middle } else { middle };
    let (top, bottom) = (top.max(safe.top) + APART, bottom.min(whole.height - safe.bottom.max(APART)));
    // It stays there while the keyboard is up, with less of it in sight.
    (bottom - top >= wants).then_some(Strip { edge, width, middle, top, bottom: bottom.min(size.height - APART), over })
}

fn target<M: Clone>(theme: &Theme, item: &BarItem<M>) -> Element<M> {
    let theme = *theme;
    let button = row()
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
        .on_press(item.action.clone());
    match &item.mark {
        Some(mark) => button.description(mark.to_string()),
        None => button,
    }
}

fn picture<M>(theme: &Theme, item: &BarItem<M>, ink: Color) -> Element<M> {
    let dot = item.mark.as_ref().map(|_| {
        let across = column().size(DOT, DOT).radius(DOT * 0.5).background(theme.danger);
        row().absolute().width(Length::Fill(1.0)).justify(Justify::End).child(across)
    });
    stack().size(PICTURE, PICTURE).child(icon(item.icon, PICTURE, ink)).child(dot)
}

fn button<M: Clone>(theme: &Theme, item: &BarItem<M>) -> Element<M> {
    target(theme, item).child(picture(theme, item, theme.text))
}

fn tabs<M: Clone>(theme: &Theme, props: &BarsProps<M>, axis: Axis) -> Vec<Element<M>> {
    let count = props.tabs.len();
    let made = props.tabs.iter().enumerate().map(|(place, item)| {
        let chosen = props.chosen == Some(place);
        let ink = if chosen { theme.accent } else { theme.muted };
        let picture = picture(theme, item, ink);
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
                .height(TITLE + strip.over)
                .shrink(0)
                .align(Align::Center)
                .padding(Insets { top: strip.over, left: 16.0, right: 16.0, bottom: 0.0 })
                .child(title.font_size(16))
        });
        let inside = Insets { top: if named { 0.0 } else { strip.over }, bottom: safe.bottom, ..Insets::ZERO };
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
    let Top { height, clear: around } = top_of(&screen);
    let top = has_top.then(|| {
        row()
            .height(height)
            .shrink(0)
            .align(Align::Center)
            .gap(4)
            .paint(bar(line(clear, theme.line)))
            .padding(Insets { left: around.left + 4.0, right: around.right + 4.0, ..around })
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
