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

mod art;
mod build;
mod dirty;
mod gpu;
mod text;
mod timer;

use std::sync::{Arc, Mutex, PoisonError};

use eframe::wgpu;
use glam::{IVec2, Vec2};

use crate::scene::{Face, Scene};
use art::Gallery;
pub use art::StandIn;
use build::{DrawList, Instance, Step};
use dirty::{Change, History, Mapping};
use gpu::{Mask, Pipelines, Target};
use text::GlyphAtlas;
use timer::Timer;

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

/// Most milliseconds that drawing the whole board may take while it is zoomed
/// or resized. Slower hardware draws fewer pixels until it rests.
const BUDGET: f64 = 4.0;
/// Least share of the resolution used to stay within the budget.
const COARSEST: f32 = 0.5;

/// Features of a graphics adapter that [`Renderer`] makes use of. Without them it
/// cannot adapt to slow hardware.
#[must_use]
pub fn useful_features(adapter: &wgpu::Adapter) -> wgpu::Features {
    if adapter.features().contains(timer::FEATURES) {
        timer::FEATURES
    } else {
        wgpu::Features::empty()
    }
}

/// Printed width of a line of text.
#[cfg(test)]
pub(crate) fn text_width(text: &str, cap_height: f32, font: crate::scene::Font) -> f32 {
    let mut edges = Vec2::ZERO;
    GlyphAtlas::new().layout(text, cap_height, font, |glyph| {
        edges.x = edges.x.min(glyph.center.x - glyph.half.x);
        edges.y = edges.y.max(glyph.center.x + glyph.half.x);
    });
    edges.y - edges.x - text::halo(font, cap_height)
}

/// Letters drawn so far, which takes long enough to hold up a frame.
#[derive(Clone)]
struct Letters {
    atlas: Arc<Mutex<GlyphAtlas>>,
    texture: wgpu::Texture,
}

/// GPU resources for the board.
pub struct Renderer {
    quality: Quality,
    pipelines: Arc<Pipelines>,
    /// Noise that surfaces are made of.
    detail: wgpu::Texture,
    letters: Letters,
    gallery: Gallery,
    frame: wgpu::Buffer,
    resources: wgpu::BindGroup,
    instances: wgpu::Buffer,
    list: DrawList,
    history: History,
    /// The finished board, kept so that only what changes is drawn again.
    picture: Option<Target>,
    /// Where the picture is moved to when the board scrolls.
    spare: Option<Target>,
    cable_shadows: Option<Mask>,
    /// Created the first time gear fades in or out.
    layer: Option<Target>,
    timer: Option<Timer>,
    /// Milliseconds it takes to draw a pixel, once known.
    cost: Option<f64>,
    /// Scale and size of the last frame.
    view: Option<(f32, [u32; 2])>,
    draft: bool,
}

impl Renderer {
    /// Creates pipelines for a target of the given format, without multisampling
    /// or a depth buffer. The quality suits the graphics adapter.
    #[must_use]
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, target: wgpu::TextureFormat) -> Self {
        let pipelines = Arc::new(Pipelines::new(device, target));
        let detail = gpu::bake_detail(device, queue);
        let quality = Quality::for_adapter(&device.adapter_info());
        let letters = Letters {
            atlas: Arc::new(Mutex::new(GlyphAtlas::new())),
            texture: GlyphAtlas::create_texture(device),
        };
        Self::with(device, queue, pipelines, (detail, letters), quality)
    }

    /// Another renderer, for a second picture on the same screen. It costs little,
    /// because the two share what takes long to make.
    #[must_use]
    pub fn sibling(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let textures = (self.detail.clone(), self.letters.clone());
        Self::with(
            device,
            queue,
            self.pipelines.clone(),
            textures,
            self.quality,
        )
    }

    fn with(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipelines: Arc<Pipelines>,
        (detail, letters): (wgpu::Texture, Letters),
        quality: Quality,
    ) -> Self {
        let frame = gpu::uniform_buffer(device, "board frame", FRAME_SIZE);
        let resources = pipelines.bind_resources(device, &frame, &detail, &letters.texture);
        let gallery = Gallery::new(device, &pipelines.art_views);
        Self {
            quality,
            pipelines,
            detail,
            letters,
            gallery,
            frame,
            resources,
            instances: gpu::instance_buffer(device, 2048),
            list: DrawList::default(),
            history: History::default(),
            picture: None,
            spare: None,
            cable_shadows: None,
            layer: None,
            timer: Timer::new(device, queue),
            cost: None,
            view: None,
            draft: false,
        }
    }

    /// Whether the last frame was drawn for speed because the board was being
    /// zoomed or resized. If so, one more should follow even if nothing changes.
    #[must_use]
    pub fn is_draft(&self) -> bool {
        self.draft
    }

    /// Whether the shaders of all gear that was announced are compiled.
    #[must_use]
    pub fn is_prepared(&self) -> bool {
        self.gallery.is_prepared()
    }

    /// Whether artwork is still being painted, so that another frame should
    /// follow soon.
    #[must_use]
    pub fn is_painting(&self) -> bool {
        self.gallery.is_busy()
    }

    /// Paints artwork on other threads instead of holding up a frame, and gets ready
    /// for all of this `gear` before it is seen. Until its art is done, gear shows a
    /// sketch of it, or its stand-in.
    pub fn paint_in_background(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        gear: impl IntoIterator<Item = (&'static Face, StandIn)>,
    ) {
        // A processor that has to do the drawing has no time to spare for that.
        let ahead = device.adapter_info().device_type != wgpu::DeviceType::Cpu;
        let layout = &self.pipelines.art_views;
        (self.gallery).open_workshop(device, queue, layout, gear, ahead);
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
            self.history.forget();
            return;
        }
        if let Some(cost) = self.timer.as_mut().and_then(Timer::poll) {
            self.cost = Some(cost);
        }
        let view = Some((scene.camera.pixels_per_mm, size));
        self.draft = self.view.is_some() && self.view != view;
        self.view = view;

        let limit = device.limits().max_texture_dimension_2d;
        let mut shrink =
            (limit as f32 / size[0].max(size[1]) as f32).min(self.quality.resolution());
        if self.draft
            && let Some(cost) = self.cost
        {
            let pixels = f64::from(size[0]) * f64::from(size[1]);
            shrink = shrink.min(affordable_resolution(cost * pixels));
        }
        let drawn = size.map(|v| ((v as f32 * shrink).round() as u32).clamp(1, limit));

        let wanted = Mapping {
            center: scene.camera.center,
            scale: scene.camera.pixels_per_mm.max(1e-3) * drawn[0] as f32 / size[0] as f32,
            size: drawn,
        };
        let mut is_new = self.gallery.collect();
        for item in &scene.items {
            is_new |= (self.gallery).require(device, queue, &self.pipelines.art_views, item.face);
        }
        if is_new {
            self.history.forget();
        }
        let (change, mapping) = self.history.update(scene, wanted, self.draft);
        let (shift, areas) = areas(change, &mapping);
        if areas.is_empty() && shift == IVec2::ZERO {
            return;
        }

        {
            let atlas = self.letters.atlas.lock();
            let mut atlas = atlas.unwrap_or_else(PoisonError::into_inner);
            atlas.begin_frame();
            self.list.build(scene, &mapping, &mut atlas);
            atlas.upload(queue, &self.letters.texture);
            if atlas.is_full() {
                // Some letters are missing; draw everything again next time.
                self.history.forget();
            }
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
        let uniforms = self.frame_uniforms(scene, &mapping);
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
        // Small areas say little about what the whole board costs.
        let whole = areas == [[0, 0, drawn[0], drawn[1]]];
        let timer = self.timer.take_if(|timer| whole && timer.start(encoder));
        if shift != IVec2::ZERO {
            fit(&mut self.spare);
            if let (Some(from), Some(to)) = (&self.picture, &self.spare) {
                from.copy_shifted(encoder, to, shift);
            }
            std::mem::swap(&mut self.picture, &mut self.spare);
        }
        fit(&mut self.picture);
        if self.cable_shadows.as_ref().is_none_or(|m| !m.fits(drawn)) {
            self.cable_shadows = Some(Mask::new(device, pipelines, drawn));
        }
        if self.list.steps.contains(&Step::BeginLayer) {
            fit(&mut self.layer);
        }
        self.draw_cable_shadows(encoder);
        for area in areas {
            self.draw_offscreen(encoder, scene, area);
        }
        if let Some(mut timer) = timer {
            timer.stop(encoder, u64::from(drawn[0]) * u64::from(drawn[1]));
            self.timer = Some(timer);
        }
    }

    /// Draws the prepared frame. The pass's viewport is already set.
    pub fn paint(&self, pass: &mut wgpu::RenderPass<'static>) {
        if let Some(picture) = &self.picture {
            pass.set_pipeline(&self.pipelines.present);
            pass.set_bind_group(0, &self.resources, &[]);
            pass.set_bind_group(1, &picture.source, &[]);
            pass.draw(0..4, 0..gpu::PRESENT_TILES);
        }
    }

    fn draw_cable_shadows(&self, encoder: &mut wgpu::CommandEncoder) {
        let (Some(picture), Some(mask)) = (&self.picture, &self.cable_shadows) else {
            return;
        };
        let mut pass = mask.begin(encoder, picture.used);
        pass.set_bind_group(0, &self.resources, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.set_pipeline(&self.pipelines.cable_shadow);
        pass.draw(0..4, self.list.cable_shadows.clone());
    }

    /// Draws what is within a left, top, width and height.
    fn draw_offscreen(&self, encoder: &mut wgpu::CommandEncoder, scene: &Scene, area: [u32; 4]) {
        let (Some(picture), Some(mask)) = (&self.picture, &self.cable_shadows) else {
            return;
        };
        let mut in_layer = false;
        let mut pass = picture.begin(encoder, wgpu::LoadOp::Load, area);
        pass.set_bind_group(0, &self.resources, &[]);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.set_pipeline(&self.pipelines.board);
        pass.set_bind_group(1, &mask.source, &[]);
        pass.draw(0..4, self.list.board.clone());
        for step in &self.list.steps {
            match step {
                Step::Draw(shader, range) => {
                    pass.set_pipeline(self.pipelines.shape(*shader, in_layer));
                    pass.draw(0..shader.vertices(), range.clone());
                }
                Step::Art(item, instance) => {
                    let art = self.gallery.get(scene.items[*item].face);
                    pass.set_pipeline(&self.pipelines.art);
                    pass.set_bind_group(1, art, &[]);
                    pass.draw(0..4, *instance..instance + 1);
                }
                Step::BeginLayer => {
                    let Some(layer) = &self.layer else { continue };
                    drop(pass);
                    in_layer = true;
                    pass =
                        layer.begin(encoder, wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), area);
                    pass.set_bind_group(0, &self.resources, &[]);
                    pass.set_vertex_buffer(0, self.instances.slice(..));
                }
                Step::EndLayer(instance) => {
                    let Some(layer) = &self.layer else { continue };
                    drop(pass);
                    in_layer = false;
                    pass = picture.begin(encoder, wgpu::LoadOp::Load, area);
                    pass.set_vertex_buffer(0, self.instances.slice(..));
                    pass.set_pipeline(&self.pipelines.layer);
                    pass.set_bind_group(0, &self.resources, &[]);
                    pass.set_bind_group(1, &layer.source, &[]);
                    pass.draw(0..3, *instance..instance + 1);
                }
            }
        }
    }

    /// Matches `Frame` in `common.wgsl`.
    fn frame_uniforms(&self, scene: &Scene, mapping: &Mapping) -> [f32; FRAME_LEN] {
        let light = &scene.light;
        let center = mapping.center;
        let half = mapping.middle() / mapping.scale;
        let n = light.direction.normalize_or(glam::Vec3::Z);
        let u = n.cross(glam::Vec3::Y).normalize_or(glam::Vec3::X);
        let v = n.cross(u);
        #[rustfmt::skip]
        let uniforms = [
            center.x, center.y, half.x, half.y,
            mapping.scale, build::LEAN, build::EYE, build::PLANE,
            n.x, n.y, n.z, self.quality.rays(),
            light.color.x, light.color.y, light.color.z, self.quality.taps(),
            light.ambient.x, light.ambient.y, light.ambient.z, 0.0,
            u.x, u.y, u.z, 0.0,
            v.x, v.y, v.z, 0.0,
        ];
        uniforms
    }
}

/// Share of the resolution at which a picture that takes `whole` milliseconds
/// stays within the budget.
fn affordable_resolution(whole: f64) -> f32 {
    let share = (BUDGET / whole).sqrt() as f32;
    // Slightly fewer pixels are not worth the softer picture.
    if share > 0.95 {
        1.0
    } else {
        share.max(COARSEST)
    }
}

/// How far the last picture has moved, and which parts of it to draw again, each
/// as left, top, width and height in pixels.
fn areas(change: Change, mapping: &Mapping) -> (IVec2, Vec<[u32; 4]>) {
    let [width, height] = mapping.size;
    let everything = (IVec2::ZERO, vec![[0, 0, width, height]]);
    let Change::Part { shift, area } = change else {
        return everything;
    };
    let gone = shift.abs().as_uvec2();
    if gone.x >= width / 2 || gone.y >= height / 2 {
        return everything;
    }
    let mut areas = Vec::new();
    // What came into view: a row across, and the rest of a column.
    let top = if shift.y > 0 { 0 } else { height - gone.y };
    if gone.y > 0 {
        areas.push([0, top, width, gone.y]);
    }
    if gone.x > 0 {
        let left = if shift.x > 0 { 0 } else { width - gone.x };
        let below = if shift.y > 0 { gone.y } else { 0 };
        areas.push([left, below, gone.x, height - gone.y]);
    }
    if let Some(area) = area {
        let [low, high] = area.map(|p| {
            let pixel = (p - mapping.center) * mapping.scale + mapping.middle();
            pixel.clamp(Vec2::ZERO, mapping.middle() * 2.0)
        });
        let (low, high) = (low.floor().as_uvec2(), high.ceil().as_uvec2());
        if low.x < high.x && low.y < high.y {
            areas.push([low.x, low.y, high.x - low.x, high.y - low.y]);
        }
    }
    (shift, areas)
}

const FRAME_LEN: usize = 28;
const FRAME_SIZE: u64 = (FRAME_LEN * size_of::<f32>()) as u64;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_drops_only_as_far_as_needed() {
        assert_eq!(affordable_resolution(BUDGET * 0.3), 1.0);
        let share = affordable_resolution(BUDGET * 2.0);
        assert!((f64::from(share * share) - 0.5).abs() < 1e-3);
        assert_eq!(affordable_resolution(BUDGET * 100.0), COARSEST);
    }

    #[test]
    fn slow_hardware_draws_fewer_pixels_until_the_board_rests() {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()));
        let Ok(adapter) = adapter else {
            let required = std::env::var_os("TONEBENCH_REQUIRE_GPU").is_some();
            assert!(!required, "no graphics adapter");
            eprintln!("skipped: no graphics adapter");
            return;
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).expect("a device");
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let mut renderer = Renderer::new(&device, &queue, format);
        renderer.set_quality(Quality::High);
        let size = [400, 200];
        // Four times too slow.
        renderer.cost = Some(BUDGET * 4.0 / 80_000.0);
        let mut scene = Scene::default();
        let mut draw = |scene: &Scene| {
            let mut encoder = device.create_command_encoder(&Default::default());
            renderer.prepare(&device, &queue, &mut encoder, scene, size);
            queue.submit([encoder.finish()]);
            let used = renderer.picture.as_ref().expect("a picture").used;
            (used, renderer.is_draft())
        };
        assert_eq!(draw(&scene), (size, false));
        scene.camera.pixels_per_mm *= 1.1;
        assert_eq!(draw(&scene), ([200, 100], true));
        assert_eq!(draw(&scene), (size, false));
        // Scrolling reuses the picture instead.
        scene.camera.center.y += 5.0;
        assert_eq!(draw(&scene), (size, false));
    }

    #[test]
    fn scrolling_draws_only_what_comes_into_view() {
        let mapping = Mapping {
            center: Vec2::ZERO,
            scale: 2.0,
            size: [100, 80],
        };
        let part = |x, y, area| {
            let shift = IVec2::new(x, y);
            areas(Change::Part { shift, area }, &mapping)
        };
        let nothing: Vec<[u32; 4]> = vec![];
        assert_eq!(part(0, 0, None), (IVec2::ZERO, nothing));
        assert_eq!(part(0, 7, None).1, [[0, 0, 100, 7]]);
        assert_eq!(part(-3, -7, None).1, [[0, 73, 100, 7], [97, 0, 3, 73]]);
        let area = Some([Vec2::new(-500.0, -1.0), Vec2::new(3.2, 4.0)]);
        assert_eq!(part(0, 0, area).1, [[0, 38, 57, 10]]);
        let whole = (IVec2::ZERO, vec![[0, 0, 100, 80]]);
        assert_eq!(part(0, 60, None), whole);
        assert_eq!(areas(Change::Everything, &mapping), whole);
    }
}
