//! Elements that are drawn with wgpu by what they're given, with nothing to register.

mod inside;

use std::any::{Any, TypeId, type_name};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::ptr::fn_addr_eq;
use std::sync::{Mutex, MutexGuard, PoisonError};

use guipui::element::{self, Element};
use guipui::paint::brought::Brought;
use guipui::paint::display::DrawCommand;
use guipui::paint::image::{ImageSource, snap};
use guipui::paint::raster::{PixelRect, Placing, at_detail, picture_detail};
use guipui_gpu::mesh::Picture;

use crate::draws::inside::with_pictures;

/// What `Place::target` has for its format. Its colours have their alpha multiplied in, as light.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Draws an element with wgpu. It's shared with the window, so what it needs of the GPU goes in `Gpu::shared`.
pub trait Draws: Any + Send + Sync {
    /// The target keeps its picture, and this is called only for a new one, after `Brought::changed`, once `drawn_from` is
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
}

/// Where to draw.
#[non_exhaustive]
pub struct Place<'place> {
    pub target: &'place wgpu::TextureView,
    pub width: u32,
    pub height: u32,
    /// How many pixels there are to each of the interface's. There are more where it's zoomed into, so that it's sharp.
    pub scale: f32,
    /// How much of `scale` is for where it's zoomed into. Without that, `scale` is the window's.
    pub zoom: f32,
    /// It's for `Gpu::picture`, and not for an element.
    pub inside: bool,
    /// Since the window's last frame.
    pub seconds: f32,
    /// How long something in this window has been moving, for what goes round and round.
    pub time: f32,
    /// There's nothing of it in the target yet, which may have something else's picture.
    pub fresh: bool,
}

impl<'place> Place<'place> {
    /// For drawing without a window. `time` and `seconds` are 0 until you say.
    pub fn new(target: &'place wgpu::TextureView, width: u32, height: u32, scale: f32) -> Place<'place> {
        Place { target, width, height, scale, zoom: 1.0, inside: false, seconds: 0.0, time: 0.0, fresh: true }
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
    own: Option<&'gpu Brought>,
    /// What was shown with `picture`, and whether any of it moves.
    inside: RefCell<Vec<Key>>,
    moves: Cell<bool>,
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
        Gpu { device, queue, shared, own: None, inside: RefCell::default(), moves: Cell::new(false) }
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

/// To show with `guipui::element::brought`, as large as that is. Keep it, and call its `changed` to have it drawn again.
/// Without a GPU nothing is drawn, so what's behind it in a `stack` shows instead.
/// Another that's equal to it is taken to draw the same. For one with state of its own, only a copy of it should be equal.
pub fn brought<Kind: Draws + PartialEq>(draws: Kind) -> Brought {
    let alike: Alike = |mine, theirs| {
        mine.downcast_ref::<Kind>().zip(theirs.downcast_ref()).is_some_and(|(mine, theirs)| mine == theirs)
    };
    Brought::new(Held { draws: Box::new(draws), alike })
}

/// An element that this draws, as large as it can be. There's nothing to keep: while one that's equal to it is rendered in
/// its place, the first stays and isn't drawn again.
pub fn drawn_by<M: Clone, Kind: Draws + PartialEq>(draws: Kind) -> Element<M> {
    element::brought(&brought(draws)).fill()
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
    fresh: bool,
    inside: bool,
}

/// What's been drawn for the elements that show.
#[derive(Default)]
pub(crate) struct Targets {
    shared: Shared,
    targets: Vec<Target>,
    /// In an `f32` a frame is too little to add after a few days.
    time: f64,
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
        brought: &Brought,
        (device, queue, shared): (&wgpu::Device, &wgpu::Queue, &Shared),
        Moment { scale, zoom, seconds, time, fresh, inside }: Moment,
    ) -> bool {
        let Some(Held { draws, .. }) = brought.what() else { return false };
        // One that changes while it's drawn is drawn again.
        let revision = brought.revision();
        if !(fresh || self.moves || self.revision != revision || self.from != draws.drawn_from()) {
            return false;
        }
        let (width, height) = self.pixels;
        let gpu = Gpu { own: Some(brought), ..Gpu::new(device, queue, shared) };
        let place = Place { target: &self.view, width, height, scale, zoom, inside, seconds, time, fresh };
        let moves = draws.draw(&gpu, &place);
        (self.moves, self.revision, self.from) = (moves || gpu.moves.get(), revision, draws.drawn_from());
        self.inside = gpu.inside.take();
        true
    }
}

struct Seen<'seen> {
    brought: &'seen Brought,
    size: (u32, u32),
    pixels: (u32, u32),
}

impl Seen<'_> {
    fn key(&self) -> Key {
        (self.brought.id(), self.size)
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
            DrawCommand::Image { rect, source: ImageSource::Brought { brought, .. }, .. } => {
                let (_, _, width, height) = snap(rect, scale);
                if width == 0 || height == 0 {
                    continue;
                }
                let (size, detail) = ((width, height), picture_detail(&placing, rect, (width, height), scale));
                let pixels = fitted((at_detail(width, detail), at_detail(height, detail)), most);
                match all.iter_mut().find(|other| other.key() == (brought.id(), size)) {
                    Some(other) => other.pixels = other.pixels.max(pixels),
                    None => all.push(Seen { brought, size, pixels }),
                }
            }
            _ => {}
        }
    }
    all
}

/// One that's too large for the GPU has as many pixels as it can.
fn fitted((width, height): (u32, u32), most: u32) -> (u32, u32) {
    let part = (most as f32 / width.max(height) as f32).min(1.0);
    let side = |side: u32| ((side as f32 * part).round() as u32).clamp(1, most);
    (side(width), side(height))
}

pub(crate) struct Refreshed {
    /// Those with another texture than before, by what shows them.
    pub shows: Vec<(Picture, wgpu::TextureView)>,
    pub gone: Vec<Picture>,
    pub moves: bool,
}

fn named((id, (width, height)): Key) -> Picture {
    Picture::Brought(id, width, height)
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
        let seen = seen(commands, scale, device.limits().max_texture_dimension_2d);
        let gpu = (device, queue, &self.shared);
        with_pictures(gpu, |pictures| pictures.stir());
        let wanted = |target: &Target| seen.iter().any(|seen| (seen.key(), seen.pixels) == (target.key, target.pixels));
        let (kept, mut spare): (Vec<Target>, Vec<Target>) = self.targets.drain(..).partition(wanted);
        self.targets = kept;
        let gone = spare.iter().map(|target| named(target.key)).collect();
        let (mut shows, mut moves) = (Vec::new(), false);
        for seen in seen {
            let Seen { brought, size, pixels } = seen;
            if brought.what::<Held>().is_none() {
                continue;
            }
            let had = self.targets.iter().position(|target| target.key == seen.key());
            let at = had.unwrap_or_else(|| {
                // One that's made again for each frame would otherwise have a new texture each time.
                let old = spare.iter().position(|target| target.pixels == pixels).map(|at| spare.swap_remove(at));
                let view = old.map_or_else(|| texture(device, pixels), |target| target.view);
                shows.push((named(seen.key()), view.clone()));
                self.targets.push(Target::of(seen.key(), pixels, view));
                self.targets.len() - 1
            });
            let zoom = pixels.0.max(pixels.1) as f32 / size.0.max(size.1) as f32;
            let (time, fresh) = (self.time as f32, had.is_none());
            let moment = Moment { scale: scale * zoom, zoom, seconds, time, fresh, inside: false };
            self.targets[at].refresh(brought, gpu, moment);
            moves |= self.targets[at].moves;
        }
        let shown = self.targets.iter().flat_map(|target| target.inside.iter().copied());
        with_pictures(gpu, |pictures| pictures.tidy(shown));
        Refreshed { shows, gone, moves }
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
