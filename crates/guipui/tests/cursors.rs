use guipui::component::{Cx, component};
use guipui::element::{Element, column, input, text};
use guipui::event::{Event, Key, Modifiers, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::platform::MemoryClipboard;
use guipui::text::commands::{Motion, TextCommand};
use guipui::ui::Ui;

const POEM: &str = "red fish\nblue fish\nredfish red";
const COMMAND: Modifiers =
    Modifiers { meta: cfg!(target_os = "macos"), control: cfg!(not(target_os = "macos")), ..Modifiers::NONE };
const ALT: Modifiers = Modifiers { alt: true, ..Modifiers::NONE };

fn page(cx: &mut Cx, _: &()) -> Element<()> {
    let mut field = |name: &'static str, start: &'static str| {
        let words = cx.state(name, || start.to_owned());
        let write = words.setter();
        input(words.get()).key(name).height(60).on_change(move |text| write.set(text.to_owned()))
    };
    column()
        .child(field("poem", POEM).multiline().cursor_group("verse"))
        .child(field("title", "a red title").cursor_group("verse"))
        .child(field("alone", "red red"))
        .child(field("secret", "red red").password().cursor_group("verse"))
        .child(text("red and red").key("label").selectable())
}

fn ui() -> Ui<()> {
    let mut ui = Ui::new(Size::new(400.0, 400.0), component(page, ()));
    ui.set_platform(MemoryClipboard::default());
    ui
}

fn said(ui: &mut Ui<()>, key: &str) -> String {
    let id = ui.layout().find(key).unwrap().id;
    ui.text_layout(id).unwrap().text
}

fn press(ui: &mut Ui<()>, key: Key, modifiers: Modifiers) {
    ui.set_modifiers(modifiers);
    ui.handle(Event::Key(key));
    ui.set_modifiers(Modifiers::NONE);
}

fn command(ui: &mut Ui<()>, letter: char) {
    press(ui, Key::Character(letter), COMMAND);
}

fn write(ui: &mut Ui<()>, words: &str) {
    words.chars().for_each(|letter| drop(ui.handle(Event::Text(letter.to_string()))));
}

fn start(ui: &mut Ui<()>, key: &str) {
    assert!(ui.focus_key(key));
    ui.run_text_command(TextCommand::Move(Motion::Start));
}

fn point(ui: &mut Ui<()>, key: &str, line: usize, letter: usize, modifiers: Modifiers) {
    let id = ui.layout().find(key).unwrap().id;
    let layout = ui.text_layout(id).unwrap();
    let line = &layout.lines[line];
    let position = Point::new(layout.area.x + line.along(line.part.start + letter), layout.area.y + line.top + 2.0);
    ui.set_modifiers(modifiers);
    (0..6).for_each(|_| drop(ui.tick(0.1)));
    ui.click(position);
    ui.set_modifiers(Modifiers::NONE);
}

#[test]
fn the_next_match_is_added_each_time_and_typing_goes_to_them_all() {
    let mut ui = ui();
    start(&mut ui, "alone");
    command(&mut ui, 'd');
    assert_eq!(ui.selections(), ["red"]);
    command(&mut ui, 'd');
    assert_eq!(ui.selections(), ["red", "red"]);
    command(&mut ui, 'd');
    assert_eq!(ui.selections().len(), 2, "there are no more");
    write(&mut ui, "blue");
    assert_eq!(said(&mut ui, "alone"), "blue blue");
    press(&mut ui, Key::Backspace, Modifiers::NONE);
    assert_eq!(said(&mut ui, "alone"), "blu blu");
    command(&mut ui, 'z');
    command(&mut ui, 'z');
    assert_eq!(
        said(&mut ui, "alone"),
        "b b",
        "the first letter took the place of something, so it's a step of its own"
    );
    command(&mut ui, 'z');
    assert_eq!((said(&mut ui, "alone").as_str(), ui.selections().len()), ("red red", 2));
}

#[test]
fn a_word_only_matches_whole_words_and_a_part_matches_anywhere() {
    let mut ui = ui();
    start(&mut ui, "poem");
    (0..2).for_each(|_| command(&mut ui, 'd'));
    write(&mut ui, "X");
    assert_eq!(said(&mut ui, "poem"), "X fish\nblue fish\nredfish X");
    command(&mut ui, 'z');
    start(&mut ui, "poem");
    let shift = Modifiers { shift: true, ..Modifiers::NONE };
    (0..3).for_each(|_| press(&mut ui, Key::Right, shift));
    (0..2).for_each(|_| command(&mut ui, 'd'));
    write(&mut ui, "X");
    assert_eq!(said(&mut ui, "poem"), "X fish\nblue fish\nXfish X");
}

#[test]
fn matches_go_on_into_linked_fields_and_undo_together() {
    let mut ui = ui();
    start(&mut ui, "poem");
    (0..5).for_each(|_| command(&mut ui, 'd'));
    assert_eq!(ui.selections(), ["red", "red", "red"]);
    write(&mut ui, "green");
    assert_eq!(said(&mut ui, "poem"), "green fish\nblue fish\nredfish green");
    assert_eq!(said(&mut ui, "title"), "a green title");
    assert_eq!((said(&mut ui, "alone").as_str(), said(&mut ui, "secret").chars().count()), ("red red", 7));
    (0..2).for_each(|_| command(&mut ui, 'z'));
    assert_eq!((said(&mut ui, "poem").as_str(), said(&mut ui, "title").as_str()), (POEM, "a red title"));
    press(&mut ui, Key::Character('z'), Modifiers { shift: true, ..COMMAND });
    assert_eq!(said(&mut ui, "title"), "a g title");
    ui.handle(Event::Back);
    assert_eq!(ui.selections().len(), 1);
    write(&mut ui, "!");
    assert_eq!(said(&mut ui, "title"), "a g title", "it's no longer linked");
}

#[test]
fn every_match_is_selected_at_once() {
    let mut ui = ui();
    start(&mut ui, "title");
    press(&mut ui, Key::Right, ALT);
    press(&mut ui, Key::Right, ALT);
    press(&mut ui, Key::Character('l'), Modifiers { shift: true, ..COMMAND });
    assert_eq!(ui.selections(), ["red", "red", "red"]);
    ui.focus_key("alone");
    ui.focus_key("title");
    assert_eq!(ui.selections().len(), 1, "leaving drops the rest");
}

#[test]
fn a_press_with_alt_adds_a_cursor_and_takes_it_away() {
    let mut ui = ui();
    point(&mut ui, "poem", 0, 0, Modifiers::NONE);
    point(&mut ui, "poem", 1, 0, ALT);
    point(&mut ui, "title", 0, 2, ALT);
    write(&mut ui, "-");
    assert_eq!(said(&mut ui, "poem"), "-red fish\n-blue fish\nredfish red");
    assert_eq!(said(&mut ui, "title"), "a -red title");
    assert_eq!(ui.focused_key().as_deref(), Some("poem"));
    point(&mut ui, "title", 0, 3, ALT);
    point(&mut ui, "poem", 1, 1, ALT);
    write(&mut ui, "+");
    assert_eq!(said(&mut ui, "poem"), "-+red fish\n-blue fish\nredfish red");
    assert_eq!(said(&mut ui, "title"), "a -red title");
    point(&mut ui, "alone", 0, 0, ALT);
    assert_eq!(ui.focused_key().as_deref(), Some("alone"), "it isn't linked");
}

#[test]
fn cursors_are_added_above_and_below_and_move_together() {
    let mut ui = ui();
    start(&mut ui, "poem");
    let beside = Modifiers { alt: true, ..COMMAND };
    (0..5).for_each(|_| press(&mut ui, Key::Down, beside));
    assert_eq!(ui.selections().len(), 3);
    press(&mut ui, Key::End, Modifiers::NONE);
    write(&mut ui, ".");
    assert_eq!(said(&mut ui, "poem"), "red fish.\nblue fish.\nredfish red.");
    (0..20).for_each(|_| press(&mut ui, Key::Up, Modifiers::NONE));
    assert_eq!(ui.focused_key().as_deref(), Some("poem"));
    (0..40).for_each(|_| press(&mut ui, Key::Left, Modifiers::NONE));
    assert_eq!(ui.selections().len(), 1, "those that meet become one");
}

#[test]
fn what_is_copied_from_each_is_pasted_to_each() {
    let mut ui = ui();
    start(&mut ui, "poem");
    let beside = Modifiers { alt: true, ..COMMAND };
    (0..2).for_each(|_| press(&mut ui, Key::Down, beside));
    press(&mut ui, Key::Right, Modifiers { shift: true, ..ALT });
    command(&mut ui, 'x');
    assert_eq!(said(&mut ui, "poem"), " fish\n fish\n red");
    press(&mut ui, Key::End, Modifiers::NONE);
    command(&mut ui, 'v');
    assert_eq!(said(&mut ui, "poem"), " fishred\n fishblue\n redredfish");
    ui.focus_key("alone");
    command(&mut ui, 'v');
    assert_eq!(said(&mut ui, "alone"), "red redred blue redfish");
}

#[test]
fn passwords_and_empty_places_leave_the_key_alone() {
    let mut ui = ui();
    start(&mut ui, "secret");
    ui.set_modifiers(COMMAND);
    assert!(!ui.handle(Event::Key(Key::Character('d'))).consumed);
    assert_eq!(ui.selections(), [""]);
}

#[test]
fn text_that_can_only_be_selected_has_several_too() {
    let mut ui = ui();
    let corner = ui.rect("label");
    ui.click(Point::new(corner.x + 1.0, corner.y + 4.0));
    (0..2).for_each(|_| command(&mut ui, 'd'));
    assert_eq!(ui.marked_text().as_deref(), Some("red\nred"));
    ui.handle(Event::Back);
    assert_eq!(ui.marked_text().as_deref(), Some("red"));
}

#[test]
fn a_drag_with_alt_selects_more() {
    let mut ui = ui();
    point(&mut ui, "alone", 0, 0, Modifiers::NONE);
    let id = ui.layout().find("alone").unwrap().id;
    let layout = ui.text_layout(id).unwrap();
    let at = |letter: usize| Point::new(layout.area.x + layout.lines[0].along(letter), layout.area.y + 2.0);
    ui.set_modifiers(ALT);
    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    ui.tick(0.6);
    ui.handle(Event::PointerDown { pointer, position: at(4), kind });
    ui.handle(Event::PointerMove { pointer, position: at(6), kind });
    ui.handle(Event::PointerUp { pointer, position: at(6) });
    assert_eq!(ui.selections(), ["", "re"]);
}

#[test]
fn what_a_host_types_in_its_own_field_is_typed_at_every_cursor() {
    let mut ui = ui();
    start(&mut ui, "alone");
    (0..2).for_each(|_| command(&mut ui, 'd'));
    assert!(ui.typing().unwrap().several);
    let typing = ui.typing().unwrap();
    assert_eq!((typing.anchor, typing.caret), (4, 7));
    ui.type_over(4, 7, "tea", 7, 7);
    assert_eq!(said(&mut ui, "alone"), "tea tea");
    ui.type_over(5, 7, "he", 7, 7);
    assert_eq!(said(&mut ui, "alone"), "the the");
    ui.type_over(6, 7, "", 6, 6);
    assert_eq!(said(&mut ui, "alone"), "th th");
}

#[test]
fn a_dot_parts_words_but_not_numbers() {
    for (words, wanted) in [("db.garden.test", ["db", "garden"]), ("3.14 don't", ["3.14", "don't"])] {
        let mut ui: Ui<()> = Ui::new(Size::new(400.0, 40.0), input(words).key("field"));
        start(&mut ui, "field");
        for (place, word) in wanted.into_iter().enumerate() {
            start(&mut ui, "field");
            (0..=place).for_each(|_| press(&mut ui, Key::Right, ALT));
            command(&mut ui, 'd');
            assert_eq!(ui.selections().last().map(String::as_str), Some(word));
        }
    }
}
