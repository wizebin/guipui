//! Views of the system's own among guipui's: a page of the web, a map and what the camera sees. They're made in
//! `ios/App/Calls.swift` and `Calls.kt`, and the page on a Mac in `mac.rs`.

#[cfg(target_os = "macos")]
mod mac;

#[cfg(target_os = "macos")]
use crate::mac::Page;
use guipui::element::{Element, column, input, native, row, scroll, stack, text};
use guipui::native::Data;
use guipui::platform::Preferences;
use guipui::style::{Align, Justify};
use guipui::ui::Ui;
use guipui_widgets::bars::{BarItem, BarsProps, bars};
use guipui_widgets::controls::{Tone, button, panel};
use guipui_widgets::dialog::dialog;
use guipui_widgets::icons::Icon;
use guipui_widgets::theme::Theme;
use guipui_window::app::{App, Handle, run_app};
#[cfg(target_os = "macos")]
use guipui_window::mac_view::mac_view;
use guipui_window::{Request, RunError, Window};

const PAGE: &str = include_str!("page.html");
/// Where the map can be sent, as degrees north and east.
const PLACES: [(&str, &str); 3] =
    [("Paris", "48.8584 2.2945"), ("New York", "40.6892 -74.0445"), ("Sydney", "-33.8568 151.2153")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Feed,
    Web,
    Camera,
}

impl Tab {
    const ALL: [Tab; 3] = [Tab::Feed, Tab::Web, Tab::Camera];

    fn words(self) -> (&'static str, Icon) {
        match self {
            Tab::Feed => ("Feed", Icon::List),
            Tab::Web => ("Web", Icon::Link),
            Tab::Camera => ("Camera", Icon::Eye),
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Tab(Tab),
    Title(String),
    Asked(&'static str),
    Done,
    About(bool),
    Typed(String),
    Place(usize),
    Theme(Theme),
}

pub struct NativeViews {
    handle: Handle<Message>,
    theme: Theme,
    tab: Tab,
    title: String,
    typed: String,
    place: usize,
    about: bool,
}

impl NativeViews {
    pub fn new(handle: Handle<Message>) -> NativeViews {
        let (title, typed) = (String::new(), String::new());
        NativeViews { handle, theme: Theme::LIGHT, tab: Tab::Feed, title, typed, place: 0, about: false }
    }

    /// What's there instead on a desk, and in a test.
    fn instead(&self, words: &'static str) -> Element<Message> {
        let theme = &self.theme;
        let words = text(words).color(theme.muted);
        column().fill().background(theme.raised).align(Align::Center).justify(Justify::Center).child(words)
    }

    fn web(&self, key: &str) -> Element<Message> {
        native("web", PAGE)
            .key(key)
            .label("A page of the web")
            .on_told("title", |title: &Data| Message::Title(title.text().into_owned()))
            .child(self.instead("A page of the web, on a phone or a Mac"))
    }

    fn feed(&self) -> Element<Message> {
        let theme = &self.theme;
        let (name, place) = PLACES[self.place];
        let map = native("map", place).key("map").label(name).child(self.instead("A map, on a phone"));
        let places = PLACES.iter().enumerate().map(|(place, (name, _))| {
            let tone = if place == self.place { Tone::Primary } else { Tone::Plain };
            button(theme, *name, tone).key(*name).on_press(Message::Place(place))
        });
        let field = input(&self.typed)
            .key("typed")
            .label("Typed in guipui")
            .placeholder("This field is guipui's")
            .height(44)
            .pad(10)
            .radius(theme.radius)
            .border(1.0, theme.line)
            .color(theme.text)
            .on_input(Message::Typed);
        let line = |words: String| panel(theme).child(text(words).color(theme.text));
        scroll()
            .key("feed")
            .fill()
            .pad(16)
            .gap(12)
            .child(field)
            .child(
                panel(theme)
                    .gap(10)
                    .child(text("A page, which scrolls before the feed does").color(theme.text))
                    .child(column().height(260).radius(theme.radius).clip().child(self.web("small-page"))),
            )
            .child(
                panel(theme)
                    .gap(10)
                    .child(text("A map, which every drag on it is for").color(theme.text))
                    .child(row().gap(8).children(places))
                    .child(column().height(240).radius(theme.radius).clip().child(map)),
            )
            .children((1..=12).map(|card| line(format!("Card {card}"))))
    }

    fn camera(&self) -> Element<Message> {
        let seen = native("camera", "").key("camera").label("The camera").child(self.instead("The camera, on a phone"));
        let over = column().fill().pad(20).justify(Justify::End).align(Align::Center);
        let button = button(&self.theme, "guipui draws this over it", Tone::Primary).key("over");
        stack().fill().child(seen).child(over.child(button.on_press(Message::About(true))))
    }
}

impl App for NativeViews {
    type Message = Message;

    fn view(&self) -> Element<Message> {
        let theme = self.theme;
        let (title, page) = match self.tab {
            Tab::Feed => ("Native views", self.feed()),
            Tab::Web => (if self.title.is_empty() { "Web" } else { &self.title }, self.web("page")),
            Tab::Camera => ("Camera", self.camera()),
        };
        let mut props = BarsProps::new(title);
        if self.tab == Tab::Web {
            props.leading = vec![BarItem::new("Back", Icon::Left, Message::Asked("back"))];
            props.trailing = vec![BarItem::new("Reload", Icon::Refresh, Message::Asked("reload"))];
        } else {
            props.trailing = vec![BarItem::new("About", Icon::Info, Message::About(true))];
        }
        props.tabs = Tab::ALL.map(|tab| BarItem::new(tab.words().0, tab.words().1, Message::Tab(tab))).into();
        props.chosen = Tab::ALL.iter().position(|tab| *tab == self.tab);
        let about = self.about.then(|| {
            let words = "The view behind this is dimmed with everything else, and can't be touched until it's closed.";
            let close = button(&theme, "Close", Tone::Primary).key("close").on_press(Message::About(false));
            let body = [text(words).color(theme.text), close];
            dialog(&theme, "Over it all", body, Message::About(false))
        });
        column().fill().provide(theme).background(theme.background).child(bars(props, page)).child(about)
    }

    fn update(&mut self, message: Message, _ui: &mut Ui<Message>) {
        match message {
            Message::Tab(tab) => self.tab = tab,
            Message::Title(title) => self.title = title,
            Message::Asked(what) => self.handle.call_view("page", what, "", |_| Message::Done),
            Message::Done => {}
            Message::About(about) => self.about = about,
            Message::Typed(typed) => self.typed = typed,
            Message::Place(place) => self.place = place,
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

/// # Errors
/// If a window can't be opened.
pub fn run() -> Result<(), RunError> {
    #[cfg(target_os = "macos")]
    mac_view("web", Page::new);
    let window =
        Window { title: "Native views".to_owned(), width: 420, height: 760, fills_edges: true, ..Window::default() };
    run_app(window, |handle, _window| NativeViews::new(handle))
}

#[cfg(any(target_os = "ios", target_os = "android"))]
guipui_window::phone_main!(run);

#[cfg(test)]
mod tests {
    use guipui::geometry::Size;
    use guipui_window::bench::Bench;

    use super::{Message, NativeViews, Tab};

    fn bench() -> Bench<NativeViews> {
        Bench::new(Size::new(420.0, 800.0), |handle, _window| NativeViews::new(handle))
    }

    #[test]
    fn the_page_names_itself_and_is_asked_to_reload() {
        let mut bench = bench();
        bench.ui.set_natives(true);
        bench.send([Message::Tab(Tab::Web)]);
        let page = bench.ui.native_views().remove(0);
        assert_eq!(&*page.native.name, "web");
        bench.act(|ui| ui.native_told(page.id, "title", &"The second page".into()));
        assert_eq!(bench.app().title, "The second page");
        bench.send([Message::Asked("reload")]);
        let called = bench.called().unwrap();
        assert_eq!((called.view.as_deref(), called.name.as_str()), (Some("page"), "reload"));
    }

    #[test]
    fn something_stands_in_for_them_on_a_desk() {
        let mut bench = bench();
        let nodes = bench.ui.access_tree();
        assert!(nodes.iter().any(|node| &*node.name == "A map, on a phone"));
    }
}
