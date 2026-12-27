use guipui::component::{Cx, component};
use guipui::element::{Element, MotionInput, column, text};
use guipui::geometry::{Point, Size};
use guipui::paint::{Pose, Transform};
use guipui::platform::Preferences;
use guipui::ui::Ui;

const ROOM: Size = Size { width: 200.0, height: 100.0 };

fn told(cx: &mut Cx, _: &()) -> Element<()> {
    let Preferences { dark, less_motion, more_contrast, .. } = cx.preferences();
    text(format!("{dark:?} {less_motion} {more_contrast}"))
}

#[test]
fn components_hear_what_the_system_is_set_to() {
    let mut ui = Ui::new(ROOM, column().child(component(told, ())));
    let says = |ui: &mut Ui<()>| {
        let nodes = &ui.layout().nodes;
        nodes.iter().find_map(|node| node.text().map(str::to_owned)).unwrap()
    };
    assert_eq!(says(&mut ui), "None false false");
    ui.set_preferences(Preferences { dark: Some(false), less_motion: true, ..Preferences::default() });
    assert_eq!(says(&mut ui), "Some(false) true false");
    ui.resize(Size::new(300.0, 100.0));
    assert_eq!(says(&mut ui), "Some(false) true false");
}

#[test]
fn with_less_motion_an_entrance_is_over_as_it_begins() {
    let arriving = |input: &MotionInput| {
        let left = 1.0 - input.age.min(1.0);
        let translate = Point::new(left * 100.0, 0.0);
        Pose { transform: Transform { translate, ..Transform::default() }, settled: left == 0.0 }
    };
    let root = || column().child(column().size(20, 20).on_press(()).motion(arriving));
    let mut usual = Ui::new(ROOM, root());
    let mut less = Ui::new(ROOM, root());
    less.set_preferences(Preferences { less_motion: true, ..Preferences::default() });
    let rest = Point::new(10.0, 10.0);
    assert!(usual.animating() && !usual.claims(rest));
    assert!(!less.animating() && less.claims(rest));
}
