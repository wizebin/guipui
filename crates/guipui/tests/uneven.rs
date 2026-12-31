use guipui::component::{Cx, component};
use guipui::element::{Element, column, input, scroll, text, tile_list, uneven_list};
use guipui::event::{Event, Key};
use guipui::geometry::{Point, Rect, Size};
use guipui::ui::Ui;

const VIEW: Size = Size::new(300.0, 200.0);

type Row = (usize, f32);

fn rows(rows: &[Row], guess: f32) -> Element<()> {
    let shown = rows.to_vec();
    uneven_list(rows.len(), guess, move |place| {
        let (name, height) = shown[place];
        column().key(format!("row{name}")).height(height).child(text(format!("{name}")))
    })
    .key("list")
    .gap(3)
    .fill()
}

fn chat(rows_shown: &[Row]) -> Element<()> {
    rows(rows_shown, 30.0).sticks_to_end()
}

fn some(names: std::ops::Range<usize>) -> Vec<Row> {
    names.map(|name| (name, 20.0 + (name * 37 % 50) as f32)).collect()
}

fn top_of(ui: &mut Ui<()>, name: usize) -> f32 {
    ui.rect_of(&format!("row{name}")).unwrap_or_else(|| panic!("row {name} isn't made")).y
}

fn shown(ui: &mut Ui<()>) -> Vec<(String, Rect)> {
    let view = ui.rect("list");
    let nodes = &ui.layout().nodes;
    let rows =
        nodes.iter().filter_map(|node| Some((node.key.clone().filter(|key| key.starts_with("row"))?, node.rect)));
    let mut rows: Vec<(String, Rect)> =
        rows.filter(|(_, rect)| rect.bottom() > view.y + 0.01 && rect.y < view.bottom() - 0.01).collect();
    rows.sort_by(|one, other| one.1.y.total_cmp(&other.1.y));
    rows
}

#[test]
fn a_chat_starts_and_stays_at_its_end() {
    let mut messages = some(0..10_000);
    let mut ui = Ui::new(VIEW, chat(&messages));
    assert!(ui.layout().nodes.len() < 60, "only those near the view are made");
    for name in 10_000..10_020 {
        let last = messages.last().expect("there are some").0;
        assert_eq!(ui.rect(&format!("row{last}")).bottom(), 200.0);
        messages.push((name, 90.0 - (name % 60) as f32));
        ui.set_root(chat(&messages));
    }
    ui.resize(Size::new(300.0, 120.0));
    assert_eq!(ui.rect("row10019").bottom(), 120.0, "as when a keyboard comes up");
}

#[test]
fn what_is_being_read_holds_still_as_messages_come_at_either_end() {
    let mut messages = some(100..400);
    let mut ui = Ui::new(VIEW, chat(&messages));
    ui.scroll_by(Point::new(50.0, 50.0), -2_345.0);
    let before = shown(&mut ui);
    messages.push((400, 77.0));
    ui.set_root(chat(&messages));
    assert_eq!(shown(&mut ui), before, "with one more at the end");
    let mut older = some(40..100);
    older.append(&mut messages);
    ui.set_root(chat(&older));
    assert_eq!(shown(&mut ui), before, "with sixty more at the start");
    older.retain(|(name, _)| name % 7 != 0 || before.iter().any(|(key, _)| *key == format!("row{name}")));
    ui.set_root(chat(&older));
    assert_eq!(shown(&mut ui), before, "with some gone here and there");
    assert!(ui.scroll_to_end("list"));
    assert_eq!(ui.rect("row400").bottom(), 200.0);
}

#[test]
fn a_row_out_of_sight_that_grows_moves_nothing_in_sight() {
    let mut messages = some(0..200);
    let mut ui = Ui::new(VIEW, rows(&messages, 30.0));
    assert!(ui.scroll_to_row("list", 100));
    ui.scroll_by(Point::new(50.0, 50.0), 13.0);
    let names: Vec<String> = shown(&mut ui).into_iter().map(|(key, _)| key).collect();
    let (partly, second) = (names[0].clone(), names[1].clone());
    let before = ui.rect(&second);
    for (name, height) in &mut messages {
        if format!("row{name}") == partly {
            *height += 41.0;
        }
    }
    ui.set_root(rows(&messages, 30.0));
    assert_eq!(ui.rect(&second), before, "the one half out of sight grew upwards");
}

#[test]
fn it_shows_what_a_scroll_with_all_of_them_made_would() {
    let mut seed = 7_u64;
    let mut next = move |most: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize % most
    };
    for guess in [1.0, 30.0, 400.0] {
        let all = some(0..300);
        let plain = |rows: &[Row]| {
            let rows = rows.iter().map(|(name, height)| column().key(format!("row{name}")).height(*height));
            scroll::<()>().key("list").gap(3).fill().children(rows)
        };
        let mut ui = Ui::new(VIEW, rows(&all, guess));
        let mut whole = Ui::new(VIEW, plain(&all));
        for step in 0..400 {
            let middle = Point::new(50.0, 50.0);
            match next(12) {
                0 => {
                    assert!(ui.scroll_to_end("list") && whole.scroll_to_end("list"));
                }
                1 => {
                    assert!(ui.scroll_to_start("list") && whole.scroll_to_start("list"));
                }
                2 => {
                    let row = next(300);
                    assert!(ui.scroll_to_row("list", row));
                    let top = top_of(&mut ui, row);
                    assert!(top >= -0.01 && top + all[row].1 <= 200.01, "row {row} is at {top}");
                    let there = top_of(&mut whole, row);
                    whole.scroll_by(middle, there - top);
                }
                _ => {
                    let amount = next(300) as f32 - 150.0;
                    ui.scroll_by(middle, amount);
                    whole.scroll_by(middle, amount);
                }
            }
            let (ours, theirs) = (shown(&mut ui), shown(&mut whole));
            assert_eq!(ours.len(), theirs.len(), "step {step} with a guess of {guess}: {ours:?} {theirs:?}");
            for ((key, rect), (other, wanted)) in ours.iter().zip(&theirs) {
                assert!(
                    key == other && (rect.y - wanted.y).abs() < 0.1,
                    "step {step}, {guess}: {key} {rect:?} {wanted:?}"
                );
                assert!((rect.height - wanted.height).abs() < 0.1);
            }
            assert!(ui.layout().nodes.len() < 60);
        }
    }
}

fn counter(cx: &mut Cx, name: &usize) -> Element<()> {
    let count = cx.state("count", || 0usize);
    let next = count.get() + 1;
    column()
        .key(format!("row{name}"))
        .height(20 + 10 * count.get())
        .on_press(count.set(next))
        .child(text(format!("{name}: {}", count.get())))
}

#[test]
fn rows_keep_their_state_as_others_come_and_grow_with_it() {
    let page = |first: usize, count: usize| {
        let row = move |place| component(counter, first + place).key(format!("own{}", first + place));
        uneven_list::<()>(count, 20, row).key("list").fill()
    };
    let mut ui = Ui::new(VIEW, page(5, 40));
    ui.click_key("row6");
    ui.click_key("row6");
    assert_eq!(ui.rect("row6"), Rect::new(0.0, 20.0, 300.0, 40.0));
    assert_eq!(ui.rect("row7").y, 60.0);
    ui.set_root(page(3, 42));
    assert!(ui.visible_texts().contains(&"6: 2".to_owned()), "{:?}", ui.visible_texts());
}

#[test]
fn a_focused_row_stays_when_scrolled_away_and_when_others_come() {
    let page = |first: usize| {
        let field = move |place| input("").key(format!("field{}", first + place)).height(20 + (first + place) % 9);
        uneven_list::<()>(500, 25, field).key("list").fill()
    };
    let mut ui = Ui::new(VIEW, page(50));
    ui.focus_key("field51");
    ui.scroll_by(Point::new(50.0, 50.0), 5_000.0);
    assert_eq!(ui.focused_key().as_deref(), Some("field51"));
    ui.set_root(page(40));
    assert_eq!(ui.focused_key().as_deref(), Some("field51"));
    ui.handle(Event::Key(Key::End));
    assert!(ui.scroll_to_row("list", 0));
    assert!(ui.rect_of("field40").is_some());
}

#[test]
fn odd_lists_do_no_harm() {
    for (count, guess) in [(0, 30.0), (1, 0.0), (3, f32::NAN), (5, -10.0), (4, f32::INFINITY)] {
        let page = uneven_list::<()>(count, guess, |place| column().key(format!("row{place}")).height(place * 10));
        let mut ui = Ui::new(VIEW, page.key("list").fill().sticks_to_end());
        for amount in [50.0, -500.0, 5_000.0] {
            ui.scroll_by(Point::new(50.0, 50.0), amount);
        }
        assert_eq!(ui.rect_of("row0").is_some(), count > 0, "{count} rows guessed at {guess}");
        assert!(ui.scroll_to("list", 0.0));
        assert_eq!(ui.scroll_offset("list"), 0.0);
    }
}

#[test]
fn a_plain_scroll_sticks_to_its_end_too() {
    let page = |count: usize| {
        let lines = (0..count).map(|line| text(format!("{line}")).key(format!("line{line}")).height(20));
        scroll::<()>().key("log").fill().sticks_to_end().children(lines)
    };
    let mut ui = Ui::new(VIEW, page(100));
    assert_eq!(ui.scroll_offset("log"), 1_800.0);
    ui.set_root(page(101));
    assert_eq!(ui.scroll_offset("log"), 1_820.0);
    ui.scroll_by(Point::new(50.0, 50.0), -30.0);
    ui.set_root(page(102));
    assert_eq!(ui.scroll_offset("log"), 1_790.0, "not once it's been scrolled back");
    ui.scroll_by(Point::new(50.0, 50.0), 500.0);
    ui.set_root(page(110));
    assert_eq!(ui.scroll_offset("log"), 2_000.0, "and again once it's at the end");
}

#[test]
fn a_region_scrolls_to_an_offset() {
    let mut ui = Ui::new(VIEW, scroll::<()>().key("log").fill().child(column().height(1_000)));
    assert!(ui.scroll_to("log", 123.0));
    assert_eq!(ui.scroll_offset("log"), 123.0);
    assert!(ui.scroll_to("log", 9_999.0));
    assert_eq!(ui.scroll_offset("log"), 800.0);
    assert!(!ui.scroll_to("nothing", 1.0));
}

#[test]
fn tiles_flow_again_as_the_width_changes_and_few_are_made() {
    let tile = |place: usize| column().key(format!("tile{place}")).on_press(());
    let page = tile_list::<()>(10_001, 90, 50, tile).key("list").gap(10).fill();
    let mut ui = Ui::new(Size::new(300.0, 200.0), page);
    assert_eq!(ui.rect("tile4"), Rect::new(310.0 / 3.0, 60.0, 280.0 / 3.0, 50.0));
    assert!(ui.layout().nodes.len() < 25);
    assert!(ui.scroll_to_end("list"));
    assert_eq!(ui.rect("tile10000").bottom(), 200.0);
    ui.resize(Size::new(500.0, 200.0));
    assert!(ui.scroll_to_row("list", 7_003));
    let tile = ui.rect("tile7003");
    assert_eq!((tile.x, tile.width), (306.0, 92.0));
    assert!(tile.y >= 0.0 && tile.bottom() <= 200.0);
}

#[test]
fn it_stays_at_its_start_as_rows_come_to_have_a_height() {
    for empty in [2, 7] {
        let page = |first: f32| {
            let height = move |place: usize| if place < empty { first } else { 56.0 };
            uneven_list(7, 20, move |place| column().key(format!("row{place}")).height(height(place)))
                .key("list")
                .width(100)
                .height(60)
        };
        let mut ui: Ui<()> = Ui::new(VIEW, page(0.0));
        ui.layout();
        ui.set_root(page(56.0));
        assert_eq!(top_of(&mut ui, 0), 0.0, "{empty} were empty");
    }
}
