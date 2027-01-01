//! How long ten thousand sprites take the CPU: `cargo run --release -p guipui-2d --example speed`.

use std::time::{Duration, Instant};

use guipui::geometry::Size;
use guipui::paint::image::Pixmap;
use guipui_2d::frame::Frame;
use guipui_2d::kept::Kept;
use guipui_2d::sheet::{Sheet, sprite};
use guipui_wgpu::draws::{FORMAT, Gpu, Place, Shared};
use guipui_wgpu::headless;

type Way<'way> = (&'way str, &'way dyn Fn(&mut Frame));

const COUNT: u32 = 10_000;
const FRAMES: u32 = 300;

fn main() {
    let Some((device, queue)) = headless() else { return println!("There's no GPU") };
    let (width, height, shared) = (1920, 1080, Shared::default());
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let gpu = Gpu::new(&device, &queue, &shared);
    let place = Place::new(&target, width, height, 1.0);
    let sheets = [0, 1].map(|_| Sheet::new(Pixmap::picture(64, 64, vec![255; 64 * 64 * 4]), 16));
    let all = |frame: &mut Frame, mixed: bool, layered: bool| {
        for at in 0..COUNT {
            let cell = sheets[usize::from(mixed && at % 20 > 9)].cell(at % 4, at / 4 % 4);
            if layered {
                frame.layer((at % 50) as i32);
            }
            let (x, y) = ((at * 37 % 1920) as f32, (at * 91 % 1080) as f32);
            frame.draw(sprite(&cell, (x, y)).turned(at as f32).flipped(at % 2 == 0));
        }
    };
    let kept = Kept::new(|frame| all(frame, false, false));
    let one = Kept::new(|frame| frame.draw(sprite(&sheets[0].cell(0, 0), (0.0, 0.0))));
    let ways: [Way; 5] = [
        ("one sheet", &|frame| all(frame, false, false)),
        ("two sheets, by turns of ten", &|frame| all(frame, true, false)),
        ("fifty layers", &|frame| all(frame, false, true)),
        ("one kept, in as many places", &|frame| (0..COUNT).for_each(|at| frame.draw(one.at((at as f32 * 0.1, 0.0))))),
        ("kept", &|frame| frame.draw(&kept)),
    ];
    for (name, draw) in ways {
        let mut took: Vec<[Duration; 2]> = (0..FRAMES)
            .map(|_| {
                let began = Instant::now();
                let mut frame = Frame::new(Size::new(width as f32, height as f32), 1.0);
                draw(&mut frame);
                let recorded = began.elapsed();
                frame.paint(&gpu, &place);
                let whole = began.elapsed();
                device.poll(wgpu::PollType::wait_indefinitely()).expect("the GPU finishes");
                [recorded, whole]
            })
            .collect();
        took.sort_by_key(|[_, whole]| *whole);
        let [recorded, whole] = took[took.len() / 2];
        println!("{name}: {whole:.2?}, {recorded:.2?} of it to say what's drawn");
    }
}
