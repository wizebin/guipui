//! Elements that bring their own drawing.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use guipui::element::{self, Element, column, stack};
use guipui::geometry::Size;
use guipui::paint::Color;
use guipui::paint::brought::Brought;
use guipui::paint::image::Pixmap;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_wgpu::draws::{Draws, FORMAT, Gpu, Place, Shared, brought, raw};
use guipui_wgpu::{Renderer, headless};

fn fill(gpu: &Gpu, place: &Place, color: [f64; 3]) {
    clear(gpu, place, color, 1.0);
}

fn clear(gpu: &Gpu, place: &Place, color: [f64; 3], alpha: f64) {
    let [red, green, blue] = color;
    let mut encoder = gpu.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: place.target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color { r: red, g: green, b: blue, a: alpha }),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    gpu.queue.submit([encoder.finish()]);
}

/// Made once for all that's drawn with a GPU.
#[derive(Default)]
struct Pipelines {
    used: usize,
}

#[derive(Clone, Default)]
struct Counted {
    draws: Arc<AtomicUsize>,
    made: Arc<AtomicUsize>,
    moves: bool,
}

impl PartialEq for Counted {
    fn eq(&self, other: &Counted) -> bool {
        Arc::ptr_eq(&self.draws, &other.draws)
    }
}

impl Draws for Counted {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        self.draws.fetch_add(1, Ordering::Relaxed);
        let mut pipelines = gpu.shared(|_, _| {
            self.made.fetch_add(1, Ordering::Relaxed);
            Pipelines::default()
        });
        pipelines.used += 1;
        fill(gpu, place, [0.0, 1.0, 0.0]);
        self.moves
    }
}

struct Shown {
    renderer: Renderer,
    ui: Ui<()>,
}

impl Shown {
    fn new(root: Element<()>) -> Option<Shown> {
        let (device, queue) = headless()?;
        Some(Shown { renderer: Renderer::new(device, queue, FORMAT), ui: Ui::new(Size::new(40.0, 40.0), root) })
    }

    fn frame(&mut self) -> (Pixmap, bool) {
        let commands = self.ui.display_list();
        let moves = self.renderer.draw_brought(&commands, 1.0, 1.0 / 60.0);
        (self.renderer.draw_to_pixmap(&commands, &Fonts::default(), 40, 40, 1.0), moves)
    }
}

fn half(what: &Brought) -> Element<()> {
    element::brought(what).size(40, 20)
}

#[test]
fn each_is_drawn_where_it_is_and_only_again_when_it_changed() {
    let (one, other) = (Counted::default(), Counted::default());
    let (first, second) = (brought(one.clone()), brought(other.clone()));
    let Some(mut shown) = Shown::new(column().child(half(&first)).child(half(&second))) else { return };
    let (picture, moves) = shown.frame();
    assert_eq!((picture.pixel(5, 5), picture.pixel(5, 35)), ([0, 255, 0, 255], [0, 255, 0, 255]));
    assert!(!moves);
    shown.frame();
    first.changed();
    shown.frame();
    shown.frame();
    assert_eq!((one.draws.load(Ordering::Relaxed), other.draws.load(Ordering::Relaxed)), (2, 1));
}

#[test]
fn what_moves_is_drawn_in_every_frame_and_none_once_it_has_gone() {
    let counted = Counted { moves: true, ..Counted::default() };
    let moving = brought(counted.clone());
    let Some(mut shown) = Shown::new(column().child(half(&moving))) else { return };
    assert!(shown.frame().1 && shown.frame().1);
    shown.ui.set_root(column());
    let (picture, moves) = shown.frame();
    assert_eq!((picture.pixel(5, 5)[1], moves, counted.draws.load(Ordering::Relaxed)), (0, false, 2));
    shown.ui.set_root(column().child(half(&moving)));
    assert_eq!(shown.frame().0.pixel(5, 5), [0, 255, 0, 255]);
}

#[test]
fn what_they_need_of_the_gpu_is_made_once_for_all_of_them() {
    let counted = Counted::default();
    let rows = (0..10).map(|_| element::brought(&brought(counted.clone())).size(40, 4));
    let Some(mut shown) = Shown::new(column().children(rows)) else { return };
    shown.frame();
    assert_eq!((counted.draws.load(Ordering::Relaxed), counted.made.load(Ordering::Relaxed)), (10, 1));
}

fn shade(part: &u32, gpu: &Gpu, place: &Place) -> bool {
    fill(gpu, place, [f64::from(*part), 0.0, 0.0]);
    false
}

#[test]
fn a_drawing_made_again_with_the_same_deps_stays_and_follows_others() {
    let Some(mut shown) = Shown::new(raw(0, shade)) else { return };
    assert_eq!(shown.frame().0.pixel(5, 5), [0, 0, 0, 255]);
    let before = shown.ui.display_list();
    shown.ui.set_root(raw(0, shade));
    assert_eq!(format!("{:?}", shown.ui.display_list()), format!("{before:?}"));
    shown.ui.set_root(raw(1, shade));
    assert_eq!(shown.frame().0.pixel(5, 5), [255, 0, 0, 255]);
}

/// Half white, with that multiplied in, or light alone.
fn faint(light: &u8, gpu: &Gpu, place: &Place) -> bool {
    clear(gpu, place, [0.5; 3], if *light == 1 { 0.0 } else { 0.5 });
    false
}

#[test]
fn what_is_see_through_is_as_light_as_the_interface_has_it() {
    let over = |light: u8| stack().background(Color::BLACK).child(raw(light, faint));
    let own = stack().background(Color::BLACK).child(stack().fill().background(Color::WHITE.with_alpha(0.5)));
    let Some(mut shown) = Shown::new(own) else { return };
    let own = shown.frame().0.pixel(5, 5)[0];
    for light in [0, 1] {
        shown.ui.set_root(over(light));
        assert!(shown.frame().0.pixel(5, 5)[0].abs_diff(own) < 2);
    }
}

#[test]
fn one_that_is_larger_than_the_gpu_can_have_is_shown_all_the_same() {
    let Some(mut shown) = Shown::new(column().child(element::brought(&brought(Counted::default())).size(40_000, 20)))
    else {
        return;
    };
    assert_eq!(shown.frame().0.pixel(5, 5), [0, 255, 0, 255]);
}

#[test]
fn a_renderer_can_go_to_another_thread() {
    fn sent<Kind: Send + Sync>() {}
    sent::<Renderer>();
}

#[test]
fn what_could_not_be_made_is_made_the_next_time() {
    let Some((device, queue)) = headless() else { return };
    let shared = Shared::default();
    let gpu = Gpu::new(&device, &queue, &shared);
    let failed = catch_unwind(AssertUnwindSafe(|| drop(gpu.shared::<u8>(|_, _| panic!("there's no such shader")))));
    assert!(failed.is_err());
    assert_eq!(*gpu.shared(|_, _| 7u8), 7);
}
