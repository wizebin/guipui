use guipui::element::{Element, column, input, list, row, scroll, text};
use guipui::event::Key;
use guipui::geometry::{Point, Size};
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Pick(usize),
}

fn big_list(count: usize) -> Element<Msg> {
    list(count, 40.0, |index| {
        row().key(format!("row{index}")).on_press(Msg::Pick(index)).child(text(format!("Creature {index}")))
    })
    .key("list")
    .expand(1.0)
}

#[test]
fn only_rows_near_the_viewport_exist() {
    let mut ui = Ui::new(Size::new(400.0, 400.0), column().child(big_list(1_000_000)));
    let nodes = ui.layout().nodes.len();
    assert_eq!(nodes, 2 + 11 * 2);
    assert_eq!(ui.visible_texts().first().map(String::as_str), Some("Creature 0"));
}

#[test]
fn scrolling_deep_into_a_huge_list_shows_the_right_rows() {
    let mut ui = Ui::new(Size::new(400.0, 400.0), column().child(big_list(1_000_000)));
    ui.scroll_by(Point::new(10.0, 10.0), 40.0 * 500_000.0);
    assert_eq!(ui.visible_texts().first().map(String::as_str), Some("Creature 500000"));
    assert_eq!(ui.click_key("row500003").messages, vec![Msg::Pick(500_003)]);
}

#[test]
fn scrolling_a_huge_list_keeps_only_a_screenful_of_rows() {
    let mut ui = Ui::new(Size::new(400.0, 400.0), column().child(big_list(1_000_000)));
    let mut most = 0;
    for _ in 0..1_000 {
        ui.scroll_by(Point::new(10.0, 10.0), 37.0);
        most = most.max(ui.layout().nodes.len());
    }
    assert!(most <= 2 + 13 * 2, "{most} nodes laid out at once");
}

#[test]
fn a_region_that_culls_lays_out_only_what_is_near_its_view() {
    let rows = (0..1000).map(|index| {
        column()
            .key(format!("row{index}"))
            .height(20 + index % 3 * 10)
            .on_press(index)
            .child(text(format!("Row {index}")))
    });
    let root = column().size(300, 200).child(scroll().key("rows").cull().expand(1).children(rows));
    let mut ui: Ui<usize> = Ui::new(Size::new(300.0, 200.0), root);
    let nodes = ui.layout().nodes.len();
    assert!(nodes < 80, "{nodes} nodes for a thousand rows");
    assert!(ui.find("row0").is_some() && ui.find("row500").is_none());
    assert_eq!(ui.find("rows").unwrap().scroll.unwrap().content, 29990.0, "but all of it is still there to scroll");
    ui.scroll_by(Point::new(100.0, 100.0), 15000.0);
    assert!(ui.find("row0").is_none());
    assert_eq!(ui.click(Point::new(100.0, 100.0)).messages.len(), 1);
    ui.scroll_by(Point::new(100.0, 100.0), -15000.0);
    ui.focus_key("row0");
    for _ in 0..40 {
        ui.nav(guipui::event::Direction::Down);
    }
    assert_eq!(ui.focused_key().as_deref(), Some("row40"));
}

#[test]
fn a_focused_row_scrolled_away_stays_as_its_list_is_resized() {
    let fields = |index: usize| input(format!("{index}")).key(format!("field{index}")).width(50);
    let root = row::<Msg>().child(list(1000, 20, fields).key("list"));
    let mut ui = Ui::new(Size::new(400.0, 400.0), root);
    ui.focus_key("field0");
    ui.scroll_by(Point::new(10.0, 200.0), 3000.0);
    for width in [420.0, 380.0] {
        ui.resize(Size::new(width, 390.0));
        assert_eq!(ui.focused_key().as_deref(), Some("field0"));
        assert!(ui.find("field0").is_some());
    }
}

#[test]
fn page_keys_scroll_whatever_the_focus_is_in() {
    let mut ui = Ui::new(Size::new(400.0, 400.0), column().child(big_list(1000)));
    let mut press = |key| {
        assert!(ui.press(key).consumed);
        ui.scroll_offset("list")
    };
    assert_eq!(press(Key::PageDown), 350.0, "with nothing focused either");
    assert_eq!(press(Key::End), 39_600.0);
    assert_eq!(press(Key::PageUp), 39_250.0);
    assert_eq!(press(Key::Home), 0.0);
    ui.focus_key("row1");
    ui.press(Key::PageDown);
    assert_eq!(ui.scroll_offset("list"), 350.0);
    assert_eq!(ui.focused_key().as_deref(), Some("row1"));
}

#[test]
fn any_row_can_be_scrolled_to_and_moves_no_further_than_it_must() {
    let mut ui = Ui::new(Size::new(400.0, 400.0), column().child(big_list(1_000_000)));
    assert!(ui.scroll_to_row("list", 600_000));
    assert_eq!(ui.scroll_offset("list"), 600_001.0 * 40.0 - 400.0);
    assert!(ui.rect_of("row600000").is_some());
    assert!(ui.scroll_to_row("list", 599_995), "one that's showing already");
    assert_eq!(ui.scroll_offset("list"), 600_001.0 * 40.0 - 400.0);
    assert!(ui.scroll_to_row("list", 10));
    assert_eq!(ui.scroll_offset("list"), 400.0);
    assert!(!ui.scroll_to_row("list", 1_000_000));
    assert!(!ui.scroll_to_row("nothing", 0));
}

#[test]
fn a_long_region_goes_to_its_end_and_back_by_key() {
    let lines =
        (0..300).map(|line| text(format!("Line {line}")).key(format!("line-{line}")).height(20.0 + (line % 7) as f32));
    let mut ui: Ui<()> = Ui::new(Size::new(200.0, 200.0), scroll().key("log").size(200, 200).cull().children(lines));
    assert!(ui.scroll_to_end("log"));
    let last = ui.rect("line-299");
    assert!((last.bottom() - 200.0).abs() < 1.0, "{last:?}");
    assert!(ui.scroll_to_start("log"));
    assert_eq!(ui.rect("line-0").y, 0.0);
    assert!(!ui.scroll_to_end("nothing"));
}
