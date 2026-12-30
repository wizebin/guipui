use glam::Vec3;
use guipui::element::{Element, viewport};
use guipui::geometry::Size;
use guipui::paint::Color;
use guipui::paint::image::{ImageId, Pixmap};
use guipui::text::fonts::Fonts;
use guipui::ui::Ui;
use guipui_model::model::{Model, Problem};
use guipui_model::player::Player;
use guipui_model::stage::{Stage, View};
use guipui_wgpu::{Renderer, headless};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const SIDE: u32 = 200;

fn glb(json: &str, floats: &[f32], shorts: &[u16]) -> Vec<u8> {
    let mut data: Vec<u8> = floats.iter().flat_map(|value| value.to_le_bytes()).collect();
    data.extend(shorts.iter().flat_map(|value| value.to_le_bytes()));
    data.resize(data.len().next_multiple_of(4), 0);
    let mut words = json.replace("LENGTH", &data.len().to_string()).into_bytes();
    words.resize(words.len().next_multiple_of(4), b' ');
    let mut file = b"glTF".to_vec();
    let whole = 12 + 8 + words.len() + 8 + data.len();
    file.extend([2, whole as u32, words.len() as u32].into_iter().flat_map(u32::to_le_bytes));
    file.extend(b"JSON");
    file.extend(words);
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(b"BIN\0");
    file.extend(data);
    file
}

/// A strip two high, held at its foot by one joint and at its top by another that turns a quarter to the left.
fn bending() -> Vec<u8> {
    let mut floats: Vec<f32> =
        vec![-0.2, 0.0, 0.0, 0.2, 0.0, 0.0, -0.2, 1.0, 0.0, 0.2, 1.0, 0.0, -0.2, 2.0, 0.0, 0.2, 2.0, 0.0];
    let [foot, top] = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0]];
    floats.extend([foot, foot, top, top, top, top].concat());
    floats.extend([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
    floats.extend([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 1.0]);
    let half = std::f32::consts::FRAC_1_SQRT_2;
    floats.extend([0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, half, half]);
    let mut shorts: Vec<u16> = [0, 1, 0, 0].repeat(6);
    shorts.extend([0, 1, 2, 2, 1, 3, 2, 3, 4, 4, 3, 5]);
    let json = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0,1]}],
        "nodes":[{"mesh":0,"skin":0},{"children":[2]},{"translation":[0,1,0]}],
        "skins":[{"joints":[1,2],"inverseBindMatrices":2}],
        "materials":[{"doubleSided":true,"pbrMetallicRoughness":{"baseColorFactor":[1,0.1,0.1,1],"metallicFactor":0}}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0,"WEIGHTS_0":1,"JOINTS_0":5},"indices":6,"material":0}]}],
        "animations":[{"name":"bend","channels":[{"sampler":0,"target":{"node":2,"path":"rotation"}}],
            "samplers":[{"input":3,"output":4}]}],
        "accessors":[
            {"bufferView":0,"componentType":5126,"count":6,"type":"VEC3","min":[-0.2,0,0],"max":[0.2,2,0]},
            {"bufferView":1,"componentType":5126,"count":6,"type":"VEC4"},
            {"bufferView":2,"componentType":5126,"count":2,"type":"MAT4"},
            {"bufferView":3,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
            {"bufferView":4,"componentType":5126,"count":2,"type":"VEC4"},
            {"bufferView":5,"componentType":5123,"count":6,"type":"VEC4"},
            {"bufferView":6,"componentType":5123,"count":12,"type":"SCALAR"}],
        "bufferViews":[
            {"buffer":0,"byteOffset":0,"byteLength":72},{"buffer":0,"byteOffset":72,"byteLength":96},
            {"buffer":0,"byteOffset":168,"byteLength":128},{"buffer":0,"byteOffset":296,"byteLength":8},
            {"buffer":0,"byteOffset":304,"byteLength":32},{"buffer":0,"byteOffset":336,"byteLength":48},
            {"buffer":0,"byteOffset":384,"byteLength":24}],
        "buffers":[{"byteLength":LENGTH}]}"#;
    glb(json, &floats, &shorts)
}

fn drawn(model: &Model, player: &Player, view: &View) -> Option<Pixmap> {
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
    let mut stage = Stage::new(&device, &queue, FORMAT);
    stage.draw(&device, &queue, &target, (SIDE, SIDE), model, &player.pose(model), view);
    let mut renderer = Renderer::new(device, queue, FORMAT);
    renderer.set_texture(ImageId(1), target);
    let root: Element<()> = viewport(ImageId(1));
    let commands = Ui::new(Size::new(SIDE as f32, SIDE as f32), root).display_list();
    Some(renderer.draw_to_pixmap(&commands, &Fonts::new(), SIDE, SIDE, 1.0))
}

fn reds(picture: &Pixmap, columns: std::ops::Range<u32>) -> usize {
    let red = |column: u32, row: u32| {
        let [red, green, blue, _] = picture.pixel(column, row);
        red > 90 && green < 90 && blue < 90
    };
    columns.map(|column| (0..SIDE).filter(|row| red(column, *row)).count()).sum()
}

#[test]
fn a_skinned_model_bends_at_its_joints() {
    let model = Model::read(&bending()).unwrap();
    assert_eq!((model.triangles(), model.parts(), model.clips().len()), (4, 2, 1));
    let mut player = Player::default();
    let view = View { turn: 0.0, tilt: 0.0, ..View::default() };
    let Some(straight) = drawn(&model, &player, &view) else { return };
    player.play_once(model.find("bend").unwrap());
    player.advance(5.0, &model);
    let bent = drawn(&model, &player, &view).unwrap();
    let left = 0..SIDE / 2 - 30;
    assert_eq!(reds(&straight, left.clone()), 0);
    assert!(reds(&bent, left) > 200, "its top half lies to the left");
    assert_eq!(bent.pixel(2, 2), [0, 0, 0, 255], "on the background it was given");
}

#[test]
fn what_cannot_be_read_says_why() {
    assert!(matches!(Model::read(b"not a model"), Err(Problem::Unreadable(_))));
    let empty =
        glb(r#"{"asset":{"version":"2.0"},"scenes":[{"nodes":[]}],"buffers":[{"byteLength":LENGTH}]}"#, &[0.0], &[]);
    assert_eq!(Model::read(&empty).unwrap_err(), Problem::Empty);
}

#[test]
fn a_clip_played_once_goes_back_to_the_one_before() {
    let model = Model::read(&bending()).unwrap();
    let mut player = Player::default();
    player.play(0);
    player.advance(0.5, &model);
    let turned = |player: &Player| player.pose(&model).joints[2].turn.to_axis_angle().1;
    assert!((turned(&player) - std::f32::consts::FRAC_PI_4).abs() < 0.01);
    player.play_once(0);
    player.advance(0.1, &model);
    assert!(turned(&player) < std::f32::consts::FRAC_PI_4 && turned(&player) > 0.1, "it eases between them");
    for _ in 0..70 {
        player.advance(1.0 / 60.0, &model);
    }
    let first = player.pose(&model);
    player.advance(1.0, &model);
    let again = player.pose(&model);
    let apart = first.joints[2].turn.angle_between(again.joints[2].turn);
    assert!(apart < 0.6, "it loops again: {apart}");
}

#[test]
fn a_node_inside_itself_is_read_and_not_followed_for_ever() {
    let json = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[{"children":[1]},{"children":[0]}],"buffers":[{"byteLength":LENGTH}]}"#;
    assert!(Model::read(&glb(json, &[0.0], &[])).is_err(), "there's nothing to draw in it");
}

#[test]
fn a_file_claiming_more_than_it_could_hold_is_refused() {
    let json = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"mesh":0}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
        "accessors":[{"componentType":5126,"count":4000000000,"type":"VEC3","min":[0,0,0],"max":[1,1,1]}],
        "buffers":[{"byteLength":LENGTH}]}"#;
    assert!(matches!(Model::read(&glb(json, &[0.0], &[])), Err(Problem::Unreadable(_))));
}

#[test]
fn data_that_is_not_what_it_says_is_refused() {
    let swaps = [
        (
            "\"accessors\":[\n            {\"bufferView\":0,\"componentType\":5126",
            "a position of whole numbers",
            "5123",
        ),
        ("\"bufferView\":6,\"componentType\":5123", "an index of fractions", "5126"),
        ("\"bufferView\":5,\"componentType\":5123", "a joint of fractions", "5126"),
        ("\"bufferView\":4,\"componentType\":5126", "a turn of long whole numbers", "5125"),
    ];
    for (place, what, kind) in swaps {
        let swapped = format!("{}{kind}", &place[..place.len() - 4]);
        refuses(place, &swapped, what);
    }
    refuses("\"count\":12,\"type\":\"SCALAR\"", "\"count\":13,\"type\":\"SCALAR\"", "more indices than there are");
    refuses("\"count\":12,\"type\":\"SCALAR\"", "\"count\": 0,\"type\":\"SCALAR\"", "no indices");
    refuses("\"byteOffset\":384,\"byteLength\":24", "\"byteOffset\":984,\"byteLength\":24", "a view past the end");
    refuses("\"count\":2,\"type\":\"MAT4\"", "\"count\":2,\"type\":\"VEC4\"", "a matrix that's a row");
    refuses("\"byteOffset\":0,\"byteLength\":72", "\"byteOffset\":0,\"byteLength\":72,\"byteStride\":8", "overlapping");
    refuses("\"POSITION\":0", "\"POSITION\":70", "positions that aren't listed");
    let mut lost = bending();
    let place = lost.len() - 24;
    lost[place..place + 2].copy_from_slice(&u16::MAX.to_le_bytes());
    assert!(matches!(Model::read(&lost), Err(Problem::Unreadable(_))), "a corner that isn't there");
}

fn refuses(from: &str, to: &str, what: &str) {
    let file = bending();
    let length = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let words = std::str::from_utf8(&file[20..20 + length]).unwrap();
    assert!(words.contains(from), "{from}");
    let mut changed = words.replacen(from, to, 1).into_bytes();
    changed.resize(changed.len().next_multiple_of(4), b' ');
    let mut made = b"glTF".to_vec();
    let rest = &file[20 + length..];
    made.extend(
        [2, (20 + changed.len() + rest.len()) as u32, changed.len() as u32].into_iter().flat_map(u32::to_le_bytes),
    );
    made.extend(b"JSON");
    made.extend(changed);
    made.extend(rest);
    let read = Model::read(&made);
    assert!(matches!(read, Err(Problem::Unreadable(_))), "{what}: {:?}", read.err());
}

#[test]
fn many_nodes_are_put_in_order_quickly() {
    let nodes: Vec<String> = (1..60_000).map(|child| format!("{{\"children\":[{child}]}}")).collect();
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{},{{}}],"buffers":[{{"byteLength":LENGTH}}]}}"#,
        nodes.join(",")
    );
    let started = std::time::Instant::now();
    assert_eq!(Model::read(&glb(&json, &[0.0], &[])).unwrap_err(), Problem::Empty);
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
}

/// A square whose material and node are named, that morphs into one two to its right.
fn sliding() -> Vec<u8> {
    let mut floats = vec![-0.5, -0.5, 0.0, 0.5, -0.5, 0.0, 0.5, 0.5, 0.0, -0.5, 0.5, 0.0];
    floats.extend([2.0, 0.0, 0.0].repeat(4));
    floats.extend([0.0, 1.0, 0.0, 1.0]);
    let json = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[{"children":[1],"name":"body"},{"mesh":0,"name":"hat"}],
        "materials":[{"name":"felt","doubleSided":true,"pbrMetallicRoughness":{"baseColorFactor":[1,0.1,0.1,1]}}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":3,"material":0,"targets":[{"POSITION":1}]}]}],
        "animations":[{"name":"slide","channels":[{"sampler":0,"target":{"node":1,"path":"weights"}}],
            "samplers":[{"input":2,"output":4}]}],
        "accessors":[
            {"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-0.5,-0.5,0],"max":[0.5,0.5,0]},
            {"bufferView":1,"componentType":5126,"count":4,"type":"VEC3"},
            {"bufferView":2,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
            {"bufferView":4,"componentType":5123,"count":6,"type":"SCALAR"},
            {"bufferView":3,"componentType":5126,"count":2,"type":"SCALAR"}],
        "bufferViews":[
            {"buffer":0,"byteOffset":0,"byteLength":48},{"buffer":0,"byteOffset":48,"byteLength":48},
            {"buffer":0,"byteOffset":96,"byteLength":8},{"buffer":0,"byteOffset":104,"byteLength":8},
            {"buffer":0,"byteOffset":112,"byteLength":12}],
        "buffers":[{"byteLength":LENGTH}]}"#;
    glb(json, &floats, &[0, 1, 2, 0, 2, 3])
}

#[test]
fn a_part_morphs_as_its_clip_says() {
    let model = Model::read(&sliding()).unwrap();
    assert_eq!(model.pose(0, 0.25).shapes, [0.25]);
    let view = View { turn: 0.0, tilt: 0.0, zoom: 0.25, ..View::default() };
    let mut player = Player::default();
    let Some(before) = drawn(&model, &player, &view) else { return };
    player.play_once(0);
    player.advance(5.0, &model);
    let after = drawn(&model, &player, &view).unwrap();
    let right = SIDE / 2 + 20..SIDE;
    assert_eq!(reds(&before, right.clone()), 0);
    assert!(reds(&after, right) > 200);
    assert_eq!(reds(&after, 0..SIDE / 2), 0, "none of it is left behind");
}

#[test]
fn a_part_is_found_by_name_to_be_hidden_and_a_material_to_be_painted() {
    let mut model = Model::read(&sliding()).unwrap();
    let hat = model.joint("hat").unwrap();
    assert_eq!((model.joint("shoe"), model.parent(hat)), (None, model.joint("body")));
    assert_eq!(model.bounds_of(hat).unwrap().1.x, 0.5);
    let view = View { turn: 0.0, tilt: 0.0, ..View::default() };
    let blue = model.painted(&[("felt", Color::srgb(0.05, 0.05, 1.0)), ("silk", Color::WHITE)]);
    let Some(picture) = drawn(&blue, &Player::default(), &view) else { return };
    let [red, _, blue, _] = picture.pixel(SIDE / 2, SIDE / 2);
    assert!(blue > red + 60, "{red} {blue}");
    assert!(reds(&drawn(&model, &Player::default(), &view).unwrap(), 0..SIDE) > 200, "the first is as it was");
    let bare = model.only(|part| part != "hat");
    assert_eq!(reds(&drawn(&bare, &Player::default(), &view).unwrap(), 0..SIDE), 0, "it's without its hat");
    model.rest_mut().joints[hat].size = Vec3::ZERO;
    let mut player = Player::default();
    player.play(0);
    assert_eq!(
        reds(&drawn(&model, &player, &view).unwrap(), 0..SIDE),
        0,
        "a clip that leaves it alone keeps it hidden"
    );
}
