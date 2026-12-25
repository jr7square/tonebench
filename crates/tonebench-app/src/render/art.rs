//! Artwork on enclosures.
//!
//! Each design is a small shader that paints a face once, the first time it is
//! seen. The result is kept in textures, so the art may be as elaborate as it
//! likes: it costs nothing while playing.

use std::collections::HashMap;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use eframe::wgpu;

use super::gpu;
use crate::scene::{Art, Face};

/// Texels per millimetre, enough for the closest the board is seen.
const DENSITY: f32 = 9.0;
/// Largest side of a texture.
const LARGEST: f32 = 2048.0;
/// Colour and cover, light and height, foil and roughness.
const FORMATS: [wgpu::TextureFormat; 3] = [
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Rg8Unorm,
];
/// How long the graphics card may be kept from drawing frames at a time.
const SLICE: Duration = Duration::from_millis(4);
const PRELUDE: &str = include_str!("shaders/art.wgsl");

type Key = (&'static str, [u32; 2]);

/// Everything painted so far.
pub(super) struct Gallery {
    painted: HashMap<Key, wgpu::BindGroup>,
    /// Shown until the art is there: nothing over the bare finish.
    blank: wgpu::BindGroup,
    /// What is being painted on other threads.
    underway: HashMap<Key, JoinHandle<wgpu::BindGroup>>,
    /// Whether to use other threads. Compiling a shader can take longer than a
    /// frame, the first time a computer does it much longer.
    pub in_background: bool,
}

fn key(face: &Face, art: &Art) -> Key {
    (art.name, [face.size.x.to_bits(), face.size.y.to_bits()])
}

impl Gallery {
    pub fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        // New textures are transparent.
        let views = FORMATS.map(|format| {
            texture(device, "blank", glam::UVec2::ONE, 1, format)
                .create_view(&wgpu::TextureViewDescriptor::default())
        });
        Self {
            blank: gpu::bind_views(device, layout, &views),
            painted: HashMap::new(),
            underway: HashMap::new(),
            in_background: false,
        }
    }

    pub fn get(&self, face: &Face) -> &wgpu::BindGroup {
        let art = face.art.as_ref();
        art.and_then(|art| self.painted.get(&key(face, art)))
            .unwrap_or(&self.blank)
    }

    /// Whether some art is still missing.
    pub fn is_busy(&self) -> bool {
        !self.underway.is_empty()
    }

    /// Hangs up what was finished. Returns whether there was anything.
    pub fn collect(&mut self) -> bool {
        let done: Vec<Key> = (self.underway.iter())
            .filter(|(_, thread)| thread.is_finished())
            .map(|(key, _)| *key)
            .collect();
        for key in &done {
            // Without its art, gear shows its bare finish.
            if let Some(Ok(art)) = self.underway.remove(key).map(JoinHandle::join) {
                self.painted.insert(*key, art);
            }
        }
        !done.is_empty()
    }

    /// Paints the art of a face unless that was done before.
    pub fn require(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        face: &'static Face,
    ) {
        let Some(art) = &face.art else { return };
        let key = key(face, art);
        if self.painted.contains_key(&key) || self.underway.contains_key(&key) {
            return;
        }
        if self.in_background {
            let (device, queue, layout) = (device.clone(), queue.clone(), layout.clone());
            let thread = std::thread::Builder::new().name("art".into());
            if let Ok(thread) =
                thread.spawn(move || paint(&device, &queue, &layout, (face, art), true))
            {
                self.underway.insert(key, thread);
                return;
            }
        }
        let art = paint(device, queue, layout, (face, art), false);
        self.painted.insert(key, art);
    }
}

impl Drop for Gallery {
    fn drop(&mut self) {
        // Graphics drivers do not like to be interrupted by the end of a program.
        for (_, thread) in self.underway.drain() {
            let _ = thread.join();
        }
    }
}

fn texture(
    device: &wgpu::Device,
    label: &str,
    size: glam::UVec2,
    levels: u32,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.x,
            height: size.y,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

/// Paints the art of a face; `gently` means in slices, so that frames can be drawn
/// in between.
fn paint(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    (face, art): (&Face, &Art),
    gently: bool,
) -> wgpu::BindGroup {
    let density = DENSITY.min(LARGEST / face.size.max_element());
    let size = (face.size * density).as_uvec2().max(glam::UVec2::ONE);
    let levels = size.max_element().ilog2() + 1;
    let textures = FORMATS.map(|format| texture(device, art.name, size, levels, format));

    // The size is part of the source, which saves a uniform buffer.
    let half = face.size / 2.0;
    let source = format!(
        "const HALF: vec2f = vec2f({:?}, {:?});\nconst DENSITY: f32 = {density:?};\n{PRELUDE}\n{}",
        half.x, half.y, art.source
    );
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(art.name),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let make = |fragment: &str, groups: &[Option<&wgpu::BindGroupLayout>]| {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(art.name),
            bind_group_layouts: groups,
            immediate_size: 0,
        });
        let targets = FORMATS.map(|format| Some(format.into()));
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(art.name),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs_canvas"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some(fragment),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        })
    };
    let (canvas, halve) = (make("fs_canvas", &[]), make("fs_halve", &[Some(layout)]));
    let level = |level: u32| {
        textures.each_ref().map(|texture| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        })
    };
    // The canvas in slices, then the smaller copies in one go.
    let mut rows = if gently { 8 } else { size.y };
    let mut top = 0;
    let views = level(0);
    while top < size.y {
        let height = rows.min(size.y - top);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut pass = begin(&mut encoder, &views, top == 0);
        pass.set_pipeline(&canvas);
        pass.set_scissor_rect(0, top, size.x, height);
        pass.draw(0..3, 0..1);
        drop(pass);
        queue.submit([encoder.finish()]);
        top += height;
        if gently {
            let ratio = SLICE.as_secs_f32() / wait(device, queue).as_secs_f32().max(1e-4);
            rows = ((height as f32 * ratio.clamp(0.25, 2.0)) as u32).max(1);
        }
    }
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    for index in 1..levels {
        let above = gpu::bind_views(device, layout, &level(index - 1));
        let mut pass = begin(&mut encoder, &level(index), true);
        pass.set_pipeline(&halve);
        pass.set_bind_group(0, &above, &[]);
        pass.draw(0..3, 0..1);
    }
    queue.submit([encoder.finish()]);
    let whole = textures
        .each_ref()
        .map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()));
    gpu::bind_views(device, layout, &whole)
}

fn begin<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    views: &[wgpu::TextureView; 3],
    clear: bool,
) -> wgpu::RenderPass<'a> {
    let load = if clear {
        wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
    } else {
        wgpu::LoadOp::Load
    };
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("art"),
        color_attachments: &views.each_ref().map(|view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })
        }),
        ..Default::default()
    })
}

/// Waits until everything submitted is drawn, without keeping other threads from
/// submitting more. Returns how long it took.
fn wait(device: &wgpu::Device, queue: &wgpu::Queue) -> Duration {
    let start = Instant::now();
    let (done, finished) = std::sync::mpsc::channel();
    queue.on_submitted_work_done(move || {
        let _ = done.send(());
    });
    while finished.try_recv().is_err() && start.elapsed() < Duration::from_secs(2) {
        let _ = device.poll(wgpu::PollType::Poll);
        std::thread::sleep(Duration::from_micros(300));
    }
    start.elapsed()
}
