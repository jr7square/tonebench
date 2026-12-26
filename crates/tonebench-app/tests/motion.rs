//! What the board costs per frame.

#![allow(clippy::unwrap_used)]

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use assert_no_alloc::assert_no_alloc;
use glam::{Vec2, Vec3};
use tonebench_app::gear;
use tonebench_app::motion::{BlockView, Board, Input};
use tonebench_app::scene::{Face, Finish, Part, PartKind, Scene};
use tonebench_dsp::find_effect;
use tonebench_engine::{BlockId, Lane, Side, engine};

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
            notches: Vec::new(),
            bypassed: false,
            lane: tonebench_engine::Lane::Main,
            merge: None,
            stereo: [false; 2],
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

/// The two boxes of a split: one input and two outputs, and the reverse.
static BOXES: LazyLock<[Face; 2]> = LazyLock::new(|| {
    [false, true].map(|merge| {
        let half = Vec2::new(25.0, 50.0);
        let jack = |x: f32, y: f32, output| Part {
            center: Vec2::new(x, y),
            kind: PartKind::Jack { output },
        };
        let (one, two) = if merge {
            (half.x, -half.x)
        } else {
            (-half.x, half.x)
        };
        Face {
            size: half * 2.0,
            height: 32.0,
            corner: 4.0,
            finish: Finish::PowderCoat(Vec3::ONE),
            art: None,
            parts: vec![
                jack(one, 0.0, merge),
                jack(two, -14.0, !merge),
                jack(two, 14.0, !merge),
            ],
        }
    })
});

/// 32 pedals, half of them in the lanes of six splits, up to three deep.
fn nested_board() -> Board {
    let (mut controller, _processor) = engine(48_000.0, 64);
    let effect = find_effect("eq").unwrap();
    let mut blocks = Vec::new();
    let mut add = |lane, is_split: bool| -> BlockId {
        // The board does not care that the engine has a limit.
        let id = controller.insert(effect.id, 0).unwrap();
        controller.remove(id).unwrap();
        blocks.push(BlockView {
            stereo: [false; 2],
            id,
            face: if is_split {
                &BOXES[0]
            } else {
                gear::face(effect)
            },
            knobs: vec![0.5; effect.params.len()],
            defaults: vec![0.5; effect.params.len()],
            notches: Vec::new(),
            bypassed: false,
            lane,
            merge: is_split.then(|| &BOXES[1]),
        });
        id
    };
    for _ in 0..2 {
        (0..8).for_each(|_| _ = add(Lane::Main, false));
        let mut lane = Lane::Main;
        let mut splits = Vec::new();
        for _ in 0..3 {
            let split = add(lane, true);
            lane = Lane::Branch(split, Side::A);
            (0..2).for_each(|_| _ = add(lane, false));
            splits.push(split);
        }
        for (split, count) in splits.into_iter().rev().zip([1, 1, 0]) {
            (0..count).for_each(|_| _ = add(Lane::Branch(split, Side::B), false));
        }
    }
    let mut board = Board::new();
    board.set_width(1500.0);
    board.sync(&blocks);
    while board.step(1.0 / 60.0) {}
    board
}

/// Carries a pedal around the board at `rate`, returning each frame's time.
fn carry(
    board: &mut Board,
    scene: &mut Scene,
    item: usize,
    rate: f32,
    seconds: f32,
) -> Vec<Duration> {
    let start = scene.items[item].pose.center + Vec2::new(0.0, 5.0);
    board.input(Input::Pressed(start));
    let frames = (seconds * rate) as usize;
    let mut times = Vec::with_capacity(frames);
    for frame in 0..frames {
        let t = frame as f32 / rate;
        let offset = Vec2::new((t * 2.0).sin() * 450.0, (t * 3.1).sin().abs() * 300.0);
        let began = Instant::now();
        let mut draw = || {
            board.input(Input::Moved(Some(start + offset)));
            board.step(1.0 / rate);
            board.write_scene(scene);
        };
        // Picking gear up adds the picture of where it lands.
        if offset.length() < 20.0 {
            draw();
        } else {
            assert_no_alloc(draw);
        }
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
    carry(&mut board, &mut scene, 0, 144.0, 5.0);

    // Starting to carry a new pedal may allocate; moving it may not.
    for _ in 0..600 {
        board.step(1.0 / 60.0);
    }
    board.carry(gear::face(find_effect("eq").unwrap()), Vec2::ZERO);
    board.step(1.0 / 60.0);
    board.write_scene(&mut scene);
    // With the picture of where it lands.
    assert_eq!(scene.items.len(), 18);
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

#[test]
fn nested_lanes_do_not_allocate_either() {
    let mut board = nested_board();
    let mut scene = Scene::default();
    board.write_scene(&mut scene);
    assert_eq!((scene.items.len(), scene.cables.len()), (32 + 12, 32 + 19));
    // A pedal, and a split with six pedals and two more splits in it.
    for item in [0, 8] {
        let before = scene.items[item].pose.center;
        carry(&mut board, &mut scene, item, 144.0, 4.0);
        assert!(scene.items.iter().any(|item| item.pose.lift > 10.0));
        while board.step(1.0 / 60.0) {}
        board.write_scene(&mut scene);
        assert_eq!(scene.items[item].pose.center, before);
    }
}

/// Run with `cargo test --release -p tonebench-app --test motion -- --ignored --nocapture`.
#[test]
#[ignore = "timing depends on the machine"]
fn frame_time() {
    let mut slowest = Duration::ZERO;
    for (name, board, item) in [
        ("16 in rows", full_board as fn() -> Board, 0),
        ("32 in nested lanes, one pedal", nested_board, 0),
        ("32 in nested lanes, a full split", nested_board, 8),
    ] {
        for rate in [30.0, 60.0, 144.0] {
            let mut board = board();
            let mut scene = Scene::default();
            board.write_scene(&mut scene);
            let mut times = carry(&mut board, &mut scene, item, rate, 20.0);
            times.sort_unstable();
            let at = |part: f32| times[(part * (times.len() - 1) as f32) as usize];
            println!(
                "{name}, {rate} Hz: median {:?}, 99% {:?}, worst {:?}",
                at(0.5),
                at(0.99),
                at(1.0)
            );
            slowest = slowest.max(at(0.99));
        }
    }
    assert!(slowest < Duration::from_micros(200), "{slowest:?}");
}
