//! What the board costs per frame.

#![allow(clippy::unwrap_used)]

use std::time::{Duration, Instant};

use assert_no_alloc::assert_no_alloc;
use glam::Vec2;
use tonebench_app::gear;
use tonebench_app::motion::{BlockView, Board, Input};
use tonebench_app::scene::Scene;
use tonebench_dsp::find_effect;
use tonebench_engine::engine;

// Aborts the test if the closure given to `assert_no_alloc` allocates or frees.
// Release builds measure time instead.
#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

/// Sixteen pedals in rows of six.
fn full_board() -> Board {
    let (mut controller, _processor) = engine(48_000.0, 64);
    let effect = find_effect("eq").unwrap();
    let blocks: Vec<_> = (0..16)
        .map(|index| BlockView {
            id: controller.insert(effect.id, index).unwrap(),
            face: gear::face(effect),
            knobs: vec![0.5; effect.params.len()],
            defaults: vec![0.5; effect.params.len()],
            bypassed: false,
            lane: tonebench_engine::Lane::Main,
            merge: None,
        })
        .collect();
    let mut board = Board::new();
    board.set_width(620.0);
    board.sync(&blocks);
    for _ in 0..600 {
        board.step(1.0 / 60.0);
    }
    board
}

/// Carries a pedal around the board at `rate`, returning each frame's time.
fn carry(board: &mut Board, scene: &mut Scene, rate: f32, seconds: f32) -> Vec<Duration> {
    let start = scene.items[0].pose.center + Vec2::new(0.0, 5.0);
    board.input(Input::Pressed(start));
    let frames = (seconds * rate) as usize;
    let mut times = Vec::with_capacity(frames);
    for frame in 0..frames {
        let t = frame as f32 / rate;
        let offset = Vec2::new((t * 2.0).sin() * 450.0, (t * 3.1).sin().abs() * 300.0);
        let began = Instant::now();
        assert_no_alloc(|| {
            board.input(Input::Moved(Some(start + offset)));
            board.step(1.0 / rate);
            board.write_scene(scene);
        });
        times.push(began.elapsed());
    }
    board.input(Input::Cancel);
    times
}

#[test]
fn frames_do_not_allocate_once_warm() {
    let mut board = full_board();
    let mut scene = Scene::default();
    board.write_scene(&mut scene);
    assert_eq!((scene.items.len(), scene.cables.len()), (16, 17));
    carry(&mut board, &mut scene, 144.0, 5.0);

    // Starting to carry a new pedal may allocate; moving it may not.
    for _ in 0..600 {
        board.step(1.0 / 60.0);
    }
    board.carry(gear::face(find_effect("eq").unwrap()), Vec2::ZERO);
    board.step(1.0 / 60.0);
    board.write_scene(&mut scene);
    assert_eq!(scene.items.len(), 17);
    for frame in 0..600 {
        let t = frame as f32 / 144.0;
        let at = Vec2::new(
            300.0 + (t * 2.0).sin() * 300.0,
            (t * 3.1).sin().abs() * 400.0,
        );
        assert_no_alloc(|| {
            board.input(Input::Moved(Some(at)));
            board.step(1.0 / 144.0);
            board.write_scene(&mut scene);
        });
    }
}

/// Run with `cargo test --release -p tonebench-app --test motion -- --ignored --nocapture`.
#[test]
#[ignore = "timing depends on the machine"]
fn frame_time() {
    for rate in [30.0, 60.0, 144.0] {
        let mut board = full_board();
        let mut scene = Scene::default();
        board.write_scene(&mut scene);
        let mut times = carry(&mut board, &mut scene, rate, 20.0);
        times.sort_unstable();
        let at = |part: f32| times[(part * (times.len() - 1) as f32) as usize];
        println!(
            "{rate} Hz: median {:?}, 99% {:?}, worst {:?}",
            at(0.5),
            at(0.99),
            at(1.0)
        );
        assert!(at(0.99) < Duration::from_micros(200));
    }
}
