use std::path::Path;
use std::sync::Arc;

use guipui::geometry::Size;
use guipui::paint::display::Scrollbars;
use guipui::paint::image::Textures;
use guipui::text::fonts::Fonts;

use guipui_window::Window;

use crate::app::Msg;
use crate::privacy::Privacy;
use crate::tests::support::{Driver, Folder};
use crate::tree::Tree;
use crate::view::refresh;

fn home() -> Folder {
    let folder = Folder::named("Studio");
    let mut seed = 11_u64;
    let mut random = move |below: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % below
    };
    let groups: [(&str, &str, &str, u64, u64); 14] = [
        ("Films/Harbour", "scene", "mov", 14, 900_000),
        ("Films/Harbour/Proxies", "proxy", "mp4", 40, 90_000),
        ("Films/Lighthouse", "take", "mov", 9, 700_000),
        ("Films/Sound", "track", "wav", 30, 160_000),
        ("Photos/Coast", "coast", "raw", 60, 110_000),
        ("Photos/Coast/Edited", "coast", "jpg", 60, 24_000),
        ("Photos/Mountains", "peak", "raw", 45, 120_000),
        ("Photos/Mountains/Edited", "peak", "jpg", 45, 26_000),
        ("Projects/website/node_modules", "module", "js", 260, 9_000),
        ("Projects/website/images", "figure", "png", 40, 40_000),
        ("Projects/compiler/target/debug", "unit", "o", 120, 52_000),
        ("Projects/compiler/source", "module", "rs", 90, 14_000),
        ("Archive", "backup", "zip", 6, 800_000),
        ("Archive/Logs", "server", "log", 80, 18_000),
    ];
    for (inside, name, kind, count, most) in groups {
        for number in 1..=count {
            let bytes = most / 6 + random(most);
            folder.file(&format!("{inside}/{name}-{number:03}.{kind}"), bytes as usize);
        }
    }
    folder.file("Documents/letter.txt", 20_000);
    folder
}

fn system_fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load_system_fonts();
    let families = Window::default().families;
    fonts.prefer(&families.iter().map(String::as_str).collect::<Vec<_>>());
    fonts
}

fn save(driver: &mut Driver, fonts: &Fonts, to: &Path, name: &str) {
    // Eases between colours start when they're first drawn.
    driver.ui.display_list();
    driver.ui.run(0.8);
    let picture = driver.ui.render(2.0, fonts, &Textures::new());
    picture.save_png(to.join(format!("{name}.png"))).expect("the picture saves");
}

#[test]
fn everything_fits_a_small_window() {
    let folder = home();
    let mut driver = Driver::sized(Size::new(1000.0, 640.0), Privacy::open());
    driver.send(Msg::Open(folder.path.clone()));
    driver.send(Msg::Search("scene".to_owned()));
    for key in ["theme", "clear", "smallest", "reveal", "tree", "kinds", "map"] {
        let rect = driver.ui.rect(key);
        assert!(rect.right() <= 1000.5 && rect.bottom() <= 640.5 && rect.width > 20.0, "{key} is at {rect:?}");
    }
    assert!(driver.ui.rect("reload").width > 60.0, "its name stays on one line");
    let Some(to) = std::env::var_os("DISK_SPACE_SHOT") else { return };
    let fonts = system_fonts();
    driver.ui.set_measure(fonts.clone());
    save(&mut driver, &fonts, Path::new(&to), "small");
}

#[test]
fn it_draws() {
    let Some(to) = std::env::var_os("DISK_SPACE_SHOT") else { return };
    let to = Path::new(&to);
    let fonts = system_fonts();
    let folder = home();
    let mut driver = Driver::sized(Size::new(1440.0, 900.0), Privacy::guarding(&folder.path));
    driver.ui.set_measure(fonts.clone());
    driver.ui.set_scrollbars(Some(Scrollbars::default()));
    save(&mut driver, &fonts, to, "start");
    driver.send(Msg::Open(folder.path.clone()));
    if let Some(loaded) = &mut driver.app.loaded {
        let named = Tree { root: "/Volumes/Studio".into(), ..Tree::clone(&loaded.tree) };
        loaded.tree = Arc::new(named);
    }
    let place = driver.on_map("Films/Harbour/scene-004.mov");
    let pressed = driver.ui.click(place);
    driver.answer(pressed);
    save(&mut driver, &fonts, to, "dark");
    let (node, at) = (driver.node("Photos/Coast"), driver.on_map("Photos/Coast"));
    driver.send(Msg::Menu { node, at });
    save(&mut driver, &fonts, to, "menu");
    driver.send(Msg::CloseMenu);
    driver.send(Msg::ShowSkipped(true));
    save(&mut driver, &fonts, to, "skipped");
    driver.send(Msg::ShowSkipped(false));
    driver.send(Msg::SwitchTheme);
    driver.send(Msg::LightKind("raw".into()));
    save(&mut driver, &fonts, to, "light");
    driver.send(Msg::ClearHighlight);
    driver.send(Msg::SwitchTheme);
    driver.send(Msg::Search("proxy".to_owned()));
    driver.send(Msg::NextMatch);
    driver.send(Msg::Zoom(driver.node("Films/Harbour")));
    driver.app.update(Msg::Reload);
    refresh(&mut driver.app, &mut driver.ui);
    save(&mut driver, &fonts, to, "search");
}
