#![cfg(target_os = "macos")]

use guipui::element::{Element, TextContent, column, text};
use guipui::geometry::Size;
use guipui::paint::Color;
use guipui::paint::image::Textures;
use guipui::text::TextMeasure;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;

const SAID: &str = "这们说时书学习语觉样为会过对还开发经长门问见车";

fn content(family: &str) -> TextContent {
    TextContent { size: 20.0, font: Some(family.into()), ..TextContent::new(SAID) }
}

fn page() -> Element<()> {
    let line = |family: &str, weight: u16| text(SAID).font(family).weight(weight).font_size(20).color(Color::WHITE);
    column()
        .fill()
        .pad(16)
        .gap(10)
        .background(Color::BLACK)
        .child(line("PingFang SC", 400))
        .child(line("PingFang SC", 700))
        .child(line("PingFang TC", 400))
}

#[test]
fn the_systems_own_font_writes_chinese() {
    let fonts = Fonts::new();
    fonts.load_system_fonts();
    let mut ui = Ui::new(Size::new(560.0, 180.0), page()).with_measure(fonts.clone());
    let picture = ui.render(2.0, &fonts, &Textures::new());
    if let Ok(place) = std::env::var("PICTURE") {
        picture.save_png(place).expect("the picture saves");
    }
    let ink = |line: u32, letter: u32| {
        let (left, top) = (32 + letter * 40, 32 + line * 68);
        let pixels = (top..top + 48).flat_map(|y| (left..left + 40).map(move |x| (x, y)));
        pixels.map(|(x, y)| u32::from(picture.pixel(x, y)[0])).sum::<u32>()
    };
    let count = SAID.chars().count() as u32;
    let drawn = |line: u32| (0..count).map(|letter| ink(line, letter)).collect::<Vec<u32>>();
    let (plain, bold) = (drawn(0), drawn(1));
    assert!(plain.iter().chain(&drawn(2)).all(|ink| *ink > 20_000), "every letter is there: {plain:?}");
    let (plain, bold) = (plain.iter().sum::<u32>(), bold.iter().sum::<u32>());
    assert!(bold > plain * 11 / 10, "and bold is heavier: {bold}, not {plain}");
    let wide = |family: &str| fonts.width(&content(family));
    assert_eq!((wide("PingFang SC"), wide("PingFang HK")), (count as f32 * 20.0, count as f32 * 20.0));
}
