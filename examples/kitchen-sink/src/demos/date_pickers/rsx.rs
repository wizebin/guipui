use guipui::component::{Callback, Cx};
use guipui::element::Element;
use guipui_macros::{component, rsx};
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
    let on_back = Callback::new(move |date: Date| back.set(Some(date)));
    let nights = from.get().zip(*until.get()).map(|(from, until)| until.days() - from.days());
    let earliest = Some(from.get().unwrap_or(today));
    rsx! {
        <column gap=10>
            <wrap gap=10>
                <date_picker
                    name="from" placeholder="Leave" value={*from.get()} today={today}
                    earliest={Some(today)} on_change={on_leave}
                />
                <date_picker
                    name="until" placeholder="Come back" value={*until.get()} today={today}
                    earliest={earliest} on_change={on_back}
                />
            </wrap>
            <text key="nights" font_size={theme.text_size} color={theme.muted}>
                {nights.map_or("Pick both days".to_owned(), |nights| format!("{nights} nights away"))}
            </text>
        </column>
    }
}
