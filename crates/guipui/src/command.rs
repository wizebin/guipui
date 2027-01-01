//! Things an application does by name: `Command`, the `Reply` it answers with, and the `Value`s it takes.

use std::borrow::Cow;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::component::{Action, IntoAction, Mapping};
use crate::event::Shortcut;
use crate::geometry::{Point, Size};
use crate::id::NodeId;
use crate::keymap::Keymap;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Nothing,
    Bool(bool),
    Whole(i128),
    Number(f64),
    Text(String),
    List(Vec<Value>),
    Record(Vec<(String, Value)>),
}

impl Value {
    pub fn record<Name: Into<String>>(fields: impl IntoIterator<Item = (Name, Value)>) -> Value {
        Value::Record(fields.into_iter().map(|(name, value)| (name.into(), value)).collect())
    }

    pub fn empty() -> Value {
        Value::Record(Vec::new())
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        match self {
            Value::Record(fields) => fields.iter().find(|(field, _)| field == name).map(|(_, value)| value),
            _ => None,
        }
    }

    fn kind(&self) -> &'static str {
        match self {
            Value::Nothing => "nothing",
            Value::Bool(_) => "true or false",
            Value::Whole(_) => "a whole number",
            Value::Number(_) => "a number",
            Value::Text(_) => "text",
            Value::List(_) => "a list",
            Value::Record(_) => "an object",
        }
    }

    pub fn expect_fields(&self, known: &[&str]) -> Result<(), Fault> {
        let fields = match self {
            Value::Record(fields) => fields,
            Value::Nothing => return Ok(()),
            other => return Err(Fault::wrong("an object", other)),
        };
        match fields.iter().find(|(name, _)| !known.contains(&name.as_str())) {
            Some((name, _)) if known.is_empty() => Err(Fault::new("it takes no fields").at(name)),
            Some((name, _)) => Err(Fault::new(format!("no such field; it takes {}", known.join(", "))).at(name)),
            None => Ok(()),
        }
    }

    pub fn part<T: Typed>(&self) -> Result<T, Fault> {
        let Value::Record(fields) = self else { return T::read(self) };
        let own = T::shape().fields();
        let among = |name: &str| own.iter().any(|field| field.name == name);
        T::read(&Value::Record(fields.iter().filter(|(name, _)| among(name)).cloned().collect()))
    }

    pub fn and(self, other: Value) -> Value {
        match (self, other) {
            (Value::Record(mut fields), Value::Record(more)) => {
                fields.extend(more);
                Value::Record(fields)
            }
            (own, _) => own,
        }
    }

    pub fn field<T: Typed>(&self, name: &str, limits: Limits, default: Option<fn() -> T>) -> Result<T, Fault> {
        let Some(value) = self.get(name).filter(|value| **value != Value::Nothing) else {
            return default
                .map(|default| default())
                .or_else(T::absent)
                .ok_or_else(|| Fault::new("it's needed").at(name));
        };
        limits.check(value).and_then(|()| T::read(value)).map_err(|fault| fault.at(name))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub path: String,
    pub why: String,
}

impl Fault {
    pub fn new(why: impl Into<String>) -> Fault {
        Fault { path: String::new(), why: why.into() }
    }

    fn wrong(wanted: &str, found: &Value) -> Fault {
        Fault::new(format!("expected {wanted}, got {}", found.kind()))
    }

    pub fn at(self, name: &str) -> Fault {
        let path = match self.path.as_str() {
            "" => name.to_owned(),
            inner if inner.starts_with('[') => format!("{name}{inner}"),
            inner => format!("{name}.{inner}"),
        };
        Fault { path, ..self }
    }
}

impl std::fmt::Display for Fault {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.path.as_str() {
            "" => formatter.write_str(&self.why),
            path => write!(formatter, "{path}: {}", self.why),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Limits {
    pub min: Option<f64>,
    pub max: Option<f64>,
}

impl Limits {
    fn check(&self, value: &Value) -> Result<(), Fault> {
        let number = match value {
            Value::Whole(whole) => *whole as f64,
            Value::Number(number) => *number,
            Value::List(items) => {
                return items
                    .iter()
                    .enumerate()
                    .try_for_each(|(index, item)| self.check(item).map_err(|fault| fault.at(&format!("[{index}]"))));
            }
            _ => return Ok(()),
        };
        match (self.min.filter(|min| number < *min), self.max.filter(|max| number > *max)) {
            (Some(min), _) => Err(Fault::new(format!("must be at least {min}, got {number}"))),
            (_, Some(max)) => Err(Fault::new(format!("must be at most {max}, got {number}"))),
            _ => Ok(()),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Shape {
    Anything,
    Nothing,
    Bool,
    Whole(Limits),
    Number(Limits),
    Text,
    /// Names, and what each means.
    Choice(Vec<(Cow<'static, str>, Cow<'static, str>)>),
    List(fn() -> Shape),
    Record(Vec<Field>),
}

impl Shape {
    pub fn fields(self) -> Vec<Field> {
        if let Shape::Record(fields) = self { fields } else { Vec::new() }
    }

    /// The same value if it's of this shape, with what was left out filled in where there's a default.
    pub fn read(&self, value: &Value) -> Result<Value, Fault> {
        match self {
            Shape::Anything => Ok(value.clone()),
            Shape::Nothing => <()>::read(value).map(|()| Value::Nothing),
            Shape::Bool => bool::read(value).map(Value::Bool),
            Shape::Whole(limits) => {
                limits.check(value)?;
                match value {
                    Value::Whole(whole) => Ok(Value::Whole(*whole)),
                    other => i64::read(other).map(|whole| whole.to_value()),
                }
            }
            Shape::Number(limits) => limits.check(value).and_then(|()| f64::read(value)).map(Value::Number),
            Shape::Text => String::read(value).map(Value::Text),
            Shape::Choice(names) => {
                let chosen = String::read(value)?;
                if names.iter().any(|(name, _)| *name == chosen) {
                    return Ok(Value::Text(chosen));
                }
                let names: Vec<&str> = names.iter().map(|(name, _)| &**name).collect();
                Err(Fault::new(format!("expected one of {}, got {chosen:?}", names.join(", "))))
            }
            Shape::List(inside) => {
                let Value::List(items) = value else { return Err(Fault::wrong("a list", value)) };
                let shape = inside();
                let read = |(index, item)| shape.read(item).map_err(|fault| fault.at(&format!("[{index}]")));
                items.iter().enumerate().map(read).collect::<Result<_, _>>().map(Value::List)
            }
            Shape::Record(fields) => {
                value.expect_fields(&fields.iter().map(|field| &*field.name).collect::<Vec<_>>())?;
                let read = |field: &Field| {
                    let given = value.get(&field.name).filter(|given| **given != Value::Nothing);
                    let read = match (given, &field.default) {
                        (Some(given), _) => field.shape.read(given),
                        (None, Some(default)) => Ok(default.clone()),
                        (None, None) if field.required => Err(Fault::new("it's needed")),
                        (None, None) => return None,
                    };
                    Some(read.map(|read| (field.name.to_string(), read)).map_err(|fault| fault.at(&field.name)))
                };
                fields.iter().filter_map(read).collect::<Result<_, _>>().map(Value::Record)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: Cow<'static, str>,
    pub description: Cow<'static, str>,
    pub shape: Shape,
    pub required: bool,
    pub default: Option<Value>,
}

impl Field {
    pub fn of<T: Typed>(
        name: impl Into<Cow<'static, str>>,
        description: impl Into<Cow<'static, str>>,
        limits: Limits,
        default: Option<fn() -> T>,
    ) -> Field {
        let narrow = |own: Limits| Limits { min: limits.min.or(own.min), max: limits.max.or(own.max) };
        let shape = match T::shape() {
            Shape::Whole(own) => Shape::Whole(narrow(own)),
            Shape::Number(own) => Shape::Number(narrow(own)),
            other => other,
        };
        let required = default.is_none() && T::absent().is_none();
        Field {
            name: name.into(),
            description: description.into(),
            shape,
            required,
            default: default.map(|default| default().to_value()),
        }
    }
}

/// Data a command can take or answer with. Derive it with `#[derive(Typed)]` from `guipui-macros`.
pub trait Typed: Sized {
    fn shape() -> Shape;
    fn read(value: &Value) -> Result<Self, Fault>;
    fn to_value(&self) -> Value;

    /// What it is when it's left out, if it can be.
    fn absent() -> Option<Self> {
        None
    }
}

impl Typed for Value {
    fn shape() -> Shape {
        Shape::Anything
    }

    fn read(value: &Value) -> Result<Value, Fault> {
        Ok(value.clone())
    }

    fn to_value(&self) -> Value {
        self.clone()
    }
}

impl Typed for () {
    fn shape() -> Shape {
        Shape::Nothing
    }

    fn read(value: &Value) -> Result<(), Fault> {
        value.expect_fields(&[])
    }

    fn to_value(&self) -> Value {
        Value::Nothing
    }
}

impl Typed for bool {
    fn shape() -> Shape {
        Shape::Bool
    }

    fn read(value: &Value) -> Result<bool, Fault> {
        match value {
            Value::Bool(on) => Ok(*on),
            other => Err(Fault::wrong("true or false", other)),
        }
    }

    fn to_value(&self) -> Value {
        Value::Bool(*self)
    }
}

impl Typed for String {
    fn shape() -> Shape {
        Shape::Text
    }

    fn read(value: &Value) -> Result<String, Fault> {
        match value {
            Value::Text(text) => Ok(text.clone()),
            other => Err(Fault::wrong("text", other)),
        }
    }

    fn to_value(&self) -> Value {
        Value::Text(self.clone())
    }
}

impl Typed for Arc<str> {
    fn shape() -> Shape {
        Shape::Text
    }

    fn read(value: &Value) -> Result<Arc<str>, Fault> {
        String::read(value).map(Into::into)
    }

    fn to_value(&self) -> Value {
        Value::Text(self.to_string())
    }
}

macro_rules! whole_numbers {
    ($($kind:ty),*) => {
        $(impl Typed for $kind {
            fn shape() -> Shape {
                // JSON readers lose whole numbers past 53 bits, so a wider type's own bounds aren't worth saying.
                let narrow = <$kind>::BITS <= 32;
                let min = (narrow || <$kind>::MIN == 0).then_some(<$kind>::MIN as f64);
                Shape::Whole(Limits { min, max: narrow.then_some(<$kind>::MAX as f64) })
            }

            fn read(value: &Value) -> Result<$kind, Fault> {
                let whole = match value {
                    Value::Whole(whole) => *whole,
                    Value::Number(number) if number.fract() == 0.0 && number.abs() < 9.0e15 => *number as i128,
                    other => return Err(Fault::wrong("a whole number", other)),
                };
                <$kind>::try_from(whole).map_err(|_| {
                    Fault::new(format!("must be from {} to {}, got {whole}", <$kind>::MIN, <$kind>::MAX))
                })
            }

            fn to_value(&self) -> Value {
                Value::Whole(*self as i128)
            }
        })*
    };
}

whole_numbers!(u8, u16, u32, u64, usize, i8, i16, i32, i64, isize);

macro_rules! real_numbers {
    ($($kind:ty),*) => {
        $(impl Typed for $kind {
            fn shape() -> Shape {
                Shape::Number(Limits::default())
            }

            fn read(value: &Value) -> Result<$kind, Fault> {
                let number = match value {
                    Value::Whole(whole) => *whole as $kind,
                    Value::Number(number) => *number as $kind,
                    other => return Err(Fault::wrong("a number", other)),
                };
                number.is_finite().then_some(number).ok_or_else(|| Fault::new("the number is too big"))
            }

            fn to_value(&self) -> Value {
                Value::Number(*self as f64)
            }
        })*
    };
}

real_numbers!(f32, f64);

impl<T: Typed> Typed for Option<T> {
    fn shape() -> Shape {
        T::shape()
    }

    fn read(value: &Value) -> Result<Option<T>, Fault> {
        match value {
            Value::Nothing => Ok(None),
            value => T::read(value).map(Some),
        }
    }

    fn to_value(&self) -> Value {
        self.as_ref().map_or(Value::Nothing, T::to_value)
    }

    fn absent() -> Option<Option<T>> {
        Some(None)
    }
}

impl<T: Typed> Typed for Vec<T> {
    fn shape() -> Shape {
        Shape::List(T::shape)
    }

    fn read(value: &Value) -> Result<Vec<T>, Fault> {
        let Value::List(items) = value else { return Err(Fault::wrong("a list", value)) };
        let read = |(index, item): (usize, &Value)| T::read(item).map_err(|fault| fault.at(&format!("[{index}]")));
        items.iter().enumerate().map(read).collect()
    }

    fn to_value(&self) -> Value {
        Value::List(self.iter().map(T::to_value).collect())
    }
}

impl Typed for Point {
    fn shape() -> Shape {
        let across = Field::of::<f32>("x", "Across, growing to the right.", Limits::default(), None);
        Shape::Record(vec![across, Field::of::<f32>("y", "Down.", Limits::default(), None)])
    }

    fn read(value: &Value) -> Result<Point, Fault> {
        value.expect_fields(&["x", "y"])?;
        Ok(Point::new(value.field("x", Limits::default(), None)?, value.field("y", Limits::default(), None)?))
    }

    fn to_value(&self) -> Value {
        Value::record([("x", self.x.to_value()), ("y", self.y.to_value())])
    }
}

impl Typed for Size {
    fn shape() -> Shape {
        let limits = Limits { min: Some(0.0), max: None };
        Shape::Record(vec![Field::of::<f32>("width", "", limits, None), Field::of::<f32>("height", "", limits, None)])
    }

    fn read(value: &Value) -> Result<Size, Fault> {
        value.expect_fields(&["width", "height"])?;
        let limits = Limits { min: Some(0.0), max: None };
        Ok(Size::new(value.field("width", limits, None)?, value.field("height", limits, None)?))
    }

    fn to_value(&self) -> Value {
        Value::record([("width", self.width.to_value()), ("height", self.height.to_value())])
    }
}

type Listener = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct Outcome {
    answer: Option<Result<Value, String>>,
    progress: Option<(f32, String)>,
    cancelled: bool,
    listener: Option<Listener>,
}

#[derive(Default)]
struct Slot(Mutex<Outcome>);

impl Slot {
    fn lock(&self) -> MutexGuard<'_, Outcome> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn change(&self, change: impl FnOnce(&mut Outcome)) {
        let listener = {
            let mut outcome = self.lock();
            if outcome.answer.is_some() {
                return;
            }
            change(&mut outcome);
            outcome.listener.clone()
        };
        if let Some(listener) = listener {
            listener();
        }
    }
}

struct Answering(Arc<Slot>);

impl Drop for Answering {
    fn drop(&mut self) {
        self.0.change(|outcome| outcome.answer = Some(Err("the application gave no answer".to_owned())));
    }
}

/// Where a command's answer goes. It can travel in a message, to another thread, and wait as long as it needs to.
/// Dropping the last one without answering tells the asker so.
pub struct Reply<T> {
    slot: Arc<Answering>,
    answers: PhantomData<fn(T)>,
}

impl<T> Clone for Reply<T> {
    fn clone(&self) -> Reply<T> {
        Reply { slot: self.slot.clone(), answers: PhantomData }
    }
}

impl<T> PartialEq for Reply<T> {
    fn eq(&self, other: &Reply<T>) -> bool {
        Arc::ptr_eq(&self.slot, &other.slot)
    }
}

impl<T> std::fmt::Debug for Reply<T> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("Reply")
    }
}

impl<T: Typed> Reply<T> {
    pub fn unheard() -> Reply<T> {
        Reply { slot: Arc::new(Answering(Arc::default())), answers: PhantomData }
    }

    pub fn send<Why: std::fmt::Display>(&self, answer: Result<T, Why>) {
        let answer = answer.map(|value| value.to_value()).map_err(|why| why.to_string());
        self.slot.0.change(|outcome| outcome.answer = Some(answer));
    }

    pub fn done(&self, value: T) {
        self.send::<String>(Ok(value));
    }

    pub fn fail(&self, why: impl std::fmt::Display) {
        self.send(Err(why));
    }

    pub fn progress(&self, fraction: f32, words: impl Into<String>) {
        self.slot.0.change(|outcome| outcome.progress = Some((fraction, words.into())));
    }

    pub fn cancelled(&self) -> bool {
        self.slot.0.lock().cancelled
    }
}

pub struct Pending(Arc<Slot>);

impl Pending {
    pub fn answer(&self) -> Option<Result<Value, String>> {
        self.0.lock().answer.clone()
    }

    pub fn progress(&self) -> Option<(f32, String)> {
        self.0.lock().progress.clone()
    }

    pub fn cancel(&self) {
        self.0.lock().cancelled = true;
    }

    pub fn on_change(&self, listener: impl Fn() + Send + Sync + 'static) {
        self.0.lock().listener = Some(Arc::new(listener));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Impact {
    Reads,
    #[default]
    Changes,
    /// Loses something that can't be got back. A connected program has to ask a person first.
    Destroys,
}

#[derive(Clone, Debug)]
pub struct CommandInfo {
    pub name: Arc<str>,
    pub title: Arc<str>,
    pub description: Arc<str>,
    pub arguments: Shape,
    pub impact: Impact,
    pub confirm: bool,
    pub shortcut: Option<Shortcut>,
    pub usual_shortcut: Option<Shortcut>,
    pub checked: Option<bool>,
    pub unavailable: Option<Arc<str>>,
    pub private: bool,
    pub owner: Option<NodeId>,
}

impl CommandInfo {
    pub fn runs_alone(&self) -> bool {
        match &self.arguments {
            Shape::Nothing | Shape::Anything => true,
            Shape::Record(fields) => fields.iter().all(|field| !field.required),
            _ => false,
        }
    }
}

type Takes = Arc<dyn Fn() -> Shape + Send + Sync>;
type Run<M> = Arc<dyn Fn(&Value, Reply<Value>) -> Result<Action<M>, Fault> + Send + Sync>;

#[derive(Clone)]
pub struct Command<M> {
    pub name: Arc<str>,
    pub title: Arc<str>,
    pub description: Arc<str>,
    arguments: Takes,
    pub impact: Impact,
    pub confirm: bool,
    pub shortcut: Option<Shortcut>,
    pub also: Vec<Shortcut>,
    pub checked: Option<bool>,
    pub unavailable: Option<Arc<str>>,
    pub private: bool,
    run: Run<M>,
}

impl<M: 'static> Command<M> {
    /// `run` is handed the arguments, already checked, and where to send the answer. A message holding the two
    /// will do: `Command::new("add", "Adds one", Msg::Add)`.
    pub fn new<Given: Typed + 'static, Answer: Typed + 'static, Marker, Done: IntoAction<M, Marker>>(
        name: impl Into<Arc<str>>,
        description: impl Into<Arc<str>>,
        run: impl Fn(Given, Reply<Answer>) -> Done + Send + Sync + 'static,
    ) -> Command<M> {
        let run = move |given: &Value, reply: Reply<Value>| {
            let given = Given::read(given)?;
            Ok(run(given, Reply { slot: reply.slot, answers: PhantomData }).into_action())
        };
        Command::with_run(name.into(), description.into(), Given::shape, Arc::new(run))
    }

    fn with_run(name: Arc<str>, description: Arc<str>, arguments: fn() -> Shape, run: Run<M>) -> Command<M> {
        Command {
            title: titled(&name).into(),
            name,
            description,
            arguments: Arc::new(arguments),
            impact: Impact::default(),
            confirm: false,
            shortcut: None,
            also: Vec::new(),
            checked: None,
            unavailable: None,
            private: false,
            run,
        }
    }

    /// What it takes, for a command that isn't known until the application runs, as one read from a file. It's for one whose
    /// `run` is given a `Value`, which has been checked against this by then.
    pub fn takes(mut self, shape: Shape) -> Self {
        let (shape, run) = (Arc::new(shape), self.run);
        let checked = shape.clone();
        self.arguments = Arc::new(move || (*shape).clone());
        self.run = Arc::new(move |given, reply| run(&checked.read(given)?, reply));
        self
    }
}

impl<M: Clone + Send + Sync + 'static> Command<M> {
    pub fn simple<Marker>(
        name: impl Into<Arc<str>>,
        description: impl Into<Arc<str>>,
        action: impl IntoAction<M, Marker>,
    ) -> Command<M> {
        let action = action.into_action();
        let run = move |given: &Value, reply: Reply<Value>| {
            <()>::read(given)?;
            reply.done(Value::Nothing);
            Ok(action.clone())
        };
        Command::with_run(name.into(), description.into(), <()>::shape, Arc::new(run))
    }

    pub(crate) fn mapped<N: 'static>(self, map: &Mapping<M, N>) -> Command<N> {
        let map = map.clone();
        let run = self.run;
        let run: Run<N> = Arc::new(move |given, reply| run(given, reply).map(|action| action.mapped(&map)));
        Command {
            name: self.name,
            title: self.title,
            description: self.description,
            arguments: self.arguments,
            impact: self.impact,
            confirm: self.confirm,
            shortcut: self.shortcut,
            also: self.also,
            checked: self.checked,
            unavailable: self.unavailable,
            private: self.private,
            run,
        }
    }
}

impl<M> Command<M> {
    pub fn title(mut self, title: impl Into<Arc<str>>) -> Self {
        self.title = title.into();
        self
    }

    pub fn reads(mut self) -> Self {
        self.impact = Impact::Reads;
        self
    }

    pub fn destroys(mut self) -> Self {
        self.impact = Impact::Destroys;
        self
    }

    pub fn needs_confirmation(mut self) -> Self {
        self.confirm = true;
        self
    }

    pub fn shortcut(mut self, shortcut: impl Into<Shortcut>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    pub fn also(mut self, shortcut: impl Into<Shortcut>) -> Self {
        self.also.push(shortcut.into());
        self
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = Some(checked);
        self
    }

    /// For people only: menus, keys and the palette have it, and connected programs neither see it nor run it.
    pub fn private(mut self) -> Self {
        self.private = true;
        self
    }

    pub fn info(&self) -> CommandInfo {
        CommandInfo {
            name: self.name.clone(),
            title: self.title.clone(),
            description: self.description.clone(),
            arguments: (self.arguments)(),
            impact: self.impact,
            confirm: self.asks(),
            shortcut: self.shortcut,
            usual_shortcut: self.shortcut,
            checked: self.checked,
            unavailable: self.unavailable.clone(),
            private: self.private,
            owner: None,
        }
    }

    pub fn action(&self) -> Option<Action<M>> {
        self.unavailable.is_none().then(|| self.start(&Value::empty()).ok()).flatten().map(|(action, _)| action)
    }

    pub(crate) fn answers_to(&self, pressed: &Shortcut, keymap: &Keymap) -> bool {
        match keymap.all(&self.name) {
            Some(changed) => changed.contains(pressed),
            None => self.shortcut == Some(*pressed) || self.also.contains(pressed),
        }
    }

    pub fn only_if(mut self, usable: bool, why: impl Into<Arc<str>>) -> Self {
        if !usable && self.unavailable.is_none() {
            self.unavailable = Some(why.into());
        }
        self
    }

    pub(crate) fn asks(&self) -> bool {
        self.confirm || self.impact == Impact::Destroys
    }

    pub(crate) fn start(&self, given: &Value) -> Result<(Action<M>, Pending), Fault> {
        let slot: Arc<Slot> = Arc::default();
        let reply = Reply { slot: Arc::new(Answering(slot.clone())), answers: PhantomData };
        Ok(((self.run)(given, reply)?, Pending(slot)))
    }
}

fn titled(name: &str) -> String {
    let words = name.replace(['_', '-', '.'], " ");
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CommandError {
    Unknown,
    Unavailable(Arc<str>),
    Argument(Fault),
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CommandError::Unknown => formatter.write_str("there's no such command just now"),
            CommandError::Unavailable(why) => write!(formatter, "not available: {why}"),
            CommandError::Argument(fault) => write!(formatter, "{fault}"),
        }
    }
}

impl std::error::Error for CommandError {}
