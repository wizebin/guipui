//! What something else draws, to show anywhere.

use std::any::Any;
use std::collections::HashSet;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use crate::geometry::{Point, Rect, Size};
use crate::paint::panel::Panel;
use crate::paint::projection::{Projection, corners};

static NEXT: AtomicU64 = AtomicU64::new(1);

type What = dyn Any + Send + Sync;

struct Shared {
    id: u64,
    changes: Changes,
    what: Box<What>,
    alike: fn(&What, &What) -> bool,
    /// What it shows of others, from the back to the front.
    shows: Mutex<Vec<Shows>>,
}

#[derive(Clone)]
struct Shows {
    what: Unheld,
    place: Projection,
    part: Rect,
}

/// All of a picture, as a part of it.
pub const WHOLE: Rect = Rect::new(0.0, 0.0, 1.0, 1.0);

/// Where a picture is seen in another, with both 1 wide and 1 tall.
#[derive(Clone, Debug)]
pub(crate) struct Sight {
    pub picture: Picture,
    pub place: Projection,
    /// For each picture on the way into it, the way back to that from the outermost, and the part that shows.
    parts: Vec<(Projection, Rect)>,
}

impl Sight {
    /// Whether it's what shows at a point of the outermost, but for what else is in front.
    pub(crate) fn shows(&self, point: Point) -> bool {
        self.parts.iter().all(|(back, part)| back.apply(point).is_some_and(|at| part.contains(at)))
    }
}

/// Tells whatever shows something that it has changed.
#[derive(Default)]
pub struct Changes {
    count: AtomicU64,
    /// What has shown it within its own since it last changed.
    shown_by: Mutex<Vec<Unheld>>,
}

impl Changes {
    pub fn count(&self) -> u64 {
        self.count.load(Ordering::Acquire)
    }

    pub fn changed(&self) {
        self.count.fetch_add(1, Ordering::AcqRel);
        // Each says so again when it's next drawn, and until then one may be within itself.
        let shown_by = std::mem::take(&mut *self.shown_by());
        shown_by.iter().filter_map(Unheld::held).for_each(|picture| picture.changed());
    }

    /// Once this changes, so has that, which draws it within its own.
    pub fn shown_in(&self, other: &Picture) {
        let mut shown_by = self.shown_by();
        shown_by.retain(|had| had.0.strong_count() > 0 && had.0.as_ptr() != Arc::as_ptr(&other.shared));
        shown_by.push(other.unheld());
    }

    fn shown_by(&self) -> MutexGuard<'_, Vec<Unheld>> {
        self.shown_by.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl fmt::Debug for Changes {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "Changes({})", self.count())
    }
}

/// Something that's drawn, to show as an element or within something else that is. What draws it is for the host to know,
/// as with `guipui_wgpu::draws`. A clone is the same one.
#[derive(Clone)]
pub struct Picture {
    shared: Arc<Shared>,
    size: Size,
}

/// One that's there for as long as something else holds it.
#[derive(Clone)]
pub struct Unheld(Weak<Shared>, Size);

impl Unheld {
    pub fn held(&self) -> Option<Picture> {
        self.0.upgrade().map(|shared| Picture { shared, size: self.1 })
    }
}

impl PartialEq for Picture {
    fn eq(&self, other: &Picture) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared) && self.size == other.size
    }
}

impl Eq for Picture {}

impl From<&Picture> for Picture {
    fn from(picture: &Picture) -> Picture {
        picture.clone()
    }
}

impl fmt::Debug for Picture {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "Picture({}, {})", self.id(), self.revision())
    }
}

impl Picture {
    /// The interface may be made again with another that's equal to this. Then this one stays.
    pub fn new<Kind: Any + Send + Sync + PartialEq>(what: Kind) -> Picture {
        let alike = |mine: &What, theirs: &What| {
            mine.downcast_ref::<Kind>().zip(theirs.downcast_ref()).is_some_and(|(mine, theirs)| mine == theirs)
        };
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        Picture {
            shared: Arc::new(Shared {
                id,
                changes: Changes::default(),
                what: Box::new(what),
                alike,
                shows: Mutex::default(),
            }),
            size: Size::ZERO,
        }
    }

    /// With a size of its own, in pixels: it's drawn once at that size, however many show it and however large. Without one
    /// it's drawn for each size it's shown at, and as large as the room it's given.
    pub fn sized(self, size: Size) -> Picture {
        Picture { size, ..self }
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// Its own size, for a renderer, if it has one.
    pub fn pixels(&self) -> Option<(u32, u32)> {
        let Size { width, height } = self.size;
        (width > 0.0 && height > 0.0).then(|| (width.ceil() as u32, height.ceil() as u32))
    }

    /// The same for every copy of this, and for no other.
    pub fn id(&self) -> u64 {
        self.shared.id
    }

    pub fn revision(&self) -> u64 {
        self.shared.changes.count()
    }

    /// It's to be drawn again, and so is whatever shows it. Build the interface again afterwards for that to show, or draw
    /// another frame.
    pub fn changed(&self) {
        self.shared.changes.changed();
    }

    pub fn changes(&self) -> &Changes {
        &self.shared.changes
    }

    pub fn unheld(&self) -> Unheld {
        Unheld(Arc::downgrade(&self.shared), self.size)
    }

    /// What it was made with, if it's of this kind.
    pub fn what<Kind: Any>(&self) -> Option<&Kind> {
        self.shared.what.downcast_ref()
    }

    /// Says where the last of it that was drawn shows others, from the back to the front: where each place on one of those is on
    /// this, with both 1 wide and 1 tall, and which part of it that is, or `WHOLE`. What draws it says so, as with
    /// `guipui_wgpu::draws::Gpu::places`, for a `Panel` in there to be pressed.
    pub fn set_shows(&self, others: impl IntoIterator<Item = (Picture, Projection, Rect)>) {
        let shows = |(other, place, part): (Picture, Projection, Rect)| {
            let place = evened(place, &part)?;
            let past = place.bounds(&part).is_some_and(|there| !there.intersects(&WHOLE));
            (!past && part.width > 0.0 && part.height > 0.0).then(|| Shows { what: other.unheld(), place, part })
        };
        let others = others.into_iter().filter_map(shows).collect();
        *self.shows() = others;
    }

    /// Whether a press on it may be for a `Panel`, which is what it's of or is somewhere in it.
    pub fn has_panel(&self) -> bool {
        Panel::of(self).is_some() || !self.shows().is_empty()
    }

    fn shows(&self) -> MutexGuard<'_, Vec<Shows>> {
        self.shared.shows.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Itself and every picture that's seen in it, each once where it's least deep, from the front to the back.
    pub(crate) fn sights(&self) -> Vec<Sight> {
        let whole = Sight { picture: self.clone(), place: Projection::IDENTITY, parts: Vec::new() };
        let mut known = HashSet::from([self.id()]);
        // Each with the way in to it, which is what puts them in order.
        let mut found: Vec<(Vec<usize>, Sight)> = vec![(Vec::new(), whole)];
        let mut next = 0;
        while let Some((way, around)) = found.get(next).cloned() {
            next += 1;
            let shows = around.picture.shows().clone();
            for (at, Shows { what, place, part }) in shows.into_iter().rev().enumerate() {
                let Some(picture) = what.held().filter(|picture| !known.contains(&picture.id())) else { continue };
                let place = place.then(around.place);
                let Some(back) = place.inverse() else { continue };
                known.insert(picture.id());
                let way = way.iter().copied().chain([at]).collect();
                let parts = around.parts.iter().copied().chain([(back, part)]).collect();
                found.push((way, Sight { picture, place, parts }));
            }
        }
        found.sort_by(|(one, _), (other, _)| one.cmp(other));
        found.into_iter().map(|(_, sight)| sight).collect()
    }

    pub(crate) fn is_alike(&self, other: &Picture) -> bool {
        self.size == other.size && (self.shared.alike)(&*self.shared.what, &*other.shared.what)
    }
}

/// The same place with distances of about 1, whatever units they were in. None if all of it is behind whoever looks.
fn evened(place: Projection, part: &Rect) -> Option<Projection> {
    let far = corners(part).map(|corner| place.place(corner)[2]).into_iter().fold(0.0, f32::max);
    (far > 0.0 && far.is_finite()).then(|| Projection(place.0.map(|entry| entry / far)))
}
