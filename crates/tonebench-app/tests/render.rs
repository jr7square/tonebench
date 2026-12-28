//! Draws offscreen. Passes without checking anything if there is no GPU, unless
//! `TONEBENCH_REQUIRE_GPU` is set.

use std::sync::{
    LazyLock,
    atomic::{AtomicUsize, Ordering},
};

use eframe::wgpu;
use glam::{Vec2, Vec3};
use tonebench_app::{
    gear,
    render::{Quality, Renderer},
    scene::{
        Cable, Controls, Face, Finish, Font, Item, KnobStyle, Part, PartKind, Pose, Print, Scene,
    },
};

const SIZE: [u32; 2] = [512, 384];
/// Pixels per millimetre.
const ZOOM: f32 = 2.5;
const LINEAR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const SRGB: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Whether the processor does the drawing, for want of a graphics card.
    is_software: bool,
}

impl Gpu {
    fn new() -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()));
        let Ok(adapter) = adapter else {
            let required = std::env::var_os("TONEBENCH_REQUIRE_GPU").is_some();
            assert!(!required, "no graphics adapter");
            eprintln!("skipped: no graphics adapter");
            return None;
        };
        let (device, queue) =
            pollster::block_on(adapter.request_device(&Default::default())).expect("a device");
        Some(Self {
            device,
            queue,
            is_software: adapter.get_info().device_type == wgpu::DeviceType::Cpu,
        })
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

    /// How many pixels differ by more than rounding.
    fn pixels_different(&self, other: &Self) -> usize {
        let pairs = self.0.chunks(4).zip(other.0.chunks(4));
        let differ = |(a, b): &(&[u8], &[u8])| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 1);
        pairs.filter(differ).count()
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
        art: None,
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
                    font: Font::Bold,
                    print: Print::Ink,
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
            tapped: 0.0,
        },
        highlighted: None,
        spread: [[0.0; 2]; 2],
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
    // At `ZOOM` the weave of the table is exactly six pixels wide. Its edges then
    // run through the middle of pixels, and rounding decides on which side they are.
    scene.camera.pixels_per_mm = 2.47;
    let mut last = gpu.draw(&mut renderer, LINEAR, &scene);
    let changes: [(&str, Change); 12] = [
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
        ("scroll", |s| s.camera.center += Vec2::new(3.3, -7.7)),
        ("scroll far", |s| s.camera.center.y += 100.0),
        ("scroll while moving", |s| {
            s.camera.center.y -= 92.4;
            s.items[1].pose.center.x += 9.0;
        }),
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
        if name.starts_with("scroll") {
            // A moved picture was rounded for its old place, which can tip a
            // pixel on a sharp edge the other way. How many depends on the renderer.
            let pixels = partial.pixels_different(&whole);
            assert!(pixels <= 40, "{name}: {pixels} pixels differ");
        } else {
            let difference = partial.difference(&whole);
            assert!(difference <= 1, "{name}: off by {difference}");
        }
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

/// Relative luminance in WCAG 2, plus its constant for stray light.
fn luminance(color: Vec3) -> f32 {
    let linear = (color / 255.0).to_array().map(|c| {
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    Vec3::from_array(linear).dot(Vec3::new(0.2126, 0.7152, 0.0722)) + 0.05
}

/// Contrast between the ink of a label and what surrounds it. `bare` is the
/// same picture without lettering.
/// The label is in the middle and at most `reach` letters are looked at.
fn drawn_contrast(picture: &Picture, bare: &Picture, reach: usize, cap_height: f32) -> f32 {
    let reach = Vec2::new(0.45 * reach as f32, 0.6) * cap_height * ZOOM;
    let middle = Vec2::new(SIZE[0] as f32, SIZE[1] as f32) / 2.0;
    let (low, high) = ((middle - reach).as_ivec2(), (middle + reach).as_ivec2());
    let pixel = |of: &Picture, x: i32, y: i32| {
        let i = (y as usize * SIZE[0] as usize + x as usize) * 4;
        luminance(Vec3::from_array([0, 1, 2].map(|c| f32::from(of.0[i + c]))))
    };
    let mut pairs = Vec::new();
    for y in low.y..=high.y {
        for x in low.x..=high.x {
            pairs.push((pixel(picture, x, y), pixel(bare, x, y)));
        }
    }
    // Pixels completely covered by ink changed the most.
    pairs.sort_by(|a, b| {
        let change = |p: &(f32, f32)| (p.0 / p.1).ln().abs();
        change(b).total_cmp(&change(a))
    });
    let covered = (pairs.len() / 25).max(4);
    let ink = pairs[..covered].iter().map(|p| p.0).sum::<f32>() / covered as f32;
    let around = pairs.iter().map(|p| p.1).sum::<f32>() / pairs.len() as f32;
    ink.max(around) / ink.min(around)
}

#[test]
fn lettering_is_readable_as_drawn() {
    let split = [gear::face(&tonebench_engine::SPLIT), gear::merge_face()];
    let effects = tonebench_dsp::effects().chain(&tonebench_captures::EFFECTS);
    let nam = &tonebench_captures::EFFECTS[0];
    let captured = gear::Look::all().map(|look| gear::captured_face(nam, look));
    let faces = split.into_iter().chain(effects.map(gear::face));
    let mut faces: Vec<&'static Face> = faces.chain(captured).collect();
    let Some(gpu) = Gpu::new() else { return };
    // Without a graphics card, preparing the art of a face can take minutes, and
    // several at once starve the other tests. Colours are the same everywhere, so a
    // few faces show that drawing works, and machines with a card check them all.
    let threads = if gpu.is_software { 1 } else { 4 };
    if gpu.is_software {
        faces = faces.into_iter().step_by(20).collect();
        eprintln!("no graphics card: checking {} faces only", faces.len());
    }
    let next = AtomicUsize::new(0);
    let check = || {
        let mut unreadable = Vec::new();
        let Some(gpu) = Gpu::new() else {
            return unreadable;
        };
        let mut renderer = gpu.renderer(LINEAR);
        while let Some(face) = faces.get(next.fetch_add(1, Ordering::Relaxed)) {
            for quality in [Quality::Medium, Quality::High] {
                renderer.set_quality(quality);
                unreadable.extend(unreadable_labels(&gpu, &mut renderer, face));
            }
        }
        unreadable
    };
    let unreadable: Vec<String> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..threads).map(|_| scope.spawn(check)).collect();
        let results = threads.into_iter().map(|thread| thread.join().unwrap());
        results.flatten().collect()
    });
    assert!(unreadable.is_empty(), "{unreadable:#?}");
}

fn unreadable_labels(gpu: &Gpu, renderer: &mut Renderer, face: &'static Face) -> Vec<String> {
    let is_label = |part: &Part| matches!(part.kind, PartKind::Label { .. });
    let mut bare = face.clone();
    bare.parts.retain(|part| !is_label(part));
    let bare: &'static Face = Box::leak(Box::new(bare));
    // Every label in the middle of a picture. Going from one to the next only draws
    // what comes into view, so one face is finished before the other.
    let [pictures, empty] = [face, bare].map(|shown| {
        let mut item = pedal(0.0);
        item.face = shown;
        item.controls.knobs = vec![0.5; 16];
        let mut scene = Scene {
            items: vec![item],
            ..Scene::default()
        };
        scene.camera.pixels_per_mm = ZOOM;
        let labels = face.parts.iter().filter(|part| is_label(part));
        let draw = |label: &Part| {
            scene.camera.center = label.center;
            gpu.draw(renderer, LINEAR, &scene)
        };
        labels.map(draw).collect::<Vec<_>>()
    });
    let mut unreadable = Vec::new();
    let labels = face.parts.iter().filter_map(|part| match &part.kind {
        PartKind::Label {
            text, cap_height, ..
        } => Some((text, *cap_height)),
        _ => None,
    });
    for ((text, cap_height), (picture, empty)) in labels.zip(pictures.iter().zip(&empty)) {
        let contrast = drawn_contrast(picture, empty, text.len().min(4), cap_height);
        if contrast < 4.5 {
            let art = face.art.as_ref().map(|art| art.name);
            unreadable.push(format!("{text} on {art:?}, {:?}: {contrast}", face.finish));
        }
    }
    unreadable
}

#[test]
fn a_zoomed_board_is_finished_once_it_rests() {
    let Some(gpu) = Gpu::new() else { return };
    let mut renderer = gpu.renderer(LINEAR);
    let mut scene = scene();
    gpu.draw(&mut renderer, LINEAR, &scene);
    assert!(!renderer.is_draft());
    scene.camera.pixels_per_mm *= 0.93;
    scene.camera.center.x += 0.37;
    gpu.draw(&mut renderer, LINEAR, &scene);
    assert!(renderer.is_draft());
    let rested = gpu.draw(&mut renderer, LINEAR, &scene);
    assert!(!renderer.is_draft());
    let fresh = gpu.draw(&mut gpu.renderer(LINEAR), LINEAR, &scene);
    assert!(rested.difference(&fresh) <= 1);
}

#[test]
fn a_lever_points_where_its_parameter_is() {
    let Some(gpu) = Gpu::new() else { return };
    let mut renderer = gpu.renderer(LINEAR);
    let face = gear::merge_face();
    let (center, param, radius) = face
        .parts
        .iter()
        .find_map(|part| match part.kind {
            PartKind::Toggle { param, radius } => Some((part.center, param, radius)),
            _ => None,
        })
        .expect("a switch");
    let mut item = pedal(0.0);
    item.face = face;
    let mut scene = Scene {
        items: vec![item],
        ..Scene::default()
    };
    scene.camera.pixels_per_mm = ZOOM;
    scene.camera.center = center;
    let [off, on] = [0.0, 1.0].map(|travel| {
        scene.items[0].controls.knobs = vec![0.5; 5];
        scene.items[0].controls.knobs[param] = travel;
        let picture = gpu.draw(&mut renderer, LINEAR, &scene);
        // The sleeve is ivory, the metal around the switch dark.
        [-0.75, 0.6].map(|y| picture.at(Vec2::new(0.0, y * radius)).y)
    });
    assert!(on[0] > off[0] + 60.0, "above: off {off:?}, on {on:?}");
    assert!(off[1] > on[1] + 20.0, "below: off {off:?}, on {on:?}");
}

/// Waits for all artwork, and returns the first and the last picture.
fn drawn_in_background(gpu: &Gpu, renderer: &mut Renderer, scene: &Scene) -> [Picture; 2] {
    let first = gpu.draw(renderer, LINEAR, scene);
    let mut last = gpu.draw(renderer, LINEAR, scene);
    let start = std::time::Instant::now();
    while renderer.is_painting() {
        // Without a graphics card this takes minutes, more so next to other tests.
        assert!(start.elapsed().as_secs() < 1200, "never finished");
        std::thread::sleep(std::time::Duration::from_millis(5));
        last = gpu.draw(renderer, LINEAR, scene);
    }
    [first, last]
}

#[test]
fn art_painted_in_the_background_is_never_missing_and_looks_the_same() {
    let Some(gpu) = Gpu::new() else { return };
    let mut item = pedal(0.0);
    item.face = gear::face(tonebench_dsp::find_effect("overdrive").expect("built in"));
    let face = item.face;
    let mut scene = Scene {
        items: vec![item],
        ..Scene::default()
    };
    scene.camera.pixels_per_mm = 2.5;
    let mut renderer = gpu.renderer(LINEAR);
    let direct = gpu.draw(&mut renderer, LINEAR, &scene);
    assert!(!renderer.is_painting());

    // The very first picture has the stand-in, here plain green, on the pedal.
    let green: tonebench_app::render::StandIn = ("", |_| Some(([1, 1], vec![0, 255, 0, 255])));
    // Only once, since it takes minutes without a graphics card.
    let mut renderer = gpu.renderer(LINEAR);
    renderer.paint_in_background(&gpu.device, [(face, green)]);
    let [first, last] = drawn_in_background(&gpu, &mut renderer, &scene);
    assert!(last.difference(&direct) <= 1);
    let greens = |picture: &Picture| {
        let pixels = picture.0.chunks(4);
        pixels
            .filter(|p| p[1] > 30 && p[1] / 2 > p[0].max(p[2]))
            .count()
    };
    let (green, before) = (greens(&first), greens(&direct));
    println!("{green} green pixels, {before} in the real art");
    assert!(green > before + 1000, "{green} {before}");
}

/// Resizing a window fails, which ends the program, unless the graphics card comes to
/// rest while the thread that draws the frames waits for it. So no other may keep it busy.
#[test]
fn the_graphics_card_rests_between_frames() {
    let Some(gpu) = Gpu::new() else { return };
    if gpu.is_software {
        return;
    }
    let none: tonebench_app::render::StandIn = ("", |_| None);
    let names = [
        "overdrive",
        "chorus",
        "delay",
        "reverb",
        "phaser",
        "flanger",
    ];
    let faces = names.map(|name| gear::face(tonebench_dsp::find_effect(name).expect("built in")));
    let mut scene = Scene::default();
    for (index, face) in faces.into_iter().enumerate() {
        let mut item = pedal(index as f32 * 150.0);
        item.face = face;
        scene.items.push(item);
    }
    let mut renderer = gpu.renderer(LINEAR);
    renderer.paint_in_background(&gpu.device, faces.map(|face| (face, none)));
    let start = std::time::Instant::now();
    let mut waits = 0;
    while !renderer.is_prepared() || renderer.is_painting() || waits == 0 {
        assert!(start.elapsed().as_secs() < 600, "never finished");
        gpu.draw(&mut renderer, LINEAR, &scene);
        for _ in 0..20 {
            // What wgpu does before it resizes a window.
            let rest = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            let rests = matches!(rest, Ok(wgpu::PollStatus::QueueEmpty));
            assert!(rests, "{rest:?} after {waits} waits");
            waits += 1;
            std::thread::sleep(std::time::Duration::from_micros(200));
        }
    }
    println!("{waits} waits");
}

/// Once its shader is there, new gear has its real art in the frame in which it comes.
#[test]
fn art_prepared_ahead_is_there_at_once() {
    let Some(gpu) = Gpu::new() else { return };
    if gpu.is_software {
        return;
    }
    let face = gear::face(tonebench_dsp::find_effect("overdrive").expect("built in"));
    let mut item = pedal(0.0);
    item.face = face;
    let mut scene = Scene {
        items: vec![item],
        ..Scene::default()
    };
    scene.camera.pixels_per_mm = 2.5;
    let direct = gpu.draw(&mut gpu.renderer(LINEAR), LINEAR, &scene);
    let none: tonebench_app::render::StandIn = ("", |_| None);
    let average = |picture: &Picture| {
        let off = picture.0.iter().zip(&direct.0);
        off.map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / direct.0.len() as f64
    };
    let mut bare = gpu.renderer(LINEAR);
    bare.paint_in_background(&gpu.device, []);
    let bare = average(&gpu.draw(&mut bare, LINEAR, &scene));
    let mut renderer = gpu.renderer(LINEAR);
    renderer.paint_in_background(&gpu.device, [(face, none)]);
    let start = std::time::Instant::now();
    while !renderer.is_prepared() {
        assert!(start.elapsed().as_secs() < 600, "never prepared");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let [first, last] = drawn_in_background(&gpu, &mut renderer, &scene);
    assert!(last.difference(&direct) <= 1);
    let sketch = average(&first);
    println!("bare {bare:.2}, sketch {sketch:.2}");
    assert!(sketch < 0.2 * bare, "{sketch} of {bare}");
}
