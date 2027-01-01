//! What's on a panel, drawn.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use guipui::element::{Element, asset, canvas, column, panel, picture, row, stack};
use guipui::geometry::{Insets, Rect, Size};
use guipui::paint::Color;
use guipui::paint::canvas::Canvas;
use guipui::paint::image::Pixmap;
use guipui::paint::panel::Panel;
use guipui::paint::picture::Picture;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_wgpu::draws::{Draws, FORMAT, Gpu, Place, drawn_by};
use guipui_wgpu::{Renderer, headless};

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const NOTHING: [u8; 4] = [0; 4];

fn color([red, green, blue, _]: [u8; 4]) -> Color {
    Color::srgb(f32::from(red) / 255.0, f32::from(green) / 255.0, f32::from(blue) / 255.0)
}

fn plain(shown: [u8; 4]) -> Pixmap {
    Pixmap::picture(2, 2, shown.repeat(4))
}

struct Window(Renderer, Ui<()>);

impl Window {
    fn new(page: Element<()>) -> Option<Window> {
        let (device, queue) = headless()?;
        Some(Window(Renderer::new(device, queue, FORMAT), Ui::new(Size::new(40.0, 40.0), page)))
    }

    fn frame(&mut self) -> Pixmap {
        let commands = self.1.display_list();
        self.0.draw_pictures(&commands, 1.0, 1.0 / 60.0);
        self.0.draw_to_pixmap(&commands, &Fonts::default(), 40, 40, 1.0)
    }
}

fn page(screens: &[(&Panel, Element<()>)]) -> Element<()> {
    let shown = row().children(screens.iter().map(|(screen, _)| picture(*screen).size(20, 20)));
    let on = screens.iter().map(|(screen, on)| panel(screen).child(on.clone()));
    stack().fill().child(shown).children(on)
}

fn half(shown: [u8; 4]) -> Element<()> {
    column().size(10, 20).background(color(shown))
}

#[test]
fn it_shows_what_is_on_it_and_keeps_up() {
    let screen = Panel::new(20, 20);
    let Some(mut window) = Window::new(page(&[(&screen, half(RED))])) else { return };
    let drawn = window.frame();
    assert_eq!([drawn.pixel(5, 10), drawn.pixel(15, 10), drawn.pixel(30, 10)], [RED, NOTHING, NOTHING]);
    window.1.set_root(page(&[(&screen, half(BLUE))]));
    assert_eq!(window.frame().pixel(5, 10), BLUE);
    window.1.set_root(page(&[(&screen, half(BLUE).absolute().margin(Insets { left: 10.0, ..Insets::ZERO }))]));
    let drawn = window.frame();
    assert_eq!([drawn.pixel(5, 10), drawn.pixel(15, 10)], [NOTHING, BLUE]);
}

#[test]
fn each_has_pictures_of_its_own_and_those_given_to_the_window() {
    let (one, other) = (Panel::new(20, 20), Panel::new(20, 20));
    let paintings = [RED, GREEN].map(|shown| {
        let painting = Canvas::new(10, 20);
        painting.draw(|painter| painter.rect(Rect::new(0.0, 0.0, 10.0, 20.0), 0.0, color(shown)));
        painting
    });
    let on = |painting: &Canvas| {
        row().child(canvas(painting).size(10, 20)).child(asset("late.png", Size::new(10.0, 20.0)).size(10, 20))
    };
    let Some(mut window) = Window::new(page(&[(&one, on(&paintings[0])), (&other, on(&paintings[1]))])) else {
        return;
    };
    let look = |drawn: Pixmap| [5, 15, 25, 35].map(|x| drawn.pixel(x, 10));
    assert_eq!(look(window.frame()), [RED, NOTHING, GREEN, NOTHING]);
    window.0.pack("late.png", plain(BLUE));
    assert_eq!(look(window.frame()), [RED, BLUE, GREEN, BLUE]);
    paintings[0].draw(|painter| painter.rect(Rect::new(0.0, 0.0, 10.0, 20.0), 0.0, Color::WHITE));
    window.1.set_root(page(&[(&one, on(&paintings[0])), (&other, on(&paintings[1]))]));
    assert_eq!(look(window.frame()), [[255; 4], BLUE, GREEN, BLUE]);
}

#[derive(Clone, Default)]
struct Plain(Arc<AtomicUsize>);

impl PartialEq for Plain {
    fn eq(&self, other: &Plain) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Draws for Plain {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        self.0.fetch_add(1, Ordering::Relaxed);
        assert_eq!((place.width, place.height, place.scale), (20, 40, 2.0));
        let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: place.target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::GREEN), store: wgpu::StoreOp::Store },
            })],
            ..Default::default()
        });
        gpu.queue.submit([encoder.finish()]);
        false
    }
}

#[test]
fn what_draws_itself_and_another_panel_can_be_on_it_and_nothing_is_drawn_for_nothing() {
    let (outer, inner, drawing) = (Panel::new(20, 20), Panel::new(10, 20), Plain::default());
    let page = |shown: [u8; 4]| {
        let on = row().child(drawn_by(drawing.clone()).size(10, 20)).child(picture(&inner).size(10, 20));
        stack()
            .fill()
            .child(picture(&outer).size(20, 20))
            .child(panel(&outer).child(on))
            .child(panel(&inner).child(column().fill().background(color(shown))))
    };
    let Some(mut window) = Window::new(page(RED)) else { return };
    let look = |drawn: Pixmap| [5, 15].map(|x| drawn.pixel(x, 10));
    assert_eq!(look(window.frame()), [GREEN, RED]);
    assert_eq!(look(window.frame()), [GREEN, RED]);
    window.1.set_root(page(BLUE));
    assert_eq!(look(window.frame()), [GREEN, BLUE]);
    assert_eq!(drawing.0.load(Ordering::Relaxed), 1);
}

#[test]
fn a_picture_that_is_given_to_the_window_has_only_what_shows_it_drawn_again() {
    let (with, without) = (Panel::new(20, 20), Panel::new(20, 20));
    let late = asset("late.png", Size::new(20.0, 20.0)).size(20, 20);
    let Some(mut window) = Window::new(page(&[(&with, late), (&without, half(RED))])) else { return };
    window.frame();
    let revisions = || [&with, &without].map(|screen| Picture::from(screen).revision());
    let before = revisions();
    window.0.pack("other.png", plain(GREEN));
    window.frame();
    assert_eq!(revisions(), before);
    window.0.pack("late.png", plain(BLUE));
    assert_eq!(window.frame().pixel(10, 10), BLUE);
    assert_eq!(revisions(), [before[0] + 1, before[1]]);
}

#[test]
fn a_canvas_on_a_panel_keeps_up_too() {
    let (screen, painting) = (Panel::new(20, 20), Canvas::new(20, 20));
    let Some(mut window) = Window::new(page(&[(&screen, canvas(&painting).size(20, 20))])) else { return };
    for shown in [RED, GREEN, BLUE] {
        painting.draw(|painter| painter.clear(color(shown)));
        assert_eq!(window.frame().pixel(10, 10), shown);
    }
}

#[test]
fn a_canvas_in_the_page_keeps_up_with_what_is_drawn_on_it_without_being_made_again() {
    let painting = Canvas::new(20, 20);
    let Some(mut window) = Window::new(canvas(&painting).size(20, 20)) else { return };
    for shown in [RED, GREEN] {
        painting.draw(|painter| painter.clear(color(shown)));
        assert_eq!(window.frame().pixel(10, 10), shown);
    }
}
