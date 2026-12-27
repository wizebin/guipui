use std::path::PathBuf;
use std::sync::Arc;

use guipui::element::TextContent;
use guipui::element::{Element, column, list, row, scroll, spacer, stack, svg, text};
use guipui::geometry::{Point, Size};
use guipui::paint::display::settled_paint;
use guipui::paint::image::{Pixmap, Svg, Textures};
use guipui::paint::{Color, Paint};
use guipui::style::{Align, Length};
use guipui::text::TextMeasure;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;

const PLUM: Color = Color::hex(0x2a0b20);
const MAUVE: Color = Color::hex(0x964b79);
const PINK: Color = Color::hex(0xff99d1);
const CLASH: Color = Color::hex(0xffe94a);

const BADGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">
  <circle cx="12" cy="12" r="11" fill="#ffe94a"/>
  <path d="M12 4 L14.4 9.6 L20.5 10 L15.8 13.9 L17.3 19.8 L12 16.6 L6.7 19.8 L8.2 13.9 L3.5 10 L9.6 9.6 Z" fill="#2a0b20"/>
</svg>"##;

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("fonts/ComicNeue-Bold.ttf").to_vec());
    fonts
}

fn render(root: Element<()>, width: f32, height: f32, scale: f32) -> Pixmap {
    let fonts = fonts();
    Ui::new(Size::new(width, height), root).with_measure(fonts.clone()).render(scale, &fonts, &Textures::new())
}

fn rgba(pixmap: &Pixmap, x: u32, y: u32) -> [u8; 4] {
    pixmap.pixel(x, y)
}

fn opaque(color: Color) -> [u8; 4] {
    let channel = |value: f32| (value * 255.0).round() as u8;
    [channel(color.red), channel(color.green), channel(color.blue), 255]
}

fn ink(pixmap: &Pixmap, left: u32, top: u32, right: u32, bottom: u32) -> usize {
    (top..bottom).flat_map(|y| (left..right).map(move |x| (x, y))).filter(|(x, y)| pixmap.pixel(*x, *y)[3] > 0).count()
}

#[test]
fn a_rect_fills_exactly_its_pixels() {
    let pixmap = render(
        stack().child(column().size(10.0, 6.0).background(MAUVE).align_x(Align::Start).align_y(Align::Start)),
        20.0,
        20.0,
        1.0,
    );
    assert_eq!(rgba(&pixmap, 0, 0), opaque(MAUVE));
    assert_eq!(rgba(&pixmap, 9, 5), opaque(MAUVE));
    assert_eq!(rgba(&pixmap, 10, 5), [0; 4]);
    assert_eq!(rgba(&pixmap, 9, 6), [0; 4]);
}

#[test]
fn scale_draws_at_physical_pixels() {
    let pixmap = render(
        stack().child(column().size(10.0, 6.0).background(MAUVE).align_x(Align::Start).align_y(Align::Start)),
        20.0,
        20.0,
        2.0,
    );
    assert_eq!((pixmap.width, pixmap.height), (40, 40));
    assert_eq!(rgba(&pixmap, 19, 11), opaque(MAUVE));
    assert_eq!(rgba(&pixmap, 20, 11), [0; 4]);
}

#[test]
fn rounded_corners_are_cut_and_smoothed() {
    let pixmap = render(column().background(MAUVE).radius(8.0), 32.0, 32.0, 1.0);
    assert_eq!(rgba(&pixmap, 0, 0)[3], 0, "the corner is cut away");
    assert_eq!(rgba(&pixmap, 16, 16), opaque(MAUVE));
    assert_eq!(rgba(&pixmap, 16, 0), opaque(MAUVE), "straight edges stay crisp");
    let edge = (0..8).map(|step| rgba(&pixmap, step, step)[3]).find(|alpha| *alpha > 0).unwrap();
    assert!(edge < 255, "the curve is antialiased");
}

#[test]
fn borders_draw_inside_the_edge() {
    let pixmap = render(column().background(PLUM).border(3.0, PINK), 20.0, 20.0, 1.0);
    assert_eq!(rgba(&pixmap, 0, 10), opaque(PINK));
    assert_eq!(rgba(&pixmap, 2, 10), opaque(PINK));
    assert_eq!(rgba(&pixmap, 3, 10), opaque(PLUM));
}

#[test]
fn translucent_layers_blend() {
    let pixmap = render(
        stack().child(column().background(Color::WHITE)).child(column().background(Color::BLACK.with_alpha(0.5))),
        4.0,
        4.0,
        1.0,
    );
    let [red, _, _, alpha] = rgba(&pixmap, 1, 1);
    assert_eq!(alpha, 255);
    // Half black over white is half the light, which sRGB encodes as 188.
    assert!(red.abs_diff(188) <= 1, "{red}");
}

#[test]
fn scroll_regions_clip_their_content() {
    let rows =
        (0..20).map(|index| column::<()>().height(Length::Px(10.0)).background(if index == 0 { CLASH } else { MAUVE }));
    let root = column().child(scroll().key("scroll").height(Length::Px(30.0)).children(rows)).child(spacer());
    let fonts = fonts();
    let mut ui = Ui::new(Size::new(10.0, 60.0), root).with_measure(fonts.clone());
    let before = ui.render(1.0, &fonts, &Textures::new());
    assert_eq!(rgba(&before, 5, 5), opaque(CLASH));
    assert_eq!(rgba(&before, 5, 29), opaque(MAUVE));
    assert_eq!(rgba(&before, 5, 30), [0; 4], "rows past the viewport don't draw");
    ui.scroll_by(Point::new(5.0, 5.0), 10.0);
    let after = ui.render(1.0, &fonts, &Textures::new());
    assert_eq!(rgba(&after, 5, 5), opaque(MAUVE), "the first row scrolled up out of view");
}

#[test]
fn text_inks_inside_its_box() {
    let fonts = fonts();
    let hello = TextContent { size: 32.0, ..TextContent::new("Hello") };
    let measured = fonts.measure(&hello, f32::INFINITY);
    assert!(measured.width > 40.0 && measured.width < 120.0, "{measured:?}");
    assert_eq!(measured.height, 32.0, "a line is as tall as its font");
    let root = stack::<()>()
        .child(text("Hello").font_size(32.0).color(CLASH).key("hello").align_x(Align::Start).align_y(Align::Start));
    let mut ui = Ui::new(Size::new(200.0, 60.0), root).with_measure(fonts.clone());
    let rect = ui.rect("hello");
    let pixmap = ui.render(1.0, &fonts, &Textures::new());
    let inside = ink(&pixmap, 0, 0, rect.right().ceil() as u32, rect.bottom().ceil() as u32);
    let total = ink(&pixmap, 0, 0, 200, 60);
    assert!(inside > 100, "glyphs drew");
    assert_eq!(inside, total, "nothing drew outside the measured box");
}

#[test]
fn text_wraps_to_its_box_when_painted() {
    let fonts = fonts();
    let words = "the quick brown fox jumps over the lazy dog";
    let root =
        column::<()>().child(column().width(Length::Px(120.0)).align_x(Align::Start).child(text(words).key("words")));
    let mut ui = Ui::new(Size::new(300.0, 300.0), root).with_measure(fonts.clone());
    let rect = ui.rect("words");
    assert!(rect.height >= 50.0, "wrapped to several lines: {rect:?}");
    let pixmap = ui.render(1.0, &fonts, &Textures::new());
    assert_eq!(ink(&pixmap, 121, 0, 300, 300), 0, "no line ran past the box");
    assert!(ink(&pixmap, 0, (rect.bottom() - 16.0) as u32, 120, rect.bottom() as u32) > 0, "the last line drew");
}

#[test]
fn svgs_draw_at_their_size_and_rasterize_once() {
    let badge = Arc::new(Svg::parse(BADGE.as_bytes()).unwrap());
    assert_eq!(badge.size(), Size::new(24.0, 24.0));
    let pixmap = render(
        stack().child(svg(badge.clone()).size(48.0, 48.0).align_x(Align::Start).align_y(Align::Start)),
        64.0,
        64.0,
        1.0,
    );
    assert_eq!(rgba(&pixmap, 0, 0)[3], 0, "outside the circle");
    assert_eq!(rgba(&pixmap, 24, 40), opaque(CLASH), "the circle's face");
    assert_eq!(rgba(&pixmap, 24, 24), opaque(PLUM), "the star");
    assert_eq!(rgba(&pixmap, 50, 24)[3], 0, "nothing past the box");
    assert!(Arc::ptr_eq(&badge.raster(48, 48), &badge.raster(48, 48)));
}

fn creature_row(index: usize) -> Element<()> {
    let names = ["Puffkin", "Emberwig", "Thistlebat", "Moonmoth", "Gravelump"];
    row()
        .key(format!("row{index}"))
        .pad(6.0)
        .gap(8.0)
        .align(Align::Center)
        .background(if index.is_multiple_of(2) { MAUVE } else { MAUVE.with_alpha(0.6) })
        .radius(6.0)
        .child(text(names[index % names.len()]).font_size(18.0))
        .child(spacer())
        .child(text(format!("Lv {}", 3 + index * 2)).font_size(14.0).color(CLASH))
}

fn screen() -> Element<()> {
    let badge = Arc::new(Svg::parse(BADGE.as_bytes()).unwrap());
    stack().background(PLUM).child(
        column()
            .width(Length::Px(260.0))
            .align_x(Align::Center)
            .align_y(Align::Center)
            .height(Length::Px(300.0))
            .pad(12.0)
            .gap(10.0)
            .background(PLUM.with_alpha(0.94))
            .border(3.0, PINK)
            .radius(14.0)
            .child(
                row()
                    .gap(8.0)
                    .align(Align::Center)
                    .child(svg(badge).size(28.0, 28.0))
                    .child(text("Party").font_size(26.0).color(CLASH)),
            )
            .child(list(40, 40.0, creature_row).expand(1.0).gap(4.0))
            .child(text("Back").font_size(16.0).color(PINK).align_x(Align::Center)),
    )
}

#[test]
fn party_screen_matches_its_golden_image() {
    let pixmap = render(screen(), 320.0, 360.0, 2.0);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/party_screen.png");
    if std::env::var_os("UPDATE_GOLDEN").is_some() || !path.exists() {
        pixmap.save_png(&path).unwrap();
        return;
    }
    let expected = Pixmap::load_png(&path).unwrap();
    let difference = pixmap.difference(&expected, 2);
    assert_eq!(difference.differing, 0, "{difference:?}; rerun with UPDATE_GOLDEN=1 if the change is intended");
}

#[test]
fn scroll_regions_only_clip_along_their_axis() {
    let wide = column::<()>().height(Length::Px(10.0)).width(Length::Px(40.0)).background(CLASH);
    let region =
        scroll().height(Length::Px(20.0)).width(Length::Px(20.0)).child(wide).child(column().height(Length::Px(40.0)));
    let pixmap = render(column().pad(10).child(region), 60.0, 60.0, 1.0);
    assert_eq!(rgba(&pixmap, 45, 15), opaque(CLASH), "content shows past the region's side");
    assert_eq!(rgba(&pixmap, 15, 35)[3], 0, "but not past its bottom");
}

#[test]
fn what_is_disabled_fades_once_with_everything_in_it() {
    let inner = column().key("inner").size(10, 10).disabled(true);
    let root = |outer: Element<()>| column().child(outer.key("outer").size(20, 20).disabled(true).child(inner.clone()));
    let looks = |root: Element<()>| {
        let mut ui = Ui::new(Size::new(50.0, 50.0), root);
        let layout = ui.layout();
        ["outer", "inner"].map(|key| settled_paint(layout.find(key).unwrap(), None, None, None).opacity)
    };
    assert_eq!(looks(root(column())), [0.45, 1.0]);
    assert_eq!(looks(root(column().disabled_look(|paint| Paint { opacity: 0.8, ..paint }))), [0.8, 1.0]);
}

#[test]
fn an_svg_whose_filters_would_take_for_ever_is_refused() {
    let noisy = |octaves: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><filter id="f"><feTurbulence baseFrequency="0.1" numOctaves="{octaves}"/></filter><rect width="100" height="100" filter="url(#f)"/></svg>"#
        )
    };
    assert!(Svg::parse(noisy("4").as_bytes()).is_ok());
    let why = Svg::parse(noisy("100000").as_bytes()).err().expect("it's refused").to_string();
    assert!(why.contains("too long to draw"), "{why}");
}
