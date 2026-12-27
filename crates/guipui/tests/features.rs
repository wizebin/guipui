use std::sync::Arc;

use guipui::component::{Cx, component};
use guipui::element::{Element, column, row, stack, text, wrap};
use guipui::event::{Direction, Event, Key, PointerId, PointerKind};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::image::Textures;
use guipui::paint::{Color, Transform};
use guipui::style::{Align, Justify, Length};
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Volume(u32),
    Nudge(Direction),
    Typed(String),
    Enter,
    Close,
    Chime,
    Picked,
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(400.0, 300.0), root)
}

fn block(key: &str, width: f32, height: f32) -> Element<Msg> {
    column().key(key).size(width, height)
}

#[test]
fn margins_space_children_apart() {
    let mut ui = ui(column().child(block("a", 50.0, 20.0).margin(Insets::all(10.0))).child(block("b", 50.0, 20.0)));
    assert_eq!(ui.rect("a"), Rect::new(10.0, 10.0, 50.0, 20.0));
    assert_eq!(ui.rect("b").y, 40.0);
}

#[test]
fn absolute_children_leave_the_flow() {
    let mut ui = ui(column()
        .pad(5.0)
        .child(block("badge", 20.0, 20.0).absolute().align_x(Align::End).margin(Insets::all(2.0)))
        .child(block("first", 50.0, 20.0)));
    assert_eq!(ui.rect("first").y, 5.0, "the badge takes no room");
    assert_eq!(ui.rect("badge"), Rect::new(378.0, 2.0, 20.0, 20.0), "placed against the whole box, padding and all");
}

#[test]
fn wrap_starts_new_lines() {
    let squares = (0..7).map(|index| block(&format!("square{index}"), 100.0, 50.0));
    let mut ui = ui(column().child(wrap().gap(10.0).children(squares)));
    assert_eq!(ui.rect("square2").x, 220.0);
    assert_eq!(ui.rect("square3"), Rect::new(0.0, 60.0, 100.0, 50.0));
    assert_eq!(ui.rect("square6").y, 120.0);
}

#[test]
fn wrapped_lines_are_justified_each_on_their_own() {
    let squares = (0..4).map(|index| block(&format!("square{index}"), 100.0, 50.0));
    let mut ui = ui(column().child(wrap().gap(10.0).justify(Justify::Center).children(squares)));
    assert_eq!(ui.rect("square0").x, 40.0);
    assert_eq!(ui.rect("square3").x, 150.0);
}

#[test]
fn overflowing_rows_shrink_text_to_wrap() {
    let long = "a long description that cannot possibly fit on one line here";
    let mut ui = ui(row().child(block("icon", 100.0, 40.0).shrink(0)).child(text(long).key("words")));
    assert_eq!(ui.rect("icon").width, 100.0, "sizes that won't shrink hold");
    let words = ui.rect("words");
    assert_eq!(words.right(), 400.0);
    assert!(words.height > 20.0, "it wrapped: {words:?}");
}

#[test]
fn fixed_sizes_shrink_down_to_their_content() {
    let card = |key: &str| row().key(key).width(300).child(text("Twelve chars").key(format!("{key}-label")));
    let mut ui = ui(row().child(card("first")).child(card("second")));
    assert_eq!(ui.rect("first").width, 200.0, "two 300px cards share 400px, as in CSS");
    let mut tight = self::ui(column().child(row().width(60).child(card("first")).child(card("second"))));
    assert_eq!(tight.rect("first").width, 48.0, "but never narrower than their text's longest word");
}

#[test]
fn bounds_can_be_fractions_of_the_parent() {
    let mut ui = ui(column().child(column().key("capped").expand(1).max_height(Length::Parent(0.5))));
    assert_eq!(ui.rect("capped").height, 150.0);
}

#[test]
fn sliders_report_where_they_are_pressed_and_dragged() {
    let slider = column().key("volume").size(200.0, 20.0).on_pointer(|event| {
        let along = (event.local.x / event.size.width).clamp(0.0, 1.0);
        Msg::Volume((along * 100.0).round() as u32)
    });
    let mut ui = ui(column().child(slider));
    let pointer = PointerId::MOUSE;
    let down = ui.handle(Event::PointerDown { pointer, position: Point::new(50.0, 10.0), kind: PointerKind::Mouse });
    assert_eq!(down.messages, vec![Msg::Volume(25)]);
    let moved = ui.handle(Event::PointerMove { pointer, position: Point::new(300.0, 10.0), kind: PointerKind::Mouse });
    assert_eq!(moved.messages, vec![Msg::Volume(100)], "clamped past the end");
}

#[test]
fn focused_elements_can_take_navigation() {
    let slider =
        column().key("volume").size(200.0, 20.0).focusable(true).on_nav(|direction| {
            matches!(direction, Direction::Left | Direction::Right).then_some(Msg::Nudge(direction))
        });
    let below = text("below").key("below").on_press(Msg::Picked);
    let mut ui = ui(column().child(slider).child(below));
    ui.nav(Direction::Down);
    assert_eq!(ui.nav(Direction::Right).messages, vec![Msg::Nudge(Direction::Right)]);
    assert_eq!(ui.focused_key().as_deref(), Some("volume"));
    ui.nav(Direction::Down);
    assert_eq!(ui.focused_key().as_deref(), Some("below"));
}

#[test]
fn text_and_keys_go_to_the_focused_field() {
    let field = text("name")
        .key("name")
        .on_text(|typed| Msg::Typed(typed.to_owned()))
        .on_key(|key| (key == Key::Enter).then_some(Msg::Enter));
    let mut ui = ui(column().child(field));
    assert!(!ui.handle(Event::Text("x".into())).consumed, "nothing focused");
    assert!(ui.focus_key("name"));
    assert_eq!(ui.handle(Event::Text("Po".into())).messages, vec![Msg::Typed("Po".into())]);
    assert_eq!(ui.handle(Event::Key(Key::Enter)).messages, vec![Msg::Enter]);
    assert!(!ui.handle(Event::Key(Key::Tab)).consumed);
}

#[test]
fn back_goes_to_the_nearest_handler() {
    let modal = column().key("modal").on_back(Msg::Close).child(text("ok").key("ok").on_press(Msg::Picked));
    let mut ui = ui(stack().child(modal));
    assert_eq!(ui.handle(Event::Back).messages, vec![Msg::Close], "the topmost handler when nothing is focused");
    ui.focus_key("ok");
    assert_eq!(ui.handle(Event::Back).messages, vec![Msg::Close]);
    let mut bare = self::ui(column());
    assert!(!bare.handle(Event::Back).consumed);
}

#[test]
fn appearing_elements_send_their_message_once_after_the_delay() {
    let mut ui = ui(column().child(text("Level up!").key("banner").on_appear(0.5, Msg::Chime)));
    assert!(ui.run(0.4).is_empty());
    assert_eq!(ui.run(0.2), vec![Msg::Chime]);
    assert!(ui.run(1.0).is_empty());
    ui.set_root(column().child(text("Level up!").key("banner").on_appear(0.5, Msg::Chime)));
    assert!(ui.run(1.0).is_empty(), "a rebuild doesn't replay it");
}

#[test]
fn elements_shown_again_later_appear_again() {
    let banner = || column().child(text("Level up!").key("banner").on_appear(0.0, Msg::Chime));
    let mut ui = ui(banner());
    assert_eq!(ui.run(0.1), vec![Msg::Chime]);
    ui.set_root(column());
    assert!(ui.run(1.0).is_empty());
    ui.set_root(banner());
    assert_eq!(ui.run(0.1), vec![Msg::Chime], "it plays again");
}

#[derive(Clone, PartialEq)]
struct CounterProps {
    label: &'static str,
}

fn counter(cx: &mut Cx, props: &CounterProps) -> Element<Msg> {
    let open = cx.state("open", || false);
    let shown = if *open.get() { format!("{} open", props.label) } else { props.label.to_owned() };
    column().child(text(shown).key("label").on_press(open.toggle()))
}

#[test]
fn components_keep_local_state_across_rebuilds() {
    let root = || column().child(component(counter, CounterProps { label: "Bag" }).key("counter"));
    let mut ui = ui(root());
    assert_eq!(ui.visible_texts(), vec!["Bag"]);
    let response = ui.click_key("label");
    assert!(response.messages.is_empty(), "local updates send nothing to the app");
    assert_eq!(ui.visible_texts(), vec!["Bag open"]);
    ui.set_root(root());
    assert_eq!(ui.visible_texts(), vec!["Bag open"], "state outlives a rebuild");
    ui.set_root(column());
    ui.layout();
    ui.set_root(root());
    assert_eq!(ui.visible_texts(), vec!["Bag"], "state goes when the component does");
}

#[test]
fn components_rerender_when_props_change() {
    let mut ui = ui(column().child(component(counter, CounterProps { label: "Bag" })));
    ui.layout();
    ui.set_root(column().child(component(counter, CounterProps { label: "Box" })));
    assert_eq!(ui.visible_texts(), vec!["Box"]);
}

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("fonts/ComicNeue-Bold.ttf").to_vec());
    fonts
}

#[test]
fn focus_paint_shows_on_the_focused_element() {
    let button = |key: &str| {
        column()
            .key(key)
            .size(40.0, 40.0)
            .on_press(Msg::Picked)
            .background(Color::BLACK)
            .focused(|paint| Paint { background: Some(Color::WHITE), ..paint })
    };
    let mut ui = ui(row().child(button("a")).child(button("b")));
    ui.nav(Direction::Right);
    let pixmap = ui.render(1.0, &fonts(), &Textures::new());
    assert_eq!(pixmap.pixel(20, 20), [255, 255, 255, 255]);
    assert_eq!(pixmap.pixel(60, 20), [0, 0, 0, 255]);
}

use guipui::paint::Paint;

#[test]
fn bevels_light_the_top_left() {
    let mut ui = ui(column().child(column().size(40.0, 40.0).bevel(4, Color::WHITE, Color::BLACK)));
    let pixmap = ui.render(1.0, &fonts(), &Textures::new());
    assert_eq!(pixmap.pixel(20, 1), [255, 255, 255, 255]);
    assert_eq!(pixmap.pixel(1, 20), [255, 255, 255, 255]);
    assert_eq!(pixmap.pixel(20, 38), [0, 0, 0, 255]);
    assert_eq!(pixmap.pixel(38, 20), [0, 0, 0, 255]);
}

#[test]
fn motion_scales_and_fades_what_it_draws() {
    let growing = column()
        .key("box")
        .size(40.0, 40.0)
        .align_x(Align::Start)
        .align_y(Align::Start)
        .background(Color::WHITE)
        .motion(|input| Transform {
            scale: Point::new(input.age.min(1.0), input.age.min(1.0)),
            opacity: 0.5,
            ..Transform::default()
        });
    let mut ui = ui(stack().child(growing));
    let fonts = fonts();
    let start = ui.render(1.0, &fonts, &Textures::new());
    assert_eq!(start.pixel(20, 20)[3], 0, "scaled to nothing at first");
    ui.run(0.5);
    let half = ui.render(1.0, &fonts, &Textures::new());
    assert_eq!(half.pixel(20, 20)[3], 128, "half grown, half faded");
    assert_eq!(half.pixel(5, 5)[3], 0, "the corners haven't grown in yet");
    assert!(ui.animating());
}

#[test]
fn shadows_draw_under_text() {
    let label = text("Hi").font_size(32).color(Color::WHITE).shadow(Color::BLACK, Point::new(3.0, 3.0));
    let mut ui = ui(stack().child(label.align_x(Align::Start).align_y(Align::Start)));
    let pixmap = ui.render(1.0, &fonts(), &Textures::new());
    let colors: Vec<[u8; 4]> =
        (0..60).flat_map(|y| (0..60).map(move |x| (x, y))).map(|(x, y)| pixmap.pixel(x, y)).collect();
    assert!(colors.contains(&[255, 255, 255, 255]));
    assert!(colors.contains(&[0, 0, 0, 255]));
}

#[test]
fn named_fonts_change_the_face() {
    let fonts = fonts();
    let anton = fonts.load(include_bytes!("fonts/Anton-Regular.ttf").to_vec());
    let default = Ui::new(
        Size::new(400.0, 100.0),
        column::<Msg>().child(text("Party").font_size(40).key("title").align_x(Align::Start)),
    )
    .with_measure(fonts.clone())
    .rect("title");
    let display = Ui::new(
        Size::new(400.0, 100.0),
        column::<Msg>().child(
            text("Party").font_size(40).font(Arc::<str>::from(anton.as_str())).key("title").align_x(Align::Start),
        ),
    )
    .with_measure(fonts)
    .rect("title");
    assert_ne!(default.width, display.width);
}

#[test]
fn clipping_containers_cut_their_children_off() {
    let wide = column().key("wide").size(300, 20).background(Color::WHITE).on_press(Msg::Picked);
    let mut ui = ui(column().child(column().size(100, 50).clip().child(wide)));
    let pixmap = ui.render(1.0, &fonts(), &Textures::new());
    assert_eq!(pixmap.pixel(50, 10), [255, 255, 255, 255]);
    assert_eq!(pixmap.pixel(150, 10)[3], 0, "drawn only inside");
    assert!(ui.click(Point::new(150.0, 10.0)).messages.is_empty(), "pressed only inside");
    assert_eq!(ui.click(Point::new(50.0, 10.0)).messages, vec![Msg::Picked]);
}

#[test]
fn an_element_is_told_where_it_is_only_when_that_changes() {
    let told = |width: f32| column().child(column().size(width, 20.0).on_layout(|at| Msg::Volume(at.width as u32)));
    let mut ui = ui(told(50.0));
    assert_eq!(ui.run(0.05), [Msg::Volume(50)]);
    ui.set_root(told(50.0));
    assert_eq!(ui.run(0.05), []);
    ui.set_root(told(70.0));
    assert_eq!(ui.run(0.05), [Msg::Volume(70)]);
}
