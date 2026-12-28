use std::sync::Arc;

use guipui::access::Role;
use guipui::animation::Feel;
use guipui::component::{Callback, Cx, Setter};
use guipui::element::{Element, column, row, stack, text};
use guipui::event::{Direction, PointerEvent, PointerPhase};
use guipui::geometry::{Insets, Point};
use guipui::paint::{Border, Color, Paint, Sides, Transform};
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_macros::component;
use guipui_widgets::theme::{Theme, theme};

use crate::kit::look::shadow;
use guipui_widgets::icons::{Icon, icon};

const ROW: f32 = 40.0;
const PITCH: f32 = 46.0;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Drag {
    from: usize,
    start: f32,
    by: f32,
}

impl Drag {
    fn to(&self, count: usize) -> usize {
        let place = (self.from as f32 + self.by / PITCH).round().max(0.0) as usize;
        place.min(count.saturating_sub(1))
    }

    fn shift(&self, place: usize, count: usize) -> f32 {
        let to = self.to(count);
        if place > self.from && place <= to {
            -PITCH
        } else if place < self.from && place >= to {
            PITCH
        } else {
            0.0
        }
    }
}

pub fn move_item<T>(items: &mut Vec<T>, from: usize, to: usize) {
    if from < items.len() && to < items.len() {
        let item = items.remove(from);
        items.insert(to, item);
    }
}

fn face<M>(theme: &Theme, label: &str, raised: bool, grabbed: bool) -> Element<M> {
    let theme = *theme;
    let edge = if grabbed || raised { theme.accent } else { theme.line };
    let row = row()
        .height(ROW)
        .width(Length::Fill(1.0))
        .padding(Insets { left: 36.0, right: 12.0, ..Insets::ZERO })
        .align(Align::Center)
        .paint(theme.boxed(theme.surface, edge))
        .child(text(label).font_size(theme.text_size).color(theme.text).truncate().expand(1));
    let row = if grabbed {
        row.child(text("Up and down move it").font_size(theme.text_size - 2.0).color(theme.muted))
    } else {
        row
    };
    let (color, offset, blur) = shadow(&theme);
    if raised { row.soft_shadow(color, offset, blur) } else { row }
}

fn handle<M: 'static>(
    theme: &Theme,
    place: usize,
    held: Option<Drag>,
    count: usize,
    set: Setter<Option<Drag>>,
    on_move: Callback<(usize, usize), M>,
) -> Element<M> {
    let follow = move |event: &PointerEvent| {
        let y = event.position.y;
        match event.phase {
            PointerPhase::Down => (Some(set.set(Some(Drag { from: place, start: y, by: 0.0 }))), None),
            PointerPhase::Move => {
                (Some(set.update(move |drag| *drag = drag.map(|drag| Drag { by: y - drag.start, ..drag }))), None)
            }
            PointerPhase::Up => {
                let moved = held.map(|drag| (drag.from, drag.to(count))).filter(|(from, to)| from != to);
                (Some(set.set(None)), moved.map(|moved| on_move.call(moved)))
            }
        }
    };
    row()
        .absolute()
        .size(34, ROW)
        .align(Align::Center)
        .justify(Justify::Center)
        .cursor(if held.is_some() { Cursor::Grabbing } else { Cursor::Grab })
        .on_pointer(follow)
        .decorative()
        .child(icon(Icon::Grip, 18.0, theme.muted))
}

#[component]
pub fn reorder<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    name: &'static str,
    items: Vec<Arc<str>>,
    #[prop(default = Callback::Nothing)] on_move: Callback<(usize, usize), M>,
) -> Element<M> {
    let theme = theme(cx);
    let count = items.len();
    let drag = cx.state("drag", || None::<Drag>);
    let grabbed = cx.state("grabbed", || None::<Arc<str>>);
    let (set, grab, held) = (drag.setter(), grabbed.setter(), *drag.get());
    let springs = cx.animated_many("springs", count, |_| 0.0);
    let floating = held.and_then(|drag| {
        let top = (drag.from as f32 * PITCH + drag.by).clamp(-PITCH * 0.3, (count as f32 - 0.7) * PITCH);
        items.get(drag.from).map(|label| {
            face(&theme, label, true, false)
                .key(format!("{name}-floating"))
                .absolute()
                .margin(Insets { top, ..Insets::ZERO })
                .child(row().absolute().size(34, ROW).align(Align::Center).justify(Justify::Center).child(icon(
                    Icon::Grip,
                    18.0,
                    theme.accent,
                )))
        })
    });
    let rows = items.iter().zip(springs).enumerate().map(|(place, (label, spring))| {
        match held {
            Some(drag) => spring.aim(drag.shift(place, count), Feel::SMOOTH),
            None => spring.jump(0.0),
        }
        let up = grabbed.get().as_ref() == Some(label);
        let hidden = held.is_some_and(|drag| drag.from == place);
        let mine = held.filter(|drag| drag.from == place);
        let (steered, picked) = (on_move.clone(), label.clone());
        let steer = move |direction: Direction| {
            let to = match direction {
                Direction::Up if up => place.saturating_sub(1),
                Direction::Down if up => (place + 1).min(count - 1),
                _ => return None,
            };
            Some(steered.call((place, to)))
        };
        let ring = |paint: Paint| Paint {
            border: Some(Border { width: 2.0, colors: Sides::all(theme.focus) }),
            background: paint.background.or(Some(Color::TRANSPARENT)),
            ..paint
        };
        face(&theme, label, false, up)
            .key(format!("{name}-{label}"))
            .focused(ring)
            .on_press(grab.update(move |grabbed| {
                *grabbed = if grabbed.as_ref() == Some(&picked) { None } else { Some(picked.clone()) };
            }))
            .on_nav(steer)
            .on_focus(move |focused| (!focused).then(|| grab.set(None)))
            .role(Role::ListItem)
            .label(format!("{label}, {} of {count}", place + 1))
            .selected(up)
            .motion(spring.motion(move |y| {
                let opacity = if hidden { 0.0 } else { 1.0 };
                Transform { translate: Point::new(0.0, y), opacity, ..Transform::default() }
            }))
            .child(handle(&theme, place, mine, count, set, on_move.clone()))
    });
    stack().key(name).child(column().gap(PITCH - ROW).role(Role::List).children(rows)).child(floating)
}

#[cfg(test)]
mod tests {
    use super::{Drag, PITCH, move_item};

    #[test]
    fn rows_between_where_it_was_and_where_it_is_step_aside() {
        let down = Drag { from: 1, start: 0.0, by: PITCH * 1.6 };
        assert_eq!(down.to(5), 3);
        let shifts: Vec<f32> = (0..5).map(|place| down.shift(place, 5)).collect();
        assert_eq!(shifts, [0.0, 0.0, -PITCH, -PITCH, 0.0]);
        let up = Drag { from: 3, start: 0.0, by: -PITCH * 9.0 };
        assert_eq!(up.to(5), 0);
        assert_eq!(up.shift(0, 5), PITCH);
        assert_eq!(Drag { by: PITCH * 40.0, ..up }.to(5), 4);
    }

    #[test]
    fn moving_an_item_keeps_the_rest_in_order() {
        let mut items = vec!["one", "two", "three", "four"];
        move_item(&mut items, 0, 2);
        assert_eq!(items, ["two", "three", "one", "four"]);
        move_item(&mut items, 9, 0);
        assert_eq!(items, ["two", "three", "one", "four"]);
    }
}
