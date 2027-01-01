//! Drawing with wgpu itself among everything else.

use std::fmt;
use std::sync::Arc;

use glam::Mat4;
use guipui_wgpu::draws::{Gpu, Place};

use crate::painter::Painter;
use crate::sheet::Sheet;

/// What a pipeline needs to know of the pass that `frame.raw` draws in, with `guipui_wgpu::draws::FORMAT`. Its colours are
/// blended as light, with alpha multiplied in. Its depth and stencil begin at 1 and 0, and are there for nothing else.
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
pub const SAMPLES: u32 = 1;

/// What's around something drawn with `frame.raw`.
pub struct Around<'around> {
    /// From the scene, as the camera sees it, to the GPU's own places.
    pub camera: Mat4,
    /// Of the whole element, in the screen's pixels.
    pub width: u32,
    pub height: u32,
    pub(crate) painter: &'around mut Painter,
    pub(crate) gpu: &'around Gpu<'around>,
    pub(crate) place: &'around Place<'around>,
}

impl Around<'_> {
    /// A sheet as it is on the GPU, with alpha multiplied in.
    pub fn picture(&mut self, sheet: &Sheet) -> wgpu::TextureView {
        self.painter.view(self.gpu, self.place, sheet.pixels())
    }
}

type Paint = dyn Fn(&Gpu, &mut wgpu::RenderPass, &mut Around) + Send + Sync;

#[derive(Clone)]
pub(crate) struct Raw(Arc<Paint>);

impl Raw {
    pub fn new(draw: impl Fn(&Gpu, &mut wgpu::RenderPass, &mut Around) + Send + Sync + 'static) -> Raw {
        Raw(Arc::new(draw))
    }

    pub fn paint(&self, gpu: &Gpu, pass: &mut wgpu::RenderPass, around: &mut Around) {
        (self.0)(gpu, pass, around);
    }
}

impl fmt::Debug for Raw {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("Raw")
    }
}
