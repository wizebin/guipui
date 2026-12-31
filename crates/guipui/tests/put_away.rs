use guipui::component::{Cx, component};
use guipui::element::{Element, column, input, row, scroll, stack, text};
use guipui::geometry::{Point, Size};
use guipui::paint::{Pose, Transform};
use guipui::style::{Align, Float};
use guipui::ui::{SCROLL_MEMORY, Ui};

fn counter(cx: &mut Cx, _: &()) -> Element<()> {
    let count = cx.state("count", || 0);
    text(format!("count {}", count.get())).key("count").height(20).on_press(count.update(|count| *count += 1))
}

fn page(away: bool) -> Element<()> {
    let lines = (0..50).map(|line| text(format!("line {line}")).height(20));
    let page = column()
        .key("page")
        .expand(1)
        .child(component(counter, ()))
        .child(input("").key("field").autofocus().height(20))
        .child(scroll().key("lines").expand(1).children(lines))
        .child(text("floats").float(Float::below()))
        .child(row().size(10, 10).motion(|_| Pose { transform: Transform::default(), settled: false }));
    column().size(200, 200).child(page.put_away(away)).child(text("other").key("other").height(20).on_press(()))
}

#[test]
fn what_s_put_away_isn_t_there_and_comes_back_as_it_was() {
    let mut ui = Ui::new(Size::new(200.0, 200.0), page(false));
    ui.click_key("count");
    let middle = ui.rect("lines").center();
    ui.scroll_by(middle, 100.0);
    ui.run(0.5);
    let (before, scrolled) = (ui.visible_texts(), ui.scroll_offset("lines"));
    assert!(scrolled > 50.0 && before.contains(&"floats".to_owned()), "{scrolled} {before:?}");
    assert!(ui.needs_frame(), "something in it never rests");

    ui.focus_key("other");
    ui.set_root(page(true));
    ui.run(0.5);
    ui.display_list();
    assert_eq!((ui.visible_texts(), ui.rect("other").y), (vec!["other".to_owned()], 0.0));
    assert!(ui.find("field").is_none() && !ui.needs_frame());
    ui.idle(SCROLL_MEMORY as f32 + 60.0);
    ui.run(0.1);

    ui.set_root(page(false));
    assert_eq!((ui.visible_texts(), ui.scroll_offset("lines")), (before, scrolled));
    assert_eq!(ui.focused_key().as_deref(), Some("field"), "as though it had just appeared");
}

#[test]
fn nothing_makes_room_for_what_s_put_away() {
    let part = |away: bool| text("part").size(30, 30).put_away(away);
    let all = |around: Element<()>| around.key("around").gap(5).children([part(false), part(true), part(false)]);
    for (around, size) in
        [(row(), Size::new(65.0, 30.0)), (column(), Size::new(30.0, 65.0)), (stack(), Size::new(30.0, 30.0))]
    {
        let mut ui = Ui::new(Size::new(200.0, 200.0), stack().align(Align::Start).child(all(around)));
        let rect = ui.rect("around");
        assert_eq!(Size::new(rect.width, rect.height), size);
    }
    let apart = [part(true).absolute(), part(true).float(Float::at(Point::ZERO))];
    let mut ui: Ui<()> = Ui::new(Size::new(200.0, 200.0), column().children(apart));
    assert!(ui.visible_texts().is_empty());
}
