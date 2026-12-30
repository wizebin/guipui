use std::f32::consts::PI;
use std::sync::Arc;

use glam::{Mat4, Vec2, Vec3};
use guipui::element::{Element, viewport};
use guipui::geometry::Size;
use guipui::paint::Color;
use guipui::paint::image::{ImageId, Pixmap};
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_model::light::{Fog, Lamp, Reach, Shadows, Sky, Sun};
use guipui_model::mesh::{Mesh, Surface};
use guipui_model::model::Model;
use guipui_model::picture::Picture;
use guipui_model::scene::{Camera, Lens, Placed, Scene};
use guipui_model::stage::{SAMPLES, Stage};
use guipui_wgpu::{Renderer, headless};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const SIDE: u32 = 200;
const RED: Color = Color::srgb(0.9, 0.05, 0.05);

fn drawn(scenes: &[Scene]) -> Option<Pixmap> {
    drawn_with(SAMPLES, scenes)
}

fn drawn_with(samples: u32, scenes: &[Scene]) -> Option<Pixmap> {
    let (device, queue) = headless()?;
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: SIDE, height: SIDE, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let mut stage = Stage::with_samples(&device, &queue, FORMAT, samples);
    for scene in scenes {
        stage.draw_scene(&device, &queue, &target, (SIDE, SIDE), scene);
    }
    let mut renderer = Renderer::new(device, queue, FORMAT);
    renderer.set_texture(ImageId(1), target);
    let root: Element<()> = viewport(ImageId(1));
    let commands = Ui::new(Size::new(SIDE as f32, SIDE as f32), root).display_list();
    Some(renderer.draw_to_pixmap(&commands, &Fonts::new(), SIDE, SIDE, 1.0))
}

fn cube(surface: impl Into<Surface>) -> Model {
    Model::from(Mesh::default().block(Vec3::new(-0.5, 0.0, -0.5), Vec3::new(0.5, 1.0, 0.5), surface))
}

/// From above, seeing ten across, with x to the right and z down.
fn above() -> Camera {
    let camera = Camera::new(Vec3::Y * 20.0, Vec3::ZERO).lens(Lens::Flat(10.0));
    Camera { up: Vec3::NEG_Z, ..camera }
}

fn at(picture: &Pixmap, place: Vec3) -> [u8; 4] {
    let point = above().on_screen(place, Vec2::splat(SIDE as f32)).unwrap();
    picture.pixel(point.x as u32, point.y as u32)
}

fn is_red([red, green, blue, _]: [u8; 4]) -> bool {
    red > 90 && red.saturating_sub(60) > green.max(blue)
}

#[test]
fn many_stand_where_they_were_put_in_their_own_tints() {
    let (white, red) = (cube(Color::WHITE), cube(RED));
    let blue = Color::srgb(0.1, 0.1, 1.0);
    let models = [
        Placed::new(&white, white.rest()).at(Vec3::new(-3.0, 0.0, -3.0)).tinted(blue),
        Placed::new(&red, red.rest()).at(Vec3::new(3.0, 0.0, -3.0)),
        Placed::new(&white, white.rest()).at(Vec3::new(3.0, 0.0, 3.0)).tinted(RED),
        Placed::new(&red, red.rest()).at(Vec3::new(-3.0, 0.0, 3.0)).sized(3.0),
        Placed::new(&red, red.rest()).at(Vec3::new(300.0, 0.0, 0.0)),
    ];
    let Some(picture) = drawn(&[Scene::new(above(), &models)]) else { return };
    let [red, _, blue, _] = at(&picture, Vec3::new(-3.0, 1.0, -3.0));
    assert!(blue > red + 60, "the first is blue");
    assert!(is_red(at(&picture, Vec3::new(3.0, 1.0, -3.0))));
    assert!(is_red(at(&picture, Vec3::new(3.0, 1.0, 3.0))));
    assert!(is_red(at(&picture, Vec3::new(-4.2, 3.0, 4.2))), "three times the size");
    assert_eq!(at(&picture, Vec3::ZERO), [0, 0, 0, 255]);
}

#[test]
fn a_crowd_with_more_bones_than_a_shader_could_hold_is_all_there() {
    let red = cube(RED);
    let place = |index: usize| Vec3::new((index % 40) as f32 * 0.24 - 4.7, 0.0, (index / 40) as f32 * 0.24 - 4.7);
    let models: Vec<Placed> =
        (0..1600).map(|index| Placed::new(&red, red.rest()).at(place(index)).sized(0.2)).collect();
    let Some(picture) = drawn(&[Scene::new(above(), &models[..1]), Scene::new(above(), &models)]) else { return };
    let missing = (0..1600).filter(|index| !is_red(at(&picture, place(*index) + Vec3::Y * 0.2))).count();
    assert_eq!(missing, 0);
}

#[test]
fn what_is_see_through_shows_what_is_behind_it() {
    let (red, white) = (cube(RED), cube(Color::WHITE));
    let glass = cube(Color::srgb(0.1, 0.1, 1.0).with_alpha(0.4));
    let models = [
        Placed::new(&glass, glass.rest()).at(Vec3::new(-2.0, 2.0, 0.0)),
        Placed::new(&white, white.rest()).at(Vec3::new(2.0, 2.0, 0.0)).tinted(Color::WHITE.with_alpha(0.3)),
        Placed::new(&red, red.rest()).at(Vec3::new(-2.0, 0.0, 0.0)),
        Placed::new(&red, red.rest()).at(Vec3::new(2.0, 0.0, 0.0)),
    ];
    let Some(picture) = drawn(&[Scene::new(above(), &models)]) else { return };
    let [red, _, blue, _] = at(&picture, Vec3::new(-2.0, 3.0, 0.0));
    assert!(red > 60 && blue > 60, "both the red and the blue over it: {red} {blue}");
    let [red, green, ..] = at(&picture, Vec3::new(2.0, 3.0, 0.0));
    assert!(red > green + 20 && green > 60, "a faded one lets the red through: {red} {green}");
}

fn slab(top: f32) -> Model {
    Model::from(Mesh::default().block(Vec3::new(-9.0, top - 1.0, -9.0), Vec3::new(9.0, top, 9.0), Color::WHITE))
}

#[test]
fn a_shadow_falls_away_from_the_light_unless_it_was_turned_off() {
    let red = cube(RED);
    let post = Placed::new(&red, red.rest()).sized(2.0);
    let sun = Sun { toward: Vec3::new(-1.0, 1.0, 0.0), ..Sun::default() };
    // The flat kind falls a little over the ground, or neither would be nearer.
    for (shadows, top) in [(Shadows::Ground(0.0), -0.01), (Shadows::Everywhere(Reach::default()), 0.0)] {
        let ground = slab(top);
        let ground = Placed::new(&ground, ground.rest()).shadowless();
        let scene = |models| Scene { sun, shadows, ..Scene::new(above(), models) };
        let (with, without) = ([ground, post], [ground, post.shadowless()]);
        let Some(shaded) = drawn(&[scene(&with)]) else { return };
        let plain = drawn(&[scene(&without)]).unwrap();
        let beside = Vec3::new(2.0, 0.0, 0.0);
        assert!(at(&shaded, beside)[0] + 20 < at(&plain, beside)[0], "{shadows:?}");
        assert_eq!(at(&shaded, -beside), at(&plain, -beside), "{shadows:?}");
    }
}

#[test]
fn a_shadow_falls_on_what_stands_in_it_and_nothing_shades_itself() {
    let (ground, white) = (slab(0.0), cube(Color::WHITE));
    let sun = Sun { toward: Vec3::new(-1.0, 1.0, 0.0), ..Sun::default() };
    let placed = |x: f32, size: f32| Placed::new(&white, white.rest()).at(Vec3::X * x).sized(size);
    let alone = [Placed::new(&ground, ground.rest()), placed(2.0, 1.0)];
    let shaded = [alone[0], alone[1], placed(-0.5, 3.0)];
    let scene = |models| Scene { sun, ..Scene::new(above(), models) };
    let Some(lit) = drawn(&[scene(&alone)]) else { return };
    let shaded = drawn(&[scene(&shaded)]).unwrap();
    let top = Vec3::new(2.0, 1.0, 0.0);
    assert!(at(&shaded, top)[0] + 40 < at(&lit, top)[0], "{:?} {:?}", at(&shaded, top), at(&lit, top));
    let open = |step: i32| at(&lit, Vec3::new(-4.5 + step as f32 * 0.05, 0.0, -3.0));
    assert!((0..180).all(|step| open(step) == open(0)), "level ground is as bright all over");
}

#[test]
fn a_lamp_lights_what_it_reaches_in_its_own_colour() {
    let ground = slab(0.0);
    let models = [Placed::new(&ground, ground.rest())];
    let night = Scene {
        sun: Sun { strength: 0.0, ..Sun::default() },
        sky: Sky { strength: 0.1, ..Sky::default() },
        ..Scene::new(above(), &models)
    };
    let far = |index: usize| Vec3::new(900.0 + index as f32, 0.0, 0.0);
    let lamp = |place| Lamp { place, color: RED, strength: 3.0, reach: 3.0 };
    // More than are lit at once, with the one that matters last.
    let lamps: Vec<Lamp> = (0..100).map(far).chain([Vec3::new(-2.0, 1.0, 0.0)]).map(lamp).collect();
    let Some(picture) = drawn(&[Scene { lamps: &lamps, ..night }]) else { return };
    let dark = drawn(&[night]).unwrap();
    assert!(is_red(at(&picture, Vec3::new(-2.0, 0.0, 0.0))));
    assert_eq!(at(&picture, Vec3::X * 2.0), at(&dark, Vec3::X * 2.0));
}

#[test]
fn fog_hides_what_is_far_but_not_what_it_leaves_alone() {
    let (red, blue) = (cube(RED), Color::srgb(0.1, 0.1, 1.0));
    let place = |x: f32, y: f32| Placed::new(&red, red.rest()).at(Vec3::new(x, y, 0.0));
    let models = [place(-3.0, 0.0), place(0.0, 12.0), place(3.0, 0.0).fogless()];
    for lens in [Lens::Flat(10.0), Lens::Deep(0.6)] {
        let camera = above().lens(lens);
        let fog = Some(Fog { color: blue, start: 10.0, end: 18.0 });
        let Some(picture) = drawn(&[Scene { fog, ..Scene::new(camera, &models) }]) else { return };
        let at = |place: Vec3| {
            let point = camera.on_screen(place, Vec2::splat(SIDE as f32)).unwrap();
            picture.pixel(point.x as u32, point.y as u32)
        };
        let [red, _, blue, _] = at(Vec3::new(-3.0, 1.0, 0.0));
        assert!(blue > 200 && red < 120, "{lens:?}: {red} {blue}");
        assert!(is_red(at(Vec3::new(0.0, 13.0, 0.0))) && is_red(at(Vec3::new(3.0, 1.0, 0.0))), "{lens:?}");
    }
}

fn tile(picture: &Arc<Picture>, surface: impl Into<Surface>) -> Model {
    let corners = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)].map(|(x, z)| Vec3::new(x, 0.0, z));
    Model::from(Mesh::default().face(&corners, surface).pictured(picture))
}

#[test]
fn a_picture_is_the_right_way_up_and_has_holes_where_it_is_clear() {
    let (red, blue) = ([230, 10, 10, 255], [10, 10, 255, 255]);
    let picture = Arc::new(Picture::new(2, 2, [red, blue, [0; 4], red].concat()).sharp());
    let tile = tile(&picture, Color::WHITE);
    let sees = Placed::new(&tile, tile.rest()).at(Vec3::Y * 2.0);
    let white = slab(0.0);
    let models = [sees, Placed::new(&white, white.rest())];
    let sun = Sun { toward: Vec3::new(-1.0, 1.0, 0.0), ..Sun::default() };
    let Some(picture) = drawn(&[Scene { sun, ..Scene::new(above(), &models) }]) else { return };
    assert!(is_red(at(&picture, Vec3::new(-0.5, 2.0, -0.5))), "its top left");
    let [red, _, blue, _] = at(&picture, Vec3::new(0.5, 2.0, -0.5));
    assert!(blue > red + 60, "its top right");
    let ground = |x: f32, z: f32| at(&picture, Vec3::new(x, 0.0, z))[0];
    assert!(ground(-0.5, 0.5) > ground(1.5, -0.5) + 30, "light comes through the hole in its shadow");
    assert!(ground(1.5, 0.5).abs_diff(ground(4.0, 0.5)) < 6, "and falls here");
}

#[test]
fn bumps_lean_the_way_they_were_painted_however_it_is_turned() {
    let towards_right = Arc::new(Picture::new(1, 1, vec![255; 4]).bumps(vec![218, 128, 218, 255]));
    let tile = tile(&towards_right, Color::WHITE);
    let sun = Sun { toward: Vec3::new(1.0, 0.4, 0.0), ..Sun::default() };
    let placed = |x: f32| Placed::new(&tile, tile.rest()).at(Vec3::X * x);
    let models = [placed(-3.0), placed(3.0).turned(PI)];
    let Some(picture) = drawn(&[Scene { sun, shadows: Shadows::None, ..Scene::new(above(), &models) }]) else {
        return;
    };
    let [toward, back] = [-3.0, 3.0].map(|x| at(&picture, Vec3::X * x)[0]);
    assert!(toward > back + 40, "{toward} {back}");
}

#[test]
fn light_is_added_and_what_is_unlit_keeps_its_colour() {
    let dim = Color::srgb(0.3, 0.3, 0.3);
    let unlit = Surface { unlit: true, ..dim.into() };
    let (red, plain) = (cube(RED), cube(unlit));
    let beam = cube(Surface { adds: true, unlit: true, ..Color::srgb(0.0, 0.0, 0.8).into() });
    let models = [
        Placed::new(&beam, beam.rest()).at(Vec3::Y * 2.0),
        Placed::new(&red, red.rest()),
        Placed::new(&plain, plain.rest()).at(Vec3::X * 3.0),
    ];
    let Some(picture) = drawn(&[Scene::new(above(), &models)]) else { return };
    let [red, green, blue, _] = at(&picture, Vec3::Y * 3.0);
    assert!(red > 200 && blue > 180 && green < 130, "{red} {green} {blue}");
    let [seen, ..] = at(&picture, Vec3::new(3.0, 1.0, 0.0));
    assert!(seen.abs_diff(77) < 3, "{seen}");
}

#[test]
fn one_that_is_cut_shows_what_was_under_its_roof() {
    let (house, red) = (cube(Color::WHITE), cube(RED));
    let whole = Placed::new(&house, house.rest()).sized(4.0);
    let within = Placed::new(&red, red.rest());
    let Some(shut) = drawn(&[Scene::new(above(), &[whole, within])]) else { return };
    let open = drawn(&[Scene::new(above(), &[whole.cut(2.0), within])]).unwrap();
    assert!(!is_red(at(&shut, Vec3::Y * 4.0)));
    assert!(is_red(at(&open, Vec3::Y)), "{:?}", at(&open, Vec3::Y));
    let [inside, ..] = at(&open, Vec3::new(1.5, 0.0, 1.5));
    assert!((60..170).contains(&inside), "its floor from inside is dark: {inside}");
}

#[test]
fn an_outline_shows_only_where_something_else_hides_it() {
    let (wall, body) = (slab(3.0), cube(Color::WHITE));
    let blue = Color::srgb(0.1, 0.1, 1.0);
    let wall = Placed::new(&wall, wall.rest()).at(Vec3::X * -9.5);
    let long = Placed::new(&body, body.rest()).outlined(blue);
    let long = Placed { size: Vec3::new(6.0, 1.0, 2.0), ..long };
    for samples in [1, SAMPLES] {
        let Some(picture) = drawn_with(samples, &[Scene::new(above(), &[wall, long])]) else { return };
        let bluer = |x: f32| {
            let [red, _, blue, _] = at(&picture, Vec3::new(x, 1.0, 0.0));
            i32::from(blue) - i32::from(red)
        };
        assert!(bluer(-2.0) > bluer(-4.0) + 10, "seen through the wall: {} {}", bluer(-2.0), bluer(-4.0));
        assert!(bluer(1.0) < 20, "and as it is beside it: {}", bluer(1.0));
    }
}

#[test]
fn a_picture_always_faces_the_camera() {
    let picture = Arc::new(Picture::new(1, 1, vec![230, 10, 10, 255]));
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(x, y)| Vec3::new(x, y, 0.0));
    let surface = Surface { unlit: true, ..Color::WHITE.into() };
    let sprite = Model::from(Mesh::default().face(&corners, surface).pictured(&picture));
    let turned = Placed { turn: above().facing(), ..Placed::new(&sprite, sprite.rest()) };
    let Some(seen) = drawn(&[Scene::new(above(), &[turned])]) else { return };
    assert!(is_red(at(&seen, Vec3::new(0.9, 0.0, 0.9))) && is_red(at(&seen, Vec3::new(-0.9, 0.0, -0.9))));
}

#[test]
fn a_point_of_the_picture_is_found_on_the_ground() {
    let size = Vec2::new(300.0, 200.0);
    for lens in [Lens::Deep(0.9), Lens::Flat(12.0)] {
        let camera = Camera::new(Vec3::new(4.0, 9.0, 11.0), Vec3::new(1.0, 0.0, 0.0)).lens(lens);
        let place = Vec3::new(2.5, 0.5, -1.0);
        let found = camera.on_ground(camera.on_screen(place, size).unwrap(), size, 0.5).unwrap();
        assert!(found.distance(place) < 0.01, "{found} with {lens:?}");
    }
    let level = Camera::new(Vec3::Y, Vec3::new(0.0, 1.0, -5.0));
    assert_eq!(level.on_ground(Vec2::new(150.0, 20.0), size, 0.0), None, "the sky");
    assert_eq!(level.on_screen(Vec3::new(0.0, 1.0, 5.0), size), None, "behind it");
}

#[test]
fn shapes_face_outward_even_when_mirrored() {
    let shapes = Mesh::default()
        .block(Vec3::splat(-0.5), Vec3::splat(0.5), RED)
        .pillar(Vec3::X * 3.0, 1.0, (0.5, 0.5), 8, RED)
        .pillar(Vec3::X * -3.0, 1.0, (0.5, 0.0), 8, RED)
        .with(Mesh::default().ball(Vec3::Z * 3.0, 0.5, RED).moved(Mat4::from_scale(Vec3::new(-1.0, 1.0, 1.0))));
    let model = Model::from(shapes);
    let models = [Placed::new(&model, model.rest())];
    let Some(picture) = drawn(&[Scene::new(above(), &models)]) else { return };
    for place in [Vec3::ZERO, Vec3::X * 3.0, Vec3::new(-3.1, 0.0, 0.1), Vec3::Z * 3.0] {
        assert!(is_red(at(&picture, place)), "at {place}");
    }
    let (low, high) = model.bounds();
    assert_eq!((low.x, high.y, high.z), (-3.5, 1.0, 3.5));
}

#[test]
fn one_is_washed_in_a_colour_or_glows_without_the_others_of_its_model() {
    let dark = cube(Surface { glow: 0.5, ..Color::srgb(0.1, 0.1, 0.5).into() });
    let place = |x: f32| Placed::new(&dark, dark.rest()).at(Vec3::X * x);
    let models = [place(-3.0), place(0.0).washed(RED), place(3.0).glowing(6.0)];
    let Some(picture) = drawn(&[Scene::new(above(), &models)]) else { return };
    let [plain, washed, glowing] = [-3.0, 0.0, 3.0].map(|x| at(&picture, Vec3::new(x, 1.0, 0.0)));
    assert!(!is_red(plain) && is_red(washed), "{plain:?} {washed:?}");
    assert!(glowing[2] > plain[2] + 40, "{plain:?} {glowing:?}");
}

#[test]
fn a_board_seen_from_a_slant_keeps_its_squares_square() {
    let size = Vec2::new(300.0, 200.0);
    let camera = Camera::new(Vec3::new(0.0, 10.0, 6.0), Vec3::ZERO).lens(Lens::Board(10.0));
    let on = |place: Vec3| camera.on_screen(place, size).unwrap();
    assert!(on(Vec3::ZERO).distance(Vec2::new(150.0, 100.0)) < 0.01);
    assert!(on(Vec3::X).distance(Vec2::new(170.0, 100.0)) < 0.01);
    assert!(on(Vec3::Z).distance(Vec2::new(150.0, 120.0)) < 0.01);
    assert!(on(Vec3::Y).distance(Vec2::new(150.0, 88.0)) < 0.01, "what stands up still does");
    assert!(camera.on_ground(Vec2::new(170.0, 120.0), size, 0.0).unwrap().distance(Vec3::new(1.0, 0.0, 1.0)) < 0.01);
}

#[test]
fn a_pot_is_closed_and_smoothing_it_keeps_its_sharp_edges() {
    let pot = Mesh::default().spun(Vec3::ZERO, &[(0.0, 0.0), (1.0, 0.0), (1.0, 2.0), (0.0, 2.5)], 16, RED);
    let model = Model::from(pot.clone());
    assert_eq!(model.bounds().1.y, 2.5);
    let models = [Placed::new(&model, model.rest())];
    let Some(sharp) = drawn(&[Scene::new(above(), &models)]) else { return };
    let model = Model::from(pot.smoothed(0.5));
    let models = [Placed::new(&model, model.rest())];
    let smooth = drawn(&[Scene::new(above(), &models)]).unwrap();
    let steps = |picture: &Pixmap| {
        let round = |turn: f32| at(picture, Vec3::new(turn.sin() * 0.6, 0.0, turn.cos() * 0.6))[0];
        (0..90).map(|step| round(step as f32 * 0.02).abs_diff(round(step as f32 * 0.02 + 0.02))).max().unwrap()
    };
    assert!(is_red(at(&smooth, Vec3::ZERO)));
    assert!(steps(&smooth) < steps(&sharp), "{} {}", steps(&smooth), steps(&sharp));
}
