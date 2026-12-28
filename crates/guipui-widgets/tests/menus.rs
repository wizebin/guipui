use guipui::access::Role;
use guipui::command::Command;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column};
use guipui::event::{Event, Key, Modifiers, PointerId, PointerKind, Shortcut};
use guipui::geometry::{Point, Size};
use guipui::keymap::Keymap;
use guipui::menu::Menu;
use guipui::ui::{Options, Ui};
use guipui_widgets::controls::{Tone, button, slider};
use guipui_widgets::dialog::dialog;
use guipui_widgets::menu_bar::{MenuBarProps, menu_bar};
use guipui_widgets::shortcuts::{ShortcutsProps, shortcuts};
use guipui_widgets::theme::Theme;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Open,
    Save,
    Grid,
    Remap(Keymap),
}

fn control(letter: char) -> Shortcut {
    Shortcut::new(Key::Character(letter)).control()
}

fn commands() -> Vec<Command<Msg>> {
    vec![
        Command::simple("open", "", Msg::Open).title("Open…").shortcut(control('o')),
        Command::simple("save", "", Msg::Save).shortcut(control('s')).only_if(false, "nothing has changed"),
        Command::simple("grid", "", Msg::Grid).checked(true),
    ]
}

fn bar(keymap: Keymap) -> Element<Msg> {
    let menus = vec![
        Menu::new("File").command("open").separator().command("save").command("gone"),
        Menu::new("View").menu(Menu::new("Show").command("grid")),
    ];
    column().child(menu_bar(MenuBarProps { menus, commands: commands(), keymap }))
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    let options = Options { tab_moves_focus: true, ..Options::default() };
    Ui::new(Size::new(600.0, 400.0), root).with_options(options)
}

#[test]
fn a_drawn_menu_bar_shows_and_runs_the_commands() {
    let mut keymap = Keymap::default();
    keymap.set("open", Some(control('k')));
    let mut ui = ui(bar(keymap));
    ui.click_key("menu-title-File");
    let shown = ui.visible_texts();
    assert!(shown.contains(&"Open…".to_owned()) && shown.contains(&control('k').to_string()), "{shown:?}");
    assert!(ui.by_role(Role::MenuItem, "Save").disabled);
    assert_eq!(ui.click_key("menu-save").messages, []);
    assert_eq!(ui.click_key("menu-open").messages, [Msg::Open]);
    assert!(ui.find("menu-open").is_none(), "it closes");

    ui.click_key("menu-title-File");
    let position = ui.point_on("menu-title-View");
    ui.handle(Event::PointerMove { pointer: PointerId::MOUSE, position, kind: PointerKind::Mouse });
    assert!(ui.find("menu-open").is_none() && ui.find("menu-grid").is_some(), "pointing at another opens it");
    assert_eq!(ui.by_role(Role::MenuItem, "Grid").selected, Some(true));
    ui.handle(Event::Back);
    assert!(ui.find("menu-grid").is_none());
}

fn settings(_cx: &mut Cx, keymap: &Keymap) -> Element<Msg> {
    let mut offered = ui(commands().into_iter().fold(column(), Element::command));
    let props =
        ShortcutsProps { commands: offered.commands(), keymap: keymap.clone(), on_change: Callback::new(Msg::Remap) };
    shortcuts(props)
}

fn choose(ui: &mut Ui<Msg>, command: &str, shortcut: Shortcut) -> Option<Keymap> {
    ui.click_key(&format!("shortcut-{command}"));
    assert!(ui.takes_shortcuts(), "it waits for the keys");
    taken(ui, |ui| ui.press_shortcut(&shortcut).messages)
}

fn taken(ui: &mut Ui<Msg>, act: impl FnOnce(&mut Ui<Msg>) -> Vec<Msg>) -> Option<Keymap> {
    let [Msg::Remap(keymap)] = &act(ui)[..] else { return None };
    ui.set_root(component(settings, keymap.clone()));
    Some(keymap.clone())
}

#[test]
fn a_shortcut_is_changed_taken_from_another_and_put_back() {
    let mut ui = ui(component(settings, Keymap::default()));
    let keymap = choose(&mut ui, "grid", control('g')).expect("nothing else has it");
    assert_eq!(keymap.to_string(), "grid = ctrl+g\n");
    assert!(!ui.takes_shortcuts());
    assert!(ui.visible_texts().contains(&control('g').to_string()));

    assert_eq!(choose(&mut ui, "grid", control('o')), None, "it asks first");
    assert!(ui.visible_texts().contains(&format!("{} is used by Open…", control('o'))));
    ui.click_key("clash-cancel");
    assert!(ui.find("clash").is_none());
    choose(&mut ui, "grid", control('o'));
    let keymap = taken(&mut ui, |ui| ui.click_key("clash-take").messages).expect("it's taken");
    assert_eq!(keymap.to_string(), "grid = ctrl+o\nopen = none\n");

    let keymap = taken(&mut ui, |ui| ui.click_key("reset-grid").messages).expect("it's put back");
    assert_eq!(keymap.to_string(), "open = none\n");
    let keymap = choose(&mut ui, "open", control('o')).expect("it's free again");
    assert!(keymap.is_empty(), "what it always was isn't a change");
}

#[test]
fn choosing_a_shortcut_can_be_left_or_take_it_away() {
    let mut ui = ui(component(settings, Keymap::default()));
    assert_eq!(choose(&mut ui, "open", Shortcut::new(Key::Escape)), None);
    assert!(!ui.takes_shortcuts(), "Escape leaves it as it was");
    let keymap = choose(&mut ui, "open", Shortcut::new(Key::Backspace)).expect("it's taken away");
    assert_eq!(keymap.to_string(), "open = none\n");
    ui.click_key("shortcut-save");
    ui.focus_key("shortcut-open");
    ui.handle(Event::Modifiers(Modifiers::NONE));
    ui.focus_key("shortcut-save");
    assert!(!ui.takes_shortcuts(), "looking elsewhere stops it");
}

#[test]
fn a_slider_s_handle_is_drawn_over_both_its_bars() {
    for fraction in [0.0, 0.4, 1.0] {
        let holder = column().width(200).child(slider(&Theme::DARK, fraction, Callback::Nothing));
        let mut ui = ui(column().child(holder));
        let nodes = &ui.layout().nodes;
        let round = nodes.iter().position(|node| node.rect.width == 14.0 && node.rect.height == 14.0);
        let handle = round.expect("there's a handle");
        let bars: Vec<usize> = (0..nodes.len())
            .filter(|index| nodes[*index].paint.background.is_some() && nodes[*index].rect.height == 6.0)
            .collect();
        assert!(bars.len() == 2 && bars.iter().all(|bar| *bar < handle), "{fraction}: later is over");
        let (left, right) = (nodes[bars[0]].rect, nodes[bars[1]].rect);
        assert!((left.right() - right.x).abs() < 0.01, "the bars meet under it");
        let handle = nodes[handle].rect;
        assert!(handle.x <= left.right() + 0.01 && handle.right() >= right.x - 0.01, "{fraction}: over the join");
        assert!(handle.x >= 5.9 && handle.right() <= 194.1, "{fraction}: it stays inside");
    }
}

#[test]
fn a_dialog_taller_than_the_window_scrolls() {
    let theme = Theme::DARK;
    let page = |buttons: i32| {
        let body = (0..buttons)
            .map(|line| button(&theme, format!("{line}"), Tone::Plain).key(format!("b{line}")).on_press(line));
        column().child(dialog(&theme, "Sure?", body.collect::<Vec<_>>(), 99))
    };
    let mut ui = Ui::new(Size::new(800.0, 400.0), page(2));
    let small = ui.rect("dialog");
    assert_eq!(small.center(), Point::new(400.0, 200.0));
    assert_eq!(ui.click(Point::new(10.0, 10.0)).messages, [99], "pressing beside it closes it");
    ui.set_root(page(20));
    assert_eq!(ui.rect("dialog").y, 12.0);
    ui.focus_key("b19");
    let last = ui.rect("b19");
    assert!(last.y > 0.0 && last.y + last.height <= 400.0, "{last:?}");
    assert_eq!(ui.click_key("b19").messages, [19]);
}
