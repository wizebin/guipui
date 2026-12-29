use guipui::element::{Element, column, row, scroll, spacer, stack, text, tiles, wrap};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::style::{Align, Justify, Length};
use guipui::ui::Ui;

type El = Element<()>;

fn ui(root: El) -> Ui<()> {
    Ui::new(Size::new(400.0, 300.0), root)
}

fn block(key: &str, width: f32, height: f32) -> El {
    column().key(key).size(width, height)
}

#[test]
fn column_stacks_children_with_padding_and_gap() {
    let mut ui = ui(column().pad(10.0).gap(5.0).child(block("a", 50.0, 20.0)).child(block("b", 50.0, 30.0)));
    assert_eq!(ui.rect("a"), Rect::new(10.0, 10.0, 50.0, 20.0));
    assert_eq!(ui.rect("b"), Rect::new(10.0, 35.0, 50.0, 30.0));
}

#[test]
fn fit_children_stretch_across_by_default() {
    let mut ui = ui(column().child(column().key("bar").height(Length::Px(10.0))));
    assert_eq!(ui.rect("bar"), Rect::new(0.0, 0.0, 400.0, 10.0));
}

#[test]
fn expand_shares_leftover_space_by_weight() {
    let mut ui = ui(row()
        .gap(10.0)
        .child(block("fixed", 90.0, 10.0))
        .child(column().key("one").expand(1.0))
        .child(column().key("two").expand(2.0)));
    assert_eq!(ui.rect("one").width, 290.0 / 3.0);
    assert_eq!(ui.rect("two").width, 290.0 * 2.0 / 3.0);
    assert_eq!(ui.rect("two").right(), 400.0);
    assert_eq!(ui.rect("one").height, 300.0);
}

#[test]
fn justify_places_leftover_space() {
    let positions = |justify: Justify| {
        let mut ui = ui(row().justify(justify).child(block("a", 100.0, 10.0)).child(block("b", 100.0, 10.0)));
        (ui.rect("a").x, ui.rect("b").x)
    };
    assert_eq!(positions(Justify::Start), (0.0, 100.0));
    assert_eq!(positions(Justify::Center), (100.0, 200.0));
    assert_eq!(positions(Justify::End), (200.0, 300.0));
    assert_eq!(positions(Justify::SpaceBetween), (0.0, 300.0));
}

#[test]
fn cross_alignment_uses_content_size() {
    // Fixed glyphs: 16px text is 8px per character and 20px tall.
    let mut ui = ui(column().align(Align::Center).child(text("hello").key("label")));
    assert_eq!(ui.rect("label"), Rect::new(180.0, 0.0, 40.0, 20.0));
}

#[test]
fn text_wraps_to_its_width() {
    let mut ui = ui(column().child(
        column().width(Length::Px(100.0)).align_x(Align::Start).child(text("one two three four five").key("label")),
    ));
    assert_eq!(ui.rect("label").height, 60.0);
}

#[test]
fn parent_fraction_and_min_max() {
    let mut ui = ui(column()
        .child(column().key("half").height(Length::Parent(0.5)))
        .child(column().key("capped").expand(1.0).max_height(40.0))
        .child(column().key("floored").height(Length::Px(1.0)).min_height(25.0)));
    assert_eq!(ui.rect("half").height, 150.0);
    assert_eq!(ui.rect("capped").height, 40.0);
    assert_eq!(ui.rect("floored"), Rect::new(0.0, 190.0, 400.0, 25.0));
}

#[test]
fn stack_aligns_children_to_corners() {
    let mut ui = ui(stack()
        .padding(Insets::all(8.0))
        .child(column().key("layer"))
        .child(block("top_right", 50.0, 20.0).align_x(Align::End).align_y(Align::Start))
        .child(block("centre", 60.0, 40.0).align_x(Align::Center).align_y(Align::Center))
        .child(block("bottom_left", 30.0, 30.0).align_x(Align::Start).align_y(Align::End)));
    assert_eq!(ui.rect("layer"), Rect::new(8.0, 8.0, 384.0, 284.0));
    assert_eq!(ui.rect("top_right"), Rect::new(342.0, 8.0, 50.0, 20.0));
    assert_eq!(ui.rect("centre"), Rect::new(170.0, 130.0, 60.0, 40.0));
    assert_eq!(ui.rect("bottom_left"), Rect::new(8.0, 262.0, 30.0, 30.0));
}

fn panel(lines: usize) -> El {
    scroll().key("scroll").child(
        column()
            .expand(1.0)
            .children((0..lines).map(|line| text(format!("line {line}"))))
            .child(spacer())
            .child(text("Footer").key("footer")),
    )
}

#[test]
fn footer_sits_at_the_bottom_of_short_scroll_content() {
    let mut ui = ui(panel(2));
    assert_eq!(ui.rect("footer").bottom(), 300.0);
    assert_eq!(ui.find("scroll").unwrap().scroll.unwrap().max_offset(), 0.0);
}

#[test]
fn footer_follows_long_scroll_content() {
    let mut ui = ui(panel(30));
    assert_eq!(ui.rect("footer").y, 600.0);
    assert_eq!(ui.find("scroll").unwrap().scroll.unwrap().max_offset(), 620.0 - 300.0);
}

#[test]
fn screen_lengths_are_fractions_of_the_whole_surface() {
    let nested =
        column().child(column().key("tall").max_height(Length::Screen(0.5)).height(1000).width(Length::Screen(0.25)));
    let mut ui = ui(column().pad(50).child(column().height(100).child(nested)));
    assert_eq!(ui.rect("tall").height, 150.0, "half the 300px surface, not half the 100px parent");
    assert_eq!(ui.rect("tall").width, 100.0);
}

#[test]
fn bounds_apply_before_content_is_measured() {
    let squares = (0..10).map(|index| column().key(format!("square{index}")).size(50, 50));
    let grid = guipui::element::wrap().width(1000).max_width(Length::Parent(1.0)).children(squares);
    let mut ui = ui(column().child(grid).child(block("after", 10.0, 10.0)));
    assert_eq!(ui.rect("square8").y, 50.0);
    assert_eq!(ui.rect("after").y, 100.0);
}

#[test]
fn scroll_regions_cut_content_off_at_their_padding_edge() {
    let region = scroll().key("region").height(Length::Px(100.0)).pad(8).child(block("row", 50.0, 30.0));
    let mut ui = ui(column().child(region));
    let layout = ui.layout();
    let (region, row) = (layout.find("region").unwrap(), layout.find("row").unwrap());
    assert_eq!(row.rect.y, region.rect.y + 8.0, "content starts inside the padding");
    assert_eq!((row.clip.y, row.clip.height), (region.rect.y, region.rect.height), "but shows in it");
}

#[test]
fn edges_can_be_moved_onto_whole_pixels() {
    let third = |key: &str| column::<()>().key(key).expand(1).height(10);
    let root = row().size(100, 10).child(third("first")).child(third("second")).child(third("third"));
    let mut ui = Ui::new(Size::new(100.0, 10.0), root);
    assert!((ui.rect("second").x - 33.333).abs() < 0.01);
    // At one and a half physical pixels to a logical one, edges land on thirds of a logical pixel.
    ui.set_pixel_snap(Some(1.5));
    let (first, second, third) = (ui.rect("first"), ui.rect("second"), ui.rect("third"));
    for edge in [second.x, third.x] {
        assert!(((edge * 1.5).round() - edge * 1.5).abs() < 1e-4, "{edge} is on a physical pixel");
    }
    assert!((first.right() - second.x).abs() < 1e-4 && (second.right() - third.x).abs() < 1e-4, "and boxes still meet");
    assert_eq!(third.right(), 100.0);
}

#[test]
fn tiles_fit_as_many_columns_as_there_is_room_for() {
    let card = |key: &str, height: f32| column::<()>().key(key).height(height);
    let page = |width: f32| {
        let cards = guipui::element::tiles(100).gap(10).children([
            card("first", 40.0),
            card("second", 60.0),
            card("third", 30.0),
        ]);
        Ui::new(Size::new(width, 400.0), column().size(width, 400).child(cards.key("cards")))
    };
    let mut wide = page(330.0);
    let second = wide.rect("second");
    assert!((second.x - 113.333).abs() < 0.01 && (second.width - 103.333).abs() < 0.01, "{second:?}");
    assert_eq!(wide.rect("first").height, 60.0, "a row is as tall as its tallest");
    let mut narrow = page(220.0);
    assert_eq!(narrow.rect("second"), Rect::new(115.0, 0.0, 105.0, 60.0));
    assert_eq!(narrow.rect("third"), Rect::new(0.0, 70.0, 105.0, 30.0));
    assert_eq!(narrow.rect("cards").height, 100.0);
    assert_eq!(page(90.0).rect("third").y, 120.0, "and never fewer than one");
}

#[test]
fn a_row_is_as_tall_as_its_children_are_at_the_widths_they_end_up_with() {
    let tiles = wrap().children((0..3).map(|index| block(&format!("tile-{index}"), 120.0, 200.0)));
    let sharing = row().key("sharing").child(column().expand(1).child(tiles)).child(block("beside", 150.0, 50.0));
    let mut ui = ui(scroll().key("page").size(400, 300).child(sharing).child(block("after", 50.0, 20.0)));
    assert_eq!(ui.rect("tile-2"), Rect::new(0.0, 200.0, 120.0, 200.0));
    assert_eq!(ui.rect("sharing").height, 400.0);
    assert_eq!(ui.rect("after").y, 400.0, "what follows starts below it, not over it");
    ui.scroll_by(Point::new(200.0, 150.0), 1000.0);
    assert_eq!(ui.scroll_offset("page"), 120.0, "and the page scrolls to its end");
}

#[test]
fn what_is_inside_something_centred_moves_together() {
    let cards = || tiles(210).gap(10).children((0..4).map(|_| column::<()>().height(20)));
    let widths = |width: f32| {
        let root = column().align(Align::Center).child(cards().key("cards").width(877));
        let mut ui = Ui::new(Size::new(width, 100.0), root);
        ui.set_pixel_snap(Some(1.0));
        ui.layout().nodes.iter().skip(2).map(|card| card.rect.width).collect::<Vec<_>>()
    };
    for width in 1000..1010 {
        assert_eq!(widths(width as f32), widths(1000.0), "{width}");
    }
}

#[test]
fn what_a_limited_share_leaves_goes_to_the_others() {
    let limited = column().key("limited").expand(1).max_width(100);
    let mut ui = ui(row().size(400, 20).child(limited).child(column().key("rest").expand(1)));
    assert_eq!((ui.rect("limited").width, ui.rect("rest").width), (100.0, 300.0));
}

#[test]
fn a_share_with_a_large_minimum_takes_from_the_others() {
    let large = column().key("large").expand(1).min_width(300);
    let mut ui = ui(row().size(400, 20).child(large).child(column().key("rest").expand(1)));
    assert_eq!((ui.rect("large").width, ui.rect("rest").width), (300.0, 100.0));
}

#[test]
fn what_scrolls_has_the_room_there_is_only_if_what_holds_it_does() {
    for (weight, expected) in [(0, 900.0), (1, 260.0)] {
        let rows = scroll().key("rows").child(column().height(900));
        let page = column::<()>().size(100, 300).child(column().height(40)).child(column().expand(weight).child(rows));
        assert_eq!(Ui::new(Size::new(100.0, 300.0), page).layout().find("rows").unwrap().rect.height, expected);
    }
}

#[test]
fn shares_are_of_what_is_left_whatever_is_inside() {
    let part = |key: &'static str, height: i32| column::<()>().key(key).child(column().height(height));
    let page = column().size(100, 300).child(part("small", 20).expand(1));
    let page = page.child(part("large", 100).height(Length::Fill(1.0))).child(column().height(60));
    let ui = &mut Ui::new(Size::new(100.0, 300.0), page);
    assert_eq!(["small", "large"].map(|key| ui.layout().find(key).unwrap().rect.height), [120.0, 120.0]);
}

#[test]
fn a_wrap_asks_for_what_is_in_it_and_grows_that_in_what_it_is_given() {
    let parts =
        || wrap().key("wrap").children([20, 60].map(|wide| row().key(format!("{wide}")).size(wide, 10).expand(1)));
    let mut ui: Ui<()> = Ui::new(Size::new(200.0, 100.0), column().fill().child(row().child(parts())));
    assert_eq!(ui.rect("wrap").width, 80.0);
    let mut stretched: Ui<()> = Ui::new(Size::new(200.0, 100.0), column().fill().child(parts()));
    assert_eq!(
        (stretched.rect("wrap").width, stretched.rect("20").width, stretched.rect("60").width),
        (200.0, 80.0, 120.0)
    );
}
