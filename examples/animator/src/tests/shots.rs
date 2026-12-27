use std::path::PathBuf;

use guipui::paint::image::Textures;
use guipui::text::fonts::Fonts;

use crate::app::{Msg, Tool};
use crate::sample::bounce;
use crate::tests::Driver;

#[test]
fn it_draws() {
    let Some(folder) = std::env::var_os("ANIMATOR_SHOT").map(PathBuf::from) else { return };
    let fonts = Fonts::new();
    fonts.load_system_fonts();
    fonts.prefer(&["Inter", "SF Pro Text", "System Font", "Helvetica Neue", "Segoe UI", "Noto Sans"]);
    let mut driver = Driver::new(bounce());
    driver.ui.set_measure(fonts.clone());
    let save = |driver: &mut Driver, name: &str| {
        driver.ui.run(0.5);
        driver.session.settle(&mut driver.ui);
        driver.ui.render(2.0, &fonts, &Textures::new()).save_png(folder.join(name)).unwrap();
    };
    driver.send(Msg::PickFrame { index: 4, extend: false });
    driver.send(Msg::PickLayer(driver.app().document.layers[2].id));
    save(&mut driver, "main.png");
    driver.send(Msg::Tool(Tool::Fill));
    driver.send(Msg::CanvasSize);
    save(&mut driver, "canvas.png");
    driver.send(Msg::CloseDialog);
    driver.send(Msg::Export);
    save(&mut driver, "export.png");
    driver.send(Msg::CloseDialog);
    driver.send(Msg::AddFrame);
    driver.send(Msg::New);
    save(&mut driver, "unsaved.png");
    driver.send(Msg::CloseDialog);
    driver.send(Msg::Rename(driver.app().document.layers[1].id));
    driver.click("rate");
    save(&mut driver, "rename.png");
}
