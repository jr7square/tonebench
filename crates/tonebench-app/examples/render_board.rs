//! Renders a showcase board to PNG, or measures how long frames take.
//!
//! ```text
//! cargo run --release --example render_board -- OUT.png [--size 1920x1200] [--zoom 4.2]
//!     [--at X,Y] [--quality low|medium|high] [--scene showcase|full|gear|split|EFFECT,EFFECT,...]
//! cargo run --release --example render_board -- --bench [--size 3440x1440]
//! cargo run --release --example render_board -- --pictures crates/tonebench-app/assets/gear
//! ```

use std::{
    path::{Path, PathBuf},
    sync::LazyLock,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use eframe::wgpu;
use glam::{Vec2, Vec3};
use tonebench_app::{
    gear::{self, captured_face, face, lane_color, merge_face},
    render::{Quality, Renderer},
    scene::{
        Cable, Camera, Controls, Face, Finish, Font, Item, KnobStyle, Light, Part, PartKind, Pose,
        Print, Scene,
    },
};
use tonebench_dsp::{Descriptor, Effect, ParamSpec, Taper, find_effect};
use tonebench_engine::{SPLIT, Side};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

fn main() -> Result<()> {
    let options = Options::parse()?;
    let gpu = pollster::block_on(Gpu::new())?;
    println!("{} ({:?})", gpu.info.name, gpu.info.backend);
    let start = Instant::now();
    let mut renderer = Renderer::new(&gpu.device, &gpu.queue, FORMAT);
    println!("set up in {:.0?}", start.elapsed());
    renderer.set_quality(options.quality);
    if let Some(folder) = options.pictures {
        return pictures(&gpu, &mut renderer, &folder);
    }
    let mut scene = match options.scene.as_str() {
        "showcase" => showcase(),
        "full" => full_board(),
        "gear" => gear(),
        "split" => split(),
        effects => close_up(effects, options.size)?,
    };
    if let Some(zoom) = options.zoom {
        scene.camera.pixels_per_mm = zoom;
    }
    if let Some(at) = options.at {
        scene.camera.center = at;
    }
    match options.output {
        Some(path) => {
            let pixels = gpu.render(&mut renderer, &scene, options.size)?;
            write_png(&path, options.size, &pixels)
        }
        None => {
            println!("{} items at {:?}", scene.items.len(), options.size);
            for (name, animate) in MOTIONS {
                println!("{name}");
                gpu.measure(&mut renderer, scene.clone(), options.size, *animate)?;
            }
            Ok(())
        }
    }
}

/// Changes a scene, given the time in seconds.
type Motion = fn(&mut Scene, f32);

/// What changes between measured frames.
const MOTIONS: &[(&str, Motion)] = &[
    ("zooming (everything is redrawn)", |scene, time| {
        scene.camera.pixels_per_mm = 4.4 + 0.001 * time.sin();
    }),
    ("scrolling", |scene, time| {
        scene.camera.center.y = 150.0 * (4.0 * time).sin();
    }),
    ("dragging one pedal", |scene, time| {
        let pose = &mut scene.items[2].pose;
        pose.center.x = 40.0 * time.sin();
        pose.lift = 30.0;
        pose.tilt = Vec2::new(0.1 * time.sin(), 0.05);
    }),
    ("turning a knob", |scene, time| {
        scene.items[4].controls.knobs[0] = 0.5 + 0.5 * time.sin();
    }),
];

struct Options {
    output: Option<PathBuf>,
    size: [u32; 2],
    zoom: Option<f32>,
    at: Option<Vec2>,
    quality: Quality,
    scene: String,
    pictures: Option<PathBuf>,
}

impl Options {
    fn parse() -> Result<Self> {
        let mut options = Self {
            output: None,
            size: [1920, 1200],
            zoom: None,
            at: None,
            quality: Quality::High,
            scene: "showcase".into(),
            pictures: None,
        };
        let mut bench = false;
        let mut arguments = std::env::args().skip(1);
        while let Some(argument) = arguments.next() {
            let mut value = || arguments.next().context("missing value");
            match argument.as_str() {
                "--bench" => {
                    bench = true;
                    options.scene = "full".into();
                    options.size = [3440, 1440];
                }
                "--size" => {
                    let [x, y] = pair(&value()?, 'x')?;
                    options.size = [x as u32, y as u32];
                }
                "--zoom" => options.zoom = Some(value()?.parse()?),
                "--at" => options.at = Some(pair(&value()?, ',')?.into()),
                "--pictures" => options.pictures = Some(value()?.into()),
                "--scene" => options.scene = value()?,
                "--quality" => {
                    options.quality = match value()?.as_str() {
                        "low" => Quality::Low,
                        "medium" => Quality::Medium,
                        "high" => Quality::High,
                        other => bail!("unknown quality {other}"),
                    }
                }
                path if !path.starts_with('-') => options.output = Some(path.into()),
                other => bail!("unknown option {other}"),
            }
        }
        if options.pictures.is_none() && bench == options.output.is_some() {
            bail!("give either an output file or --bench");
        }
        Ok(options)
    }
}

fn pair(text: &str, separator: char) -> Result<[f32; 2]> {
    let (x, y) = text.split_once(separator).context("expected two numbers")?;
    Ok([x.parse()?, y.parse()?])
}

fn write_png(path: &Path, size: [u32; 2], pixels: &[u8]) -> Result<()> {
    let file = std::io::BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, size[0], size[1]);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(pixels)?;
    println!("{}", path.display());
    Ok(())
}

struct Gpu {
    info: wgpu::AdapterInfo,
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl Gpu {
    async fn new() -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await?;
        let timing =
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                required_features: adapter.features() & timing,
                ..Default::default()
            })
            .await?;
        Ok(Self {
            info: adapter.get_info(),
            device,
            queue,
        })
    }

    fn target(&self, size: [u32; 2]) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }

    fn paint(
        &self,
        renderer: &Renderer,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
    ) {
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations::default(),
                })],
                ..Default::default()
            })
            .forget_lifetime();
        renderer.paint(&mut pass);
    }

    fn read(&self, buffer: &wgpu::Buffer) -> Result<Vec<u8>> {
        buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        let bytes = buffer.get_mapped_range(..)?.to_vec();
        buffer.unmap();
        Ok(bytes)
    }

    fn readable(&self, size: u64) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        })
    }

    fn render(&self, renderer: &mut Renderer, scene: &Scene, size: [u32; 2]) -> Result<Vec<u8>> {
        let target = self.target(size);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        renderer.prepare(&self.device, &self.queue, &mut encoder, scene, size);
        self.paint(
            renderer,
            &mut encoder,
            &target.create_view(&Default::default()),
        );
        let row = (size[0] * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.readable(u64::from(row) * u64::from(size[1]));
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            target.size(),
        );
        self.queue.submit([encoder.finish()]);
        let bytes = self.read(&buffer)?;
        Ok(bytes
            .chunks(row as usize)
            .flat_map(|line| &line[..size[0] as usize * 4])
            .copied()
            .collect())
    }

    /// Animates the scene for a few seconds and prints frame costs.
    fn measure(
        &self,
        renderer: &mut Renderer,
        mut scene: Scene,
        size: [u32; 2],
        animate: Motion,
    ) -> Result<()> {
        if !self
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
        {
            bail!("this adapter cannot time commands");
        }
        let queries = self.device.create_query_set(&wgpu::QuerySetDescriptor {
            label: None,
            ty: wgpu::QueryType::Timestamp,
            count: 3,
        });
        let resolved = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 24,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readable = self.readable(24);
        let view = self.target(size).create_view(&Default::default());
        let tick = f64::from(self.queue.get_timestamp_period()) / 1e6;
        let (mut cpu, mut offscreen, mut present) = (Vec::new(), Vec::new(), Vec::new());
        let mut frame = 0_u32;
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(1600) {
            // As if each frame took as long as on a fast display.
            animate(&mut scene, frame as f32 / 120.0);
            frame += 1;
            let mut encoder = self.device.create_command_encoder(&Default::default());
            encoder.write_timestamp(&queries, 0);
            let before = Instant::now();
            renderer.prepare(&self.device, &self.queue, &mut encoder, &scene, size);
            let took = before.elapsed();
            encoder.write_timestamp(&queries, 1);
            self.paint(renderer, &mut encoder, &view);
            encoder.write_timestamp(&queries, 2);
            encoder.resolve_query_set(&queries, 0..3, &resolved, 0);
            encoder.copy_buffer_to_buffer(&resolved, 0, &readable, 0, 24);
            self.queue.submit([encoder.finish()]);
            let bytes = self.read(&readable)?;
            let stamp = |i: usize| {
                bytes[i * 8..][..8]
                    .iter()
                    .rev()
                    .fold(0_u64, |sum, byte| sum << 8 | u64::from(*byte))
            };
            // Let caches and clock speeds settle first.
            if start.elapsed() > Duration::from_millis(600) {
                cpu.push(took.as_secs_f64() * 1e3);
                offscreen.push((stamp(1) - stamp(0)) as f64 * tick);
                present.push((stamp(2) - stamp(1)) as f64 * tick);
            }
        }
        for (name, mut times) in [
            ("CPU prepare", cpu),
            ("GPU offscreen", offscreen),
            ("GPU present", present),
        ] {
            times.sort_by(f64::total_cmp);
            let at = |q: f64| times[(times.len() as f64 * q) as usize];
            println!(
                "  {name:14} median {:.3} ms, 99% {:.3} ms",
                at(0.5),
                at(0.99)
            );
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------- scenes

const RED: Vec3 = Vec3::new(1.0, 0.03, 0.015);
const GREEN: Vec3 = Vec3::new(0.08, 1.0, 0.12);
const BLUE: Vec3 = Vec3::new(0.05, 0.22, 1.0);
const AMBER: Vec3 = Vec3::new(1.0, 0.36, 0.02);
const WHITE: Vec3 = Vec3::new(0.86, 0.85, 0.80);
const BLACK: Vec3 = Vec3::new(0.012, 0.012, 0.014);

fn part(x: f32, y: f32, kind: PartKind) -> Part {
    Part {
        center: Vec2::new(x, y),
        kind,
    }
}

fn label(x: f32, y: f32, text: &str, cap_height: f32, ink: Vec3, bold: bool) -> Part {
    let text = text.to_owned();
    part(
        x,
        y,
        PartKind::Label {
            text,
            cap_height,
            ink,
            font: if bold { Font::Bold } else { Font::Plain },
            print: Print::Ink,
        },
    )
}

fn plate(x: f32, y: f32, size: [f32; 2], corner: f32, height: f32, finish: Finish) -> Part {
    let size = size.into();
    part(
        x,
        y,
        PartKind::Plate {
            size,
            corner,
            height,
            finish,
        },
    )
}

struct Look {
    name: &'static str,
    size: [f32; 2],
    finish: Finish,
    ink: Vec3,
    led: Vec3,
    style: KnobStyle,
    radius: f32,
    knobs: &'static [&'static str],
    plate: Option<Finish>,
}

fn pedal(look: &Look) -> Face {
    let size = Vec2::from(look.size);
    let (half, ink) = (size / 2.0, look.ink);
    let mut parts = vec![
        part(-half.x, -half.y + 36.0, PartKind::Jack { output: false }),
        part(half.x, -half.y + 36.0, PartKind::Jack { output: true }),
    ];
    for (i, (x, y)) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
        .into_iter()
        .enumerate()
    {
        parts.push(part(
            x * (half.x - 5.0),
            y * (half.y - 5.0),
            PartKind::Screw {
                radius: 2.1,
                angle: 0.4 + i as f32 * 1.3,
            },
        ));
    }
    if let Some(finish) = look.plate {
        parts.push(plate(
            0.0,
            -half.y + 31.0,
            [size.x - 7.0, 44.0],
            2.5,
            1.0,
            finish,
        ));
    }
    let columns = look.knobs.len().min(3);
    for (i, name) in look.knobs.iter().enumerate() {
        let pitch = (size.x - 8.0) / columns as f32;
        let x = ((i % columns) as f32 - (columns - 1) as f32 / 2.0) * pitch;
        let y = -half.y + 23.0 + (i / columns) as f32 * 24.0;
        parts.push(part(
            x,
            y,
            PartKind::Knob {
                param: i,
                radius: look.radius,
                style: look.style,
            },
        ));
        parts.push(label(x, y + look.radius + 4.6, name, 1.9, ink, false));
    }
    parts.push(label(0.0, half.y - 45.0, look.name, 5.2, ink, true));
    parts.push(part(
        0.0,
        half.y - 33.0,
        PartKind::Led {
            radius: 2.5,
            color: look.led,
        },
    ));
    parts.push(part(
        0.0,
        half.y - 17.0,
        PartKind::Footswitch { radius: 6.0 },
    ));
    Face {
        size,
        height: 32.0,
        corner: 5.0,
        finish: look.finish,
        art: None,
        parts,
    }
}

static PEDALS: LazyLock<Vec<Face>> = LazyLock::new(|| {
    [
        Look {
            name: "EMBER",
            size: [66.0, 116.0],
            finish: Finish::PowderCoat(Vec3::new(0.56, 0.085, 0.018)),
            ink: WHITE,
            led: RED,
            style: KnobStyle::Fluted,
            radius: 7.5,
            knobs: &["DRIVE", "LEVEL"],
            plate: None,
        },
        Look {
            name: "TIDE",
            size: [72.0, 120.0],
            finish: Finish::MetalFlake(Vec3::new(0.02, 0.16, 0.42)),
            ink: WHITE,
            led: BLUE,
            style: KnobStyle::Metal,
            radius: 7.0,
            knobs: &["RATE", "DEPTH", "MIX"],
            plate: None,
        },
        Look {
            name: "PLATEAU",
            size: [94.0, 120.0],
            finish: Finish::BrushedMetal(Vec3::new(0.78, 0.77, 0.75)),
            ink: BLACK,
            led: AMBER,
            style: KnobStyle::Bakelite,
            radius: 9.5,
            knobs: &["LOW", "MID", "HIGH"],
            plate: None,
        },
        Look {
            name: "MEADOW",
            size: [66.0, 116.0],
            finish: Finish::PowderCoat(Vec3::new(0.16, 0.36, 0.22)),
            ink: Vec3::new(0.9, 0.84, 0.66),
            led: GREEN,
            style: KnobStyle::Cream,
            radius: 6.5,
            knobs: &["TONE", "GAIN"],
            plate: None,
        },
        Look {
            name: "NOCTURNE",
            size: [100.0, 124.0],
            finish: Finish::PowderCoat(Vec3::new(0.016, 0.017, 0.021)),
            ink: WHITE,
            led: GREEN,
            style: KnobStyle::Fluted,
            radius: 7.0,
            knobs: &["TIME", "REPEATS", "BLEND", "TONE", "WOW", "SPREAD"],
            plate: None,
        },
        Look {
            name: "GARNET",
            size: [72.0, 120.0],
            finish: Finish::MetalFlake(Vec3::new(0.36, 0.012, 0.028)),
            ink: Vec3::new(0.95, 0.78, 0.45),
            led: RED,
            style: KnobStyle::Cream,
            radius: 6.5,
            knobs: &["BIAS", "FUZZ"],
            plate: Some(Finish::BrushedMetal(Vec3::new(0.80, 0.56, 0.27))),
        },
    ]
    .iter()
    .map(pedal)
    .collect()
});

static AMP: LazyLock<Face> = LazyLock::new(|| {
    let size = Vec2::new(262.0, 124.0);
    let gold = Finish::BrushedMetal(Vec3::new(0.82, 0.60, 0.30));
    let mut parts = vec![
        part(-size.x / 2.0, 0.0, PartKind::Jack { output: false }),
        part(size.x / 2.0, 0.0, PartKind::Jack { output: true }),
        plate(
            0.0,
            -22.0,
            [240.0, 60.0],
            3.0,
            -6.0,
            Finish::GrilleCloth(Vec3::new(0.30, 0.22, 0.13)),
        ),
        plate(0.0, 35.0, [240.0, 38.0], 2.0, 1.2, gold),
        plate(
            0.0,
            -22.0,
            [62.0, 15.0],
            2.0,
            1.5,
            Finish::PowderCoat(BLACK),
        ),
        label(0.0, -22.0, "HALCYON", 5.0, Vec3::new(0.95, 0.75, 0.4), true),
    ];
    for (i, name) in ["GAIN", "BASS", "MIDDLE", "TREBLE", "PRESENCE", "MASTER"]
        .iter()
        .enumerate()
    {
        let x = -80.0 + i as f32 * 30.0;
        parts.push(part(
            x,
            32.0,
            PartKind::Knob {
                param: i,
                radius: 9.0,
                style: KnobStyle::Bakelite,
            },
        ));
        parts.push(label(x, 47.0, name, 1.9, BLACK, true));
    }
    parts.push(part(
        100.0,
        32.0,
        PartKind::Led {
            radius: 4.0,
            color: AMBER,
        },
    ));
    Face {
        size,
        height: 60.0,
        corner: 9.0,
        finish: Finish::Tolex(Vec3::new(0.03, 0.028, 0.027)),
        art: None,
        parts,
    }
});

fn item(face: &'static Face, x: f32, y: f32, led: f32) -> Item {
    Item {
        face,
        pose: Pose {
            center: Vec2::new(x, y),
            opacity: 1.0,
            ..Pose::default()
        },
        controls: Controls {
            knobs: vec![0.62, 0.35, 0.8, 0.5, 0.2, 0.7],
            pressed: 0.0,
            led,
            tapped: 0.0,
        },
        highlighted: None,
        spread: [[0.0; 2]; 2],
    }
}

/// A cable hanging between the output of one item and the input of the next.
fn patch(from: &Item, to: &Item, color: Vec3) -> Cable {
    cable(jack(from, true, 0), jack(to, false, 0), color)
}

/// Position of an input or output of an item, counted from the top.
fn jack(item: &Item, wanted: bool, index: usize) -> Vec3 {
    item.face
        .parts
        .iter()
        .filter(|p| matches!(p.kind, PartKind::Jack { output } if output == wanted))
        .nth(index)
        .map_or(Vec3::ZERO, |p| {
            (item.pose.center + p.center).extend(item.pose.lift + item.face.height / 2.0)
        })
}

fn cable(a: Vec3, b: Vec3, color: Vec3) -> Cable {
    let slack = 26.0;
    let points = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            let arch = 4.0 * t * (1.0 - t);
            let across = a.lerp(b, t) + Vec3::X * slack * (t * std::f32::consts::TAU).sin() * 0.55;
            let z = across.z * (1.0 - arch.powf(0.6)) + 3.0 * arch;
            Vec3::new(across.x, across.y + slack * arch, z)
        })
        .collect();
    Cable {
        points,
        radius: 2.7,
        color,
    }
}

fn showcase() -> Scene {
    let f = &*PEDALS;
    let mut items = vec![
        item(&AMP, 0.0, -98.0, 1.0),
        item(&f[0], -186.0, 58.0, 1.0),
        item(&f[2], 6.0, 58.0, 0.0),
        item(&f[3], 112.0, 58.0, 1.0),
        item(&f[5], 206.0, 58.0, 1.0),
        item(&f[4], 206.0, -88.0, 1.0),
        item(&f[1], -88.0, 50.0, 1.0),
    ];
    items[1].highlighted = f[0]
        .parts
        .iter()
        .position(|p| matches!(p.kind, PartKind::Knob { .. }));
    items[3].controls.pressed = 1.0;
    items[4].pose.opacity = 0.55;
    items[6].pose.lift = 34.0;
    items[6].pose.tilt = Vec2::new(-0.16, 0.08);
    let cables = vec![
        patch(&items[1], &items[6], Vec3::new(0.02, 0.02, 0.022)),
        patch(&items[6], &items[2], Vec3::new(0.45, 0.03, 0.02)),
        patch(&items[2], &items[3], Vec3::new(0.02, 0.02, 0.022)),
        Cable {
            points: vec![
                Vec3::new(-225.0, 38.0, 16.0),
                Vec3::new(-250.0, 30.0, 6.0),
                Vec3::new(-262.0, -20.0, 3.0),
                Vec3::new(-215.0, -70.0, 3.0),
                Vec3::new(-228.0, -150.0, 3.0),
                Vec3::new(-300.0, -200.0, 3.0),
            ],
            radius: 2.9,
            color: Vec3::new(0.40, 0.24, 0.05),
        },
    ];
    Scene {
        camera: Camera {
            center: Vec2::new(0.0, -14.0),
            pixels_per_mm: 3.7,
        },
        light: Light::default(),
        items,
        cables,
    }
}

/// Twelve pedals in two rows, for measuring.
fn full_board() -> Scene {
    let f = &*PEDALS;
    let items: Vec<Item> = (0..12)
        .map(|i| {
            let (column, row) = ((i % 6) as f32, (i / 6) as f32);
            item(&f[i % 6], (column - 2.5) * 118.0, (row - 0.5) * 150.0, 1.0)
        })
        .collect();
    let cables = items
        .windows(2)
        .enumerate()
        .filter(|(i, _)| *i != 5)
        .map(|(_, pair)| patch(&pair[0], &pair[1], Vec3::new(0.02, 0.02, 0.022)))
        .collect();
    Scene {
        camera: Camera {
            center: Vec2::ZERO,
            pixels_per_mm: 4.4,
        },
        light: Light::default(),
        items,
        cables,
    }
}

/// Every effect's real design, including effects that do not exist yet.
fn gear() -> Scene {
    const RACK: &[&[(&str, &str, &[&str])]] = &[
        &[
            ("gain", "Gain", &["Gain"]),
            (
                "gate",
                "Noise Gate",
                &["Threshold", "Range", "Attack", "Hold", "Release"],
            ),
            (
                "compressor",
                "Compressor",
                &["Threshold", "Ratio", "Attack", "Release", "Makeup", "Mix"],
            ),
            ("overdrive", "Overdrive", &["Drive", "Tone", "Level"]),
            ("distortion", "Distortion", &["Drive", "Tone", "Level"]),
            ("fuzz", "Fuzz", &["Fuzz", "Level"]),
        ],
        &[
            ("eq", "Parametric EQ", &[]),
            ("chorus", "Chorus", &["Rate", "Depth", "Mix"]),
            ("phaser", "Phaser", &["Rate", "Depth", "Feedback", "Mix"]),
            (
                "flanger",
                "Flanger",
                &["Rate", "Depth", "Delay", "Feedback", "Mix"],
            ),
            ("tremolo", "Tremolo", &["Rate", "Depth", "Shape"]),
        ],
        &[
            ("wah", "Wah", &["Position", "Range", "Q", "Mix"]),
            (
                "delay",
                "Delay",
                &["Time", "Feedback", "Mix", "Low Cut", "High Cut", "Mod"],
            ),
            (
                "reverb",
                "Reverb",
                &["Decay", "Mix", "Size", "Damping", "Pre Delay"],
            ),
            ("octaver", "Octaver", &["Octave", "Dry"]),
            (
                "ring",
                "Ring Mod",
                &[
                    "Frequency",
                    "Depth",
                    "Tone",
                    "Mix",
                    "Level",
                    "Drift",
                    "Shape",
                    "Noise",
                ],
            ),
        ],
        &[
            (
                "nam",
                "Neural Amp",
                &["Input", "Bass", "Middle", "Treble", "Output"],
            ),
            ("cab", "Cabinet", &["Low Cut", "High Cut", "Level"]),
        ],
    ];
    let mut items: Vec<Item> = Vec::new();
    let mut cables = Vec::new();
    let mut top = 0.0;
    for row in RACK {
        let first = items.len();
        let (mut x, mut tallest) = (0.0, 0.0_f32);
        for (id, name, params) in *row {
            let effect = find_effect(id).unwrap_or_else(|| imagined(id, name, params));
            let face = face(effect);
            let mut item = item(face, x + face.size.x / 2.0, top + face.size.y / 2.0, 1.0);
            item.controls.knobs = vec![0.2, 0.35, 0.5, 0.65, 0.8, 0.3, 0.45, 0.6, 0.75];
            items.push(item);
            x += face.size.x + 26.0;
            tallest = tallest.max(face.size.y);
        }
        for pair in items[first..].windows(2) {
            cables.push(patch(&pair[0], &pair[1], Vec3::new(0.02, 0.02, 0.022)));
        }
        top += tallest + 30.0;
    }
    Scene {
        camera: Camera {
            center: Vec2::new(290.0, 345.0),
            pixels_per_mm: 2.8,
        },
        light: Light::default(),
        items,
        cables,
    }
}

/// Writes the small pictures of all gear that the app shows in its lists.
fn pictures(gpu: &Gpu, renderer: &mut Renderer, folder: &Path) -> Result<()> {
    const PIXELS_PER_MM: f32 = 1.6;
    /// Drawn larger and scaled down, for smooth edges.
    const FINER: usize = 4;
    let effects = tonebench_dsp::effects().chain(&tonebench_captures::EFFECTS);
    let effects = effects.chain([&SPLIT]);
    let gear = effects.map(|effect| (effect.id, effect, face(effect)));
    let captured = gear::Look::all().map(|look| {
        let effect = plays(look);
        (look.id(), effect, captured_face(effect, look))
    });
    for (id, effect, face) in gear.chain(captured) {
        let [width, height] = (face.size * PIXELS_PER_MM)
            .round()
            .to_array()
            .map(|v| v as usize);
        let mut scene = Scene::default();
        let mut only = item(face, 0.0, 0.0, 1.0);
        only.controls.knobs = vec![0.6; effect.params.len()];
        scene.items.push(only);
        scene.camera.pixels_per_mm = PIXELS_PER_MM * FINER as f32;
        // The space around it keeps it out of the darker corners.
        let size = [width, height].map(|v| 2 * v * FINER);
        let start = Instant::now();
        let drawn = gpu.render(renderer, &scene, size.map(|v| v as u32))?;
        println!("{id}: {:.0?} to paint and draw", start.elapsed());
        let mut small = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                for channel in 0..4 {
                    let sum: usize = (0..FINER * FINER)
                        .map(|k| {
                            let column = (width / 2 + x) * FINER + k % FINER;
                            let row = (height / 2 + y) * FINER + k / FINER;
                            usize::from(drawn[(row * size[0] + column) * 4 + channel])
                        })
                        .sum();
                    small.push((sum / (FINER * FINER)) as u8);
                }
            }
        }
        let path = folder.join(id).with_extension("png");
        write_png(&path, [width as u32, height as u32], &small)?;
    }
    Ok(())
}

/// The effect that plays captures of such gear.
fn plays(look: gear::Look) -> &'static Descriptor {
    let mut captures = tonebench_captures::EFFECTS.iter();
    captures
        .find(|effect| effect.id == look.effect_id())
        .expect("built in")
}

/// A few effects side by side, as large as fits. A dash in front of a name
/// switches it off.
fn close_up(ids: &str, size: [u32; 2]) -> Result<Scene> {
    const GAP: f32 = 22.0;
    let mut scene = Scene::default();
    let (mut x, mut tallest) = (0.0, 0.0_f32);
    for id in ids.split(',') {
        let (id, led) = id.strip_prefix('-').map_or((id, 1.0), |id| (id, 0.0));
        let captures = || tonebench_captures::EFFECTS.iter().find(|e| e.id == id);
        let effect = find_effect(id).or_else(captures);
        let look = gear::Look::all().find(|look| look.id() == id);
        let face = match look {
            Some(look) => captured_face(plays(look), look),
            None => face(effect.with_context(|| format!("no effect or scene {id}"))?),
        };
        let mut item = item(face, x + face.size.x / 2.0, 0.0, led);
        item.controls.knobs = vec![0.62, 0.35, 0.5, 0.65, 0.4, 0.3, 0.45, 0.6, 0.75];
        x += face.size.x + GAP;
        tallest = tallest.max(face.size.y);
        scene.items.push(item);
    }
    for pair in scene.items.windows(2) {
        let cable = patch(&pair[0], &pair[1], Vec3::new(0.02, 0.02, 0.022));
        scene.cables.push(cable);
    }
    scene.camera.center = Vec2::new((x - GAP) / 2.0, 4.0);
    let scale = (size[0] as f32 / (x + GAP)).min(size[1] as f32 / (tallest + 26.0));
    scene.camera.pixels_per_mm = scale;
    Ok(scene)
}

/// Two parallel lanes with a pedal each, and an amp with a switch.
fn split() -> Scene {
    let effect = |id| face(find_effect(id).expect("built in"));
    let capture = tonebench_captures::EFFECTS
        .iter()
        .find(|effect| effect.id == "nam");
    const LANE: f32 = 80.5;
    let mut items = vec![
        item(effect("overdrive"), -205.0, 20.0, 1.0),
        item(face(&SPLIT), -105.0, 0.0, 0.0),
        item(effect("chorus"), 0.0, 20.0 - LANE, 1.0),
        item(effect("delay"), 0.0, 20.0 + LANE, 1.0),
        item(merge_face(), 138.0, 0.0, 1.0),
        item(face(capture.expect("built in")), 350.0, 0.0, 1.0),
    ];
    // Switches rest at either end.
    items[4].controls.knobs = vec![0.75, 0.75, 0.3, 0.7, 1.0];
    items[5].controls.knobs = vec![0.5, 0.6, 0.0, 1.0];
    let lane = |from: &Item, output: usize, to: &Item, input: usize, color| {
        lead(jack(from, true, output), jack(to, false, input), color)
    };
    let black = Vec3::new(0.02, 0.02, 0.022);
    let [a, b] = [Side::A, Side::B].map(lane_color);
    let cables = vec![
        patch(&items[0], &items[1], black),
        lane(&items[1], 0, &items[2], 0, a),
        lane(&items[1], 1, &items[3], 0, b),
        lane(&items[2], 0, &items[4], 0, a),
        lane(&items[3], 0, &items[4], 1, b),
        patch(&items[4], &items[5], black),
    ];
    Scene {
        camera: Camera {
            center: Vec2::new(90.0, 0.0),
            pixels_per_mm: 3.2,
        },
        light: Light::default(),
        items,
        cables,
    }
}

/// A lead between two heights, leaving and arriving level.
fn lead(a: Vec3, b: Vec3, color: Vec3) -> Cable {
    let pull = Vec3::X * 30.0;
    let points = (0..=12)
        .map(|i| {
            let t = i as f32 / 12.0;
            let (c, d) = (a.lerp(a + pull, t), (b - pull).lerp(b, t));
            let middle = (a + pull).lerp(b - pull, t);
            let across = c.lerp(middle, t).lerp(middle.lerp(d, t), t);
            across.truncate().extend(16.0 - 48.0 * t * (1.0 - t))
        })
        .collect();
    Cable {
        points,
        radius: 2.7,
        color,
    }
}

struct Silent;

impl Effect for Silent {
    fn set_param(&mut self, _index: usize, _value: f32) {}
    fn reset(&mut self) {}
    fn process(&mut self, _left: &mut [f32], _right: &mut [f32]) {}
}

fn imagined(
    id: &'static str,
    name: &'static str,
    params: &'static [&'static str],
) -> &'static Descriptor {
    let params: Vec<ParamSpec> = params
        .iter()
        .map(|name| ParamSpec {
            id: name,
            name,
            unit: "",
            min: 0.0,
            max: 1.0,
            default: 0.5,
            taper: Taper::Linear,
        })
        .collect();
    Box::leak(Box::new(Descriptor {
        id,
        name,
        kind: tonebench_dsp::Kind::Utility,
        about: "",
        inspired_by: None,
        params: params.leak(),
        create: |_| Box::new(Silent),
    }))
}
