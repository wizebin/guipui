use guipui::access::Live;
use guipui::element::{Element, column, list, row, text};
use guipui::style::{Align, Justify};
use guipui_widgets::controls::{Tone, button, caption, field, form_row};
use guipui_widgets::dialog::dialog;
use guipui_widgets::theme::Theme;

use crate::app::{App, Draft, Msg, Status};

pub const THEME: Theme = Theme::DARK;
const ROW: f32 = 48.0;

pub fn view(app: &App) -> Element<Msg> {
    column()
        .fill()
        .pad(20)
        .gap(12)
        .provide(THEME)
        .background(THEME.background)
        .child(toolbar(app))
        .child(people(app))
        .child(status(app))
        .child(app.draft.as_ref().map(adding))
}

fn toolbar(app: &App) -> Element<Msg> {
    row()
        .gap(8)
        .child(
            field(&THEME, app.sought.as_str())
                .key("search")
                .label("Search")
                .expand(1)
                .placeholder("Search by name or address")
                .on_change(|words| Msg::Search(words.to_owned())),
        )
        .child(
            button(&THEME, "Add…", Tone::Primary)
                .disabled(matches!(app.status, Status::Loading | Status::Failed(_)))
                .on_press(Msg::Open),
        )
}

/// Only the rows in view are made, so this is as quick with a hundred thousand people as with ten.
fn people(app: &App) -> Element<Msg> {
    let (people, found) = (app.people.clone(), app.found());
    if found.is_empty() && !matches!(app.status, Status::Loading) {
        let words = if people.is_empty() { "Nobody yet" } else { "Nobody by that name" };
        return column().fill().justify(Justify::Center).align(Align::Center).child(caption(&THEME, words));
    }
    list(found.len(), ROW, move |place| {
        let person = &people[found[place]];
        column()
            .key(format!("person-{}", found[place]))
            .pad_xy(4, 5)
            .child(text(person.name.as_str()).font_size(THEME.text_size).color(THEME.text))
            .child(caption(&THEME, person.email.as_str()))
    })
    .key("people")
    .expand(1)
}

fn status(app: &App) -> Element<Msg> {
    let words = match &app.status {
        Status::Loading => "Loading…".to_owned(),
        Status::Saving => "Saving…".to_owned(),
        Status::Saved if app.people.len() == 1 => "1 person".to_owned(),
        Status::Saved => format!("{} people", app.people.len()),
        Status::Failed(why) => format!("The file can't be used: {why}"),
    };
    caption(&THEME, words).live(Live::Polite)
}

fn adding(draft: &Draft) -> Element<Msg> {
    let shown = |problem: Option<&'static str>| problem.filter(|_| draft.tried);
    let name = field(&THEME, draft.person.name.as_str())
        .key("name")
        .autofocus()
        .on_change(|name| Msg::Name(name.to_owned()))
        .on_submit(Msg::Add);
    let email = field(&THEME, draft.person.email.as_str())
        .key("email")
        .on_change(|email| Msg::Email(email.to_owned()))
        .on_submit(Msg::Add);
    let buttons = row()
        .gap(8)
        .justify(Justify::End)
        .child(button(&THEME, "Cancel", Tone::Quiet).on_press(Msg::Cancel))
        .child(button(&THEME, "Add", Tone::Primary).on_press(Msg::Add));
    let body = vec![
        form_row(&THEME, "Name", name, shown(draft.name_problem())),
        form_row(&THEME, "Email", email, shown(draft.email_problem())),
        buttons,
    ];
    dialog(&THEME, "Add someone", body, Msg::Cancel)
}
