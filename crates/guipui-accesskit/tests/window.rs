use accesskit::{
    Action, ActionData, ActionRequest, NodeId, Role, TextPosition, TextSelection, Toggled, TreeId, TreeUpdate,
};
use accesskit_consumer::Tree;
use guipui::access::{AccessAction, Live, Role as Said};
use guipui::element::{Element, column, input, list, row, text};
use guipui::geometry::Size;
use guipui::style::Float;
use guipui::ui::Ui;
use guipui_accesskit::window::bridge::Bridge;

const WINDOW: u64 = 1;

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Pressed,
    Turned,
    Typed(String),
    Set(i32),
}

struct Reader {
    ui: Ui<Msg>,
    bridge: Bridge,
    tree: Tree,
}

struct Quiet;

impl accesskit_consumer::TreeChangeHandler for Quiet {
    fn node_added(&mut self, _node: &accesskit_consumer::NodeRef) {}
    fn node_updated(&mut self, _old: &accesskit_consumer::NodeRef, _new: &accesskit_consumer::NodeRef) {}
    fn focus_moved(&mut self, _old: Option<&accesskit_consumer::NodeRef>, _new: Option<&accesskit_consumer::NodeRef>) {}
    fn node_removed(&mut self, _node: &accesskit_consumer::NodeRef) {}
}

impl Reader {
    fn new(root: Element<Msg>) -> Reader {
        let mut ui = Ui::new(Size::new(400.0, 300.0), root);
        let mut bridge = Bridge::new(WINDOW);
        let whole = bridge.update(&mut ui, "Drawing", 2.0);
        Reader { ui, bridge, tree: Tree::new(whole, true) }
    }

    fn update(&mut self) -> TreeUpdate {
        let update = self.bridge.update(&mut self.ui, "Drawing", 2.0);
        self.tree.update_and_process_changes(update.clone(), &mut Quiet);
        update
    }

    fn seen(&self, label: &str) -> accesskit_consumer::NodeRef<'_> {
        fn within<'a>(node: accesskit_consumer::NodeRef<'a>, label: &str) -> Option<accesskit_consumer::NodeRef<'a>> {
            if node.label().as_deref() == Some(label) || node.value().as_deref() == Some(label) {
                return Some(node);
            }
            node.children().find_map(|child| within(child, label))
        }
        within(self.tree.state().root(), label).unwrap_or_else(|| panic!("nothing called {label}"))
    }

    fn id(&self, label: &str) -> NodeId {
        self.tree.state().locate_node(self.seen(label).id()).expect("it's in the tree").0
    }

    fn ask(&mut self, target_node: NodeId, action: Action, data: Option<ActionData>) -> Vec<Msg> {
        let request = ActionRequest { action, target_tree: TreeId::ROOT, target_node, data };
        let (id, action) = self.bridge.requested(&request).expect("the request means something");
        self.ui.perform(id, &action).expect("it can be done").messages
    }
}

fn form(name: &str, volume: f32) -> Element<Msg> {
    column()
        .child(text("Settings"))
        .child(row().key("save").size(80, 30).on_press(Msg::Pressed).child(text("Save")).description("Keeps it"))
        .child(row().size(80, 30).on_press(Msg::Pressed).label("Wild").checked(true))
        .child(input(name).key("name").label("Name").size(200, 20).on_change(|text: &str| Msg::Typed(text.to_owned())))
        .child(
            column()
                .label("Volume")
                .size(100, 20)
                .value(volume)
                .value_text(format!("{volume} percent"))
                .range(0, 100, 10)
                .focusable(true)
                .on_set_value(|value| Msg::Set(value as i32)),
        )
        .child(column().label("Wheel").size(50, 50).action("rotate", "Turns it", Msg::Turned))
}

#[test]
fn a_screen_reader_is_given_names_states_and_values() {
    let reader = Reader::new(form("Ada", 40.0));
    assert_eq!(reader.tree.state().root().label().as_deref(), Some("Drawing"));
    let save = reader.seen("Save");
    assert_eq!((save.role(), save.description().as_deref()), (Role::Button, Some("Keeps it")));
    assert_eq!(save.bounding_box().map(|area| area.width()), Some(160.0));
    assert_eq!(reader.seen("Settings").role(), Role::Label);
    assert_eq!(reader.seen("Wild").toggled(), Some(Toggled::True));
    let volume = reader.seen("Volume");
    assert_eq!((volume.numeric_value(), volume.max_numeric_value()), (Some(40.0), Some(100.0)));
    assert_eq!(volume.value().as_deref(), Some("40 percent"));
    assert_eq!(reader.seen("Name").value().as_deref(), Some("Ada"));
}

#[test]
fn only_what_changed_is_sent_again() {
    let mut reader = Reader::new(form("Ada", 40.0));
    assert!(reader.update().nodes.is_empty());
    reader.ui.set_root(form("Ada", 50.0));
    let update = reader.update();
    assert_eq!(update.nodes.len(), 1);
    assert!(update.tree.is_none());
    assert_eq!(reader.seen("Volume").numeric_value(), Some(50.0));
    reader.ui.focus_key("save");
    let update = reader.update();
    assert_eq!(update.focus, reader.id("Save"));
}

#[test]
fn what_it_asks_for_is_done() {
    let mut reader = Reader::new(form("Ada", 40.0));
    let [save, name, volume] = ["Save", "Name", "Volume"].map(|label| reader.id(label));
    assert_eq!(reader.ask(save, Action::Click, None), [Msg::Pressed]);
    assert_eq!(reader.ask(volume, Action::Increment, None), [Msg::Set(50)]);
    assert_eq!(reader.ask(volume, Action::SetValue, Some(ActionData::NumericValue(70.0))), [Msg::Set(70)]);
    let words = Some(ActionData::Value("Grace".into()));
    assert_eq!(reader.ask(name, Action::SetValue, words), [Msg::Typed("Grace".to_owned())]);
}

#[test]
fn a_custom_action_can_be_done_and_is_a_button_as_well() {
    let mut reader = Reader::new(form("Ada", 40.0));
    let (wheel, button) = (reader.id("Wheel"), reader.id("Rotate, Wheel"));
    assert_eq!(reader.ask(wheel, Action::CustomAction, Some(ActionData::CustomAction(0))), [Msg::Turned]);
    assert_eq!(reader.seen("Rotate, Wheel").role(), Role::Button);
    assert_eq!(reader.ask(button, Action::Click, None), [Msg::Turned]);
}

#[test]
fn text_is_read_by_the_line_with_its_caret_and_selection() {
    let mut reader = Reader::new(form("hello world", 40.0));
    let name = reader.id("Name");
    let run = reader.seen("Name").children().next().unwrap().id();
    let run = reader.tree.state().locate_node(run).unwrap().0;
    let at = |character_index: usize| TextPosition { node: run, character_index };
    let chosen = TextSelection { anchor: at(0), focus: at(5) };
    assert!(reader.ask(name, Action::SetTextSelection, Some(ActionData::SetTextSelection(chosen))).is_empty());
    reader.update();
    let field = reader.seen("Name");
    let selected = field.text_selection().expect("something is selected");
    assert_eq!(selected.text(), "hello");
    let typed = reader.ask(name, Action::ReplaceSelectedText, Some(ActionData::Value("bye".into())));
    assert_eq!(typed, [Msg::Typed("bye world".to_owned())]);
}

#[test]
fn a_password_is_only_dots() {
    let mut reader = Reader::new(column().child(input("hunter2").password().label("Password").size(200, 20)));
    let whole = format!("{:?}", {
        reader.bridge.forget();
        reader.update()
    });
    assert_eq!(reader.seen("Password").role(), Role::PasswordInput);
    assert!(!whole.contains("hunter"));
}

#[test]
fn nothing_behind_a_dialog_is_there_but_it_still_announces() {
    let screen = |open: bool| {
        let sheet = column().float(Float::screen()).focus_scope().label("Sure?");
        column()
            .child(row().size(80, 30).on_press(Msg::Pressed).label("Save"))
            .child(column().live(Live::Polite).child(text("Saved")))
            .child(open.then_some(sheet))
    };
    let mut reader = Reader::new(screen(false));
    reader.seen("Save");
    reader.ui.set_root(screen(true));
    reader.update();
    let known = format!("{:?}", reader.tree.state().root().children().map(|node| node.label()).collect::<Vec<_>>());
    assert!(known.contains("Sure?") && !known.contains("Save\""));
    assert_eq!(reader.seen("Saved").live(), accesskit::Live::Polite);
}

#[test]
fn a_long_list_says_how_long_it_is() {
    let line = |index: usize| row().height(30).on_press(Msg::Pressed).child(text(format!("Row {index}")));
    let mut reader = Reader::new(column().size(400, 300).child(list(5_000, 30, line).label("Rows").expand(1)));
    assert_eq!(reader.seen("Rows").size_of_set(), Some(5_000));
    assert_eq!(reader.seen("Row 3").position_in_set(), Some(3));
    let rows = reader.id("Rows");
    assert!(reader.ask(rows, Action::ScrollDown, None).is_empty());
    reader.update();
    assert_eq!(reader.seen("Row 12").position_in_set(), Some(12));
    let asked = ActionRequest { action: Action::Focus, target_tree: TreeId::ROOT, target_node: rows, data: None };
    assert_eq!(reader.bridge.requested(&asked).map(|(_, action)| action), Some(AccessAction::Focus));
}

#[test]
fn what_is_called_something_else_is_known_until_it_goes() {
    let clock = |time: &str| -> Element<Msg> {
        column()
            .child(row().key("clock").size(80, 30).on_press(Msg::Pressed).label(time))
            .child(row().key("still").size(80, 30).on_press(Msg::Pressed).label("Still"))
    };
    let mut reader = Reader::new(clock("One"));
    assert_eq!(reader.bridge.renamed().count(), 0);
    reader.ui.set_root(clock("Two"));
    reader.update();
    assert_eq!(reader.bridge.renamed().collect::<Vec<_>>(), ["Two"]);
    reader.update();
    assert_eq!(reader.bridge.renamed().collect::<Vec<_>>(), ["Two"], "it may change again");
    reader.ui.set_root(column());
    reader.update();
    assert_eq!(reader.bridge.renamed().count(), 0);
}

#[test]
fn a_number_that_is_typed_is_read_as_both_and_says_only_the_ends_it_has() {
    let field = input("12").label("Width").on_change(|text: &str| Msg::Typed(text.to_owned()));
    let field =
        field.role(Said::SpinButton).value(12.0).range(1, f32::INFINITY, 1).on_set_value(|to| Msg::Set(to as i32));
    let reader = Reader::new(column().child(field));
    let width = reader.seen("Width");
    assert_eq!((width.role(), width.numeric_value()), (Role::SpinButton, Some(12.0)));
    assert_eq!((width.min_numeric_value(), width.max_numeric_value()), (Some(1.0), None));
    assert_eq!(width.document_range().text(), "12");
}
