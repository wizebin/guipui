use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, Function, component};
use guipui::element::{Element, column, row, text};
use guipui::event::{Direction, Event, ItemOver, Key, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::paint::Color;
use guipui::ui::Ui;
use guipui_widgets::badge::{avatar, count_badge};
use guipui_widgets::choice::{segmented, stepper};
use guipui_widgets::color_picker::{ColorPickerProps, color_picker};
use guipui_widgets::controls::{Steps, slider, stepped_slider, switch};
use guipui_widgets::menu::MenuItem;
use guipui_widgets::menu_button::{MenuButtonProps, menu_button};
use guipui_widgets::progress::{level_meter, progress_bar};
use guipui_widgets::reorder::{Heights, Moved, ReorderProps, reorder};
use guipui_widgets::theme::{Theme, Tint};
use guipui_widgets::toast::{Toast, toasts};
use guipui_widgets::tree::{Branch, BranchMoved, Spot, TreeProps, tree};

const THEME: Theme = Theme::DARK;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Set(f32),
    Counted(i32),
    Chosen(usize),
    Gone(u64),
    Picked(Vec<usize>),
    Moved(BranchMoved),
    Color(Color),
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(400.0, 300.0), column().size(400, 300).child(root))
}

const POINTS: Steps = Steps { least: 8.0, most: 72.0, step: 2.0, say: |size| format!("{size} points") };

#[test]
fn a_stepped_slider_says_its_value_and_moves_by_whole_steps() {
    let mut ui = ui(stepped_slider(&THEME, 12.0, POINTS, Msg::Set).key("size").label("Size").width(212));
    let size = ui.by_role(Role::Slider, "Size");
    assert_eq!((size.value_text.as_deref(), size.value), (Some("12 points"), Some(12.0)));
    ui.focus_key("size");
    assert_eq!(ui.nav(Direction::Right).messages, [Msg::Set(14.0)]);
    assert_eq!(ui.nav(Direction::Left).messages, [Msg::Set(10.0)]);
    let middle = ui.rect("size").center();
    assert_eq!(ui.click(middle).messages, [Msg::Set(40.0)]);
}

#[test]
fn a_step_is_never_too_small_for_an_arrow_and_tenths_come_out_whole() {
    let tenths = Steps { least: 0.0, most: 1000.0, step: 0.1, say: |value| value.to_string() };
    let right = |slider: Element<Msg>| {
        let mut ui = ui(slider.key("size"));
        ui.focus_key("size");
        ui.nav(Direction::Right).messages
    };
    assert_eq!(right(stepped_slider(&THEME, 0.2, tenths, Msg::Set)), [Msg::Set(0.3)]);
    assert_eq!(right(stepped_slider(&THEME, 1000.0, tenths, Msg::Set)), [Msg::Set(1000.0)]);
    assert_eq!(right(slider(&THEME, 0.97, Msg::Set)), [Msg::Set(1.0)]);
}

#[test]
fn what_is_done_and_how_loud_it_is_are_read_out() {
    let bars = column::<Msg>()
        .child(progress_bar(&THEME, Some(0.5), "Copying"))
        .child(progress_bar(&THEME, None, "Looking"))
        .child(level_meter(&THEME, 2.0, "Volume"));
    let mut ui = ui(bars);
    assert_eq!(ui.by_role(Role::Progress, "Copying").value, Some(0.5));
    assert_eq!(ui.by_role(Role::Progress, "Looking").value, None);
    assert_eq!(ui.by_role(Role::Meter, "Volume").value, Some(1.0));
}

#[test]
fn a_badge_counts_up_to_a_hundred_and_a_face_has_a_name() {
    assert!(count_badge::<Msg>(&THEME, 0).is_none());
    let mut ui = ui(row().child(count_badge(&THEME, 250)).child(avatar("Fern Hollow", 40.0).key("face")));
    assert_eq!(ui.visible_texts(), ["99+", "FH"]);
    assert_eq!(ui.by_role(Role::Image, "Fern Hollow").name, "Fern Hollow");
    assert_eq!(ui.rect("face").size(), Size::new(40.0, 40.0));
}

#[test]
fn one_of_a_few_is_chosen_and_a_number_is_counted() {
    let count = stepper(&THEME, "guests", 8, (1, 8), Msg::Counted).label("Guests");
    let mut ui = ui(row().child(segmented(&THEME, "span", &["Day", "Week"], 0, Msg::Chosen)).child(count));
    assert_eq!(ui.click_key("span-1").messages, [Msg::Chosen(1)]);
    assert_eq!(ui.click_key("guests-less").messages, [Msg::Counted(7)]);
    assert_eq!(ui.click_key("guests-more").messages, [], "there's no room for more");
}

#[test]
fn a_notice_goes_away_by_itself() {
    let saved = [Toast { id: 7, words: "Saved".into(), tint: Tint::Good }];
    let mut ui = ui(toasts(&saved, 2.0, Msg::Gone));
    assert_eq!(ui.run(1.5), []);
    assert_eq!(ui.run(1.0), [Msg::Gone(7)]);
    assert_eq!(ui.click_key("toast-close-7").messages, [Msg::Gone(7)]);
}

#[test]
fn a_colour_is_picked_by_its_code() {
    let props = ColorPickerProps { name: "ink".into(), value: Color::BLACK, on_change: Callback::new(Msg::Color) };
    let mut ui = ui(color_picker(props));
    ui.click_key("ink-hex");
    ui.handle(Event::Key(Key::End));
    for _ in 0..7 {
        ui.press(Key::Backspace);
    }
    assert_eq!(ui.type_text("#ff0000").messages, [Msg::Color(Color::hex(0xff_0000))]);
}

fn food() -> Arc<Vec<Branch>> {
    let fruit = Branch::holding("Fruit", vec![Branch::leaf("Apple"), Branch::leaf("Pear")]);
    Arc::new(vec![fruit, Branch::leaf("Nut"), Branch::leaf("Seed")])
}

fn props() -> TreeProps<Msg> {
    TreeProps {
        selected: Some(vec![0]),
        picks_all: true,
        aside: Some(Function::new(|path: Vec<usize>| (path == [1]).then(|| text("12")))),
        on_move: Callback::new(Msg::Moved),
        ..TreeProps::new("food", food(), Callback::new(Msg::Picked))
    }
}

#[test]
fn a_tree_can_pick_what_holds_others_and_open_by_its_arrow() {
    let mut ui = ui(tree(props()));
    assert_eq!(ui.by_role(Role::TreeItem, "Fruit").selected, Some(true));
    assert_eq!(ui.click_key("food-Fruit").messages, [Msg::Picked(vec![0])]);
    assert!(ui.find("food-Fruit-Apple").is_none());
    ui.click_key("food-Fruit-fold");
    assert!(ui.find("food-Fruit-Apple").is_some());
    assert!(ui.visible_texts().contains(&"12".to_owned()));
}

fn planted(cx: &mut Cx, _: &()) -> Element<Msg> {
    let branches = cx.state("branches", food);
    let change = branches.setter();
    let on_move =
        Callback::new(move |moved: BranchMoved| change.update(move |branches| moved.apply(Arc::make_mut(branches))));
    tree(TreeProps {
        starts_open: vec![vec![0]],
        on_move,
        ..TreeProps::new("food", branches.get().clone(), Callback::new(Msg::Picked))
    })
}

#[test]
fn a_branch_is_dragged_elsewhere_and_what_was_open_stays_so() {
    let mut still = ui(tree(props()));
    let (nut, fruit) = (still.rect("food-Nut").center(), still.rect("food-Fruit").center());
    let told = still.drag_mouse(nut, fruit, 4).messages;
    assert_eq!(told, [Msg::Moved(BranchMoved { from: vec![1], to: vec![0], spot: Spot::Inside })]);
    assert_eq!(still.drag_mouse(nut, Point::new(nut.x, nut.y + 5.0), 1).messages, [], "not into itself");
    let mut ui = ui(component(planted, ()));
    let (fruit, seed) = (ui.rect("food-Fruit").center(), ui.rect("food-Seed"));
    ui.drag_mouse(fruit, Point::new(fruit.x, seed.bottom() - 2.0), 4);
    assert_eq!(ui.visible_texts(), ["Nut", "Seed", "Fruit", "Apple", "Pear"]);
}

#[test]
fn what_is_open_stays_so_as_others_come_before_it() {
    let shown = |branches: Vec<Branch>| {
        let opened = vec![vec![1]];
        let props = TreeProps::new("food", Arc::new(branches), Callback::new(Msg::Picked));
        column().size(400, 300).child(tree(TreeProps { starts_open: opened, ..props }))
    };
    let fruit = || Branch::holding("Fruit", vec![Branch::leaf("Apple")]);
    let bread = || Branch::holding("Bread", vec![Branch::leaf("Rye")]);
    let mut ui = Ui::new(Size::new(400.0, 300.0), shown(vec![bread(), fruit()]));
    assert_eq!(ui.visible_texts(), ["Bread", "Fruit", "Apple"]);
    ui.set_root(shown(vec![Branch::leaf("Water"), bread(), Branch::holding("Fruit", Vec::new()), fruit()]));
    assert_eq!(ui.visible_texts(), ["Water", "Bread", "Fruit", "Fruit"], "the second of a name is another");
    ui.set_root(shown(vec![Branch::leaf("Water"), fruit(), bread()]));
    assert_eq!(ui.visible_texts(), ["Water", "Fruit", "Apple", "Bread"]);
}

#[test]
fn a_tree_of_very_many_makes_only_the_lines_in_view() {
    let branches = (0..50_000).map(|place| Branch::leaf(format!("File {place}"))).collect();
    let props = TreeProps { scrolls: true, ..TreeProps::new("files", Arc::new(branches), Callback::new(Msg::Picked)) };
    let mut ui = ui(tree(props));
    assert!(ui.visible_texts().len() < 100);
    assert!(ui.scroll_to_row("files", 49_999));
    assert!(ui.visible_texts().contains(&"File 49999".to_owned()));
}

#[test]
fn an_application_can_say_which_branches_are_open() {
    #[derive(Clone, Debug, PartialEq)]
    enum Told {
        Picked(Vec<usize>),
        Opened(Vec<usize>, bool),
    }
    let branches = Arc::new(vec![
        Branch::holding("Fruit", vec![Branch::leaf("Apple")]),
        Branch::holding("Nuts", vec![Branch::leaf("Hazel")]),
    ]);
    let props = |open: Vec<Vec<usize>>| TreeProps {
        open: Some(Arc::new(open)),
        on_open: Callback::new(|(path, open)| Told::Opened(path, open)),
        ..TreeProps::new("food", branches.clone(), Callback::new(Told::Picked))
    };
    assert_eq!(props(vec![vec![0]]).line_of(&[1]), Some(2));
    assert_eq!(props(vec![vec![0]]).line_of(&[1, 0]), None);
    let mut ui = Ui::new(Size::new(300.0, 300.0), tree(props(vec![vec![0]])));
    assert_eq!(ui.click_key("food-Fruit").messages, [Told::Opened(vec![0], false)]);
    assert!(ui.find("food-Fruit-Apple").is_some(), "it's the application's to close");
    ui.set_root(tree(props(vec![vec![1]])));
    assert!(ui.find("food-Fruit-Apple").is_none());
    assert!(ui.find("food-Nuts-Hazel").is_some());
}

#[test]
fn a_long_menu_scrolls_and_stays_in_the_window() {
    let items =
        Function::new(|()| (0..60).map(|at| MenuItem::new(format!("Line {at}"), at).key(at.to_string())).collect());
    let opener = menu_button(MenuButtonProps::new("open", "Open", items));
    let mut ui = Ui::new(Size::new(300.0, 600.0), row::<usize>().child(opener));
    ui.click_key("open");
    ui.run(0.3);
    assert!(ui.rect("59").height > 20.0);
    for _ in 0..59 {
        ui.press(Key::Down);
    }
    ui.run(0.5);
    assert_eq!(ui.focused_key().as_deref(), Some("59"));
    assert!(ui.rect("59").bottom() <= 600.0);
}

fn in_order(keys: usize) -> ReorderProps<String> {
    let keys: Vec<Arc<str>> = (0..keys).map(|place| place.to_string().into()).collect();
    let line = Function::new(|place: usize| {
        column().height(30 + place % 3 * 10).key(format!("row-{place}")).focusable(true).child(text("row"))
    });
    ReorderProps::new("list", keys, line, Callback::new(|moved: Moved| format!("{} to {}", moved.from, moved.to)))
}

#[test]
fn rows_put_in_order_leave_other_items_alone() {
    let around = column().size(200, 300).on_item_drop(|over: &ItemOver| over.item.to_string());
    let page = row().child(column().size(40, 40).drag_item("mine")).child(around.child(reorder(in_order(3))));
    let mut ui = Ui::new(Size::new(300.0, 300.0), page);
    for to in [Point::new(100.0, 250.0), Point::new(100.0, 60.0)] {
        assert_eq!(ui.drag_mouse(Point::new(20.0, 20.0), to, 10).messages, ["mine"]);
    }
    let own = ui.rect("row-0").center();
    assert!(ui.drag_mouse(own, Point::new(own.x, own.y + 12.0), 10).messages.is_empty(), "it's still where it was");
}

#[test]
fn a_row_that_was_just_focused_moves_with_the_keys() {
    let mut ui = Ui::new(Size::new(300.0, 300.0), column().child(reorder(in_order(3))));
    ui.focus_key("row-0");
    assert_eq!(ui.press_shortcut(&Shortcut::new(Key::Down).alt()).messages, ["0 to 1"]);
}

#[test]
fn long_rows_that_differ_are_only_made_in_view() {
    let props = ReorderProps { heights: Heights::About(40.0), ..in_order(5000) };
    let mut ui = Ui::new(Size::new(300.0, 300.0), column().fill().child(reorder(props)));
    assert!(ui.find("row-0").is_some() && ui.find("row-100").is_none());
    ui.scroll_to_row("list", 4000);
    assert!(ui.find("row-4000").is_some());
    let (from, below) = (ui.rect("row-4000").center(), ui.rect("row-3998").center());
    assert_eq!(ui.drag_mouse(from, below, 10).messages.len(), 1);
}

#[test]
fn choices_share_the_room_and_are_never_cut_short_and_a_switch_with_no_words_is_no_wider() {
    let choices = |width: Option<f32>| {
        let control = segmented(&THEME, "span", &["Day", "The whole week"], 0, Msg::Chosen);
        let around = if let Some(width) = width { column().width(width) } else { row() };
        let mut ui = ui(around.child(control));
        (ui.rect("span-0"), ui.rect("span-1"))
    };
    let ((day, week), (wide_day, wide_week)) = (choices(None), choices(Some(300.0)));
    assert!(week.width > day.width + 30.0, "{day:?} {week:?}");
    assert!((wide_week.right() - 296.0).abs() < 1.5, "{wide_week:?}");
    assert!((wide_day.width - day.width - (wide_week.width - week.width)).abs() < 0.5);
    let (over, under) = choices(Some(130.0));
    assert!(under.y >= over.bottom() && under.width >= week.width, "{over:?} {under:?} {week:?}");
    let mut bare = ui(row().child(switch(&THEME, true, "").key("bare")));
    assert_eq!(bare.rect("bare").width, 48.0);
}
