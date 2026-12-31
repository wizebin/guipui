use guipui::component::Cx;
use guipui::element::{Element, row, text};
use guipui::file::File;
use guipui::paint::Paint;
use guipui::platform::Cursor;
use guipui::style::{Align, Justify, Length};
use guipui_macros::{component, rsx};
use guipui_widgets::controls::{Tone, button};
use guipui_widgets::theme::{Theme, theme};

use crate::app::{Given, Msg, told_size};

fn line(file: &File, theme: &Theme) -> Element<Msg> {
    let taken = file.clone();
    row()
        .gap(12)
        .cursor(Cursor::Grab)
        .drag_files(move || vec![taken.clone()])
        .child(text(file.name()).font_size(theme.text_size).color(theme.text).truncate().expand(1))
        .child(text(told_size(file)).font_size(theme.text_size).color(theme.muted))
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let given = cx.context::<Given>().map(|given| Given::clone(&given)).unwrap_or_default();
    let over = cx.state("over", || false);
    let set = over.setter();
    let (words, edge) =
        if *over.get() { ("Let go to add them", theme.accent) } else { ("Drop files here", theme.line) };
    let area = theme.boxed(if *over.get() { theme.accent.with_alpha(0.15) } else { theme.background }, edge);
    let saved = given.saved.map(|words| rsx! { <text font_size={theme.text_size} color={theme.muted}>{words}</text> });
    rsx! {
        <column gap=14>
            <column
                key="drop"
                height=150
                width={Length::Fill(1.0)}
                justify={Justify::Center}
                align={Align::Center}
                paint={Paint { radius: theme.radius * 1.5, ..area }}
                transition={theme.ease}
                on_files_over={move |over| set.set(over.is_some())}
                on_drop={|files: &[File], _| Msg::Give(files.to_vec())}
            >
                <text font_size={theme.text_size + 1.0} color={theme.muted}>{words}</text>
            </column>
            <row gap=10 align={Align::Center}>
                {button(&theme, "Choose files", Tone::Primary).key("choose").on_press(Msg::ChooseFiles)}
                {button(&theme, "Save this list", Tone::Plain).key("save").on_press(Msg::SaveList)}
                {saved}
            </row>
            {given.files.iter().map(|file| line(file, &theme)).collect::<Vec<_>>()}
        </column>
    }
}
