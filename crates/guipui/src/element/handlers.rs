//! What an element does when something happens to it.

use std::sync::Arc;

use crate::command::Command;
use crate::component::{Action, Mapping};
use crate::element::Replaced;
use crate::event::{
    CellEvent, Direction, FilesOver, ItemEnd, ItemOver, Key, KeyChange, Pinch, PointerButton, PointerEvent,
    ScrollEvent, Shortcut, Swipe, SwipeWay,
};
use crate::file::File;
use crate::geometry::{Edge, Point, Rect};
use crate::native::Data;
use crate::text::commands::SeenKey;
use crate::text::plugin::{Edits, Plugin};
use crate::text::rich::{RichText, Selected};
use crate::ui::layout::ScrollInfo;

pub(crate) type Handler<What, M> = Arc<dyn Fn(&What) -> Action<M> + Send + Sync>;
/// With None once it's gone.
pub(crate) type Over<What, M> = Arc<dyn Fn(Option<&What>) -> Action<M> + Send + Sync>;
/// What it answers None to goes on to whatever is around it.
pub(crate) type Offered<What, M> = Arc<dyn Fn(&What) -> Option<Action<M>> + Send + Sync>;
type Received<M> = Arc<dyn Fn(&[File], &FilesOver) -> Action<M> + Send + Sync>;
type Carries = Arc<dyn Fn() -> Vec<File> + Send + Sync>;

#[derive(Clone)]
pub struct NamedAction<M> {
    pub name: Arc<str>,
    pub description: Arc<str>,
    pub action: Action<M>,
}

#[derive(Clone)]
pub(crate) struct Swiper<M> {
    pub(crate) way: SwipeWay,
    /// Only from this near to that side.
    pub(crate) from: Option<(Edge, f32)>,
    pub(crate) follow: Handler<Swipe, M>,
}

/// Each has its type, and how one put on a component goes together with one that the component has itself.
macro_rules! handlers {
    ($($name:ident: $kind:ty, $join:ident;)+) => {
        #[derive(Clone)]
        pub struct Handlers<M> {
            $(pub(crate) $name: $kind,)+
        }

        impl<M> Default for Handlers<M> {
            fn default() -> Handlers<M> {
                Handlers { $($name: Default::default(),)+ }
            }
        }

        impl<M: 'static> Handlers<M> {
            pub(crate) fn over(self, inner: Handlers<M>) -> Handlers<M> {
                Handlers { $($name: $join(self.$name, inner.$name),)+ }
            }
        }

        impl<M: Clone + Send + Sync + 'static> Handlers<M> {
            pub(crate) fn mapped<N: Clone + Send + Sync + 'static>(self, map: &Mapping<M, N>) -> Handlers<N> {
                Handlers { $($name: self.$name.mapped(map),)+ }
            }
        }
    };
}

handlers! {
    press: Option<Action<M>>, outer;
    let_go: Option<Action<M>>, outer;
    double: Option<Action<M>>, outer;
    rest: Option<Action<M>>, outer;
    back: Option<Action<M>>, outer;
    submit: Option<Action<M>>, outer;
    dismiss: Option<Action<M>>, outer;
    appear: Option<(f32, Action<M>)>, outer;
    pointer: Option<Handler<PointerEvent, M>>, outer;
    track: Option<Handler<PointerEvent, M>>, outer;
    pinch: Option<Handler<Pinch, M>>, outer;
    cells: Option<Handler<CellEvent, M>>, outer;
    scroll: Option<Handler<ScrollEvent, M>>, outer_first;
    context: Option<Handler<Point, M>>, outer_first;
    nav: Option<Offered<Direction, M>>, outer_first;
    key: Option<Offered<Key, M>>, outer_first;
    key_change: Option<Handler<KeyChange, M>>, outer;
    keys: Option<Handler<SeenKey, M>>, outer;
    shortcut: Option<Handler<Shortcut, M>>, outer;
    hover: Option<Handler<bool, M>>, both;
    focus: Option<Handler<bool, M>>, both;
    own_focus: Option<Handler<bool, M>>, both;
    placed: Option<Handler<Rect, M>>, both;
    scrolled: Option<Handler<ScrollInfo, M>>, both;
    files_over: Option<Over<FilesOver, M>>, both;
    drop: Option<Received<M>>, outer;
    carry: Option<Carries>, outer;
    item: Option<Arc<str>>, outer;
    item_lifted: Option<Handler<bool, M>>, outer;
    item_let_go: Option<Handler<ItemEnd, M>>, outer;
    item_over: Option<Over<ItemOver, M>>, outer;
    item_drop: Option<Handler<ItemOver, M>>, outer;
    text: Option<Handler<str, M>>, outer;
    change: Option<Handler<str, M>>, outer;
    compose: Option<Handler<str, M>>, outer;
    paste: Option<Handler<str, M>>, outer;
    link: Option<Handler<str, M>>, outer;
    edited: Option<Handler<Edits, M>>, outer;
    rich: Option<Handler<RichText, M>>, outer;
    selected: Option<Handler<Selected, M>>, outer;
    replaced: Option<Handler<Replaced, M>>, outer;
    adjust: Option<Handler<f32, M>>, outer;
    buttons: Vec<(PointerButton, Handler<PointerEvent, M>)>, together;
    swipes: Vec<Swiper<M>>, together;
    shortcuts: Vec<(Shortcut, Action<M>)>, together;
    actions: Vec<NamedAction<M>>, together;
    commands: Vec<Command<M>>, together;
    plugins: Vec<Plugin>, together;
    told: Vec<(Arc<str>, Handler<Data, M>)>, together;
}

fn outer<Heard>(outer: Option<Heard>, inner: Option<Heard>) -> Option<Heard> {
    outer.or(inner)
}

/// Of what only tells of something.
fn both<Heard: Joins>(outer: Option<Heard>, inner: Option<Heard>) -> Option<Heard> {
    match (outer, inner) {
        (Some(outer), Some(inner)) => Some(outer.and(inner)),
        (outer, inner) => outer.or(inner),
    }
}

/// Of what can be left alone, which the inner one hears if it is.
fn outer_first<Heard: Defers>(outer: Option<Heard>, inner: Option<Heard>) -> Option<Heard> {
    match (outer, inner) {
        (Some(outer), Some(inner)) => Some(outer.or(inner)),
        (outer, inner) => outer.or(inner),
    }
}

fn together<Heard>(outer: Vec<Heard>, inner: Vec<Heard>) -> Vec<Heard> {
    outer.into_iter().chain(inner).collect()
}

trait Joins {
    fn and(self, inner: Self) -> Self;
}

trait Defers {
    fn or(self, inner: Self) -> Self;
}

/// Something that has messages in it, or has none and is the same whatever they are.
trait Tells<M, N> {
    type Mapped;

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped;
}

macro_rules! the_same {
    ($($what:ty),+) => {
        $(
            impl<M, N> Tells<M, N> for $what {
                type Mapped = $what;

                fn mapped(self, _: &Mapping<M, N>) -> Self::Mapped {
                    self
                }
            }
        )+
    };
}

the_same!(Carries, Arc<str>, Plugin);

impl<What: ?Sized + 'static, M: 'static> Joins for Handler<What, M> {
    fn and(self, inner: Self) -> Self {
        Arc::new(move |what: &What| Action::Batch(vec![inner(what), self(what)]))
    }
}

impl<What: ?Sized + 'static, M: 'static> Defers for Handler<What, M> {
    fn or(self, inner: Self) -> Self {
        Arc::new(move |what: &What| self(what).or_else(|| inner(what)))
    }
}

impl<What: ?Sized + 'static, M: Send + Sync + 'static, N: 'static> Tells<M, N> for Handler<What, M> {
    type Mapped = Handler<What, N>;

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped {
        let map = map.clone();
        Arc::new(move |what: &What| self(what).mapped(&map))
    }
}

impl<What: 'static, M: 'static> Defers for Offered<What, M> {
    fn or(self, inner: Self) -> Self {
        Arc::new(move |what: &What| self(what).or_else(|| inner(what)))
    }
}

impl<What: 'static, M: Send + Sync + 'static, N: 'static> Tells<M, N> for Offered<What, M> {
    type Mapped = Offered<What, N>;

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped {
        let map = map.clone();
        Arc::new(move |what: &What| self(what).map(|action| action.mapped(&map)))
    }
}

impl<What: 'static, M: 'static> Joins for Over<What, M> {
    fn and(self, inner: Self) -> Self {
        Arc::new(move |what: Option<&What>| Action::Batch(vec![inner(what), self(what)]))
    }
}

impl<What: 'static, M: Send + Sync + 'static, N: 'static> Tells<M, N> for Over<What, M> {
    type Mapped = Over<What, N>;

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped {
        let map = map.clone();
        Arc::new(move |what: Option<&What>| self(what).mapped(&map))
    }
}

impl<M: Send + Sync + 'static, N: 'static> Tells<M, N> for Received<M> {
    type Mapped = Received<N>;

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped {
        let map = map.clone();
        Arc::new(move |files: &[File], over: &FilesOver| self(files, over).mapped(&map))
    }
}

impl<M: Send + Sync + 'static, N: 'static> Tells<M, N> for Action<M> {
    type Mapped = Action<N>;

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped {
        self.mapped(map)
    }
}

impl<M: Send + Sync + 'static, N: 'static> Tells<M, N> for NamedAction<M> {
    type Mapped = NamedAction<N>;

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped {
        NamedAction { name: self.name, description: self.description, action: self.action.mapped(map) }
    }
}

impl<M: Clone + Send + Sync + 'static, N: 'static> Tells<M, N> for Command<M> {
    type Mapped = Command<N>;

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped {
        self.mapped(map)
    }
}

impl<M: Send + Sync + 'static, N: 'static> Tells<M, N> for Swiper<M> {
    type Mapped = Swiper<N>;

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped {
        Swiper { way: self.way, from: self.from, follow: self.follow.mapped(map) }
    }
}

impl<M, N, Of, Heard: Tells<M, N>> Tells<M, N> for (Of, Heard) {
    type Mapped = (Of, Heard::Mapped);

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped {
        (self.0, self.1.mapped(map))
    }
}

impl<M, N, Heard: Tells<M, N>> Tells<M, N> for Option<Heard> {
    type Mapped = Option<Heard::Mapped>;

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped {
        self.map(|heard| heard.mapped(map))
    }
}

impl<M, N, Heard: Tells<M, N>> Tells<M, N> for Vec<Heard> {
    type Mapped = Vec<Heard::Mapped>;

    fn mapped(self, map: &Mapping<M, N>) -> Self::Mapped {
        self.into_iter().map(|heard| heard.mapped(map)).collect()
    }
}
