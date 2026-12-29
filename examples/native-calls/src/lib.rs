//! What only a phone's own Swift and Kotlin can do, asked for from Rust. They're in `ios/App/Calls.swift` and `Calls.kt`.

use guipui::element::{Element, canvas, column, row, scroll, spacer, text};
use guipui::geometry::Point;
use guipui::paint::canvas::Canvas;
use guipui::paint::image::Pixmap;
use guipui::platform::Preferences;
use guipui::style::Align;
use guipui::ui::Ui;
use guipui_widgets::bars::{BarsProps, bars};
use guipui_widgets::controls::{Tone, button, panel};
use guipui_widgets::theme::Theme;
use guipui_window::app::{App, Handle, run_app};
use guipui_window::native::Answer;
use guipui_window::{Request, RunError, Window};

const PICTURE: f32 = 220.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Share,
    Unlock,
    Buzz,
    Photo,
    Rate,
}

impl Ask {
    const ALL: [Ask; 5] = [Ask::Share, Ask::Unlock, Ask::Buzz, Ask::Photo, Ask::Rate];

    /// What it's called in Swift and Kotlin.
    fn name(self) -> &'static str {
        match self {
            Ask::Share => "share",
            Ask::Unlock => "unlock",
            Ask::Buzz => "buzz",
            Ask::Photo => "photo",
            Ask::Rate => "rate",
        }
    }

    fn words(self) -> (&'static str, &'static str) {
        match self {
            Ask::Share => ("Share", "The system's own sheet, given words from Rust."),
            Ask::Unlock => ("Unlock", "A face, a finger or the phone's code."),
            Ask::Buzz => ("Buzz", "Something small that's felt."),
            Ask::Photo => ("Pick a photo", "It comes back as bytes, and is drawn here."),
            Ask::Rate => ("Rate this", "A screen of the application's own, written in Swift and in Kotlin."),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Ask(Ask),
    Answered(Ask, Answer),
    Battery(String),
    Theme(Theme),
}

pub struct NativeCalls {
    handle: Handle<Message>,
    theme: Theme,
    battery: Option<String>,
    said: Vec<(Ask, String)>,
    photo: Option<Canvas>,
}

impl NativeCalls {
    pub fn new(handle: Handle<Message>) -> NativeCalls {
        handle.on_told("battery", |level| Message::Battery(level.text().into_owned()));
        NativeCalls { handle, theme: Theme::LIGHT, battery: None, said: Vec::new(), photo: None }
    }

    fn said_of(&self, ask: Ask) -> Option<&str> {
        self.said.iter().find(|(of, _)| *of == ask).map(|(_, said)| said.as_str())
    }

    fn answered(&mut self, ask: Ask, answer: Answer) {
        let said = match (ask, answer) {
            (_, Err(why)) => format!("No: {why}"),
            (Ask::Photo, Ok(picture)) => match Pixmap::decode_png(&picture.0) {
                Ok(picture) => {
                    let shown = Canvas::new(picture.width, picture.height);
                    shown.draw(|painter| painter.picture(&picture, Point::ZERO));
                    self.photo = Some(shown);
                    format!("{} by {}", picture.width, picture.height)
                }
                Err(why) => format!("No: {why}"),
            },
            (Ask::Rate, Ok(stars)) => format!("{} of 5", stars.text()),
            (_, Ok(said)) if said.0.is_empty() => "Done".to_owned(),
            (_, Ok(said)) => said.text().into_owned(),
        };
        self.said.retain(|(of, _)| *of != ask);
        self.said.push((ask, said));
    }

    fn card(&self, ask: Ask) -> Element<Message> {
        let theme = &self.theme;
        let (title, about) = ask.words();
        let said = self.said_of(ask).map(|said| text(said).key(format!("said-{}", ask.name())).color(theme.muted));
        let photo = self.photo.as_ref().filter(|_| ask == Ask::Photo).map(|photo| {
            let size = photo.size();
            let smaller = PICTURE / size.width.max(size.height);
            canvas(photo).size(size.width * smaller, size.height * smaller).radius(theme.radius).label("The photo")
        });
        let press = button(theme, title, Tone::Primary).key(ask.name()).on_press(Message::Ask(ask));
        panel(theme)
            .child(text(about).color(theme.text))
            .child(row().gap(12).align(Align::Center).child(press).child(said).child(spacer()))
            .child(photo)
    }
}

impl App for NativeCalls {
    type Message = Message;

    fn view(&self) -> Element<Message> {
        let theme = self.theme;
        let battery = match &self.battery {
            Some(level) => format!("The battery is at {level}%"),
            None => "Nothing's been said of the battery".to_owned(),
        };
        let page = scroll()
            .fill()
            .pad(16)
            .gap(12)
            .child(text(battery).color(theme.muted))
            .children(Ask::ALL.map(|ask| self.card(ask)));
        column().fill().provide(theme).background(theme.background).child(bars(BarsProps::new("Native calls"), page))
    }

    fn update(&mut self, message: Message, _ui: &mut Ui<Message>) {
        match message {
            Message::Ask(ask) => {
                let given = if ask == Ask::Share { "Sent from Rust, by way of guipui" } else { "" };
                self.handle.call(ask.name(), given, move |answer| Message::Answered(ask, answer));
            }
            Message::Answered(ask, answer) => self.answered(ask, answer),
            Message::Battery(level) => self.battery = Some(level),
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
    let window =
        Window { title: "Native calls".to_owned(), width: 420, height: 760, fills_edges: true, ..Window::default() };
    run_app(window, |handle, _window| NativeCalls::new(handle))
}

#[cfg(any(target_os = "ios", target_os = "android"))]
guipui_window::phone_main!(run);

#[cfg(test)]
mod tests {
    use guipui::geometry::Size;
    use guipui::native::Data;
    use guipui::paint::image::Pixmap;
    use guipui_window::bench::Bench;
    use guipui_window::native::NativeError;

    use super::{Ask, NativeCalls};

    fn bench() -> Bench<NativeCalls> {
        Bench::new(Size::new(420.0, 1200.0), |handle, _window| NativeCalls::new(handle))
    }

    #[test]
    fn what_the_phone_answers_is_shown() {
        let mut bench = bench();
        bench.act(|ui| ui.click_key("rate"));
        assert_eq!(bench.called().map(|called| called.name.as_str()), Some("rate"));
        bench.answer(Ok("4".into()));
        assert_eq!(bench.app().said_of(Ask::Rate), Some("4 of 5"));
        bench.act(|ui| ui.click_key("unlock"));
        bench.answer(Err(NativeError::Failed("it was put away".to_owned())));
        assert_eq!(bench.app().said_of(Ask::Unlock), Some("No: it was put away"));
        assert!(bench.called().is_none());
    }

    #[test]
    fn what_the_phone_tells_is_shown() {
        let mut bench = bench();
        bench.tell("battery", "80");
        assert!(bench.ui.visible_texts().iter().any(|words| words.contains("80")), "{:?}", bench.ui.visible_texts());
    }

    #[test]
    fn a_photo_is_drawn() {
        let mut bench = bench();
        bench.act(|ui| ui.click_key("photo"));
        let picture = Pixmap::new(6, 3).encode_png().unwrap();
        bench.answer(Ok(Data(picture)));
        assert_eq!(bench.app().said_of(Ask::Photo), Some("6 by 3"));
        assert!(bench.app().photo.is_some());
    }
}
