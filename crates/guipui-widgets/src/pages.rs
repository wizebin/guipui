//! Pages side by side that a finger goes between, for tabs and the like. This is only how they behave: the pages, the
//! tabs and whatever marks the one that's open are your own elements.

use guipui::animation::{Animated, Feel, Steps};
use guipui::component::{Callback, Cx, State};
use guipui::element::{Element, stack};
use guipui::event::{Swipe, SwipePhase, SwipeWay};
use guipui::geometry::{Point, Size};
use guipui::paint::{Pose, Transform};

/// How much of a pull past the first or the last is followed.
const RESISTS: f32 = 0.3;

/// Begin with `PagesProps::new`, and change what should be different.
pub struct PagesProps<M> {
    /// Which is open.
    pub open: usize,
    pub count: usize,
    /// Told which should be, once a finger has gone there. They go back if it's still another that's open after.
    pub on_change: Callback<usize, M>,
    pub feel: Feel,
}

impl<M> PagesProps<M> {
    pub fn new(open: usize, count: usize, on_change: Callback<usize, M>) -> PagesProps<M> {
        PagesProps { open, count, on_change, feel: Feel { stiffness: 260.0, damping: 28.0 } }
    }
}

pub struct Pages<M> {
    props: PagesProps<M>,
    along: Animated,
    held_at: State<f32>,
    let_go: State<u32>,
    left: State<usize>,
}

/// Has the component's pages go to the one that's open, whether a finger or anything else opened it. One for a component.
pub fn pages<M>(cx: &mut Cx, props: PagesProps<M>) -> Pages<M> {
    let along = cx.animated("pages along", props.open as f32);
    let held_at = cx.state("pages held at", || 0.0_f32);
    let let_go = cx.state("pages let go", || 0_u32);
    let left = cx.state("page left", || props.open);
    let (open, feel, moving, leave) = (props.open, props.feel, along.clone(), left.setter());
    cx.effect("pages go", (open, *let_go.get()), move |effects| {
        effects.apply(moving.play(Steps::new().spring_to(open as f32, feel).then(leave.set(open))));
    });
    Pages { props, along, held_at, let_go, left }
}

impl<M: Clone + Send + Sync + 'static> Pages<M> {
    /// What a finger swipes, and cuts the pages to its own shape. Everything on it can still be pressed, and scrolled up
    /// and down.
    pub fn swiped(&self, around: Element<M>) -> Element<M> {
        let (open, last) = (self.props.open, self.props.count.saturating_sub(1));
        let (along, on_change) = (self.along.clone(), self.props.on_change.clone());
        let (from, hold, release) = (*self.held_at.get(), self.held_at.setter(), self.let_go.setter());
        around.clip().on_swipe(SwipeWay::Sideways, move |swipe: &Swipe| {
            let width = swipe.size.width.max(1.0);
            let start = if swipe.phase == SwipePhase::Began { along.get() } else { from };
            let held = matches!(swipe.phase, SwipePhase::Began | SwipePhase::Moved);
            let pulled = start - swipe.moved / width;
            let within = pulled.clamp(0.0, last as f32);
            let began = (swipe.phase == SwipePhase::Began).then(|| hold.set(start));
            let put = held.then(|| along.set(within + (pulled - within) * RESISTS));
            let thrown = along.play(Steps::new().from_speed(-swipe.speed / width));
            let ended = (!held).then(|| (release.update(|times| *times += 1), thrown));
            let heading = (start - swipe.heading() / width).round().max(0.0) as usize;
            let next = heading.clamp(open.saturating_sub(1), (open + 1).min(last));
            let changed = (swipe.phase == SwipePhase::Ended && next != open).then(|| on_change.call(next));
            ((began, put), (ended, changed))
        })
    }

    /// One of the pages, filling what they're in. All but the open one are kept from the pointer, the focus and screen
    /// readers.
    pub fn page(&self, place: usize, page: Element<M>) -> Element<M> {
        self.page_by(place, page, |away, size| Transform {
            translate: Point::new(away * size.width, 0.0),
            ..Transform::default()
        })
    }

    /// As `page`, with a way of your own to come and go. `look` is given how far it is from being the one in sight, so 0
    /// there, 1 when it's the next and -1 when it's the last, and its size.
    pub fn page_by(
        &self,
        place: usize,
        page: Element<M>,
        look: impl Fn(f32, Size) -> Transform + Send + Sync + 'static,
    ) -> Element<M> {
        let along = self.along.clone();
        let page = stack().fill().child(page).motion(move |input| Pose {
            transform: look(place as f32 - along.get(), input.size),
            settled: !along.is_moving(),
        });
        if place == self.props.open { page } else { page.disabled(true).disabled_look(|paint| paint).decorative() }
    }

    /// Which is in sight, and between two of them as they move: 1.5 is half way from the second to the third. For
    /// `.motion(pages.along().motion(..))` on what marks the open tab.
    pub fn along(&self) -> &Animated {
        &self.along
    }

    /// Whether it could come into sight before there's another chance to ask. The rest needn't be made.
    pub fn is_near(&self, place: usize) -> bool {
        let (open, left) = (self.props.open, *self.left.get());
        place + 1 >= open.min(left) && place <= open.max(left) + 1
    }
}
