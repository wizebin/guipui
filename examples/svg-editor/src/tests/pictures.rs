use std::path::Path;

use guipui::event::Event;
use guipui::paint::image::Textures;
use guipui::platform::Platform;
use guipui::text::fonts::Fonts;

use super::support::Bench;
use crate::app::commands::Command;
use crate::app::fields::Picking;
use crate::app::{App, Msg, Tool};
use crate::document::Document;
use crate::operate::painting::Channel;
use crate::render::Typefaces;
use crate::values::Ink;

pub const SCENE: &str = include_str!("../../samples/harbour.svg");

fn save(bench: &mut Bench, fonts: &Fonts, to: &str, name: &str) {
    bench.settle();
    bench.app.collect();
    bench.settle();
    bench.ui.run(0.4);
    let picture = bench.ui.render(2.0, fonts, &Textures::new());
    picture.save_png(Path::new(to).join(format!("{name}.png"))).expect("the picture is saved");
}

fn named(app: &App, name: &str) -> crate::xml::Key {
    app.scene.items.iter().find(|item| &*item.name == name).unwrap_or_else(|| panic!("no {name}")).key
}

#[test]
fn pictures_of_the_main_states() {
    let Ok(to) = std::env::var("SVG_EDITOR_SHOTS") else { return };
    let fonts = Fonts::new();
    fonts.load_system_fonts();
    for dark in [true, false] {
        let theme = if dark { "dark" } else { "light" };
        let mut bench = Bench::sized(1360.0, 860.0, Typefaces::system()).write_fonts(&fonts);
        if !dark {
            bench.tell(Msg::Do(Command::Theme));
        }
        save(&mut bench, &fonts, &to, &format!("{theme}-empty"));
        bench.app.start(Document::parse(SCENE).expect("the sample parses"), None);
        bench.app.refresh();
        bench.settle();
        let boat = named(&bench.app, "Boat");
        bench.app.editor.select([boat]);
        bench.app.refresh();
        save(&mut bench, &fonts, &to, &format!("{theme}-group"));
        bench.activate_key("menu-title-Object");
        save(&mut bench, &fonts, &to, &format!("{theme}-menu"));
        bench.event(Event::Back);
        bench.tell(Msg::Do(Command::Shortcuts));
        save(&mut bench, &fonts, &to, &format!("{theme}-shortcuts"));
        bench.tell(Msg::CloseDialog);
        let sail = named(&bench.app, "Sail");
        bench.app.editor.select([sail]);
        bench.tell(Msg::PickTool(Tool::Nodes));
        bench.app.nodes.chosen.insert(1);
        bench.app.nodes.segment = Some(2);
        save(&mut bench, &fonts, &to, &format!("{theme}-points"));
        let sun = named(&bench.app, "Sun");
        bench.app.editor.select([sun]);
        bench.tell(Msg::PickTool(Tool::Gradient));
        let shade = Ink::rgb(0xff, 0xb3, 0x47).hsv();
        bench.tell(Msg::Pick(Some(Picking { channel: Channel::Fill, stop: Some(0), shade })));
        save(&mut bench, &fonts, &to, &format!("{theme}-gradient"));
        bench.tell(Msg::Pick(None));
        bench.tell(Msg::PickTool(Tool::Select));
        bench.tell(Msg::Do(Command::PageSize));
        save(&mut bench, &fonts, &to, &format!("{theme}-dialog"));
        bench.tell(Msg::CloseDialog);
        bench.tell(Msg::Do(Command::SelectAll));
        bench.clipboard.write_clipboard("words");
        bench.tell(Msg::Do(Command::Paste));
        save(&mut bench, &fonts, &to, &format!("{theme}-several"));
    }
}
