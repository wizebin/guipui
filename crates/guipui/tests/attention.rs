use guipui::component::{Cx, component};
use guipui::element::{Element, column, input, text};
use guipui::event::{Event, Key, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::paint::display::DrawCommand;
use guipui::paint::{Color, Paint};
use guipui::profile::{self, Phase};
use guipui::ui::{Options, Ui};

const LIT: Color = Color::WHITE;

fn page() -> Element<()> {
    let lit = |paint: Paint| Paint { background: Some(LIT), ..paint };
    column()
        .child(column().key("button").width(100).height(40).focused(lit).on_press(()))
        .child(input("words").key("field").width(100).height(40).focused(lit))
        .child(column().key("blank").width(100).height(40))
}

fn ui() -> Ui<()> {
    Ui::new(Size::new(200.0, 200.0), page())
}

fn lit(ui: &mut Ui<()>) -> bool {
    ui.display_list().iter().any(|command| matches!(command, DrawCommand::Rect { fill, .. } if *fill == LIT))
}

fn tap(ui: &mut Ui<()>, key: &str) {
    let (pointer, position) = (PointerId(4), ui.rect(key).center());
    ui.handle(Event::PointerDown { pointer, position, kind: PointerKind::Touch });
    ui.handle(Event::PointerUp { pointer, position });
}

#[test]
fn what_was_pressed_only_looks_focused_once_keys_are_used() {
    let mut ui = ui();
    ui.click_key("button");
    assert_eq!((ui.focused_key().as_deref(), lit(&mut ui)), (Some("button"), false));
    ui.handle(Event::Key(Key::Down));
    assert!(lit(&mut ui));
    ui.click_key("field");
    assert!(lit(&mut ui), "a field always shows it");
    ui.click_key("button");
    ui.set_options(Options { always_show_focus: true, ..Options::default() });
    assert!(lit(&mut ui));
}

#[test]
fn pressing_nothing_gives_up_the_focus() {
    let mut ui = ui();
    for place in ["blank", "outside"] {
        for touch in [false, true] {
            ui.focus_key("field");
            match (place, touch) {
                ("blank", true) => tap(&mut ui, "blank"),
                ("blank", false) => drop(ui.click(Point::new(20.0, 100.0))),
                _ => drop(ui.click(Point::new(190.0, 190.0))),
            }
            assert_eq!(ui.focused(), None, "{place} {touch}");
        }
    }
    tap(&mut ui, "field");
    assert_eq!(ui.focused_key().as_deref(), Some("field"));
}

#[test]
fn the_caret_blinks_until_it_rests_and_shows_while_typing() {
    let mut ui = ui();
    assert_eq!(ui.blink(1.0), None, "there's no caret");
    ui.focus_key("field");
    let count = |ui: &mut Ui<()>| {
        let thin = |command: &&DrawCommand| matches!(command, DrawCommand::Rect { rect, .. } if rect.width == 1.5);
        ui.display_list().iter().filter(thin).count()
    };
    assert_eq!(count(&mut ui), 1);
    ui.blink(0.6);
    assert_eq!(count(&mut ui), 0);
    ui.handle(Event::Text("a".to_owned()));
    assert_eq!(count(&mut ui), 1);
    for _ in 0..8 {
        ui.blink(0.4);
        ui.slide_caret(Some(Point::new(1.0, 0.0)));
        assert_eq!(count(&mut ui), 1, "it's in sight for as long as it's moved");
    }
    ui.blink(0.6);
    assert_eq!(count(&mut ui), 0);
    while ui.blink(0.6).is_some() {}
    assert_eq!((count(&mut ui), ui.blink(0.6)), (1, None));
}

#[derive(PartialEq)]
struct RowProps {
    place: usize,
}

fn row(cx: &mut Cx, props: &RowProps) -> Element<()> {
    let presses = cx.state("presses", || 0);
    text(format!("{} {}", props.place, presses.get())).key(format!("row-{}", props.place)).on_press(presses.set(1))
}

#[test]
fn a_recording_says_what_was_rendered_and_why() {
    let list = |count: usize| {
        let rows =
            (0..count).map(|place| column().key(format!("at-{place}")).child(component(row, RowProps { place })));
        column().children(rows)
    };
    profile::start();
    let mut ui: Ui<()> = Ui::new(Size::new(200.0, 400.0), list(3));
    ui.display_list();
    profile::end_frame();
    ui.click_key("row-1");
    ui.display_list();
    profile::end_frame();
    let report = profile::report().unwrap();
    profile::stop();
    let rows = &report.tallies(Phase::Render)[0];
    assert_eq!((rows.name.as_str(), rows.times, rows.why), ("Row", 4, [3, 0, 1]));
    let words = report.text();
    assert!(words.contains("Row: 4 (new 3, state 1)"), "{words}");
    let whole: f32 = report.frames[0].spans.iter().map(|span| span.own).sum();
    assert!((whole - report.frames[0].work).abs() < 0.001);
    assert!(profile::report().is_none());
}
