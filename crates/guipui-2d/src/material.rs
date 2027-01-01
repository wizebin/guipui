//! What's drawn in a scene, changed by a program of your own on the GPU.
//!
//! The program is WGSL with a `material` that says what colour each pixel of a sprite or a shape is:
//!
//! ```wgsl
//! fn material(here: Here) -> vec4<f32> {
//!     let sway = sin(view.values[0].x + here.place.y * 0.2) * 2.0 * (1.0 - here.within.y);
//!     return drawn(vec2(sway, 0.0));
//! }
//! ```
//!
//! - `here.place` is where it is in the scene, `here.within` where in the sprite or the shape, from its left and its top, and
//!   `here.sheet` where in the sheet, both of those from 0 to 1. A line is from its start to its end, and across.
//! - `drawn(vec2(x, y))` is what would be drawn that far away in the scene, as light and with alpha multiplied in, and so is
//!   what `material` returns. To darken it, multiply its `rgb` alone. There's nothing outside of its sprite or shape, and a
//!   polygon is the same everywhere.
//! - A `fn moved(place: vec2<f32>) -> vec2<f32>` instead, or as well, says where each corner in the scene goes, so that
//!   tiles side by side move together.
//! - `view.values` are the numbers it's given, as two `vec4`s.
//! - `given(at)` is its own picture, from 0 to 1 across it.

use std::sync::Arc;

use guipui::paint::shader::Shader;
use guipui_wgpu::effects::problem_within;

use crate::sheet::{Pixels, Sheet};

/// It comes after the application's own source, so that the lines a problem names are the application's.
const AROUND: &str = include_str!("shader.wgsl");
const SAME_LOOK: &str = "fn material(here: Here) -> vec4<f32> { return drawn(vec2<f32>(0.0)); }";
const SAME_PLACE: &str = "fn moved(place: vec2<f32>) -> vec2<f32> { return place; }";

/// A program for what's drawn with `frame.with`, and what it's given. Keep it, as in a `static`: each new one is made ready
/// for the GPU. A mistake in it is in the log, and what it's for is drawn as if it weren't there.
#[derive(Clone, Debug)]
pub struct Material {
    pub(crate) shader: Shader,
    pub(crate) values: [f32; 8],
    pub(crate) picture: Option<Arc<Pixels>>,
}

impl Material {
    pub fn new(source: impl Into<Arc<str>>) -> Material {
        Material { shader: Shader::new(source), values: [0.0; 8], picture: None }
    }

    /// The same with these numbers, of which it can have eight. Give it `frame.time()` if it moves.
    pub fn values(&self, values: &[f32]) -> Material {
        debug_assert!(values.len() <= self.values.len(), "a material has eight values");
        let mut given = self.clone();
        given.values.iter_mut().zip(values).for_each(|(kept, value)| *kept = *value);
        given
    }

    /// The same with this to read, as noise, or how each part of another sheet leans.
    pub fn picture(&self, sheet: &Sheet) -> Material {
        Material { picture: Some(sheet.pixels().clone()), ..self.clone() }
    }

    /// What's wrong with its source, as for a test. It needs no GPU.
    pub fn problem(&self) -> Option<String> {
        problem_in(self.shader.source())
    }
}

impl PartialEq for Material {
    fn eq(&self, other: &Material) -> bool {
        let id = |material: &Material| material.picture.as_ref().map(|pixels| pixels.id);
        self.shader == other.shader && self.values == other.values && id(self) == id(other)
    }
}

pub(crate) fn problem_in(source: &str) -> Option<String> {
    problem_within(source, &whole(source))
}

/// Block comments can be within one another.
fn without_comments(source: &str) -> String {
    let (mut code, mut rest, mut depth) = (String::new(), source, 0);
    while let Some(next) = rest.chars().next() {
        let skipped = if rest.starts_with("/*") {
            depth += 1;
            2
        } else if depth > 0 && rest.starts_with("*/") {
            depth -= 1;
            2
        } else if depth == 0 && rest.starts_with("//") {
            rest.find('\n').unwrap_or(rest.len())
        } else {
            code.push(if depth == 0 { next } else { ' ' });
            next.len_utf8()
        };
        rest = &rest[skipped..];
    }
    code
}

pub(crate) fn whole(source: &str) -> String {
    let code = without_comments(source);
    let in_name = |letter: char| letter.is_alphanumeric() || letter == '_';
    let words: Vec<&str> = code.split(|letter| !in_name(letter)).filter(|word| !word.is_empty()).collect();
    let without =
        |name: &str, same: &'static str| if words.windows(2).any(|two| two == ["fn", name]) { "" } else { same };
    format!("{source}\n{}\n{}\n{AROUND}", without("material", SAME_LOOK), without("moved", SAME_PLACE))
}

pub(crate) fn plain() -> Shader {
    Shader::new("")
}
