use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use guipui::component::{Cx, Emitter, component};
use guipui::element::{Element, column, list, text};
use guipui::geometry::Size;
use guipui::ui::Ui;

type Msg = ();

fn ui(root: Element<Msg>) -> Ui<Msg> {
    Ui::new(Size::new(400.0, 300.0), root)
}

#[derive(Clone, PartialEq)]
struct Theme(&'static str);

static LABEL_RENDERS: AtomicUsize = AtomicUsize::new(0);

fn label(cx: &mut Cx, _props: &()) -> Element<Msg> {
    let theme = cx.context::<Theme>().map_or("none", |theme| theme.0);
    text(format!("theme={theme}"))
}

fn counted_label(cx: &mut Cx, _props: &()) -> Element<Msg> {
    LABEL_RENDERS.fetch_add(1, Ordering::Relaxed);
    label(cx, &())
}

fn panel(_cx: &mut Cx, _props: &()) -> Element<Msg> {
    column().child(component(counted_label, ()))
}

#[test]
fn context_reaches_components_through_others_that_dont_render_again() {
    let root = |theme: &'static str| column().provide(Theme(theme)).child(component(panel, ()));
    let mut ui = ui(root("plum"));
    assert_eq!(ui.visible_texts(), ["theme=plum"]);
    let before = LABEL_RENDERS.load(Ordering::Relaxed);
    ui.set_root(root("plum"));
    assert_eq!(ui.visible_texts(), ["theme=plum"]);
    assert_eq!(LABEL_RENDERS.load(Ordering::Relaxed), before, "an equal context renders nothing again");
    ui.set_root(root("mauve"));
    assert_eq!(ui.visible_texts(), ["theme=mauve"]);
}

#[test]
fn the_nearest_context_wins_and_none_is_none() {
    let root = column()
        .provide(Theme("outer"))
        .child(column().provide(Theme("inner")).child(component(label, ())))
        .child(component(label, ()));
    assert_eq!(ui(root).visible_texts(), ["theme=inner", "theme=outer"]);
    assert_eq!(ui(column().child(component(label, ()))).visible_texts(), ["theme=none"]);
}

#[test]
fn context_reaches_the_rows_of_a_list() {
    let root = column().size(400, 300).provide(Theme("plum")).child(list(100, 30, |_| component(label, ())).expand(1));
    assert_eq!(ui(root).visible_texts()[0], "theme=plum");
}

fn toast(cx: &mut Cx, seconds: &u32) -> Element<Msg> {
    let showing = cx.state("showing", || true);
    let hide = showing.set(false);
    let seconds = *seconds;
    cx.effect("hide", seconds, move |effects| effects.after(seconds, hide));
    text(if *showing.get() { "saved" } else { "gone" })
}

#[test]
fn an_effect_can_change_state_after_a_while() {
    let mut ui = ui(column().child(component(toast, 2)));
    assert_eq!(ui.visible_texts(), ["saved"]);
    assert!(!ui.animating(), "waiting draws nothing");
    assert!(ui.next_timer().is_some_and(|due| (due - 2.0).abs() < 0.01));
    ui.run(1.5);
    assert_eq!(ui.visible_texts(), ["saved"]);
    ui.run(0.6);
    assert_eq!(ui.visible_texts(), ["gone"]);
    assert!(!ui.animating());
}

#[test]
fn a_timer_dies_with_its_component() {
    let mut ui = ui(column().child(component(toast, 2)));
    ui.layout();
    ui.set_root(column());
    ui.run(3.0);
    assert!(!ui.animating());
}

#[derive(Clone, PartialEq)]
struct Watch {
    topic: &'static str,
    log: Emitter<String>,
}

fn watcher(cx: &mut Cx, props: &Watch) -> Element<Msg> {
    let Watch { topic, log } = props.clone();
    cx.effect("subscribe", topic, move |effects| {
        log.send(format!("subscribe {topic}"));
        effects.cleanup(move || log.send(format!("unsubscribe {topic}")));
    });
    text(topic)
}

#[test]
fn effects_run_when_their_deps_change_and_clean_up_after_themselves() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let log = Emitter::new(move |line: String| sink.lock().unwrap().push(line));
    let root = |topic: &'static str| column().child(component(watcher, Watch { topic, log: log.clone() }));
    let mut ui = ui(root("chat"));
    ui.layout();
    ui.set_root(root("chat"));
    ui.layout();
    ui.set_root(root("trades"));
    ui.layout();
    ui.set_root(column());
    ui.layout();
    assert_eq!(*seen.lock().unwrap(), ["subscribe chat", "unsubscribe chat", "subscribe trades", "unsubscribe trades"]);
}

static SORTS: AtomicUsize = AtomicUsize::new(0);

#[expect(clippy::ptr_arg, reason = "a component is given its props as they are")]
fn sorted(cx: &mut Cx, numbers: &Vec<u32>) -> Element<Msg> {
    let bump = cx.state("bump", || 0u32);
    let ordered = cx.memo("ordered", numbers.clone(), || {
        SORTS.fetch_add(1, Ordering::Relaxed);
        let mut ordered = numbers.clone();
        ordered.sort();
        ordered
    });
    column().key("sorted").size(100, 40).on_press(bump.update(|bump| *bump += 1)).child(text(format!("{ordered:?}")))
}

#[test]
fn memos_are_worked_out_again_only_when_their_deps_change() {
    let mut ui = ui(column().child(component(sorted, vec![3, 1, 2])));
    assert_eq!(ui.visible_texts(), ["[1, 2, 3]"]);
    ui.click_key("sorted");
    ui.layout();
    assert_eq!(SORTS.load(Ordering::Relaxed), 1);
    ui.set_root(column().child(component(sorted, vec![9, 8])));
    assert_eq!(ui.visible_texts(), ["[8, 9]"]);
    assert_eq!(SORTS.load(Ordering::Relaxed), 2);
}

fn loader(cx: &mut Cx, out: &Emitter<guipui::component::Update>) -> Element<Msg> {
    let loaded = cx.state("loaded", || None::<String>);
    out.send(loaded.set(Some("creatures".to_owned())));
    text(loaded.get().clone().unwrap_or_else(|| "loading".to_owned()))
}

#[test]
fn state_can_be_changed_from_another_thread() {
    let setter = Arc::new(Mutex::new(None));
    let slot = setter.clone();
    let out = Emitter::new(move |update| *slot.lock().unwrap() = Some(update));
    let mut ui = ui(column().child(component(loader, out)));
    let woken = Arc::new(AtomicUsize::new(0));
    let wakes = woken.clone();
    ui.set_waker(move || {
        wakes.fetch_add(1, Ordering::Relaxed);
    });
    assert_eq!(ui.visible_texts(), ["loading"]);
    let proxy = ui.proxy();
    let update = setter.lock().unwrap().take().expect("the component handed its setter out");
    std::thread::spawn(move || proxy.apply(update)).join().unwrap();
    assert_eq!(woken.load(Ordering::Relaxed), 1);
    assert!(ui.needs_frame(), "a queued change means there's a frame to draw");
    assert_eq!(ui.visible_texts(), ["creatures"]);
    ui.display_list();
    assert!(!ui.needs_frame());
}

fn shaped(cx: &mut Cx, _: &()) -> Element<()> {
    if cx.screen().width < 500.0 { column().key("narrow") } else { column().key("wide") }
}

#[test]
fn a_component_can_follow_the_size_of_the_window() {
    let mut ui = Ui::new(Size::new(800.0, 600.0), column().child(component(shaped, ())));
    assert!(ui.find("wide").is_some());
    ui.resize(Size::new(400.0, 600.0));
    assert!(ui.find("narrow").is_some() && ui.find("wide").is_none());
}

fn sometimes(cx: &mut Cx, props: &(bool, Emitter<String>)) -> Element<Msg> {
    let (watching, log) = props.clone();
    if watching {
        cx.effect("watch", (), move |effects| {
            log.send("started".to_owned());
            effects.cleanup(move || log.send("stopped".to_owned()));
        });
    }
    text("here")
}

#[test]
fn an_effect_left_out_of_a_render_is_cleaned_up() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    let log = Emitter::new(move |line: String| sink.lock().unwrap().push(line));
    let root = |watching: bool| column().child(component(sometimes, (watching, log.clone())));
    let mut ui = ui(root(true));
    ui.layout();
    ui.set_root(root(false));
    ui.layout();
    assert_eq!(*seen.lock().unwrap(), ["started", "stopped"]);
}

fn greeting(cx: &mut Cx, _: &()) -> Element<Msg> {
    let met = cx.state("met", || false);
    let meets = met.set(true);
    cx.effect("meets", (), move |effects| effects.apply(meets));
    text(if *met.get() { "hello" } else { "..." })
}

#[test]
fn what_a_row_sets_off_as_it_is_made_shows_at_once() {
    let mut ui = ui(list(1, 20, |_| component(greeting, ())).height(100));
    let shown: Vec<_> = ui.layout().nodes.iter().filter_map(|node| node.text()).map(str::to_owned).collect();
    assert_eq!(shown, ["hello"]);
}
