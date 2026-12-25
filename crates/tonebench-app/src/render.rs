//! Draws a [`Scene`] with `wgpu`.

use eframe::wgpu;

use crate::scene::Scene;

/// GPU resources for the board.
pub struct Renderer {}

impl Renderer {
    /// Creates pipelines for a target of the given format.
    #[must_use]
    pub fn new(_device: &wgpu::Device, _queue: &wgpu::Queue, _target: wgpu::TextureFormat) -> Self {
        Self {}
    }

    /// Uploads a frame. Offscreen passes may be recorded into `encoder`.
    /// `size` is the viewport in physical pixels.
    pub fn prepare(
        &mut self,
        _device: &wgpu::Device,
        _queue: &wgpu::Queue,
        _encoder: &mut wgpu::CommandEncoder,
        _scene: &Scene,
        _size: [u32; 2],
    ) {
    }

    /// Draws the prepared frame. The pass's viewport is already set.
    pub fn paint(&self, _pass: &mut wgpu::RenderPass<'static>) {}
}
