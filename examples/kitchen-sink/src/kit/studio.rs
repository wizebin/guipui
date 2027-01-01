//! A room with an easel, a clumsy arm to paint on it with, a television, and a computer that's a part of the page.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use glam::{Quat, Vec2, Vec3};
use guipui::event::{PointerEvent, PointerPhase};
use guipui::geometry::Point;
use guipui::paint::Color;
use guipui::paint::canvas::Canvas;
use guipui::paint::panel::Panel;
use guipui_2d::scene;
use guipui_model::cover::Cover;
use guipui_model::light::{Lamp, Shadows, Sky, Sun};
use guipui_model::mesh::{Mesh, Surface};
use guipui_model::model::Model;
use guipui_model::scene::{Camera, Placed, Scene};
use guipui_wgpu::draws::{Draws, Gpu, Place};

use crate::kit::pond::{Pond, draw_pond};

pub const PAINTS: [(&str, Color); 9] = [
    ("Coral", Color::srgb(0.95, 0.4, 0.36)),
    ("Amber", Color::srgb(0.97, 0.7, 0.2)),
    ("Lemon", Color::srgb(0.98, 0.9, 0.35)),
    ("Moss", Color::srgb(0.45, 0.65, 0.3)),
    ("Lagoon", Color::srgb(0.15, 0.65, 0.65)),
    ("Sky", Color::srgb(0.35, 0.62, 0.95)),
    ("Dusk", Color::srgb(0.38, 0.3, 0.7)),
    ("Rose", Color::srgb(0.92, 0.45, 0.68)),
    ("Ink", Color::srgb(0.12, 0.12, 0.18)),
];
const PAPER: Color = Color::srgb(0.97, 0.95, 0.9);
const WOOD: Color = Color::srgb(0.5, 0.33, 0.2);
const CASE: Color = Color::srgb(0.78, 0.75, 0.68);
const DARK: Color = Color::srgb(0.13, 0.13, 0.16);
const SKIN: Color = Color::srgb(0.88, 0.62, 0.48);

const PIXELS: (u32, u32) = (512, 320);
/// The easel's middle and half its size. It stands at 0 from front to back.
const EASEL: Vec3 = Vec3::new(-0.9, 2.0, 0.0);
const EASEL_HALF: Vec2 = Vec2::new(1.6, 1.0);
const SHOULDER: Vec2 = Vec2::new(0.9, 0.1);
const UPPER: f32 = 1.75;
const LOWER: f32 = 1.55;
const REST: Vec2 = Vec2::new(0.9, 0.85);
/// How hard each joint is pulled to where it should be, and how soon it calms down. It goes too far on purpose.
const PULL: f32 = 42.0;
const CALM: f32 = 3.2;
const STEP: f32 = 1.0 / 120.0;
const SLOWEST: f32 = 0.002;
/// As wide as it has to be seen from its usual distance.
const WIDE: f32 = 1.66;
const AWAY: f32 = 7.2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Brush {
    pub paint: usize,
    /// From 0 to 1.
    pub size: f32,
}

impl Brush {
    pub fn color(&self) -> Color {
        PAINTS[self.paint].1
    }

    fn width(&self) -> f32 {
        6.0 + self.size * 50.0
    }
}

struct Arm {
    /// Of the shoulder, and of the elbow from there.
    angles: Vec2,
    speeds: Vec2,
    toward: Vec2,
    pressing: bool,
    brush: Brush,
    /// Where the brush last was on the easel, in pixels.
    last: Option<Point>,
    changes: u64,
    left_over: f32,
    frame: u64,
}

impl Arm {
    fn hand(&self) -> Vec2 {
        let elbow = SHOULDER + Vec2::from_angle(self.angles.x) * UPPER;
        elbow + Vec2::from_angle(self.angles.x + self.angles.y) * LOWER
    }

    /// What the joints have to be for the hand to get there, or as near as it can.
    fn reaching(&self) -> Vec2 {
        let way = self.toward - SHOULDER;
        let long = way.length().clamp((UPPER - LOWER) + 0.05, UPPER + LOWER - 0.02);
        let bent = (long * long - UPPER * UPPER - LOWER * LOWER) / (2.0 * UPPER * LOWER);
        let elbow = bent.clamp(-1.0, 1.0).acos();
        let shoulder = way.y.atan2(way.x) - (LOWER * elbow.sin()).atan2(UPPER + LOWER * elbow.cos());
        Vec2::new(shoulder, elbow)
    }

    /// Whether it still moves.
    fn goes_on(&mut self, seconds: f32, painting: &Canvas) -> bool {
        self.left_over += seconds.min(0.1);
        let wanted = self.reaching();
        while self.left_over >= STEP {
            self.left_over -= STEP;
            self.speeds += ((wanted - self.angles) * PULL - self.speeds * CALM) * STEP;
            self.angles += self.speeds * STEP;
            self.touch(painting);
        }
        self.speeds.length() > SLOWEST || (wanted - self.angles).length() > SLOWEST
    }

    fn touch(&mut self, painting: &Canvas) {
        let from_corner = self.hand() - (EASEL.truncate() + Vec2::new(-EASEL_HALF.x, EASEL_HALF.y));
        let part = Vec2::new(from_corner.x, -from_corner.y) / (EASEL_HALF * 2.0);
        let on_it = self.pressing && part.cmpge(Vec2::ZERO).all() && part.cmple(Vec2::ONE).all();
        let at = on_it.then(|| Point::new(part.x * PIXELS.0 as f32, part.y * PIXELS.1 as f32));
        let last = std::mem::replace(&mut self.last, at);
        let Some(at) = at.filter(|at| last.is_none_or(|last| (*at - last).length() > 0.5)) else {
            self.last = at.and(last).or(at);
            return;
        };
        let (width, color) = (self.brush.width(), self.brush.color());
        painting.draw(|painter| match last {
            Some(last) => painter.line(last, at, width, color),
            None => painter.circle(at, width * 0.5, color),
        });
    }
}

struct Inside {
    painting: Canvas,
    screen: Panel,
    arm: Mutex<Arm>,
    furniture: Model,
    bone: Model,
    tip: Model,
    shown: [Model; 3],
}

/// Keep it. A clone is the same room.
#[derive(Clone)]
pub struct Studio(Arc<Inside>);

impl PartialEq for Studio {
    fn eq(&self, other: &Studio) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// A block that holds a picture this large, which is on its front, turned and put in the room.
struct Framed {
    middle: Vec3,
    half: Vec2,
    turn: f32,
}

const TELEVISION: Framed = Framed { middle: Vec3::new(-3.9, 1.75, 0.5), half: Vec2::new(0.9, 0.68), turn: 0.5 };
const COMPUTER: Framed = Framed { middle: Vec3::new(2.95, 1.95, 0.5), half: Vec2::new(1.52, 1.14), turn: -0.35 };

impl Framed {
    fn case(&self, edge: f32, deep: f32, color: Color) -> Mesh {
        let (half, edge) = (self.half.extend(0.0), Vec3::new(edge, edge, 0.0));
        let back = -Vec3::Z * deep;
        Mesh::default().block(-half - edge + back, half + edge - Vec3::Z * 0.01, color).moved(self.place())
    }

    fn place(&self) -> glam::Mat4 {
        glam::Mat4::from_rotation_translation(Quat::from_rotation_y(self.turn), self.middle)
    }

    fn picture(&self, cover: Cover) -> Model {
        let surface = Surface { unlit: true, ..Color::WHITE.into() };
        let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(x, y)| Vec3::new(x * self.half.x, y * self.half.y, 0.0));
        Mesh::default().face(&corners, surface).pictured(&Arc::new(cover)).moved(self.place()).into()
    }
}

fn furniture() -> Model {
    let leg = |foot: Vec3| Mesh::default().pillar(foot, 3.3, (0.06, 0.05), 6, WOOD);
    let table = |middle: f32, half: f32, tall: f32| {
        let (low, high) = (Vec3::new(middle - half, 0.0, -0.6), Vec3::new(middle + half, tall, 1.1));
        Mesh::default().block(low, high, Color::srgb(0.36, 0.27, 0.24))
    };
    let easel = Framed { middle: EASEL - Vec3::Z * 0.02, half: EASEL_HALF, turn: 0.0 };
    let tray = EASEL - Vec3::new(0.0, EASEL_HALF.y + 0.1, 0.0);
    Mesh::default()
        .block(Vec3::new(-9.0, -0.2, -2.0), Vec3::new(9.0, 0.0, 6.0), Color::srgb(0.55, 0.42, 0.32))
        .block(Vec3::new(-9.0, 0.0, -2.2), Vec3::new(9.0, 6.0, -2.0), Color::srgb(0.55, 0.63, 0.66))
        .with(leg(Vec3::new(EASEL.x - 1.0, 0.0, -0.2)))
        .with(leg(Vec3::new(EASEL.x + 1.0, 0.0, -0.2)))
        .with(easel.case(0.05, 0.08, WOOD))
        .block(tray - Vec3::new(1.5, 0.05, 0.0), tray + Vec3::new(1.5, 0.03, 0.2), WOOD)
        .with(table(TELEVISION.middle.x, 1.1, 0.9))
        .with(table(COMPUTER.middle.x, 1.6, 0.6))
        .with(TELEVISION.case(0.12, 0.7, DARK))
        .with(COMPUTER.case(0.16, 0.9, CASE))
        .into()
}

impl Default for Studio {
    fn default() -> Studio {
        let (painting, screen) = (Canvas::new(PIXELS.0, PIXELS.1), Panel::new(400, 300));
        let pond = scene::picture(Pond { fish: 7 }, draw_pond);
        let easel = Framed { middle: EASEL, half: EASEL_HALF, turn: 0.0 };
        let shown = [
            easel.picture(Cover::shown(&painting, PIXELS.0, PIXELS.1)),
            TELEVISION.picture(Cover::shown(pond, 320, 240)),
            COMPUTER.picture(Cover::shown(&screen, 800, 600)),
        ];
        let mut arm = Arm {
            angles: Vec2::ZERO,
            speeds: Vec2::ZERO,
            toward: REST,
            pressing: false,
            brush: Brush { paint: 0, size: 0.3 },
            last: None,
            changes: 0,
            left_over: 0.0,
            frame: 0,
        };
        arm.angles = arm.reaching();
        let studio = Studio(Arc::new(Inside {
            painting,
            screen,
            arm: Mutex::new(arm),
            furniture: furniture(),
            bone: Mesh::default().block(Vec3::new(0.0, -0.08, -0.08), Vec3::new(1.0, 0.08, 0.08), SKIN).into(),
            tip: Mesh::default().ball(Vec3::ZERO, 1.0, Color::WHITE).into(),
            shown,
        }));
        studio.wipe();
        studio
    }
}

fn camera(wide: f32, tall: f32) -> Camera {
    let away = AWAY * (WIDE / (wide / tall.max(1.0)).max(0.1)).max(1.0);
    Camera::new(Vec3::new(0.0, 2.3, away), Vec3::new(0.0, 1.85, 0.0))
}

impl Studio {
    pub fn painting(&self) -> &Canvas {
        &self.0.painting
    }

    pub fn screen(&self) -> &Panel {
        &self.0.screen
    }

    fn arm(&self) -> MutexGuard<'_, Arm> {
        self.0.arm.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn hold(&self, brush: Brush) {
        let mut arm = self.arm();
        if arm.brush != brush {
            arm.brush = brush;
            arm.changes += 1;
        }
    }

    pub fn wipe(&self) {
        self.0.painting.draw(|painter| painter.clear(PAPER));
    }

    /// How much of the paper has paint on it, from 0 to 1.
    pub fn covered(&self) -> f32 {
        let pixels = self.0.painting.pixmap();
        let paper = pixels.width as usize * pixels.height as usize;
        let [red, green, blue] = [PAPER.red, PAPER.green, PAPER.blue].map(|part| (part * 255.0).round() as u8);
        let bare = |pixel: &[u8; 4]| [red, green, blue].iter().zip(pixel).all(|(one, other)| one.abs_diff(*other) < 3);
        let painted = pixels.data.as_chunks::<4>().0.iter().filter(|pixel| !bare(pixel)).count();
        painted as f32 / paper.max(1) as f32
    }

    /// The hand goes to where the pointer is over the easel, in its own time, and paints while it's held.
    pub fn follow(&self, event: &PointerEvent) {
        let size = Vec2::new(event.size.width, event.size.height);
        let (start, way) = camera(size.x, size.y).ray(Vec2::new(event.local.x, event.local.y), size);
        let mut arm = self.arm();
        arm.pressing = event.phase != PointerPhase::Up;
        arm.toward = if arm.pressing { (start - way * (start.z / way.z)).truncate() } else { REST };
        arm.changes += 1;
    }
}

impl Draws for Studio {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        let Inside { painting, furniture, bone, tip, shown, .. } = &*self.0;
        let mut arm = self.arm();
        // Shown in two sizes it's drawn twice in a frame.
        let seconds = if arm.frame == place.frame { 0.0 } else { place.seconds };
        arm.frame = place.frame;
        let moves = arm.goes_on(seconds, painting);
        let (upper, lower) = (arm.angles.x, arm.angles.x + arm.angles.y);
        let (hand, color, width) = (arm.hand(), arm.brush.color(), arm.brush.width());
        let lifted = if arm.pressing { 0.12 } else { 0.35 };
        drop(arm);

        let limb = |from: Vec2, angle: f32, long: f32| Placed {
            turn: Quat::from_rotation_z(angle),
            size: Vec3::new(long, 1.0, 1.0),
            ..Placed::new(bone, bone.rest()).at(from.extend(lifted))
        };
        let elbow = SHOULDER + Vec2::from_angle(upper) * UPPER;
        let ball = |at: Vec2, size: f32| Placed::new(tip, tip.rest()).at(at.extend(lifted)).sized(size);
        let mut models = vec![
            Placed::new(furniture, furniture.rest()),
            limb(SHOULDER, upper, UPPER),
            limb(elbow, lower, LOWER),
            ball(SHOULDER, 0.14).tinted(SKIN),
            ball(elbow, 0.12).tinted(SKIN),
            ball(hand, 0.03 + width / PIXELS.0 as f32 * EASEL_HALF.x).tinted(color),
        ];
        models.extend(shown.iter().map(|shown| Placed::new(shown, shown.rest())));
        let lamps = [Lamp { place: Vec3::new(0.0, 4.5, 2.5), strength: 2.0, reach: 9.0, ..Lamp::default() }];
        let scene = Scene {
            sun: Sun { toward: Vec3::new(-0.5, 1.2, 1.0), strength: 0.5, ..Sun::default() },
            sky: Sky { strength: 0.8, ..Sky::default() },
            lamps: &lamps,
            shadows: Shadows::Everywhere(Default::default()),
            background: DARK,
            ..Scene::new(camera(place.width as f32, place.height as f32), &models)
        };
        scene.draw(gpu, place);
        moves
    }

    fn drawn_from(&self) -> u64 {
        self.arm().changes
    }
}
