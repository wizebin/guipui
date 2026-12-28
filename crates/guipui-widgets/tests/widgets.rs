use std::sync::Arc;

use guipui::access::Role;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column, row, text};
use guipui::event::{Direction, Event, Key, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::keymap::Keymap;
use guipui::paint::Color;
use guipui::paint::display::DrawCommand;
use guipui::paint::image::Textures;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_widgets::combo::{ComboProps, combo};
use guipui_widgets::controls::{Tone, button, checkbox, field, form_row, icon_button, panel, slider, switch, tabs};
use guipui_widgets::dialog::dialog;
use guipui_widgets::menu::{MenuItem, menu};
use guipui_widgets::menu_bar::{MenuBarProps, menu_bar};
use guipui_widgets::select::{SelectProps, select};
use guipui_widgets::table::{Cells, Column, TableProps, table};
use guipui_widgets::theme::Theme;
use guipui_widgets::words::Words;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Saved,
    Deleted,
}

const SPECIES: [&str; 4] = ["Embo", "Pebblin", "Bitwisp", "Puddlepup"];
const KINDS: [&str; 4] = ["Slime", "Animal", "Plant", "Mineral"];

fn gallery(cx: &mut Cx, theme: &Theme) -> Element<Msg> {
    let theme = *theme;
    let name = cx.state("name", String::new);
    let wild = cx.state("wild", || true);
    let sound = cx.state("sound", || false);
    let volume = cx.state("volume", || 0.4f32);
    let tab = cx.state("tab", || 0usize);
    let species = cx.state("species", || None::<usize>);
    let confirming = cx.state("confirming", || false);
    let kind = cx.state("kind", String::new);
    let rename = name.setter();
    let pick = species.setter();
    let chosen = Callback::new(move |place: usize| pick.set(Some(place)));
    let controls = panel(&theme)
        .width(360)
        .child(tabs(&theme, &["General", "Sound", "About"], *tab.get(), tab.setter()))
        .child(
            field(&theme, name.get().clone())
                .key("name")
                .placeholder("Name")
                .on_change(move |text| rename.set(text.to_owned())),
        )
        .child(select(SelectProps {
            name: "species".into(),
            options: SPECIES.iter().map(|species| Arc::from(*species)).collect(),
            selected: *species.get(),
            placeholder: "Pick a creature".into(),
            width: 220.0,
            on_select: chosen,
        }))
        .child(combo(ComboProps {
            name: "kind".into(),
            value: kind.get().as_str().into(),
            options: KINDS.iter().map(|kind| Arc::from(*kind)).collect(),
            placeholder: "Any type".into(),
            on_change: kind.setter().into(),
        }))
        .child(text(format!("kind {}", kind.get())).key("kind-shown").color(theme.muted))
        .child(checkbox(&theme, *wild.get(), "Found in the wild").key("wild").on_press(wild.toggle()))
        .child(switch(&theme, *sound.get(), "Sound").key("sound").on_press(sound.toggle()))
        .child(slider(&theme, *volume.get(), volume.setter()).key("volume"))
        .child(text(format!("volume {:.2}", volume.get())).key("volume-shown").color(theme.muted))
        .child(
            row()
                .gap(8)
                .child(button(&theme, "Save", Tone::Primary).key("save").on_press(Msg::Saved))
                .child(button(&theme, "Cancel", Tone::Plain).key("cancel"))
                .child(button(&theme, "Delete", Tone::Danger).key("delete").on_press(confirming.set(true))),
        );
    let confirm = dialog(
        &theme,
        "Delete this creature?",
        vec![
            text("It can't be brought back.").color(theme.muted),
            row()
                .gap(8)
                .child(button(&theme, "Keep it", Tone::Plain).key("keep").on_press(confirming.set(false)))
                .child(
                    button(&theme, "Delete", Tone::Danger)
                        .key("really")
                        .on_press((confirming.set(false), Msg::Deleted)),
                ),
        ],
        confirming.set(false),
    );
    let actions = vec![
        MenuItem::Heading("Row".to_owned()),
        MenuItem::new("Copy row as CSV", Msg::Saved),
        MenuItem::new("Copy row as JSON", Msg::Saved),
        MenuItem::Separator,
        MenuItem::new("Delete row", Msg::Deleted).danger(),
    ];
    row()
        .size(800, 600)
        .pad(24)
        .gap(24)
        .provide(theme)
        .background(theme.background)
        .child(controls)
        .child(column().child(menu(&theme, actions)))
        .child(confirming.get().then_some(confirm))
}

fn ui() -> Ui<Msg> {
    let options = guipui::ui::Options { tab_moves_focus: true, ..Default::default() };
    Ui::new(Size::new(800.0, 600.0), component(gallery, Theme::DARK)).with_options(options)
}

fn shows(ui: &mut Ui<Msg>, words: &str) -> bool {
    ui.visible_texts().iter().any(|text| text == words)
}

#[test]
fn a_select_opens_picks_and_closes_from_a_controller() {
    let mut ui = ui();
    assert!(shows(&mut ui, "Pick a creature"));
    ui.focus_key("species");
    ui.activate();
    assert_eq!(ui.focused_key().as_deref(), Some("species-0"), "opening it takes focus to its options");
    ui.nav(Direction::Down);
    ui.nav(Direction::Down);
    ui.activate();
    assert!(ui.find("species-menu").is_none(), "picking closes it");
    assert!(shows(&mut ui, "Bitwisp"));
    assert_eq!(ui.focused_key().as_deref(), Some("species"), "and focus goes back to the select");
    ui.activate();
    assert_eq!(ui.focused_key().as_deref(), Some("species-2"));
    ui.handle(Event::Back);
    assert!(ui.find("species-menu").is_none());
    assert!(shows(&mut ui, "Bitwisp"));
}

#[test]
fn a_combo_takes_typed_text_or_a_value_picked_from_its_list() {
    let mut ui = ui();
    ui.click_key("kind");
    ui.type_text("Ghost");
    assert!(shows(&mut ui, "kind Ghost"), "anything can be typed");
    ui.click_key("kind-open");
    ui.click_key("kind-2");
    assert!(shows(&mut ui, "kind Plant"));
    assert!(ui.find("kind-menu").is_none(), "picking closes the list");
    ui.focus_key("kind-open");
    ui.activate();
    assert_eq!(ui.focused_key().as_deref(), Some("kind-2"));
    ui.nav(Direction::Down);
    ui.activate();
    assert!(shows(&mut ui, "kind Mineral"));
    assert_eq!(ui.focused_key().as_deref(), Some("kind-open"), "focus goes back to the button");
    ui.activate();
    ui.handle(Event::Back);
    assert!(ui.find("kind-menu").is_none());
    assert!(shows(&mut ui, "kind Mineral"));
}

#[test]
fn a_combo_lists_the_values_holding_what_is_typed() {
    let mut ui = ui();
    ui.click_key("kind");
    ui.type_text("im");
    ui.handle(Event::Back);
    ui.click_key("kind-open");
    assert!(ui.find("kind-0").is_some() && ui.find("kind-1").is_some(), "Slime and Animal hold it");
    assert!(ui.find("kind-2").is_none() && ui.find("kind-3").is_none(), "Plant and Mineral don't");
    ui.click_key("kind-1");
    assert!(shows(&mut ui, "kind Animal"));
}

#[test]
fn typing_in_a_combo_lists_values_to_pick_with_up_and_down() {
    let mut ui = ui();
    ui.click_key("kind");
    assert!(ui.find("kind-suggestions").is_none(), "nothing is listed until something is typed");
    ui.type_text("im");
    assert!(ui.find("kind-suggest-0").is_some() && ui.find("kind-suggest-1").is_some(), "Slime and Animal hold it");
    assert!(ui.find("kind-suggest-2").is_none());
    assert_eq!(ui.by_role(Role::MenuItem, "Slime").selected, Some(false), "nothing is lit to start with");
    ui.nav(Direction::Down);
    assert_eq!(ui.by_role(Role::MenuItem, "Slime").selected, Some(true));
    ui.nav(Direction::Down);
    ui.nav(Direction::Down);
    assert_eq!(ui.by_role(Role::MenuItem, "Animal").selected, Some(true), "down stops at the last");
    assert_eq!(ui.focused_key().as_deref(), Some("kind"), "focus stays in the text");
    ui.type_text("a");
    assert!(ui.find("kind-suggest-0").is_none(), "more typing narrows the list");
    ui.nav(Direction::Down);
    ui.handle(Event::Key(Key::Enter));
    assert!(shows(&mut ui, "kind Animal"));
    assert!(ui.find("kind-suggestions").is_none(), "picking puts the list away");
}

#[test]
fn a_combo_keeps_what_was_typed_unless_a_value_is_lit() {
    let mut ui = ui();
    ui.click_key("kind");
    ui.type_text("im");
    ui.handle(Event::Key(Key::Enter));
    assert!(shows(&mut ui, "kind im"), "Enter with nothing lit keeps the text");
    assert!(ui.find("kind-suggestions").is_none());
    ui.type_text("e");
    ui.nav(Direction::Down);
    ui.nav(Direction::Up);
    assert_eq!(ui.by_role(Role::MenuItem, "Slime").selected, Some(false), "up from the first lights none");
    ui.handle(Event::Back);
    assert!(ui.find("kind-suggestions").is_none(), "Back puts the list away");
    assert!(shows(&mut ui, "kind ime"));
    assert_eq!(ui.focused_key().as_deref(), Some("kind"));
    ui.nav(Direction::Down);
    assert_ne!(ui.focused_key().as_deref(), Some("kind"));
}

#[test]
fn a_combo_s_listed_values_can_be_pressed_and_close_when_focus_leaves() {
    let mut ui = ui();
    ui.click_key("kind");
    ui.type_text("in");
    ui.click_key("kind-suggest-3");
    assert!(shows(&mut ui, "kind Mineral"));
    assert!(ui.find("kind-suggestions").is_none());
    ui.click_key("kind");
    ui.type_text("x");
    ui.handle(Event::Key(Key::Backspace));
    assert!(ui.find("kind-suggestions").is_some());
    ui.handle(Event::Key(Key::Tab));
    assert!(ui.find("kind-suggestions").is_none(), "the list goes when focus does");
}

#[test]
fn a_select_works_from_the_pointer_too() {
    let mut ui = ui();
    ui.click_key("species");
    ui.click_key("species-3");
    assert!(shows(&mut ui, "Puddlepup"));
    ui.click_key("species");
    ui.click(Point::new(700.0, 500.0));
    assert!(ui.find("species-menu").is_none(), "a press elsewhere closes it");
}

#[test]
fn a_slider_follows_a_drag_and_the_directions() {
    let mut ui = ui();
    let rect = ui.rect("volume");
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    let at = |fraction: f32| Point::new(rect.x + rect.width * fraction, rect.y + rect.height * 0.5);
    ui.handle(Event::PointerDown { pointer, position: at(0.5), kind });
    assert!(shows(&mut ui, "volume 0.50"));
    ui.handle(Event::PointerMove { pointer, position: at(0.8), kind });
    ui.handle(Event::PointerUp { pointer, position: at(0.8) });
    assert!(shows(&mut ui, "volume 0.80"));
    ui.focus_key("volume");
    ui.nav(Direction::Right);
    ui.nav(Direction::Right);
    assert!(shows(&mut ui, "volume 0.90"));
    ui.nav(Direction::Left);
    assert!(shows(&mut ui, "volume 0.85"));
    assert_eq!(ui.focused_key().as_deref(), Some("volume"), "left and right move the slider, not focus");
    ui.nav(Direction::Up);
    assert_ne!(ui.focused_key().as_deref(), Some("volume"), "up and down still leave it");
}

#[test]
fn checkboxes_switches_and_tabs_answer_to_presses() {
    let mut ui = ui();
    let texts = |ui: &mut Ui<Msg>| ui.display_list().len();
    let before = texts(&mut ui);
    ui.click_key("wild");
    assert_eq!(texts(&mut ui), before - 1, "unticking takes the tick away");
    ui.focus_key("sound");
    ui.activate();
    ui.click_key("tab-1");
    assert_eq!(ui.click_key("save").messages, [Msg::Saved]);
}

#[test]
fn a_dialog_holds_focus_and_closes_from_inside_outside_or_back() {
    let mut ui = ui();
    ui.focus_key("delete");
    ui.activate();
    assert_eq!(ui.focused_key().as_deref(), Some("keep"));
    for _ in 0..3 {
        ui.handle(Event::Key(guipui::event::Key::Tab));
    }
    assert_eq!(ui.focused_key().as_deref(), Some("really"), "Tab goes round inside the dialog");
    assert!(ui.click(ui.point_on_surface()).messages.is_empty());
    assert!(ui.find("dialog").is_none(), "a press outside closes it");
    assert_eq!(ui.focused_key().as_deref(), Some("delete"));
    ui.activate();
    ui.handle(Event::Back);
    assert!(ui.find("dialog").is_none());
    ui.activate();
    ui.nav(Direction::Right);
    assert_eq!(ui.activate().messages, [Msg::Deleted]);
    assert!(ui.find("dialog").is_none());
}

trait Corner {
    fn point_on_surface(&self) -> Point;
}

impl Corner for Ui<Msg> {
    fn point_on_surface(&self) -> Point {
        Point::new(20.0, 20.0)
    }
}

#[test]
fn everything_says_what_it_is() {
    let mut ui = ui();
    assert_eq!(ui.by_role(Role::Checkbox, "Found in the wild").checked, Some(true));
    assert_eq!(ui.by_role(Role::Switch, "Sound").checked, Some(false));
    assert_eq!(ui.by_role(Role::Tab, "General").selected, Some(true));
    assert_eq!(ui.by_role(Role::Slider, "").value, Some(0.4));
    assert_eq!(ui.by_role(Role::TextInput, "Name").text.as_deref(), Some(""));
    assert_eq!(ui.by_role(Role::Button, "Pick a creature").expanded, Some(false));
    ui.activate_role(Role::Checkbox, "Found in the wild");
    assert_eq!(ui.by_role(Role::Checkbox, "Found in the wild").checked, Some(false));
    assert_eq!(ui.activate_role(Role::Button, "Save").messages, [Msg::Saved]);
    ui.activate_role(Role::Button, "Delete");
    let dialog = ui.by_role(Role::Dialog, "Delete this creature?");
    let keep = ui.by_role(Role::Button, "Keep it");
    assert!(keep.focused, "the dialog's first button has focus");
    let tree = ui.access_tree();
    assert_eq!(keep.parent.map(|parent| tree[parent].id), Some(dialog.id));
    assert!(
        !tree.iter().any(|node| node.role == Role::Label && node.name == "Save"),
        "a button's words are its name, not a label beside it"
    );
}

#[test]
fn typing_fills_the_field() {
    let mut ui = ui();
    ui.click_key("name");
    ui.type_text("Embo");
    assert_eq!(ui.find("name").and_then(|node| node.text()), Some("Embo"));
}

#[test]
fn it_draws() {
    let Ok(path) = std::env::var("WIDGETS_SHOT") else { return };
    let theme = if std::env::var("WIDGETS_THEME").as_deref() == Ok("light") { Theme::LIGHT } else { Theme::DARK };
    let fonts = Fonts::new();
    fonts.load(include_bytes!("../../guipui/tests/fonts/ComicNeue-Bold.ttf").to_vec());
    let mut ui: Ui<Msg> = Ui::new(Size::new(800.0, 600.0), component(gallery, theme)).with_measure(fonts.clone());
    ui.click_key("name");
    ui.type_text("Embo the brave");
    ui.click_key("sound");
    ui.click_key("species");
    ui.run(0.5);
    ui.render(2.0, &fonts, &Textures::new()).save_png(&path).expect("the picture saves");
    if let Ok(second) = std::env::var("WIDGETS_SHOT_DIALOG") {
        ui.handle(Event::Back);
        ui.click_key("delete");
        ui.run(0.5);
        ui.render(2.0, &fonts, &Textures::new()).save_png(second).expect("the picture saves");
    }
}

#[test]
fn a_table_follows_its_columns() {
    let cells = Cells::new(|row, column| format!("{row}/{column}"));
    let root = |count: usize| -> Element<Msg> {
        let columns = (0..count).map(|place| Column { title: format!("T{place}").into(), width: 60.0, numeric: false });
        column().size(400, 200).child(table(TableProps {
            name: "sheet".into(),
            columns: columns.collect(),
            rows: 2,
            cells: cells.clone(),
            row_height: 20.0,
            on_pick: Callback::new(|_| Msg::Saved),
            on_menu: Callback::new(|_| Msg::Saved),
        }))
    };
    let mut ui = Ui::new(Size::new(400.0, 200.0), root(3));
    ui.layout();
    ui.set_root(root(2));
    assert!(!ui.visible_texts().contains(&"T2".to_owned()));
    ui.set_root(root(4));
    assert!(ui.visible_texts().contains(&"T3".to_owned()));
}

#[test]
fn a_restyled_button_keeps_its_style_while_hovered() {
    let red = Color::hex(0xff0000);
    let root: Element<Msg> =
        column().child(button(&Theme::DARK, "Go", Tone::Plain).on_press(Msg::Saved).key("go").radius(20).color(red));
    let mut ui = Ui::new(Size::new(400.0, 200.0), root);
    let position = ui.point_on("go");
    ui.handle(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
    ui.run(1.0);
    let radius = ui.display_list().iter().find_map(|command| match command {
        DrawCommand::Rect { radius, .. } => Some(*radius),
        _ => None,
    });
    assert_eq!(radius, Some(20.0.into()));
}

#[test]
fn a_disabled_button_does_not_light_up_under_the_pointer() {
    let shown = |disabled: bool| {
        let root =
            column().child(button(&Theme::DARK, "Save", Tone::Plain).key("save").on_press(()).disabled(disabled));
        let mut ui = Ui::new(Size::new(200.0, 100.0), root);
        let before = ui.display_list();
        ui.handle(Event::PointerMove {
            pointer: PointerId::MOUSE,
            position: Point::new(10.0, 10.0),
            kind: PointerKind::Mouse,
        });
        ui.display_list();
        ui.run(1.0);
        before == ui.display_list()
    };
    assert!(shown(true));
    assert!(!shown(false));
}

#[test]
fn the_controls_can_speak_another_language() {
    let bar = menu_bar(MenuBarProps { menus: Vec::new(), commands: Vec::new(), keymap: Keymap::default() });
    let root: Element<()> = column().provide(Words { menus: "Menüs".into(), ..Words::default() }).child(bar);
    let mut ui = Ui::new(Size::new(200.0, 100.0), root);
    assert!(ui.access_tree().iter().any(|node| node.name == "Menüs"));
}

#[test]
fn an_icon_button_says_what_it_does_and_holds_its_picture_in_the_middle() {
    let picture = column().key("picture").size(10, 10);
    let root = column().child(icon_button(&Theme::DARK, "Delete", picture).key("delete").on_press(Msg::Deleted));
    let mut ui = Ui::new(Size::new(200.0, 100.0), root);
    assert_eq!(ui.activate_role(Role::Button, "Delete").messages, [Msg::Deleted]);
    assert_eq!(ui.rect("picture").center(), ui.rect("delete").center());
}

#[test]
fn a_form_row_names_its_field_and_says_what_is_wrong_with_it() {
    let row = |problem| form_row(&Theme::DARK, "Email", field(&Theme::DARK, "").key("email"), problem);
    let mut ui: Ui<Msg> = Ui::new(Size::new(200.0, 200.0), row(None));
    assert_eq!(ui.by_role(Role::TextInput, "Email").name, "Email");
    ui.focus_key("email");
    ui.set_root(row(Some("Not an address")));
    assert!(shows(&mut ui, "Not an address"));
    assert_eq!(ui.focused_key().as_deref(), Some("email"), "the field is still the same one");
}

#[test]
fn a_long_select_scrolls_to_what_is_chosen() {
    let props = SelectProps {
        name: "numbers".into(),
        options: (0..40).map(|number| Arc::from(format!("Number {number}"))).collect(),
        selected: Some(30),
        placeholder: "None".into(),
        width: 200.0,
        on_select: Callback::new(|_: usize| Msg::Saved),
    };
    let mut ui = Ui::new(Size::new(400.0, 500.0), select(props));
    ui.click_key("numbers");
    ui.tick(1.0);
    let (menu, chosen) = (ui.rect("numbers-menu"), ui.rect("numbers-30"));
    assert!(menu.y >= 0.0 && menu.bottom() <= 500.0, "{menu:?}");
    assert!(chosen.y >= menu.y && chosen.bottom() <= menu.bottom(), "{chosen:?} in {menu:?}");
    assert!(chosen.height > 25.0);
}

#[test]
fn a_button_keeps_its_label_whole_beside_long_words() {
    let label = "Remove it";
    let words = text("a rather long piece of text that has to wrap").expand(1);
    let root = row().width(140).child(words).child(button::<(), _>(&Theme::DARK, label, Tone::Plain).key("remove"));
    let mut ui = Ui::new(Size::new(140.0, 400.0), root);
    let alone =
        Ui::new(Size::new(400.0, 400.0), row().child(button::<(), _>(&Theme::DARK, label, Tone::Plain).key("remove")))
            .find("remove")
            .map(|node| node.rect.width);
    assert_eq!(ui.find("remove").map(|node| node.rect.width), alone);
}

#[test]
fn a_dialog_fits_a_window_narrower_than_itself() {
    for (wide, expected) in [(300.0, 276.0), (900.0, Theme::DARK.dialog_width)] {
        let mut ui = Ui::new(Size::new(wide, 500.0), dialog::<(), _, _>(&Theme::DARK, "Sure?", text("Really?"), ()));
        let window = ui.find("dialog").unwrap().rect;
        assert_eq!((window.width, window.x), (expected, (wide - expected) / 2.0));
    }
}
