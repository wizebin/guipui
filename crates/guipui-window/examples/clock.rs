use std::thread;
use std::time::Duration;

use guipui::element::{Element, column, text};
use guipui::style::{Align, Justify};
use guipui::ui::Ui;
use guipui_widgets::theme::Theme;
use guipui_window::app::{App, Handle, run_app};
use guipui_window::{RunError, Window};

const THEME: Theme = Theme::DARK;

struct Clock {
    seconds: u32,
}

impl Clock {
    fn new(handle: Handle<u32>) -> Clock {
        thread::spawn(move || {
            let mut seconds = 0;
            loop {
                thread::sleep(Duration::from_secs(1));
                seconds += 1;
                handle.send(seconds);
            }
        });
        Clock { seconds: 0 }
    }
}

impl App for Clock {
    type Message = u32;

    fn view(&self) -> Element<u32> {
        let shown = format!("{}:{:02}", self.seconds / 60, self.seconds % 60);
        column()
            .fill()
            .justify(Justify::Center)
            .align(Align::Center)
            .background(THEME.background)
            .child(text(shown).font_size(64).color(THEME.text))
    }

    fn update(&mut self, seconds: u32, _ui: &mut Ui<u32>) {
        self.seconds = seconds;
    }
}

fn main() -> Result<(), RunError> {
    let window = Window { title: "Clock".to_owned(), background: THEME.background, ..Window::default() };
    run_app(window, |handle, _| Clock::new(handle))
}
