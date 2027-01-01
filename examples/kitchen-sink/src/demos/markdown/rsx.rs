use guipui::component::{Callback, Cx};
use guipui::element::{Element, input};
use guipui::style::Length;
use guipui_macros::{component, rsx};
use guipui_widgets::controls::caption;
use guipui_widgets::markdown::{MarkdownProps, markdown};
use guipui_widgets::theme::theme;

use crate::app::Msg;

const START: &str = "\
## Packing list

Leave by **nine**, and read [the forecast](https://example.com) first.

- [x] Tent
- [ ] Stove and *gas*

> Cold at night.

| Day | Walk |
| --- | ---: |
| Saturday | 12 km |
| Sunday | 8 km |

```rust
let boots = Boots::new(\"brown\");
```
";

#[component]
pub fn demo(cx: &mut Cx) -> Element<Msg> {
    let theme = theme(cx);
    let source = cx.state("source", || START.to_owned());
    let opened = cx.state("opened", || "No link pressed yet".to_owned());
    let write = source.setter();
    let page = MarkdownProps::new(source.get().as_str(), Callback::Set(opened.setter()));
    let editor = input(source.get())
        .key("source")
        .label("Markdown")
        .multiline()
        .pad(12)
        .font_size(theme.text_size)
        .color(theme.text)
        .paint(theme.boxed(theme.background, theme.line))
        .focused(move |paint| theme.focused(paint))
        .on_change(move |text| write.set(text.to_owned()));
    rsx! {
        <column gap=16 width={Length::Fill(1.0)}>
            {markdown(page)}
            {caption(&theme, opened.get().as_str()).key("opened")}
            {editor}
        </column>
    }
}
