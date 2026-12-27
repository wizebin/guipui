use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, scroll, text};
use guipui::keymap::Keymap;
use guipui::text::commands::{SeenKey, TextCommand};
use guipui_macros::component;
use guipui_widgets::controls::field;
use guipui_widgets::shortcuts::{ShortcutsProps, shortcuts};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use crate::kit::key_log::{key_log, log_key};

const START: &str = "Type here, and see what each key does.\nTry the arrows with Command, Control or Alt held.";
const ABOUT: &str = "Changed keys work in every field of this app. Try some in the code editor too.";

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let keymap = cx.context::<Keymap>().map(|keymap| (*keymap).clone()).unwrap_or_default();
    let log = cx.state("log", Vec::new);
    let words = cx.state("words", || START.to_owned());
    let wanted = cx.state("wanted", String::new);
    let (keep, write, look) = (log.setter(), words.setter(), wanted.setter());
    let logs = move |seen: &SeenKey| {
        let seen = seen.clone();
        keep.update(move |log| log_key(log, &seen))
    };
    let mut commands = TextCommand::infos();
    commands.retain(|info| info.title.to_lowercase().contains(&wanted.get().to_lowercase()));
    let changing = ShortcutsProps { commands, keymap, on_change: Callback::new(Msg::Remap) };
    let typing = field(&theme, words.get())
        .key("typing")
        .label("Type here")
        .multiline()
        .height(84)
        .pad_xy(10, 8)
        .on_change(move |text| write.set(text.to_owned()));
    let search = field(&theme, wanted.get())
        .key("wanted")
        .label("Find a command")
        .placeholder("Find a command")
        .on_change(move |text| look.set(text.to_owned()));
    column()
        .gap(14)
        .on_keys(logs)
        .child(typing)
        .child(
            scroll()
                .key("log")
                .height(190)
                .pad(12)
                .paint(theme.boxed(theme.background, theme.line))
                .child(key_log(&theme, log.get())),
        )
        .child(text(ABOUT).font_size(theme.text_size).color(theme.muted))
        .child(search)
        .child(scroll().key("commands").height(260).child(shortcuts(changing)))
}
