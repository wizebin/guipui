use guipui::component::{Callback, Cx};
use guipui::element::{Element, column, input, text};
use guipui::paint::Paint;
use guipui::style::Length;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::dock::{Dock, DockProps, Panel, dock};
use guipui_widgets::theme::{Theme, theme};

use crate::app::Msg;

#[component]
fn notes(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let words = cx.state("words", || "Type here, then drag my tab about.".to_owned());
    let write = words.setter();
    let paper = Paint::default().color(theme.text);
    input(words.get())
        .key("notes")
        .label("Notes")
        .multiline()
        .pad(12)
        .expand(1)
        .width(Length::Fill(1.0))
        .font_size(theme.text_size)
        .paint(paper)
        .on_change(move |text| write.set(text.to_owned()))
}

fn listed(lines: &[&str], theme: &Theme) -> Element<Msg> {
    let line = |words: &&str| text(*words).font_size(theme.text_size - 1.0).color(theme.muted);
    column().pad(12).gap(8).children(lines.iter().map(line))
}

fn start() -> Dock {
    let right = Dock::column([(2.0, Dock::tabs(["notes", "preview"])), (1.0, Dock::tabs(["terminal"]))]);
    Dock::row([(1.0, Dock::tabs(["files", "search"])), (2.6, right)])
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let layout = cx.state("layout", start);
    let panels = vec![
        Panel::new("files", "Files", listed(&["src", "  main.rs", "  view.rs", "Cargo.toml"], &theme)),
        Panel::new("search", "Search", listed(&["Nothing searched for yet"], &theme)),
        Panel::new("notes", "Notes", notes(NotesProps {})),
        Panel::new("preview", "Preview", listed(&["Nothing to show"], &theme)).closes(),
        Panel::new("terminal", "Terminal", listed(&["$ cargo run", "Finished in 2.1 s"], &theme)).closes(),
    ];
    let change = Callback::Set(layout.setter());
    let shown = dock(DockProps { name: "dock".into(), layout: layout.get().clone(), panels, on_change: change });
    rsx! {
        <column gap=12>
            {column().height(400).paint(theme.boxed(theme.surface, theme.line)).clip().child(shown)}
            <row>{button(&theme, "Put it all back", Tone::Plain).key("reset").on_press(layout.set(start()))}</row>
        </column>
    }
}
