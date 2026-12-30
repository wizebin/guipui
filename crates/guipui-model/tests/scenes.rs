use glam::{Mat4, Vec2, Vec3};
use guipui::element::{Element, viewport};
use guipui::geometry::Size;
use guipui::paint::Color;
use guipui::paint::image::{ImageId, Pixmap};
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_model::mesh::{Mesh, Surface};
use guipui_model::model::Model;
use guipui_model::scene::{Camera, Lens, Placed, Scene};
use guipui_model::stage::Stage;
use guipui_wgpu::{Renderer, headless};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const SIDE: u32 = 200;
const RED: Color = Color::srgb(0.9, 0.05, 0.05);

fn drawn(scenes: &[Scene]) -> Option<Pixmap> {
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
    let mut stage = Stage::new(&device, FORMAT);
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
    red > 90 && red > green.max(blue) + 60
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

#[test]
fn a_shadow_falls_away_from_the_light_unless_it_was_turned_off() {
    let ground =
        Model::from(Mesh::default().block(Vec3::new(-9.0, -1.0, -9.0), Vec3::new(9.0, -0.01, 9.0), Color::WHITE));
    let red = cube(RED);
    let ground = Placed::new(&ground, ground.rest()).shadowless();
    let post = Placed::new(&red, red.rest()).sized(2.0);
    let scene = |models| Scene { light: Vec3::new(-1.0, 1.0, 0.0), ..Scene::new(above(), models) };
    let (with, without) = ([ground, post], [ground, post.shadowless()]);
    let Some(shaded) = drawn(&[scene(&with)]) else { return };
    let plain = drawn(&[scene(&without)]).unwrap();
    let beside = Vec3::new(2.0, 0.0, 0.0);
    assert!(at(&shaded, beside)[0] + 20 < at(&plain, beside)[0]);
    assert_eq!(at(&shaded, -beside), at(&plain, -beside));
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
