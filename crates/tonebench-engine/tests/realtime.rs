//! Behaviour the audio thread and the player rely on.

#![allow(clippy::unwrap_used)]

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use tonebench_engine::{BlockId, Controller, Error, MAX_BLOCKS, Preset, Processor, engine};

// Aborts the test if the closure given to `assert_no_alloc` allocates or frees.
#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

const RATE: f32 = 48_000.0;

/// Runs a low sine through the engine and records the output.
struct Rig {
    controller: Controller,
    processor: Processor,
    time: usize,
    output: Vec<f32>,
}

impl Rig {
    fn new() -> Self {
        let (controller, processor) = engine(RATE, 64);
        Self {
            controller,
            processor,
            time: 0,
            output: Vec::new(),
        }
    }

    fn run(&mut self, samples: usize) {
        for _ in 0..samples.div_ceil(100) {
            let mut left = [0.0; 100];
            for x in &mut left {
                *x = 0.25 * (std::f32::consts::TAU * 100.0 * self.time as f32 / RATE).sin();
                self.time += 1;
            }
            let mut right = left;
            let processor = &mut self.processor;
            assert_no_alloc(|| processor.process(&mut left, &mut right));
            assert_eq!(left, right);
            self.output.extend_from_slice(&left);
        }
    }

    fn add(&mut self, effect: &str, params: &[(&str, f32)]) -> BlockId {
        let id = self.controller.insert(effect, usize::MAX).unwrap();
        for (param, value) in params {
            self.controller.set_param(id, param, *value).unwrap();
        }
        id
    }

    /// Largest jump between neighbouring samples since `from`.
    fn largest_step(&self, from: usize) -> f32 {
        self.output[from..]
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max)
    }

    fn peak(&self, last: usize) -> f32 {
        self.output[self.output.len() - last..]
            .iter()
            .fold(0.0, |peak, x| peak.max(x.abs()))
    }
}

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
fn presets_round_trip() {
    let text = include_str!("../../../presets/example.toml");
    let (mut controller, _processor) = engine(RATE, 64);
    controller.load(&Preset::from_toml(text).unwrap()).unwrap();
    let saved = controller.preset("Example");
    let reread = Preset::from_toml(&saved.to_toml().unwrap()).unwrap();
    assert_eq!(saved, reread);
    assert_eq!(saved.blocks[0].params["mid_gain"], 3.0);
    assert!(Preset::from_toml("version = 99\nname = \"x\"").is_err());
}
