use std::time::Instant;

use guipui::element::{Element, canvas, column};
use guipui::event::{Event, PointerId, PointerKind};
use guipui::geometry::{Point, Size};
use guipui::paint::canvas::{Canvas, Painter};
use guipui::style::Length;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_wgpu::{Drawing, Renderer, headless};

use crate::app::Msg;
use crate::brush::{Brush, Stroke, Tip};
use crate::document::Document;
use crate::raster::Raster;
use crate::stage::Onion;
use crate::tests::Driver;

const SCALE: f32 = 2.0;

fn busy() -> Document {
    let mut document = Document::new(1920, 1080, 24);
    (1..5).for_each(|at| document.add_layer(at));
    (1..9).for_each(|at| document.add_frame(at));
    for layer in 0..5 {
        for frame in 0..9 {
            let color = [40 * layer as u8, 90, 25 * frame as u8];
            let brush = Brush { tip: Tip::Paint(color), size: 60.0, opacity: 200, smoothing: 0.0 };
            let place = |step: i32| {
                let along = step as f32 / 40.0;
                Point::new(along * 1900.0, 540.0 + (step as f32 * 1.3 + (layer * 9 + frame) as f32).sin() * 500.0)
            };
            let mut stroke = Stroke::begin(&Raster::new(1920, 1080), brush, place(0));
            (1..=40).for_each(|step| stroke.extend(place(step)));
            document.set_cell(layer, frame, stroke.finish().unwrap());
        }
    }
    document
}

#[derive(Default)]
struct Times(Vec<f64>);

impl Times {
    fn add(&mut self, since: Instant) {
        self.0.push(since.elapsed().as_secs_f64() * 1000.0);
    }

    fn report(&mut self, what: &str) {
        self.0.sort_by(f64::total_cmp);
        let at = |share: f64| self.0[((self.0.len() - 1) as f64 * share) as usize];
        println!("{what:<44} middle {:6.2} ms   95th {:6.2} ms   worst {:6.2} ms", at(0.5), at(0.95), at(1.0));
    }
}

struct Screen {
    renderer: Renderer,
    target: wgpu::TextureView,
    fonts: Fonts,
    size: (u32, u32),
}

impl Screen {
    fn new(size: Size) -> Option<Screen> {
        let (device, queue) = headless()?;
        let format = wgpu::TextureFormat::Bgra8UnormSrgb;
        let (width, height) = ((size.width * SCALE) as u32, (size.height * SCALE) as u32);
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let fonts = Fonts::new();
        fonts.load_system_fonts();
        let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Some(Screen { renderer: Renderer::new(device, queue, format), target, fonts, size: (width, height) })
    }

    fn draw<M: Clone + 'static>(&mut self, ui: &mut Ui<M>) {
        let commands = ui.display_list();
        let (width, height) = self.size;
        let drawing = Drawing { commands: &commands, fonts: &self.fonts, width, height, scale: SCALE, clear: None };
        self.renderer.draw(&self.target, &drawing);
        self.renderer.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
    }
}

#[test]
#[ignore = "measures, and needs a GPU"]
fn how_long_things_take() {
    let mut driver = Driver::new(busy());
    let Some(mut screen) = Screen::new(driver.ui.size()) else { return };
    driver.ui.set_measure(screen.fonts.clone());
    driver.ui.set_pixel_snap(Some(SCALE));
    driver.session.app.onion = Onion { on: true, before: 3, after: 3, strength: 120 };
    driver.send(Msg::PickFrame { index: 4, extend: false });
    driver.send(Msg::PickLayer(driver.app().document.layers[2].id));
    driver.session.settle(&mut driver.ui);
    screen.draw(&mut driver.ui);

    let (pointer, kind) = (PointerId::MOUSE, PointerKind::Mouse);
    for size in [6.0, 100.0] {
        driver.session.app.pen_size = size;
        let (mut handled, mut drawn, mut whole) = (Times::default(), Times::default(), Times::default());
        let place = |driver: &mut Driver, step: usize| {
            let turn = step as f32 * 0.08;
            driver.on_screen(960.0 + turn.cos() * 700.0, 540.0 + (turn * 1.7).sin() * 420.0)
        };
        let position = place(&mut driver, 0);
        driver.handle(Event::PointerDown { pointer, position, kind });
        for step in 1..300 {
            let position = place(&mut driver, step);
            let began = Instant::now();
            let response = driver.ui.handle(Event::PointerMove { pointer, position, kind });
            response.messages.into_iter().for_each(|message| driver.session.app.update(message));
            driver.session.show(&mut driver.ui);
            handled.add(began);
            let drawing = Instant::now();
            screen.draw(&mut driver.ui);
            drawn.add(drawing);
            whole.add(began);
        }
        let position = place(&mut driver, 300);
        let began = Instant::now();
        driver.handle(Event::PointerUp { pointer, position });
        screen.draw(&mut driver.ui);
        println!("letting go of a {size} px line: {:.2} ms", began.elapsed().as_secs_f64() * 1000.0);
        handled.report(&format!("{size} px line: drawing, stage and view"));
        drawn.report(&format!("{size} px line: layout, squares and GPU"));
        whole.report(&format!("{size} px line: pointer to pixels"));
    }

    let (mut stepping, mut panning) = (Times::default(), Times::default());
    for step in 0..30 {
        let began = Instant::now();
        driver.send(Msg::PickFrame { index: step % 9, extend: false });
        screen.draw(&mut driver.ui);
        stepping.add(began);
        let began = Instant::now();
        driver.send(Msg::Pan(Point::new(if step % 2 == 0 { 7.0 } else { -7.0 }, 3.0)));
        screen.draw(&mut driver.ui);
        panning.add(began);
    }
    stepping.report("another frame, with onion skin");
    panning.report("panning");
    driver.send(Msg::ToggleOnion);
    let mut playing = Times::default();
    for step in 0..30 {
        let began = Instant::now();
        driver.send(Msg::PickFrame { index: step % 9, extend: false });
        screen.draw(&mut driver.ui);
        playing.add(began);
    }
    playing.report("another frame, as when playing");

    whole_canvas(&mut screen);
    part_of_a_texture(&mut screen);
}

fn dot(painter: &mut Painter, step: usize) {
    painter.pixels().data[step * 4..step * 4 + 4].copy_from_slice(&[0, 0, 0, 255]);
}

fn whole_canvas(screen: &mut Screen) {
    for (width, height) in [(1920, 1080), (3840, 2160)] {
        let picture = Canvas::new(width, height);
        let shown = |picture: &Canvas| -> Element<()> {
            column().child(canvas(picture).size(Length::Fill(1.0), Length::Fill(1.0)))
        };
        let mut ui = Ui::new(Size::new(1360.0, 860.0), shown(&picture));
        let mut times = Times::default();
        for step in 0..60 {
            let began = Instant::now();
            picture.draw(|painter| dot(painter, step));
            ui.set_root(shown(&picture));
            screen.draw(&mut ui);
            times.add(began);
        }
        times.report(&format!("one Canvas of {width} x {height}, a pixel changed"));
    }
}

fn part_of_a_texture(screen: &mut Screen) {
    let (device, queue) = (screen.renderer.device(), screen.renderer.queue());
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: 3840, height: 2160, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let pixels = vec![200; 128 * 128 * 4];
    let mut times = Times::default();
    for step in 0..60 {
        let began = Instant::now();
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d { x: step * 8, y: step * 8, z: 0 },
                aspect: wgpu::TextureAspect::All,
            },
            &pixels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(128 * 4), rows_per_image: None },
            wgpu::Extent3d { width: 128, height: 128, depth_or_array_layers: 1 },
        );
        queue.submit([]);
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        times.add(began);
    }
    times.report("128 x 128 of a 3840 x 2160 texture sent");
}
