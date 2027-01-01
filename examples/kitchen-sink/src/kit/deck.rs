//! What's on the pages of the deck, and the ways one takes the place of another.

use guipui::animation::{Animated, Curve, Feel, Steps};
use guipui::component::{Cx, component};
use guipui::element::{Each, Element, Part, canvas, column, row, stack, text};
use guipui::geometry::Rect;
use guipui::paint::canvas::Canvas;
use guipui::paint::shader::{Effect, Shader};
use guipui::paint::{Color, Transform};
use guipui_2d::frame::Frame;
use guipui_2d::scene::drawn;
use guipui_2d::shape::rect;
use guipui_widgets::controls::{Tone, button, field};
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;

/// Which page, and how much of it has come.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct At {
    pub page: usize,
    pub build: usize,
}

const BUILDS: [usize; 5] = [0, 3, 1, 0, 0];
pub const PAGES: usize = BUILDS.len();
const POINTS: [&str; 3] = ["Reads like a page", "Moves like a game", "Ships like an app"];
const QUARTERS: [f32; 4] = [0.3, 0.55, 0.4, 0.9];

impl At {
    pub fn page(page: usize) -> At {
        At { page, build: 0 }
    }

    pub fn next(self) -> At {
        match self {
            At { page, build } if build < BUILDS[page] => At { page, build: build + 1 },
            At { page, .. } if page + 1 < PAGES => At::page(page + 1),
            last => last,
        }
    }

    pub fn back(self) -> At {
        match self {
            At { page: 0, build: 0 } => self,
            At { page, build: 0 } => At { page: page - 1, build: BUILDS[page - 1] },
            At { page, build } => At { page, build: build - 1 },
        }
    }
}

const WIPE: &str = "
fn effect(uv: vec2<f32>) -> vec4<f32> {
    return shown(uv) * step(uv.x, view.values[0].x);
}";

const CRUMBLE: &str = "
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let grain = fract(sin(dot(floor(uv * view.size / 6.0), vec2(12.9898, 78.233))) * 43758.547);
    return shown(uv) * step(grain, view.values[0].x * 1.001 - 0.0005);
}";

fn shaded(page: Element<Msg>, source: &'static str, along: &Animated) -> Element<Msg> {
    let (shader, along) = (Shader::new(source), along.clone());
    page.effect_by(move |_| Effect::new(shader.clone()).values(&[along.get()]))
}

/// How one page takes the place of another, a different way between each two.
pub fn arriving(page: Element<Msg>, before: &At, after: &At, along: &Animated) -> Element<Msg> {
    let way = if after.page > before.page { 1.0 } else { -1.0 };
    match before.page.min(after.page) {
        0 => page.motion(along.motion(|along| Transform::NONE.faded(along))),
        1 => page.motion(
            along.motion_sized(move |along, size| Transform::NONE.moved((way * (1.0 - along) * size.width, 0.0))),
        ),
        2 => shaded(page, WIPE, along),
        _ => shaded(page, CRUMBLE, along),
    }
}

pub fn sheet(at: &At, theme: &Theme) -> Element<Msg> {
    let shown = match at.page {
        0 => component(title, ()),
        1 => component(points, at.build),
        2 => component(chart, at.build),
        3 => component(form, ()),
        _ => component(picture, ()),
    };
    stack().fill().background(theme.surface).child(column().fill().center_content().child(shown))
}

const TITLE: &str = "A small deck";

fn title(cx: &mut Cx, _: &()) -> Element<Msg> {
    let theme = theme(cx);
    let (letters, line) = (cx.animated("letters", 0.0), cx.animated("line", 0.0));
    let arrive = (letters.clone(), line.clone());
    cx.effect("arrive", (), move |effects| {
        effects.apply(arrive.0.play(Steps::new().ease_to(1.0, 0.7, Curve::Linear)));
        effects.apply(arrive.1.play(Steps::new().wait(0.4).ease_to(1.0, 0.5, Curve::Out)));
    });
    let rises = |along: f32| Transform::NONE.faded(along).moved((0.0, (1.0 - along) * 24.0));
    let comes = move |along: f32, part: Part| rises(part.in_turn(along, 3.0));
    column()
        .gap(6)
        .center_content()
        .child(text(TITLE).font_size(34).color(theme.text).motion_each(Each::Letter, letters.motion_each(comes)))
        .child(text("Go on with the arrows or the dots").color(theme.muted).motion(line.motion(rises)))
}

fn points(cx: &mut Cx, build: &usize) -> Element<Msg> {
    let theme = theme(cx);
    let come = |place: usize| if place < *build { 1.0 } else { 0.0 };
    let each = cx.animated_many("points", POINTS.len(), come);
    let slides = |along: f32| Transform::NONE.faded(along).moved(((along - 1.0) * 30.0, 0.0));
    column().gap(14).children(POINTS.iter().zip(&each).enumerate().map(|(place, (words, along))| {
        along.aim(come(place), Feel::SMOOTH);
        text(*words).font_size(22).color(theme.text).motion(along.motion(slides))
    }))
}

#[derive(Clone, PartialEq)]
struct Bars {
    tall: Animated,
    color: Color,
}

fn draw_bars(frame: &mut Frame, bars: &Bars) {
    let size = frame.size();
    let wide = size.width / QUARTERS.len() as f32;
    let up = frame.follow(&bars.tall).max(0.0);
    for (place, part) in QUARTERS.iter().enumerate() {
        let tall = size.height * part * up;
        let bar = Rect::new((place as f32 + 0.1) * wide, size.height - tall, wide * 0.8, tall);
        frame.draw(rect(bar, bars.color).rounded(6.0));
    }
}

fn chart(cx: &mut Cx, build: &usize) -> Element<Msg> {
    let theme = theme(cx);
    let goal = if *build == 0 { 0.15 } else { 1.0 };
    let tall = cx.animated("tall", goal);
    tall.aim(goal, Feel::BOUNCY);
    drawn(Bars { tall, color: theme.accent }, draw_bars).size(320, 170).label("Sales by quarter, the last the best")
}

fn form(cx: &mut Cx, _: &()) -> Element<Msg> {
    let theme = theme(cx);
    let (name, sent) = (cx.state("name", String::new), cx.state("sent", || false));
    let keep = name.setter();
    column()
        .gap(12)
        .width(260)
        .child(text("A page is still a page").color(theme.text))
        .child(
            field(&theme, name.get())
                .key("deck-name")
                .label("Your name")
                .placeholder("Your name")
                .on_change(move |words| keep.set(words.to_owned())),
        )
        .child(
            button(&theme, if *sent.get() { "Sent" } else { "Send" }, Tone::Primary)
                .key("deck-send")
                .on_press(sent.set(true)),
        )
}

fn picture(cx: &mut Cx, _: &()) -> Element<Msg> {
    let theme = theme(cx);
    let hills = cx.memo("hills", (), || {
        let hills = Canvas::new(320, 170);
        hills.draw(|painter| {
            painter.rect(Rect::new(0.0, 0.0, 320.0, 170.0), 12.0, Color::hex(0x23_3a6b));
            painter.rect(Rect::new(226.0, 26.0, 44.0, 44.0), 22.0, Color::hex(0xff_d27a));
            painter.rect(Rect::new(0.0, 110.0, 320.0, 60.0), 12.0, Color::hex(0x2e_7d5b));
        });
        hills
    });
    column()
        .gap(10)
        .center_content()
        .child(canvas(&hills).size(320, 170).label("The sun over a green field"))
        .child(row().child(text("The end").color(theme.muted)))
}
