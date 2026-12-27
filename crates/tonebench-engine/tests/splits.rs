//! Parallel lanes.

#![allow(clippy::unwrap_used)]

mod common;

use common::{ECHO, Folder, Rig};
use tonebench_engine::{BlockId, Error, Lane, MAX_BLOCKS, MAX_DEPTH, Place, Preset, Side};

fn a(split: BlockId) -> Lane {
    Lane::Branch(split, Side::A)
}

fn b(split: BlockId) -> Lane {
    Lane::Branch(split, Side::B)
}

fn at(lane: Lane, index: usize) -> Place {
    Place { lane, index }
}

/// The chain as text, such as `gain split(eq | gain)`.
fn shape(rig: &Rig) -> String {
    fn lane(rig: &Rig, lane_: Lane) -> String {
        let blocks = rig.controller.blocks().iter();
        let names = blocks.filter(|block| block.lane() == lane_).map(|block| {
            let id = block.id();
            match block.effect().id {
                "split" => format!("split({} | {})", lane(rig, a(id)), lane(rig, b(id))),
                name => name.to_owned(),
            }
        });
        names.collect::<Vec<_>>().join(" ")
    }
    lane(rig, Lane::Main)
}

fn order(rig: &Rig) -> Vec<BlockId> {
    (rig.controller.blocks().iter().map(|block| block.id())).collect()
}

/// Lowest peak of any 5 ms, half a period of the sine, since `from`.
fn quietest(rig: &Rig, from: usize) -> f32 {
    let peak = |part: &[f32]| part.iter().fold(0.0_f32, |peak, x| peak.max(x.abs()));
    (rig.output[from..].windows(240).map(peak)).fold(f32::MAX, f32::min)
}

#[test]
fn blocks_go_where_they_are_put() {
    let mut rig = Rig::new();
    let first = rig.add("gain", &[]);
    let split = rig.add("split", &[]);
    let last = rig.add("eq", &[]);
    let upper = rig.add_to(a(split), "gain", &[]);
    let lower = rig.add_to(b(split), "eq", &[]);
    let inner = rig.controller.insert("split", at(b(split), 0)).unwrap();
    let deep = rig.add_to(b(inner), "gain", &[]);
    assert_eq!(shape(&rig), "gain split(gain | split( | gain) eq) eq");
    // Flat: a split, its lane A, its lane B.
    let expected = [first, split, upper, inner, deep, lower, last];
    assert_eq!(order(&rig), expected);

    // Indices count what is directly in a lane. A split takes its gear along.
    let c = &mut rig.controller;
    c.move_to(split, 0).unwrap();
    c.move_to(first, at(b(inner), 1)).unwrap();
    c.move_to(lower, at(a(split), 0)).unwrap();
    assert_eq!(shape(&rig), "split(eq gain | split( | gain gain)) eq");
    rig.controller.move_to(inner, 2).unwrap();
    assert_eq!(shape(&rig), "split(eq gain | ) eq split( | gain gain)");

    // Removing a split keeps its gear, lane A first.
    rig.controller.move_to(inner, at(b(split), 0)).unwrap();
    rig.controller.remove(split).unwrap();
    assert_eq!(shape(&rig), "eq gain split( | gain gain) eq");
    rig.controller.remove(inner).unwrap();
    assert_eq!(shape(&rig), "eq gain gain gain eq");
    assert_eq!(order(&rig), [lower, upper, deep, first, last]);
}

#[test]
fn impossible_edits_are_refused_and_change_nothing() {
    let mut rig = Rig::new();
    let outer = rig.add("split", &[]);
    let mut inner = outer;
    for _ in 1..MAX_DEPTH {
        inner = rig.add_to(a(inner), "split", &[]);
    }
    let gain = rig.add_to(b(inner), "gain", &[]);
    let pair = rig.add("split", &[]);
    let nested = rig.add_to(a(pair), "split", &[]);
    let before = order(&rig);

    let c = &mut rig.controller;
    assert_eq!(c.insert("split", at(a(inner), 0)), Err(Error::TooDeep));
    assert_eq!(c.move_to(pair, at(a(inner), 0)), Err(Error::TooDeep));
    assert_eq!(c.move_to(outer, at(b(outer), 0)), Err(Error::OwnLane));
    assert_eq!(c.move_to(outer, at(a(inner), 0)), Err(Error::OwnLane));
    assert_eq!(c.insert("eq", at(a(gain), 0)), Err(Error::NoLanes("gain")));
    assert_eq!(c.replace(pair, "gain"), Err(Error::SplitReplaced));
    assert_eq!(c.replace(gain, "split"), Err(Error::SplitReplaced));
    c.remove(nested).unwrap();
    let gone = c.insert("eq", at(a(nested), 0));
    assert_eq!(gone, Err(Error::UnknownBlock));
    let left: Vec<_> = before.into_iter().filter(|id| *id != nested).collect();
    assert_eq!(order(&rig), left);

    for _ in left.len()..MAX_BLOCKS {
        rig.add_to(b(inner), "gain", &[]);
    }
    let full = rig.controller.insert("gain", 0);
    assert_eq!(full, Err(Error::ChainFull));
    rig.run(9600);
    assert!((rig.peak(4800) - 0.25).abs() < 1e-3);
}

#[test]
fn levels_and_polarity_mix_the_lanes() {
    let mut rig = Rig::new();
    let split = rig.add("split", &[]);
    rig.run(4800);
    let start = rig.output.len();
    // Empty lanes at the default levels add up to the input.
    assert!((rig.peak(2400) - 0.25).abs() < 1e-4);
    rig.add_to(b(split), "gain", &[("gain", -6.0206)]);
    rig.run(4800);
    assert!((rig.peak(2400) - 0.1875).abs() < 1e-4);
    rig.controller.set_param(split, "invert_b", 1.0).unwrap();
    rig.run(4800);
    assert!((rig.peak(2400) - 0.0625).abs() < 1e-4);
    rig.controller.set_param(split, "level_a", 0.0).unwrap();
    rig.run(4800);
    assert!((rig.peak(2400) - 0.1875).abs() < 1e-4);
    // Bypassed, it plays lane A alone at unity.
    rig.controller.set_bypassed(split, true).unwrap();
    rig.run(4800);
    assert!((rig.peak(2400) - 0.25).abs() < 1e-4);
    assert!(rig.largest_step(start) < 0.01);
}

#[test]
fn pan_keeps_a_stereo_lane_stereo() {
    let render = |pan: f32| {
        let mut rig = Rig::new();
        let params = [("level_a", 0.0), ("level_b", -60.0), ("pan_a", pan)];
        rig.add("split", &params);
        rig.processor.settle();
        let (mut left, mut right) = ([0.5; 64], [-0.25; 64]);
        rig.processor.process(&mut left, &mut right);
        [left[63], right[63]]
    };
    let close = |x: [f32; 2], y: [f32; 2]| (x[0] - y[0]).abs().max((x[1] - y[1]).abs()) < 1e-3;
    assert!(close(render(0.0), [0.5, -0.25]));
    assert!(close(render(-100.0), [0.5, 0.0]));
    assert!(close(render(50.0), [0.25, -0.25]));
}

#[test]
fn lanes_with_different_latencies_null() {
    let folder = Folder::new("null");
    let mut rig = Rig::new();
    let split = rig.add("split", &[("invert_b", 1.0)]);
    rig.add_file_to(a(split), "capture", &folder.file("short", "lag 37"));
    let inner = rig.add_to(b(split), "split", &[]);
    let lag = rig.add_file_to(b(inner), "capture", &folder.file("long", "lag 211"));
    rig.add_file_to(b(split), "capture", &folder.file("more", "lag 5"));
    rig.run(9600);
    assert!(rig.peak(4800) < 1e-6, "{}", rig.peak(4800));
    // Still, once the delays change, and without a jump on the way.
    let start = rig.output.len();
    rig.controller.set_bypassed(lag, true).unwrap();
    rig.run(9600);
    assert!(rig.peak(4800) < 1e-6);
    rig.controller.set_bypassed(split, true).unwrap();
    rig.run(4800);
    rig.controller.set_bypassed(split, false).unwrap();
    rig.controller.set_bypassed(lag, false).unwrap();
    rig.run(9600);
    assert!(rig.peak(4800) < 1e-6);
    assert!(rig.largest_step(start) < 0.01);
}

#[test]
fn edits_that_can_be_crossfaded_do_not_dip() {
    let mut rig = Rig::new();
    rig.run(4800);
    let start = rig.output.len();
    for lane in [a, b] {
        let split = rig.controller.insert("split", 0).unwrap();
        rig.run(1000);
        let first = rig.add_to(lane(split), "gain", &[]);
        rig.run(1000);
        let second = rig.add_to(lane(split), "gain", &[]);
        rig.run(1000);
        rig.controller.remove(first).unwrap();
        rig.run(1000);
        // With gear in one lane only, a split can go without a dip.
        rig.controller.remove(split).unwrap();
        rig.run(1000);
        assert_eq!(order(&rig)[0], second);
    }
    let empty = rig.controller.insert("split", 1).unwrap();
    rig.run(1000);
    rig.controller.remove(empty).unwrap();
    rig.run(1000);
    // A bypassed split is already playing lane A as if it were not there.
    let bypassed = rig.controller.insert("split", 0).unwrap();
    rig.add_to(a(bypassed), "gain", &[]);
    rig.add_to(b(bypassed), "gain", &[]);
    rig.controller.set_bypassed(bypassed, true).unwrap();
    rig.run(1000);
    rig.controller.remove(bypassed).unwrap();
    rig.run(2400);
    assert!(quietest(&rig, start) > 0.24, "{}", quietest(&rig, start));
    assert!(rig.largest_step(start) < 0.005);
}

/// Plays through many random edits and returns the largest step, relative to
/// the highest peak if that is above the input's.
fn largest_step_of_random_edits(mut seed: u32) -> f32 {
    let folder = Folder::new(&format!("random-{seed}"));
    let lag = folder.file("lag", "lag 30");
    let echo = folder.file("echo", "echo 0.3");
    let mut rig = Rig::new();
    rig.processor.set_safety(false);
    let mut random = |limit: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 16) as usize % limit
    };
    rig.run(4800);
    let start = rig.output.len();
    for _ in 0..3000 {
        let blocks = rig.controller.blocks();
        let splits: Vec<_> = (blocks.iter())
            .filter(|block| block.effect().id == "split")
            .map(|block| block.id())
            .collect();
        let lane = match random(splits.len() + 1) {
            0 => Lane::Main,
            n => [a, b][random(2)](splits[n - 1]),
        };
        let to = at(lane, random(4));
        let block = blocks.get(random(12)).map(|block| block.id());
        // More than one echo would add up to any level.
        let echoes = blocks.iter().any(|block| block.effect().id == "room");
        let c = &mut rig.controller;
        let result = match (random(8), block) {
            (0..3, Some(id)) => c.move_to(id, to),
            (3..5, Some(id)) => c.remove(id),
            (5..7, Some(id)) => c.set_bypassed(id, random(2) == 0),
            _ => match random(6) {
                0..2 => c.insert("split", to).and_then(|id| {
                    let inverted = f32::from(random(4) == 0);
                    c.set_param(id, "invert_b", inverted)
                }),
                2 if !echoes => c.insert("room", to).and_then(|id| c.set_file(id, &echo)),
                3 => c.insert("capture", to).and_then(|id| c.set_file(id, &lag)),
                _ => c.insert("gain", to).and_then(|id| {
                    let gain = -(random(12) as f32);
                    c.set_param(id, "gain", gain)
                }),
            },
        };
        let fine = [
            Ok(()),
            Err(Error::Busy),
            Err(Error::ChainFull),
            Err(Error::TooDeep),
            Err(Error::OwnLane),
        ];
        assert!(fine.contains(&result), "{result:?}");
        let _ = rig.controller.wait_for_files();
        rig.run(100 * random(8));
    }
    let peak = rig.peak(rig.output.len());
    rig.largest_step(start) * (0.25 / peak).min(1.0)
}

#[test]
fn rapid_nested_edits_are_click_free() {
    // The sine moves by up to 0.0033 per sample, and fades add to that. A jump
    // from one arrangement to another would be ten times as large.
    for seed in 0..8 {
        let step = largest_step_of_random_edits(seed);
        assert!(step < 0.01, "seed {seed}: {step}");
    }
}

#[test]
fn moving_an_echo_leaves_no_click_in_the_next_one() {
    let folder = Folder::new("two-echoes");
    let mut rig = Rig::new();
    let first = rig.add_file("room", &folder.file("first", "echo 0.5"));
    rig.add_file("room", &folder.file("second", "echo 0.5"));
    rig.amplitude = 0.05;
    rig.run(48_000 + 500);
    let start = rig.output.len();
    rig.controller.move_to(first, 1).unwrap();
    rig.run(4 * ECHO);
    let step = rig.largest_step(start);
    assert!(step < 0.01, "{step}");
}

/// A split with a dry lane A and an echo in lane B, played for a second.
fn echo_lane(folder: &Folder) -> (Rig, BlockId, BlockId) {
    let mut rig = Rig::new();
    let split = rig.add("split", &[]);
    let echo = rig.add_file_to(b(split), "room", &folder.file("echo", "echo 0.5"));
    rig.amplitude = 0.1;
    rig.run(48_000);
    (rig, split, echo)
}

#[test]
fn tails_ring_out_inside_lanes() {
    let folder = Folder::new("lane-tails");
    type Edit = fn(&mut Rig, BlockId, BlockId);
    let edits: [Edit; 4] = [
        |rig, split, _| rig.controller.set_bypassed(split, true).unwrap(),
        |rig, _, echo| rig.controller.remove(echo).unwrap(),
        |rig, split, echo| {
            rig.controller.remove(echo).unwrap();
            rig.controller.remove(split).unwrap();
        },
        |rig, split, echo| {
            rig.controller.remove(echo).unwrap();
            rig.run(1000);
            let outer = rig.controller.insert("split", 0).unwrap();
            rig.controller.move_to(split, at(a(outer), 0)).unwrap();
            rig.controller.remove(split).unwrap();
        },
    ];
    for (number, edit) in edits.into_iter().enumerate() {
        let (mut rig, split, echo) = echo_lane(&folder);
        let start = rig.output.len();
        edit(&mut rig, split, echo);
        rig.run(2400 - (rig.output.len() - start) % 2400);
        // Stop at a zero crossing; only the echo is left.
        assert!(rig.time.is_multiple_of(240));
        rig.amplitude = 0.0;
        rig.run(2 * ECHO);
        let tail = rig.peak(2400);
        assert!((0.005..0.05).contains(&tail), "edit {number}: {tail}");
        rig.run(4 * 48_000);
        assert!(rig.peak(4800) < 1e-4);
        assert!(rig.largest_step(start) < 0.01, "edit {number}");
        rig.controller.collect();
        rig.amplitude = 0.1;
        rig.time = 0;
        rig.run(4800);
        assert!((rig.peak(2400) - 0.1).abs() < 0.051, "edit {number}");
    }
}

#[test]
fn a_silenced_lane_starts_afresh() {
    let folder = Folder::new("afresh");
    let (mut rig, split, _) = echo_lane(&folder);
    rig.controller.set_bypassed(split, true).unwrap();
    rig.run(48_000);
    // Coming back while the lane still rings must not click.
    let start = rig.output.len();
    for bypassed in [false, true, false, true] {
        rig.controller.set_bypassed(split, bypassed).unwrap();
        rig.run(300);
    }
    rig.run(6 * 48_000);
    // Stop at a zero crossing.
    assert!(rig.time.is_multiple_of(240));
    rig.amplitude = 0.0;
    rig.run(4800);
    // Asleep by now. What was played long ago must not come back.
    let silence = rig.output.len();
    rig.controller.set_bypassed(split, false).unwrap();
    rig.run(3 * ECHO);
    assert!(rig.output[silence..].iter().all(|x| x.abs() < 1e-5));
    assert!(rig.largest_step(start) < 0.01);
}

#[test]
fn a_distorted_lane_fades_without_a_click() {
    let folder = Folder::new("distorted");
    let mut rig = Rig::new();
    let split = rig.add("split", &[]);
    // An echo in front of or behind the fuzz changes where the lane may fade.
    for kinds in [["capture", "room"], ["room", "capture"]] {
        let ids = kinds.map(|kind| {
            let text = if kind == "room" { "echo 0.3" } else { "fuzz 8" };
            rig.add_file_to(b(split), kind, &folder.file(kind, text))
        });
        rig.run(48_100);
        let start = rig.output.len();
        for bypassed in [true, false] {
            rig.controller.set_bypassed(split, bypassed).unwrap();
            rig.run(9700);
        }
        let step = rig.largest_step(start);
        assert!(step < 0.02, "{kinds:?}: {step}");
        for id in ids {
            rig.controller.remove(id).unwrap();
        }
        rig.run(100_000);
    }
}

#[test]
fn a_broken_effect_in_a_lane_recovers() {
    let folder = Folder::new("lane-bomb");
    let mut rig = Rig::new();
    let split = rig.add("split", &[]);
    rig.add_file_to(a(split), "capture", &folder.file("lag", "lag 50"));
    rig.add_file_to(b(split), "capture", &folder.file("bomb", "bomb"));
    rig.amplitude = 1.0;
    rig.run(4800);
    rig.amplitude = 0.25;
    rig.run(4800);
    assert!((rig.peak(2400) - 0.25).abs() < 1e-3);
}

#[test]
fn presets_keep_lanes_tempo_and_notes() {
    let folder = Folder::new("lanes");
    let capture = folder.file("captures/a", "gain 0.5");
    let mut rig = Rig::new();
    let split = rig.add("split", &[("pan_b", 30.0)]);
    let inner = rig.add_to(b(split), "split", &[]);
    rig.add_file_to(a(inner), "capture", &capture);
    rig.add_to(a(split), "gain", &[("gain", -3.0)]);
    rig.add_file_to(a(split), "capture", &capture);
    rig.add("eq", &[]);
    let mut preset = Preset::new("Lanes", rig.controller.preset_blocks());
    preset.tempo = Some(93.5);
    let note = ("gain".to_owned(), "1/8.".to_owned());
    preset.blocks[0].a[0].notes.extend([note]);
    let path = folder.0.join("lanes.toml");
    preset.write(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("version = 3"), "{text}");
    // Files in lanes are relative too, at any depth, so the folder can move.
    let relative = text.matches("path = \"captures/a\"").count();
    assert_eq!(relative, 2, "{text}");

    let read = Preset::read(&path).unwrap();
    assert_eq!(read, preset);
    let mut rig = Rig::new();
    rig.controller.load(&read).unwrap();
    rig.controller.wait_for_files().unwrap();
    preset.blocks[0].a[0].notes.clear();
    assert_eq!(rig.controller.preset_blocks(), preset.blocks);
    assert_eq!(shape(&rig), "split(gain capture | split(capture | )) eq");
}

/// Steady sound must not depend on how the host slices its buffers.
#[test]
fn lanes_do_not_depend_on_the_buffer_size() {
    let text = include_str!("../../../presets/dual-lane.toml");
    let preset = Preset::from_toml(text).unwrap();
    let render = |max_block: usize| {
        let (mut controller, mut processor) = tonebench_engine::engine(common::RATE, max_block);
        controller.load(&preset).unwrap();
        processor.settle();
        let input = |n: usize| 0.2 * (n as f32 * 0.03).sin();
        let mut left: Vec<f32> = (0..9600).map(input).collect();
        let mut right = left.clone();
        processor.process(&mut left, &mut right);
        (left, right)
    };
    let expected = render(64);
    assert_ne!(expected.0, expected.1);
    for max_block in [1, 7, 512] {
        assert!(render(max_block) == expected, "{max_block}");
    }
}

#[test]
fn the_dual_lane_example_loads() {
    let text = include_str!("../../../presets/dual-lane.toml");
    let mut rig = Rig::new();
    let preset = Preset::from_toml(text).unwrap();
    rig.controller.load(&preset).unwrap();
    let expected = "compressor split(overdrive eq | distortion eq) split( | delay reverb)";
    assert_eq!(shape(&rig), expected);
}

#[test]
fn presets_with_impossible_lanes_are_refused() {
    let read = |blocks: &str| {
        let text = format!("version = 2\nname = \"x\"\n{blocks}");
        Preset::from_toml(&text).map_err(|error| error.to_string())
    };
    let wrong = "[[blocks]]\neffect = \"gain\"\n[[blocks.b]]\neffect = \"eq\"";
    let error = read(wrong).unwrap_err();
    assert!(error.contains("`gain` cannot have lanes"), "{error}");
    let nested = |depth: usize| {
        (0..depth)
            .map(|level| format!("[[blocks{}]]\neffect = \"split\"\n", ".a".repeat(level)))
            .collect::<String>()
    };
    let deepest = read(&nested(MAX_DEPTH)).unwrap();
    assert_eq!(Rig::new().controller.load(&deepest), Ok(()));
    let error = read(&nested(MAX_DEPTH + 1)).unwrap_err();
    assert!(error.contains("3 deep"), "{error}");
    assert!(read(&nested(200)).is_err());

    // Presets that never were a file are checked as well.
    let mut preset = deepest.clone();
    preset.blocks[0].a[0].a[0].b = deepest.blocks.clone();
    let mut rig = Rig::new();
    assert!(matches!(
        rig.controller.load(&preset),
        Err(Error::Preset(_))
    ));
    // Blocks in lanes count.
    let mut preset = deepest;
    let gain = read("[[blocks]]\neffect = \"gain\"").unwrap().blocks;
    preset.blocks[0].b = vec![gain[0].clone(); MAX_BLOCKS];
    assert_eq!(rig.controller.load(&preset), Err(Error::ChainFull));
}

#[test]
fn the_input_can_be_read_while_muted() {
    let mut rig = Rig::new();
    rig.controller.set_input_gain(-20.0).unwrap();
    rig.run(4800);
    let mut heard = Vec::new();
    rig.controller.read_input(&mut heard);
    assert_eq!(heard.len(), 4800);
    let peak = heard.iter().fold(0.0_f32, |peak, x| peak.max(x.abs()));
    assert!((peak - 0.25).abs() < 1e-3);

    let start = rig.output.len();
    rig.controller.set_muted(true).unwrap();
    rig.run(4800);
    assert_eq!(rig.peak(2400), 0.0);
    rig.controller.read_input(&mut heard);
    assert_eq!(heard.len(), 9600);
    rig.controller.set_muted(false).unwrap();
    rig.run(4800);
    assert!((rig.peak(2400) - 0.025).abs() < 1e-3);
    assert!(rig.largest_step(start) < 0.01);

    // A late reader gets the latest part, without a gap in it.
    rig.run(96_000);
    heard.clear();
    rig.controller.read_input(&mut heard);
    assert!((9600..30_000).contains(&heard.len()), "{}", heard.len());
    let step = heard.windows(2).map(|w| (w[1] - w[0]).abs());
    assert!(step.fold(0.0, f32::max) < 0.004);
    let last = 0.25 * (std::f32::consts::TAU * 100.0 * (rig.time as f32 - 1.0) / 48_000.0).sin();
    assert!((heard[heard.len() - 1] - last).abs() < 1e-3);
    heard.clear();
    rig.controller.read_input(&mut heard);
    assert!(heard.is_empty());
}

/// Like a pedal with one input and one output, even while it is switched off.
#[test]
fn mono_blocks_join_the_sides_without_a_click() {
    let (mut c, mut p) = tonebench_engine::engine(48_000.0, 64);
    let id = c.insert("gain", 0).unwrap();
    let mut play = |samples: usize| {
        let wave = |hz: f32| (0..samples).map(move |n| 0.3 * (n as f32 * hz * 1.309e-4).sin());
        let (mut left, mut right): (Vec<f32>, Vec<f32>) =
            (wave(100.0).collect(), wave(170.0).collect());
        p.process(&mut left, &mut right);
        (left, right)
    };
    play(48_000);
    let (left, right) = play(480);
    assert!(left == right);
    for (stereo, bypassed) in [(true, false), (true, true), (false, true), (false, false)] {
        c.set_stereo(id, stereo).unwrap();
        c.set_bypassed(id, bypassed).unwrap();
        let (left, right) = play(9600);
        for side in [&left, &right] {
            let step = side
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max);
            assert!(step < 0.01, "{stereo} {bypassed}: {step}");
        }
        assert_eq!(left[9000..] == right[9000..], !stereo);
    }
}

/// The average of two sides that move at different moments would hardly move.
#[test]
fn in_mono_a_tremolo_pulses_as_deeply_as_on_one_side() {
    let (mut c, mut p) = tonebench_engine::engine(48_000.0, 64);
    let id = c.insert("tremolo", 0).unwrap();
    c.set_param(id, "spread", 180.0).unwrap();
    let mut pulse = || {
        let (mut left, mut right) = (vec![0.25; 96_000], vec![0.25; 96_000]);
        p.process(&mut left, &mut right);
        let part = &left[24_000..];
        let least = part.iter().copied().fold(f32::MAX, f32::min);
        let most = part.iter().copied().fold(0.0, f32::max);
        (least / most, left[24_000..] == right[24_000..])
    };
    let (mono, same) = pulse();
    assert!(same);
    c.set_stereo(id, true).unwrap();
    let (stereo, same) = pulse();
    assert!(!same);
    assert!(mono < 0.2, "{mono}");
    assert!((mono - stereo).abs() < 1e-3, "{mono} {stereo}");
}
