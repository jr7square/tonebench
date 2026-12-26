//! Behaviour the audio thread and the player rely on.

#![allow(clippy::unwrap_used)]

mod common;

use common::Rig;
use tonebench_engine::{
    BlockId, Controller, Error, Lane, MAX_BLOCKS, MAX_DEPTH, Place, Preset, Side, engine,
};

const RATE: f32 = common::RATE;

#[test]
fn every_edit_is_click_free_and_allocation_free() {
    let mut rig = Rig::new();
    let eq = rig.add("eq", &[("low_gain", 6.0)]);
    let gain = rig.add("gain", &[("gain", 6.0)]);
    rig.run(9600);
    let start = rig.output.len();

    let steps: [fn(&mut Controller, BlockId, BlockId); 9] = [
        |c, eq, _| c.move_to(eq, 1).unwrap(),
        |c, _, gain| c.set_bypassed(gain, true).unwrap(),
        |c, _, gain| c.set_bypassed(gain, false).unwrap(),
        |c, eq, _| c.replace(eq, "gain").unwrap(),
        |c, eq, _| c.replace(eq, "eq").unwrap(),
        |c, _, gain| c.set_param(gain, "gain", -6.0).unwrap(),
        |c, _, _| assert!(c.insert("eq", 0).is_ok()),
        |c, eq, _| c.remove(eq).unwrap(),
        |c, _, _| {
            let preset = "version = 1\nname = \"x\"\n[[blocks]]\neffect = \"gain\"";
            c.load(&Preset::from_toml(preset).unwrap()).unwrap();
        },
    ];
    for step in steps {
        step(&mut rig.controller, eq, gain);
        rig.run(2400);
    }
    // The loudest sine here moves by at most about 0.013 per sample; an
    // unfaded edit would jump by up to 0.5.
    assert!(
        rig.largest_step(start) < 0.02,
        "{}",
        rig.largest_step(start)
    );
}

#[test]
fn rapid_edits_keep_both_halves_in_sync() {
    let mut rig = Rig::new();
    let ids: Vec<_> = (0..4).map(|_| rig.add("gain", &[])).collect();
    let mut seed = 7_usize;
    for _ in 0..2000 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) & 0x7fff_ffff;
        let id = ids[(seed >> 8) % ids.len()];
        let result = match (seed >> 16) % 4 {
            0 => rig.controller.move_to(id, (seed >> 20) % 4),
            1 => rig.controller.replace(id, ["gain", "eq"][(seed >> 20) % 2]),
            2 => rig
                .controller
                .set_bypassed(id, (seed >> 20).is_multiple_of(2)),
            _ => rig
                .controller
                .insert("eq", (seed >> 20) % 5)
                .and_then(|new| rig.controller.remove(new)),
        };
        assert!(matches!(result, Ok(()) | Err(Error::Busy)), "{result:?}");
        rig.run(100);
    }
    rig.run(4800);
    // Once settled, a flat chain at half volume must be exactly that.
    for id in ids {
        rig.controller.replace(id, "gain").unwrap();
        rig.controller.set_param(id, "gain", 0.0).unwrap();
        rig.controller.set_bypassed(id, false).unwrap();
    }
    let first = rig.controller.blocks()[0].id();
    rig.controller.set_param(first, "gain", -6.0206).unwrap();
    rig.run(9600);
    assert_eq!(rig.controller.blocks().len(), 4);
    assert!((rig.peak(4800) - 0.125).abs() < 1e-3);
}

#[test]
fn bad_input_is_silenced_and_recovers() {
    let mut rig = Rig::new();
    rig.add("eq", &[]);
    rig.run(2400);
    let (mut left, mut right) = ([f32::NAN; 64], [f32::INFINITY; 64]);
    rig.processor.process(&mut left, &mut right);
    assert!(left.iter().chain(&right).all(|x| x.is_finite()));
    rig.run(4800);
    assert!(rig.peak(2400) > 0.2);
}

/// One finite sample that broken software may send.
#[test]
fn an_absurd_sample_breaks_no_meter_and_does_not_ring_on() {
    let folder = common::Folder::new("absurd");
    let mut rig = Rig::new();
    rig.add_file("room", &folder.file("a", "echo 0.5"));
    rig.run(2400);
    let (mut left, mut right) = ([1e30; 64], [-1e30; 64]);
    rig.processor.process(&mut left, &mut right);
    rig.run(96_000);
    let rms = rig.controller.take_levels().input.rms[0];
    assert!((rms - 0.177).abs() < 0.01, "{rms}");
    rig.amplitude = 0.0;
    rig.run(48_000);
    assert!(rig.peak(4800) < 0.01, "{}", rig.peak(4800));
}

#[test]
fn errors_leave_the_chain_unchanged() {
    let mut rig = Rig::new();
    let id = rig.add("gain", &[]);
    let c = &mut rig.controller;
    assert!(matches!(c.insert("nope", 0), Err(Error::UnknownEffect(_))));
    let bad = c.set_param(id, "nope", 1.0);
    assert!(matches!(bad, Err(Error::UnknownParam { .. })));
    let preset = "version = 1\nname = \"x\"\n[[blocks]]\neffect = \"nope\"";
    assert!(c.load(&Preset::from_toml(preset).unwrap()).is_err());
    assert_eq!(c.blocks().len(), 1);
    for _ in 1..MAX_BLOCKS {
        c.insert("gain", 0).unwrap();
    }
    assert_eq!(c.insert("gain", 0), Err(Error::ChainFull));
}

#[test]
fn loading_a_preset_keeps_every_switch() {
    let text = "version = 3\nname = 'x'\n[[blocks]]\neffect = 'gain'\nbypassed = true\n\
                params = { gain = -20.0 }\n[[blocks]]\neffect = 'eq'\nstereo = true";
    let mut rig = Rig::new();
    rig.controller
        .load(&Preset::from_toml(text).unwrap())
        .unwrap();
    let blocks = rig.controller.blocks();
    let switches: Vec<_> = blocks
        .iter()
        .map(|b| (b.is_bypassed(), b.is_stereo()))
        .collect();
    assert_eq!(switches, [(true, false), (false, true)]);
    rig.run(9600);
    assert!((rig.peak(4800) - 0.25).abs() < 1e-3);
}

#[test]
fn a_replacement_keeps_what_both_effects_have() {
    let mut rig = Rig::new();
    let id = rig.add("capture", &[("level", 0.5)]);
    rig.controller.replace(id, "room").unwrap();
    assert_eq!(rig.controller.blocks()[0].values(), [0.5]);
}

#[test]
fn a_move_is_refused_whole_and_allowed_up_to_the_limit() {
    let mut rig = Rig::new();
    let first = rig.add("gain", &[]);
    let last = rig.add("eq", &[]);
    while rig.controller.set_param(first, "gain", -6.0).is_ok() {}
    assert_eq!(rig.controller.move_to(first, 1), Err(Error::Busy));
    let ids = |rig: &Rig| -> Vec<_> { rig.controller.blocks().iter().map(|b| b.id()).collect() };
    assert_eq!(ids(&rig), [first, last]);
    rig.run(4800);

    // As deep as splits may go, and no deeper.
    let mut lane = Lane::Main;
    for _ in 1..MAX_DEPTH {
        let split = rig
            .controller
            .insert("split", Place { lane, index: 0 })
            .unwrap();
        lane = Lane::Branch(split, Side::A);
    }
    let moved = rig.add("split", &[]);
    assert_eq!(
        rig.controller.move_to(moved, Place { lane, index: 0 }),
        Ok(())
    );
    // What a split holds counts as well.
    let pair = rig.add("split", &[]);
    rig.add_to(Lane::Branch(pair, Side::B), "split", &[]);
    let refused = rig.controller.move_to(pair, Place { lane, index: 0 });
    assert_eq!(refused, Err(Error::TooDeep));
}

#[test]
fn presets_round_trip() {
    let text = include_str!("../../../presets/example.toml");
    let (mut controller, _processor) = engine(RATE, 64);
    controller.load(&Preset::from_toml(text).unwrap()).unwrap();
    let saved = Preset::new("Example", controller.preset_blocks());
    let reread = Preset::from_toml(&saved.to_toml().unwrap()).unwrap();
    assert_eq!(saved, reread);
    assert_eq!(saved.blocks[0].params["mid_gain"], 3.0);
    assert!(Preset::from_toml("version = 99\nname = \"x\"").is_err());
}

#[test]
fn a_replaced_effect_cannot_mute_the_chain_by_blowing_up() {
    let folder = common::Folder::new("bomb");
    let mut rig = Rig::new();
    let id = rig.add_file("capture", &folder.file("a", "bomb"));
    rig.run(4800);
    rig.controller.replace(id, "gain").unwrap();
    rig.amplitude = 1.0;
    rig.run(100);
    rig.amplitude = 0.25;
    rig.time = 0;
    let start = rig.output.len();
    rig.run(1000);
    // One buffer of silence is the price; a whole crossfade of it is a bug.
    assert!(rig.output[start + 64..].iter().any(|x| *x != 0.0));
    let silent = rig.output[start..].iter().filter(|x| **x == 0.0).count();
    assert!(silent < 80, "{silent} silent samples");
}

#[test]
fn moving_a_block_leaves_no_click_in_the_echoes() {
    let folder = common::Folder::new("echo-click");
    let mut rig = Rig::new();
    let gain = rig.add("gain", &[("gain", -12.0)]);
    rig.add_file("room", &folder.file("a", "echo 0.5"));
    // The change happens near a crest of the sine, where a jump is largest.
    rig.run(48_000);
    rig.controller.move_to(gain, 1).unwrap();
    let start = rig.output.len();
    rig.run(3 * common::ECHO);
    let step = rig.largest_step(start);
    assert!(step < 0.01, "{step}");
}

#[test]
fn settling_leaves_nothing_moving() {
    let mut rig = Rig::new();
    let id = rig.add("eq", &[]);
    rig.processor.settle();
    rig.run(4800);
    rig.controller.replace(id, "gain").unwrap();
    rig.controller.set_param(id, "gain", -60.0).unwrap();
    rig.controller.set_output_gain(-20.0).unwrap();
    rig.processor.settle();
    rig.run(4800);
    assert!(rig.peak(4800) < 0.25 * 0.000_101);
}
