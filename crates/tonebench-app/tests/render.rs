//! Draws offscreen. Passes without checking anything if there is no GPU.

use std::sync::LazyLock;

use eframe::wgpu;
use glam::{Vec2, Vec3};
use tonebench_app::{
    render::{Quality, Renderer},
    scene::{Cable, Controls, Face, Finish, Item, KnobStyle, Part, PartKind, Pose, Scene},
};

const SIZE: [u32; 2] = [512, 384];
/// Pixels per millimetre.
const ZOOM: f32 = 2.5;
const LINEAR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const SRGB: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
}

impl Gpu {
    fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()));
        let Ok(adapter) = adapter else {
            eprintln!("skipped: no graphics adapter");
            return None;
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).expect("a device");
        Some(Self { device, queue })
    }

    fn renderer(&self, format: wgpu::TextureFormat) -> Renderer {
        Renderer::new(&self.device, &self.queue, format)
    }

    fn draw(&self, renderer: &mut Renderer, format: wgpu::TextureFormat, scene: &Scene) -> Picture {
        let extent = wgpu::Extent3d {
            width: SIZE[0],
            height: SIZE[1],
            depth_or_array_layers: 1,
        };
        let target = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        renderer.prepare(&self.device, &self.queue, &mut encoder, scene, SIZE);
        let mut pass = encoder
            .begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations::default(),
                })],
                ..Default::default()
            })
            .forget_lifetime();
        renderer.paint(&mut pass);
        drop(pass);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(SIZE[0] * SIZE[1] * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SIZE[0] * 4),
                    rows_per_image: None,
                },
            },
            extent,
        );
        self.queue.submit([encoder.finish()]);
        buffer.map_async(wgpu::MapMode::Read, .., |_| {});
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("drawing finishes");
        Picture(
            buffer
                .get_mapped_range(..)
                .expect("the buffer is mapped")
                .to_vec(),
        )
    }
}

struct Picture(Vec<u8>);

impl Picture {
    /// Average colour around a board position, `0.0..=255.0`.
    fn at(&self, board: Vec2) -> Vec3 {
        let center = board * ZOOM + Vec2::new(SIZE[0] as f32, SIZE[1] as f32) / 2.0;
        let mut sum = Vec3::ZERO;
        for y in -2..=2 {
            for x in -2..=2 {
                let p = center.as_ivec2() + glam::IVec2::new(x, y);
                let i = (p.y as usize * SIZE[0] as usize + p.x as usize) * 4;
                sum += Vec3::from_array([0, 1, 2].map(|c| f32::from(self.0[i + c])));
            }
        }
        sum / 25.0
    }

    /// Largest difference between two pictures.
    fn difference(&self, other: &Self) -> u8 {
        let pairs = self.0.iter().zip(&other.0);
        pairs.map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0)
    }
}

const KNOB: Vec2 = Vec2::new(0.0, -30.0);
const LED: Vec2 = Vec2::new(0.0, 10.0);

static PEDAL: LazyLock<Face> = LazyLock::new(|| {
    let part = |center, kind| Part { center, kind };
    Face {
        size: Vec2::new(60.0, 110.0),
        height: 32.0,
        corner: 5.0,
        finish: Finish::PowderCoat(Vec3::new(0.02, 0.35, 0.08)),
        parts: vec![
            part(Vec2::new(-30.0, -20.0), PartKind::Jack { output: false }),
            part(Vec2::new(30.0, -20.0), PartKind::Jack { output: true }),
            part(
                KNOB,
                PartKind::Knob {
                    param: 0,
                    radius: 9.0,
                    style: KnobStyle::Fluted,
                },
            ),
            part(
                LED,
                PartKind::Led {
                    radius: 3.0,
                    color: Vec3::new(1.0, 0.03, 0.02),
                },
            ),
            part(
                Vec2::new(0.0, -8.0),
                PartKind::Label {
                    text: "TEST".into(),
                    cap_height: 5.0,
                    ink: Vec3::ONE,
                    bold: true,
                },
            ),
            part(Vec2::new(0.0, 38.0), PartKind::Footswitch { radius: 6.0 }),
        ],
    }
});

fn pedal(x: f32) -> Item {
    Item {
        face: &PEDAL,
        pose: Pose {
            center: Vec2::new(x, 0.0),
            opacity: 1.0,
            ..Pose::default()
        },
        controls: Controls {
            knobs: vec![0.5],
            pressed: 0.0,
            led: 0.0,
        },
        highlighted: None,
    }
}

fn scene() -> Scene {
    let mut scene = Scene {
        items: vec![pedal(-55.0), pedal(45.0)],
        cables: vec![Cable {
            points: vec![
                Vec3::new(-25.0, -20.0, 16.0),
                Vec3::new(-8.0, 5.0, 3.0),
                Vec3::new(15.0, -20.0, 16.0),
            ],
            radius: 2.6,
            color: Vec3::new(0.3, 0.02, 0.02),
        }],
        ..Scene::default()
    };
    scene.camera.pixels_per_mm = ZOOM;
    scene
}

#[test]
fn gear_appears_where_the_scene_puts_it() {
    let Some(gpu) = Gpu::new() else { return };
    let mut scene = scene();
    scene.items[1].controls.led = 1.0;
    let mut renderer = gpu.renderer(LINEAR);
    let picture = gpu.draw(&mut renderer, LINEAR, &scene);

    for item in &scene.items {
        let face = picture.at(item.pose.center + Vec2::new(-20.0, 20.0));
        assert!(face.y > 100.0 && face.y > 1.5 * face.x, "paint {face}");
        // The white line points up at half travel.
        let line = picture.at(item.pose.center + KNOB + Vec2::new(0.0, -5.5));
        let cap = picture.at(item.pose.center + KNOB + Vec2::new(4.0, 0.0));
        assert!(line.y > cap.y + 40.0, "pointer {line}, cap {cap}");
    }
    let [off, on] = [0, 1].map(|i| picture.at(scene.items[i].pose.center + LED));
    assert!(on.x > off.x + 80.0, "lamp off {off}, on {on}");
    // It also lights the enclosure around it.
    let spill = Vec2::new(6.0, 0.0);
    let [off, on] = [0, 1].map(|i| picture.at(scene.items[i].pose.center + LED + spill));
    assert!(on.x > off.x + 15.0, "spill off {off}, on {on}");
}

#[test]
fn both_kinds_of_target_show_the_same_colours() {
    let Some(gpu) = Gpu::new() else { return };
    let [a, b] = [LINEAR, SRGB].map(|format| {
        let mut renderer = gpu.renderer(format);
        gpu.draw(&mut renderer, format, &scene())
    });
    assert!(a.difference(&b) <= 1, "{}", a.difference(&b));
}

type Change = fn(&mut Scene);

#[test]
fn drawing_only_what_changed_looks_like_drawing_everything() {
    let Some(gpu) = Gpu::new() else { return };
    let mut renderer = gpu.renderer(LINEAR);
    let mut scene = scene();
    let mut last = gpu.draw(&mut renderer, LINEAR, &scene);
    let changes: [(&str, Change); 9] = [
        ("knob", |s| s.items[0].controls.knobs[0] = 0.9),
        ("switch and lamp", |s| {
            s.items[1].controls.led = 1.0;
            s.items[1].controls.pressed = 1.0;
        }),
        ("highlight", |s| s.items[0].highlighted = Some(2)),
        ("lift and lean", |s| {
            s.items[1].pose.lift = 30.0;
            s.items[1].pose.tilt = Vec2::new(0.15, -0.1);
        }),
        ("move", |s| s.items[1].pose.center += Vec2::new(-30.0, 12.0)),
        ("fade", |s| s.items[1].pose.opacity = 0.5),
        ("cable", |s| s.cables[0].points[1].y += 20.0),
        ("add", |s| s.items.insert(0, pedal(0.0))),
        ("remove", |s| {
            s.items.truncate(1);
            s.cables.clear();
        }),
    ];
    for (name, change) in changes {
        change(&mut scene);
        let partial = gpu.draw(&mut renderer, LINEAR, &scene);
        let whole = gpu.draw(&mut gpu.renderer(LINEAR), LINEAR, &scene);
        let difference = partial.difference(&whole);
        assert!(difference <= 1, "{name}: off by {difference}");
        assert!(partial.difference(&last) > 20, "{name} changed nothing");
        last = partial;
    }
}

#[test]
fn every_quality_and_an_empty_viewport_work() {
    let Some(gpu) = Gpu::new() else { return };
    let mut renderer = gpu.renderer(LINEAR);
    let best = gpu.draw(&mut renderer, LINEAR, &scene());
    for quality in [Quality::Low, Quality::Medium] {
        renderer.set_quality(quality);
        let picture = gpu.draw(&mut renderer, LINEAR, &scene());
        let spot = Vec2::new(-75.0, 20.0);
        let difference = (picture.at(spot) - best.at(spot)).length();
        assert!(difference < 12.0, "{quality:?} differs by {difference}");
    }
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    renderer.prepare(&gpu.device, &gpu.queue, &mut encoder, &scene(), [0, 100]);
}
