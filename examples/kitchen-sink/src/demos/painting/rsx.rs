use std::f32::consts::TAU;

use guipui::access::Role;
use guipui::component::Cx;
use guipui::element::{Element, painted};
use guipui::event::{Direction, PointerEvent};
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::paint::canvas::Painter;
use guipui::platform::Cursor;
use guipui::style::Align;
use guipui_macros::{component, rsx};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::icon::arc;
use crate::kit::look::ring_ready;

const START: f32 = 0.375;
const SWEEP: f32 = 0.75;

#[derive(Clone, PartialEq)]
struct Dial {
    level: f32,
    color: Color,
    track: Color,
}

fn paint_dial(painter: &mut Painter, dial: &Dial) {
    let size = painter.size();
    let middle = Point::new(size.width * 0.5, size.height * 0.5);
    for (level, color) in [(1.0, dial.track), (dial.level, dial.color)] {
        let points = arc(middle, 60.0, START, START + SWEEP * level);
        painter.path(&points, 10.0, color);
    }
    let (sin, cos) = ((START + SWEEP * dial.level) * TAU).sin_cos();
    let hand = Point::new(middle.x + cos * 44.0, middle.y + sin * 44.0);
    painter.line(middle, hand, 3.0, dial.color);
    painter.circle(middle, 6.0, dial.color);
}

fn level_at(event: &PointerEvent) -> f32 {
    let x = event.local.x - event.size.width * 0.5;
    let y = event.local.y - event.size.height * 0.5;
    let turn = (y.atan2(x) / TAU - START).rem_euclid(1.0);
    let past = turn - SWEEP;
    if past > (1.0 - SWEEP) * 0.5 { 0.0 } else { (turn / SWEEP).min(1.0) }
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let level = cx.state("level", || 0.62f32);
    let (dragged, nudged, now) = (level.setter(), level.setter(), *level.get());
    let nudge = move |direction: Direction| match direction {
        Direction::Left => Some(nudged.set((now - 0.05).max(0.0))),
        Direction::Right => Some(nudged.set((now + 0.05).min(1.0))),
        _ => None,
    };
    rsx! {
        <column gap=8 align={Align::Center}>
            <column
                key="dial"
                size={(160, 150)}
                paint={ring_ready(&theme, 12.0)}
                focused={|paint| theme.focused(paint)}
                focusable
                cursor={Cursor::Grab}
                on_pointer={move |event| dragged.set(level_at(event))}
                on_nav={nudge}
                role={Role::Slider}
                label="Level"
                value={now}
            >
                {painted(Dial { level: now, color: theme.accent, track: theme.line }, paint_dial).expand(1)}
            </column>
            <text font_size=22 weight=600 color={theme.text}>{format!("{:.0}%", now * 100.0)}</text>
        </column>
    }
}
