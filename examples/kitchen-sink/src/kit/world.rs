use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use glam::{Vec2, Vec3};
use guipui::event::{PointerEvent, PointerPhase};
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::paint::image::ImageId;
use guipui_model::light::{Fog, Lamp, Shadows, Sky, Sun};
use guipui_model::mesh::{Corner, Mesh, Surface};
use guipui_model::model::Model;
use guipui_model::picture::Picture;
use guipui_model::scene::{Camera, Lens, Placed, Scene};
use guipui_model::stage::{Stage, View};
use guipui_window::{VIEWPORT_FORMAT, Viewport, ViewportFrame};

use crate::kit::creature::KINDS;

pub const PICTURE: ImageId = ImageId(2);
const FIRST_PORTRAIT: u64 = 10;
const PORTRAIT: u32 = 128;
const EACH: usize = 8;
const HALF: i32 = 13;
const GROUND: i32 = 1;
const CELLS: u32 = 3;
const CELL: u32 = 16;
/// Over the heads of those in the house, and under its roof.
const OPENED: f32 = 3.01;
const PACE: f32 = 0.011;

/// What the page asks of the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    /// How much of the day has gone, from midnight.
    pub day: f32,
    pub foggy: bool,
    pub shadows: bool,
    /// Without the roof of the house.
    pub open: bool,
    pub playing: bool,
}

struct Keeping {
    weather: Weather,
    turn: f32,
    tilt: f32,
    held: Option<Point>,
    changed: bool,
}

/// A small world of blocks, shared between the page and the viewport that draws it.
#[derive(Clone)]
pub struct World(Arc<Mutex<Keeping>>);

impl Default for World {
    fn default() -> World {
        let weather = Weather { day: 0.4, foggy: false, shadows: true, open: false, playing: true };
        World(Arc::new(Mutex::new(Keeping { weather, turn: 0.6, tilt: 0.55, held: None, changed: true })))
    }
}

impl PartialEq for World {
    fn eq(&self, other: &World) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl World {
    fn keeping(&self) -> MutexGuard<'_, Keeping> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn show(&self, weather: Weather) {
        let mut keeping = self.keeping();
        keeping.changed |= keeping.weather != weather;
        keeping.weather = weather;
    }

    pub fn follow(&self, event: &PointerEvent) {
        let mut keeping = self.keeping();
        match event.phase {
            PointerPhase::Down => keeping.held = Some(event.position),
            PointerPhase::Move => {
                let Some(from) = keeping.held.replace(event.position) else { return };
                let by = event.position - from;
                keeping.turn -= by.x * PACE;
                keeping.tilt = (keeping.tilt + by.y * PACE).clamp(0.1, 1.5);
                keeping.changed = true;
            }
            PointerPhase::Up => keeping.held = None,
        }
    }

    pub fn viewport(&self) -> Box<dyn Viewport> {
        Box::new(Pen { world: self.clone(), drawn: None, passed: 0.0 })
    }
}

pub fn portrait(kind: usize) -> ImageId {
    ImageId(FIRST_PORTRAIT + kind as u64)
}

#[derive(Clone, Copy)]
enum Block {
    Grass,
    Earth,
    Brick,
    Plank,
}

impl Block {
    /// Which cell of the picture it has, and its colour as light.
    fn look(self) -> (u32, Vec3) {
        match self {
            Block::Grass => (0, Vec3::new(0.13, 0.33, 0.07)),
            Block::Earth => (0, Vec3::new(0.24, 0.13, 0.07)),
            Block::Brick => (1, Vec3::new(0.45, 0.17, 0.12)),
            Block::Plank => (2, Vec3::new(0.42, 0.26, 0.12)),
        }
    }
}

fn height(x: i32, z: i32) -> i32 {
    let out = Vec2::new(x as f32 + 0.5, z as f32 + 0.5).length();
    let hill = ((x as f32 * 0.7).sin() + (z as f32 * 0.6).cos()) * (out - 9.5).clamp(0.0, 1.5);
    GROUND + hill.round().max(0.0) as i32
}

fn block(x: i32, y: i32, z: i32) -> Option<Block> {
    if !(-HALF..HALF).contains(&x) || !(-HALF..HALF).contains(&z) || y < 0 {
        return None;
    }
    let tall = height(x, z);
    if y < tall {
        return Some(if y + 1 == tall { Block::Grass } else { Block::Earth });
    }
    let house = (-4..4).contains(&x) && (-3..3).contains(&z);
    let wall = house && (x == -4 || x == 3 || z == -3 || z == 2);
    let door = z == 2 && (-1..1).contains(&x) && y < GROUND + 3;
    match y - GROUND {
        0..=3 if wall && !door => Some(Block::Brick),
        4 if house => Some(Block::Plank),
        _ => None,
    }
}

/// Speckles, bricks and planks, with how they lean.
fn blocks_picture() -> Picture {
    let level = |cell: u32, x: u32, y: u32| {
        let speck = ((x * 7 + y * 13 + x * y * 5) % 11) as f32 / 11.0;
        let seam = match cell {
            1 => y.is_multiple_of(4) || (x + y / 4 * 4).is_multiple_of(8),
            2 => y.is_multiple_of(8),
            _ => false,
        };
        if seam { 0.45 } else { 0.78 + speck * 0.22 }
    };
    let (mut colors, mut bumps) = (Vec::new(), Vec::new());
    for row in 0..CELLS * CELL {
        let (cell, y) = (row / CELL, row % CELL);
        for x in 0..CELL {
            let here = level(cell, x, y);
            let shade = (here * 255.0) as u8;
            colors.extend([shade, shade, shade, 255]);
            let lean = |other: f32| (128.0 + (here - other) * 150.0).clamp(0.0, 255.0) as u8;
            bumps.extend([lean(level(cell, (x + 1) % CELL, y)), lean(level(cell, x, (y + 1) % CELL)), 230, 255]);
        }
    }
    Picture::new(CELL, CELLS * CELL, colors).cells(CELL).sharp().bumps(bumps)
}

fn blocks() -> Model {
    let (mut corners, mut indices) = (Vec::new(), Vec::new());
    let all = (-HALF..HALF).flat_map(|x| (-HALF..HALF).flat_map(move |z| (0..8).map(move |y| (x, y, z))));
    for (x, y, z) in all {
        let Some(own) = block(x, y, z) else { continue };
        let middle = Vec3::new(x as f32, y as f32, z as f32) + 0.5;
        let (cell, shade) = own.look();
        for normal in [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z] {
            let [across, up, along] = normal.as_ivec3().to_array();
            if block(x + across, y + up, z + along).is_some() {
                continue;
            }
            let top = if normal.y.abs() > 0.5 { Vec3::NEG_Z * normal.y } else { Vec3::Y };
            let right = top.cross(normal);
            let first = corners.len() as u32;
            for (side, over) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                let spot = Vec2::new(side + 0.5, (cell as f32 + 0.5 - over) / CELLS as f32);
                let place = middle + normal * 0.5 + right * side + top * over;
                corners.push(Corner { place, normal, shade: shade.extend(1.0), spot });
            }
            indices.extend([0, 1, 2, 0, 2, 3].map(|corner| corner + first));
        }
    }
    let ground = Surface { rough: 1.0, ..Color::WHITE.into() };
    Mesh::default().triangles(&corners, &indices, ground).pictured(&Arc::new(blocks_picture())).into()
}

struct Drawn {
    stage: Stage,
    blocks: Model,
    lantern: Model,
    beam: Model,
    creatures: Vec<Model>,
}

impl Drawn {
    fn new(frame: &ViewportFrame) -> Drawn {
        let light = Surface { unlit: true, ..Color::srgb(1.0, 0.82, 0.45).into() };
        let beam = Surface { adds: true, unlit: true, both_sides: true, ..Color::srgb(0.1, 0.22, 0.4).into() };
        let mut drawn = Drawn {
            stage: Stage::new(frame.device, frame.queue, VIEWPORT_FORMAT),
            blocks: blocks(),
            lantern: Mesh::default().ball(Vec3::ZERO, 0.2, light).into(),
            beam: Mesh::default().pillar(Vec3::ZERO, 7.0, (0.8, 0.8), 24, beam).into(),
            creatures: KINDS.iter().filter_map(|kind| Model::read(kind.file).ok()).collect(),
        };
        drawn.draw_portraits(frame);
        drawn
    }

    fn draw_portraits(&mut self, frame: &ViewportFrame) {
        for (kind, model) in self.creatures.iter().enumerate() {
            let target = frame.picture(portrait(kind), PORTRAIT, PORTRAIT);
            let view = View { turn: PI - 0.5, background: Color::TRANSPARENT, ..View::default() };
            let size = (PORTRAIT, PORTRAIT);
            self.stage.draw(frame.device, frame.queue, &target, size, model, model.rest(), &view);
        }
    }
}

struct Pen {
    world: World,
    drawn: Option<Drawn>,
    passed: f32,
}

fn mixed(one: Color, two: Color, part: f32) -> Color {
    let mix = |one: f32, two: f32| one + (two - one) * part;
    Color::srgb(mix(one.red, two.red), mix(one.green, two.green), mix(one.blue, two.blue))
}

impl Viewport for Pen {
    fn draw(&mut self, frame: &ViewportFrame) -> bool {
        if frame.new_device {
            self.drawn = None;
        }
        let Drawn { stage, blocks, lantern, beam, creatures } = self.drawn.get_or_insert_with(|| Drawn::new(frame));
        let mut keeping = self.world.keeping();
        let Weather { day, foggy, shadows, open, playing } = keeping.weather;
        if !(std::mem::take(&mut keeping.changed) || playing || frame.fresh) {
            return false;
        }
        if playing {
            self.passed += frame.seconds;
        }

        let hour = (day - 0.25) * TAU;
        let high = hour.sin().max(0.0).sqrt();
        let toward = Vec3::new(hour.cos(), hour.sin().abs().max(0.15), 0.45);
        let sun = if hour.sin() > 0.0 {
            Sun {
                toward,
                color: Color::srgb(1.0, 0.75 + high * 0.23, 0.55 + high * 0.4),
                strength: 0.1 + high * 0.8,
                ..Sun::default()
            }
        } else {
            Sun { toward, color: Color::srgb(0.7, 0.78, 1.0), strength: 0.1, ..Sun::default() }
        };
        let night = Color::srgb(0.03, 0.04, 0.1);
        let clear = mixed(night, Color::srgb(0.5, 0.72, 0.93), high);
        let background = if foggy { mixed(clear, Color::srgb(0.7, 0.72, 0.75), 0.6 * high + 0.1) } else { clear };

        let near = |place: Vec3| Lamp { place, color: Color::srgb(1.0, 0.7, 0.35), strength: 1.5, reach: 7.0 };
        let lamps =
            [(0.0, 2.6), (-8.0, 5.0), (8.0, -5.0), (6.5, 7.5)].map(|(x, z)| near(Vec3::new(x, GROUND as f32 + 2.4, z)));
        let inside = near(Vec3::new(0.0, GROUND as f32 + 1.8, 0.0));
        let lit = [lamps.as_slice(), &[inside]].concat();

        let passed = self.passed;
        let doing = |kind: usize, clip: &str, late: f32| {
            let model = &creatures[kind];
            let clip = model.find(clip).unwrap_or(0);
            let long = model.clips().get(clip).map_or(1.0, |clip| clip.seconds).max(0.1);
            model.pose(clip, (passed + late) % long)
        };
        let walkers: Vec<_> = (0..creatures.len() * EACH)
            .map(|one| {
                let kind = one % creatures.len();
                (one, kind, doing(kind, KINDS[kind].loops[1].1, one as f32 * 0.37))
            })
            .collect();
        let tall = |kind: usize, wanted: f32| {
            let (low, high) = creatures[kind].bounds();
            wanted / (high.y - low.y).max(0.01)
        };
        let ground = Placed::new(blocks, blocks.rest());
        let mut models = vec![if open { ground.cut(OPENED) } else { ground }];
        models.extend(walkers.iter().map(|(one, kind, pose)| {
            let round = *one as f32 / walkers.len() as f32 * TAU + passed * 0.08;
            let out = 7.2 + (one % 3) as f32 * 0.9;
            Placed::new(&creatures[*kind], pose)
                .at(Vec3::new(round.sin() * out, GROUND as f32, round.cos() * out))
                .turned(round - PI * 0.5)
                .sized(tall(*kind, 1.3))
        }));
        let resting: Vec<_> = (0..creatures.len()).map(|kind| doing(kind, KINDS[kind].loops[0].1, 0.0)).collect();
        models.extend(resting.iter().enumerate().map(|(kind, pose)| {
            Placed::new(&creatures[kind], pose)
                .at(Vec3::new(kind as f32 * 2.0 - 2.0, GROUND as f32, -0.5))
                .turned(PI)
                .sized(tall(kind, 1.5))
                .outlined(Color::srgb(0.4, 0.95, 1.0))
        }));
        models.extend(lamps.iter().map(|lamp| Placed::new(lantern, lantern.rest()).at(lamp.place).shadowless()));
        let shaft = Vec3::new(-8.0, GROUND as f32, -6.0);
        models.push(Placed::new(beam, beam.rest()).at(shaft).shadowless());

        let (turn, tilt) = (keeping.turn, keeping.tilt);
        let from = Vec3::new(turn.sin() * tilt.cos(), tilt.sin(), turn.cos() * tilt.cos());
        let toward = Vec3::Y * 1.5;
        let camera = Camera::new(toward + from * 25.0, toward).lens(Lens::Deep(0.75));
        let usual = Scene::new(camera, &models);
        let scene = Scene {
            sun,
            sky: Sky { strength: 0.12 + high * 0.88, ..Sky::default() },
            lamps: if high < 0.6 { &lit } else { &[] },
            fog: foggy.then_some(Fog { color: background, start: 14.0, end: 42.0 }),
            shadows: if shadows { usual.shadows } else { Shadows::None },
            background,
            ..usual
        };
        stage.draw_scene(frame.device, frame.queue, frame.target, (frame.width, frame.height), &scene);
        playing
    }
}
