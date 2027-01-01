use guipui::access::{AccessAction, Role};
use guipui::element::Element;
use guipui::event::{Direction, Event, Key, Modifiers, PointerId, PointerKind, Shortcut};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::menu::Entry as MenuEntry;
use guipui::paint::display::Scrollbars;
use guipui::paint::image::Textures;
use guipui::platform::Preferences;
use guipui::text::commands::TextCommand;
use guipui::text::fonts::Fonts;
use guipui::ui::driver::FRAME;
use guipui::ui::layout::Content;
use guipui::ui::review::Flaw;
use guipui::ui::{Options, Ui};
use guipui_sound::Sounds;
use guipui_wgpu::draws::FORMAT;
use guipui_wgpu::effects::problem_in;
use guipui_wgpu::{Renderer, headless};
use guipui_widgets::theme::Theme;
use guipui_window::pad::Pad;

use crate::app::{App, Msg, Preset, SEARCH, Source, Style, Swatch};
use crate::gallery::{Entry, entries, matching};
use crate::kit::backdrop::flowing;
use crate::kit::notes::plucked;
use crate::kit::shaders::{dissolve, foil, tube, waves};
use crate::view::{show_in_sidebar, tray_menu, view};

const WIDE: Size = Size::new(1120.0, 780.0);

struct Driven {
    app: App,
    ui: Ui<Msg>,
}

impl Driven {
    fn sized(size: Size) -> Driven {
        let app = App::default();
        let options = Options { tab_moves_focus: true, ..Options::default() };
        let mut ui = Ui::new(size, view(&app)).with_options(options);
        ui.set_scrollbars(Some(Scrollbars::default()));
        Driven { app, ui }
    }

    fn on(id: &'static str) -> Driven {
        let mut driven = Driven::sized(Size::new(1120.0, 1400.0));
        driven.send(vec![Msg::Open(id)]);
        driven
    }

    fn send(&mut self, messages: Vec<Msg>) {
        for message in messages {
            self.app.update(message.clone());
            self.ui.set_root(view(&self.app));
            self.ui.set_keymap(self.app.keymap.clone());
            if matches!(message, Msg::Open(_)) {
                show_in_sidebar(&mut self.ui, &self.app);
            }
        }
    }

    fn click(&mut self, key: &str) {
        let messages = self.ui.click_key(key).messages;
        self.send(messages);
    }

    fn run(&mut self, seconds: f32) {
        for _ in 0..(seconds / FRAME).round() as usize {
            let messages = self.ui.tick(FRAME);
            self.send(messages);
            // Springs move as they're drawn.
            self.ui.display_list();
        }
    }

    fn event(&mut self, event: Event) {
        let messages = self.ui.handle(event).messages;
        self.send(messages);
    }

    fn point_at(&mut self, position: Point) {
        self.event(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
    }

    fn drag(&mut self, from: Point, to: Point) {
        self.event(Event::PointerDown { pointer: PointerId::MOUSE, position: from, kind: PointerKind::Mouse });
        for step in 1..=4 {
            let part = step as f32 / 4.0;
            self.point_at(Point::new(from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part));
        }
        self.event(Event::PointerUp { pointer: PointerId::MOUSE, position: to });
    }

    fn shows(&mut self, words: &str) -> bool {
        self.ui.visible_texts().iter().any(|text| text == words)
    }

    #[track_caller]
    fn expect(&mut self, words: &str) {
        assert!(self.shows(words), "{words:?} isn't among {:?}", self.ui.visible_texts());
    }
}

/// Everything about how a demo is laid out, painted and spoken of. A painted picture has an id of its own each time,
/// so only its place counts.
fn described(show: fn() -> Element<Msg>, act: fn(&mut Ui<Msg>)) -> Vec<String> {
    let root = guipui::element::column().size(700, 1200).provide(Theme::DARK).child(show());
    let mut ui = Ui::new(Size::new(700.0, 1200.0), root);
    act(&mut ui);
    let node = |node: &guipui::ui::layout::Node<Msg>| {
        let content = match &node.content {
            Content::Image(_) => "a picture".to_owned(),
            other => format!("{other:?}"),
        };
        let float = |place: f32| (place * 100.0).round() / 100.0;
        let rect = [node.rect.x, node.rect.y, node.rect.width, node.rect.height].map(float);
        format!("{rect:?} {:?} {content} {:?} {}", node.key, node.paint, node.focusable)
    };
    let mut lines: Vec<String> = ui.layout().nodes.iter().map(node).collect();
    lines.extend(ui.access_tree().iter().map(|node| {
        format!("{:?} {:?} {:?} {:?} {:?}", node.role, node.name, node.checked, node.selected, node.value)
    }));
    lines
}

#[track_caller]
fn assert_alike(entry: &Entry, act: fn(&mut Ui<Msg>)) {
    let (rsx, builders) = (described(entry.rsx.show, act), described(entry.builders.show, act));
    assert!(rsx.len() > 1, "{} is empty", entry.id);
    for (from_rsx, from_builders) in rsx.iter().zip(&builders) {
        assert_eq!(from_rsx, from_builders, "in {}", entry.id);
    }
    assert_eq!(rsx.len(), builders.len(), "in {}", entry.id);
}

#[test]
fn both_ways_of_writing_every_demo_come_out_the_same() {
    for entry in entries() {
        assert_alike(entry, |_| {});
    }
}

#[test]
fn they_stay_the_same_once_everything_in_them_has_been_pressed() {
    for entry in entries() {
        assert_alike(entry, |ui| {
            let pressable: Vec<String> =
                ui.access_tree().into_iter().filter(|node| node.pressable).filter_map(|node| node.key).collect();
            for key in pressable.iter().take(12) {
                ui.activate_key(key);
            }
            ui.run(0.5);
        });
    }
}

#[test]
fn the_source_shown_is_the_file_and_names_no_one() {
    for entry in entries() {
        assert!(entry.rsx.source.contains("rsx! {"), "{} is written with rsx!", entry.id);
        assert!(!entry.builders.source.contains("rsx!"), "{} is written with builders", entry.id);
        for source in [entry.rsx.source, entry.builders.source] {
            assert!(source.contains("pub fn demo("), "{}", entry.id);
        }
    }
    let ids: Vec<&str> = entries().map(|entry| entry.id).collect();
    let mut once = ids.clone();
    once.sort_unstable();
    once.dedup();
    assert_eq!(once.len(), ids.len(), "every id is its own");
}

#[test]
fn every_page_fits_the_narrowest_window() {
    let mut driven = Driven::sized(Size::new(700.0, 600.0));
    let edge = 700.5;
    for entry in entries() {
        driven.send(vec![Msg::Open(entry.id)]);
        let layout = driven.ui.layout();
        let mut nodes = layout.nodes.iter().enumerate();
        let over = nodes.find(|(index, node)| {
            let held = node.clip.right() < 700.0 - 24.0;
            !held && node.rect.right() > edge && node.is_visible() && layout.panel_of(*index).is_none()
        });
        let over = over.map(|(_, node)| (node.rect, node.key.clone(), node.text().map(str::to_owned)));
        assert_eq!(over, None, "{} runs off the side", entry.id);
    }
}

#[test]
fn everything_that_can_be_pressed_or_focused_has_a_name() {
    let mut nameless = Vec::new();
    for entry in entries() {
        let mut driven = Driven::on(entry.id);
        for node in driven.ui.access_tree() {
            if node.name.trim().is_empty() && (node.pressable || node.focusable) {
                nameless.push((entry.id, node.role, node.key));
            }
        }
    }
    assert_eq!(nameless, []);
}

#[test]
fn search_finds_by_other_names_and_enter_opens_the_best() {
    let ids = |search: &str| matching(search).into_iter().map(|entry| entry.id).collect::<Vec<_>>();
    assert_eq!(ids("modal"), ["dialogs"]);
    assert_eq!(ids("github calendar"), ["contributions"]);
    assert_eq!(ids("pie")[0], "donut");
    assert!(ids("chart").len() >= 3 && ids("zzz").is_empty());
    let mut driven = Driven::sized(WIDE);
    driven.event(Event::Modifiers(Modifiers {
        meta: cfg!(target_os = "macos"),
        control: !cfg!(target_os = "macos"),
        ..Modifiers::NONE
    }));
    assert_eq!(driven.ui.press(Key::Character('k')).messages, [Msg::FocusSearch]);
    driven.ui.focus_key(SEARCH);
    let typed = driven.ui.type_text("wizard").messages;
    driven.send(typed);
    driven.expect("1 found");
    driven.event(Event::Key(Key::Enter));
    assert_eq!(driven.app.open, Some("wizards"));
}

#[test]
fn the_sidebar_opens_a_page_and_the_switch_changes_its_source() {
    let mut driven = Driven::sized(WIDE);
    driven.click("open-tab_bar");
    driven.expect("src/demos/tab_bar/rsx.rs");
    driven.ui.focus_key("written-1");
    driven.event(Event::Activate);
    driven.expect("src/demos/tab_bar/builders.rs");
    assert_eq!(driven.app.style, Style::Builders);
    driven.ui.focus_key("written-2");
    driven.event(Event::Activate);
    assert_eq!(driven.app.source, Source::Component);
    driven.expect("src/kit/tab_bar.rs");
}

#[test]
fn the_sidebar_scrolls_to_what_was_opened() {
    let mut driven = Driven::sized(WIDE);
    driven.send(vec![Msg::Open("buttons")]);
    driven.send(vec![Msg::Open("images")]);
    let (line, list) = (driven.ui.rect("open-images"), driven.ui.rect("entries"));
    assert!(line.y >= list.y && line.bottom() <= list.bottom() + 0.5, "{line:?} in {list:?}");
}

#[test]
fn a_changed_colour_reaches_the_whole_window_and_is_kept_as_the_custom_theme() {
    let mut driven = Driven::on("theming");
    driven.click("swatch-Background");
    let code = driven.ui.rect("swatch-hex");
    assert!(code.width > 0.0);
    driven.ui.focus_key("swatch-hex");
    driven.ui.press(Key::End);
    for _ in 0..7 {
        let messages = driven.ui.press(Key::Backspace).messages;
        driven.send(messages);
    }
    let messages = driven.ui.type_text("#224466").messages;
    driven.send(messages);
    let wanted = Swatch::Background.of(&driven.app.theme);
    assert_eq!(guipui_widgets::hsv::hex(wanted), "#224466");
    assert_eq!(driven.ui.layout().nodes[0].paint.background, Some(wanted), "the window itself");
    driven.send(vec![Msg::Theme(Preset::Light)]);
    assert_eq!(driven.app.theme, Theme::LIGHT);
    driven.send(vec![Msg::Theme(Preset::Custom)]);
    assert_eq!(Swatch::Background.of(&driven.app.theme), wanted);
}

fn drawn_middle(ui: &mut Ui<Msg>, key: &str) -> Point {
    let node = ui.find(key).expect("it's there");
    let input = guipui::element::MotionInput::default();
    let moved = node.motion.as_ref().map(|motion| motion(&input).transform.translate).unwrap_or_default();
    node.rect.center() + moved
}

#[test]
fn the_tab_bars_circle_springs_over_the_tab_that_was_picked() {
    let mut driven = Driven::on("tab_bar");
    driven.run(0.1);
    driven.ui.focus_key("tabs-4");
    driven.event(Event::Activate);
    driven.expect("Profile");
    assert!(driven.ui.needs_frame(), "it's on its way");
    driven.run(3.0);
    let (circle, tab) = (drawn_middle(&mut driven.ui, "tabs-circle"), driven.ui.rect("tabs-4").center());
    assert!((circle.x - tab.x).abs() < 0.1, "{circle:?} over {tab:?}");
    assert!(!driven.ui.needs_frame(), "and it rests once it's there");
    driven.event(Event::Nav(Direction::Left));
    driven.event(Event::Activate);
    driven.expect("Library");
}

#[test]
fn the_contribution_calendar_tells_each_day_to_pointer_and_keyboard() {
    let mut driven = Driven::on("contributions");
    let square = driven.ui.rect("year-300").center();
    driven.point_at(square);
    let said = |driven: &mut Driven| {
        driven.ui.visible_texts().into_iter().find(|text| text.contains("contribution") && text.contains(" on "))
    };
    let first = said(&mut driven).expect("a bubble");
    driven.point_at(Point::new(square.x + 13.0, square.y));
    let next = said(&mut driven).expect("another");
    assert_ne!(first, next);
    driven.event(Event::PointerLeave);
    assert_eq!(said(&mut driven), None);
    driven.ui.focus_key("year-days");
    driven.event(Event::Nav(Direction::Left));
    let left = said(&mut driven).expect("focus shows one too");
    assert!(left.ends_with("December 13"), "a week before the last: {left}");
}

#[test]
fn a_date_is_picked_from_the_keyboard_and_limits_hold() {
    let mut driven = Driven::on("date_pickers");
    driven.ui.focus_key("from");
    driven.event(Event::Activate);
    assert_eq!(driven.ui.focused_key().as_deref(), Some("from-days"));
    driven.event(Event::Nav(Direction::Left));
    driven.event(Event::Nav(Direction::Down));
    driven.event(Event::Activate);
    assert!(driven.ui.find("from-calendar").is_none(), "picking closes it");
    assert_eq!(driven.ui.focused_key().as_deref(), Some("from"));
    driven.ui.focus_key("until");
    driven.event(Event::Activate);
    driven.event(Event::Key(Key::PageUp));
    driven.event(Event::Nav(Direction::Right));
    driven.event(Event::Nav(Direction::Down));
    driven.event(Event::Activate);
    driven.expect("8 nights away");
}

#[test]
fn a_date_is_picked_with_the_pointer_in_another_month() {
    let mut driven = Driven::on("date_pickers");
    driven.click("from");
    driven.click("from-after");
    let title = driven.ui.find("from-month").and_then(|node| node.text().map(str::to_owned)).unwrap();
    let day = driven
        .ui
        .layout()
        .nodes
        .iter()
        .filter_map(|node| node.key.clone())
        .find(|key| key.starts_with("from-") && key.ends_with("-15"));
    driven.click(&day.unwrap());
    let shown = driven.ui.visible_texts();
    assert!(shown.iter().any(|text| text.starts_with("15 ") && title.starts_with(&text[3..6])), "{shown:?} {title}");
}

#[test]
fn rows_are_put_in_order_by_dragging_and_from_the_keyboard() {
    let mut driven = Driven::on("reorder");
    let order = |driven: &mut Driven| {
        let mut rows: Vec<(f32, &str)> = Vec::new();
        for chore in ["Water the plants", "Feed the cat", "Bake some bread", "Read a chapter"] {
            let list = if driven.ui.find(&format!("today-{chore}")).is_some() { "today" } else { "later" };
            let rect = driven.ui.rect(&format!("{list}-{chore}"));
            rows.push((rect.x * 10.0 + rect.y, chore));
        }
        rows.sort_by(|first, second| first.0.total_cmp(&second.0));
        rows.into_iter().map(|(_, chore)| chore).collect::<Vec<_>>()
    };
    let water = driven.ui.rect("today-Water the plants").center();
    let bread = driven.ui.rect("today-Bake some bread");
    driven.drag(water, Point::new(water.x, bread.bottom() - 4.0));
    assert_eq!(order(&mut driven), ["Feed the cat", "Bake some bread", "Water the plants", "Read a chapter"]);
    driven.ui.focus_key("today-Read a chapter");
    driven.run(0.1);
    driven.ui.press_shortcut(&Shortcut::new(Key::Home).alt());
    assert_eq!(order(&mut driven), ["Read a chapter", "Feed the cat", "Bake some bread", "Water the plants"]);
    assert_eq!(driven.ui.focused_key().as_deref(), Some("today-Read a chapter"), "focus goes with it");
    let (feed, fence) = (driven.ui.rect("today-Feed the cat").center(), driven.ui.rect("later-Paint the fence"));
    driven.drag(feed, fence.center());
    assert!(driven.ui.find("later-Feed the cat").is_some());
}

#[test]
fn plants_are_sorted_and_renamed_in_the_table() {
    let mut driven = Driven::on("table");
    driven.click("plants-heading-1");
    let first = driven.ui.rect("plants-cell-0-Plant").center();
    for _ in 0..2 {
        driven.ui.click(first);
    }
    driven.run(0.1);
    assert_eq!(driven.ui.focused_key().as_deref(), Some("name"));
    driven.event(Event::Text("Aster ".to_owned()));
    driven.event(Event::Key(Key::Enter));
    driven.run(0.1);
    let shown = driven.ui.visible_texts();
    assert!(shown.iter().any(|text| text.contains("Aster") && text.contains("Clover")), "{shown:?}");
    driven.ui.focus_key("plants-cell-2-Plant");
    driven.run(0.1);
    driven.event(Event::Text("O".to_owned()));
    driven.run(0.1);
    driven.event(Event::Text("ak".to_owned()));
    driven.event(Event::Key(Key::Enter));
    driven.run(0.1);
    assert!(driven.ui.visible_texts().iter().any(|text| text == "Oak"), "typing on a cell writes over it");
    driven.click("plants-heading-3");
    driven.click("plants-heading-3");
    assert!(driven.ui.visible_texts().iter().any(|text| text == "99.9"));
}

#[test]
fn charts_answer_to_pointer_and_arrows_and_turn_into_tables() {
    let mut driven = Driven::on("line_chart");
    let plot = driven.ui.rect("distance");
    driven.point_at(Point::new(plot.x + plot.width * 2.1 / 11.0, plot.center().y));
    driven.expect("88 km");
    driven.expect("41 km");
    assert!(!driven.ui.visible_texts().iter().any(|text| text.contains("NaN")), "a gap says nothing");
    driven.event(Event::PointerLeave);
    assert!(driven.ui.find("tip").is_none());
    driven.ui.focus_key("distance");
    driven.event(Event::Nav(Direction::Right));
    driven.event(Event::Nav(Direction::Right));
    let chart = driven.ui.by_role(Role::Chart, "Kilometres a month");
    assert_eq!(chart.value_text.as_deref(), Some("Feb: Walked 71 km, Cycled 24 km, Swam 15 km"));
    driven.click("as-table");
    driven.ui.by_role(Role::ColumnHeader, "Cycled");
    driven.ui.by_role(Role::Cell, "104 km");

    let mut bars = Driven::on("bar_chart");
    let wednesday = bars.ui.rect("bakery-2").center();
    bars.point_at(wednesday);
    bars.expect("61");
    bars.click("bakery-view-1");
    bars.ui.by_role(Role::ColumnHeader, "Rye");
}

#[test]
fn a_donut_slice_is_read_in_the_middle() {
    let mut driven = Driven::on("donut");
    driven.expect("431 GB");
    let ring = driven.ui.rect("storage-ring");
    driven.point_at(Point::new(ring.right() - 16.0, ring.center().y));
    driven.expect("Photos, 49%");
    driven.point_at(ring.center());
    driven.expect("Total");
}

#[test]
fn a_wizard_waits_until_each_step_is_ready() {
    let mut driven = Driven::on("wizards");
    driven.click("setup-next");
    assert!(driven.ui.find("workspace").is_some(), "not without a name");
    driven.ui.focus_key("workspace");
    driven.ui.type_text("Pond");
    driven.click("setup-next");
    driven.click("plan-1");
    driven.click("setup-next");
    driven.expect("Pond is ready to be made.");
    driven.click("setup-back");
    assert!(driven.ui.find("plan-1").is_some());
    driven.click("setup-next");
    driven.click("agree");
    driven.click("setup-next");
    driven.expect("All done!");
}

#[test]
fn toasts_leave_by_themselves_but_not_from_under_the_pointer() {
    let mut driven = Driven::on("toasts");
    driven.click("save");
    driven.click("tell");
    driven.run(2.0);
    driven.expect("Your changes are saved");
    let second = driven.ui.rect("toast-2").center();
    driven.point_at(second);
    driven.run(3.0);
    assert!(!driven.shows("Your changes are saved"));
    driven.expect("A new version is ready");
    driven.click("toast-close-2");
    driven.run(0.1);
    assert!(!driven.shows("A new version is ready"));
}

#[test]
fn the_colour_square_keeps_its_hue_through_black() {
    let mut driven = Driven::on("color_pickers");
    let square = driven.ui.rect("paint-square");
    let hue = |driven: &mut Driven| driven.ui.by_role(Role::Slider, "Hue").value.unwrap();
    let before = hue(&mut driven);
    driven.drag(square.center(), Point::new(square.x + 2.0, square.bottom() + 40.0));
    assert!((hue(&mut driven) - before).abs() < 0.01, "black has no hue of its own");
    driven.ui.focus_key("paint-hue");
    driven.event(Event::Nav(Direction::Right));
    assert!(hue(&mut driven) > before);
}

#[test]
fn a_shortcut_changed_in_the_menu_bar_demo_runs_its_command() {
    let mut driven = Driven::on("menu_bars");
    let chosen = Shortcut::main(Key::Character('j'));
    driven.click("shortcut-publish");
    let response = driven.ui.press_shortcut(&chosen);
    driven.send(response.messages);
    driven.expect(&chosen.to_string());
    let response = driven.ui.press_shortcut(&chosen);
    driven.send(response.messages);
    driven.expect("Published");
}

#[test]
fn everything_in_the_trays_menu_can_be_chosen_and_the_theme_is_ticked() {
    let mut app = App::default();
    app.update(Msg::Theme(Preset::Light));
    let mut ui = Ui::new(Size::new(900.0, 700.0), view(&app));
    let commands = ui.commands();
    for entry in tray_menu().entries {
        let MenuEntry::Command(name) = entry else { continue };
        let found = commands.iter().find(|command| command.name == name).expect("it's a command");
        assert_eq!((found.unavailable.clone(), found.runs_alone()), (None, true));
        assert_eq!(found.checked == Some(true), *name == *"light_theme");
    }
    assert_eq!(ui.choose_command("dark_theme").messages, [Msg::Theme(Preset::Dark)]);
}

#[test]
fn an_accordion_opens_one_at_a_time() {
    let mut driven = Driven::on("accordion");
    assert!(driven.ui.find("questions-body-0").is_some());
    driven.click("questions-2");
    assert!(driven.ui.find("questions-body-0").is_none() && driven.ui.find("questions-body-2").is_some());
}

fn system_fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load_system_fonts();
    fonts.prefer(&["Inter", "SF Pro Text", "System Font", "Helvetica Neue", "Segoe UI", "Noto Sans", "DejaVu Sans"]);
    fonts
}

#[test]
fn it_draws() {
    let Ok(folder) = std::env::var("KITCHEN_SINK_SHOTS") else { return };
    let only = std::env::var("KITCHEN_SINK_ONLY").ok().filter(|only| !only.is_empty());
    let fonts = system_fonts();
    let pages = std::iter::once(None).chain(entries().map(|entry| Some(entry.id)));
    for page in pages.filter(|page| only.as_deref().is_none_or(|only| only.split(',').any(|id| Some(id) == *page))) {
        for (name, preset) in [("dark", Preset::Dark), ("light", Preset::Light)] {
            let mut driven = Driven::sized(Size::new(1000.0, 720.0));
            driven.ui.set_measure(fonts.clone());
            driven.send(vec![Msg::Theme(preset)]);
            driven.send(page.map(Msg::Open).into_iter().collect());
            driven.run(0.6);
            let picture = driven.ui.render(1.5, &fonts, &Textures::new());
            let path = format!("{folder}/{}-{name}.png", page.unwrap_or("home"));
            picture.save_png(path).expect("the picture saves");
        }
    }
}

fn save(driven: &mut Driven, fonts: &Fonts, name: &str) {
    let Ok(folder) = std::env::var("KITCHEN_SINK_SHOTS") else { return };
    let picture = driven.ui.render(1.5, fonts, &Textures::new());
    picture.save_png(format!("{folder}/{name}.png")).expect("the picture saves");
}

#[test]
fn it_draws_what_opens() {
    if std::env::var_os("KITCHEN_SINK_SHOTS").is_none() {
        return;
    }
    let fonts = system_fonts();
    let on = |id: &'static str, preset: Preset| {
        let mut driven = Driven::sized(Size::new(1000.0, 720.0));
        driven.ui.set_measure(fonts.clone());
        driven.send(vec![Msg::Theme(preset), Msg::Open(id)]);
        driven.run(0.1);
        driven
    };
    let mut dates = on("date_pickers", Preset::Light);
    dates.click("from");
    dates.run(0.3);
    save(&mut dates, &fonts, "open-dates");
    let mut menus = on("context_menus", Preset::Dark);
    let paper = menus.ui.rect("paper").center();
    menus.event(Event::Secondary { position: paper });
    menus.run(0.3);
    save(&mut menus, &fonts, "open-menu");
    let mut bars = on("menu_bars", Preset::Dark);
    bars.click("menu-title-File");
    bars.run(0.3);
    save(&mut bars, &fonts, "open-menu-bar");
    let mut dialogs = on("dialogs", Preset::Light);
    dialogs.click("open");
    dialogs.run(0.3);
    save(&mut dialogs, &fonts, "open-dialog");
    let mut drawers = on("drawers", Preset::Light);
    drawers.click("from-Right");
    drawers.run(1.0);
    save(&mut drawers, &fonts, "open-drawer");
    let mut toasts = on("toasts", Preset::Custom);
    for key in ["save", "tell", "wrong"] {
        toasts.click(key);
    }
    toasts.run(0.5);
    save(&mut toasts, &fonts, "open-toasts");
    let mut line = on("line_chart", Preset::Dark);
    line.click("fill");
    let plot = line.ui.rect("distance");
    let june = Point::new(plot.x + plot.width * 5.0 / 11.0, plot.center().y);
    line.point_at(june);
    line.run(0.3);
    save(&mut line, &fonts, "open-line");
    let mut bars = on("bar_chart", Preset::Light);
    bars.click("stack");
    let friday = bars.ui.rect("bakery-4").center();
    bars.point_at(friday);
    bars.run(0.3);
    save(&mut bars, &fonts, "open-bars");
    let mut plants = on("table", Preset::Light);
    plants.click("plants-heading-1");
    let (from, to) = (plants.ui.rect("plants-cell-1-Plant").center(), plants.ui.rect("plants-cell-3-Likes").center());
    plants.event(Event::PointerDown { pointer: PointerId::MOUSE, position: from, kind: PointerKind::Mouse });
    plants.point_at(to);
    plants.run(0.3);
    save(&mut plants, &fonts, "open-plants");
    let mut table = on("line_chart", Preset::Light);
    table.click("as-table");
    table.run(0.3);
    save(&mut table, &fonts, "open-table");
    let mut reorder = on("reorder", Preset::Dark);
    let row = reorder.ui.rect("today-Water the plants");
    let grip = Point::new(row.x + 16.0, row.center().y);
    reorder.event(Event::PointerDown { pointer: PointerId::MOUSE, position: grip, kind: PointerKind::Mouse });
    reorder.point_at(Point::new(grip.x, grip.y + 70.0));
    reorder.run(0.5);
    save(&mut reorder, &fonts, "open-reorder");
    let mut popover = on("popovers", Preset::Dark);
    popover.click("size");
    popover.run(0.3);
    save(&mut popover, &fonts, "open-popover");
    let mut calendar = on("contributions", Preset::Light);
    let day = calendar.ui.rect("year-150").center();
    calendar.point_at(day);
    calendar.run(0.3);
    save(&mut calendar, &fonts, "open-calendar");
    let mut card = on("tooltips", Preset::Dark);
    let whole = card.ui.rect("whole").center();
    card.point_at(whole);
    card.run(0.3);
    save(&mut card, &fonts, "open-card");
    for id in ["line_chart", "theming", "wizards"] {
        let mut narrow = Driven::sized(Size::new(700.0, 600.0));
        narrow.ui.set_measure(fonts.clone());
        narrow.send(vec![Msg::Theme(Preset::Custom), Msg::Open(id)]);
        narrow.run(0.1);
        save(&mut narrow, &fonts, &format!("narrow-{id}"));
    }
    let mut moving = on("tab_bar", Preset::Dark);
    moving.click("tabs-4");
    moving.run(0.12);
    save(&mut moving, &fonts, "open-tabs");
}

#[test]
fn a_burning_button_still_works_and_the_window_can_be_a_television() {
    let mut driven = Driven::on("shaders");
    driven.click("press");
    driven.expect("Pressed 1");
    driven.click("tube");
    assert!(driven.app.tube.0);
    for effect in [foil(), waves(4.0), dissolve(0.5), tube().effect, flowing([0.0; 8])] {
        assert_eq!(problem_in(effect.shader.source()), None);
    }
}

#[test]
fn every_side_of_the_cube_works_once_it_is_turned_to() {
    let mut driven = Driven::on("cube");
    driven.click("press");
    driven.expect("Pressed 1");
    let fan = |driven: &mut Driven| driven.ui.by_role(Role::Switch, "Fan").checked;
    let before = fan(&mut driven);
    assert!(!driven.shows("Fan"), "it's on the left, out of sight");
    driven.click("Left");
    driven.run(3.0);
    driven.click("fan");
    assert_ne!(fan(&mut driven), before);
}

#[test]
fn a_hand_is_played_and_dealt_again() {
    let mut driven = Driven::on("cards");
    driven.run(3.0);
    let cards = |driven: &mut Driven| -> Vec<String> {
        let nodes = driven.ui.access_tree().into_iter();
        nodes.filter(|node| node.pressable && node.name.contains(" of ")).map(|node| node.name).collect()
    };
    let before = cards(&mut driven);
    assert_eq!(before.len(), 8);
    let first = driven.ui.by_role(Role::Button, &before[0]).id;
    let picked = driven.ui.perform(first, &AccessAction::Activate).unwrap().messages;
    driven.send(picked);
    assert!(driven.ui.visible_texts().iter().any(|words| words.starts_with("High card")));
    driven.click("play");
    driven.run(3.5);
    let after = cards(&mut driven);
    assert_eq!((after.len(), after.contains(&before[0])), (8, false));
}

#[test]
fn controllers_show_what_they_are_doing() {
    let mut driven = Driven::on("controller");
    driven.expect("Connect a controller, then press something on it.");
    let pad = Pad { name: "Pretend pad".to_owned(), left: Point::new(0.5, -1.0), ..Pad::default() };
    driven.send(vec![Msg::Pads(vec![pad])]);
    driven.expect("Pretend pad");
    driven.expect("0.50, -1.00");
    driven.click("keep");
    assert!(driven.app.pads.kept);
    driven.send(vec![Msg::Open("badges")]);
    assert!(!driven.app.pads.kept, "only that page keeps them");
}

#[test]
fn notes_in_a_dock_are_kept_behind_another_tab() {
    let mut driven = Driven::on("docks");
    driven.ui.focus_key("notes");
    driven.ui.run_text_command(TextCommand::SelectAll);
    let typed = driven.ui.type_text("Buy milk").messages;
    driven.send(typed);
    driven.click("dock-tab-preview");
    assert!(driven.ui.find("notes").is_none());
    driven.click("dock-tab-notes");
    assert!(driven.ui.visible_texts().contains(&"Buy milk".to_owned()));
}

#[test]
fn every_page_rests_once_it_has_been_used_and_left() {
    let mut restless = Vec::new();
    for entry in entries() {
        let mut driven = Driven::on(entry.id);
        let pressable: Vec<String> =
            driven.ui.access_tree().into_iter().filter(|node| node.pressable).filter_map(|node| node.key).collect();
        for key in pressable {
            driven.ui.activate_key(&key);
            driven.run(0.1);
        }
        let rests = |driven: &mut Driven| {
            driven.run(12.0);
            driven.ui.display_list();
            !driven.ui.needs_frame()
        };
        let used = rests(&mut driven);
        driven.send(vec![Msg::Behind(false), Msg::Open("badges")]);
        let left = rests(&mut driven);
        if !(used && left) {
            restless.push((entry.id, left));
        }
    }
    assert_eq!(
        restless,
        [("animation", true), ("progress", true), ("backdrops", true), ("shaders", true)],
        "only these never stop, and only while they show"
    );
}

#[test]
fn a_narrow_window_keeps_the_pages_in_a_drawer() {
    let mut driven = Driven::sized(Size::new(390.0, 780.0));
    assert!(driven.ui.find("entries").is_none());
    driven.click("Open the menu");
    driven.run(0.4);
    driven.click("open-buttons");
    driven.run(0.6);
    assert!(driven.ui.find("entries").is_none(), "choosing one closes it");
    driven.expect("Buttons");
    driven.click("Open the menu");
    driven.run(0.4);
    let outside = Point::new(370.0, 400.0);
    driven.event(Event::PointerDown { pointer: PointerId::MOUSE, position: outside, kind: PointerKind::Mouse });
    driven.event(Event::PointerUp { pointer: PointerId::MOUSE, position: outside });
    assert!(!driven.app.drawer, "so does pressing beside it");
    driven.ui.resize(WIDE);
    assert!(driven.ui.find("entries").is_some() && driven.ui.find("Open the menu").is_none());
}

#[test]
fn a_finger_opens_and_closes_the_menu_of_a_narrow_window() {
    let mut driven = Driven::sized(Size::new(390.0, 780.0));
    let mut swipe = |from: f32, to: f32| {
        let messages = driven.ui.drag(Point::new(from, 400.0), Point::new(to, 400.0), 8).messages;
        driven.send(messages);
        driven.run(1.0);
        (driven.app.drawer, driven.ui.find("entries").is_some())
    };
    assert_eq!(swipe(200.0, 380.0), (false, false), "not from the middle of the page");
    assert_eq!(swipe(4.0, 200.0), (true, true));
    assert_eq!(swipe(200.0, 20.0), (false, false));
}

#[test]
fn a_finger_scrolls_the_menu_of_a_narrow_window() {
    for lean in [0.0, 0.3, -0.3, -0.9] {
        let mut driven = Driven::sized(Size::new(390.0, 660.0));
        driven.click("Open the menu");
        driven.run(1.0);
        let top = |driven: &mut Driven| driven.ui.find("open-buttons").unwrap().rect.y;
        let before = top(&mut driven);
        let messages = driven.ui.drag(Point::new(150.0, 500.0), Point::new(150.0 + 200.0 * lean, 300.0), 20).messages;
        driven.send(messages);
        driven.run(0.05);
        assert!(top(&mut driven) < before - 150.0, "leaning by {lean} it moved {}", before - top(&mut driven));
        assert!(driven.app.drawer);
        let themes = driven.ui.find("theme").unwrap().rect;
        assert!(themes.bottom() <= 660.0, "what's under the list is seen too: {themes:?}");
    }
}

#[test]
fn letters_are_thrown_away_or_put_back() {
    let mut driven = Driven::on("swipes");
    let shows = |driven: &mut Driven, title: &str| driven.ui.visible_texts().iter().any(|words| words == title);
    let mut throw = |title: &str, by: f32| {
        let from = driven.ui.by_role(Role::Button, "Archive").rect.center();
        let from = Point::new(from.x - 200.0, from.y);
        let messages = driven.ui.drag(from, Point::new(from.x + by, from.y), 10).messages;
        driven.send(messages);
        driven.run(1.5);
        shows(&mut driven, title)
    };
    assert!(throw("Your parcel is here", 60.0), "a short push springs back");
    assert!(!throw("Your parcel is here", 250.0));
    assert!(!throw("Lunch on Friday?", -250.0), "either way will do");
    driven.click("archive-The bill for March");
    driven.run(0.5);
    assert!(!shows(&mut driven, "The bill for March"));
    driven.click("back");
    assert!(shows(&mut driven, "The bill for March"));
}

#[test]
fn a_trip_is_counted_once_it_is_over() {
    let mut driven = Driven::on("animation");
    driven.click("trip");
    driven.run(0.5);
    driven.expect("Trips made: 0");
    driven.run(2.0);
    driven.expect("Trips made: 1");
}

#[test]
fn pressed_keys_are_logged_and_can_be_changed() {
    let mut driven = Driven::on("hotkeys");
    driven.ui.focus_key("typing");
    for key in [Key::End, Key::End, Key::Home] {
        driven.event(Event::Key(key));
    }
    driven.expect("text.line_end");
    driven.expect("x2");
    driven.expect("text.line_start");
    let mut keymap = driven.app.keymap.clone();
    keymap.set("text.line_start", Some(Shortcut::new(Key::Function(4))));
    driven.send(vec![Msg::Remap(keymap)]);
    driven.event(Event::Key(Key::Function(4)));
    driven.expect("F4");
    assert!(!driven.shows("no command"));
    driven.event(Event::Key(Key::Home));
    driven.expect("no command");
}

#[test]
fn each_creature_has_moves_of_its_own() {
    let mut driven = Driven::on("models");
    driven.expect("Tip hat");
    driven.click("Lima");
    driven.expect("Cheer");
    driven.expect("Rake");
    driven.click("doing-0");
    driven.click("trick");
    driven.click("Trine");
    driven.expect("Slingshot");
    driven.click("playing");
    driven.click("stage");
    driven.expect("Trine");
}

#[test]
fn cards_dealt_far_from_where_they_were_laid_out_keep_their_faces() {
    let mut driven = Driven::sized(Size::new(466.0, 467.0));
    driven.send(vec![Msg::Open("cards")]);
    driven.run(3.0);
    let ranks = |driven: &mut Driven| {
        let texts = driven.ui.visible_texts();
        texts
            .iter()
            .filter(|words| words.parse::<u32>().is_ok() || ["A", "K", "Q", "J"].contains(&words.as_str()))
            .count()
    };
    driven.ui.scroll_by(Point::new(230.0, 300.0), 200.0);
    driven.run(0.5);
    let before = ranks(&mut driven);
    driven.ui.scroll_by(Point::new(230.0, 300.0), 190.0);
    driven.run(0.5);
    assert!(driven.ui.scroll_offset("page-cards") > 300.0, "where they were laid out has gone by");
    assert!(before >= 8, "{before}");
    assert_eq!(ranks(&mut driven), before);
}

#[test]
fn the_theme_follows_the_system_until_one_is_picked() {
    let mut app = App::default();
    let light = Preferences { dark: Some(false), more_contrast: true, ..Preferences::default() };
    app.update(Msg::Preferences(light));
    assert_eq!((app.theme, Preset::of(&app.theme)), (Theme::LIGHT.sharper(), Preset::Light));
    app.update(Msg::Theme(Preset::Dark));
    app.update(Msg::Preferences(light));
    assert_eq!(app.theme, Theme::DARK);
}

#[test]
fn the_menu_button_moves_out_from_under_a_clock_that_comes_late() {
    let mut driven = Driven::sized(Size::new(466.0, 678.0));
    driven.ui.set_fills_edges(true);
    driven.run(0.1);
    driven.ui.set_safe_area(Insets { top: 0.0, right: 84.0, bottom: 34.0, left: 0.0 });
    driven.run(0.1);
    driven.ui.set_covered(vec![Rect::new(384.0, 0.0, 82.0, 174.0)]);
    driven.run(0.1);
    let menu = driven.ui.rect("Open the menu");
    assert!(menu.y >= 174.0, "{menu:?}");
}

#[test]
fn a_plucked_string_begins_and_ends_quietly() {
    let sounds = Sounds::unheard();
    let playing = sounds.play(&plucked());
    let taken = sounds.take(44_100, 44_100 * 2);
    let loudest = |part: &[[f32; 2]]| part.iter().flatten().fold(0.0, |most: f32, sample| most.max(sample.abs()));
    assert!(loudest(&taken[..20]) < 0.1 && loudest(&taken) > 0.3 && loudest(&taken[60_000..]) < 0.02);
    assert!(playing.is_over());
}

#[test]
fn a_page_keeps_what_was_typed_as_the_window_grows_and_shrinks() {
    let mut driven = Driven::on("code_editing");
    driven.click("editor");
    let typed = driven.ui.type_text("ZEBRA").messages;
    driven.send(typed);
    for width in [440.0, 1120.0, 440.0] {
        driven.ui.resize(Size::new(width, 1400.0));
        driven.run(0.5);
        assert!(driven.ui.visible_texts().iter().any(|text| text.contains("ZEBRA")), "lost at {width}");
    }
}

#[test]
fn a_number_is_dragged_and_undone_in_one_step() {
    let mut driven = Driven::on("sliders");
    let field = driven.ui.rect("wide");
    let from = Point::new(field.x - 12.0, field.y + field.height / 2.0);
    let written = |driven: &mut Driven| {
        let tree = driven.ui.access_tree();
        tree.into_iter().find(|node| node.key.as_deref() == Some("wide")).and_then(|node| node.text).unwrap()
    };
    driven.ui.drag_mouse(from, Point::new(from.x + 80.0, from.y), 8);
    assert_eq!(written(&mut driven), "190");
    driven.click("undo-wide");
    assert_eq!(written(&mut driven), "120");
}

/// Each is as wide as it is on purpose: a cube with its corners out, and a picture of a phone.
const WIDE_ON_PURPOSE: [&str; 2] = ["cube", "tab_bar"];

#[test]
fn nothing_in_a_demo_is_cut_off_or_overlaps_on_a_phone_or_a_desk() {
    let mut problems = Vec::new();
    for entry in entries().filter(|entry| !WIDE_ON_PURPOSE.contains(&entry.id)) {
        let mut driven = Driven::on(entry.id);
        driven.run(1.0);
        let found = driven.ui.review_at([WIDE, Size::new(390.0, 800.0)]).into_iter();
        // The sidebar is put away on a phone.
        problems.extend(found.filter(|problem| problem.flaw != Flaw::Missing).map(|problem| (entry.id, problem)));
    }
    assert_eq!(problems, []);
}

/// Everything here goes through what the GPU drew: where the computer is, and what the arm painted.
#[test]
fn a_computer_in_a_room_chooses_what_its_arm_paints_with() {
    let Some((device, queue)) = headless() else { return };
    let mut renderer = Renderer::new(device, queue, FORMAT);
    let mut driven = Driven::on("studio");
    let mut frames = |driven: &mut Driven, count: usize| {
        for _ in 0..count {
            driven.run(1.0 / 60.0);
            let commands = driven.ui.display_list();
            renderer.draw_pictures(&commands, 1.0, 1.0 / 60.0);
        }
    };
    frames(&mut driven, 2);
    let middle = |driven: &mut Driven, key: &str| {
        let rect = driven.ui.access_tree().into_iter().find(|node| node.key.as_deref() == Some(key)).unwrap().rect;
        assert!(rect.width > 10.0 && rect.height > 10.0, "{key} shows at {rect:?}");
        rect.center()
    };
    let room = driven.ui.rect_of("room").unwrap();
    for key in ["Moss", "size", "wipe"] {
        let at = middle(&mut driven, key);
        assert!(room.contains(at), "{key} is in the room");
    }
    let at = middle(&mut driven, "Moss");
    let messages = driven.ui.click(at).messages;
    driven.send(messages);
    let chosen = |driven: &mut Driven| {
        let told = driven.ui.access_tree();
        told.into_iter().find(|node| node.checked == Some(true)).and_then(|node| node.key)
    };
    assert_eq!(chosen(&mut driven).as_deref(), Some("Moss"));
    driven.click("judge");
    driven.expect("0% covered");
    let easel = Point::new(room.x + room.width * 0.4, room.y + room.height * 0.4);
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    driven.event(Event::PointerDown { pointer, position: easel, kind });
    frames(&mut driven, 90);
    driven.event(Event::PointerUp { pointer, position: easel });
    frames(&mut driven, 5);
    driven.click("judge");
    assert!(!driven.shows("0% covered"), "it left no paint");
    let at = middle(&mut driven, "wipe");
    let messages = driven.ui.click(at).messages;
    driven.send(messages);
    driven.click("judge");
    driven.expect("0% covered");
}

/// Everything here is pressed where the GPU drew it, on a screen that bulges and a ball that turns.
#[test]
fn what_is_on_a_rounded_screen_and_on_a_turning_ball_is_used_where_it_shows() {
    let Some((device, queue)) = headless() else { return };
    let mut renderer = Renderer::new(device, queue, FORMAT);
    let mut driven = Driven::on("arcade");
    let mut frames = |driven: &mut Driven, count: usize| {
        for _ in 0..count {
            driven.run(1.0 / 60.0);
            let commands = driven.ui.display_list();
            renderer.draw_pictures(&commands, 1.0, 1.0 / 60.0);
        }
    };
    frames(&mut driven, 2);
    let press = |driven: &mut Driven, key: &str| {
        let messages = driven.ui.click_key(key).messages;
        driven.send(messages);
    };
    press(&mut driven, "Mint");
    press(&mut driven, "lamp-4");
    press(&mut driven, "lamp-5");
    driven.expect("2 of 8 lit");
    let round = |driven: &mut Driven, key: &str| {
        let told = driven.ui.access_tree().into_iter().find(|node| node.key.as_deref() == Some(key)).unwrap();
        !told.rect.is_empty()
    };
    assert!(!round(&mut driven, "lamp-1"), "it's round the back");
    let along = driven.ui.access_tree().into_iter().find(|node| node.key.as_deref() == Some("speed")).unwrap().rect;
    let middle = along.center();
    let messages = driven.ui.drag_mouse(middle, Point::new(along.right() + 60.0, middle.y), 6).messages;
    driven.send(messages);
    frames(&mut driven, 120);
    assert!(round(&mut driven, "lamp-1"), "it has come round");
    press(&mut driven, "lamp-1");
    driven.expect("3 of 8 lit");
    press(&mut driven, "out");
    driven.expect("0 of 8 lit");
}
