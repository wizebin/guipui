//! What's drawn, looked at pixel by pixel.

use glam::Vec3;
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::Color;
use guipui::paint::image::Pixmap;
use guipui_2d::camera::Camera;
use guipui_2d::frame::Frame;
use guipui_2d::kept::Kept;
use guipui_2d::raw;
use guipui_2d::shape::{area, circle, line, polygon, rect};
use guipui_2d::sheet::{Sheet, sprite};
use guipui_model::mesh::{Mesh, Surface};
use guipui_model::model::Model;
use guipui_model::stage::Stage;
use guipui_wgpu::draws::{FORMAT, Gpu, Place, Shared};
use guipui_wgpu::headless;

const RED: Color = Color::srgb(1.0, 0.0, 0.0);
const GREEN: Color = Color::srgb(0.0, 1.0, 0.0);
const BLUE: Color = Color::srgb(0.0, 0.0, 1.0);

struct Screen {
    device: wgpu::Device,
    queue: wgpu::Queue,
    shared: Shared,
}

impl Screen {
    fn new() -> Option<Screen> {
        let (device, queue) = headless()?;
        Some(Screen { device, queue, shared: Shared::default() })
    }

    /// 64 pixels across and down.
    fn show(&self, scale: f32, draw: impl FnOnce(&mut Frame)) -> Pixmap {
        let size = wgpu::Extent3d { width: 64, height: 64, depth_or_array_layers: 1 };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let gpu = Gpu::new(&self.device, &self.queue, &self.shared);
        let mut frame = Frame::new(Size::new(64.0 / scale, 64.0 / scale), scale);
        frame.background(Color::BLACK);
        draw(&mut frame);
        frame.paint(&gpu, &Place::new(&target, 64, 64, scale));

        let usage = wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ;
        let row = 64 * 4;
        let described =
            wgpu::BufferDescriptor { label: None, size: u64::from(row) * 64, usage, mapped_at_creation: false };
        let buffer = self.device.create_buffer(&described);
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None };
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout },
            size,
        );
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |read| read.expect("it can be read"));
        self.device.poll(wgpu::PollType::wait_indefinitely()).expect("the GPU finishes");
        let data = buffer.slice(..).get_mapped_range().to_vec();
        Pixmap { premultiplied: true, ..Pixmap::picture(64, 64, data) }
    }
}

fn rgb(picture: &Pixmap, x: u32, y: u32) -> [u8; 3] {
    let [red, green, blue, _] = picture.pixel(x, y);
    [red, green, blue]
}

/// How many pixels' worth are lit, of a white shape on black.
fn lit(picture: &Pixmap) -> f32 {
    let light = |channel: u8| guipui::paint::srgb_to_linear(f32::from(channel) / 255.0);
    picture.data.as_chunks::<4>().0.iter().map(|pixel| light(pixel[0])).sum()
}

/// Two cells of 2 pixels: red over green with a blue right side, and white.
fn sheet() -> Sheet {
    let (red, green, blue, white) = ([255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], [255; 4]);
    let data = [red, blue, white, white, green, blue, white, white].concat();
    Sheet::new(Pixmap::picture(4, 2, data), 2)
}

#[test]
fn a_sprite_is_sharp_upright_and_keeps_its_neighbours_out() {
    let Some(screen) = Screen::new() else { return };
    let cell = sheet().cell(0, 0);
    let upright = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [0, 0, 255]];
    let corners = |picture: &Pixmap| [(17, 17), (17, 46), (46, 17), (46, 46)].map(|(x, y)| rgb(picture, x, y));
    let shown = screen.show(1.0, |frame| frame.draw(sprite(&cell, (32.0, 32.0)).scaled(16.0)));
    assert_eq!(corners(&shown), upright);
    assert_eq!((rgb(&shown, 15, 32), rgb(&shown, 47, 32), rgb(&shown, 48, 32)), ([0; 3], [0, 0, 255], [0; 3]));
    // The same with y going up, from a camera or in what was kept before one was known.
    let kept = Kept::new(|frame| frame.draw(sprite(&cell, (2.0, 2.0)).sized(2.0, 2.0)));
    let shown = screen.show(2.0, |frame| {
        frame.camera(Camera::seeing(4.0).y_up());
        frame.draw(&kept);
    });
    assert_eq!(corners(&shown), upright);
    let flipped =
        screen.show(1.0, |frame| frame.draw(sprite(&cell, (32.0, 48.0)).standing().scaled(16.0).flipped(true)));
    assert_eq!(corners(&flipped), [[0, 0, 255], [0, 0, 255], [255, 0, 0], [0, 255, 0]]);
}

#[test]
fn a_sprite_turns_towards_y_and_is_tinted_washed_and_added() {
    let Some(screen) = Screen::new() else { return };
    let (cell, white) = (sheet().cell(0, 0), sheet().cell(1, 0));
    let quarter = std::f32::consts::FRAC_PI_2;
    let turned = screen.show(1.0, |frame| frame.draw(sprite(&cell, (32.0, 32.0)).scaled(16.0).turned(quarter)));
    assert_eq!(
        [(46, 17), (17, 17), (17, 46)].map(|(x, y)| rgb(&turned, x, y)),
        [[255, 0, 0], [0, 255, 0], [0, 0, 255]]
    );
    let shown = screen.show(1.0, |frame| {
        frame.draw(sprite(&white, (8.0, 8.0)).sized(8.0, 8.0).tinted(RED));
        frame.draw(sprite(&cell, (24.0, 8.0)).sized(8.0, 8.0).washed(Color::WHITE));
        frame.draw(rect(Rect::new(36.0, 4.0, 8.0, 8.0), RED));
        frame.draw(sprite(&white, (40.0, 8.0)).sized(8.0, 8.0).tinted(BLUE).adds());
        frame.draw(sprite(&white, (56.0, 8.0)).sized(8.0, 8.0).opacity(0.5));
    });
    assert_eq!([8, 24, 40].map(|x| rgb(&shown, x, 8)), [[255, 0, 0], [255; 3], [255, 0, 255]]);
    // Half as much light.
    assert!((186..=189).contains(&rgb(&shown, 56, 8)[0]), "{:?}", rgb(&shown, 56, 8));
}

#[test]
fn shapes_cover_as_much_as_they_should() {
    let Some(screen) = Screen::new() else { return };
    let white = Color::WHITE;
    let covers = |expected: f32, draw: &dyn Fn(&mut Frame)| {
        let covered = lit(&screen.show(1.0, |frame| draw(frame)));
        assert!((covered - expected).abs() < expected * 0.02 + 0.5, "{covered} and not {expected}");
    };
    let pi = std::f32::consts::PI;
    covers(pi * 400.0, &|frame| frame.draw(circle((32.3, 31.6), 20.0, white)));
    covers(pi * (400.0 - 256.0), &|frame| frame.draw(circle((32.3, 31.6), 20.0, white).ring(4.0)));
    covers(600.0, &|frame| frame.draw(rect(Rect::new(10.2, 10.4, 30.0, 20.0), white)));
    covers(600.0, &|frame| frame.draw(rect(Rect::new(16.0, 20.0, 30.0, 20.0), white).turned(0.5)));
    covers(200.0 + pi * 6.25, &|frame| frame.draw(line([(10.0, 12.0), (34.0, 44.0)], 5.0, white)));
    covers(20.0, &|frame| frame.draw(line([(10.0, 12.3), (50.0, 12.3)], 0.5, white)));
    covers(4.0, &|frame| frame.draw(rect(Rect::new(20.3, 10.0, 0.1, 40.0), white)));
    for broken in [f32::NAN, 0.0, -3.0] {
        covers(0.0, &|frame| frame.draw(circle((9.0, 9.0), broken, white)));
        covers(0.0, &|frame| frame.draw(circle((9.0, 9.0), broken, white).ring(1.0)));
    }
    for broken in [f32::NAN, 0.0] {
        covers(0.0, &|frame| frame.draw(rect(Rect::new(9.0, 9.0, 9.0, broken), white)));
    }
    covers(200.0, &|frame| frame.draw(rect(Rect::new(30.0, 30.0, -20.0, -10.0), white)));
    let far = notched_at(30_000.3);
    covers(1000.0, &|frame| {
        frame.camera(Camera::default().toward((30_030.3, 30_030.0)));
        frame.draw(polygon(far, white));
    });
    covers(600.0, &|frame| frame.draw(polygon([(10.0, 10.0), (50.0, 10.0), (30.0, 40.0)], white)));
    let notched = [(10.3, 10.0), (50.3, 10.0), (50.3, 50.0), (30.3, 20.0), (10.3, 50.0)];
    covers(1000.0, &|frame| frame.draw(polygon(notched, white)));
    covers(1000.0, &|frame| frame.draw(polygon(notched.into_iter().rev(), white)));
    covers(600.0, &|frame| frame.draw(area([(10.0, 20.0), (30.0, 10.0), (50.0, 20.0)], 30.0, white)));
}

#[test]
fn what_is_over_and_under_a_level_is_as_much_as_each_by_itself() {
    let Some(screen) = Screen::new() else { return };
    let covered = |tops: &[(f32, f32)]| {
        let tops = tops.to_vec();
        lit(&screen.show(1.0, |frame| frame.draw(area(tops, 30.3, Color::WHITE))))
    };
    let (over, under) = ([(4.0, 20.0), (24.0, 20.0), (29.0, 30.3)], [(29.0, 30.3), (34.0, 40.6), (60.0, 40.6)]);
    let apart = covered(&over) + covered(&under);
    for both in [vec![over[0], over[1], under[1], under[2]], vec![over[0], over[1], over[2], under[1], under[2]]] {
        assert!((covered(&both) - apart).abs() < 2.0, "{} and not {apart}", covered(&both));
    }
}

#[test]
fn a_sprite_of_any_size_begins_at_a_whole_pixel_where_pixels_are_whole() {
    let Some(screen) = Screen::new() else { return };
    let striped = (0..11 * 11).flat_map(|at| if at % 2 == 0 { [255; 4] } else { [0, 0, 0, 255] }).collect();
    let sheet = Sheet::new(Pixmap::picture(11, 11, striped), 11);
    for place in [(20.0, 20.0), (20.3, 31.7), (33.5, 20.5)] {
        let shown = screen.show(1.0, |frame| {
            frame.background(Color::BLACK);
            frame.camera(Camera::default().whole_pixels(1.0));
            frame.draw(sprite(&sheet.cell(0, 0), place));
        });
        let light: Vec<u8> = shown.data.as_chunks::<4>().0.iter().map(|pixel| pixel[0]).collect();
        assert!(light.iter().all(|light| [0, 255].contains(light)));
        assert_eq!(light.iter().filter(|light| **light == 255).count(), 61);
    }
}

#[test]
fn one_dot_of_a_line_adds_its_light_too() {
    let Some(screen) = Screen::new() else { return };
    let shown = screen.show(1.0, |frame| {
        frame.background(RED);
        frame.draw(line([(20.0, 20.0)], 10.0, BLUE).adds());
    });
    assert_eq!(rgb(&shown, 20, 20), [255, 0, 255]);
}

fn notched_at(away: f32) -> [(f32, f32); 5] {
    [(10.0, 10.0), (50.0, 10.0), (50.0, 50.0), (30.0, 20.0), (10.0, 50.0)].map(|(x, y)| (x + away, y + away))
}

#[test]
fn a_see_through_line_is_as_dark_at_its_corners_as_along_it() {
    let Some(screen) = Screen::new() else { return };
    let corners = [(8.0, 50.0), (32.0, 12.0), (56.0, 50.0), (20.0, 30.0)];
    for closed in [false, true] {
        let shown = screen.show(1.0, |frame| {
            let path = line(&corners[..3], 9.0, Color::WHITE.with_alpha(0.5));
            frame.draw(if closed { path.closed() } else { path });
        });
        let most = shown.data.as_chunks::<4>().0.iter().map(|pixel| pixel[0]).max();
        assert!(most.is_some_and(|most| most <= 189), "{most:?}");
        assert!(rgb(&shown, 32, 12)[0] > 180);
    }
}

#[test]
fn layers_clips_and_what_is_kept_are_where_they_belong() {
    let Some(screen) = Screen::new() else { return };
    let block = |x: f32, color: Color| rect(Rect::new(x, 0.0, 16.0, 16.0), color);
    let kept = Kept::new(|frame| {
        frame.layer(1);
        frame.draw(block(0.0, BLUE));
        frame.layer(0);
        frame.draw(block(0.0, RED));
    });
    let shown = screen.show(1.0, |frame| {
        frame.layer(2);
        frame.draw(block(0.0, GREEN));
        frame.layer(0);
        frame.draw(&kept);
        frame.draw(kept.at((16.0, 0.0)));
        frame.camera(Camera::zoomed(2.0));
        frame.clipped(Rect::new(0.0, 16.0, 8.0, 8.0), |frame| {
            frame.draw(rect(Rect::new(0.0, 8.0, 32.0, 32.0), RED));
            frame.clipped(Rect::new(4.0, 0.0, 99.0, 99.0), |frame| {
                frame.draw(rect(Rect::new(0.0, 8.0, 32.0, 32.0), GREEN));
            });
        });
    });
    assert_eq!([8, 24, 40].map(|x| rgb(&shown, x, 8)), [[0, 255, 0], [0, 0, 255], [0; 3]]);
    assert_eq!([2, 12, 20].map(|x| rgb(&shown, x, 40)), [[255, 0, 0], [0, 255, 0], [0; 3]]);
    assert_eq!([30, 50].map(|y| rgb(&shown, 2, y)), [[0; 3]; 2]);
}

#[test]
fn what_is_drawn_raw_is_between_what_comes_before_and_after() {
    let Some(screen) = Screen::new() else { return };
    let (sheet, every) = (sheet(), Rect::new(0.0, 0.0, 64.0, 64.0));
    let shown = screen.show(1.0, |frame| {
        frame.draw(rect(every, RED));
        let given = sheet.clone();
        frame.raw(move |gpu, pass, around| {
            assert_eq!(around.picture(&given).texture().width(), 4);
            assert!(
                (around.camera.transform_point3(Vec3::new(64.0, 0.0, 0.0)) - Vec3::new(1.0, 1.0, 0.0)).length() < 1e-5
            );
            let pipeline = gpu.shared(|device, _| green_triangle(device));
            pass.set_pipeline(&pipeline);
            pass.draw(0..3, 0..1);
        });
        frame.draw(circle(Point::new(32.0, 32.0), 8.0, BLUE));
    });
    assert_eq!((rgb(&shown, 4, 4), rgb(&shown, 32, 32)), ([0, 255, 0], [0, 0, 255]));
}

#[test]
fn a_scene_in_3d_fits_between_two_things_drawn() {
    let Some(screen) = Screen::new() else { return };
    let surface = Surface { unlit: true, ..GREEN.into() };
    let model: Model = Mesh::default().block(Vec3::splat(-1.0), Vec3::ONE, surface).into();
    let shown = screen.show(1.0, |frame| {
        frame.draw(rect(Rect::new(0.0, 0.0, 64.0, 64.0), RED));
        frame.raw(move |gpu, pass, around| {
            let mut stage = gpu.shared(|device, queue| Stage::with_samples(device, queue, raw::FORMAT, raw::SAMPLES));
            let models = [guipui_model::scene::Placed::new(&model, model.rest())];
            let camera = guipui_model::scene::Camera::new(Vec3::new(0.0, 0.0, 6.0), Vec3::ZERO);
            let scene = guipui_model::scene::Scene::new(camera, &models);
            stage.prepare((around.width, around.height), &scene);
            stage.paint(pass);
        });
        frame.draw(circle((32.0, 32.0), 4.0, BLUE));
    });
    assert_eq!([(2, 2), (32, 24), (32, 32)].map(|(x, y)| rgb(&shown, x, y)), [[255, 0, 0], [0, 255, 0], [0, 0, 255]]);
}

fn green_triangle(device: &wgpu::Device) -> wgpu::RenderPipeline {
    let source = "@vertex fn vertex(@builtin(vertex_index) at: u32) -> @builtin(position) vec4<f32> {
            return vec4<f32>(f32(at & 1u) * 4.0 - 1.0, f32(at >> 1u) * 4.0 - 1.0, 0.5, 1.0);
        }
        @fragment fn fragment() -> @location(0) vec4<f32> { return vec4<f32>(0.0, 1.0, 0.0, 1.0); }";
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: None,
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: None,
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: None,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: None,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(raw::FORMAT.into())],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: raw::DEPTH,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState { count: raw::SAMPLES, ..Default::default() },
        multiview: None,
        cache: None,
    })
}
