//! Sprites and shapes on the GPU, in an element like any other. Begin with `live` for a game or a simulation, or with
//! `scene::drawn` for a part of an interface that draws itself.

pub mod camera;
mod cut;
pub mod frame;
pub mod kept;
#[cfg(feature = "live")]
pub mod live;
pub mod material;
mod painter;
pub mod paper;
pub mod raw;
pub mod scene;
pub mod shape;
pub mod sheet;
mod vertex;
