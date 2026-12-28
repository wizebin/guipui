use guipui::component::{Callback, Cx};
use guipui::element::{Element, rich};
use guipui::paint::Paint;
use guipui::platform::Cursor;
use guipui::text::rich::{RichText, TextStyle};
use guipui_macros::{component, rsx};
use guipui_widgets::rich::{RichEditorProps, rich_editor};
use guipui_widgets::theme::theme;

use crate::app::Msg;
use guipui_widgets::icons::{Icon, icon};

fn draft() -> RichText {
    RichText::from("Some ")
        .styled("bold", TextStyle::new().bold())
        .and(" words, some ")
        .styled("underlined", TextStyle::new().underline())
        .and(", and \u{5e9}\u{5dc}\u{5d5}\u{5dd}, which goes from right to left.")
}

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let words = cx.state("words", draft);
    let followed = cx.state("followed", || "nothing yet".to_owned());
    let follow = followed.setter();
    let link = |to: &str| TextStyle::new().color(theme.accent).underline().link(to);
    let shown = RichText::from("Words can be ")
        .styled("larger", TextStyle::new().size(24))
        .and(", ")
        .styled("marked", TextStyle::new().highlight(theme.accent.with_alpha(0.35)))
        .and(" or ")
        .styled("struck out", TextStyle::new().strike().color(theme.muted))
        .and(". A ")
        .styled("link that is long enough to go on to another line", link("the long link"))
        .and(" is one link still, and ")
        .styled("another", link("the other one"))
        .and(" has the keyboard next. Last followed: ")
        .styled(followed.get(), TextStyle::new().bold());
    let editor = RichEditorProps {
        name: "draft".into(),
        label: "Draft".into(),
        words: words.get().clone(),
        min_height: 96.0,
        on_change: Callback::Set(words.setter()),
    };
    rsx! {
        <column gap=16 max_width=460>
            {rich(shown).key("shown").color(theme.text).on_link(move |to| follow.set(to.to_owned()))}
            <text key="among" color={theme.text}>
                "Hold "
                <row
                    pad_xy=(6, 2)
                    radius=4
                    border=(1, theme.line)
                    background={theme.raised}
                    hovered={move |paint| Paint { background: Some(theme.accent), ..paint }}
                    cursor={Cursor::Pointer}
                >
                    <text font_size=12 color={theme.text}>"Ctrl"</text>
                </row>
                " and press "
                <row>{icon(Icon::Check, 16.0, theme.accent)}</row>
                " to finish. Whatever is among the words wraps with them."
            </text>
            {rich_editor(editor)}
        </column>
    }
}
