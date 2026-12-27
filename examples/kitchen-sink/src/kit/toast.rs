use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Action, Callback, Cx};
use guipui::element::{Element, column, row, text};
use guipui::geometry::Point;
use guipui::paint::{Paint, Pose, Transform};
use guipui::platform::Cursor;
use guipui::style::{Align, Float, Justify};
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::kit::icon::{Icon, icon};
use crate::kit::look::{Tint, ring_ready, shadow};

const RISE: f32 = 0.22;

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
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

#[component]
fn slip<M: Clone + Send + Sync + 'static>(
    cx: &mut Cx,
    #[prop(default = Toast { id: 0, words: "".into(), tint: Tint::Neutral })] toast: Toast,
    seconds: f32,
    #[prop(default = Callback::Nothing)] on_close: Callback<u64, M>,
) -> Element<M> {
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
        .paint(ring_ready(&theme, theme.radius))
        .hovered(|paint| Paint { background: Some(theme.line), ..paint })
        .focused(|paint| theme.focused(paint))
        .cursor(Cursor::Pointer)
        .on_press(close.clone())
        .role(Role::Button)
        .label("Dismiss")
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
        .role(Role::Group)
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

#[component]
pub fn toasts<M: Clone + Send + Sync + 'static>(
    showing: Vec<Toast>,
    #[prop(default = 4.0)] seconds: f32,
    #[prop(default = Callback::Nothing)] on_close: Callback<u64, M>,
) -> Element<M> {
    let slips = showing.into_iter().map(|toast| {
        let key = format!("slip-{}", toast.id);
        let props = SlipProps { toast, seconds, on_close: on_close.clone() };
        column().key(key).child(slip(props))
    });
    column()
        .key("toasts")
        .float(Float::screen())
        .pad(20)
        .gap(10)
        .align(Align::End)
        .justify(Justify::End)
        .children(slips)
}
