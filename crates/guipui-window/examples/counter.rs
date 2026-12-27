use guipui::element::{Element, column, row, text};
use guipui::style::{Align, Justify};
use guipui::ui::Ui;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::Theme;
use guipui_window::app::{App, run_app};
use guipui_window::{RunError, Window};

const THEME: Theme = Theme::DARK;

#[derive(Clone)]
enum Msg {
    Add(i32),
}

struct Counter {
    count: i32,
}

impl App for Counter {
    type Message = Msg;

    fn view(&self) -> Element<Msg> {
        let buttons = row()
            .gap(8)
            .child(button(&THEME, "Less", Tone::Plain).on_press(Msg::Add(-1)))
            .child(button(&THEME, "More", Tone::Primary).on_press(Msg::Add(1)));
        column()
            .fill()
            .gap(16)
            .justify(Justify::Center)
            .align(Align::Center)
            .provide(THEME)
            .background(THEME.background)
            .color(THEME.text)
            .child(text(self.count.to_string()).font_size(48))
            .child(buttons)
    }

    fn update(&mut self, message: Msg, _ui: &mut Ui<Msg>) {
        match message {
            Msg::Add(by) => self.count += by,
        }
    }
}

fn main() -> Result<(), RunError> {
    let window = Window { title: "Counter".to_owned(), background: THEME.background, ..Window::default() };
    run_app(window, |_, _| Counter { count: 0 })
}
