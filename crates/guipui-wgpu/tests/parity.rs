use std::f32::consts::FRAC_PI_2;

use guipui::element::{Element, canvas, column, image, painted, row, scroll, stack, strokes, text, tiled, wrap};
use guipui::geometry::{Insets, Point, Rect, Size};
use guipui::paint::canvas::{Canvas, Painter, Path};
use guipui::paint::image::{ImageId, Pixmap, Textures};
use guipui::paint::projection::Turn;
use guipui::paint::shader::{Effect, Shader};
use guipui::paint::stroke::Stroke;
use guipui::paint::{Blend, Color, Corners, Transform};
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_gpu::mesh::TextureKey;
use guipui_wgpu::{Renderer, headless};

const PLUM: Color = Color::srgb(0.165, 0.043, 0.125);
const MAUVE: Color = Color::srgb(0.588, 0.294, 0.475);
const PINK: Color = Color::srgb(1.0, 0.6, 0.82);
const CLASH: Color = Color::srgb(1.0, 0.914, 0.29);
const TOLERANCE: u8 = 3;

fn fonts() -> Fonts {
    let fonts = Fonts::new();
    fonts.load(include_bytes!("../../guipui/tests/fonts/ComicNeue-Bold.ttf").to_vec());
    fonts
}

fn compare(name: &str, root: Element<()>, size: Size, scale: f32) {
    compare_within(TOLERANCE, name, root, size, scale);
}

fn compare_within(tolerance: u8, name: &str, root: Element<()>, size: Size, scale: f32) {
    let Some((device, queue)) = headless() else {
        eprintln!("no GPU here; {name} wasn't compared");
        return;
    };
    let fonts = fonts();
    let mut renderer = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut ui = Ui::new(size, root).with_measure(fonts.clone());
    let commands = ui.display_list();
    let reference = ui.render(scale, &fonts, &Textures::new());
    let drawn = renderer.draw_to_pixmap(&commands, &fonts, reference.width, reference.height, scale);
    let difference = drawn.difference(&reference, tolerance);
    if difference.differing > 0 {
        let folder = std::env::temp_dir();
        drawn.save_png(folder.join(format!("guipui-wgpu-{name}-gpu.png"))).ok();
        reference.save_png(folder.join(format!("guipui-wgpu-{name}-cpu.png"))).ok();
    }
    assert_eq!(difference.differing, 0, "{name}: {difference:?}; both pictures are in the temp folder");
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
fn corners_gradients_and_shadows_match() {
    let tile = || column().size(60, 44);
    let root = row()
        .pad(14)
        .gap(14)
        .background(Color::WHITE)
        .child(tile().background(MAUVE).corners(Corners::top(14.0)))
        .child(tile().gradient(MAUVE, CLASH, 0.0).radius(10))
        .child(tile().gradient(PINK.with_alpha(0.3), PLUM, FRAC_PI_2).corners(Corners::bottom(16.0)))
        .child(tile().background(PINK).radius(8).soft_shadow(Color::BLACK.with_alpha(0.6), Point::new(3.0, 5.0), 8.0));
    compare("corners-gradients-shadows", root, Size::new(330.0, 80.0), 1.0);
}

#[test]
fn clips_and_transforms_match() {
    let rows = (0..12).map(|index| text(format!("Row {index}")).color(Color::WHITE).background(MAUVE));
    let list = scroll().size(120, 70).gap(4).pad(4).background(PLUM).children(rows);
    let turned = column().size(50, 30).background(CLASH).radius(6).transform(Transform {
        rotate: 0.4,
        scale: Point::new(1.2, 0.9),
        opacity: 0.7,
        ..Transform::default()
    });
    let root = row().pad(12).gap(30).background(Color::BLACK).child(list).child(turned);
    compare("clips-and-transforms", root, Size::new(260.0, 100.0), 1.5);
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

fn zoomed(zoom: f32) -> Element<()> {
    let page = column()
        .size(80, 50)
        .gap(4)
        .child(text("Blur").font_size(12).color(Color::WHITE))
        .child(painted((), paint_fitted).size(60, 28));
    page.transform(Transform { scale: Point::new(zoom, zoom), origin: Point::ZERO, ..Transform::default() })
}

#[test]
fn what_is_zoomed_into_is_as_sharp_as_if_it_were_that_large() {
    let (fonts, size) = (fonts(), Size::new(320.0, 200.0));
    let mut zoomed_in = Ui::new(size, stack().background(PLUM).child(zoomed(4.0))).with_measure(fonts.clone());
    let zoomed_in = zoomed_in.render(1.0, &fonts, &Textures::new());
    let mut large = Ui::new(Size::new(80.0, 50.0), stack().background(PLUM).child(zoomed(1.0)));
    large = large.with_measure(fonts.clone());
    let large = large.render(4.0, &fonts, &Textures::new());
    let difference = zoomed_in.difference(&large, 8);
    assert_eq!((zoomed_in.width, zoomed_in.height), (large.width, large.height));
    assert_eq!(difference.differing, 0, "{difference:?}");
}

#[test]
fn zoomed_text_and_pictures_match() {
    for (name, zoom) in [("near", 3.3), ("far", 0.4)] {
        let root = stack().background(PLUM).child(zoomed(zoom));
        compare(&format!("zoomed-{name}"), root, Size::new(300.0, 180.0), 1.0);
    }
}

/// A curve, corners, a hairline, a dot of a line, and one that can be seen through.
fn drawing() -> Vec<Stroke> {
    let mut wire = Path::new();
    wire.move_to(Point::new(10.0, 10.0));
    wire.curve_to(Point::new(70.0, 5.0), Point::new(20.0, 90.0), Point::new(90.0, 80.0));
    let zigzag = [(12.0, 90.0), (30.0, 40.0), (44.0, 88.0), (60.0, 60.0), (88.0, 62.0)];
    let mut ring = Path::new();
    ring.move_to(Point::new(110.0, 30.0));
    ring.quad_to(Point::new(150.0, 0.0), Point::new(140.0, 60.0));
    ring.close();
    vec![
        Stroke::new(&wire, 9.0, CLASH.with_alpha(0.5)),
        Stroke::new(&Path::through(&zigzag.map(|(x, y)| Point::new(x, y))), 2.5, PINK),
        Stroke::new(&Path::through(&[Point::new(100.0, 80.0), Point::new(150.0, 95.0)]), 0.4, Color::WHITE),
        Stroke::new(&Path::through(&[Point::new(120.0, 76.0), Point::new(120.5, 76.0)]), 6.0, CLASH),
        Stroke::new(&ring, 4.0, PINK),
        Stroke::new(&Path::new(), 4.0, PINK),
    ]
}

#[test]
fn lines_match() {
    let turned = |transform: Transform| {
        let page = column().size(160, 100).background(PLUM).child(strokes(drawing()));
        column().pad(20).background(Color::BLACK).child(page.transform(transform))
    };
    let size = Size::new(200.0, 140.0);
    compare("lines", turned(Transform::default()), size, 2.0);
    let zoomed = Transform { scale: Point::new(0.3, 0.3), ..Transform::default() };
    compare("lines-small", turned(zoomed), size, 1.0);
    let uneven = Transform { scale: Point::new(1.4, 0.6), rotate: 0.5, opacity: 0.8, ..Transform::default() };
    compare_within(5, "lines-uneven", turned(uneven), size, 1.0);
    let space = Transform { turn: Turn::across(0.8), distance: 255.0, ..Transform::default() };
    compare("lines-turned", turned(space), size, 2.0);
    let cut = column().size(60, 40).clip().child(strokes(drawing()));
    let cut = cut.transform(Transform { rotate: 0.3, ..Transform::default() });
    compare("lines-cut", column().pad(30).background(PLUM).child(cut), size, 1.0);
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
fn a_texture_drawn_on_the_gpu_shows_in_the_interface() {
    let Some((device, queue)) = headless() else {
        eprintln!("no GPU here; nothing was drawn");
        return;
    };
    let id = ImageId(7);
    let mut renderer = Renderer::new(device.clone(), queue.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: 40, height: 40, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    renderer.set_texture(id, view.clone());
    let root: Element<()> = column().size(60, 60).pad(10).background(PLUM).child(image(id, Size::ZERO).fill());
    let commands = Ui::new(Size::new(60.0, 60.0), root).display_list();
    let mut fill = |color: Color| {
        let [red, green, blue, alpha] = color.linear_premultiplied().map(f64::from);
        let load = wgpu::LoadOp::Clear(wgpu::Color { r: red, g: green, b: blue, a: alpha });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
            })],
            ..wgpu::RenderPassDescriptor::default()
        });
        queue.submit([encoder.finish()]);
        renderer.draw_to_pixmap(&commands, &fonts(), 60, 60, 1.0)
    };
    let near = |shown: [u8; 4], color: Color| {
        let wanted = [color.red, color.green, color.blue].map(|channel| (channel * 255.0).round() as u8);
        shown.iter().zip(wanted).all(|(shown, wanted)| shown.abs_diff(wanted) <= TOLERANCE)
    };
    let first = fill(PINK);
    assert!(near(first.pixel(30, 30), PINK), "{:?}", first.pixel(30, 30));
    assert!(near(first.pixel(4, 4), PLUM), "it fills its box and no more");
    let second = fill(MAUVE);
    assert!(near(second.pixel(30, 30), MAUVE), "drawn into again, it shows without being supplied again");
}

const SAME: &str = "fn effect(uv: vec2<f32>) -> vec4<f32> { return shown(uv); }";

fn same() -> Effect {
    Effect::new(Shader::new(SAME))
}

#[test]
fn an_effect_that_changes_nothing_shows_the_same() {
    let card = |color: Color| {
        column().size(50, 40).background(color).radius(9).child(text("Hi").font_size(20).color(Color::WHITE))
    };
    let within = column().pad(6).background(PLUM).child(card(MAUVE).effect(same()));
    let clipped = column().size(30, 30).clip().child(card(PINK).shrink(0).effect(same()));
    let faded = column()
        .size(50, 40)
        .background(CLASH)
        .radius(9)
        .effect(same())
        .transform(Transform { opacity: 0.5, ..Transform::default() });
    let root = row().pad(8).gap(8).background(PLUM);
    let root = root.child(within.effect(same())).child(clipped).child(faded).child(card(MAUVE));
    compare("effects", root, Size::new(260.0, 80.0), 2.0);
}

#[test]
fn an_effect_changes_only_its_element() {
    let Some((device, queue)) = headless() else {
        eprintln!("no GPU here");
        return;
    };
    let fonts = fonts();
    let mut renderer = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
    let swapped = "fn effect(uv: vec2<f32>) -> vec4<f32> {
        let mirrored = shown(vec2(1.0 - uv.x, uv.y));
        return vec4(mirrored.rgb * view.values[0].x, mirrored.a);
    }";
    let halves = || {
        let half = |color: Color| column().size(20, 20).background(color);
        row().size(40, 20).child(half(Color::WHITE)).child(half(Color::BLACK))
    };
    let mut draw = |shader: &Shader| {
        let changed = halves().effect(Effect::new(shader.clone()).values(&[1.0]));
        let root: Element<()> = column().background(PLUM).child(changed).child(halves());
        let commands = Ui::new(Size::new(40.0, 40.0), root).with_measure(fonts.clone()).display_list();
        renderer.draw_to_pixmap(&commands, &fonts, 40, 40, 1.0)
    };
    let shader = Shader::new(swapped);
    let drawn = draw(&shader);
    assert_eq!(shader.problem(), None);
    let light = [255; 4];
    let dark = [0, 0, 0, 255];
    assert_eq!([drawn.pixel(5, 10), drawn.pixel(35, 10)], [dark, light]);
    assert_eq!([drawn.pixel(5, 30), drawn.pixel(35, 30)], [light, dark]);
    let broken = Shader::new("fn effect(uv: vec2<f32>) -> vec4<f32> { return missing; }");
    let drawn = draw(&broken);
    assert_eq!([drawn.pixel(5, 10), drawn.pixel(35, 10)], [light, dark]);
    assert!(broken.problem().unwrap().contains("missing"));
}

fn stripes() -> Element<()> {
    let stripe = |color: Color| column().size(120, 12).background(color);
    column().children([PINK, MAUVE, CLASH, PLUM, PINK, MAUVE].map(stripe))
}

fn cut(turned: Transform) -> Element<()> {
    column().size(90, 60).radius(18).clip().background(Color::WHITE).child(stripes()).transform(turned)
}

#[test]
fn rounded_clips_match() {
    let nested = column().size(100, 70).radius(24).clip().child(stripes()).child(
        column()
            .absolute()
            .margin(Insets::all(20.0))
            .size(70, 60)
            .radius(16)
            .clip()
            .child(column().size(80, 80).background(CLASH)),
    );
    let still = Transform::default();
    let turned = Transform { rotate: 0.35, scale: Point::new(1.1, 0.8), ..still };
    let leaning = Transform { turn: Turn::across(0.7), distance: 300.0, ..still };
    let root = row().pad(20).gap(24).background(Color::srgb(0.2, 0.25, 0.3));
    let root = root.child(cut(still)).child(nested).child(cut(turned));
    compare("rounded-clips", root, Size::new(400.0, 130.0), 1.5);
    // How steep an edge is comes from the pixels beside it when it leans, which rounds differently on a GPU.
    let root = column().pad(20).background(Color::srgb(0.2, 0.25, 0.3)).child(cut(leaning));
    compare_within(TOLERANCE + 2, "leaning-clip", root, Size::new(140.0, 110.0), 1.5);
}

#[test]
fn fading_and_blending_match() {
    let over = |blend: Blend| {
        let shown = column()
            .size(50, 50)
            .background(PINK)
            .radius(10)
            .child(column().margin(Insets::all(20.0)).size(50, 40).background(CLASH));
        column().size(80, 72).child(stripes().absolute()).child(shown.opacity(0.7).blend(blend))
    };
    let blends = [Blend::Normal, Blend::Multiply, Blend::Screen, Blend::Add].map(over);
    let within = column().pad(8).background(PLUM).opacity(0.8).child(over(Blend::Normal).radius(20).clip());
    let root = row().pad(10).gap(50).background(Color::WHITE).children(blends).child(within);
    compare("fading-and-blending", root, Size::new(700.0, 110.0), 1.0);
}

#[test]
fn layers_match_inside_an_effect() {
    let inside = column().pad(10).background(MAUVE).child(cut(Transform::default())).opacity(0.6).effect(same());
    compare("layers-in-an-effect", column().pad(15).background(PLUM).child(inside), Size::new(160.0, 120.0), 1.0);
}

#[test]
fn rounded_pictures_match() {
    let drawing = canvases().radius(20);
    let turned = canvases().radius(20).transform(Transform { rotate: 0.3, ..Transform::default() });
    let root = row().pad(24).gap(30).background(PLUM).child(drawing).child(turned);
    compare("rounded-pictures", root, Size::new(420.0, 200.0), 1.0);
}

fn glass(blur: f32) -> Element<()> {
    column().size(80, 50).radius(14).background(Color::WHITE.with_alpha(0.2)).backdrop_blur(blur)
}

#[test]
fn what_is_behind_glass_is_blurred_alike() {
    let place = |left: f32, top: f32, glass: Element<()>| {
        glass.absolute().margin(Insets { top, right: 0.0, bottom: 0.0, left })
    };
    let turned = glass(6.0).transform(Transform { rotate: 0.3, opacity: 0.8, ..Transform::default() });
    let behind = || row().children((0..3).map(|_| stripes())).absolute();
    let root = stack()
        .background(PLUM)
        .child(behind())
        .child(place(10.0, 8.0, glass(2.0)))
        .child(place(100.0, 12.0, glass(9.0)))
        .child(place(200.0, 20.0, turned))
        .child(place(300.0, 40.0, glass(30.0)));
    compare("glass", root, Size::new(360.0, 90.0), 1.5);
    let apart = stack().size(150, 70).radius(20).clip().child(behind()).child(place(30.0, 10.0, glass(5.0)));
    compare("glass-in-a-layer", column().pad(12).background(MAUVE).child(apart), Size::new(180.0, 94.0), 1.0);
}

#[test]
fn layers_before_and_after_glass_match() {
    let photo = || column().size(70, 46).radius(12).clip().child(canvases().shrink(0));
    let faded = || column().opacity(0.6).pad(6).background(MAUVE).child(photo()).child(text("Under").color(CLASH));
    let glassy = stack()
        .size(150, 110)
        .background(PLUM)
        .child(faded())
        .child(glass(6.0).absolute().margin(Insets { left: 30.0, top: 30.0, ..Insets::ZERO }))
        .child(photo().absolute().margin(Insets { left: 76.0, top: 60.0, ..Insets::ZERO }));
    let root = row().pad(10).gap(10).background(Color::BLACK).child(glassy.clone().opacity(0.8)).child(glassy);
    compare("layers-and-glass", root, Size::new(340.0, 130.0), 1.0);
}

#[test]
fn the_end_of_a_board_that_is_zoomed_far_keeps_its_letters() {
    let (Some((device, queue)), fonts) = (headless(), fonts()) else { return };
    let words = "The quick brown fox jumps over the lazy dog, 0123456789 PACK MY BOX WITH FIVE DOZEN LIQUOR JUGS";
    let note = |note: usize| text(format!("{note}: {words}")).font_size([14, 16, 20, 26][note % 4]).width(400);
    let notes = || column().key("board").gap(4).children((0..40).map(|place| note(place).color(Color::WHITE)));
    let whole: Element<()> = column().align(guipui::style::Align::Start).child(notes());
    let tall = Ui::new(Size::new(800.0, 6000.0), whole).with_measure(fonts.clone()).rect("board").height;
    let turned = Transform {
        scale: Point::new(8.0, 8.0),
        origin: Point::ZERO,
        translate: Point::new(0.0, 600.0 - tall * 8.0),
        ..Transform::default()
    };
    let board: Element<()> = stack().fill().background(PLUM).child(notes().size(400, tall).shrink(0).transform(turned));
    let mut ui = Ui::new(Size::new(800.0, 600.0), board).with_measure(fonts.clone());
    let commands = ui.display_list();
    let reference = ui.render(2.0, &fonts, &Textures::new());
    let mut renderer = Renderer::new(device, queue, wgpu::TextureFormat::Rgba8UnormSrgb);
    let drawn = renderer.draw_to_pixmap(&commands, &fonts, reference.width, reference.height, 2.0);
    assert_eq!(drawn.difference(&reference, 8).differing, 0);
}

fn plain(color: [u8; 4], side: u32) -> Pixmap {
    let mut pixels = Pixmap::new(side, side);
    pixels.data.as_chunks_mut::<4>().0.fill(color);
    pixels
}

/// What's kept from one frame to the next is never of use to one that it doesn't suit.
#[test]
fn a_renderer_that_is_kept_draws_as_a_new_one_does() {
    let Some((device, queue)) = headless() else {
        eprintln!("no GPU here");
        return;
    };
    let made = || Renderer::new(device.clone(), queue.clone(), wgpu::TextureFormat::Rgba8UnormSrgb);
    let mut kept = made();
    let fonts = Fonts::new();
    let id = ImageId(3);
    let tiles = || tiled("tile", Size::new(6.0, 6.0)).size(60, 30);
    let pictures = || row().child(image(id, Size::new(30.0, 30.0))).child(tiles()).child(canvases());
    let letters = |sizes: usize| {
        wrap().children((0..sizes).map(|size| text("Mixed, WAGQ & 0123456789").font_size(40 + size * 2).color(PINK)))
    };
    let pages: [(&str, Element<()>, [u8; 4], Size); 9] = [
        ("small", pictures(), [255, 0, 0, 255], Size::new(300.0, 90.0)),
        ("letters", letters(3), [255, 0, 0, 255], Size::new(400.0, 300.0)),
        ("another picture", pictures(), [0, 255, 0, 255], Size::new(300.0, 90.0)),
        ("many letters", letters(70), [0, 255, 0, 255], Size::new(4000.0, 4000.0)),
        ("after the atlas grew", pictures().child(text("abc")), [0, 255, 0, 255], Size::new(360.0, 90.0)),
        ("glass", glass(6.0), [0, 0, 255, 255], Size::new(120.0, 80.0)),
        ("glass at another size", glass(3.0), [0, 0, 255, 255], Size::new(200.0, 60.0)),
        ("nothing", column(), [0, 0, 255, 255], Size::new(20.0, 20.0)),
        ("at the end", pictures(), [0, 0, 255, 255], Size::new(300.0, 90.0)),
    ];
    for (turn, (name, page, color, size)) in pages.into_iter().enumerate() {
        if turn == 2 {
            fonts.load(include_bytes!("../../guipui/tests/fonts/ComicNeue-Bold.ttf").to_vec());
        }
        let commands = Ui::new(size, page).with_measure(fonts.clone()).display_list();
        let draw = |renderer: &mut Renderer| {
            renderer.set_picture(TextureKey::Texture(id), &plain(color, 4));
            renderer.set_picture(TextureKey::Tiled("tile".into()), &plain(color.map(|channel| channel / 2 + 100), 2));
            renderer.draw_to_pixmap(&commands, &fonts, size.width as u32, size.height as u32, 1.0)
        };
        let difference = draw(&mut kept).difference(&draw(&mut made()), 1);
        assert_eq!(difference.differing, 0, "{name}: {difference:?}");
    }
    let commands = Ui::new(Size::new(30.0, 30.0), image::<()>(id, Size::new(30.0, 30.0))).display_list();
    kept.forget_texture(id);
    let gone = kept.draw_to_pixmap(&commands, &fonts, 30, 30, 1.0);
    assert!(gone.data.iter().all(|channel| *channel == 0), "a picture that's gone isn't drawn");
}
