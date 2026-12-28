//! Staying clear of a phone's clock, camera and home bar, for an interface with `Window::fills_edges`.

use guipui::component::{Cx, component};
use guipui::element::{Element, column};
use guipui::geometry::{Edge, Insets};

const EVERY: [Edge; 4] = [Edge::Top, Edge::Right, Edge::Bottom, Edge::Left];

struct Kept<M> {
    edges: Vec<Edge>,
    child: Element<M>,
}

/// What's in it can't be compared, so it's made again whenever its caller is.
impl<M> PartialEq for Kept<M> {
    fn eq(&self, _: &Kept<M>) -> bool {
        false
    }
}

fn render<M: Clone + Send + Sync + 'static>(cx: &mut Cx, kept: &Kept<M>) -> Element<M> {
    let safe = cx.safe_area();
    let at = |edge: Edge, amount: f32| if kept.edges.contains(&edge) { amount } else { 0.0 };
    let padding = Insets {
        top: at(Edge::Top, safe.top),
        right: at(Edge::Right, safe.right),
        bottom: at(Edge::Bottom, safe.bottom),
        left: at(Edge::Left, safe.left),
    };
    column().padding(padding).child(kept.child.clone())
}

/// Keeps `child` clear of them at every edge. Give this the background, and it's drawn under them.
pub fn safe_area<M: Clone + Send + Sync + 'static>(child: Element<M>) -> Element<M> {
    safe_edges(&EVERY, child)
}

/// Keeps `child` clear of them at some edges only, as a heading does at the top and a tab bar at the bottom.
pub fn safe_edges<M: Clone + Send + Sync + 'static>(edges: &[Edge], child: Element<M>) -> Element<M> {
    component(render::<M>, Kept { edges: edges.to_vec(), child })
}
