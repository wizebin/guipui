use guipui::access::Role;
use guipui::component::Callback;
use guipui::element::{column, scroll};
use guipui::geometry::Size;
use guipui::ui::Ui;
use guipui_widgets::markdown::{MarkdownProps, markdown};

const PAGE: &str = "\
# Plan for *Friday*

Meet at **ten**, with `cargo run` going.
See [the map](https://example.com/map).

- [x] Bread
- [ ] Milk, and
  1. whole
  2. skimmed

7. seven
8. eight

> Said once<br>and again

```rust
let name = \"Ada\";
```

| Name | Cost |
| --- | ---: |
| Tea | 3 |
| A much longer name than that | 12 |

---

![A lake](lake.png)
";

fn shown(source: &str, width: f32) -> Ui<String> {
    let page = markdown(MarkdownProps::new(source, Callback::new(|to: String| to)));
    let mut ui = Ui::new(Size::new(width, 600.0), scroll().fill().child(column().pad(16).child(page)));
    ui.check().unwrap();
    ui
}

#[test]
fn each_kind_of_block_is_shown_and_read_out_as_what_it_is() {
    let mut ui = shown(PAGE, 500.0);
    assert_eq!(ui.by_role(Role::Heading, "Plan for Friday").level, Some(1));
    assert_eq!(ui.by_role(Role::Checkbox, "Done").checked, Some(true));
    assert_eq!(ui.by_role(Role::Checkbox, "Not done").checked, Some(false));
    let texts = ui.visible_texts();
    for words in ["Meet at ten, with cargo run going. See the map.", "Said once\nand again", "1.", "2.", "7.", "8."] {
        assert!(texts.iter().any(|text| text == words), "{words:?} isn't among {texts:?}");
    }
    let tree = ui.access_tree();
    let count = |role: Role| tree.iter().filter(|node| node.role == role).count();
    assert_eq!([Role::List, Role::ListItem, Role::ColumnHeader, Role::Cell].map(count), [3, 6, 2, 4]);
}

#[test]
fn a_link_gives_its_address_and_a_picture_is_a_link() {
    let mut ui = shown(PAGE, 500.0);
    assert_eq!(ui.activate_role(Role::Link, "the map").messages, ["https://example.com/map"]);
    assert_eq!(ui.activate_role(Role::Link, "A lake").messages, ["lake.png"]);
}

#[test]
fn nothing_is_cut_off_or_overlaps_on_a_phone_or_a_desk() {
    let mut ui = shown(PAGE, 500.0);
    assert_eq!(ui.review_at([Size::new(320.0, 480.0), Size::new(1200.0, 800.0)]), []);
}

#[test]
fn columns_of_a_table_are_as_wide_in_every_row() {
    let mut ui = shown(PAGE, 500.0);
    let (tea, long) = (ui.by_role(Role::Cell, "Tea"), ui.by_role(Role::Cell, "A much longer name than that"));
    assert_eq!((tea.whole.x, tea.whole.width), (long.whole.x, long.whole.width));
}

#[test]
fn what_is_still_being_written_is_shown_as_far_as_it_goes() {
    for (end, _) in PAGE.char_indices() {
        shown(&PAGE[..end], 300.0);
    }
}

#[test]
fn nesting_without_end_is_shown_at_the_deepest_there_is() {
    for deep in ["> ".repeat(5000), "- ".repeat(5000), "**a ".repeat(5000), "[".repeat(5000)] {
        let mut ui = shown(&format!("{deep}deep\n\nafter"), 300.0);
        assert!(ui.access_tree().iter().any(|node| node.name.contains("after")));
    }
}

#[test]
fn html_is_shown_as_it_is_written() {
    let mut ui = shown("<script>alert(1)</script>\n\nand <b>bold</b>", 400.0);
    assert_eq!(ui.visible_texts(), ["<script>alert(1)</script>", "and <b>bold</b>"]);
}
