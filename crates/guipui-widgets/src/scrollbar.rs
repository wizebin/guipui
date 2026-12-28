//! A scrollbar for what an application scrolls itself. Whatever scrolls by itself has one already.

use std::sync::Arc;

use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, painted, stack};
use guipui::event::{PointerEvent, PointerPhase};
use guipui::geometry::{Axis, Rect};
use guipui::paint::Color;
use guipui::paint::canvas::Painter;
use guipui::style::Length;

use crate::theme::theme;

const THICKNESS: f32 = 12.0;
const INSET: f32 = 3.0;
const SHORTEST: f32 = 24.0;

/// Begin with `ScrollbarProps::new`, and change what should be different.
/// Lengths are in whatever the application counts by: pixels, rows or bytes.
pub struct ScrollbarProps<M> {
    pub name: Arc<str>,
    pub axis: Axis,
    /// How far along what's in view starts.
    pub offset: f64,
    /// How much is in view.
    pub view: f64,
    /// How much there is in all.
    pub content: f64,
    /// Told the offset it's dragged to, which the application then gives back as `offset`.
    pub on_scrolled: Callback<f64, M>,
}

impl<M> ScrollbarProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        axis: Axis,
        offset: f64,
        view: f64,
        content: f64,
        on_scrolled: Callback<f64, M>,
    ) -> ScrollbarProps<M> {
        ScrollbarProps { name: name.into(), axis, offset, view, content, on_scrolled }
    }
}

impl<M> Clone for ScrollbarProps<M> {
    fn clone(&self) -> ScrollbarProps<M> {
        ScrollbarProps { name: self.name.clone(), on_scrolled: self.on_scrolled.clone(), ..*self }
    }
}

impl<M> PartialEq for ScrollbarProps<M> {
    fn eq(&self, other: &ScrollbarProps<M>) -> bool {
        self.name == other.name
            && self.axis == other.axis
            && self.offset == other.offset
            && self.view == other.view
            && self.content == other.content
            && self.on_scrolled == other.on_scrolled
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Scrolled {
    axis: Axis,
    offset: f64,
    view: f64,
    content: f64,
}

impl Scrolled {
    fn most(&self) -> f64 {
        (self.content - self.view).max(0.0)
    }

    /// Where the thumb starts on a track this long, and how long it is.
    fn thumb(&self, track: f32) -> (f32, f32) {
        let length = (f64::from(track) * self.view / self.content) as f32;
        let length = length.max(SHORTEST).min(track);
        let along = (self.offset / self.most()).clamp(0.0, 1.0) as f32;
        ((track - length) * along, length)
    }

    /// The offset that puts the thumb there.
    fn offset_at(&self, start: f32, track: f32) -> f64 {
        let room = track - self.thumb(track).1;
        if room <= 0.0 { 0.0 } else { f64::from((start / room).clamp(0.0, 1.0)) * self.most() }
    }
}

fn paint(painter: &mut Painter, (scrolled, color): &(Scrolled, Color)) {
    let size = painter.size();
    let (start, length) = scrolled.thumb(scrolled.axis.main(size));
    let across = scrolled.axis.cross(size) - INSET * 2.0;
    let thumb = match scrolled.axis {
        Axis::Horizontal => Rect::new(start, INSET, length, across),
        Axis::Vertical => Rect::new(INSET, start, across, length),
    };
    painter.rect(thumb, across * 0.5, *color);
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &ScrollbarProps<M>) -> Element<M> {
    let theme = theme(cx);
    let held = cx.state("held", || None::<f32>);
    let over = cx.state("over", || false);
    let ScrollbarProps { axis, offset, view, content, .. } = *props;
    let scrolled = Scrolled { axis, offset, view, content };
    let (hold, holding, warm) = (held.setter(), *held.get(), over.setter());
    let on_scrolled = props.on_scrolled.clone();
    let follow = move |event: &PointerEvent| {
        let (at, track) = (axis.of(event.local), axis.main(event.size));
        let (start, length) = scrolled.thumb(track);
        match (event.phase, holding) {
            (PointerPhase::Down, _) => {
                // A press beside the thumb brings the middle of it there.
                let on_thumb = (start..start + length).contains(&at);
                let grip = if on_thumb { at - start } else { length * 0.5 };
                let to = (!on_thumb).then(|| on_scrolled.call(scrolled.offset_at(at - grip, track)));
                Some((hold.set(Some(grip)), to))
            }
            (PointerPhase::Move, Some(grip)) => {
                Some((hold.set(Some(grip)), Some(on_scrolled.call(scrolled.offset_at(at - grip, track)))))
            }
            (PointerPhase::Up, _) => Some((hold.set(None), None)),
            _ => None,
        }
    };
    let bar = match axis {
        Axis::Horizontal => stack().height(THICKNESS).width(Length::Fill(1.0)),
        Axis::Vertical => stack().width(THICKNESS).height(Length::Fill(1.0)),
    };
    let bar = bar.key(&*props.name).shrink(0).decorative();
    if scrolled.most() <= 0.0 {
        return bar;
    }
    let color = theme.muted.with_alpha(if holding.is_some() || *over.get() { 0.8 } else { 0.45 });
    bar.on_hover(move |on| warm.set(on)).on_pointer(follow).child(painted((scrolled, color), paint).fill())
}

/// Takes its place along an edge, and leaves it empty while everything's in view.
pub fn scrollbar<M: Clone + Send + Sync + 'static>(props: ScrollbarProps<M>) -> Element<M> {
    component(render::<M>, props)
}
