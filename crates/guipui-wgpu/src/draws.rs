//! Elements that are drawn with wgpu by what they're given, with nothing to register.

use std::any::{Any, TypeId, type_name};
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::ptr::fn_addr_eq;
use std::sync::Arc;
use std::sync::{Mutex, MutexGuard, PoisonError};

use guipui::element::{self, Element};
use guipui::geometry::Rect;
use guipui::paint::brought::Brought;
use guipui::paint::display::DrawCommand;
use guipui::paint::image::{ImageSource, snap};
use guipui_gpu::mesh::Picture;

/// What `Place::target` has for its format. Its colours have their alpha multiplied in, as light.
pub const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Draws an element with wgpu. It's shared with the window, so what it needs of the GPU goes in `Gpu::shared`.
pub trait Draws: Send + Sync + 'static {
    /// The target keeps its picture, and this is called only for a new one, after `Brought::changed`, and for as long as it
    /// returns true.
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool;
}

/// Where to draw.
#[non_exhaustive]
pub struct Place<'place> {
    pub target: &'place wgpu::TextureView,
    pub width: u32,
    pub height: u32,
    /// How many pixels there are to each of the interface's.
    pub scale: f32,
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
        Place { target, width, height, scale, seconds: 0.0, time: 0.0, fresh: true }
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
        Gpu { device, queue, shared }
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

/// How an element's drawing is known from the one it had before.
struct Recipe {
    deps: Box<dyn Any + Send + Sync>,
    alike: fn(&dyn Any, &dyn Any) -> bool,
}

struct Held {
    draws: Box<dyn Draws>,
    recipe: Option<Recipe>,
}

impl PartialEq for Held {
    fn eq(&self, other: &Held) -> bool {
        self.recipe
            .as_ref()
            .zip(other.recipe.as_ref())
            .is_some_and(|(mine, theirs)| (mine.alike)(&*mine.deps, &*theirs.deps))
    }
}

/// To show with `guipui::element::brought`, as large as that is. Keep it, and call its `changed` to have it drawn again.
/// Without a GPU nothing is drawn, so what's behind it in a `stack` shows instead.
pub fn brought(draws: impl Draws) -> Brought {
    Brought::new(Held { draws: Box::new(draws), recipe: None })
}

type Draw<Deps> = fn(&Deps, &Gpu, &Place) -> bool;

struct Painting<Deps> {
    deps: Deps,
    draw: Draw<Deps>,
}

impl<Deps: Send + Sync + 'static> Draws for Arc<Painting<Deps>> {
    fn draw(&self, gpu: &Gpu, place: &Place) -> bool {
        (self.draw)(&self.deps, gpu, place)
    }
}

/// An element that `draw` draws, again whenever `deps` aren't what they were. `draw` can't capture anything, so whatever it
/// shows must come through them.
pub fn raw<M: Clone, Deps: PartialEq + Send + Sync + 'static>(deps: Deps, draw: Draw<Deps>) -> Element<M> {
    let painting = Arc::new(Painting { deps, draw });
    let alike = |mine: &dyn Any, theirs: &dyn Any| {
        let both = mine.downcast_ref::<Arc<Painting<Deps>>>().zip(theirs.downcast_ref::<Arc<Painting<Deps>>>());
        both.is_some_and(|(mine, theirs)| fn_addr_eq(mine.draw, theirs.draw) && mine.deps == theirs.deps)
    };
    let recipe = Some(Recipe { deps: Box::new(painting.clone()), alike });
    element::brought(&Brought::new(Held { draws: Box::new(painting), recipe })).fill()
}

struct Target {
    id: u64,
    revision: u64,
    size: (u32, u32),
    view: wgpu::TextureView,
    moves: bool,
}

/// What's been drawn for the elements that show.
#[derive(Default)]
pub(crate) struct Targets {
    shared: Shared,
    targets: Vec<Target>,
    /// In an `f32` a frame is too little to add after a few days.
    time: f64,
}

fn shown(commands: &[DrawCommand], scale: f32) -> Vec<(&Brought, (u32, u32))> {
    let mut all: Vec<(&Brought, (u32, u32))> = Vec::new();
    for command in commands {
        let DrawCommand::Image { rect, source: ImageSource::Brought { brought, .. }, .. } = command else { continue };
        let size = pixels(rect, scale);
        let room = size.0 > 0 && size.1 > 0;
        if room && !all.iter().any(|(other, sized)| other.id() == brought.id() && *sized == size) {
            all.push((brought, size));
        }
    }
    all
}

fn pixels(rect: &Rect, scale: f32) -> (u32, u32) {
    let (_, _, width, height) = snap(rect, scale);
    (width, height)
}

/// One that's too large for the GPU has as many pixels as it can, and the part of them that is.
fn fitted((width, height): (u32, u32), most: u32) -> ((u32, u32), f32) {
    let part = (most as f32 / width.max(height) as f32).min(1.0);
    let side = |side: u32| ((side as f32 * part).round() as u32).clamp(1, most);
    ((side(width), side(height)), part)
}

pub(crate) struct Refreshed {
    /// Those with another texture than before, by what shows them.
    pub shows: Vec<(Picture, wgpu::TextureView)>,
    pub gone: Vec<Picture>,
    pub moves: bool,
}

fn named((id, (width, height)): (u64, (u32, u32))) -> Picture {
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
        let most = device.limits().max_texture_dimension_2d;
        let shown = shown(commands, scale);
        let wanted =
            |target: &Target| shown.iter().any(|(brought, size)| brought.id() == target.id && *size == target.size);
        let (kept, mut spare): (Vec<Target>, Vec<Target>) = self.targets.drain(..).partition(wanted);
        self.targets = kept;
        let gone = spare.iter().map(|target| named((target.id, target.size))).collect();
        let (mut shows, mut moves) = (Vec::new(), false);
        for (brought, size) in shown {
            let Some(held) = brought.what::<Held>() else { continue };
            let (id, revision) = (brought.id(), brought.revision());
            let at = self.targets.iter().position(|target| target.id == id && target.size == size);
            let at = at.unwrap_or_else(|| {
                // One that's made again for each frame would otherwise have a new texture each time.
                let old = spare.iter().position(|target| target.size == size).map(|at| spare.swap_remove(at));
                let view = old.map_or_else(|| texture(device, fitted(size, most).0), |target| target.view);
                shows.push((named((id, size)), view.clone()));
                self.targets.push(Target { id, revision, size, view, moves: false });
                self.targets.len() - 1
            });
            let target = &mut self.targets[at];
            let fresh = shows.iter().any(|(picture, _)| *picture == named((id, size)));
            if fresh || target.moves || target.revision != revision {
                target.revision = revision;
                let ((width, height), part) = fitted(size, most);
                let scale = scale * part;
                let place =
                    Place { target: &target.view, width, height, scale, seconds, time: self.time as f32, fresh };
                target.moves = held.draws.draw(&Gpu::new(device, queue, &self.shared), &place);
            }
            moves |= target.moves;
        }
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
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}
