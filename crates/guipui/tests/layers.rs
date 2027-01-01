use guipui::element::{Element, column, row, text};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::display::{DrawCommand, Layered};
use guipui::paint::image::Textures;
use guipui::paint::layers::flattened;
use guipui::paint::{Blend, BlurMaterial, Color, Corners, Transform};
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;

const ROOM: Size = Size { width: 100.0, height: 100.0 };
const RED: Color = Color::srgb(1.0, 0.0, 0.0);
const GREEN: Color = Color::srgb(0.0, 1.0, 0.0);

fn commands(root: Element<()>) -> Vec<DrawCommand> {
    Ui::new(ROOM, root).display_list()
}

fn layers(commands: &[DrawCommand]) -> Vec<Layered> {
    let layered = commands.iter().filter_map(|command| match command {
        DrawCommand::PushLayer(layered) => Some((**layered).clone()),
        _ => None,
    });
    layered.collect()
}

fn balance(commands: &[DrawCommand]) -> i32 {
    let step = |command: &DrawCommand| match command {
        DrawCommand::PushLayer(_)
        | DrawCommand::PushClip(_)
        | DrawCommand::PushTransform { .. }
        | DrawCommand::PushEffect(_) => 1,
        DrawCommand::PopLayer | DrawCommand::PopClip | DrawCommand::PopTransform | DrawCommand::PopEffect => -1,
        _ => 0,
    };
    commands.iter().map(step).sum()
}

fn pixel(root: Element<()>, x: u32, y: u32) -> [u8; 4] {
    Ui::new(ROOM, root).render(1.0, &Fonts::new(), &Textures::new()).pixel(x, y)
}

fn block(color: Color) -> Element<()> {
    column().size(40, 40).background(color)
}

#[test]
fn what_is_behind_does_not_show_through_a_faded_group() {
    let faded = || column().size(40, 40).background(RED).child(block(GREEN));
    let alone = column().background(Color::BLACK).child(block(GREEN).opacity(0.5));
    assert_eq!(pixel(column().background(Color::BLACK).child(faded().opacity(0.5)), 20, 20), pixel(alone, 20, 20));
    let moving = faded().transform(Transform { opacity: 0.5, ..Transform::default() });
    assert_eq!(layers(&commands(moving)).len(), 1);
}

#[test]
fn a_layer_is_only_made_where_it_shows() {
    let one = commands(block(RED).opacity(0.5));
    assert!(layers(&one).is_empty());
    assert!(one.iter().any(|command| matches!(command, DrawCommand::PushTransform { opacity: 0.5, .. })));
    let list = |pad: f32| column().size(60, 60).radius(10).clip().pad(pad).child(block(RED));
    assert!(layers(&commands(column().child(list(10.0)))).is_empty());
    let cut = commands(column().child(list(0.0)));
    let [layered] = &layers(&cut)[..] else { panic!("the corner is cut by a layer") };
    assert_eq!(layered.area, Rect::new(0.0, 0.0, 40.0, 40.0));
    let square = column().size(60, 60).clip().child(block(RED));
    assert!(layers(&commands(column().child(square))).is_empty());
    for commands in [one, cut] {
        assert_eq!(balance(&commands), 0);
    }
}

#[test]
fn a_rounded_element_cuts_what_is_in_it() {
    let inside = || column().size(100, 100).background(RED);
    let cut = |radius: f32| column().size(60, 60).radius(radius).clip().child(inside().shrink(0));
    assert_eq!(pixel(column().child(cut(20.0)), 1, 1), [0; 4]);
    assert_eq!(pixel(column().child(cut(20.0)), 30, 30), [255, 0, 0, 255]);
    assert_eq!(pixel(column().child(cut(0.0)), 1, 1), [255, 0, 0, 255]);
}

#[test]
fn colours_mix_with_what_is_under_them() {
    let over = |blend: Blend| pixel(column().background(RED).size(100, 100).child(block(GREEN).blend(blend)), 5, 5);
    assert_eq!(over(Blend::Normal), [0, 255, 0, 255]);
    assert_eq!(over(Blend::Multiply), [0, 0, 0, 255]);
    assert_eq!(over(Blend::Screen), [255, 255, 0, 255]);
    assert_eq!(over(Blend::Add), [255, 255, 0, 255]);
}

#[test]
fn glass_blurs_what_is_behind_it_and_nothing_else() {
    let halves = || column().size(100, 100).child(block(RED).size(100, 50)).child(block(GREEN).size(100, 50));
    let glass = column().absolute().size(50, 100).backdrop_blur(5);
    let shown = halves().child(glass);
    let [red, green, ..] = pixel(shown.clone(), 25, 49);
    assert!(red > 100 && green > 100, "{red} {green}");
    assert_eq!(pixel(shown, 75, 49), [255, 0, 0, 255]);
}

#[test]
fn a_flattened_list_has_no_layers() {
    let glass = column().size(40, 40).radius(9).clip().backdrop_blur(4).child(block(RED)).child(text("in"));
    let flat = flattened(&commands(column().child(glass.opacity(0.5).blend(Blend::Add))));
    assert!(layers(&flat).is_empty());
    assert!(!flat.iter().any(|command| matches!(command, DrawCommand::Backdrop { .. })));
    assert_eq!(balance(&flat), 0);
}

#[test]
fn the_desktop_is_blurred_where_an_element_is_shown() {
    let bar = row().size(100, 40).radius(30).desktop_blur(BlurMaterial::Popover);
    let moved = bar.transform(Transform { translate: Point::new(20.0, 10.0), ..Transform::default() });
    let mut ui: Ui<()> = Ui::new(Size::new(200.0, 100.0), column().child(moved));
    let blurs = ui.desktop_blurs();
    let [blur] = &blurs[..] else { panic!("{blurs:?}") };
    assert_eq!((blur.material, blur.rect), (BlurMaterial::Popover, Rect::new(20.0, 10.0, 100.0, 40.0)));
    assert_eq!(blur.corners, Corners::all(20.0), "as round as it can be");
}

#[test]
fn a_blurred_desktop_is_cut_off_where_the_element_is() {
    let bar = row().size(100, 40).desktop_blur(BlurMaterial::Menu);
    let mut ui: Ui<()> = Ui::new(Size::new(200.0, 100.0), column().child(column().size(60, 40).clip().child(bar)));
    assert_eq!(ui.desktop_blurs()[0].seen, Rect::new(0.0, 0.0, 60.0, 40.0));
}
