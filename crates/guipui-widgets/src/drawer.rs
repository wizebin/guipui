//! A panel kept out of sight at one side.

use std::sync::Arc;

use guipui::access::Role;
use guipui::animation::{Feel, Steps};
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column, stack};
use guipui::event::{Swipe, SwipePhase, SwipeWay};
use guipui::geometry::{Edge, Point};
use guipui::paint::{Color, Transform};
use guipui::style::{Align, Justify, Length};

use crate::menu::shadow;
use crate::theme::theme;

/// How near to the edge a finger can begin to pull it out.
const REACH: f32 = 24.0;
const SHADE: f32 = 0.45;

/// Begin with `DrawerProps::new`, and change what should be different.
pub struct DrawerProps<M> {
    pub name: Arc<str>,
    pub label: Arc<str>,
    pub edge: Edge,
    pub open: bool,
    /// Its width, or its height at the top or bottom.
    pub size: f32,
    /// `true` when it should open and `false` when it should close.
    pub on_change: Callback<bool, M>,
}

impl<M> DrawerProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        label: impl Into<Arc<str>>,
        open: bool,
        on_change: Callback<bool, M>,
    ) -> DrawerProps<M> {
        DrawerProps { name: name.into(), label: label.into(), edge: Edge::Left, open, size: 280.0, on_change }
    }
}

struct Whole<M> {
    props: DrawerProps<M>,
    panel: Element<M>,
    page: Element<M>,
}

/// What's in it can't be compared, so it's made again whenever its caller is.
impl<M> PartialEq for Whole<M> {
    fn eq(&self, _: &Whole<M>) -> bool {
        false
    }
}

struct Way {
    out: SwipeWay,
    /// Which way out is: 1 to the right or down.
    sign: f32,
    across: bool,
}

fn way(edge: Edge) -> Way {
    let (back, sign, across) = match edge {
        Edge::Left => (SwipeWay::Left, 1.0, true),
        Edge::Right => (SwipeWay::Right, -1.0, true),
        Edge::Top => (SwipeWay::Up, 1.0, false),
        Edge::Bottom => (SwipeWay::Down, -1.0, false),
    };
    Way { out: back, sign, across }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, whole: &Whole<M>) -> Element<M> {
    let theme = theme(cx);
    let Whole { props, panel, page } = whole;
    let (open, size) = (props.open, props.size.max(1.0));
    let Way { out: back, sign, across } = way(props.edge);

    let along = cx.animated("along", if open { 1.0 } else { 0.0 });
    let shown = cx.state("shown", || open);
    let held_at = cx.state("held at", || 0.0_f32);
    let let_go = cx.state("let go", || 0_u32);

    let (showing, moving) = (shown.setter(), along.clone());
    cx.effect("follow", (open, *let_go.get()), move |effects| {
        if open {
            effects.apply(showing.set(true));
            effects.apply(moving.play(Steps::new().spring_to(1.0, Feel::SMOOTH)));
        } else {
            effects.apply(moving.play(Steps::new().spring_to(0.0, Feel::SMOOTH).then(showing.set(false))));
        }
    });

    let on_change = props.on_change.clone();
    let from = *held_at.get();
    let pulled = along.clone();
    let (hold, show, release) = (held_at.setter(), shown.setter(), let_go.setter());
    let follow = move |swipe: &Swipe| {
        let by = |moved: f32| moved * sign / size;
        let start = if swipe.phase == SwipePhase::Began { pulled.get() } else { from };
        let held = matches!(swipe.phase, SwipePhase::Began | SwipePhase::Moved);
        let lands = start + by(swipe.heading()) > 0.5;
        let put = pulled.set((start + by(swipe.moved)).clamp(0.0, 1.0));
        let began = (swipe.phase == SwipePhase::Began).then(|| (hold.set(start), show.set(true)));
        let thrown = pulled.play(Steps::new().from_speed(by(swipe.speed)));
        let ended = (!held).then(|| (release.update(|times| *times += 1), thrown));
        let changed = (swipe.phase == SwipePhase::Ended && lands != open).then(|| on_change.call(lands));
        ((began, held.then_some(put)), (ended, changed))
    };

    let shift = move |along: f32| {
        let away = (along.min(1.0) - 1.0) * size * sign;
        let translate = if across { Point::new(away, 0.0) } else { Point::new(0.0, away) };
        Transform { translate, ..Transform::default() }
    };
    let shown = open || *shown.get();
    let drawer = shown.then(|| {
        let (color, offset, blur) = shadow(&theme);
        let sized = column()
            .key(&*props.name)
            .role(Role::Dialog)
            .label(props.label.to_string())
            .background(theme.surface)
            .soft_shadow(color, offset, blur)
            .blocks_pointer(true)
            .motion(along.motion(shift))
            .child(panel.clone().expand(1));
        let sized = if across {
            sized.width(size).height(Length::Fill(1.0))
        } else {
            sized.height(size).width(Length::Fill(1.0))
        };
        let sized = if open { sized.focus_scope().on_dismiss(props.on_change.call(false)) } else { sized };
        let shade = column()
            .fill()
            .background(Color::BLACK)
            .motion(along.motion(|along| Transform { opacity: along.clamp(0.0, 1.0) * SHADE, ..Transform::default() }))
            .blocks_pointer(open);
        let place = match props.edge {
            Edge::Left | Edge::Top => Justify::Start,
            Edge::Right | Edge::Bottom => Justify::End,
        };
        let at = if across { guipui::element::row() } else { column() };
        stack().fill().child(shade).child(at.fill().justify(place).align(Align::Stretch).child(sized))
    });

    let page = stack().fill().clip().on_edge_swipe(props.edge, REACH, follow.clone()).child(page.clone()).child(drawer);
    if shown { page.on_swipe(back, follow) } else { page }
}

/// `page` with `panel` waiting at one side of it, over which it slides when `open`. A finger can pull it out from the
/// edge and push it back, and Escape or pressing outside closes it. Give the page a button for it too.
pub fn drawer<M: Clone + Send + Sync + 'static>(
    props: DrawerProps<M>,
    panel: Element<M>,
    page: Element<M>,
) -> Element<M> {
    component(render::<M>, Whole { props, panel, page })
}
