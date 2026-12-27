pub mod app;
pub mod camera;
pub mod document;
pub mod drawing;
pub mod editor;
pub mod gradient;
pub mod operate;
pub mod path;
#[cfg_attr(target_arch = "wasm32", path = "platform/browser.rs")]
#[cfg_attr(not(target_arch = "wasm32"), path = "platform/native.rs")]
pub mod platform;
pub mod render;
pub mod scene;
pub mod shape;
pub mod snap;
pub mod style;
pub mod values;
pub mod view;
pub mod xml;

#[cfg(test)]
mod tests;
