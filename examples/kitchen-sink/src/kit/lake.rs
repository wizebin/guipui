//! A shore, and a lake that shows it upside down. Programs of our own draw the water and have the reeds lean.

use std::sync::LazyLock;

use guipui::geometry::{Point, Rect};
use guipui::paint::Color;
use guipui::paint::image::Pixmap;
use guipui_2d::camera::Camera;
use guipui_2d::frame::Frame;
use guipui_2d::material::Material;
use guipui_2d::scene;
use guipui_2d::shape::{area, circle, polygon, rect};
use guipui_2d::sheet::{Cell, Sheet, sprite};

const WIDE: f32 = 1200.0;
const TALL: f32 = 180.0;

/// The values are the time and how rough it is.
static WATER: LazyLock<Material> = LazyLock::new(|| {
    Material::new(
        "
fn material(here: Here) -> vec4<f32> {
    let time = view.values[0].x;
    let rough = view.values[0].y;
    let waves = sin(here.place.y * 0.45 - time * 2.0) + sin(here.place.y * 0.17 + here.place.x * 0.03 + time * 1.3);
    let over = vec2(here.within.x + waves * rough * (0.002 + here.within.y * 0.012), 1.0 - here.within.y);
    return mix(given(over), drawn(vec2(0.0)), 0.25 + here.within.y * 0.35);
}",
    )
});

/// The values are the time and how much wind there is. Their roots stay where they are.
static LEANS: LazyLock<Material> = LazyLock::new(|| {
    Material::new(
        "
fn material(here: Here) -> vec4<f32> {
    let high = max(330.0 - here.place.y, 0.0) / 90.0;
    let gust = sin(view.values[0].x * 2.1 + here.place.x * 0.02) + 0.6;
    return drawn(vec2(-gust * high * high * view.values[0].y * 14.0, 0.0));
}",
    )
});

/// With room beside it to lean into, as nothing is drawn outside of a sprite.
static REED: LazyLock<Cell> = LazyLock::new(|| {
    let (wide, tall) = (40, 16);
    let texel = |at: u32| if (at % wide).abs_diff(wide / 2) * 8 <= at / wide { [255; 4] } else { [0; 4] };
    Sheet::new(Pixmap::picture(wide, tall, (0..wide * tall).flat_map(texel).collect()), 1).smooth().whole()
});

static SHORE: LazyLock<Sheet> =
    LazyLock::new(|| Sheet::shown(scene::picture((), draw_shore), WIDE as u32, TALL as u32));

fn draw_shore(frame: &mut Frame, _: &()) {
    frame.background(Color::srgb(0.98, 0.72, 0.55));
    frame.draw(circle((740.0, 92.0), 34.0, Color::srgb(1.0, 0.93, 0.75)));
    let hills = |high: f32, wide: f32, by: f32| {
        (0..=(WIDE / 10.0) as u32)
            .map(move |at| at as f32 * 10.0)
            .map(move |x| Point::new(x, high - ((x + by) / wide).sin() * 22.0))
    };
    frame.draw(area(hills(112.0, 70.0, 0.0), TALL, Color::srgb(0.72, 0.5, 0.58)));
    frame.draw(area(hills(146.0, 46.0, 90.0), TALL, Color::srgb(0.42, 0.34, 0.5)));
    let across = (frame.time() * 14.0 + 420.0).rem_euclid(WIDE + 80.0) - 40.0;
    let at = |x: f32, y: f32| (across + x, TALL + y);
    frame.draw(polygon([at(2.0, -12.0), at(2.0, -52.0), at(26.0, -14.0)], Color::WHITE));
    frame.draw(polygon(
        [at(-24.0, -10.0), at(28.0, -10.0), at(18.0, 0.0), at(-16.0, 0.0)],
        Color::srgb(0.55, 0.25, 0.22),
    ));
    frame.again();
}

pub fn draw_lake(frame: &mut Frame, wind: &f32) {
    frame.camera(Camera::seeing(TALL * 2.0).toward((WIDE * 0.5, TALL)));
    frame.background(Color::srgb(0.15, 0.25, 0.38));
    let time = frame.time();
    frame.draw(sprite(&SHORE.whole(), (WIDE * 0.5, TALL * 0.5)));
    frame.with(WATER.picture(&SHORE).values(&[time, 0.2 + wind]), |frame| {
        frame.draw(rect(Rect::new(0.0, TALL, WIDE, TALL), Color::srgb(0.15, 0.25, 0.38)));
    });
    frame.with(LEANS.values(&[time, *wind]), |frame| {
        for reed in 0..50 {
            let (x, tall) =
                (24.0 + reed as f32 * 23.0 + (reed as f32 * 7.3).sin() * 9.0, 50.0 + (reed as f32 * 3.7).sin() * 24.0);
            let green = Color::srgb(0.12, 0.22 + (reed % 4) as f32 * 0.03, 0.2);
            frame.draw(sprite(&REED, (x, 330.0)).standing().sized(40.0, tall).tinted(green));
        }
    });
    frame.again();
}
