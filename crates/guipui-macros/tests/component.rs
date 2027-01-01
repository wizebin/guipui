mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use guipui::component::Cx;
use guipui::element::{Element, column, row, text};
use guipui_macros::{component, rsx};

use support::{assert_same, ui};

#[derive(Clone, Debug, PartialEq)]
enum Msg {
    Close,
}

#[component]
fn title_bar(title: String, #[prop(default = 3)] count: usize) -> Element<Msg> {
    rsx! {
        <row key="bar">
            <text>{title}" x"{count}</text>
            <text key="close" on_press={Msg::Close}>"Close"</text>
        </row>
    }
}

#[test]
fn props_take_attributes_and_defaults() {
    let from_macro: Element<Msg> = rsx! {
        <column>
            <column key="first"><title_bar title="Bag" /></column>
            <column key="second"><TitleBar title="Box" count=5 /></column>
        </column>
    };
    let bar = |label: &str| row().key("bar").child(text(label)).child(text("Close").key("close").on_press(Msg::Close));
    let expected =
        column().child(column().key("first").child(bar("Bag x3"))).child(column().key("second").child(bar("Box x5")));
    assert_same(from_macro, expected);
    let defaults = TitleBarProps::default();
    assert_eq!((defaults.title.as_str(), defaults.count), ("", 3));
}

#[test]
fn components_send_messages() {
    let mut ui = ui(rsx! { <title_bar title="Bag" /> });
    assert_eq!(ui.click_key("close").messages, vec![Msg::Close]);
}

#[component]
fn folding(cx: &mut Cx, heading: &'static str, children: Vec<Element<Msg>>) -> Element<Msg> {
    let open = cx.state("open", || true);
    rsx! {
        <column>
            <text key="toggle" on_press={open.toggle()}>{heading}</text>
            {open.get().then_some(children).unwrap_or_default()}
        </column>
    }
}

#[test]
fn local_state_rerenders_the_component() {
    let mut ui = ui(rsx! {
        <folding heading="Party">
            <text>"Fern"</text>
            {Some(text("Moss"))}
        </folding>
    });
    assert_eq!(ui.visible_texts(), vec!["Party", "Fern", "Moss"]);
    let response = ui.click_key("toggle");
    assert!(response.messages.is_empty());
    assert_eq!(ui.visible_texts(), vec!["Party"]);
    ui.click_key("toggle");
    assert_eq!(ui.visible_texts(), vec!["Party", "Fern", "Moss"]);
}

#[test]
fn children_always_rerender() {
    let first = FoldingProps { heading: "A", children: Vec::new() };
    assert!(first != first.clone(), "children can't be compared");
}

static COUNTER_RENDERS: AtomicUsize = AtomicUsize::new(0);

#[component]
fn counter(cx: &mut Cx, label: String, #[prop(skip_eq)] _note: Arc<str>) -> Element<Msg> {
    COUNTER_RENDERS.fetch_add(1, Ordering::Relaxed);
    let count = cx.state("count", || 0_u32);
    rsx! { <text key="count" on_press={count.update(|count| *count += 1)}>{label}" "{count.get()}</text> }
}

#[component]
fn badge(label: String, #[prop(default = 1)] level: u8) -> Element<Msg> {
    rsx! { <text>{label}{level}</text> }
}

static BADGE_RENDERS: AtomicUsize = AtomicUsize::new(0);

#[component]
fn counted_badge(label: String) -> Element<Msg> {
    BADGE_RENDERS.fetch_add(1, Ordering::Relaxed);
    rsx! { <row><badge label={label} /></row> }
}

#[test]
fn equal_props_skip_rendering() {
    let mut ui = ui(rsx! { <counted_badge label="Hi" /> });
    ui.layout();
    ui.set_root(rsx! { <counted_badge label="Hi" /> });
    ui.layout();
    assert_eq!(BADGE_RENDERS.load(Ordering::Relaxed), 1);
    ui.set_root(rsx! { <counted_badge label="Bye" /> });
    assert_eq!(ui.visible_texts(), vec!["Bye1"]);
    assert_eq!(BADGE_RENDERS.load(Ordering::Relaxed), 2);
}

#[test]
fn skipped_props_always_rerender_and_state_survives() {
    let note: Arc<str> = Arc::from("note");
    let mut ui = ui(rsx! { <counter label="Taps" _note={note.clone()} /> });
    ui.click_key("count");
    ui.click_key("count");
    assert_eq!(ui.visible_texts(), vec!["Taps 2"]);
    let before = COUNTER_RENDERS.load(Ordering::Relaxed);
    ui.set_root(rsx! { <counter label="Taps" _note={note} /> });
    assert_eq!(ui.visible_texts(), vec!["Taps 2"]);
    assert_eq!(COUNTER_RENDERS.load(Ordering::Relaxed), before + 1);
}

#[component]
fn tally(cx: &mut Cx, label: String) -> Element<Msg> {
    let count = cx.state("count", || 0_u32);
    rsx! { <text key="add" on_press={count.update(|count| *count += 1)}>{label}" "{count.get()}</text> }
}

#[test]
fn a_key_belongs_to_the_component_and_keeps_its_state_as_it_moves() {
    let both = |labels: [&'static str; 2]| {
        let lines = labels.map(|label| rsx! { <tally key={label} label={label} /> });
        rsx! { <column>{lines}</column> }
    };
    let mut ui = ui(both(["First", "Second"]));
    ui.click_key("add");
    assert_eq!(ui.visible_texts(), vec!["First 1", "Second 0"]);
    ui.set_root(both(["Second", "First"]));
    assert_eq!(ui.visible_texts(), vec!["Second 0", "First 1"]);
}

mod widgets {
    use guipui::element::Element;
    use guipui_macros::{component, rsx};

    #[component]
    pub fn chip<M: Clone + PartialEq + Send + Sync + 'static>(label: String, message: Option<M>) -> Element<M> {
        let pressable = rsx! { <text key="chip">{label}</text> };
        match message {
            Some(message) => pressable.on_press(message),
            None => pressable,
        }
    }

    #[component]
    pub fn blank<M: Send + Sync + 'static>() -> Element<M> {
        rsx! { <column /> }
    }
}

#[test]
fn generic_components_by_path() {
    let mut ui = ui::<Msg>(rsx! {
        <column>
            <widgets::chip label="Close" message={Some(Msg::Close)} />
            <widgets::blank />
        </column>
    });
    assert_eq!(ui.click_key("chip").messages, vec![Msg::Close]);
}
