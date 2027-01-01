//! A cabinet with a bulging screen and a ball that turns, each with a part of the page on it.

use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use glam::{Mat4, Quat, Vec2, Vec3};
use guipui::paint::Color;
use guipui::paint::panel::Panel;
use guipui_model::cover::Cover;
use guipui_model::light::{Lamp, Shadows, Sky, Sun};
use guipui_model::mesh::{Mesh, Surface};
use guipui_model::model::Model;
use guipui_model::scene::{Camera, Placed, Scene};
use guipui_wgpu::draws::{Draws, Gpu, Place};

pub const LIGHTS: [(&str, Color); 6] = [
    ("Cherry", Color::srgb(0.96, 0.27, 0.36)),
    ("Tangerine", Color::srgb(0.98, 0.56, 0.2)),
    ("Lemon", Color::srgb(0.97, 0.85, 0.3)),
    ("Mint", Color::srgb(0.3, 0.85, 0.6)),
    ("Ocean", Color::srgb(0.25, 0.6, 0.98)),
    ("Grape", Color::srgb(0.65, 0.4, 0.95)),
];
pub const LAMPS: usize = 8;
pub const DARK: Color = Color::srgb(0.07, 0.07, 0.11);

const CASE: Color = Color::srgb(0.2, 0.22, 0.38);
const TRIM: Color = Color::srgb(0.11, 0.11, 0.15);
const SCREEN_HALF: Vec2 = Vec2::new(0.96, 0.72);
/// How far the middle of the glass is in front of its corners.
const BULGE: f32 = 0.24;
const SCREEN: Vec3 = Vec3::new(0.0, 2.35, 0.62);
const CABINET: Vec3 = Vec3::new(-1.75, 0.0, 0.0);
const CABINET_TURN: f32 = 0.3;
const BALL: Vec3 = Vec3::new(1.75, 2.0, 0.4);
const RADIUS: f32 = 1.2;
/// Turns in a second, at most.
const FASTEST: f32 = 0.25;
/// As wide as it has to be seen from its usual distance.
const WIDE: f32 = 1.66;
const AWAY: f32 = 6.6;

struct Turning {
    turn: f32,
    /// From 0 to 1.
    speed: f32,
    light: Color,
    changes: u64,
    frame: u64,
}

struct Inside {
    screen: Panel,
    round: Panel,
    turning: Mutex<Turning>,
    room: Model,
    cabinet: Model,
    glass: Model,
    ball: Model,
}

/// Keep it. A clone is the same arcade.
#[derive(Clone)]
pub struct Arcade(Arc<Inside>);

impl PartialEq for Arcade {
    fn eq(&self, other: &Arcade) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

fn glass(spot: Vec2) -> Vec3 {
    let place = (spot - 0.5) * 2.0;
    let out = BULGE * (1.0 - place.length_squared() * 0.5);
    Vec3::new(place.x * SCREEN_HALF.x, -place.y * SCREEN_HALF.y, out)
}

/// The middle of the picture is in front.
fn round(spot: Vec2) -> Vec3 {
    let (turn, tilt) = ((spot.x - 0.5) * TAU, spot.y * PI);
    Vec3::new(turn.sin() * tilt.sin(), tilt.cos(), turn.cos() * tilt.sin()) * RADIUS
}

fn cabinet() -> Model {
    let edge = SCREEN_HALF + 0.14;
    let (low, high) = (SCREEN.y - edge.y, SCREEN.y + edge.y);
    let side = |x: f32| Mesh::default().block(Vec3::new(x - 0.06, 0.0, -0.7), Vec3::new(x + 0.06, 3.9, 0.95), CASE);
    Mesh::default()
        .with(side(-edge.x - 0.06))
        .with(side(edge.x + 0.06))
        .block(Vec3::new(-edge.x, 0.0, -0.7), Vec3::new(edge.x, low - 0.2, 0.75), TRIM)
        .block(Vec3::new(-edge.x, low - 0.2, -0.7), Vec3::new(edge.x, low, 1.15), CASE)
        .block(Vec3::new(-edge.x, low, -0.7), Vec3::new(edge.x, high, SCREEN.z - 0.02), TRIM)
        .pillar(Vec3::new(-0.55, low, 1.0), 0.22, (0.035, 0.03), 8, TRIM)
        .ball(Vec3::new(-0.55, low + 0.27, 1.0), 0.09, LIGHTS[0].1)
        .pillar(Vec3::new(0.35, low, 1.0), 0.05, (0.08, 0.07), 12, LIGHTS[2].1)
        .pillar(Vec3::new(0.65, low, 1.0), 0.05, (0.08, 0.07), 12, LIGHTS[4].1)
        .into()
}

fn room() -> Model {
    let stand = Vec3::new(BALL.x, 0.0, BALL.z);
    Mesh::default()
        .block(Vec3::new(-9.0, -0.2, -2.0), Vec3::new(9.0, 0.0, 6.0), Color::srgb(0.2, 0.17, 0.27))
        .block(Vec3::new(-9.0, 0.0, -2.2), Vec3::new(9.0, 7.0, -2.0), Color::srgb(0.27, 0.23, 0.38))
        .pillar(stand, BALL.y - RADIUS, (0.55, 0.3), 24, TRIM)
        .into()
}

impl Default for Arcade {
    fn default() -> Arcade {
        let (screen, round_panel) = (Panel::new(400, 300), Panel::new(960, 480));
        let lit = Surface { unlit: true, ..Color::WHITE.into() };
        let worn = |mesh: Mesh, panel: &Panel| -> Model {
            let [width, height] = [panel.size().width, panel.size().height].map(|side| (side * panel.scale()) as u32);
            mesh.pictured(&Arc::new(Cover::shown(panel, width, height))).into()
        };
        let turning = Turning { turn: 0.0, speed: 0.3, light: LIGHTS[4].1, changes: 0, frame: 0 };
        Arcade(Arc::new(Inside {
            glass: worn(Mesh::default().wrapped(16, 12, lit, glass), &screen),
            ball: worn(Mesh::default().wrapped(64, 32, lit, round), &round_panel),
            screen,
            round: round_panel,
            turning: Mutex::new(turning),
            room: room(),
            cabinet: cabinet(),
        }))
    }
}

fn camera(wide: f32, tall: f32) -> Camera {
    let away = AWAY * (WIDE / (wide / tall.max(1.0)).max(0.1)).max(1.0);
    Camera::new(Vec3::new(0.0, 2.6, away), Vec3::new(0.0, 2.0, 0.0))
}

impl Arcade {
    /// The cabinet's.
    pub fn screen(&self) -> &Panel {
        &self.0.screen
    }

    /// All round the ball.
    pub fn round(&self) -> &Panel {
        &self.0.round
    }

    fn turning(&self) -> MutexGuard<'_, Turning> {
        self.0.turning.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set(&self, speed: f32, light: Color) {
        let mut turning = self.turning();
        if (turning.speed, turning.light) != (speed, light) {
            (turning.speed, turning.light) = (speed, light);
            turning.changes += 1;
        }
    }
}

impl Draws for Arcade {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let Inside { room, cabinet, glass, ball, .. } = &*self.0;
        let mut turning = self.turning();
        // Shown in two sizes it's drawn twice in a frame.
        if turning.frame != place.frame {
            turning.turn = (turning.turn + place.seconds * turning.speed * FASTEST).fract();
        }
        turning.frame = place.frame;
        let (turn, speed, light) = (turning.turn, turning.speed, turning.light);
        drop(turning);

        let cabinet_turn = Quat::from_rotation_y(CABINET_TURN);
        let stands = Mat4::from_rotation_translation(cabinet_turn, CABINET);
        let models = [
            Placed::new(room, room.rest()),
            Placed { turn: cabinet_turn, ..Placed::new(cabinet, cabinet.rest()).at(CABINET) },
            Placed { turn: cabinet_turn, ..Placed::new(glass, glass.rest()).at(stands.transform_point3(SCREEN)) },
            Placed { turn: Quat::from_rotation_y(turn * TAU), ..Placed::new(ball, ball.rest()).at(BALL) },
        ];
        let lamp = |place: Vec3| Lamp { place, color: light, strength: 2.4, reach: 7.0 };
        let lamps = [lamp(Vec3::new(0.0, 4.6, 1.5)), lamp(Vec3::new(0.0, 0.8, 2.4))];
        let scene = Scene {
            sun: Sun { toward: Vec3::new(-0.5, 1.2, 1.0), strength: 0.4, ..Sun::default() },
            sky: Sky { strength: 0.6, ..Sky::default() },
            lamps: &lamps,
            shadows: Shadows::Everywhere(Default::default()),
            background: DARK,
            ..Scene::new(camera(place.width as f32, place.height as f32), &models)
        };
        scene.draw(gpu, place);
        speed > 0.0
    }

    fn drawn_from(&self) -> u64 {
        self.turning().changes
    }
}
