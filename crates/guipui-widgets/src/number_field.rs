//! A number to type, step with the arrows, or change by dragging its name.

use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Action, Callback, Cx, IntoAction, component, focus_key};
use guipui::element::{Element, row, text};
use guipui::event::{Direction, Key, PointerEvent, PointerKind, PointerPhase};
use guipui::platform::Cursor;
use guipui::style::Align;

use crate::controls::field;
use crate::theme::theme;

const FINER: f64 = 0.1;
/// How far the pointer goes before a press on the mark is a drag.
const SLACK: f32 = 3.0;

/// Begin with `NumberFieldProps::new`, and change what should be different.
pub struct NumberFieldProps<M> {
    /// The key of what's typed in.
    pub name: Arc<str>,
    /// Said by a screen reader, and shown as a hint if the `mark` is something else.
    pub label: Arc<str>,
    /// What's shown before the number, and dragged to change it.
    pub mark: Arc<str>,
    /// None where there isn't one to show, as for several things that differ.
    pub value: Option<f64>,
    pub least: f64,
    pub most: f64,
    /// For an arrow, or a pixel of a drag. Shift makes a drag ten times finer.
    pub step: f64,
    /// How many decimals it's rounded to, which should be enough for a `step`. Those that are zero aren't shown.
    pub places: u32,
    /// Told of every value in a drag. `.on_let_go(..)` on the field, or on anything around it, hears the end of each change.
    pub on_change: Callback<f64, M>,
}

impl<M> NumberFieldProps<M> {
    pub fn new(
        name: impl Into<Arc<str>>,
        label: impl Into<Arc<str>>,
        value: impl Into<Option<f64>>,
        on_change: Callback<f64, M>,
    ) -> NumberFieldProps<M> {
        let label = label.into();
        NumberFieldProps {
            name: name.into(),
            mark: label.clone(),
            label,
            value: value.into(),
            least: f64::NEG_INFINITY,
            most: f64::INFINITY,
            step: 1.0,
            places: 2,
            on_change,
        }
    }

    fn near(&self, value: f64) -> f64 {
        rounded(value, self.places).max(self.least).min(self.most)
    }

    fn shown(&self, value: f64) -> String {
        // Adding zero takes the sign from one that's negative.
        (rounded(value, self.places) + 0.0).to_string()
    }

    /// Nothing if it's what is already there.
    fn change(&self, to: f64) -> Action<M> {
        if self.value == Some(to) { Action::Heard } else { self.on_change.call(to) }
    }
}

impl<M> Clone for NumberFieldProps<M> {
    fn clone(&self) -> NumberFieldProps<M> {
        NumberFieldProps {
            name: self.name.clone(),
            label: self.label.clone(),
            mark: self.mark.clone(),
            on_change: self.on_change.clone(),
            ..*self
        }
    }
}

impl<M> PartialEq for NumberFieldProps<M> {
    fn eq(&self, other: &NumberFieldProps<M>) -> bool {
        self.name == other.name
            && self.label == other.label
            && self.mark == other.mark
            && self.value == other.value
            && (self.least, self.most, self.step, self.places) == (other.least, other.most, other.step, other.places)
            && self.on_change == other.on_change
    }
}

fn rounded(value: f64, places: u32) -> f64 {
    let scale = 10f64.powi(places as i32);
    let scaled = value * scale;
    if scaled.is_finite() { scaled.round() / scale } else { value }
}

/// A comma is a decimal point to much of the world.
fn read(typed: &str) -> Option<f64> {
    typed.trim().replace(',', ".").parse().ok().filter(|number: &f64| number.is_finite())
}

#[derive(Clone, Copy)]
struct Drag {
    /// What Escape puts back.
    before: f64,
    /// That, or what was typed since.
    from: f64,
    /// In steps, along with those that don't add up to one yet.
    along: f64,
    last: f32,
    phase: DragPhase,
}

#[derive(Clone, Copy, PartialEq)]
enum DragPhase {
    Pressed,
    Moving,
    /// Escape put it back, and the pointer is still down.
    PutBack,
}

impl Drag {
    fn follow(mut self, event: &PointerEvent) -> Drag {
        let by = event.position.x - self.last;
        match self.phase {
            DragPhase::PutBack => {}
            DragPhase::Pressed if by.abs() < SLACK => {}
            DragPhase::Pressed => (self.last, self.phase) = (event.position.x, DragPhase::Moving),
            DragPhase::Moving => {
                self.along += f64::from(by) * if event.modifiers.shift { FINER } else { 1.0 };
                self.last = event.position.x;
            }
        }
        self
    }

    fn steps(&self, finer: bool) -> f64 {
        if finer { (self.along / FINER).round() * FINER } else { self.along.round() }
    }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &NumberFieldProps<M>) -> Element<M> {
    let theme = theme(cx);
    let draft = cx.state("draft", || None::<String>);
    let drag = cx.state("drag", || None::<Drag>);
    let (write, hold) = (draft.setter(), drag.setter());
    let (dragged, drafted) = (*drag.get(), draft.get().is_some());
    // What was typed may be as it's shown, which isn't all of it.
    let typed = draft
        .get()
        .as_deref()
        .and_then(read)
        .filter(|typed| props.value.is_none_or(|value| props.shown(value) != props.shown(*typed)));
    let written = draft.get().clone().unwrap_or_else(|| props.value.map(|it| props.shown(it)).unwrap_or_default());
    let props = Arc::new(props.clone());

    let settle = {
        let props = props.clone();
        move || {
            let change = typed.map(|typed| props.change(props.near(typed)));
            drafted.then(|| (write.set(None), change))
        }
    };
    let steer = {
        let props = props.clone();
        move |direction: Direction| {
            let by = match direction {
                Direction::Up => props.step,
                Direction::Down => -props.step,
                _ => return None,
            };
            Some((write.set(None), props.change(props.near(typed.or(props.value)? + by))))
        }
    };
    let put_back = {
        let props = props.clone();
        move |key: Key| match dragged {
            _ if key != Key::Escape => None,
            Some(drag) if drag.phase == DragPhase::Moving => {
                let over = Drag { phase: DragPhase::PutBack, ..drag };
                Some((hold.set(Some(over)), props.change(drag.before)).into_action())
            }
            _ => drafted.then(|| write.set(None).into_action()),
        }
    };
    let follow = {
        let props = props.clone();
        move |event: &PointerEvent| match (event.phase, dragged) {
            (PointerPhase::Down, _) => {
                let started = props.value.map(|before| {
                    let from = typed.map_or(before, |typed| props.near(typed));
                    let (last, phase) = (event.position.x, DragPhase::Pressed);
                    hold.set(Some(Drag { before, from, along: 0.0, last, phase }))
                });
                // A finger would bring the keyboard up.
                let focus = (event.kind != PointerKind::Touch).then(|| focus_key(&*props.name));
                (started, focus).into_action()
            }
            (PointerPhase::Up, _) => hold.set(None).into_action(),
            (PointerPhase::Move, None) => Action::Nothing,
            (PointerPhase::Move, Some(drag)) => {
                let drag = drag.follow(event);
                let steps = drag.steps(event.modifiers.shift);
                let to = if steps == 0.0 { drag.from } else { props.near(drag.from + steps * props.step) };
                let change = (drag.phase == DragPhase::Moving).then(|| (write.set(None), props.change(to)));
                (hold.set(Some(drag)), change).into_action()
            }
        }
    };

    let drags = props.value.is_some();
    let mark = text(&*props.mark)
        .font_size(theme.text_size - 1.0)
        .color(theme.muted)
        .min_width(14)
        .decorative()
        .cursor(if drags { Cursor::ResizeHorizontal } else { Cursor::Text })
        .on_pointer(follow);
    let submit = settle();
    let set = props.clone();
    let input = field(&theme, written)
        .key(&*props.name)
        .expand(1)
        .min_width(20)
        .pad_xy(8, 0)
        .label(&*props.label)
        .role(Role::SpinButton)
        .range(props.least as f32, props.most as f32, props.step as f32)
        .on_set_value(move |value: f32| set.change(set.near(f64::from(value))))
        .on_change(move |words: &str| write.set(Some(words.to_owned())))
        .on_submit(submit)
        .on_nav(steer)
        .on_own_focus(move |has| if has { None } else { settle() });
    let input = props.value.into_iter().fold(input, |input, value| input.value(value as f32));
    let input = if props.mark == props.label { input } else { input.hint(&*props.label) };
    row().gap(6).align(Align::Center).on_key(put_back).child(mark).child(input)
}

/// A number after its name, which is dragged to change it: a step for each pixel after the first few, or a tenth of one with Shift, and Escape puts
/// it back. What's typed is taken on Enter or as the focus leaves, and Escape takes that back too. Up and Down go by a step.
///
/// To undo a drag in one go, give each change to a `History` with a `run`, and end that in `.on_let_go(..)`, with
/// `end_run_at`, so that one put back is no step.
pub fn number_field<M: Clone + Send + Sync + 'static>(props: NumberFieldProps<M>) -> Element<M> {
    component(render::<M>, props)
}
