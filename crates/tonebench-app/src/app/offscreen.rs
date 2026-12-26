//! Runs the interface without a window, for pictures, measurements and tests.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result, ensure};
use eframe::{
    egui::{
        self, Event, Key, Modifiers, PointerButton, Pos2, Rect, ViewportCommand, ViewportInfo,
        accesskit::{Node, NodeId},
        epaint::ClippedPrimitive,
        vec2,
    },
    egui_wgpu::{RenderState, RendererOptions, ScreenDescriptor, WgpuConfiguration, wgpu},
};

use super::{Shell, settings::Store, stage, style};

/// Time between frames, as on a 144 Hz display.
const FRAME: f64 = 1.0 / 144.0;
/// Simulated time after which movement should have ended.
const SETTLE_SECONDS: f64 = 5.0;

/// How long each tone of a screenshot is played, enough for every message.
const TONE_SECONDS: f64 = 3.0;

/// Drives a [`Shell`] with made-up time and input.
pub struct Harness {
    /// The interface.
    pub shell: Shell,
    /// Shared with the interface.
    pub ctx: egui::Context,
    size: [u32; 2],
    scale: f32,
    time: f64,
    events: Vec<Event>,
    modifiers: Modifiers,
    /// Makes the next frame see a request to close the window.
    pub close_requested: bool,
    /// Window commands sent during the last frame.
    pub commands: Vec<ViewportCommand>,
    /// Everything on screen, as told to assistive technology.
    pub nodes: Vec<(NodeId, Node)>,
    /// What the instrument plays, instead of there being no live audio.
    pub tone: Option<Tone>,
    /// When the interface wants its next frame.
    pub repaint: Duration,
    textures: egui::TexturesDelta,
    primitives: Vec<ClippedPrimitive>,
}

/// A made-up instrument for the tuner to hear.
pub struct Tone {
    /// Frequency in Hz. Zero is silence.
    pub frequency: f64,
    /// Level relative to full scale.
    pub level: f64,
    time: f64,
    phase: f64,
}

impl Tone {
    const SAMPLE_RATE: f32 = 48_000.0;

    /// Starts to play.
    #[must_use]
    pub fn new(frequency: f64) -> Self {
        Self {
            frequency,
            level: 0.1,
            time: 0.0,
            phase: 0.0,
        }
    }

    pub(super) fn play(&mut self, seconds: f64) -> Vec<f32> {
        let rate = f64::from(Self::SAMPLE_RATE);
        let before = (self.time * rate).round();
        self.time += seconds;
        let count = ((self.time * rate).round() - before) as usize;
        let samples = (0..count).map(|_| {
            self.phase += self.frequency / rate * std::f64::consts::TAU;
            let overtones = (2.0 * self.phase).sin() + 0.5 * (3.0 * self.phase).sin();
            (self.level * (self.phase.sin() + overtones) / 2.5) as f32
        });
        samples.collect()
    }
}

impl Harness {
    /// Creates an interface of `size` physical pixels at `scale` pixels per
    /// point.
    #[must_use]
    pub fn new(size: [u32; 2], scale: f32) -> Self {
        Self::with_store(size, scale, Store::default())
    }

    /// Creates one with settings and a preset library.
    #[must_use]
    pub fn with_store(size: [u32; 2], scale: f32, store: Store) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        Self {
            shell: Shell::new(&ctx, store),
            ctx,
            size,
            scale,
            time: 0.0,
            events: Vec::new(),
            modifiers: Modifiers::NONE,
            close_requested: false,
            commands: Vec::new(),
            nodes: Vec::new(),
            tone: None,
            repaint: Duration::ZERO,
            textures: egui::TexturesDelta::default(),
            primitives: Vec::new(),
        }
    }

    /// Queues input for the next frame.
    pub fn event(&mut self, event: Event) {
        self.events.push(event);
    }

    /// Moves the pointer to a position in points.
    pub fn move_to(&mut self, position: Pos2) {
        self.event(Event::PointerMoved(position));
    }

    /// Presses or releases the primary button.
    pub fn button(&mut self, position: Pos2, pressed: bool) {
        self.event(Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed,
            modifiers: self.modifiers,
        });
    }

    /// Presses and releases a key and draws a frame.
    pub fn press(&mut self, modifiers: Modifiers, key: Key) {
        self.modifiers = modifiers;
        for pressed in [true, false] {
            self.event(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
        self.frame();
        self.modifiers = Modifiers::NONE;
    }

    /// Draws one frame. Returns the CPU time it took.
    pub fn frame(&mut self) -> Duration {
        self.time += FRAME;
        let screen = vec2(self.size[0] as f32, self.size[1] as f32) / self.scale;
        let mut viewport = ViewportInfo {
            native_pixels_per_point: Some(self.scale),
            focused: Some(true),
            ..ViewportInfo::default()
        };
        if std::mem::take(&mut self.close_requested) {
            viewport.events.push(egui::ViewportEvent::Close);
        }
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen)),
            viewports: [(egui::ViewportId::ROOT, viewport)].into_iter().collect(),
            time: Some(self.time),
            predicted_dt: FRAME as f32,
            events: std::mem::take(&mut self.events),
            ..egui::RawInput::default()
        };
        if let Some(tone) = &mut self.tone {
            let samples = tone.play(FRAME);
            self.shell.hear(Tone::SAMPLE_RATE, &samples, self.time);
        }
        let start = Instant::now();
        let output = self.ctx.run_ui(input, |ui| self.shell.ui(ui));
        self.primitives = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let elapsed = start.elapsed();
        self.textures.append(output.textures_delta);
        let update = output.platform_output.accesskit_update;
        self.nodes = update.map(|update| update.nodes).unwrap_or_default();
        let root = output.viewport_output.into_values().next();
        (self.commands, self.repaint) = root
            .map(|root| (root.commands, root.repaint_delay))
            .unwrap_or_default();
        elapsed
    }

    /// Draws frames until nothing moves, no file is being read or written and the
    /// engine has taken all changes. The last two take real time, unlike frames.
    pub fn settle(&mut self) -> Result<()> {
        let mut end = self.time + SETTLE_SECONDS;
        self.frame();
        let is_waiting =
            |shell: &Shell| shell.files.is_busy() || shell.session.is_waiting_for_engine();
        while is_waiting(&self.shell) || self.repaint < Duration::from_millis(20) {
            if is_waiting(&self.shell) {
                std::thread::sleep(Duration::from_millis(1));
                end = self.time + SETTLE_SECONDS;
            } else {
                ensure!(self.time < end, "the interface never comes to rest");
            }
            self.frame();
        }
        Ok(())
    }

    /// Draws frames until every capture and cabinet of the chain is loaded, or
    /// cannot be.
    fn wait_for_captures(&mut self) -> Result<()> {
        let start = Instant::now();
        let is_loading = |shell: &Shell| {
            let mut chain = shell.session.chain().iter();
            chain.any(|block| {
                shell.session.file_status(block.id) == Some(tonebench_engine::FileStatus::Loading)
            })
        };
        while is_loading(&self.shell) {
            ensure!(start.elapsed().as_secs() < 30, "a capture never loads");
            std::thread::sleep(Duration::from_millis(5));
            self.frame();
        }
        self.settle()
    }
}

impl Drop for Harness {
    fn drop(&mut self) {
        // Without this, egui takes textures nobody drew for a mistake.
        self.textures.clear();
    }
}

/// Draws a [`Harness`] into a texture. Needs to see all of its pictures, so
/// each one needs its own.
pub struct Gpu {
    state: RenderState,
    target: wgpu::Texture,
    screen: ScreenDescriptor,
}

impl Gpu {
    /// Prepares pictures of `size` pixels at `scale` pixels per point.
    pub fn new(size: [u32; 2], scale: f32) -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let config = WgpuConfiguration::default();
        let options = RendererOptions::default();
        let state = pollster::block_on(RenderState::create(&config, &instance, None, options))
            .context("no usable graphics device")?;
        let largest = state.device.limits().max_texture_dimension_2d;
        ensure!(
            size.iter().all(|side| (1..=largest).contains(side)),
            "this graphics device draws at most {largest} pixels across"
        );
        stage::install_renderer(&state, false);
        let target = state.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen"),
            size: extent(size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: state.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let screen = ScreenDescriptor {
            size_in_pixels: size,
            pixels_per_point: scale,
        };
        Ok(Self {
            state,
            target,
            screen,
        })
    }

    /// Submits the last frame. Returns the CPU time it took.
    fn draw(&self, harness: &mut Harness) -> Duration {
        let start = Instant::now();
        let RenderState { device, queue, .. } = &self.state;
        let mut renderer = self.state.renderer.write();
        let mut textures = std::mem::take(&mut harness.textures);
        for (id, deltas) in &textures.set {
            for delta in deltas {
                renderer.update_texture(device, queue, *id, delta);
            }
        }
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        let mut commands = renderer.update_buffers(
            device,
            queue,
            &mut encoder,
            &harness.primitives,
            &self.screen,
        );
        let view = self
            .target
            .create_view(&wgpu::TextureViewDescriptor::default());
        let [r, g, b, a] = style::BACKDROP.to_normalized_gamma_f32().map(f64::from);
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("offscreen"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            })
            .forget_lifetime();
        renderer.render(&mut pass, &harness.primitives, &self.screen);
        drop(pass);
        for id in &textures.free {
            renderer.free_texture(id);
        }
        textures.clear();
        commands.push(encoder.finish());
        queue.submit(commands);
        start.elapsed()
    }

    fn finish(&self) -> Result<()> {
        self.state
            .device
            .poll(wgpu::PollType::wait_indefinitely())
            .context("the graphics device stopped responding")?;
        Ok(())
    }

    /// Reads back tightly packed RGBA.
    fn read(&self) -> Result<Vec<u8>> {
        let RenderState { device, queue, .. } = &self.state;
        let [width, height] = self.screen.size_in_pixels;
        let row = width * 4;
        let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            self.target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: None,
                },
            },
            extent(self.screen.size_in_pixels),
        );
        queue.submit([encoder.finish()]);
        let (sender, receiver) = std::sync::mpsc::channel();
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.finish()?;
        receiver.recv()??;
        let mapped = slice.get_mapped_range()?;
        let mut pixels = Vec::with_capacity((row * height) as usize);
        for line in mapped.chunks(padded as usize) {
            pixels.extend_from_slice(&line[..row as usize]);
        }
        Ok(pixels)
    }
}

fn extent([width, height]: [u32; 2]) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

/// Draws the interface at rest into a PNG file, after pressing `keys` and letting
/// the tuner hear `tones`, one after the other.
pub fn screenshot(
    file: &Path,
    size: [u32; 2],
    scale: f32,
    preset: Option<PathBuf>,
    keys: &[(Modifiers, Key)],
    tones: &[f64],
) -> Result<()> {
    let gpu = Gpu::new(size, scale)?;
    let mut harness = Harness::new(size, scale);
    if let Some(preset) = preset {
        harness.shell.open(&harness.ctx, preset);
    }
    harness.settle()?;
    harness.wait_for_captures()?;
    for (modifiers, key) in keys {
        harness.press(*modifiers, *key);
        harness.settle()?;
    }
    for tone in tones {
        harness.tone = Some(Tone::new(*tone));
        for _ in 0..(TONE_SECONDS / FRAME) as usize {
            harness.frame();
        }
    }
    save(&gpu, &mut harness, file)
}

/// Writes the last frame into a PNG file.
pub fn save(gpu: &Gpu, harness: &mut Harness, file: &Path) -> Result<()> {
    gpu.draw(harness);
    let pixels = gpu.read()?;
    let output =
        std::fs::File::create(file).with_context(|| format!("cannot write {}", file.display()))?;
    let [width, height] = harness.size;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(output), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}

/// Measures the CPU time of frames while a pedal is dragged about, and prints
/// a summary.
pub fn bench(size: [u32; 2], scale: f32, preset: Option<PathBuf>) -> Result<()> {
    const FRAMES: usize = 1000;
    let gpu = Gpu::new(size, scale)?;
    let mut harness = Harness::new(size, scale);
    match preset {
        Some(preset) => harness.shell.open(&harness.ctx, preset),
        None => {
            for effect in tonebench_dsp::effects().take(8) {
                harness.shell.add_after_selection(&harness.ctx, effect);
            }
        }
    }
    harness.settle()?;
    gpu.draw(&mut harness);
    let first = harness.shell.session.chain().first().map(|block| block.id);
    let rect = first
        .and_then(|id| harness.shell.stage.block_rect(id))
        .context("there is nothing to drag")?;
    // Near the edge there is only enclosure to take hold of.
    let start = rect.left_center() + vec2(5.0, 0.0);
    let screen = vec2(size[0] as f32, size[1] as f32) / scale;
    harness.move_to(start);
    harness.button(start, true);
    let mut interface = Vec::with_capacity(FRAMES);
    let mut drawing = Vec::with_capacity(FRAMES);
    for i in 0..FRAMES {
        let angle = i as f32 / FRAMES as f32 * std::f32::consts::TAU * 3.0;
        let sweep = vec2(0.5 - 0.42 * angle.cos(), 0.5 + 0.3 * (angle * 2.0).sin());
        harness.move_to((sweep * screen).to_pos2());
        interface.push(harness.frame());
        drawing.push(gpu.draw(&mut harness));
        gpu.finish()?;
    }
    let dragging = harness.shell.stage.is_dragging();
    harness.button(start, false);
    harness.settle()?;

    // From one end to the other and back, with the dashboard coming and going.
    harness.shell.selected = first;
    let mut zooming = Vec::with_capacity(FRAMES);
    for i in 0..FRAMES {
        let angle = i as f32 / FRAMES as f32 * std::f32::consts::TAU * 3.0;
        let middle = (screen / 2.0).to_pos2();
        let percent = 60.0 + 40.0 * angle.cos();
        harness.shell.stage.view.zoom_to(percent, middle, false);
        let interface = harness.frame();
        zooming.push(interface + gpu.draw(&mut harness));
        gpu.finish()?;
    }

    println!("{FRAMES} frames at {}x{}, scale {scale}", size[0], size[1]);
    if !dragging {
        println!("warning: the pedal could not be picked up; only pointer movement was measured");
    }
    println!("CPU milliseconds   median     95%     99%     max");
    let total = interface.iter().zip(&drawing).map(|(a, b)| *a + *b);
    for (name, times) in [
        ("whole frame", total.collect()),
        ("interface", interface.clone()),
        ("drawing", drawing.clone()),
        ("zooming, whole", zooming),
    ] {
        print_times(name, times);
    }
    Ok(())
}

fn print_times(name: &str, mut times: Vec<Duration>) {
    times.sort();
    let at = |share: f64| {
        let index = ((times.len() - 1) as f64 * share).round() as usize;
        times[index].as_secs_f64() * 1000.0
    };
    println!(
        "{name:<16}  {:>7.3} {:>7.3} {:>7.3} {:>7.3}",
        at(0.5),
        at(0.95),
        at(0.99),
        at(1.0)
    );
}
