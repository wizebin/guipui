use std::sync::Arc;

use guipui::access::{AccessAction, AccessNode, Refusal, Role};
use guipui::command::Command;
use guipui::component::{Callback, Cx, component};
use guipui::element::{Element, column};
use guipui::event::Direction;
use guipui::geometry::Size;
use guipui::ui::Ui;
use guipui_widgets::controls::{slider, tabs};
use guipui_widgets::dialog::dialog;
use guipui_widgets::palette::{PaletteProps, palette};
use guipui_widgets::select::{SelectProps, select};
use guipui_widgets::theme::Theme;
use guipui_widgets::tree::{Branch, TreeProps, tree};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Volume(i32),
    Tab(usize),
    Run(Arc<str>),
    Close,
    Saved,
}

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(800.0, 600.0), column().size(800, 600).child(root))
}

fn act(ui: &mut Ui<Msg>, node: &AccessNode, action: AccessAction) -> Result<Vec<Msg>, Refusal> {
    ui.perform(node.id, &action).map(|response| response.messages)
}

#[test]
fn a_slider_is_read_as_a_percentage_and_set_or_stepped() {
    let volume = Callback::new(|value: f32| Msg::Volume((value * 100.0).round() as i32));
    let mut ui = ui(slider(&Theme::DARK, 0.4, volume).label("Volume"));
    let volume = ui.by_role(Role::Slider, "Volume");
    assert_eq!(volume.value_text.as_deref(), Some("40%"));
    assert_eq!(act(&mut ui, &volume, AccessAction::SetValue(0.75)), Ok(vec![Msg::Volume(75)]));
    assert_eq!(act(&mut ui, &volume, AccessAction::Increment), Ok(vec![Msg::Volume(45)]));
    assert_eq!(act(&mut ui, &volume, AccessAction::SetValue(2.0)), Err(Refusal::BadValue));
}

#[test]
fn a_tab_says_which_of_them_it_is() {
    let mut ui = ui(tabs(&Theme::DARK, &["General", "Sound"], 1, Callback::new(Msg::Tab)));
    let sound = ui.by_role(Role::Tab, "Sound");
    assert_eq!((sound.position, sound.selected), (Some((2, 2)), Some(true)));
    assert_eq!(act(&mut ui, &sound, AccessAction::Activate), Ok(vec![Msg::Tab(1)]));
}

#[test]
fn a_tree_says_how_deep_a_line_is_and_folds() {
    let branches =
        vec![Branch::holding("Fruit", vec![Branch::leaf("Apple"), Branch::leaf("Pear")]), Branch::leaf("Nut")];
    let props = TreeProps {
        name: "food",
        branches: Arc::new(branches),
        opened: vec![],
        on_pick: Callback::new(|_| Msg::Saved),
    };
    let mut ui = ui(tree(props).label("Food"));
    assert_eq!(ui.by_role(Role::Tree, "Food").role, Role::Tree);
    let fruit = ui.by_role(Role::TreeItem, "Fruit");
    assert_eq!((fruit.level, fruit.position, fruit.expanded), (Some(1), Some((1, 2)), Some(false)));
    act(&mut ui, &fruit, AccessAction::Expand).unwrap();
    let pear = ui.by_role(Role::TreeItem, "Pear");
    assert_eq!((pear.level, pear.position), (Some(2), Some((2, 2))));
    act(&mut ui, &fruit, AccessAction::Collapse).unwrap();
    assert!(!ui.access_tree().iter().any(|node| node.name == "Pear"));
}

#[test]
fn a_select_takes_the_name_it_is_given_and_says_what_is_picked() {
    let props = SelectProps {
        name: "species",
        options: vec!["Embo".into(), "Pebblin".into()],
        selected: Some(1),
        placeholder: "Pick one".into(),
        width: 200.0,
        on_select: Callback::new(Msg::Tab),
    };
    let mut ui = ui(select(props).label("Creature"));
    let creature = ui.by_role(Role::ComboBox, "Creature");
    assert_eq!((creature.value_text.as_deref(), creature.expanded), (Some("Pebblin"), Some(false)));
    act(&mut ui, &creature, AccessAction::Expand).unwrap();
    assert_eq!(ui.by_role(Role::MenuItem, "Pebblin").selected, Some(true));
    let embo = ui.by_role(Role::MenuItem, "Embo");
    assert_eq!(act(&mut ui, &embo, AccessAction::Activate), Ok(vec![Msg::Tab(0)]));
}

#[test]
fn a_dialog_can_be_dismissed_and_has_a_heading() {
    let mut ui = ui(dialog(&Theme::DARK, "Sure?", vec![], Msg::Close));
    let sheet = ui.by_role(Role::Dialog, "Sure?");
    assert!(sheet.modal && sheet.dismissable);
    assert_eq!(ui.by_role(Role::Heading, "Sure?").level, Some(1));
    assert_eq!(act(&mut ui, &sheet, AccessAction::Dismiss), Ok(vec![Msg::Close]));
}

fn commanded(_cx: &mut Cx, open: &bool) -> Element<Msg> {
    let commands = column()
        .command(Command::simple("save", "Writes it to disk", Msg::Saved))
        .command(Command::simple("save_as", "Writes it elsewhere", Msg::Saved).only_if(false, "nothing is open"))
        .command(Command::simple("close", "Closes it", Msg::Close));
    if *open { commands.key("open") } else { commands }
}

#[test]
fn a_palette_finds_a_command_and_says_why_one_cannot_be_used() {
    let mut behind = ui(component(commanded, false));
    let props = PaletteProps {
        commands: behind.commands(),
        on_pick: Callback::new(Msg::Run),
        on_close: Callback::new(|()| Msg::Close),
    };
    let mut ui = ui(palette(props));
    assert_eq!(ui.focused_key().as_deref(), Some("palette-search"));
    ui.type_text("sav");
    let save = ui.by_role(Role::Choice, "Save");
    assert_eq!((save.position, save.selected), (Some((1, 2)), Some(true)));
    let other = ui.by_role(Role::Choice, "Save as");
    assert_eq!(other.description.as_deref(), Some("nothing is open"));
    assert_eq!(act(&mut ui, &other, AccessAction::Activate), Err(Refusal::Disabled));
    assert_eq!(ui.press(guipui::event::Key::Enter).messages, [Msg::Run("save".into())]);
    ui.nav(Direction::Down);
    assert!(ui.press(guipui::event::Key::Enter).messages.is_empty());
}
