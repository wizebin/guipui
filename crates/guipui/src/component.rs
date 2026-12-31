//! Parts with state of their own, what they're given in `Cx`, and what handlers do.

use std::any::{Any, TypeId};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use crate::animation::Animated;
use crate::element::Element;
use crate::element::handlers::Handler;
use crate::geometry::{Insets, Rect, Size};
use crate::id::NodeId;
use crate::platform::Preferences;
use crate::style::Number;
use crate::text::commands::TextCommand;
use crate::text::rich::Restyle;
use crate::ui::layout::Place;
use crate::ui::wishes::Wish;

/// A change to a component's state, for a handler, a timer or `Proxy::apply`. Nothing changes until one of them has it.
#[derive(Clone)]
#[must_use = "an update does nothing until it's given to a handler, a timer or a Proxy"]
pub struct Update(Arc<dyn Fn(&mut States) + Send + Sync>);

/// One that changes nothing.
impl Default for Update {
    fn default() -> Update {
        Update::new(|_| {})
    }
}

/// Only equal to its own clones.
impl PartialEq for Update {
    fn eq(&self, other: &Update) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for Update {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Update")
    }
}

impl Update {
    pub(crate) fn new(change: impl Fn(&mut States) + Send + Sync + 'static) -> Update {
        Update(Arc::new(change))
    }

    pub(crate) fn make(&self, states: &mut States) {
        (self.0)(states);
    }
}

#[derive(Clone)]
pub struct SideEffect(pub Arc<dyn Fn() + Send + Sync>);

#[non_exhaustive]
pub enum Action<M> {
    Send(M),
    Compute(Arc<dyn Fn() -> M + Send + Sync>),
    Update(Update),
    SideEffect(SideEffect),
    Batch(Vec<Action<M>>),
    /// Does whatever the handler says for these words, asking it only once it's to be done.
    Told(Handler<str, M>, Arc<str>),
    Copy(Arc<str>),
    /// Copies what this gives, asking it only once it's to be done.
    CopyMade(Arc<dyn Fn() -> String + Send + Sync>),
    /// Moves the focus or the view, once whatever else was done shows.
    Wish(Wish),
    Text(TextCommand),
    Restyle(Restyle),
    /// Does nothing, though it was heard, so that what's around it isn't asked.
    Heard,
    /// Leaves it to what's around it.
    Nothing,
}

/// Copies text, from anything that can be pressed.
pub fn copy<M>(text: impl Into<Arc<str>>) -> Action<M> {
    Action::Copy(text.into())
}

/// Copies text that's only worked out once it's asked for, for what's long or takes a while to write.
pub fn copy_with<M>(make: impl Fn() -> String + Send + Sync + 'static) -> Action<M> {
    Action::CopyMade(Arc::new(make))
}

/// Gives the focus to what has this key, even if it's only about to be shown by what's done along with this.
pub fn focus_key<M>(key: impl Into<String>) -> Action<M> {
    Action::Wish(Wish::Focus(key.into()))
}

/// Scrolls whatever the element with this key is in, until it's in view.
pub fn bring_into_view<M>(key: impl Into<String>) -> Action<M> {
    Action::Wish(Wish::Show(key.into()))
}

/// Scrolls the grid with this key both ways, until a cell of it is in view.
pub fn scroll_to_cell<M>(key: impl Into<String>, row: usize, column: usize) -> Action<M> {
    Action::Wish(Wish::Cell(key.into(), row, column))
}

/// Scrolls the list or grid with this key until a row of it is in view.
pub fn scroll_to_row<M>(key: impl Into<String>, row: usize) -> Action<M> {
    Action::Wish(Wish::Row(key.into(), row))
}

impl<M: Clone> Clone for Action<M> {
    fn clone(&self) -> Action<M> {
        match self {
            Action::Send(message) => Action::Send(message.clone()),
            Action::Compute(compute) => Action::Compute(compute.clone()),
            Action::Update(update) => Action::Update(update.clone()),
            Action::SideEffect(effect) => Action::SideEffect(effect.clone()),
            Action::Batch(actions) => Action::Batch(actions.clone()),
            Action::Told(told, words) => Action::Told(told.clone(), words.clone()),
            Action::Copy(text) => Action::Copy(text.clone()),
            Action::CopyMade(make) => Action::CopyMade(make.clone()),
            Action::Wish(wish) => Action::Wish(wish.clone()),
            Action::Text(command) => Action::Text(*command),
            Action::Restyle(change) => Action::Restyle(change.clone()),
            Action::Heard => Action::Heard,
            Action::Nothing => Action::Nothing,
        }
    }
}

/// How a component's messages become its parent's.
pub(crate) struct Mapping<M, N> {
    map: Arc<dyn Fn(M) -> N + Send + Sync>,
    /// What it is, for one that holds nothing: any other like it does the same.
    plain: Option<TypeId>,
}

impl<M, N> Clone for Mapping<M, N> {
    fn clone(&self) -> Mapping<M, N> {
        Mapping { map: self.map.clone(), plain: self.plain }
    }
}

impl<M, N> Mapping<M, N> {
    pub(crate) fn new<Map: Fn(M) -> N + Send + Sync + 'static>(map: Map) -> Mapping<M, N> {
        Mapping { map: Arc::new(map), plain: (size_of::<Map>() == 0).then(TypeId::of::<Map>) }
    }

    pub(crate) fn message(&self, message: M) -> N {
        (self.map)(message)
    }

    fn same(&self, other: &Mapping<M, N>) -> bool {
        Arc::ptr_eq(&self.map, &other.map) || (self.plain.is_some() && self.plain == other.plain)
    }
}

impl<M> Action<M> {
    pub(crate) fn moves_focus(&self) -> bool {
        match self {
            Action::Wish(wish) => matches!(wish, Wish::Focus(_)),
            Action::Batch(actions) => actions.iter().any(Action::moves_focus),
            _ => false,
        }
    }

    pub(crate) fn is_nothing(&self) -> bool {
        match self {
            Action::Nothing => true,
            Action::Batch(actions) => actions.iter().all(Action::is_nothing),
            _ => false,
        }
    }

    pub(crate) fn or_else(self, other: impl FnOnce() -> Action<M>) -> Action<M> {
        if self.is_nothing() { other() } else { self }
    }
}

impl<M: Send + Sync + 'static> Action<M> {
    pub fn map<N: 'static>(self, map: impl Fn(M) -> N + Send + Sync + 'static) -> Action<N> {
        self.mapped(&Mapping::new(map))
    }

    pub(crate) fn mapped<N: 'static>(self, map: &Mapping<M, N>) -> Action<N> {
        let map = map.clone();
        match self {
            Action::Send(message) => Action::Send(map.message(message)),
            Action::Compute(compute) => Action::Compute(Arc::new(move || map.message(compute()))),
            Action::Update(update) => Action::Update(update),
            Action::SideEffect(effect) => Action::SideEffect(effect),
            Action::Batch(actions) => Action::Batch(actions.into_iter().map(|action| action.mapped(&map)).collect()),
            Action::Told(told, words) => Action::Told(Arc::new(move |words| told(words).mapped(&map)), words),
            Action::Copy(text) => Action::Copy(text),
            Action::CopyMade(make) => Action::CopyMade(make),
            Action::Wish(wish) => Action::Wish(wish),
            Action::Text(command) => Action::Text(command),
            Action::Restyle(change) => Action::Restyle(change),
            Action::Heard => Action::Heard,
            Action::Nothing => Action::Nothing,
        }
    }
}

/// Sends to something outside the interface, as a handler does. Two are equal only if one is a copy of the other.
pub struct Emitter<T>(Arc<dyn Fn(T) + Send + Sync>);

impl<T> Clone for Emitter<T> {
    fn clone(&self) -> Emitter<T> {
        Emitter(self.0.clone())
    }
}

impl<T> PartialEq for Emitter<T> {
    fn eq(&self, other: &Emitter<T>) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> std::fmt::Debug for Emitter<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Emitter")
    }
}

impl<T: Clone + Send + Sync + 'static> Emitter<T> {
    pub fn new(sink: impl Fn(T) + Send + Sync + 'static) -> Emitter<T> {
        Emitter(Arc::new(sink))
    }

    pub fn send(&self, value: T) {
        (self.0)(value);
    }

    /// For a handler: sends it when that happens.
    pub fn emit(&self, value: T) -> SideEffect {
        let sink = self.0.clone();
        SideEffect(Arc::new(move || sink(value.clone())))
    }
}

impl<T: Clone + Send + Sync + 'static> From<std::sync::mpsc::Sender<T>> for Emitter<T> {
    fn from(sender: std::sync::mpsc::Sender<T>) -> Emitter<T> {
        // A dropped listener has nothing to hear.
        Emitter::new(move |value| sender.send(value).unwrap_or(()))
    }
}

pub struct Message;
pub struct Local;
pub struct Computed;
pub struct Effected;
pub struct OnText;
pub struct OnStyle;

/// What a handler does: a message, a component's `Update`, a `SideEffect`, a `Copy`, a pair of these, or an `Option`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't something a handler can do",
    label = "give a message, or what a component's `cx` or state gave",
    note = "a handler that does nothing gives `None::<Message>`, of the application's own message, or is left out",
    note = "a function of no arguments is run as it's done, and has to give a message"
)]
pub trait IntoAction<M, Marker> {
    fn into_action(self) -> Action<M>;
}

impl<M> IntoAction<M, Message> for M {
    fn into_action(self) -> Action<M> {
        Action::Send(self)
    }
}

impl<M> IntoAction<M, Local> for Update {
    fn into_action(self) -> Action<M> {
        Action::Update(self)
    }
}

impl<M, F: Fn() -> M + Send + Sync + 'static> IntoAction<M, Computed> for F {
    fn into_action(self) -> Action<M> {
        Action::Compute(Arc::new(self))
    }
}

impl<M> IntoAction<M, Effected> for SideEffect {
    fn into_action(self) -> Action<M> {
        Action::SideEffect(self)
    }
}

impl<M> IntoAction<M, OnText> for TextCommand {
    fn into_action(self) -> Action<M> {
        Action::Text(self)
    }
}

impl<M> IntoAction<M, OnStyle> for Restyle {
    fn into_action(self) -> Action<M> {
        Action::Restyle(self)
    }
}

impl<M, First, Second, FirstMarker, SecondMarker> IntoAction<M, (FirstMarker, SecondMarker)> for (First, Second)
where
    First: IntoAction<M, FirstMarker>,
    Second: IntoAction<M, SecondMarker>,
{
    fn into_action(self) -> Action<M> {
        match (self.0.into_action(), self.1.into_action()) {
            (Action::Nothing, other) | (other, Action::Nothing) => other,
            (first, second) => Action::Batch(vec![first, second]),
        }
    }
}

pub struct Maybe<Marker>(Marker);

impl<M, Inner: IntoAction<M, Marker>, Marker> IntoAction<M, Maybe<Marker>> for Option<Inner> {
    fn into_action(self) -> Action<M> {
        self.map_or(Action::Nothing, IntoAction::into_action)
    }
}

pub struct Ready;

impl<M> IntoAction<M, Ready> for Action<M> {
    fn into_action(self) -> Action<M> {
        self
    }
}

fn same_value<T: PartialEq + 'static>(first: &dyn Any, second: &dyn Any) -> bool {
    match (first.downcast_ref::<T>(), second.downcast_ref::<T>()) {
        (Some(first), Some(second)) => first == second,
        _ => false,
    }
}

#[derive(Clone)]
pub struct Provided {
    kind: TypeId,
    value: Arc<dyn Any + Send + Sync>,
    same: fn(&dyn Any, &dyn Any) -> bool,
}

impl Provided {
    pub fn new<T: PartialEq + Send + Sync + 'static>(value: T) -> Provided {
        Provided { kind: TypeId::of::<T>(), value: Arc::new(value), same: same_value::<T> }
    }

    pub(crate) fn kind(&self) -> TypeId {
        self.kind
    }

    pub(crate) fn same_as(&self, other: &Provided) -> bool {
        self.kind == other.kind && (self.same)(&*self.value, &*other.value)
    }
}

#[derive(Clone)]
pub enum Task {
    Update(Update),
    SideEffect(SideEffect),
}

impl From<Update> for Task {
    fn from(update: Update) -> Task {
        Task::Update(update)
    }
}

impl From<SideEffect> for Task {
    fn from(effect: SideEffect) -> Task {
        Task::SideEffect(effect)
    }
}

type Cleanup = Box<dyn FnOnce() + Send + Sync>;

/// What an effect can set going.
#[derive(Default)]
pub struct Effects {
    updates: Vec<Update>,
    timers: Vec<(f32, Task)>,
    cleanups: Vec<Cleanup>,
}

impl Effects {
    pub fn apply(&mut self, update: Update) {
        self.updates.push(update);
    }

    /// Forgotten if the effect runs again first, or the component goes.
    pub fn after(&mut self, seconds: impl Number, task: impl Into<Task>) {
        self.timers.push((seconds.to_f32(), task.into()));
    }

    /// Done before the effect runs again, and as the component goes.
    pub fn cleanup(&mut self, undo: impl FnOnce() + Send + Sync + 'static) {
        self.cleanups.push(Box::new(undo));
    }
}

struct Pending {
    owner: NodeId,
    name: &'static str,
    deps: Box<dyn Any + Send + Sync>,
    same: fn(&dyn Any, &dyn Any) -> bool,
    run: Box<dyn FnOnce(&mut Effects) + Send + Sync>,
}

struct Running {
    deps: Box<dyn Any + Send + Sync>,
    cleanups: Vec<Cleanup>,
    timers: Vec<u64>,
}

struct Timer {
    id: u64,
    due: f64,
    /// There was a frame since it was set, so time spent idle counts.
    settled: bool,
    task: Task,
}

type Values = HashMap<(&'static str, TypeId), Box<dyn Any + Send + Sync>>;

#[derive(Default)]
pub struct States {
    values: HashMap<NodeId, Values>,
    animated: HashMap<NodeId, HashMap<&'static str, Vec<Animated>>>,
    /// How large each was as its component was rendered.
    measured: HashMap<NodeId, HashMap<&'static str, (Place, Size)>>,
    dirty: HashSet<NodeId>,
    pending: Vec<Pending>,
    effects: HashMap<NodeId, HashMap<&'static str, Running>>,
    timers: Vec<Timer>,
    timer_ids: u64,
    now: f64,
    rendered: HashSet<NodeId>,
    /// To a tree that's made only to be compared, which mustn't end anything.
    lent: bool,
    /// Who had any as it was lent.
    known: HashSet<NodeId>,
}

impl States {
    pub fn is_dirty(&self, owner: NodeId) -> bool {
        self.dirty.contains(&owner)
    }

    pub fn any_dirty(&self) -> bool {
        !self.dirty.is_empty()
    }

    pub(crate) fn clean(&mut self, owner: NodeId) {
        self.dirty.remove(&owner);
    }

    pub(crate) fn dirty_owners(&self) -> Vec<NodeId> {
        self.dirty.iter().copied().collect()
    }

    pub(crate) fn forget(&mut self, owner: NodeId) {
        if self.lent {
            return;
        }
        self.values.remove(&owner);
        self.animated.remove(&owner);
        self.measured.remove(&owner);
        self.dirty.remove(&owner);
        if self.rendered.remove(&owner) {
            self.pending.retain(|pending| pending.owner != owner);
        }
        for running in self.effects.remove(&owner).into_iter().flat_map(HashMap::into_values) {
            self.stop(running);
        }
    }

    /// What was waiting stays here, for it to be given back to.
    #[cfg(any(debug_assertions, feature = "testing"))]
    pub(crate) fn lend(&mut self) -> States {
        let mut lent = States { lent: true, ..std::mem::take(self) };
        self.pending = std::mem::take(&mut lent.pending);
        self.rendered = std::mem::take(&mut lent.rendered);
        self.dirty = std::mem::take(&mut lent.dirty);
        let named = lent.animated.keys().chain(lent.measured.keys());
        self.known = lent.values.keys().chain(named).copied().collect();
        lent
    }

    /// Nothing that was rendered in between has its effects run.
    #[cfg(any(debug_assertions, feature = "testing"))]
    pub(crate) fn give_back(&mut self, mut lent: States) {
        let known = std::mem::take(&mut self.known);
        lent.values.retain(|owner, _| known.contains(owner));
        lent.animated.retain(|owner, _| known.contains(owner));
        lent.measured.retain(|owner, _| known.contains(owner));
        lent.lent = false;
        lent.pending = std::mem::take(&mut self.pending);
        lent.rendered = std::mem::take(&mut self.rendered);
        lent.dirty = std::mem::take(&mut self.dirty);
        *self = lent;
    }

    fn stop(&mut self, running: Running) {
        if !running.timers.is_empty() {
            self.timers.retain(|timer| !running.timers.contains(&timer.id));
        }
        for cleanup in running.cleanups {
            cleanup();
        }
    }

    /// Before a render, which declares its effects anew. Those it leaves out are stopped.
    pub(crate) fn renders(&mut self, owner: NodeId) {
        if !self.rendered.insert(owner) {
            self.pending.retain(|pending| pending.owner != owner);
        }
    }

    fn stop_undeclared(&mut self) {
        let rendered = std::mem::take(&mut self.rendered);
        let declared: HashSet<_> = self.pending.iter().map(|pending| (pending.owner, pending.name)).collect();
        let mut gone = Vec::new();
        for owner in rendered {
            let Some(effects) = self.effects.get_mut(&owner) else { continue };
            gone.extend(effects.extract_if(|name, _| !declared.contains(&(owner, *name))));
        }
        for (_, running) in gone {
            self.stop(running);
        }
    }

    /// Once everything has been laid out, has those rendered again that asked for a size that's no longer so.
    pub(crate) fn remeasure(&mut self) {
        for (owner, measured) in &self.measured {
            if measured.values().any(|(place, size)| place.size() != *size) {
                self.dirty.insert(*owner);
            }
        }
    }

    pub(crate) fn touch(&mut self, owner: NodeId) {
        self.dirty.insert(owner);
    }

    pub(crate) fn commit(&mut self) {
        self.stop_undeclared();
        for Pending { owner, name, deps, same, run } in std::mem::take(&mut self.pending) {
            let running = self.effects.entry(owner).or_default();
            if running.get(name).is_some_and(|running| same(&*running.deps, &*deps)) {
                continue;
            }
            if let Some(running) = running.remove(name) {
                self.stop(running);
            }
            let mut effects = Effects::default();
            run(&mut effects);
            let Effects { updates, timers, cleanups } = effects;
            for update in updates {
                update.make(self);
            }
            let timers = timers.into_iter().map(|(seconds, task)| self.schedule(seconds, task)).collect();
            self.effects.entry(owner).or_default().insert(name, Running { deps, cleanups, timers });
        }
    }

    fn animated(&self) -> impl Iterator<Item = &Animated> {
        self.animated.values().flat_map(HashMap::values).flatten()
    }

    fn schedule(&mut self, seconds: f32, task: Task) -> u64 {
        self.timer_ids += 1;
        self.timers.push(Timer { id: self.timer_ids, due: self.now + seconds.max(0.0) as f64, settled: false, task });
        self.timer_ids
    }

    /// Moves whatever is moving, and returns what was to follow.
    pub(crate) fn animate(&self, seconds: f32, less_motion: bool) -> Vec<Task> {
        let mut due = Vec::new();
        self.animated().for_each(|animated| animated.advance(seconds, less_motion, &mut due));
        due
    }

    pub(crate) fn animating(&self) -> bool {
        self.animated().any(Animated::is_moving)
    }

    /// Whether anything has moved since this was last asked.
    pub(crate) fn take_moved(&self) -> bool {
        self.animated().fold(false, |moved, animated| animated.take_undrawn() | moved)
    }

    pub(crate) fn advance(&mut self, now: f64) -> Vec<Task> {
        self.now = now;
        let (mut due, waiting): (Vec<Timer>, Vec<Timer>) =
            std::mem::take(&mut self.timers).into_iter().partition(|timer| timer.due <= now);
        self.timers = waiting;
        due.sort_by(|first, second| first.due.total_cmp(&second.due));
        due.into_iter().map(|timer| timer.task).collect()
    }

    pub(crate) fn waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    pub(crate) fn settle(&mut self) {
        self.timers.iter_mut().for_each(|timer| timer.settled = true);
    }

    pub(crate) fn idle(&mut self, seconds: f64) {
        self.timers.iter_mut().filter(|timer| timer.settled).for_each(|timer| timer.due -= seconds);
    }

    pub(crate) fn next_due(&self) -> Option<f64> {
        self.timers.iter().map(|timer| timer.due - self.now).min_by(f64::total_cmp)
    }

    pub fn modify<T: 'static>(&mut self, owner: NodeId, name: &'static str, change: impl FnOnce(&mut T)) {
        let value = self.values.get_mut(&owner).and_then(|values| values.get_mut(&(name, TypeId::of::<T>())));
        if let Some(value) = value.and_then(|value| value.downcast_mut::<T>()) {
            change(value);
            self.dirty.insert(owner);
        }
    }
}

/// What a component is given to render with.
pub struct Cx<'a> {
    id: NodeId,
    states: &'a mut States,
    contexts: &'a [Provided],
    used: Vec<TypeId>,
}

/// What the interface has to be shown on. `.provide(..)` another for what's inside something that keeps clear of some of it
/// already, or that's made to look like a phone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screen {
    /// Without what the keyboard covers.
    pub size: Size,
    pub safe_area: Insets,
    /// What a phone's clock and camera are over, where it says.
    pub covered: Vec<Rect>,
    /// How tall the keyboard on the screen is, or 0 while there's none.
    pub keyboard: f32,
}

impl<'a> Cx<'a> {
    pub(crate) fn new(id: NodeId, states: &'a mut States, contexts: &'a [Provided]) -> Cx<'a> {
        Cx { id, states, contexts, used: Vec::new() }
    }

    pub(crate) fn into_used(self) -> Vec<TypeId> {
        self.used
    }

    /// The nearest value of this type that something around it was given with `provide`.
    #[doc(alias = "useContext")]
    pub fn context<T: Send + Sync + 'static>(&mut self) -> Option<Arc<T>> {
        let kind = TypeId::of::<T>();
        if !self.used.contains(&kind) {
            self.used.push(kind);
        }
        let provided = self.contexts.iter().rev().find(|provided| provided.kind == kind)?;
        provided.value.clone().downcast::<T>().ok()
    }

    /// The size of the window, or on a phone of what's clear of its clock and camera. An interface that fills the edges has
    /// those in it as well, and `safe_screen` is what's left without them. Whatever asks is rendered again as it changes.
    pub fn screen(&mut self) -> Size {
        self.context::<Screen>().map_or(Size::ZERO, |screen| screen.size)
    }

    /// The size of what's inside `safe_area`, which is what there is to lay a page out in however the window is filled.
    pub fn safe_screen(&mut self) -> Size {
        let (screen, edges) = (self.screen(), self.safe_area());
        Size::new(
            (screen.width - edges.left - edges.right).max(0.0),
            (screen.height - edges.top - edges.bottom).max(0.0),
        )
    }

    /// How far to stay from each edge of the window, for a phone's clock and camera. It's zero unless the interface fills
    /// the edges, as the whole of it stays clear of them otherwise. The keyboard is never in it.
    pub fn safe_area(&mut self) -> Insets {
        self.context::<Screen>().map_or(Insets::ZERO, |screen| screen.safe_area)
    }

    /// All that's known of what this is shown on.
    pub fn whole_screen(&mut self) -> Screen {
        self.context::<Screen>().map_or_else(Screen::default, |screen| (*screen).clone())
    }

    /// What the person has asked of their system. Whatever asks is rendered again as it changes.
    pub fn preferences(&mut self) -> Preferences {
        self.context::<Preferences>().map_or_else(Preferences::default, |preferences| *preferences)
    }

    /// Runs once the interface is up to date: the first time, and whenever `deps` is different.
    #[doc(alias = "useEffect")]
    pub fn effect<Deps: PartialEq + Send + Sync + 'static>(
        &mut self,
        name: &'static str,
        deps: Deps,
        run: impl FnOnce(&mut Effects) + Send + Sync + 'static,
    ) {
        self.states.pending.retain(|pending| (pending.owner, pending.name) != (self.id, name));
        self.states.pending.push(Pending {
            owner: self.id,
            name,
            deps: Box::new(deps),
            same: same_value::<Deps>,
            run: Box::new(run),
        });
    }

    /// Works a value out again only when `deps` is different.
    #[doc(alias = "useMemo")]
    pub fn memo<Deps: PartialEq + Send + Sync + 'static, T: Clone + Send + Sync + 'static>(
        &mut self,
        name: &'static str,
        deps: Deps,
        compute: impl FnOnce() -> T,
    ) -> T {
        let key = (name, TypeId::of::<(Deps, T)>());
        let values = self.states.values.entry(self.id).or_default();
        if let Some((known, value)) = values.get(&key).and_then(|held| held.downcast_ref::<(Deps, T)>())
            && *known == deps
        {
            return value.clone();
        }
        let value = compute();
        values.insert(key, Box::new((deps, value.clone())));
        value
    }

    /// How large an element of this component is, once it's been given the `Place` with `.place_in`, and zero before. It's
    /// rendered again when that changes, so that mustn't in turn change the element's size. While the element isn't shown, it's
    /// what it last was.
    #[doc(alias = "ResizeObserver")]
    pub fn measured(&mut self, name: &'static str) -> (Place, Size) {
        let (place, size) = self.states.measured.entry(self.id).or_default().entry(name).or_default();
        *size = place.size();
        (place.clone(), *size)
    }

    pub fn id(&self) -> NodeId {
        self.id
    }

    /// A number for `.motion(..)` that starts at `start` and moves when it's aimed or played.
    pub fn animated(&mut self, name: &'static str, start: impl Number) -> Animated {
        let start = start.to_f32();
        self.animated_many(name, 1, |_| start).remove(0)
    }

    /// One for each of `count` things, as with the lines of a list.
    pub fn animated_many(&mut self, name: &'static str, count: usize, start: impl Fn(usize) -> f32) -> Vec<Animated> {
        let many = self.states.animated.entry(self.id).or_default().entry(name).or_default();
        many.truncate(count);
        many.extend((many.len()..count).map(|place| Animated::new(start(place))));
        many.clone()
    }

    /// A value the component keeps from one render to the next. Changing it renders the component again.
    #[doc(alias = "useState")]
    pub fn state<T: Clone + Send + Sync + 'static>(
        &mut self,
        name: &'static str,
        initial: impl FnOnce() -> T,
    ) -> State<T> {
        let values = self.states.values.entry(self.id).or_default();
        let entry = values.entry((name, TypeId::of::<T>())).or_insert_with(|| Box::new(initial()));
        let value = entry.downcast_ref::<T>().expect("state is keyed by its type").clone();
        State { owner: self.id, name, value }
    }
}

#[derive(Clone)]
pub struct State<T> {
    owner: NodeId,
    name: &'static str,
    value: T,
}

impl<T: Clone + Send + Sync + 'static> State<T> {
    pub fn get(&self) -> &T {
        &self.value
    }

    pub fn set(&self, value: T) -> Update {
        let (owner, name) = (self.owner, self.name);
        Update::new(move |states: &mut States| {
            let value = value.clone();
            states.modify(owner, name, move |current: &mut T| *current = value);
        })
    }

    pub fn update(&self, change: impl Fn(&mut T) + Send + Sync + 'static) -> Update {
        let (owner, name) = (self.owner, self.name);
        let change = Arc::new(change);
        Update::new(move |states: &mut States| {
            let change = change.clone();
            states.modify(owner, name, move |current: &mut T| change(current));
        })
    }
}

impl State<bool> {
    pub fn toggle(&self) -> Update {
        self.update(|value| *value = !*value)
    }
}

impl<T> State<T> {
    pub fn setter(&self) -> Setter<T> {
        Setter { owner: self.owner, name: self.name, value: std::marker::PhantomData }
    }
}

/// Changes a state from a handler. It's `Copy`, so any number of closures can have it.
pub struct Setter<T> {
    owner: NodeId,
    name: &'static str,
    value: std::marker::PhantomData<fn(T)>,
}

impl<T> Clone for Setter<T> {
    fn clone(&self) -> Setter<T> {
        *self
    }
}

impl<T> Copy for Setter<T> {}

impl<T> PartialEq for Setter<T> {
    fn eq(&self, other: &Setter<T>) -> bool {
        (self.owner, self.name) == (other.owner, other.name)
    }
}

impl<T> std::fmt::Debug for Setter<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "Setter({:?})", self.name)
    }
}

impl<T: Clone + Send + Sync + 'static> Setter<T> {
    pub fn set(&self, value: T) -> Update {
        let (owner, name) = (self.owner, self.name);
        Update::new(move |states: &mut States| {
            let value = value.clone();
            states.modify(owner, name, move |current: &mut T| *current = value);
        })
    }

    pub fn update(&self, change: impl Fn(&mut T) + Send + Sync + 'static) -> Update {
        let (owner, name) = (self.owner, self.name);
        Update::new(move |states: &mut States| states.modify(owner, name, |current: &mut T| change(current)))
    }
}

pub trait Render<M>: Send + Sync {
    fn render(&self, cx: &mut Cx) -> Element<M>;
    fn same(&self, other: &dyn Render<M>) -> bool;
    fn kind(&self) -> ComponentKind;
    fn props_name(&self) -> &'static str;
    fn as_any(&self) -> &dyn Any;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ComponentKind(TypeId);

struct Component<P, R> {
    props: P,
    render: R,
}

impl<P, M, R> Render<M> for Component<P, R>
where
    P: PartialEq + Send + Sync + 'static,
    M: 'static,
    R: Fn(&mut Cx, &P) -> Element<M> + Send + Sync + 'static,
{
    fn render(&self, cx: &mut Cx) -> Element<M> {
        (self.render)(cx, &self.props)
    }

    fn same(&self, other: &dyn Render<M>) -> bool {
        other.as_any().downcast_ref::<Component<P, R>>().is_some_and(|other| other.props == self.props)
    }

    fn kind(&self) -> ComponentKind {
        ComponentKind(TypeId::of::<(P, R)>())
    }

    fn props_name(&self) -> &'static str {
        std::any::type_name::<P>()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

pub(crate) struct Mapped<M, N> {
    pub(crate) inner: Arc<dyn Render<M>>,
    pub(crate) map: Mapping<M, N>,
}

impl<M, N> Render<N> for Mapped<M, N>
where
    M: Clone + Send + Sync + 'static,
    N: Clone + Send + Sync + 'static,
{
    fn render(&self, cx: &mut Cx) -> Element<N> {
        self.inner.render(cx).mapped(&self.map)
    }

    fn same(&self, other: &dyn Render<N>) -> bool {
        other
            .as_any()
            .downcast_ref::<Mapped<M, N>>()
            .is_some_and(|other| self.map.same(&other.map) && self.inner.same(&*other.inner))
    }

    fn kind(&self) -> ComponentKind {
        self.inner.kind()
    }

    fn props_name(&self) -> &'static str {
        self.inner.props_name()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// An element that `render` makes from `props`, with state of its own. It's made again only when they change, or its
/// state does. `render` is told apart by its type, so it's a function by name, or a closure that captures nothing.
pub fn component<P, M, R>(render: R, props: P) -> Element<M>
where
    P: PartialEq + Send + Sync + 'static,
    M: 'static,
    R: Fn(&mut Cx, &P) -> Element<M> + Send + Sync + 'static,
{
    const {
        assert!(
            size_of::<R>() == 0,
            "name the function, as a pointer to it or a closure with captures can't be told apart"
        )
    };
    Element::from_kind(crate::element::Kind::Component(Arc::new(Component { props, render })))
}

type Waker = Arc<dyn Fn() + Send + Sync>;

/// Changes state from another thread.
#[derive(Clone, Default)]
pub struct Proxy {
    queue: Arc<Mutex<Vec<Update>>>,
    waker: Arc<Mutex<Option<Waker>>>,
}

impl Proxy {
    pub fn apply(&self, update: Update) {
        self.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).push(update);
        let waker = self.waker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        if let Some(wake) = waker {
            wake();
        }
    }

    pub(crate) fn set_waker(&self, wake: impl Fn() + Send + Sync + 'static) {
        *self.waker.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(wake));
    }

    pub(crate) fn take(&self) -> Vec<Update> {
        std::mem::take(&mut *self.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner()))
    }

    pub(crate) fn waiting(&self) -> bool {
        !self.queue.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).is_empty()
    }
}

/// A function kept in a component's props. Two are equal if they're the same code given equal values, so a component
/// isn't made again just because its caller was.
pub struct Function<In, Out> {
    call: Arc<dyn Fn(In) -> Out + Send + Sync>,
    given: Option<Given>,
}

/// Which code it is, what it was given, and how to compare that.
#[derive(Clone)]
struct Given {
    code: TypeId,
    values: Arc<dyn Any + Send + Sync>,
    same: fn(&dyn Any, &dyn Any) -> bool,
}

impl<In, Out> Function<In, Out> {
    /// One that captures something is only equal to its own clones. Give it that through `with` instead.
    pub fn new<Call: Fn(In) -> Out + Send + Sync + 'static>(call: Call) -> Function<In, Out> {
        let given = (size_of::<Call>() == 0).then(|| Given {
            code: TypeId::of::<Call>(),
            values: Arc::new(()),
            same: same_value::<()>,
        });
        Function { call: Arc::new(call), given }
    }

    /// `call` captures nothing, and is given `values` each time instead.
    pub fn with<Values, Call>(values: Values, call: Call) -> Function<In, Out>
    where
        Values: PartialEq + Send + Sync + 'static,
        Call: Fn(&Values, In) -> Out + Send + Sync + 'static,
    {
        const { assert!(size_of::<Call>() == 0, "this can't capture anything, so pass it in `values`") };
        let values = Arc::new(values);
        let given = Given { code: TypeId::of::<Call>(), values: values.clone(), same: same_value::<Values> };
        Function { call: Arc::new(move |input| call(&values, input)), given: Some(given) }
    }

    pub fn call(&self, input: In) -> Out {
        (self.call)(input)
    }
}

impl<In, Out> Clone for Function<In, Out> {
    fn clone(&self) -> Function<In, Out> {
        Function { call: self.call.clone(), given: self.given.clone() }
    }
}

impl<In, Out> PartialEq for Function<In, Out> {
    fn eq(&self, other: &Function<In, Out>) -> bool {
        let alike = match (&self.given, &other.given) {
            (Some(mine), Some(theirs)) => mine.code == theirs.code && (mine.same)(&*mine.values, &*theirs.values),
            _ => false,
        };
        alike || Arc::ptr_eq(&self.call, &other.call)
    }
}

impl<In, Out> std::fmt::Debug for Function<In, Out> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Function")
    }
}

/// What a component does with something it has to tell, equal to another as a `Function` is. A component may call it ahead
/// of time to have the message ready, so let it only make one, and read a clock or change anything in `update`.
pub enum Callback<T, M> {
    Nothing,
    Set(Setter<T>),
    Call(Function<T, Action<M>>),
}

impl<T, M> Callback<T, M> {
    /// Whether there's no one to tell.
    pub fn is_nothing(&self) -> bool {
        matches!(self, Callback::Nothing)
    }
}

impl<T, M> Clone for Callback<T, M> {
    fn clone(&self) -> Callback<T, M> {
        match self {
            Callback::Nothing => Callback::Nothing,
            Callback::Set(setter) => Callback::Set(*setter),
            Callback::Call(function) => Callback::Call(function.clone()),
        }
    }
}

impl<T, M> PartialEq for Callback<T, M> {
    fn eq(&self, other: &Callback<T, M>) -> bool {
        match (self, other) {
            (Callback::Nothing, Callback::Nothing) => true,
            (Callback::Set(mine), Callback::Set(theirs)) => mine == theirs,
            (Callback::Call(mine), Callback::Call(theirs)) => mine == theirs,
            _ => false,
        }
    }
}

impl<T: Clone + Send + Sync + 'static, M> Callback<T, M> {
    pub fn new<Marker, Done: IntoAction<M, Marker>>(
        call: impl Fn(T) -> Done + Send + Sync + 'static,
    ) -> Callback<T, M> {
        Callback::Call(Function::new(move |value| call(value).into_action()))
    }

    /// `call` captures nothing, and is given `values` each time instead. That's how one that depends on something, such
    /// as which row it's for, is still equal to the one made last time.
    pub fn with<Values, Marker, Done, Call>(values: Values, call: Call) -> Callback<T, M>
    where
        Values: PartialEq + Send + Sync + 'static,
        Done: IntoAction<M, Marker>,
        Call: Fn(&Values, T) -> Done + Send + Sync + 'static,
    {
        Callback::Call(Function::with(values, move |values: &Values, input| call(values, input).into_action()))
    }

    pub fn call(&self, value: T) -> Action<M> {
        match self {
            Callback::Nothing => Action::Nothing,
            Callback::Set(setter) => Action::Update(setter.set(value)),
            Callback::Call(function) => function.call(value),
        }
    }
}

/// What a control can be given to call: a `Callback`, the `Setter` of a state, a message that holds what it gives, or a
/// closure.
pub trait IntoCallback<T, M, Marker> {
    fn into_callback(self) -> Callback<T, M>;
}

impl<T, M> IntoCallback<T, M, Message> for Callback<T, M> {
    fn into_callback(self) -> Callback<T, M> {
        self
    }
}

impl<T, M> IntoCallback<T, M, Local> for Setter<T> {
    fn into_callback(self) -> Callback<T, M> {
        Callback::Set(self)
    }
}

impl<T, M, Marker, Done, Call> IntoCallback<T, M, (Marker, Done)> for Call
where
    T: Clone + Send + Sync + 'static,
    Done: IntoAction<M, Marker>,
    Call: Fn(T) -> Done + Send + Sync + 'static,
{
    fn into_callback(self) -> Callback<T, M> {
        Callback::new(self)
    }
}

impl<T, M> From<Setter<T>> for Callback<T, M> {
    fn from(setter: Setter<T>) -> Callback<T, M> {
        Callback::Set(setter)
    }
}
