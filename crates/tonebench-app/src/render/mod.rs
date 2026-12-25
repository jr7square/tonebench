//! Draws a [`Scene`] with `wgpu`.
//!
//! Everything is computed per pixel from exact shapes, so it stays sharp at any
//! zoom: enclosures and controls are solids seen by a camera that leans slightly
//! towards the player, lit by one softbox that also casts the shadows. The board
//! is drawn in linear light into an offscreen target during
//! [`Renderer::prepare`]; [`Renderer::paint`] tone-maps it onto the screen.
//!
//! A resting face appears exactly at its board position at the camera's scale,
//! so pointer positions need no correction. Lifted items grow around their
//! centre by `700 / (700 - lift)`.

mod build;
mod dirty;
mod gpu;
mod text;

use eframe::wgpu;

use crate::scene::Scene;
use build::{DrawList, Instance, Step};
use dirty::{Change, History};
use gpu::{Mask, Pipelines, Target};
use text::GlyphAtlas;

/// How much work to spend on each pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    /// Three quarters of the resolution and the fewest samples, for software
    /// rendering and very old graphics.
    Low,
    /// Full resolution with fewer samples, for integrated graphics.
    Medium,
    /// Full resolution and the smoothest edges.
    High,
}

impl Quality {
    /// A sensible choice for a graphics adapter.
    #[must_use]
    pub fn for_adapter(adapter: &wgpu::AdapterInfo) -> Self {
        match adapter.device_type {
            wgpu::DeviceType::DiscreteGpu => Self::High,
            wgpu::DeviceType::Cpu => Self::Low,
            _ => Self::Medium,
        }
    }

    fn resolution(self) -> f32 {
        if self == Self::Low { 0.75 } else { 1.0 }
    }

    /// Rays per pixel on controls.
    fn rays(self) -> f32 {
        match self {
            Self::Low => 1.0,
            Self::Medium => 1.0,
            Self::High => 4.0,
        }
    }

    /// Samples on each side of a brushed highlight.
    fn taps(self) -> f32 {
        match self {
            Self::Low => 1.0,
            Self::Medium => 2.0,
            Self::High => 3.0,
        }
    }
}

/// GPU resources for the board.
pub struct Renderer {
    quality: Quality,
    pipelines: Pipelines,
    atlas: GlyphAtlas,
    glyphs: wgpu::Texture,
    frame: wgpu::Buffer,
    resources: wgpu::BindGroup,
    instances: wgpu::Buffer,
    list: DrawList,
    history: History,
    /// The finished board, kept so that only what changes is drawn again.
    picture: Option<Target>,
    cable_shadows: Option<Mask>,
    /// Created the first time gear fades in or out.
    layer: Option<Target>,
}

impl Renderer {
    /// Creates pipelines for a target of the given format, without multisampling
    /// or a depth buffer. The quality suits the graphics adapter.
    #[must_use]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, target: wgpu::TextureFormat) -> Self {
        let pipelines = Pipelines::new(device, target);
        let glyphs = GlyphAtlas::create_texture(device);
        let detail = gpu::bake_detail(device, queue);
        let frame = gpu::uniform_buffer(device, "board frame", FRAME_SIZE);
        let resources = pipelines.bind_resources(device, &frame, &detail, &glyphs);
        Self {
            quality: Quality::for_adapter(&device.adapter_info()),
            pipelines,
            atlas: GlyphAtlas::new(),
            glyphs,
            frame,
            resources,
            instances: gpu::instance_buffer(device, 2048),
            list: DrawList::default(),
            history: History::default(),
            picture: None,
            cable_shadows: None,
            layer: None,
        }
    }

    /// Changes how much work is spent on each pixel, from the next frame.
    pub fn set_quality(&mut self, quality: Quality) {
        if self.quality != quality {
            self.quality = quality;
            self.history.forget();
        }
    }

    /// Uploads a frame. Offscreen passes may be recorded into `encoder`.
    /// `size` is the viewport in physical pixels.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        scene: &Scene,
        size: [u32; 2],
    ) {
        if size.contains(&0) {
            self.picture = None;
            return;
        }
        let limit = device.limits().max_texture_dimension_2d;
        let shrink = (limit as f32 / size[0].max(size[1]) as f32).min(self.quality.resolution());
        let drawn = size.map(|v| ((v as f32 * shrink).round() as u32).clamp(1, limit));

        if self.picture.as_ref().is_none_or(|p| p.used != drawn) {
            self.history.forget();
        }
        let area = match self.history.update(scene) {
            Change::Nothing => return,
            Change::Everything => [0, 0, drawn[0], drawn[1]],
            Change::Area(area) => {
                let scale = scene.camera.pixels_per_mm * drawn[0] as f32 / size[0] as f32;
                let middle = glam::Vec2::new(drawn[0] as f32, drawn[1] as f32) / 2.0;
                let limit = middle * 2.0;
                let pixel = |p: glam::Vec2| {
                    ((p - scene.camera.center) * scale + middle).clamp(glam::Vec2::ZERO, limit)
                };
                let (low, high) = (pixel(area[0]).floor(), pixel(area[1]).ceil());
                let extent = high - low;
                if extent.min_element() < 1.0 {
                    return;
                }
                [low.x as u32, low.y as u32, extent.x as u32, extent.y as u32]
            }
        };

        self.atlas.begin_frame();
        self.list.build(scene, &mut self.atlas);
        self.atlas.upload(queue, &self.glyphs);
        if self.atlas.is_full() {
            // Some letters are missing; draw everything again next time.
            self.history.forget();
        }

        let needed = self.list.instances.len() as u64;
        if needed * size_of::<Instance>() as u64 > self.instances.size() {
            self.instances = gpu::instance_buffer(device, needed.next_power_of_two());
        }
        queue.write_buffer(
            &self.instances,
            0,
            bytemuck::cast_slice(&self.list.instances),
        );
        let uniforms = self.frame_uniforms(scene, size, drawn);
        queue.write_buffer(&self.frame, 0, bytemuck::cast_slice(&uniforms));

        let encode = !self.pipelines.target.is_srgb();
        let pipelines = &self.pipelines;
        let fit = |slot: &mut Option<Target>| {
            if slot.as_ref().is_none_or(|t| !t.fits(drawn)) {
                *slot = Some(Target::new(device, pipelines, drawn));
            }
            if let Some(target) = slot {
                target.resize(queue, drawn, encode);
            }
        };
        fit(&mut self.picture);
        if self.cable_shadows.as_ref().is_none_or(|m| !m.fits(drawn)) {
            self.cable_shadows = Some(Mask::new(device, pipelines, drawn));
        }
        if self.list.steps.contains(&Step::BeginLayer) {
            fit(&mut self.layer);
        }
        self.draw_offscreen(encoder, area);
    }

    /// Draws the prepared frame. The pass's viewport is already set.
    pub fn paint(&self, pass: &mut wgpu::RenderPass<'static>) {
        if let Some(picture) = &self.picture {
            pass.set_pipeline(&self.pipelines.present);
            pass.set_bind_group(0, &picture.source, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    fn draw_offscreen(&self, encoder: &mut wgpu::CommandEncoder, area: [u32; 4]) {
        let (Some(picture), Some(mask)) = (&self.picture, &self.cable_shadows) else {
            return;
        };
        let mut pass = mask.begin(encoder, picture.used);
        pass.set_bind_group(0, &self.resources, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.set_pipeline(&self.pipelines.cable_shadow);
        pass.draw(0..4, self.list.cable_shadows.clone());
        drop(pass);

        let mut pass = picture.begin(encoder, wgpu::LoadOp::Load, area);
        pass.set_bind_group(0, &self.resources, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.set_pipeline(&self.pipelines.board);
        pass.set_bind_group(1, &mask.source, &[]);
        pass.draw(0..3, 0..1);
        for step in &self.list.steps {
            match step {
                Step::Draw(shader, range) => {
                    pass.set_pipeline(self.pipelines.shape(*shader));
                    pass.draw(0..4, range.clone());
                }
                Step::BeginLayer => {
                    let Some(layer) = &self.layer else { continue };
                    drop(pass);
                    pass =
                        layer.begin(encoder, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), area);
                    pass.set_bind_group(0, &self.resources, &[]);
                    pass.set_vertex_buffer(0, self.instances.slice(..));
                }
                Step::EndLayer(instance) => {
                    let Some(layer) = &self.layer else { continue };
                    drop(pass);
                    pass = picture.begin(encoder, wgpu::LoadOp::Load, area);
                    pass.set_vertex_buffer(0, self.instances.slice(..));
                    pass.set_pipeline(&self.pipelines.layer);
                    pass.set_bind_group(0, &layer.source, &[]);
                    pass.draw(0..3, *instance..instance + 1);
                    pass.set_bind_group(0, &self.resources, &[]);
                }
            }
        }
    }

    /// Matches `Frame` in `common.wgsl`.
    fn frame_uniforms(&self, scene: &Scene, size: [u32; 2], drawn: [u32; 2]) -> [f32; FRAME_LEN] {
        let camera = &scene.camera;
        let light = &scene.light;
        let mm = 1.0 / camera.pixels_per_mm.max(1e-3);
        let half = [size[0] as f32 * mm / 2.0, size[1] as f32 * mm / 2.0];
        let scale = drawn[0] as f32 / size[0] as f32 * camera.pixels_per_mm;
        let n = light.direction.normalize_or(glam::Vec3::Z);
        let u = n.cross(glam::Vec3::Y).normalize_or(glam::Vec3::X);
        let v = n.cross(u);
        #[rustfmt::skip]
        let uniforms = [
            camera.center.x, camera.center.y, half[0], half[1],
            scale, build::LEAN, build::EYE, build::PLANE,
            n.x, n.y, n.z, self.quality.rays(),
            light.color.x, light.color.y, light.color.z, self.quality.taps(),
            light.ambient.x, light.ambient.y, light.ambient.z, 0.0,
            u.x, u.y, u.z, 0.0,
            v.x, v.y, v.z, 0.0,
        ];
        uniforms
    }
}

const FRAME_LEN: usize = 28;
const FRAME_SIZE: u64 = (FRAME_LEN * size_of::<f32>()) as u64;
