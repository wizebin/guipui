//! What's drawn, looked at pixel by pixel.

use glam::Vec3;
use guipui::element::{self, column, row, stack};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::Color;
use guipui::paint::canvas::Canvas;
use guipui::paint::image::Pixmap;
use guipui::paint::panel::Panel;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_2d::camera::Camera;
use guipui_2d::frame::Frame;
use guipui_2d::kept::Kept;
use guipui_2d::material::Material;
use guipui_2d::paper::Paper;
use guipui_2d::raw;
use guipui_2d::scene::Scene;
use guipui_2d::shape::{area, circle, line, polygon, rect};
use guipui_2d::sheet::{Sheet, sprite};
use guipui_model::mesh::{Mesh, Surface};
use guipui_model::model::Model;
use guipui_model::stage::Stage;
use guipui_wgpu::draws::{FORMAT, Gpu, Place, Shared};
use guipui_wgpu::{Renderer, headless};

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
            let mut stage = gpu.shared(|device, queue| Stage::with_samples(device, queue, FORMAT, raw::SAMPLES));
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
            targets: &[Some(FORMAT.into())],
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

#[test]
fn what_is_soft_fades_to_nothing_at_its_edge() {
    let Some(screen) = Screen::new() else { return };
    let white = Color::WHITE;
    let picture = screen.show(2.0, |frame| frame.draw(circle((16.0, 16.0), 10.0, white).soft()));
    let across: Vec<u8> = (32..56).step_by(4).map(|x| picture.pixel(x, 32)[0]).collect();
    assert!(across[0] > 250 && across.is_sorted_by(|near, far| near > far || *far == 0), "{across:?}");
    assert_eq!(picture.pixel(53, 32)[0], 0);
}

/// One pixel of it.
fn dot(color: [u8; 4]) -> Pixmap {
    Pixmap::picture(1, 1, color.to_vec())
}

#[test]
fn what_is_written_in_a_sheet_shows_in_every_copy_of_it() {
    let Some(screen) = Screen::new() else { return };
    let (sheet, green) = (sheet(), [0, 255, 0, 255]);
    let cell = sheet.cell(0, 0);
    let look = || {
        let shown = screen.show(1.0, |frame| frame.draw(sprite(&cell, (32.0, 32.0)).scaled(16.0)));
        [(17, 17), (46, 17)].map(|(x, y)| rgb(&shown, x, y))
    };
    assert_eq!(look(), [[255, 0, 0], [0, 0, 255]]);
    sheet.clone().write(1, 0, &dot(green));
    assert_eq!(look(), [[255, 0, 0], [0, 255, 0]]);
    sheet.write(4, 0, &dot(green));
    sheet.write(3, 1, &Pixmap::picture(2, 2, [green; 4].concat()));
    assert_eq!(look(), [[255, 0, 0], [0, 255, 0]]);
    (0..1000).for_each(|_| sheet.write(0, 0, &dot([0, 0, 255, 255])));
    sheet.write(1, 0, &dot([255, 0, 0, 255]));
    assert_eq!(look(), [[0, 0, 255], [255, 0, 0]]);
    sheet.write(0, 0, &dot(green));
    assert_eq!(look(), [[0, 255, 0], [255, 0, 0]]);
}

#[test]
fn paper_keeps_what_was_drawn_in_it() {
    let Some(screen) = Screen::new() else { return };
    let paper = Paper::new(64, 64);
    let look = || {
        let shown = screen.show(1.0, |frame| frame.draw(sprite(&paper.sheet().whole(), (32.0, 32.0))));
        [(10, 10), (50, 10)].map(|(x, y)| rgb(&shown, x, y))
    };
    let half = |x: f32, color: Color| paper.draw(|frame| frame.draw(rect(Rect::new(x, 0.0, 32.0, 64.0), color)));
    assert_eq!(look(), [[0; 3]; 2]);
    half(0.0, RED);
    assert_eq!(look(), [[255, 0, 0], [0; 3]]);
    half(32.0, GREEN);
    half(32.0, BLUE);
    assert_eq!(look(), [[255, 0, 0], [0, 0, 255]]);
    assert_eq!(look(), [[255, 0, 0], [0, 0, 255]]);
    paper.draw(|frame| frame.background(Color::TRANSPARENT));
    half(0.0, GREEN);
    assert_eq!(look(), [[0, 255, 0], [0; 3]]);
}

#[test]
fn a_scene_is_a_sprite_in_another() {
    let Some(screen) = Screen::new() else { return };
    let inner = Scene::default();
    inner.draw(|frame| {
        frame.background(Color::WHITE);
        frame.draw(rect(Rect::new(0.0, 0.0, 16.0, 32.0), RED));
    });
    let picture = Sheet::shown(&inner, 32, 32).whole();
    let half = std::f32::consts::PI;
    let shown = screen.show(1.0, |frame| {
        frame.draw(sprite(&picture, (16.0, 32.0)));
        frame.draw(rect(Rect::new(0.0, 16.0, 8.0, 32.0), BLUE));
        frame.draw(sprite(&picture, (48.0, 32.0)).turned(half).tinted(GREEN));
    });
    let row = [4, 12, 24, 40, 56].map(|x| rgb(&shown, x, 32));
    assert_eq!(row, [[0, 0, 255], [255, 0, 0], [255; 3], [0, 255, 0], [0; 3]]);
    // In what's kept too, and as it is by then.
    let kept = Kept::new(|frame| frame.draw(sprite(&picture, (32.0, 32.0))));
    inner.draw(|frame| frame.background(GREEN));
    assert_eq!(rgb(&screen.show(1.0, |frame| frame.draw(&kept)), 32, 32), [0, 255, 0]);
}

#[test]
fn a_smooth_sprite_that_is_turned_has_smooth_edges() {
    let Some(screen) = Screen::new() else { return };
    let white = Sheet::new(dot([255; 4]), 1).smooth().whole();
    let blended = |turn: f32| {
        let shown = screen.show(1.0, |frame| frame.draw(sprite(&white, (32.0, 32.0)).scaled(32.0).turned(turn)));
        assert_eq!(rgb(&shown, 32, 32), [255; 3]);
        shown.data.as_chunks::<4>().0.iter().filter(|pixel| !matches!(pixel[0], 0 | 255)).count()
    };
    assert_eq!(blended(0.0), 0);
    assert!(blended(0.2) > 80);
}

const HALVES: &str = "
fn material(here: Here) -> vec4<f32> {
    return select(vec4(0.0, 1.0, 0.0, 1.0), drawn(vec2(0.0)), here.within.x < view.values[0].x);
}";

#[test]
fn a_material_says_what_is_drawn_with_it_and_nothing_else() {
    let Some(screen) = Screen::new() else { return };
    let halves = Material::new(HALVES);
    assert_eq!(halves.problem(), None);
    let bar = |top: f32| rect(Rect::new(0.0, top, 64.0, 8.0), RED);
    let kept = Kept::new(|frame| frame.draw(bar(16.0)));
    let shown = screen.show(1.0, |frame| {
        frame.with(halves.values(&[0.5]), |frame| {
            frame.draw(bar(0.0));
            frame.draw(&kept);
            frame.with(halves.values(&[0.25]), |frame| frame.draw(bar(32.0)));
        });
        frame.draw(bar(48.0));
    });
    let row = |y: u32| [8, 24, 48].map(|x| rgb(&shown, x, y));
    let (red, green) = ([255, 0, 0], [0, 255, 0]);
    assert_eq!([4, 20, 36, 52].map(row), [[red, red, green], [red, red, green], [red, green, green], [red; 3]]);
}

#[test]
fn a_material_moves_what_is_drawn_and_reads_a_picture_of_its_own() {
    let Some(screen) = Screen::new() else { return };
    let moved = Material::new("fn material(here: Here) -> vec4<f32> { return drawn(view.values[0].xy); }");
    let cell = sheet().cell(0, 0);
    let shown = screen.show(1.0, |frame| {
        frame.camera(Camera::default().y_up());
        frame.with(moved.values(&[16.0, 0.0]), |frame| frame.draw(sprite(&cell, (32.0, 32.0)).scaled(16.0)));
    });
    assert_eq!([(20, 20), (20, 44)].map(|(x, y)| rgb(&shown, x, y)), [[0, 0, 255]; 2]);
    let shown = screen.show(1.0, |frame| {
        frame.camera(Camera::default().y_up());
        frame.with(moved.values(&[0.0, 16.0]), |frame| frame.draw(sprite(&cell, (32.0, 32.0)).scaled(16.0)));
    });
    assert_eq!(rgb(&shown, 20, 44), [255, 0, 0]);
    let read = Material::new("fn material(here: Here) -> vec4<f32> { return given(here.sheet); }").picture(&sheet());
    let shown = screen.show(1.0, |frame| {
        let white = Sheet::new(dot([255; 4]), 1).whole();
        frame.with(read, |frame| frame.draw(sprite(&white, (32.0, 32.0)).scaled(64.0)));
    });
    assert_eq!([(4, 4), (4, 60), (60, 30)].map(|(x, y)| rgb(&shown, x, y)), [[255, 0, 0], [0, 255, 0], [255; 3]]);
}

#[test]
fn a_material_with_a_mistake_says_where_and_leaves_things_as_they_are() {
    let Some(screen) = Screen::new() else { return };
    let wrong = Material::new("fn material(here: Here) -> vec4<f32> {\n    return nothing;\n}");
    assert!(wrong.problem().is_some_and(|problem| problem.contains("nothing") && problem.contains(":2:")));
    for _ in 0..2 {
        let shown = screen.show(1.0, |frame| {
            frame.with(wrong.clone(), |frame| frame.draw(circle((32.0, 32.0), 20.0, RED)));
        });
        assert_eq!(rgb(&shown, 32, 32), [255, 0, 0]);
    }
}

#[test]
fn what_is_drawn_in_paper_that_nothing_shows_waits_in_order() {
    let Some(screen) = Screen::new() else { return };
    let paper = Paper::new(64, 64);
    let every = Rect::new(0.0, 0.0, 64.0, 64.0);
    paper.draw(|frame| {
        frame.layer(3);
        frame.draw(rect(every, RED));
    });
    (0..20_000).for_each(|_| paper.draw(|frame| frame.draw(circle((8.0, 8.0), 4.0, BLUE))));
    paper.draw(|frame| {
        frame.camera(Camera::zoomed(2.0));
        frame.clipped(Rect::new(16.0, 16.0, 16.0, 16.0), |frame| frame.draw(rect(every, GREEN)));
    });
    let shown = screen.show(1.0, |frame| frame.draw(sprite(&paper.sheet().whole(), (32.0, 32.0))));
    let corners = [(8, 8), (50, 8), (50, 50)].map(|(x, y)| rgb(&shown, x, y));
    assert_eq!(corners, [[0, 0, 255], [255, 0, 0], [0, 255, 0]]);
}

#[test]
fn raw_reads_what_another_scene_draws_once_it_is_said_to() {
    let Some(screen) = Screen::new() else { return };
    let inner = Scene::default();
    let sheet = Sheet::shown(&inner, 24, 16);
    for (says, width) in [(false, 1), (true, 24)] {
        let given = sheet.clone();
        screen.show(1.0, |frame| {
            if says {
                frame.shows(&sheet);
            }
            frame.raw(move |_gpu, _pass, around| assert_eq!(around.picture(&given).texture().width(), width));
        });
    }
}

#[test]
fn what_is_larger_than_the_gpu_can_have_is_left_out() {
    let Some(screen) = Screen::new() else { return };
    let paper = Paper::new(100_000, 10);
    let shown = screen.show(1.0, |frame| {
        frame.draw(rect(Rect::new(0.0, 0.0, 64.0, 64.0), RED));
        frame.draw(sprite(&paper.sheet().whole(), (32.0, 32.0)));
    });
    assert_eq!(rgb(&shown, 32, 32), [255, 0, 0]);
}

#[test]
fn a_material_moves_corners_so_that_tiles_stay_together() {
    let Some(screen) = Screen::new() else { return };
    let leans = Material::new("fn moved(place: vec2<f32>) -> vec2<f32> { return place + vec2(place.y * 0.5, 0.0); }");
    assert_eq!(leans.problem(), None);
    let shown = screen.show(1.0, |frame| {
        frame.with(leans, |frame| {
            for top in [0.0, 32.0] {
                frame.draw(rect(Rect::new(0.0, top, 16.0, 32.0), RED));
            }
        });
    });
    let red = |y: u32| (0..64).filter(|x| shown.pixel(*x, y)[0] > 200).collect::<Vec<u32>>();
    for y in [4, 30, 34, 60] {
        let (found, left) = (red(y), y / 2);
        assert!(found.len() >= 14 && found[0].abs_diff(left) <= 1, "{found:?} at {y}");
    }
}

#[test]
fn a_material_that_asks_for_what_it_is_not_given_is_refused() {
    let Some(screen) = Screen::new() else { return };
    let plain = "fn material(here: Here) -> vec4<f32> { return drawn(vec2(0.0)) * vec4(more); }";
    for asks in [
        "@group(3) @binding(0) var<uniform> more: f32;",
        "@group(0) @binding(0) var<storage, read> more: f32;",
        "override more: f32 = 1.0;",
    ] {
        let material = Material::new(format!("\n{asks}\n{plain}"));
        assert!(material.problem().is_some_and(|problem| problem.contains("line 2")), "{asks}");
        let shown = screen.show(1.0, |frame| {
            frame.with(material, |frame| frame.draw(circle((32.0, 32.0), 20.0, RED)));
        });
        assert_eq!(rgb(&shown, 32, 32), [255, 0, 0]);
    }
}

#[test]
fn a_material_knows_where_it_is_in_all_that_is_drawn_whichever_way_is_up() {
    let Some(screen) = Screen::new() else { return };
    let down = Material::new("fn material(here: Here) -> vec4<f32> { return vec4(here.within, 0.0, 1.0); }");
    let white = Sheet::new(dot([255; 4]), 1).whole();
    let square = [(0.0, 0.0), (64.0, 0.0), (64.0, 64.0), (0.0, 64.0)];
    for up in [false, true] {
        for which in 0..3 {
            let shown = screen.show(1.0, |frame| {
                frame.camera(if up { Camera::default().y_up() } else { Camera::default() });
                frame.with(down.clone(), |frame| match which {
                    0 => frame.draw(sprite(&white, (32.0, 32.0)).scaled(64.0)),
                    1 => frame.draw(rect(Rect::new(0.0, 0.0, 64.0, 64.0), RED)),
                    _ => frame.draw(polygon(square, RED)),
                });
            });
            let (first, last) = (rgb(&shown, 4, 4), rgb(&shown, 60, 58));
            assert!(first.iter().all(|part| *part < 90), "{first:?} {which} {up}");
            assert!(last[0] > 220 && last[1] > 220, "{last:?} {which} {up}");
        }
    }
}

#[test]
fn there_is_nothing_outside_of_a_sprite_and_a_kept_one_knows_where_it_was_put() {
    let Some(screen) = Screen::new() else { return };
    let away = Material::new("fn material(here: Here) -> vec4<f32> { return drawn(vec2(20.0, 0.0)); }");
    let white = Sheet::new(dot([255; 4]), 1);
    for cell in [white.whole(), white.clone().smooth().whole()] {
        let shown = screen.show(1.0, |frame| {
            frame.with(away.clone(), |frame| frame.draw(sprite(&cell, (32.0, 32.0)).scaled(40.0)));
        });
        assert_eq!([20, 44].map(|x| rgb(&shown, x, 32)[0]), [255, 0]);
    }
    let here =
        Material::new("fn material(here: Here) -> vec4<f32> { return vec4(step(40.0, here.place.x), 0.0, 0.0, 1.0); }");
    let kept = Kept::new(|frame| frame.draw(rect(Rect::new(0.0, 0.0, 10.0, 10.0), GREEN)));
    let shown = screen.show(1.0, |frame| {
        frame.with(here, |frame| [0.0, 50.0].into_iter().for_each(|x| frame.draw(kept.at((x, 0.0)))));
    });
    assert_eq!([5, 55].map(|x| rgb(&shown, x, 5)[0]), [0, 255]);
}

#[test]
fn a_paper_nobody_shows_can_have_more_drawn_in_it_than_the_gpu_takes_at_once() {
    let Some(screen) = Screen::new() else { return };
    let paper = Paper::new(64, 64);
    for _ in 0..1000 {
        paper.draw(|frame| (0..1000).for_each(|_| frame.draw(circle((8.0, 8.0), 4.0, BLUE))));
    }
    paper.draw(|frame| frame.draw(circle((8.0, 8.0), 4.0, RED)));
    let shown = screen.show(1.0, |frame| frame.draw(sprite(&paper.sheet().whole(), (32.0, 32.0))));
    assert_eq!(rgb(&shown, 8, 8), [255, 0, 0]);
}

#[test]
fn what_only_the_gpu_finds_wrong_is_drawn_without_it_too() {
    let Some(screen) = Screen::new() else { return };
    let noisy =
        Material::new("fn moved(place: vec2<f32>) -> vec2<f32> { return place + given(place * 0.01).xy * 0.0; }");
    let large = Material::new(
        "var<private> many: array<vec4<f32>, 100000>;
fn material(here: Here) -> vec4<f32> { many[u32(here.place.x)] = vec4(1.0); return many[u32(here.place.y)]; }",
    );
    let named = Material::new(
        "const LINE = 1.0; // not a fn moved(place)
fn texel() -> f32 { return LINE; }
fn material (here: Here) -> vec4<f32> { return drawn(vec2(0.0)) * texel(); }",
    );
    assert_eq!([&noisy, &named].map(Material::problem), [None, None]);
    for material in [noisy, large, named] {
        let shown = screen.show(1.0, |frame| {
            frame.with(material, |frame| frame.draw(circle((32.0, 32.0), 20.0, RED)));
        });
        assert_eq!(rgb(&shown, 32, 32), [255, 0, 0]);
    }
}

#[test]
fn what_a_material_has_is_found_however_it_is_written() {
    let look = "fn material(here: Here) -> vec4<f32> { return drawn(vec2(0.0)); }";
    for source in [
        format!("const A = 1.0;{look}"),
        format!("fn one() -> f32 {{ return 1.0; }}{look}"),
        format!("/* http://x */ {look}"),
        format!("/* fn moved(place: vec2<f32>) /* within */ fn moved( */ {look}"),
        format!("// fn moved(\n{look}"),
        look.replace("fn material", "fn /* the look */ material"),
    ] {
        assert_eq!(Material::new(source.as_str()).problem(), None, "{source}");
    }
}

#[test]
fn a_paper_shown_as_an_element_and_in_a_scene_is_one_picture() {
    let Some((device, queue)) = headless() else { return };
    let paper = Paper::new(20, 20);
    let scene = Scene::default();
    scene.draw(|frame| frame.draw(sprite(&paper.sheet().whole(), (10.0, 10.0))));
    let shown = |paper: &Paper| {
        let small = element::picture::<()>(paper).size(10, 10);
        row().child(element::picture(paper)).child(small).child(element::picture(&scene).size(20, 20))
    };
    let mut ui = Ui::new(Size::new(60.0, 20.0), shown(&paper));
    let mut renderer = Renderer::new(device, queue, FORMAT);
    let mut look = |paper: &Paper| {
        ui.set_root(shown(paper));
        let commands = ui.display_list();
        renderer.draw_pictures(&commands, 1.0, 1.0 / 60.0);
        let picture = renderer.draw_to_pixmap(&commands, &Fonts::default(), 60, 20, 1.0);
        [(4, 4), (16, 4), (22, 2), (28, 2), (34, 4), (46, 4)].map(|(x, y)| picture.pixel(x, y)[0])
    };
    let half = |x: f32| paper.draw(|frame| frame.draw(rect(Rect::new(x, 0.0, 10.0, 20.0), RED)));
    half(0.0);
    assert_eq!(look(&paper), [255, 0, 255, 0, 255, 0]);
    half(10.0);
    assert_eq!(look(&paper), [255; 6]);
    assert_eq!(look(&paper), [255; 6]);
}

/// Each stroke sends only its own part, and what's there is as if all of it had been sent.
#[test]
fn a_canvas_in_a_scene_and_in_the_interface_keeps_up_with_what_is_drawn_on_it() {
    let Some((device, queue)) = headless() else { return };
    let canvas = Canvas::new(32, 32);
    let scene = Scene::default();
    let screen = Sheet::shown(&canvas, 32, 32);
    scene.draw(|frame| frame.draw(sprite(&screen.whole(), (16.0, 16.0))));
    let shown = || row().child(element::canvas(&canvas)).child(element::picture::<()>(&scene).size(32, 32));
    let mut ui = Ui::new(Size::new(64.0, 32.0), shown());
    let made = || Renderer::new(device.clone(), queue.clone(), FORMAT);
    let look = |renderer: &mut Renderer, ui: &mut Ui<()>| {
        let commands = ui.display_list();
        renderer.draw_pictures(&commands, 1.0, 1.0 / 60.0);
        renderer.draw_to_pixmap(&commands, &Fonts::default(), 64, 32, 1.0)
    };
    let mut kept = made();
    for step in 0..12 {
        let along = step as f32 * 3.0;
        canvas.draw(|painter| {
            painter.line(Point::new(along, 2.0), Point::new(along + 4.0, 29.0), 3.0, RED.with_alpha(0.6));
        });
        canvas.draw(|painter| painter.circle(Point::new(30.0 - along, 20.0), 3.0, Color::WHITE));
        ui.set_root(shown());
        let picture = look(&mut kept, &mut ui);
        let difference = picture.difference(&look(&mut made(), &mut ui), 0);
        assert_eq!(difference.differing, 0, "after {step}: {difference:?}");
        let both = (0..32 * 32).map(|at| (at % 32, at / 32));
        let apart = both.map(|(x, y)| (picture.pixel(x, y), picture.pixel(x + 32, y)));
        assert!(apart.into_iter().all(|(one, two)| one.iter().zip(two).all(|(one, two)| one.abs_diff(two) < 4)));
    }
}

#[test]
fn a_canvas_is_shown_whole_whatever_size_is_asked_for() {
    let canvas = Canvas::new(64, 64);
    canvas.draw(|painter| {
        painter.clear(RED);
        painter.rect(Rect::new(32.0, 0.0, 32.0, 64.0), 0.0, Color::WHITE);
    });
    let Some(screen) = Screen::new() else { return };
    for side in [32, 128] {
        let whole = Sheet::shown(&canvas, side, side).whole();
        let shown = screen.show(1.0, |frame| frame.draw(sprite(&whole, (32.0, 32.0)).sized(64.0, 64.0)));
        assert!(shown.pixel(8, 32)[1] < 20 && shown.pixel(56, 32)[1] > 235);
    }
}

/// What shows on the sprite is what's pressed there, however it's turned.
#[test]
fn what_is_on_a_panel_is_pressed_where_its_sprite_is() {
    let Some((device, queue)) = headless() else { return };
    let screen = Panel::new(40, 20);
    let (scene, sheet) = (Scene::default(), Sheet::shown(&screen, 1, 1).per_unit(2.0));
    let button = || {
        column()
            .absolute()
            .margin(Insets { left: 20.0, ..Insets::ZERO })
            .size(20, 20)
            .background(RED)
            .on_press("pressed")
    };
    let on = column().fill().background(BLUE).on_press("beside").child(button());
    let page = stack().fill().child(element::picture(&scene).fill()).child(element::panel(&screen).child(on));
    let mut ui = Ui::new(Size::new(64.0, 64.0), page);
    let mut renderer = Renderer::new(device, queue, FORMAT);
    let shown = || sprite(&sheet.whole(), (0.0, 0.0));
    let camera = Camera::seeing(64.0).toward((0.0, 0.0));
    let kept = Kept::new(|frame| frame.draw(shown().turned(2.5)));
    let scenes: [&dyn Fn(&mut Frame); 7] = [
        &|frame| {
            frame.draw(circle((-20.0, -20.0), 3.0, GREEN));
            frame.draw(shown());
        },
        &|frame| frame.draw(shown().turned(0.7).flipped(true)),
        &|frame| {
            frame.camera(camera.y_up().turned(0.4));
            frame.draw(shown().standing().turned(0.3));
        },
        &|frame| {
            frame.camera(Camera::seeing(40.0).toward((5.0, 3.0)));
            frame.draw(kept.at((4.0, 6.0)));
        },
        &|frame| frame.draw(sprite(&sheet.part(20, 0, 40, 40), (0.0, 0.0)).turned(0.4)),
        &|frame| frame.clipped(Rect::new(-12.0, -6.0, 24.0, 9.0), |frame| frame.draw(shown())),
        &|frame| {
            frame.layer(1);
            frame.draw(shown());
            frame.layer(0);
            frame.draw(shown().scaled(3.0));
        },
    ];
    for (at, draw) in scenes.iter().enumerate() {
        scene.draw(|frame| {
            frame.camera(camera);
            draw(frame);
        });
        let commands = ui.display_list();
        renderer.draw_pictures(&commands, 1.0, 1.0 / 60.0);
        let picture = renderer.draw_to_pixmap(&commands, &Fonts::default(), 64, 64, 1.0);
        let (mut found, mut pressed) = ([0; 2], 0);
        for (x, y) in (0..64).step_by(3).flat_map(|y| (0..64).step_by(3).map(move |x| (x, y))) {
            let wanted = match picture.pixel(x, y) {
                [255, 0, 0, 255] => "pressed",
                [0, 0, 255, 255] => "beside",
                [_, _, _, 0] => {
                    let place = Point::new(x as f32 + 0.5, y as f32 + 0.5);
                    assert!(ui.click(place).messages.is_empty(), "scene {at} has nothing at {x}, {y}");
                    continue;
                }
                _ => continue,
            };
            found[usize::from(wanted == "beside")] += 1;
            let place = Point::new(x as f32 + 0.5, y as f32 + 0.5);
            let over = ui.click(place).messages;
            // Of one that's seen twice, the one in front is what's pressed.
            if at < 6 || !over.is_empty() {
                assert_eq!(over, [wanted], "scene {at} at {x}, {y}");
                pressed += 1;
            }
        }
        assert!(found.iter().all(|count| *count > 5) && pressed > 10, "scene {at} shows {found:?}, {pressed} pressed");
    }
}
