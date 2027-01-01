//! Drawing with what a window has on its GPU, and with pictures that change on the models.

use std::sync::Arc;

use glam::{Mat3, Mat4, Vec3, Vec4};
use guipui::paint::bent::Bent;
use guipui::paint::picture::{Picture, Shows};
use guipui::paint::projection::Projection;
use guipui_wgpu::draws::{FORMAT, Gpu, Place, Shown};

use crate::bent::Seen;
use crate::model::{Flat, Model};
use crate::pose::Pose;
use crate::quick::ByNumber;
use crate::scene::{Placed, Scene};
use crate::stage::{Stage, View, alone, sides};

/// What the covers in a scene show, for `Stage::wear`.
#[derive(Default)]
pub struct Worn(pub(crate) ByNumber<Shown>);

/// A `Stage` that's shared by nothing but these, as another may have other samples.
struct Own(Stage);

impl Scene<'_> {
    /// Draws it in a `Draws`, with a `Stage` that's shared by all in the window that are drawn this way.
    pub fn draw(&self, gpu: &Gpu, place: &Place) {
        // One of these may be drawn with the stage too, so they come first.
        let worn = self.worn(gpu, place);
        let mut stage = gpu.shared(|device, queue| Own(Stage::new(device, queue, FORMAT)));
        stage.0.wear(worn);
        stage.0.draw_scene(place.target, (place.width, place.height), self);
    }

    /// What's `shown` on the models in view, drawn first if it has to be. It's for a `Stage` of your own, and has to come
    /// before borrowing that from `gpu.shared`.
    pub fn worn(&self, gpu: &Gpu, place: &Place) -> Worn {
        let seen = self.camera.matrix(place.width as f32 / place.height.max(1) as f32);
        let (sides, mut worn, mut places) = (sides(&seen), Worn::default(), Vec::new());
        for placed in self.models {
            let Some(cover) = placed.model.picture.as_deref() else { continue };
            let Some(picture) = cover.shown.as_ref() else { continue };
            let whole = placed.matrix();
            let (middle, reach) = placed.ball(&whole);
            if sides.iter().any(|side| side.dot(middle.extend(1.0)) < -reach) {
                continue;
            }
            worn.0.entry(cover.id).or_insert_with(|| gpu.shown(picture, (cover.width, cover.height), place));
            let bone = placed.model.bones(placed.pose).first().copied().unwrap_or(Mat4::IDENTITY);
            let whole = seen * whole * bone;
            // Only what can be pressed has to be found.
            if !picture.has_panel() {
                continue;
            }
            let flat = placed.model.flat();
            if !flat.is_empty() {
                places.extend(flat.iter().filter_map(|flat| on_screen(flat, &whole, picture)));
            } else if let Some(wrap) = placed.model.wrap() {
                let middle = seen * middle.extend(1.0);
                let bent: Arc<dyn Bent> = Arc::new(Seen::new(wrap.clone(), whole));
                places.push((far(middle), Shows::bent(picture, bent)));
            } else {
                placed.model.warn_of_copies(picture);
            }
        }
        places.sort_by(|(one, _), (other, _)| other.total_cmp(one));
        places.into_iter().for_each(|(_, shows)| gpu.shows(shows));
        worn
    }
}

/// How far its middle is, and where the picture on it is in what's seen, unless it's behind that or turned away.
fn on_screen(flat: &Flat, seen: &Mat4, picture: &Picture) -> Option<(f32, Shows)> {
    let Flat { corner, across, down, part, mirrored, both_sides } = *flat;
    let [across, down, corner] = [across.extend(0.0), down.extend(0.0), corner.extend(1.0)].map(|part| *seen * part);
    let at = |x: f32, y: f32| corner + across * x + down * y;
    let all = [(part.x, part.y), (part.right(), part.y), (part.x, part.bottom()), (part.right(), part.bottom())];
    if all.iter().all(|(x, y)| at(*x, *y).w <= 0.0) {
        return None;
    }
    let flatly = |part: Vec4| Vec3::new(part.x, part.y, part.w);
    // Down a picture is clockwise from across it, seen from its front.
    let faces = (flatly(across).cross(flatly(down)).dot(flatly(corner)) < 0.0) != mirrored;
    if !faces && !both_sides {
        return None;
    }
    let row = |to: fn(Vec4) -> f32| [across, down, corner].map(to);
    let rows = [row(|part| (part.x + part.w) * 0.5), row(|part| (part.w - part.y) * 0.5), row(|part| part.w)];
    let middle = at(part.x + part.width * 0.5, part.y + part.height * 0.5);
    let shows = Shows::flat(picture, Projection(rows.concat().try_into().ok()?), part);
    // How deep it is goes evenly across what's seen.
    let back = Mat3::from_cols_array_2d(&rows).transpose().inverse();
    let deep = back.transpose() * Vec3::from(row(|part| part.z));
    Some((far(middle), if deep.is_finite() { shows.deep([deep.z, deep.x, deep.y]) } else { shows }))
}

/// One that goes past whoever looks is nearer than any that doesn't.
fn far(middle: Vec4) -> f32 {
    if middle.w > 0.0 { middle.z / middle.w } else { f32::NEG_INFINITY }
}

impl View {
    /// Draws one model in a `Draws`, as large as fits, as `Scene::draw` does.
    pub fn draw(&self, gpu: &Gpu, place: &Place, model: &Model, pose: &Pose) {
        let models = [Placed::new(model, pose)];
        alone(model, self, &models, place.width as f32 / place.height.max(1) as f32).draw(gpu, place);
    }
}
