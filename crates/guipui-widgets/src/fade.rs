//! Fading out towards the edges, as a page does under a phone's clock.

use guipui::element::{Element, stack};
use guipui::geometry::Insets;
use guipui::paint::shader::{Effect, Shader};

/// Nothing shows in the outer half of each, so that what's over it can be read.
const FADES: &str = "
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let at = uv * view.size;
    let far = view.size - at;
    let edges = max(view.values[0] * view.scale, vec4(0.001));
    let seen = smoothstep(vec4(0.5), vec4(1.0), vec4(at.y, far.x, far.y, at.x) / edges);
    return shown(uv) * seen.x * seen.y * seen.z * seen.w;
}";

/// What `fade_edges` puts on its page, for an element that has no need of another around it.
pub fn fading(edges: Insets) -> Effect {
    Effect::new(Shader::new(FADES)).values(&[edges.top, edges.right, edges.bottom, edges.left])
}

/// Fills what it's in with `page`, faded out within so far of each edge, whatever is behind it. Give it `cx.safe_area()` or a
/// part of that, and it goes around what scrolls rather than in it. It's an effect, so without a GPU nothing fades.
pub fn fade_edges<M: Clone>(edges: Insets, page: Element<M>) -> Element<M> {
    let around = stack().fill().child(page);
    if edges == Insets::ZERO { around } else { around.effect(fading(edges)) }
}
