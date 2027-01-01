mod support;

use std::sync::Arc;

use guipui::element::{
    Element, asset, canvas, column, image, input, list, panel, picture, row, scroll, spacer, stack, svg, text, tiles,
    wrap,
};
use guipui::geometry::Size;
use guipui::paint::Color;
use guipui::paint::canvas::{Canvas, Painter};
use guipui::paint::image::{ImageId, Svg};
use guipui::paint::panel::Panel;
use guipui::paint::picture::Picture;
use guipui::style::{Align, Length};
use guipui::ui::Ui;
use guipui_macros::rsx;

use support::{assert_same, laid_out, ui};

const PINK: Color = Color::hex(0xff66aa);
const BADGE: &str =
    r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><rect width="24" height="24"/></svg>"#;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Start,
    Pick(usize),
}

#[test]
fn nested_containers_lower_to_builder_chains() {
    let from_macro: Element<Msg> = rsx! {
        <scroll expand=1 focusable>
            <column min_height={Length::Parent(1.0)} gap={4} pad=8>
                <row key="top" height=30 align={Align::Center}>
                    <text>"Title"</text>
                    <spacer />
                </row>
                <stack><wrap gap=2.5 /></stack>
            </column>
        </scroll>
    };
    let from_builders = scroll().expand(1).focusable(true).child(
        column()
            .min_height(Length::Parent(1.0))
            .gap(4)
            .pad(8)
            .child(row().key("top").height(30).align(Align::Center).child(text("Title")).child(spacer()))
            .child(stack().child(wrap().gap(2.5))),
    );
    assert_same(from_macro, from_builders);
}

#[test]
fn attribute_forms() {
    let width = 120;
    let from_macro: Element<Msg> = rsx! {
        <column key="literal" width={width} height=40 blocks_pointer background={PINK} border=(2, PINK) size={(10, 20)} />
    };
    let from_builders = column()
        .key("literal")
        .width(width)
        .height(40)
        .blocks_pointer(true)
        .background(PINK)
        .border(2, PINK)
        .size(10, 20);
    assert_same(from_macro, from_builders);
}

#[test]
fn later_attributes_win() {
    let both: Element<Msg> = rsx! { <row><column width=120 width=80 /></row> };
    assert_same(both.clone(), row().child(column().width(80)));
    assert_ne!(laid_out(both), laid_out(row::<Msg>().child(column().width(120))));
}

#[test]
fn text_joins_literals_and_values() {
    let level = 7;
    let name = String::from("Fern");
    let from_macro: Element<Msg> = rsx! {
        <column>
            <text font_size=20 color={PINK}>"Lv "{level}" {braces} "{&name}</text>
            <text>"Just a literal"</text>
            <text>{level * 2}</text>
            <text />
        </column>
    };
    let from_builders = column()
        .child(text(format!("Lv {level} {{braces}} {name}")).font_size(20).color(PINK))
        .child(text("Just a literal"))
        .child(text("14"))
        .child(text(""));
    assert_same(from_macro, from_builders);
    let mut ui = ui::<Msg>(rsx! { <text>"Lv "{level}" {braces}"</text> });
    assert_eq!(ui.visible_texts(), vec![String::from("Lv 7 {braces}")]);
}

#[test]
fn values_of_every_child_kind() {
    let owned = String::from("owned");
    let borrowed = String::from("borrowed");
    let element = text("element");
    let present = Some(text("present"));
    let missing: Option<Element<Msg>> = None;
    let many = vec![text("one"), text("two")];
    let from_macro: Element<Msg> = rsx! {
        <column>
            {element}
            {present}
            {missing}
            {many}
            {"slice"}
            {owned}
            {&borrowed}
            "literal"
        </column>
    };
    let from_builders = column()
        .child(text("element"))
        .child(text("present"))
        .child(text("one"))
        .child(text("two"))
        .child(text("slice"))
        .child(text("owned"))
        .child(text("borrowed"))
        .child(text("literal"));
    assert_same(from_macro, from_builders);
}

fn badge(shown: bool, count: usize) -> Element<Msg> {
    rsx! {
        <row>
            {shown.then(|| rsx! { <text key="badge">"New"</text> })}
            {if count > 2 { rsx! { <text>"Many"</text> } } else { rsx! { <text>"Few"</text> } }}
        </row>
    }
}

#[test]
fn conditional_children() {
    assert_same(badge(true, 3), row().child(text("New").key("badge")).child(text("Many")));
    assert_same(badge(false, 1), row().child(text("Few")));
}

#[test]
fn iterator_children() {
    let names = ["Fern", "Moss", "Reed"];
    let from_macro: Element<Msg> = rsx! {
        <column>
            {names.iter().map(|name| rsx! { <text key={*name}>{name}</text> }).collect::<Vec<_>>()}
        </column>
    };
    let from_builders = column().children(names.iter().map(|name| text(*name).key(*name)));
    assert_same(from_macro, from_builders);
}

#[test]
fn fragments_are_lists_of_elements() {
    let rows: Vec<Element<Msg>> = rsx! { <><text>"A"</text><text>"B"</text></> };
    assert_eq!(rows.len(), 2);
    let extra = Some(text("C"));
    let mixed: Vec<Element<Msg>> = rsx! { <><text>"A"</text>{extra}"D"</> };
    assert_same(column().children(mixed), column().child(text("A")).child(text("C")).child(text("D")));
    assert_same(rsx! { <column>{rows}</column> }, column().child(text("A")).child(text("B")));
}

#[test]
fn builtins_take_required_attributes_as_arguments() {
    let badge = Arc::new(Svg::parse(BADGE.as_bytes()).unwrap());
    let size = Size::new(32.0, 16.0);
    let from_macro: Element<Msg> = rsx! {
        <column>
            <svg key="badge" src={badge.clone()} width=48 />
            <image size={size} id={ImageId(3)} />
            <asset path="ui/frame.png" size={size} />
            <list count=100 extent={40} row={|index| rsx! { <text>"Row "{index}</text> }} key="list" expand=1 />
        </column>
    };
    let from_builders = column()
        .child(svg(badge).key("badge").width(48))
        .child(image(ImageId(3), size))
        .child(asset("ui/frame.png", size))
        .child(list(100, 40, |index| text(format!("Row {index}"))).key("list").expand(1));
    assert_same(from_macro, from_builders);
}

#[test]
fn pressing_sends_messages() {
    let picked = 4;
    let mut ui = ui(rsx! {
        <column>
            <text key="start" on_press={Msg::Start}>"Start"</text>
            <text key="pick" on_press={Msg::Pick(picked)}>"Pick"</text>
        </column>
    });
    assert_eq!(ui.click_key("start").messages, vec![Msg::Start]);
    assert_eq!(ui.click_key("pick").messages, vec![Msg::Pick(4)]);
}

fn fill(painter: &mut Painter, color: &Color) {
    painter.clear(*color);
}

#[test]
fn elements_that_need_something_take_it_as_attributes() {
    let drawing = Canvas::new(8, 8);
    let shown = Picture::new(1);
    let from_macro: Element<Msg> = rsx! {
        <column>
            <input value="Ada" key="name" />
            <tiles min=80><text>"One"</text></tiles>
            <picture of={&shown} height=20 />
            <canvas canvas={&drawing} />
        </column>
    };
    let from_builders = column()
        .child(input("Ada").key("name"))
        .child(tiles(80).child(text("One")))
        .child(picture(&shown).height(20))
        .child(canvas(&drawing));
    assert_same(from_macro, from_builders);
    // Each place in the source that paints has pictures of its own, so two are never the same.
    let dome: Element<Msg> = rsx! { <painted deps={PINK} paint={fill} key="dome" width=9 height=9 /> };
    let mut shown = ui(row().align(Align::Start).child(dome));
    assert_eq!(shown.layout().find("dome").map(|node| (node.rect.width, node.rect.height)), Some((9.0, 9.0)));
}

#[test]
fn text_takes_elements_and_other_text_among_its_words() {
    let name = "Ada";
    let from_macro: Element<Msg> = rsx! {
        <text weight=600>"Hello " {name} ", press " <row size={(10, 12)} /> " to " <text weight=700>"save"</text> "."</text>
    };
    let from_builders = text("Hello Ada, press ")
        .child(row().size(10, 12))
        .child(" to ")
        .child(text("save").weight(700))
        .child(".")
        .weight(600);
    assert_same(from_macro, from_builders);
}

#[test]
fn a_panel_has_what_is_on_it() {
    let screen = Panel::new(80, 60);
    let on = || -> Element<()> { text("On it") };
    let view: Element<()> = rsx! {
        <stack>
            <picture of={&screen} />
            <panel of={&screen} reached=false>{on()}</panel>
        </stack>
    };
    let built = stack().child(picture(&screen)).child(panel(&screen).reached(false).child(on()));
    let shown = |page: Element<()>| {
        let mut ui = Ui::new(Size::new(100.0, 100.0), page);
        (ui.display_list(), screen.shown().commands)
    };
    let (drawn, on_it) = shown(view);
    assert!(!on_it.is_empty());
    assert_eq!((drawn, on_it), shown(built));
}
