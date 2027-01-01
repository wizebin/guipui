//! What a frame costs the CPU, and the CPU and GPU together, with pictures of each kind in it:
//! `cargo run --release -p guipui-2d --example pictures`.

use std::time::{Duration, Instant};

use glam::Vec3;
use guipui::element::{Element, canvas, column, stack, wrap};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::Color;
use guipui::paint::canvas::Canvas;
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_2d::frame::Frame;
use guipui_2d::paper::Paper;
use guipui_2d::scene::{drawn, icon};
use guipui_2d::shape::circle;
use guipui_2d::sheet::{Cell, sprite};
use guipui_model::mesh::Mesh;
use guipui_model::model::Model;
use guipui_model::scene::{Camera, Placed, Scene};
use guipui_model::stage::Stage;
use guipui_wgpu::draws::{FORMAT, Gpu, Place, raw};
use guipui_wgpu::{Drawing, Renderer, headless};

const ROOM: Size = Size::new(1920.0, 1080.0);
const FRAMES: usize = 150;
const ROUNDS: usize = 12;
const WARM: usize = 20;
const INK: Color = Color::srgb(0.9, 0.3, 0.2);

type Case = (&'static str, Box<dyn FnMut(usize) -> Element<()>>);

struct World {
    stage: Stage,
    block: Model,
    ball: Model,
}

fn crowded(frame: &mut Frame, (shown, at): &(Cell, usize)) {
    for place in 0..10_000 {
        frame.draw(sprite(shown, (((place * 7 + at) % 1900) as f32, (place * 3 % 1000) as f32)));
    }
}

fn dot(frame: &mut Frame, at: &usize) {
    frame.background(Color::BLACK);
    frame.draw(circle((20.0 + (*at % 40) as f32, 20.0), 10.0, INK));
}

fn world(at: &usize, gpu: &Gpu, place: &Place) -> bool {
    let mut world = gpu.shared(|device, queue| World {
        stage: Stage::new(device, queue, FORMAT),
        block: Mesh::default().block(Vec3::splat(-0.5), Vec3::splat(0.5), Color::WHITE).into(),
        ball: Mesh::default().ball(Vec3::ZERO, 0.5, INK).into(),
    });
    let World { stage, block, ball } = &mut *world;
    let models: Vec<Placed> = (0..400)
        .map(|one| {
            let model = if one % 2 == 0 { &*block } else { &*ball };
            Placed::new(model, model.rest()).at(Vec3::new(
                (one % 20) as f32 * 1.5 - 15.0,
                0.0,
                (one / 20) as f32 * -1.5,
            ))
        })
        .collect();
    let turn = *at as f32 * 0.01;
    let camera = Camera::new(Vec3::new(turn.sin() * 20.0, 8.0, 12.0), Vec3::new(0.0, 0.0, -10.0));
    stage.draw_scene(place.target, (place.width, place.height), &Scene::new(camera, &models));
    false
}

fn cases() -> Vec<Case> {
    let boxes = |_: usize| wrap().gap(4).children((0..100).map(|_| column().size(80, 80).background(INK)));
    let resting =
        |_: usize| wrap().gap(4).children((0..100).map(|one: usize| column().size(80, 80).child(drawn(one, dot))));
    let moving = |at: usize| {
        let each = |one: usize| column().size(80, 80).child(drawn(if one == 0 { 100 + at } else { one }, dot));
        wrap().gap(4).children((0..100).map(each))
    };
    let (kept, large) = (Canvas::new(1024, 1024), Canvas::new(1024, 1024));
    let resting_canvas = move |_: usize| canvas(&kept).size(1024, 1024);
    let painting = move |at: usize| {
        let place = Point::new((at * 7 % 1000) as f32, (at * 3 % 1000) as f32);
        large.draw(|painter| painter.circle(place, 8.0, INK));
        canvas(&large).size(1024, 1024)
    };
    let crossed = Canvas::new(1024, 1024);
    let crossing = move |at: usize| {
        (0..20).for_each(|one| {
            let along = ((at * 7 + one * 50) % 1000) as f32;
            crossed.draw(|painter| painter.rect(Rect::new(along, along, 2.0, 2.0), 0.0, INK));
            crossed.draw(|painter| painter.rect(Rect::new(0.0, along, 1024.0, 1.0), 0.0, INK));
        });
        canvas(&crossed).size(1024, 1024)
    };
    let wiped = Canvas::new(1024, 1024);
    let wiping = move |_: usize| {
        (0..3).for_each(|_| wiped.draw(|painter| painter.clear(INK)));
        canvas(&wiped).size(1024, 1024)
    };
    let paper = Paper::new(1024, 1024);
    let papered = move |at: usize| {
        paper.draw(|frame| frame.draw(circle(((at * 7 % 1000) as f32, (at * 3 % 1000) as f32), 8.0, INK)));
        column().size(1024, 1024).child(icon(&paper.sheet().whole()))
    };
    let sheet = Paper::new(64, 64);
    sheet.draw(|frame| frame.draw(circle((32.0, 32.0), 30.0, INK)));
    let crowd = move |at: usize| stack().fill().child(drawn((sheet.sheet().whole(), at), crowded));
    vec![
        ("100 plain boxes", Box::new(boxes)),
        ("100 scenes that rest", Box::new(resting)),
        ("100 scenes, one of them moving", Box::new(moving)),
        ("a canvas of 1024 that rests", Box::new(resting_canvas)),
        ("a stroke a frame on a canvas of 1024", Box::new(painting)),
        ("twenty lines right across it", Box::new(crossing)),
        ("all of it cleared", Box::new(wiping)),
        ("a stroke a frame on a paper of 1024", Box::new(papered)),
        ("10,000 sprites from a paper", Box::new(crowd)),
        ("a world of 400 models", Box::new(|at| stack().fill().child(raw(at, world)))),
    ]
}

fn middle(mut all: Vec<Duration>) -> f64 {
    all.sort_unstable();
    all[all.len() / 2].as_secs_f64() * 1000.0
}

fn main() {
    let Some((device, queue)) = headless() else { return println!("There's no GPU") };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: ROOM.width as u32, height: ROOM.height as u32, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let fonts = Fonts::default();
    println!("{:<40} {:>9} {:>14}", "milliseconds a frame", "CPU", "CPU and GPU");
    let mut cases = cases();
    let mut best = vec![[f64::INFINITY; 2]; cases.len()];
    // A processor changes its speed as it likes, so each has several turns and its best one counts.
    for _ in 0..ROUNDS {
        for ((_, shown), best) in cases.iter_mut().zip(&mut best) {
            let mut renderer = Renderer::new(device.clone(), queue.clone(), FORMAT);
            let mut ui = Ui::new(ROOM, shown(0));
            let (mut cpu, mut both) = (Vec::new(), Vec::new());
            for at in 1..=FRAMES + WARM {
                let began = Instant::now();
                ui.set_root(shown(at));
                let commands = ui.display_list();
                renderer.draw_pictures(&commands, 1.0, 1.0 / 60.0);
                let (width, height, clear) = (ROOM.width as u32, ROOM.height as u32, Some(Color::BLACK));
                let drawing = Drawing { commands: &commands, fonts: &fonts, width, height, scale: 1.0, clear };
                renderer.draw(&target, &drawing);
                let said = began.elapsed();
                device.poll(wgpu::PollType::wait_indefinitely()).expect("the GPU finishes");
                if at > WARM {
                    cpu.push(said);
                    both.push(began.elapsed());
                }
            }
            *best = [best[0].min(middle(cpu)), best[1].min(middle(both))];
        }
    }
    for ((name, _), [cpu, both]) in cases.iter().zip(best) {
        println!("{name:<40} {cpu:>9.3} {both:>14.3}");
    }
}
