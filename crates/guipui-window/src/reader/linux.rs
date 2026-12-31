use accesskit::{Rect, TreeUpdate};
use winit::dpi::{PhysicalPosition, PhysicalSize};
use winit::event::WindowEvent;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

use super::asks::Asks;

pub struct Adapter(accesskit_unix::Adapter);

fn area(corner: PhysicalPosition<i32>, size: PhysicalSize<u32>) -> Rect {
    let corner: (f64, f64) = corner.cast::<f64>().into();
    let size: (f64, f64) = size.cast::<f64>().into();
    Rect::from_origin_size(corner, size)
}

impl Adapter {
    #[expect(clippy::unnecessary_wraps)]
    pub fn new(_event_loop: &dyn ActiveEventLoop, _window: &dyn Window, asks: &Asks) -> Option<Adapter> {
        Some(Adapter(accesskit_unix::Adapter::new(asks.clone(), asks.clone(), asks.clone())))
    }

    pub fn update_if_active(&mut self, tree: impl FnOnce() -> TreeUpdate) {
        self.0.update_if_active(tree);
    }

    pub fn follow(&mut self, window: &dyn Window, event: &WindowEvent) {
        match event {
            WindowEvent::Focused(focused) => self.0.update_window_focus_state(*focused),
            WindowEvent::Moved(_) | WindowEvent::SurfaceResized(_) => {
                let corner = window.outer_position().unwrap_or_default();
                let within = window.surface_position();
                let inside = PhysicalPosition::new(corner.x + within.x, corner.y + within.y);
                self.0.set_root_window_bounds(area(corner, window.outer_size()), area(inside, window.surface_size()));
            }
            _ => {}
        }
    }
}
