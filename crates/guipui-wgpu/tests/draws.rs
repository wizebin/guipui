//! Elements that bring their own drawing.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use guipui::element::{self, Element, column, row, stack};
use guipui::geometry::Size;
use guipui::paint::Color;
use guipui::paint::image::Pixmap;
use guipui::paint::picture::Picture;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_wgpu::draws::{Draws, FORMAT, Gpu, Place, Shared, drawn_by, picture, raw};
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
        let moves = self.renderer.draw_pictures(&commands, 1.0, 1.0 / 60.0);
        (self.renderer.draw_to_pixmap(&commands, &Fonts::default(), 40, 40, 1.0), moves)
    }
}

fn half(what: &Picture) -> Element<()> {
    element::picture(what).size(40, 20)
}

#[test]
fn each_is_drawn_where_it_is_and_only_again_when_it_changed() {
    let (one, other) = (Counted::default(), Counted::default());
    let (first, second) = (picture(one.clone()), picture(other.clone()));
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
    let moving = picture(counted.clone());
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
    let rows = (0..10).map(|_| element::picture(picture(counted.clone())).size(40, 4));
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
    let Some(mut shown) = Shown::new(column().child(element::picture(picture(Counted::default())).size(40_000, 20)))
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

#[test]
fn one_shown_at_sizes_of_its_own_and_of_its_elements_is_all_there() {
    let whole = picture(Counted::default());
    let sized = |side: f32| element::picture::<()>(whole.clone().sized(Size::new(side, side)));
    let filled = |element: Element<()>| element.size(20, 20);
    let Some(mut shown) = Shown::new(row().child(filled(sized(8.0))).child(filled(sized(16.0)))) else { return };
    let green = [0, 255, 0, 255];
    let (both, _) = shown.frame();
    assert_eq!([both.pixel(5, 5), both.pixel(25, 5)], [green; 2]);
    shown.ui.set_root(row().child(sized(8.0)));
    assert_eq!(shown.frame().0.pixel(12, 5)[3], 0);
    shown.ui.set_root(row().child(sized(16.0)));
    assert_eq!(shown.frame().0.pixel(12, 5), green, "it's as large as it's told to be now");
}

#[derive(Default)]
struct Blinks(AtomicUsize);

impl PartialEq for Blinks {
    fn eq(&self, _other: &Blinks) -> bool {
        false
    }
}

impl Draws for Blinks {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let lit = self.0.fetch_add(1, Ordering::Relaxed).is_multiple_of(2);
        fill(gpu, place, if lit { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] });
        false
    }
}

#[test]
fn one_that_has_a_size_of_its_own_for_a_while_goes_on_changing() {
    let blinks = picture(Blinks::default());
    let (own, free) = (blinks.clone().sized(Size::new(20.0, 20.0)), blinks.clone());
    let Some(mut shown) = Shown::new(element::picture(&free).size(20, 20)) else { return };
    let red = |shown: &mut Shown| shown.frame().0.pixel(5, 5)[0] == 255;
    assert!(red(&mut shown));
    shown.ui.set_root(element::picture(&own).size(20, 20));
    assert!(!red(&mut shown));
    shown.ui.set_root(element::picture(&free).size(20, 20));
    let first = red(&mut shown);
    blinks.changed();
    shown.ui.set_root(element::picture(&free).size(20, 20));
    assert_ne!(red(&mut shown), first);
}

/// Tells how many pixels it had, and how many there were to each of the interface's.
#[derive(Clone, Default)]
struct Coarse(Arc<Mutex<Vec<(u32, u32, f32)>>>);

impl PartialEq for Coarse {
    fn eq(&self, other: &Coarse) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Draws for Coarse {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        self.0.lock().unwrap().push((place.width, place.height, place.scale));
        fill(gpu, place, [0.0, 1.0, 0.0]);
        false
    }

    fn sharpness(&self) -> f32 {
        0.5
    }
}

#[test]
fn a_scene_that_needs_fewer_pixels_has_them_and_fills_its_element() {
    let coarse = Coarse::default();
    let Some(mut shown) = Shown::new(drawn_by(coarse.clone())) else { return };
    let (whole, _) = shown.frame();
    shown.frame();
    assert_eq!([whole.pixel(1, 1), whole.pixel(38, 38)], [[0, 255, 0, 255]; 2]);
    assert_eq!(*coarse.0.lock().unwrap(), [(20, 20, 0.5)]);
    shown.ui.set_root(element::picture(picture(coarse.clone()).sized(Size::new(30.0, 30.0))));
    shown.frame();
    assert_eq!(coarse.0.lock().unwrap().last(), Some(&(30, 30, 1.0)), "one with a size of its own has all of it");
}

/// What it draws from changes while it's being drawn, as from another thread.
#[derive(Clone, Default)]
struct Hurried(Arc<AtomicUsize>, Arc<AtomicUsize>);

impl PartialEq for Hurried {
    fn eq(&self, other: &Hurried) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Draws for Hurried {
    fn draw(&self, _gpu: &Gpu, _place: &Place) -> bool {
        if self.1.fetch_add(1, Ordering::Relaxed) == 0 {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
        false
    }

    fn drawn_from(&self) -> u64 {
        self.0.load(Ordering::Relaxed) as u64
    }
}

#[test]
fn what_changes_while_it_is_drawn_is_drawn_again() {
    let hurried = Hurried::default();
    let Some(mut shown) = Shown::new(drawn_by(hurried.clone())) else { return };
    (0..4).for_each(|_| drop(shown.frame()));
    assert_eq!(hurried.1.load(Ordering::Relaxed), 2);
}
