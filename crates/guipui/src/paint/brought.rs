//! What a host draws for an element, of a kind only it knows.

use std::any::Any;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

static NEXT: AtomicU64 = AtomicU64::new(1);

type What = dyn Any + Send + Sync;

struct Shared {
    id: u64,
    revision: AtomicU64,
    what: Box<What>,
    alike: fn(&What, &What) -> bool,
    /// What has shown it within its own since it last changed.
    shown_by: Mutex<Vec<Unheld>>,
}

/// Something for a host to draw where an element is, as `guipui_wgpu::draws` has it do. A clone is the same one.
#[derive(Clone)]
pub struct Brought {
    shared: Arc<Shared>,
}

/// One that's there for as long as something else holds it.
#[derive(Clone)]
pub struct Unheld(Weak<Shared>);

impl Unheld {
    pub fn held(&self) -> Option<Brought> {
        self.0.upgrade().map(|shared| Brought { shared })
    }
}

impl PartialEq for Brought {
    fn eq(&self, other: &Brought) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }
}

impl Eq for Brought {}

impl fmt::Debug for Brought {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        write!(formatter, "Brought({}, {})", self.id(), self.revision())
    }
}

impl Brought {
    /// The interface may be made again with another that's equal to this. Then this one stays.
    pub fn new<Kind: Any + Send + Sync + PartialEq>(what: Kind) -> Brought {
        let alike = |mine: &What, theirs: &What| {
            mine.downcast_ref::<Kind>().zip(theirs.downcast_ref()).is_some_and(|(mine, theirs)| mine == theirs)
        };
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        Brought {
            shared: Arc::new(Shared {
                id,
                revision: AtomicU64::new(0),
                what: Box::new(what),
                alike,
                shown_by: Mutex::default(),
            }),
        }
    }

    /// The same for every copy of this, and for no other.
    pub fn id(&self) -> u64 {
        self.shared.id
    }

    pub fn revision(&self) -> u64 {
        self.shared.revision.load(Ordering::Acquire)
    }

    /// It's to be drawn again, and so is whatever shows it. Build the interface again afterwards for that to show, or draw
    /// another frame.
    pub fn changed(&self) {
        self.shared.revision.fetch_add(1, Ordering::AcqRel);
        // Each says so again when it's next drawn, and until then one may be within itself.
        let shown_by = std::mem::take(&mut *self.shown_by());
        shown_by.iter().filter_map(Unheld::held).for_each(|brought| brought.changed());
    }

    /// For one that draws this within its own, such as a scene on a screen in another: once this changes, so has that.
    pub fn shown_in(&self, other: &Brought) {
        let mut shown_by = self.shown_by();
        shown_by.retain(|had| had.0.strong_count() > 0 && had.0.as_ptr() != Arc::as_ptr(&other.shared));
        shown_by.push(other.unheld());
    }

    fn shown_by(&self) -> MutexGuard<'_, Vec<Unheld>> {
        self.shared.shown_by.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn unheld(&self) -> Unheld {
        Unheld(Arc::downgrade(&self.shared))
    }

    /// What it was made with, if it's of this kind.
    pub fn what<Kind: Any>(&self) -> Option<&Kind> {
        self.shared.what.downcast_ref()
    }

    pub(crate) fn is_alike(&self, other: &Brought) -> bool {
        (self.shared.alike)(&*self.shared.what, &*other.shared.what)
    }
}
