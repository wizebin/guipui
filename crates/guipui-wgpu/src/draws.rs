//! Elements that are drawn with wgpu by what they're given.

mod inside;
mod panels;

pub use inside::Shown;

use std::any::{Any, TypeId, type_name};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::ptr::fn_addr_eq;
use std::sync::{Mutex, MutexGuard, PoisonError};

use guipui::element::{self, Element};
use guipui::geometry::Rect;
use guipui::paint::canvas::Canvas;
use guipui::paint::display::DrawCommand;
use guipui::paint::image::{ImageSource, fitted, snap};
use guipui::paint::panel::Panel;
use guipui::paint::picture::{Picture, Shows};
use guipui::paint::projection::Projection;
use guipui::paint::raster::{PixelRect, Placing, at_detail, picture_detail};
use guipui_gpu::mesh::TextureKey;

use crate::draws::inside::{At, with_pictures};
use crate::write_part;

/// What `Place::target` has for its format. Its colours have their alpha multiplied in, as light.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Draws an element with wgpu. It's shared with the window, so what it needs of the GPU goes in `Gpu::shared`.
pub trait Draws: Any + Send + Sync {
    /// The target keeps its picture, and this is called only for a new one, after `Picture::changed`, once `drawn_from` is
    /// something else, and for as long as it returns true.
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool;

    /// Asked for each of the window's frames: what stands for all it draws from that changes by itself, such as a hash of it.
    fn drawn_from(&self) -> u64 {
        0
    }

    /// Whether it adds to what's in the target, so that its picture is kept even while nothing shows it.
    fn keeps(&self) -> bool {
        false
    }

    /// How many of the screen's pixels an element is drawn with along each side, where 1 is all of them. A phone has more
    /// than a scene needs, and a GPU with fewer to fill is quicker and cooler: at 0.67 there's less than half as much to do.
    /// A `Picture` with a size of its own has all of that.
    fn sharpness(&self) -> f32 {
        1.0
    }
}

/// Where to draw.
#[non_exhaustive]
pub struct Place<'place> {
    pub target: &'place wgpu::TextureView,
    pub width: u32,
    pub height: u32,
    /// How many pixels there are to each of the interface's. There are more where it's zoomed into, so that it's sharp.
    pub scale: f32,
    /// How much of `scale` is for where it's zoomed into, and for its `sharpness`. Without that, `scale` is the window's.
    pub zoom: f32,
    /// It has a size of its own, or that `Gpu::picture` was asked for, and not that of an element.
    pub inside: bool,
    /// Since the window's last frame, and up to a tenth after a rest. `App::frame` is better for moving things on.
    pub seconds: f32,
    /// How long something in this window has been moving, for what goes round and round.
    pub time: f32,
    /// Which of the window's frames this is: the same each time something is drawn in one.
    pub frame: u64,
    /// There's nothing of it in the target yet, which may have something else's picture.
    pub fresh: bool,
}

impl<'place> Place<'place> {
    /// For drawing without a window. `time` and `seconds` are 0 until you say.
    pub fn new(target: &'place wgpu::TextureView, width: u32, height: u32, scale: f32) -> Place<'place> {
        Place { target, width, height, scale, zoom: 1.0, inside: false, seconds: 0.0, time: 0.0, frame: 0, fresh: true }
    }
}

/// What `Gpu::shared` keeps can go to another thread, except in a browser, where nothing of wgpu's can.
#[cfg(not(target_arch = "wasm32"))]
pub trait Shareable: Any + Send {}
#[cfg(not(target_arch = "wasm32"))]
impl<Kind: Any + Send> Shareable for Kind {}
#[cfg(target_arch = "wasm32")]
pub trait Shareable: Any {}
#[cfg(target_arch = "wasm32")]
impl<Kind: Any> Shareable for Kind {}

#[cfg(not(target_arch = "wasm32"))]
type Kept = Box<dyn Any + Send>;
#[cfg(target_arch = "wasm32")]
type Kept = Box<dyn Any>;

/// What's kept for all that's drawn with one GPU. Each window has its own, so this is only for drawing without one.
#[derive(Default)]
pub struct Shared(Mutex<HashMap<TypeId, Option<Kept>>>);

impl Shared {
    fn held(&self) -> MutexGuard<'_, HashMap<TypeId, Option<Kept>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The GPU a window is drawn with.
pub struct Gpu<'gpu> {
    pub device: &'gpu wgpu::Device,
    pub queue: &'gpu wgpu::Queue,
    shared: &'gpu Shared,
    /// What's being drawn.
    own: Option<&'gpu Picture>,
    /// What was shown with `picture`, and whether any of it moves.
    inside: RefCell<Vec<Key>>,
    moves: Cell<bool>,
    shows: RefCell<Vec<Shows>>,
}

/// Something of `Gpu::shared`, to use until this is dropped.
pub struct Borrowed<'gpu, Kind: Shareable> {
    shared: &'gpu Shared,
    /// It's only taken out as this is dropped.
    one: Option<Box<Kind>>,
}

impl<Kind: Shareable> Deref for Borrowed<'_, Kind> {
    type Target = Kind;

    fn deref(&self) -> &Kind {
        self.one.as_ref().expect("it's here until it's dropped")
    }
}

impl<Kind: Shareable> DerefMut for Borrowed<'_, Kind> {
    fn deref_mut(&mut self) -> &mut Kind {
        self.one.as_mut().expect("it's here until it's dropped")
    }
}

impl<Kind: Shareable> Drop for Borrowed<'_, Kind> {
    fn drop(&mut self) {
        let one = self.one.take().map(|one| -> Kept { one });
        self.shared.held().insert(TypeId::of::<Kind>(), one);
    }
}

impl<'gpu> Gpu<'gpu> {
    pub fn new(device: &'gpu wgpu::Device, queue: &'gpu wgpu::Queue, shared: &'gpu Shared) -> Gpu<'gpu> {
        Gpu {
            device,
            queue,
            shared,
            own: None,
            inside: RefCell::default(),
            moves: Cell::new(false),
            shows: RefCell::default(),
        }
    }

    /// Says where what's being drawn shows another picture, from the back to the front: where each place of that is on this,
    /// with both 1 wide and 1 tall and y down, and which part of it shows, or `WHOLE`. So a `Panel` that's shown there can be
    /// pressed. What's here to draw scenes with says so by itself.
    pub fn places(&self, picture: &Picture, place: Projection, part: Rect) {
        self.shows(Shows::flat(picture, place, part));
    }

    /// The same for one that's shown in any way, as on something bent.
    pub fn shows(&self, shows: Shows) {
        self.shows.borrow_mut().push(shows);
    }

    /// One of a kind for all that's drawn with this GPU, such as pipelines. It's made when it's first asked for, and again
    /// after the GPU was reset. Ask with a type of your own, as another library may share the same of someone else's.
    ///
    /// # Panics
    ///
    /// If it's asked for again before it's dropped.
    #[track_caller]
    pub fn shared<Kind: Shareable>(
        &self,
        make: impl FnOnce(&wgpu::Device, &wgpu::Queue) -> Kind,
    ) -> Borrowed<'gpu, Kind> {
        let had = self.shared.held().get_mut(&TypeId::of::<Kind>()).map(Option::take);
        let one = match had {
            Some(Some(kept)) => {
                let kept: Box<dyn Any> = kept;
                kept.downcast().expect("it's kept by what kind it is")
            }
            Some(None) => panic!("{} is in use already", type_name::<Kind>()),
            None => {
                let made = Box::new(make(self.device, self.queue));
                self.shared.held().insert(TypeId::of::<Kind>(), None);
                made
            }
        };
        Borrowed { shared: self.shared, one: Some(one) }
    }
}

type Alike = fn(&dyn Any, &dyn Any) -> bool;

struct Held {
    draws: Box<dyn Draws>,
    alike: Alike,
}

impl PartialEq for Held {
    fn eq(&self, other: &Held) -> bool {
        (self.alike)(&*self.draws, &*other.draws)
    }
}

/// To show with `guipui::element::picture`, as large as that is. Keep it, and call its `changed` to have it drawn again.
/// Without a GPU nothing is drawn, so what's behind it in a `stack` shows instead.
/// Another that's equal to it is taken to draw the same. For one with state of its own, only a copy of it should be equal.
pub fn picture<Kind: Draws + PartialEq>(draws: Kind) -> Picture {
    let alike: Alike = |mine, theirs| {
        mine.downcast_ref::<Kind>().zip(theirs.downcast_ref()).is_some_and(|(mine, theirs)| mine == theirs)
    };
    Picture::new(Held { draws: Box::new(draws), alike })
}

/// An element that this draws, as large as it can be. There's nothing to keep: while one that's equal to it is rendered in
/// its place, the first stays and isn't drawn again.
pub fn drawn_by<M: Clone, Kind: Draws + PartialEq>(draws: Kind) -> Element<M> {
    element::picture(picture(draws)).fill()
}

type Draw<Deps> = fn(&Deps, &Gpu, &Place) -> bool;

struct Painting<Deps> {
    deps: Deps,
    draw: Draw<Deps>,
}

impl<Deps: PartialEq> PartialEq for Painting<Deps> {
    fn eq(&self, other: &Painting<Deps>) -> bool {
        fn_addr_eq(self.draw, other.draw) && self.deps == other.deps
    }
}

impl<Deps: Send + Sync + 'static> Draws for Painting<Deps> {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        (self.draw)(&self.deps, gpu, place)
    }
}

/// An element that `draw` draws, again whenever `deps` aren't what they were. `draw` can't capture anything, so whatever it
/// shows must come through them.
pub fn raw<M: Clone, Deps: PartialEq + Send + Sync + 'static>(deps: Deps, draw: Draw<Deps>) -> Element<M> {
    drawn_by(Painting { deps, draw })
}

/// What's drawn and how large it's laid out, or was asked for.
type Key = (u64, (u32, u32));

struct Target {
    key: Key,
    /// Of its texture, which has more where it's zoomed into.
    pixels: (u32, u32),
    view: wgpu::TextureView,
    moves: bool,
    /// As it was drawn.
    revision: u64,
    from: u64,
    inside: Vec<Key>,
}

/// As in `Place`.
struct Moment {
    scale: f32,
    zoom: f32,
    seconds: f32,
    time: f32,
    frame: u64,
    fresh: bool,
    inside: bool,
}

/// What's been drawn for the elements that show.
#[derive(Default)]
pub(crate) struct Targets {
    pub(crate) shared: Shared,
    targets: Vec<Target>,
    /// In an `f32` a frame is too little to add after a few days.
    time: f64,
    frame: u64,
}

impl Target {
    fn new(device: &wgpu::Device, key: Key, pixels: (u32, u32)) -> Target {
        Target::of(key, pixels, texture(device, pixels))
    }

    fn of(key: Key, pixels: (u32, u32), view: wgpu::TextureView) -> Target {
        Target { key, pixels, view, moves: false, revision: 0, from: 0, inside: Vec::new() }
    }

    /// Draws it if it has to be, and returns whether it did.
    fn refresh(
        &mut self,
        picture: &Picture,
        (device, queue, shared): (&wgpu::Device, &wgpu::Queue, &Shared),
        Moment { scale, zoom, seconds, time, frame, fresh, inside }: Moment,
    ) -> bool {
        if let Some(canvas) = Canvas::of(picture) {
            return self.send(&canvas, queue, scale, fresh);
        }
        if let Some(panel) = Panel::of(picture) {
            let gpu = Gpu { own: Some(picture), ..Gpu::new(device, queue, shared) };
            let revision = picture.revision();
            if !(fresh || self.moves || self.revision != revision) {
                return false;
            }
            gpu.panel(&panel, &self.view, self.pixels, &At { scale, zoom, inside, seconds, time, frame });
            (self.moves, self.revision) = (gpu.moves.get(), revision);
            self.inside = gpu.inside.take();
            return true;
        }
        let Some(Held { draws, .. }) = picture.what() else { return false };
        // One that changes while it's drawn is drawn again.
        let (revision, from) = (picture.revision(), draws.drawn_from());
        if !(fresh || self.moves || self.revision != revision || self.from != from) {
            return false;
        }
        let (width, height) = self.pixels;
        let gpu = Gpu { own: Some(picture), ..Gpu::new(device, queue, shared) };
        let place = Place { target: &self.view, width, height, scale, zoom, inside, seconds, time, frame, fresh };
        let moves = draws.draw(&gpu, &place);
        (self.moves, self.revision, self.from) = (moves || gpu.moves.get(), revision, from);
        self.inside = gpu.inside.take();
        picture.set_shows(gpu.shows.take());
        true
    }
}

impl Target {
    /// What a canvas has, or what was drawn on it since the last time.
    fn send(&mut self, canvas: &Canvas, queue: &wgpu::Queue, scale: f32, fresh: bool) -> bool {
        let before = std::mem::replace(&mut self.revision, canvas.revision());
        if !fresh && self.revision == before {
            return false;
        }
        let (width, height) = self.pixels;
        let pixels = canvas.shown(width, height, scale);
        let pixels = pixels.fitted(width.max(height));
        if (pixels.width, pixels.height) != self.pixels {
            return false;
        }
        let whole = PixelRect { left: 0, top: 0, right: width as i32, bottom: height as i32 };
        let scaled = matches!(pixels, Cow::Owned(_));
        let parts = canvas.written_since(before).filter(|_| !fresh && !scaled).unwrap_or_else(|| vec![whole]);
        for part in parts {
            write_part(queue, self.view.texture(), part, &pixels.part(part).to_premultiplied().data);
        }
        true
    }
}

struct Seen<'seen> {
    picture: &'seen Picture,
    size: (u32, u32),
    pixels: (u32, u32),
}

impl Seen<'_> {
    fn key(&self) -> Key {
        (self.picture.id(), self.size)
    }
}

/// Everything that shows, with as many pixels as where it's largest.
fn seen(commands: &[DrawCommand], scale: f32, most: u32) -> Vec<Seen<'_>> {
    let flat = Placing::on(PixelRect { left: 0, top: 0, right: i32::MAX, bottom: i32::MAX });
    let mut placings = vec![flat];
    let mut all: Vec<Seen> = Vec::new();
    for command in commands {
        let placing = *placings.last().unwrap_or(&flat);
        match command {
            DrawCommand::PushTransform { transform, opacity, still } => {
                placings.push(placing.transformed(*transform, *opacity, *still, scale));
            }
            // What's in an effect is drawn flat, and then put where it shows.
            DrawCommand::PushEffect(_) => placings.push(flat),
            DrawCommand::PopTransform | DrawCommand::PopEffect => drop(placings.pop()),
            DrawCommand::Image { rect, source: ImageSource::Picture { picture, .. }, .. } => {
                let (_, _, width, height) = snap(rect, scale);
                let held = picture.what::<Held>();
                if width == 0 || height == 0 || held.is_none() && Panel::of(picture).is_none() {
                    continue;
                }
                if let Some(size) = picture.pixels() {
                    if all.iter().all(|other| other.key() != (picture.id(), size)) {
                        all.push(Seen { picture, size, pixels: fitted(size, most) });
                    }
                    continue;
                }
                let Some(held) = held else { continue };
                let size = (width, height);
                let detail = picture_detail(&placing, rect, size, scale) * held.draws.sharpness().clamp(0.1, 1.0);
                let pixels = fitted((at_detail(width, detail), at_detail(height, detail)), most);
                match all.iter_mut().find(|other| other.key() == (picture.id(), size)) {
                    Some(other) => other.pixels = other.pixels.max(pixels),
                    None => all.push(Seen { picture, size, pixels }),
                }
            }
            _ => {}
        }
    }
    all
}

pub(crate) struct Refreshed {
    /// The texture of each that shows.
    pub shows: HashMap<TextureKey, wgpu::TextureView>,
    pub moves: bool,
}

fn named((id, (width, height)): Key) -> TextureKey {
    TextureKey::Picture(id, width, height)
}

impl Targets {
    pub fn draw(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        commands: &[DrawCommand],
        scale: f32,
        seconds: f32,
    ) -> Refreshed {
        self.time += f64::from(seconds);
        self.frame += 1;
        let (time, frame) = (self.time as f32, self.frame);
        let seen = seen(commands, scale, device.limits().max_texture_dimension_2d);
        let gpu = (device, queue, &self.shared);
        let given = Gpu::new(device, queue, &self.shared).newly_given();
        with_pictures(gpu, |pictures| pictures.stir(&given));
        let wanted = |target: &Target| seen.iter().any(|seen| (seen.key(), seen.pixels) == (target.key, target.pixels));
        let (kept, mut spare): (Vec<Target>, Vec<Target>) = self.targets.drain(..).partition(wanted);
        self.targets = kept;
        let (mut shows, mut moves) = (HashMap::new(), false);
        let mut shown = Vec::new();
        for seen in seen {
            let Seen { picture, size, pixels } = seen;
            if picture.pixels().is_some() {
                let gpu = Gpu::new(device, queue, &self.shared);
                let view =
                    gpu.shown_at(picture, size, At { scale: 1.0, zoom: 1.0, inside: true, seconds, time, frame }).view;
                shows.insert(named(seen.key()), view);
                moves |= gpu.moves.get();
                shown.extend(gpu.inside.take());
                continue;
            }
            let had = self.targets.iter().position(|target| target.key == seen.key());
            let at = had.unwrap_or_else(|| {
                // One that's made again for each frame would otherwise have a new texture each time.
                let old = spare.iter().position(|target| target.pixels == pixels).map(|at| spare.swap_remove(at));
                let view = old.map_or_else(|| texture(device, pixels), |target| target.view);
                self.targets.push(Target::of(seen.key(), pixels, view));
                self.targets.len() - 1
            });
            let zoom = pixels.0.max(pixels.1) as f32 / size.0.max(size.1) as f32;
            let fresh = had.is_none();
            let moment = Moment { scale: scale * zoom, zoom, seconds, time, frame, fresh, inside: false };
            self.targets[at].refresh(picture, gpu, moment);
            shows.insert(named(seen.key()), self.targets[at].view.clone());
            moves |= self.targets[at].moves;
        }
        shown.extend(self.targets.iter().flat_map(|target| target.inside.iter().copied()));
        with_pictures(gpu, |pictures| pictures.tidy(shown));
        Refreshed { shows, moves }
    }
}

fn texture(device: &wgpu::Device, (width, height): (u32, u32)) -> wgpu::TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("guipui element"),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}
