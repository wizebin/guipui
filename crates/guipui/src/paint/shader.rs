//! What's drawn, changed by a program of your own on the GPU. Drawn on the CPU or in Bevy, it shows unchanged.
//!
//! The program is WGSL with an `effect` that says what colour each place is. Colours are linear and premultiplied, and
//! `uv` goes from 0 to 1 across the element:
//!
//! ```wgsl
//! fn effect(uv: vec2<f32>) -> vec4<f32> {
//!     let color = shown(uv + vec2(sin(uv.y * 40.0 + view.time) * 0.01, 0.0));
//!     return vec4(color.rgb * view.values[0].x, color.a);
//! }
//! ```
//!
//! `shown(uv)` is what was drawn there. `view` has the `size` in pixels, the `scale` of those to logical ones, the `time`
//! in seconds, the `pointer` (in `uv`, or -1 when it isn't on the element) and the effect's eight `values`, as two `vec4`s.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};

use crate::geometry::Point;

#[derive(Clone, Debug, PartialEq)]
pub struct Shader {
    id: u64,
    source: Arc<str>,
}

fn problems() -> MutexGuard<'static, HashMap<u64, Arc<str>>> {
    static PROBLEMS: LazyLock<Mutex<HashMap<u64, Arc<str>>>> = LazyLock::new(Mutex::default);
    PROBLEMS.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shader {
    pub fn new(source: impl Into<Arc<str>>) -> Shader {
        let source = source.into();
        let mut hasher = DefaultHasher::new();
        source.hash(&mut hasher);
        Shader { id: hasher.finish(), source }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn problem(&self) -> Option<Arc<str>> {
        problems().get(&self.id).cloned()
    }

    pub fn set_problem(&self, problem: impl Into<Arc<str>>) {
        problems().insert(self.id, problem.into());
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub shader: Shader,
    pub values: [f32; 8],
    pub moves: bool,
    /// How far past the element's edges it draws, in logical pixels, as a glow does.
    pub reach: f32,
}

impl Effect {
    pub fn new(shader: Shader) -> Effect {
        Effect { shader, values: [0.0; 8], moves: false, reach: 0.0 }
    }

    pub fn values(mut self, values: &[f32]) -> Effect {
        debug_assert!(values.len() <= self.values.len(), "an effect has eight values");
        self.values.iter_mut().zip(values).for_each(|(kept, value)| *kept = *value);
        self
    }

    pub fn moving(self) -> Effect {
        Effect { moves: true, ..self }
    }

    pub fn reach(self, reach: f32) -> Effect {
        Effect { reach, ..self }
    }
}

#[derive(Clone, Debug)]
pub struct Overlay {
    pub effect: Effect,
    /// Where on the interface a place on the screen shows, both from 0 to 1 and given the effect's values. One that
    /// moves things about needs it for presses to land on what's seen under them.
    pub bend: Option<fn(Point, &[f32; 8]) -> Point>,
}

impl From<Effect> for Overlay {
    fn from(effect: Effect) -> Overlay {
        Overlay { effect, bend: None }
    }
}
