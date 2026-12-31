//! Notices: ones that go away by themselves, and ones that stay.

use std::sync::Arc;

use guipui::access::{Live, Role};
use guipui::component::{Action, Callback, Cx, IntoCallback, component};
use guipui::element::{Element, column, row, text};
use guipui::geometry::Point;
use guipui::paint::{Paint, Pose, Transform};
use guipui::platform::Cursor;
use guipui::style::{Align, Float, Justify};
use guipui::text::words::IntoText;

use crate::icons::{Icon, icon};
use crate::menu::shadow;
use crate::safe_area::safe_area;
use crate::theme::{Theme, Tint, theme};
use crate::words::words;

const RISE: f32 = 0.22;

/// Something short to say, such as that a file was saved.
#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    /// Tells it from the others, and is what `on_close` is given.
    pub id: u64,
    pub words: Arc<str>,
    pub tint: Tint,
}

fn picture(tint: Tint) -> Icon {
    match tint {
        Tint::Neutral | Tint::Info => Icon::Info,
        Tint::Good => Icon::Check,
        Tint::Warning | Tint::Bad => Icon::Warning,
    }
}

struct Slip<M> {
    toast: Toast,
    seconds: f32,
    on_close: Callback<u64, M>,
}

impl<M> PartialEq for Slip<M> {
    fn eq(&self, other: &Slip<M>) -> bool {
        self.toast == other.toast && self.seconds == other.seconds && self.on_close == other.on_close
    }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, props: &Slip<M>) -> Element<M> {
    let Slip { toast, seconds, on_close } = props;
    let seconds = *seconds;
    let theme = theme(cx);
    let held = cx.state("held", || false);
    let (hold, waiting) = (held.setter(), !*held.get());
    let close = on_close.call(toast.id);
    if let Action::Update(update) = &close {
        let update = update.clone();
        cx.effect("leave", waiting, move |effects| {
            if waiting {
                effects.after(seconds, update);
            }
        });
    }
    let ink = toast.tint.color(&theme);
    let (color, offset, blur) = shadow(&theme);
    let cross = row()
        .key(format!("toast-close-{}", toast.id))
        .size(24, 24)
        .align(Align::Center)
        .justify(Justify::Center)
        .paint(theme.ready(theme.radius))
        .hovered(|paint| Paint { background: Some(theme.line), ..paint })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .on_press(close.clone())
        .role(Role::Button)
        .label(words(cx).close.to_string())
        .child(icon(Icon::Close, 14.0, theme.muted));
    let slip = row()
        .key(format!("toast-{}", toast.id))
        .width(320)
        .pad_xy(12, 10)
        .gap(10)
        .align(Align::Center)
        .paint(theme.boxed(theme.raised, theme.line))
        .soft_shadow(color, offset, blur)
        .on_hover(move |over| hold.set(over))
        .role(Role::Status)
        .label(toast.words.to_string())
        .motion(|input| {
            let along = (input.age / RISE).min(1.0);
            let left = (1.0 - along).powi(3);
            let transform =
                Transform { translate: Point::new(0.0, left * 24.0), opacity: 1.0 - left, ..Transform::default() };
            Pose { transform, settled: along >= 1.0 }
        })
        .child(icon(picture(toast.tint), 18.0, ink))
        .child(text(toast.words.to_string()).font_size(theme.text_size).color(theme.text).expand(1))
        .child(cross);
    match close {
        Action::Send(message) if waiting => slip.on_appear(seconds, message),
        _ => slip,
    }
}

/// A line across the page about something that goes on being so, such as having no connection. Add buttons with `.child(..)`.
pub fn banner<M: Clone, Words>(theme: &Theme, words: impl IntoText<Words>, tint: Tint) -> Element<M> {
    let ink = tint.color(theme);
    row()
        .pad_xy(12, 8)
        .gap(10)
        .align(Align::Center)
        .radius(theme.radius)
        .background(ink.with_alpha(0.15))
        .role(Role::Status)
        .live(Live::Polite)
        .child(icon(picture(tint), 18.0, ink).shrink(0))
        .child(text(words).font_size(theme.text_size).color(theme.text).expand(1))
}

/// Each of these at the bottom right of the window until a few `seconds` have gone by, but not while the pointer is over
/// it. `on_close` is given the `id` of one that's over, and the application takes it off its list.
pub fn toasts<M: Clone + Send + Sync + 'static, Marker>(
    showing: &[Toast],
    seconds: f32,
    on_close: impl IntoCallback<u64, M, Marker>,
) -> Element<M> {
    let on_close = on_close.into_callback();
    let slips = showing.iter().map(|toast| {
        let slip = Slip { toast: toast.clone(), seconds, on_close: on_close.clone() };
        column().key(format!("slip-{}", toast.id)).child(component(render::<M>, slip))
    });
    let clear = safe_area(column().pad(20).gap(10).align(Align::End).children(slips));
    column().key("toasts").float(Float::screen()).justify(Justify::End).child(clear)
}
