use guipui::element::{Element, column, text};
use guipui::platform::Preferences;
use guipui::style::{Align, Justify};
use guipui::ui::Ui;
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::Theme;
use guipui_window::app::{App, Handle, run_app};
use guipui_window::{Request, RunError, Window};

#[derive(Clone)]
enum Message {
    More,
    Theme(Theme),
}

struct Counter {
    count: u32,
    theme: Theme,
    handle: Handle<Message>,
}

impl App for Counter {
    type Message = Message;

    fn view(&self) -> Element<Message> {
        column()
            .fill()
            .gap(16)
            .align(Align::Center)
            .justify(Justify::Center)
            .background(self.theme.background)
            .color(self.theme.text)
            .child(text(format!("Pressed {} times", self.count)).font_size(24))
            .child(button(&self.theme, "Press me", Tone::Primary).on_press(Message::More))
    }

    fn update(&mut self, message: Message, _ui: &mut Ui<Message>) {
        match message {
            Message::More => self.count += 1,
            Message::Theme(theme) => {
                self.theme = theme;
                self.handle.request(Request::Background(theme.background));
            }
        }
    }

    fn preferences(&mut self, preferences: &Preferences) -> Option<Message> {
        Some(Message::Theme(Theme::of(preferences)))
    }
}

pub fn run() -> Result<(), RunError> {
    let window = Window { title: "{{name}}".to_owned(), ..Window::default() };
    run_app(window, |handle, _window| Counter { count: 0, theme: Theme::DARK, handle })
}

#[cfg(any(target_os = "ios", target_os = "android"))]
guipui_window::phone_main!(run);
