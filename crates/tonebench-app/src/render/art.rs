//! Artwork on enclosures.
//!
//! Each design is a small shader that paints a face once, the first time it is
//! seen. The result is kept in textures, so the art may be as elaborate as it
//! likes: it costs nothing while playing.
//!
//! Compiling such a shader can take most of a second, the first time a computer does
//! it. Gear must never look unfinished meanwhile, so in the window other threads
//! compile all of them beforehand. Gear that arrives is then sketched within the same
//! frame, and painted in full right after. If its shader is not there yet, a small
//! picture stands in.
//!
//! Only the thread that draws the frames may give work to the graphics card: wgpu cannot
//! resize a window while another one does, and ends the program. So the others hand
//! theirs in, and it goes out with the next frame.

use std::collections::{HashMap, HashSet, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use eframe::wgpu;

use super::gpu;
use crate::scene::{Art, Face};

/// Texels per millimetre, enough for the closest the board is seen.
const DENSITY: f32 = 9.0;
/// The same for a sketch, which takes a ninth of the time.
const SKETCH: f32 = 3.0;
/// Largest side of a texture.
const LARGEST: f32 = 2048.0;
/// Colour and cover, light and height, foil and roughness.
const FORMATS: [wgpu::TextureFormat; 3] = [
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Rgba8UnormSrgb,
    wgpu::TextureFormat::Rg8Unorm,
];
/// How long the graphics card may be kept from drawing frames at a time. There is one
/// slice in a frame, so much shorter ones would leave art blurred for long.
const SLICE: Duration = Duration::from_millis(8);
const PRELUDE: &str = include_str!("shaders/art.wgsl");

type Key = (&'static str, [u32; 2]);
type Program = Arc<Painter>;

/// Work for the graphics card from another thread.
struct Order {
    commands: wgpu::CommandBuffer,
    news: mpsc::Sender<News>,
}

/// What becomes of an [`Order`].
enum News {
    Sent,
    /// How long it took.
    Done(Duration),
}

/// How a painting gets to the graphics card.
#[derive(Clone, Copy)]
enum Way<'a> {
    /// At once, from the thread that draws the frames.
    Direct(&'a wgpu::Queue),
    /// From any other, in slices, so that frames can be drawn in between.
    Orders(&'a mpsc::Sender<Order>),
}

/// A small picture of finished gear: its name, and what reads it as its size and
/// pixels of red, green, blue and alpha.
pub type StandIn = (&'static str, fn(&str) -> Option<([u32; 2], Vec<u8>)>);

/// Everything painted so far.
pub(super) struct Gallery {
    painted: HashMap<Key, wgpu::BindGroup>,
    /// Shown until the painting is there.
    sketches: HashMap<Key, wgpu::BindGroup>,
    stand_ins: HashMap<Key, StandIn>,
    /// Nothing over the bare finish.
    blank: wgpu::BindGroup,
    /// What is being painted on other threads.
    underway: HashMap<Key, JoinHandle<Option<wgpu::BindGroup>>>,
    orders: mpsc::Sender<Order>,
    /// Nothing when it is all over.
    inbox: Option<Mutex<mpsc::Receiver<Order>>>,
    workshop: Option<Workshop>,
}

fn key(face: &Face, art: &Art) -> Key {
    (art.name, [face.size.x.to_bits(), face.size.y.to_bits()])
}

/// Where other threads compile shaders.
struct Workshop {
    queue: Arc<Mutex<VecDeque<(&'static Face, &'static Art)>>>,
    /// In the queue or being compiled.
    ordered: HashSet<Key>,
    /// Of `ordered`, what is on the board already.
    awaited: HashSet<Key>,
    ready: HashMap<Key, Program>,
    threads: Vec<JoinHandle<()>>,
    done: Arc<Mutex<Vec<Finished>>>,
}

/// Nothing if the shader could not be compiled.
type Finished = (Key, Option<Program>);

impl Workshop {
    fn new() -> Self {
        Self {
            queue: Arc::default(),
            ordered: HashSet::new(),
            awaited: HashSet::new(),
            ready: HashMap::new(),
            threads: Vec::new(),
            done: Arc::default(),
        }
    }

    fn order(&mut self, face: &'static Face, art: &'static Art, urgent: bool) {
        let key = key(face, art);
        let mut queue = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        if self.ordered.insert(key) {
            queue.push_back((face, art));
        }
        if urgent && self.awaited.insert(key) {
            let place = queue
                .iter()
                .position(|(face, art)| self::key(face, art) == key);
            if let Some(next) = place.and_then(|place| queue.remove(place)) {
                queue.push_front(next);
            }
        }
    }

    /// Has enough threads work on the queue. They end with it.
    fn hire(&mut self, device: &wgpu::Device, layout: &wgpu::BindGroupLayout) {
        self.threads.retain(|thread| !thread.is_finished());
        let orders = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        let left = orders.len();
        drop(orders);
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let most = (cores / 4).clamp(1, 4).min(self.threads.len() + left);
        while self.threads.len() < most {
            let (device, layout) = (device.clone(), layout.clone());
            let (orders, done) = (self.queue.clone(), self.done.clone());
            let work = move || {
                loop {
                    let mut waiting = orders.lock().unwrap_or_else(PoisonError::into_inner);
                    let Some((face, art)) = waiting.pop_front() else {
                        return;
                    };
                    drop(waiting);
                    let compile = || Arc::new(Painter::new(&device, &layout, (face, art)));
                    let painter = catch_unwind(AssertUnwindSafe(compile)).ok();
                    done.lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push((key(face, art), painter));
                }
            };
            let Ok(thread) = std::thread::Builder::new()
                .name("art shaders".into())
                .spawn(work)
            else {
                return;
            };
            self.threads.push(thread);
        }
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        let mut queue = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        queue.clear();
        drop(queue);
        // Graphics drivers do not like to be interrupted by the end of a program.
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Gallery {
    pub fn new(device: &wgpu::Device, layout: &wgpu::BindGroupLayout) -> Self {
        // New textures are transparent.
        let views = FORMATS.map(|format| {
            texture(device, "blank", glam::UVec2::ONE, 1, format)
                .create_view(&wgpu::TextureViewDescriptor::default())
        });
        let (orders, inbox) = mpsc::channel();
        Self {
            orders,
            inbox: Some(Mutex::new(inbox)),
            blank: gpu::bind_views(device, layout, &views),
            painted: HashMap::new(),
            sketches: HashMap::new(),
            stand_ins: HashMap::new(),
            underway: HashMap::new(),
            workshop: None,
        }
    }

    /// Paints on other threads from now on, and compiles the shaders of these faces
    /// `ahead` of their first use.
    pub fn open_workshop(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        gear: impl IntoIterator<Item = (&'static Face, StandIn)>,
        ahead: bool,
    ) {
        let mut workshop = Workshop::new();
        for (face, picture) in gear {
            let Some(art) = &face.art else { continue };
            self.stand_ins.insert(key(face, art), picture);
            if ahead {
                workshop.order(face, art, false);
            }
        }
        workshop.hire(device, layout);
        self.workshop = Some(workshop);
    }

    pub fn get(&self, face: &Face) -> &wgpu::BindGroup {
        let key = face.art.as_ref().map(|art| key(face, art));
        key.and_then(|key| self.painted.get(&key).or_else(|| self.sketches.get(&key)))
            .unwrap_or(&self.blank)
    }

    /// Whether other threads have compiled everything that was asked of them so far.
    pub fn is_prepared(&self) -> bool {
        self.workshop.as_ref().is_none_or(|workshop| {
            let done = workshop.done.lock().unwrap_or_else(PoisonError::into_inner);
            done.len() == workshop.ordered.len()
        })
    }

    /// Whether some art that is on the board is not finished.
    pub fn is_busy(&self) -> bool {
        let awaits = |workshop: &Workshop| !workshop.awaited.is_empty();
        !self.underway.is_empty() || self.workshop.as_ref().is_some_and(awaits)
    }

    /// Hangs up what was finished, and sends on what other threads have handed in.
    /// Returns whether anything was finished.
    pub fn collect(&mut self, queue: &wgpu::Queue) -> bool {
        if let Some(inbox) = &self.inbox {
            let inbox = inbox.lock().unwrap_or_else(PoisonError::into_inner);
            for Order { commands, news } in inbox.try_iter() {
                let start = Instant::now();
                queue.submit([commands]);
                let _ = news.send(News::Sent);
                queue.on_submitted_work_done(move || {
                    let _ = news.send(News::Done(start.elapsed()));
                });
            }
        }
        if let Some(workshop) = &mut self.workshop {
            let done =
                std::mem::take(&mut *workshop.done.lock().unwrap_or_else(PoisonError::into_inner));
            for (key, painter) in done {
                workshop.ordered.remove(&key);
                workshop.awaited.remove(&key);
                match painter {
                    Some(painter) => {
                        workshop.ready.insert(key, painter);
                    }
                    // It stays with its stand-in, or shows its bare finish.
                    None => {
                        let last = self.sketches.remove(&key);
                        self.painted
                            .insert(key, last.unwrap_or_else(|| self.blank.clone()));
                    }
                }
            }
        }
        let done: Vec<Key> = (self.underway.iter())
            .filter(|(_, thread)| thread.is_finished())
            .map(|(key, _)| *key)
            .collect();
        for key in &done {
            let art = self.underway.remove(key).map(JoinHandle::join);
            let sketch = self.sketches.remove(key);
            if let Some(art) = art.and_then(Result::ok).flatten().or(sketch) {
                self.painted.insert(*key, art);
            }
        }
        !done.is_empty()
    }

    /// Makes sure that a face has art, if not yet in full. Returns whether that
    /// changes what [`Self::get`] gives.
    pub fn require(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        face: &'static Face,
    ) -> bool {
        let Some(art) = &face.art else { return false };
        let key = key(face, art);
        if self.painted.contains_key(&key) || self.underway.contains_key(&key) {
            return false;
        }
        let Some(workshop) = &mut self.workshop else {
            let painter = Painter::new(device, layout, (face, art));
            if let Some(art) = painter.paint(device, queue, layout, DENSITY, Way::Direct(queue)) {
                self.painted.insert(key, art);
            }
            return true;
        };
        let Some(painter) = workshop.ready.remove(&key) else {
            workshop.order(face, art, true);
            workshop.hire(device, layout);
            if self.sketches.contains_key(&key) {
                return false;
            }
            let picture = self.stand_ins.get(&key);
            let picture = picture.and_then(|(name, read)| read(name));
            let picture = picture.and_then(|picture| hang(device, queue, layout, &picture));
            let found = picture.is_some();
            let picture = picture.unwrap_or_else(|| self.blank.clone());
            self.sketches.insert(key, picture);
            return found;
        };
        if let Some(sketch) = painter.paint(device, queue, layout, SKETCH, Way::Direct(queue)) {
            self.sketches.insert(key, sketch);
        }
        let (device_, queue_, layout_) = (device.clone(), queue.clone(), layout.clone());
        let (again, orders) = (painter.clone(), self.orders.clone());
        let work = move || again.paint(&device_, &queue_, &layout_, DENSITY, Way::Orders(&orders));
        match std::thread::Builder::new().name("art".into()).spawn(work) {
            Ok(thread) => {
                self.underway.insert(key, thread);
            }
            Err(_) => {
                let art = painter.paint(device, queue, layout, DENSITY, Way::Direct(queue));
                self.painted.extend(art.map(|art| (key, art)));
            }
        }
        true
    }
}

impl Drop for Gallery {
    fn drop(&mut self) {
        // Nobody sends on orders any more, and those who wait for that give up.
        self.inbox = None;
        // As in the workshop.
        for (_, thread) in self.underway.drain() {
            let _ = thread.join();
        }
    }
}

/// Makes a flat print of a picture.
fn hang(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    ([width, height], pixels): &([u32; 2], Vec<u8>),
) -> Option<wgpu::BindGroup> {
    let size = glam::UVec2::new(*width, *height);
    if size.min_element() == 0 || pixels.len() != (width * height * 4) as usize {
        return None;
    }
    let print = |size, format, pixels: &[u8], bytes: u32| {
        let texture = texture(device, "stand-in", size, 1, format);
        let row = wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size.x * bytes),
            rows_per_image: None,
        };
        queue.write_texture(texture.as_image_copy(), pixels, row, texture.size());
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    };
    let [color, light, metal] = FORMATS;
    let views = [
        print(size, color, pixels, 4),
        print(glam::UVec2::ONE, light, &[0, 0, 0, 128], 4),
        print(glam::UVec2::ONE, metal, &[0, 150], 2),
    ];
    Some(gpu::bind_views(device, layout, &views))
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
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// The compiled shader of a design.
struct Painter {
    name: &'static str,
    /// Of the face, in millimetres.
    size: glam::Vec2,
    canvas: wgpu::RenderPipeline,
    halve: wgpu::RenderPipeline,
    density: wgpu::BindGroupLayout,
}

impl Painter {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        (face, art): (&Face, &Art),
    ) -> Self {
        // The size is part of the source, which saves another uniform.
        let half = face.size / 2.0;
        let source = format!(
            "const HALF: vec2f = vec2f({:?}, {:?});\n{PRELUDE}\n{}",
            half.x, half.y, art.source
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(art.name),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let density = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("art density"),
            entries: &[gpu::uniform_entry(0, wgpu::ShaderStages::FRAGMENT)],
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
        Self {
            name: art.name,
            size: face.size,
            canvas: make("fs_canvas", &[None, Some(&density)]),
            halve: make("fs_halve", &[Some(layout)]),
            density,
        }
    }

    /// Paints with so many texels per millimetre. Gives nothing if its orders are not
    /// taken any more.
    fn paint(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
        density: f32,
        way: Way<'_>,
    ) -> Option<wgpu::BindGroup> {
        let density = density.min(LARGEST / self.size.max_element());
        let size = (self.size * density).as_uvec2().max(glam::UVec2::ONE);
        let levels = size.max_element().ilog2() + 1;
        let textures = FORMATS.map(|format| texture(device, self.name, size, levels, format));
        let uniform = gpu::uniform_buffer(device, "art density", 16);
        queue.write_buffer(&uniform, 0, bytemuck::cast_slice(&[density, 0.0, 0.0, 0.0]));
        let uniform = gpu::bind(device, &self.density, [uniform.as_entire_binding()]);
        let level = |level: u32| {
            textures.each_ref().map(|texture| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
        };
        // The canvas, perhaps in slices, and with the last one the smaller copies.
        let mut rows = match way {
            Way::Direct(_) => size.y,
            Way::Orders(_) => 8,
        };
        let mut top = 0;
        let views = level(0);
        while top < size.y {
            let height = rows.min(size.y - top);
            let mut encoder =
                device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
            let mut pass = begin(&mut encoder, &views, top == 0);
            pass.set_pipeline(&self.canvas);
            pass.set_bind_group(1, &uniform, &[]);
            pass.set_scissor_rect(0, top, size.x, height);
            pass.draw(0..3, 0..1);
            drop(pass);
            top += height;
            if top == size.y {
                for index in 1..levels {
                    let above = gpu::bind_views(device, layout, &level(index - 1));
                    let mut pass = begin(&mut encoder, &level(index), true);
                    pass.set_pipeline(&self.halve);
                    pass.set_bind_group(0, &above, &[]);
                    pass.draw(0..3, 0..1);
                }
            }
            match way {
                Way::Direct(queue) => {
                    queue.submit([encoder.finish()]);
                }
                Way::Orders(orders) => {
                    let took = carry_out(device, orders, encoder.finish())?;
                    let ratio = SLICE.as_secs_f32() / took.as_secs_f32().max(1e-4);
                    rows = ((height as f32 * ratio.clamp(0.25, 4.0)) as u32).max(1);
                }
            }
        }
        let whole = textures
            .each_ref()
            .map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()));
        Some(gpu::bind_views(device, layout, &whole))
    }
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

/// Hands in an order and waits until it is drawn. Returns how long that took, or nothing
/// if nobody takes orders any more.
fn carry_out(
    device: &wgpu::Device,
    orders: &mpsc::Sender<Order>,
    commands: wgpu::CommandBuffer,
) -> Option<Duration> {
    let (news, result) = mpsc::channel();
    orders.send(Order { commands, news }).ok()?;
    // A hidden window draws no frames, so this may take any time.
    result.recv().ok()?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(2) {
        match result.try_recv() {
            Ok(News::Done(took)) => return Some(took),
            Err(mpsc::TryRecvError::Disconnected) => break,
            Ok(News::Sent) | Err(mpsc::TryRecvError::Empty) => {}
        }
        let _ = device.poll(wgpu::PollType::Poll);
        std::thread::sleep(Duration::from_micros(300));
    }
    Some(start.elapsed())
}
