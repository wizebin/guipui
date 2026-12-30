use std::f32::consts::{FRAC_PI_2, FRAC_PI_8};
use std::sync::{Arc, Mutex};

use bevy::app::Update;
use bevy::app::{App, PluginsState};
use bevy::asset::AssetEvent;
use bevy::asset::{Assets, RenderAssetUsages};
use bevy::camera::{ClearColorConfig, RenderTarget};
use bevy::color::Color as BevyColor;
use bevy::ecs::message::MessageReader;
use bevy::ecs::observer::On;
use bevy::ecs::resource::Resource;
use bevy::ecs::system::ResMut;
use bevy::image::{Image, ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::math::UVec2;
use bevy::prelude::{DefaultPlugins, PluginGroup};
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureUsages};
use bevy::tasks::tick_global_task_pools_on_main_thread;
use bevy::window::{ExitCondition, WindowPlugin};
use bevy::winit::WinitPlugin;
use guipui::element::{
    Element, canvas, column, image, list, painted, row, scroll, spacer, stack, strokes, svg, text, tiled,
};
use guipui::geometry::{Point, Rect, Size};
use guipui::paint::canvas::{Canvas, Painter, Path};
use guipui::paint::image::ImageId;
use guipui::paint::image::{Pixmap, Svg, Textures};
use guipui::paint::layers::flattened;
use guipui::paint::projection::Turn;
use guipui::paint::raster::rasterize;
use guipui::paint::stroke::Stroke;
use guipui::paint::{Color, Corners, Transform};
use guipui::style::{Align, Length};
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_bevy::material::GuipuiMaterial;
use guipui_bevy::surface::GuipuiTextures;
use guipui_bevy::surface::{GuipuiFonts, GuipuiPlugin, Surface, surface_camera};

const PLUM: Color = Color::hex(0x2a0b20);
const MAUVE: Color = Color::hex(0x964b79);
const PINK: Color = Color::hex(0xff99d1);
const CLASH: Color = Color::hex(0xffe94a);

const BADGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24">
  <circle cx="12" cy="12" r="11" fill="#ffe94a"/>
  <path d="M12 4 L14.4 9.6 L20.5 10 L15.8 13.9 L17.3 19.8 L12 16.6 L6.7 19.8 L8.2 13.9 L3.5 10 L9.6 9.6 Z" fill="#2a0b20"/>
</svg>"##;

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("../../../crates/guipui/tests/fonts/ComicNeue-Bold.ttf").to_vec());
    fonts
}

fn gpu_after(
    first: Option<Vec<guipui::paint::display::DrawCommand>>,
    ui: &mut Ui<()>,
    scale: f32,
    fonts: &Fonts,
    textures: &Textures,
    rebinds: bool,
) -> Pixmap {
    let size = ui.size();
    let (width, height) = ((size.width * scale).round() as u32, (size.height * scale).round() as u32);
    let mut app = App::new();
    // No event loop, which would have to own the main thread.
    let plugins = DefaultPlugins
        .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..Default::default() })
        .disable::<WinitPlugin>();
    app.add_plugins(plugins).add_plugins(GuipuiPlugin).insert_resource(GuipuiFonts(fonts.clone()));
    while app.plugins_state() == PluginsState::Adding {
        tick_global_task_pools_on_main_thread();
    }
    app.finish();
    app.cleanup();
    app.init_resource::<MaterialChanges>().add_systems(Update, count_material_changes);
    let mut target = Image::new(
        Extent3d { width, height, depth_or_array_layers: 1 },
        TextureDimension::D2,
        vec![0; (width * height * 4) as usize],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    target.texture_descriptor.usage = TextureUsages::TEXTURE_BINDING
        | TextureUsages::COPY_DST
        | TextureUsages::COPY_SRC
        | TextureUsages::RENDER_ATTACHMENT;
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(target);
    for (id, picture) in textures {
        let mut image = Image::new(
            Extent3d { width: picture.width, height: picture.height, depth_or_array_layers: 1 },
            TextureDimension::D2,
            picture.data.clone(),
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::default(),
        );
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
            address_mode_u: ImageAddressMode::Repeat,
            address_mode_v: ImageAddressMode::Repeat,
            ..ImageSamplerDescriptor::linear()
        });
        let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.world_mut().resource_mut::<GuipuiTextures>().0.insert(*id, handle);
    }
    let commands = ui.display_list();
    let read: Arc<Mutex<Option<Vec<u8>>>> = Arc::default();
    let (shown_first, then) = match first {
        Some(first) => (first, Some(commands)),
        None => (commands, None),
    };
    let commands = shown_first;
    let sink = read.clone();
    let world = app.world_mut();
    world.spawn(surface_camera(
        RenderTarget::Image(target.clone().into()),
        0,
        3,
        ClearColorConfig::Custom(BevyColor::NONE),
    ));
    let surface =
        world.spawn(Surface { commands, scale, physical: UVec2::new(width, height), layer: 3, order: 0 }).id();
    world.spawn(Readback::texture(target)).observe(move |event: On<ReadbackComplete>| {
        *sink.lock().unwrap() = Some(event.data.clone());
    });
    // Any other picture is a frame where part of the surface dropped out.
    let mut before: Option<Vec<u8>> = None;
    let changing = then.is_some();
    if let Some(then) = then {
        for _ in 0..60 {
            app.update();
            if let Some(frame) = read.lock().unwrap().take() {
                before = Some(frame);
            }
        }
        app.world_mut().get_mut::<Surface>(surface).expect("the surface is there").commands = then;
    }
    // A changed material draws a frame late, so scrolling must never change one.
    app.world_mut().resource_mut::<MaterialChanges>().0 = 0;
    let mut seen_since_change: Vec<Vec<u8>> = Vec::new();
    let mut previous: Option<Vec<u8>> = None;
    let mut settled = 0;
    for _ in 0..600 {
        app.update();
        let current = read.lock().unwrap().take();
        let Some(current) = current else { continue };
        let drawn = current.iter().any(|byte| *byte != 0);
        if changing {
            seen_since_change.push(current.clone());
        }
        if drawn && previous.as_ref() == Some(&current) {
            settled += 1;
            if settled >= 3 {
                if changing && !rebinds {
                    let changed = app.world().resource::<MaterialChanges>().0;
                    assert_eq!(changed, 0, "{changed} materials changed while the surface did");
                }
                if changing {
                    let between = seen_since_change
                        .iter()
                        .filter(|frame| Some(*frame) != before.as_ref() && **frame != current)
                        .count();
                    assert_eq!(between, 0, "{between} frames showed neither the old drawing nor the new");
                }
                return unpad(&current, width, height);
            }
        } else {
            settled = 0;
        }
        previous = Some(current);
    }
    panic!("the GPU never settled on an image");
}

#[derive(Resource, Default)]
struct MaterialChanges(usize);

fn count_material_changes(mut events: MessageReader<AssetEvent<GuipuiMaterial>>, mut changes: ResMut<MaterialChanges>) {
    changes.0 += events.read().filter(|event| matches!(event, AssetEvent::Modified { .. })).count();
}

fn unpad(data: &[u8], width: u32, height: u32) -> Pixmap {
    let row = (width * 4) as usize;
    let stride = row.div_ceil(256) * 256;
    let mut pixmap = Pixmap::new(width, height);
    for line in 0..height as usize {
        pixmap.data[line * row..(line + 1) * row].copy_from_slice(&data[line * stride..line * stride + row]);
    }
    pixmap
}

fn compare(name: &str, root: Element<()>, size: Size, scale: f32) {
    compare_after(name, None, root, size, scale, &Textures::new(), false);
}

fn compare_after(
    name: &str,
    first: Option<Element<()>>,
    root: Element<()>,
    size: Size,
    scale: f32,
    textures: &Textures,
    rebinds: bool,
) {
    let fonts = fonts();
    let first = first.map(|first| Ui::new(size, first).with_measure(fonts.clone()).display_list());
    let mut ui = Ui::new(size, root).with_measure(fonts.clone());
    let cpu = rasterize(&flattened(&ui.display_list()), size, scale, &fonts, textures);
    let gpu = gpu_after(first, &mut ui, scale, &fonts, textures, rebinds);
    let difference = cpu.difference(&gpu, 3);
    let out = std::env::temp_dir().join(format!("guipui_parity_{name}"));
    cpu.save_png(out.with_extension("cpu.png")).unwrap();
    gpu.save_png(out.with_extension("gpu.png")).unwrap();
    let total = (cpu.width * cpu.height) as usize;
    assert!(
        difference.differing == 0,
        "{name}: {difference:?} of {total} pixels; see {}",
        out.with_extension("{cpu,gpu}.png").display()
    );
}

#[test]
fn shapes_match() {
    let tile = |color: Color| column().size(60, 40).background(color);
    let root = column()
        .pad(10)
        .gap(10)
        .background(PLUM)
        .child(
            row().gap(10).child(tile(MAUVE)).child(tile(PINK).radius(12)).child(tile(CLASH.with_alpha(0.5)).radius(20)),
        )
        .child(
            row()
                .gap(10)
                .child(tile(PLUM).border(3, PINK).radius(8))
                .child(tile(MAUVE).bevel(4, Color::WHITE, Color::BLACK))
                .child(column().size(61.5, 40.3).background(PINK).radius(5.5)),
        );
    compare("shapes", root, Size::new(240.0, 120.0), 1.0);
    let half = column().size(33.3, 21.7).background(MAUVE).radius(7).border(1.5, CLASH);
    compare("fractional", column().pad(3.4).child(half), Size::new(64.0, 48.0), 1.5);
}

#[test]
fn soft_shadows_match() {
    let card = |blur: f32, radius: f32| {
        column().size(60, 40).radius(radius).background(MAUVE).soft_shadow(
            Color::BLACK.with_alpha(0.6),
            Point::new(3.0, 5.0),
            blur,
        )
    };
    let root = row()
        .pad(24)
        .gap(30)
        .background(Color::WHITE)
        .child(card(8.0, 6.0))
        .child(card(2.0, 0.0))
        .child(card(16.0, 20.0));
    compare("soft-shadows", root, Size::new(320.0, 100.0), 1.0);
    let lifted =
        card(6.5, 9.0).transform(Transform { rotate: 0.2, scale: Point::new(1.2, 1.2), ..Transform::default() });
    compare(
        "soft-shadow-turned",
        column().pad(30).background(Color::WHITE).child(lifted),
        Size::new(130.0, 110.0),
        1.5,
    );
}

#[test]
fn corners_and_gradients_match() {
    let tile = || column().size(60, 44);
    let root = row()
        .pad(12)
        .gap(12)
        .background(PLUM)
        .child(tile().background(MAUVE).corners(Corners::top(14.0)))
        .child(
            tile()
                .background(PINK)
                .corners(Corners { top_left: 20.0, top_right: 0.0, bottom_right: 8.0, bottom_left: 3.0 })
                .border(2, CLASH),
        )
        .child(tile().gradient(MAUVE, CLASH, 0.0).radius(10))
        .child(tile().gradient(PINK.with_alpha(0.3), Color::WHITE, FRAC_PI_2).corners(Corners::bottom(16.0)))
        .child(tile().gradient(PLUM, PINK, 0.7).border(3, Color::WHITE).soft_shadow(
            Color::BLACK,
            Point::new(2.0, 3.0),
            5.0,
        ));
    compare("corners-and-gradients", root, Size::new(390.0, 70.0), 1.0);
    let turned = tile()
        .gradient(MAUVE, CLASH, 1.1)
        .corners(Corners::top(12.5))
        .transform(Transform { rotate: -0.3, ..Transform::default() });
    compare("gradient-turned", column().pad(20).background(PLUM).child(turned), Size::new(100.0, 90.0), 1.5);
}

#[test]
fn text_matches() {
    let root = column()
        .pad(8)
        .gap(4)
        .background(PLUM)
        .child(text("Party").font_size(30).color(CLASH))
        .child(text("The quick brown fox jumps over the lazy dog").color(Color::WHITE))
        .child(text("Shadowed").font_size(20).color(Color::WHITE).shadow(Color::BLACK, Point::new(2.0, 2.0)));
    compare("text", root, Size::new(200.0, 140.0), 2.0);
}

#[test]
fn svgs_and_clips_match() {
    let badge = Arc::new(Svg::parse(BADGE.as_bytes()).unwrap());
    let rows = (0..12).map(|index| {
        row().height(Length::Px(24.0)).gap(6).child(svg(badge.clone()).size(20, 20)).child(text(format!("Row {index}")))
    });
    let root = column().background(PLUM).child(scroll().height(Length::Px(100.0)).children(rows)).child(spacer());
    compare("clipped", root, Size::new(128.0, 128.0), 1.0);
}

#[test]
fn transforms_match() {
    let spinning = column()
        .size(60, 30)
        .align_x(Align::Center)
        .align_y(Align::Center)
        .background(CLASH)
        .border(2, PINK)
        .radius(6)
        .child(text("Hi").color(PLUM))
        .transform(Transform { rotate: FRAC_PI_8, scale: Point::new(1.3, 0.9), opacity: 0.8, ..Transform::default() });
    compare("transformed", stack().background(PLUM).child(spinning), Size::new(128.0, 96.0), 1.0);
}

#[test]
fn a_full_screen_matches() {
    let badge = Arc::new(Svg::parse(BADGE.as_bytes()).unwrap());
    let row_of = |index: usize| {
        row()
            .pad(6)
            .gap(8)
            .align(Align::Center)
            .background(if index.is_multiple_of(2) { MAUVE } else { MAUVE.with_alpha(0.6) })
            .radius(6)
            .child(text(["Puffkin", "Emberwig", "Thistlebat"][index % 3]).font_size(18))
            .child(spacer())
            .child(text(format!("Lv {}", 3 + index * 2)).font_size(14).color(CLASH))
    };
    let root = stack().background(PLUM).child(
        column()
            .size(260, 300)
            .center_self()
            .pad(12)
            .gap(10)
            .background(PLUM.with_alpha(0.94))
            .border(3, PINK)
            .radius(14)
            .child(
                row()
                    .gap(8)
                    .align(Align::Center)
                    .child(svg(badge).size(28, 28))
                    .child(text("Party").font_size(26).color(CLASH)),
            )
            .child(list(40, 40, row_of).expand(1).gap(4))
            .child(text("Back").color(PINK).align_x(Align::Center)),
    );
    compare("screen", root, Size::new(320.0, 360.0), 2.0);
}

#[test]
fn text_added_after_the_atlas_grows_matches() {
    let alphabet: String = (33u8..127).map(char::from).collect();
    let small = column().background(PLUM).child(text("Hi"));
    let big = column()
        .background(PLUM)
        .child(text(alphabet.clone()).font_size(48))
        .child(text(alphabet.to_lowercase()).font_size(40))
        .child(text(alphabet).font_size(56));
    compare_after("grown", Some(small), big, Size::new(400.0, 400.0), 3.0, &Textures::new(), true);
}

#[test]
fn new_text_never_flashes_blank() {
    let first = column().background(PLUM).child(text("Hi"));
    let then = column().background(PLUM).child(text("Fresh glyphs: qjzxkvwy QJZXKVWY 0123456789").font_size(22));
    compare_after("fresh", Some(first), then, Size::new(400.0, 100.0), 1.0, &Textures::new(), false);
}

fn speckled_tile() -> Pixmap {
    let data = (0..64u32)
        .flat_map(|index| match index * 7 % 5 {
            0 => [255, 255, 255, 200],
            1 => [255, 153, 209, 120],
            _ => [0, 0, 0, 0],
        })
        .collect();
    Pixmap::picture(8, 8, data)
}

#[test]
fn supplied_tiles_match() {
    let textures = Textures::from([(ImageId::asset("speckle"), speckled_tile())]);
    let tile = || tiled("speckle", Size::new(8.0, 8.0));
    let root = row()
        .pad(4)
        .gap(4)
        .background(PLUM)
        .child(
            stack().size(36, 28).background(MAUVE).child(tile().absolute().size(Length::Fill(1.0), Length::Fill(1.0))),
        )
        .child(tile().size(21, 13));
    compare_after("tiles", None, root, Size::new(72.0, 36.0), 1.0, &textures, false);
    compare_after("tiles-dense", None, tile().size(20, 12), Size::new(24.0, 16.0), 2.0, &textures, false);
}

fn portraits(first_row: usize) -> Element<()> {
    let rows = (first_row..first_row + 6).map(|index| {
        row()
            .gap(8)
            .height(Length::Px(30.0))
            .child(image(ImageId(index as u64 % 3), Size::new(24.0, 24.0)))
            .child(text(format!("Creature {index}")))
    });
    column().background(PLUM).children(rows)
}

fn portrait_textures() -> Textures {
    let colors = [[255, 80, 80, 255], [80, 255, 80, 255], [80, 80, 255, 255]];
    colors
        .iter()
        .enumerate()
        .map(|(index, color)| (ImageId(index as u64), Pixmap::picture(4, 4, color.repeat(16))))
        .collect()
}

#[test]
fn scrolling_pictures_never_flash_blank() {
    compare_after(
        "portraits",
        Some(portraits(0)),
        portraits(1),
        Size::new(240.0, 200.0),
        1.0,
        &portrait_textures(),
        false,
    );
}

fn paint_fitted(painter: &mut Painter, _: &()) {
    let size = painter.size();
    painter.outline(Rect::new(0.0, 0.0, size.width, size.height), 6.0, 2.0, PINK);
    painter.path(
        &[Point::new(8.0, size.height - 8.0), Point::new(size.width * 0.5, 8.0), Point::new(size.width - 8.0, 20.0)],
        4.0,
        CLASH,
    );
}

fn canvases() -> Element<()> {
    let drawn = Canvas::new(64, 48);
    drawn.draw(|painter| {
        painter.clear(MAUVE);
        painter.rect(Rect::new(6.0, 6.0, 30.0, 20.0), 5.0, CLASH);
        painter.circle(Point::new(44.0, 30.0), 12.0, PINK.with_alpha(0.6));
        painter.line(Point::new(4.0, 44.0), Point::new(60.0, 8.0), 3.0, Color::WHITE);
    });
    row()
        .pad(8)
        .gap(8)
        .background(PLUM)
        .child(canvas(&drawn))
        .child(canvas(&drawn).size(90, 70))
        .child(painted((), paint_fitted).expand(1).height(70))
}

#[test]
fn canvases_match() {
    compare("canvases", canvases(), Size::new(300.0, 90.0), 1.0);
    compare("canvases-dense", canvases(), Size::new(300.0, 90.0), 1.5);
}

#[test]
fn turned_in_space_matches() {
    let card = |color: Color, turn: Turn| {
        column()
            .size(80, 90)
            .pad(8)
            .gap(6)
            .gradient(color, PLUM, 1.0)
            .radius(12)
            .shadow(Color::BLACK, Point::new(3.0, 3.0))
            .child(text("Turned").font_size(18).color(Color::WHITE))
            .child(column().size(50, 14).background(CLASH).border(2, Color::BLACK).radius(4))
            .child(
                column()
                    .size(60, 14)
                    .clip()
                    .background(MAUVE)
                    .child(text("Clipped here").color(Color::WHITE).font_size(20).shrink(0)),
            )
            .transform(Transform { turn, distance: 255.0, ..Transform::default() })
    };
    let root = row().pad(20).gap(20).background(Color::srgb(0.3, 0.3, 0.35));
    let root = root
        .child(card(PINK, Turn::across(0.7)))
        .child(card(MAUVE, Turn::down(0.8).then(Turn::round(0.2))))
        .child(card(PINK, Turn::across(-0.4).then(Turn::down(-0.5))));
    compare("turned", root, Size::new(320.0, 130.0), 2.0);
}

#[test]
fn lines_match() {
    let mut wire = Path::new();
    wire.move_to(Point::new(10.0, 10.0));
    wire.curve_to(Point::new(70.0, 5.0), Point::new(20.0, 90.0), Point::new(90.0, 80.0));
    let zigzag = Path::through(&[Point::new(12.0, 90.0), Point::new(30.0, 40.0), Point::new(60.0, 60.0)]);
    let drawing = || strokes([Stroke::new(&wire, 9.0, CLASH.with_alpha(0.5)), Stroke::new(&zigzag, 2.5, PINK)]);
    let turned = Transform { rotate: 0.5, opacity: 0.8, ..Transform::default() };
    let page = |transform: Transform| column().size(100, 100).background(PLUM).child(drawing()).transform(transform);
    let root = row().pad(24).gap(30).background(Color::BLACK).child(page(Transform::default())).child(page(turned));
    compare("lines", root, Size::new(280.0, 150.0), 2.0);
}
