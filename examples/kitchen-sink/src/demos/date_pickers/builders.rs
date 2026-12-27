use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, text, wrap};
use guipui_macros::component;
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::date_picker::{DatePickerProps, date_picker};
use crate::kit::dates::Date;

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let today = cx.memo("today", (), Date::today);
    let from = cx.state("from", || None::<Date>);
    let until = cx.state("until", || None::<Date>);
    let (leave, back) = (from.setter(), until.setter());
    // Leaving later than coming back clears the way back.
    let on_leave = Callback::new(move |date: Date| {
        (leave.set(Some(date)), back.update(move |until| *until = until.filter(|until| *until >= date)))
    });
    let nights = from.get().zip(*until.get()).map(|(from, until)| until.days() - from.days());
    let said = nights.map_or("Pick both days".to_owned(), |nights| format!("{nights} nights away"));
    let leaving = date_picker(DatePickerProps {
        name: "from",
        placeholder: "Leave".into(),
        value: *from.get(),
        today,
        earliest: Some(today),
        on_change: on_leave,
        ..DatePickerProps::default()
    });
    let coming_back = date_picker(DatePickerProps {
        name: "until",
        placeholder: "Come back".into(),
        value: *until.get(),
        today,
        earliest: Some(from.get().unwrap_or(today)),
        on_change: Callback::new(move |date: Date| back.set(Some(date))),
        ..DatePickerProps::default()
    });
    column()
        .gap(10)
        .child(wrap().gap(10).child(leaving).child(coming_back))
        .child(text(said).key("nights").font_size(theme.text_size).color(theme.muted))
}
