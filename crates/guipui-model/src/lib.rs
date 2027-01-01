//! Animated 3D models for a `viewport`: read from GLB files or made of a `Mesh`, posed by a `Player`, and drawn by a
//! `Stage`, one by itself or a `Scene` of many.

pub mod element;
mod instance;
pub mod light;
pub mod mesh;
pub mod model;
pub mod picture;
mod pipeline;
pub mod player;
pub mod pose;
mod quick;
pub mod scene;
mod sent;
mod sound;
pub mod stage;
mod sunlight;
mod thin;
mod vertex;
