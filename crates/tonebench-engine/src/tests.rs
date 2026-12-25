//! Checks that need to see inside both halves.

use std::{path::Path, sync::Barrier};

use tonebench_dsp::{Descriptor, Effect, effects};

use crate::{
    Controller, Error, FileKind, FileStatus, LoadError, MAX_BLOCKS, MAX_EFFECTS, MAX_SLOTS, Preset,
    Processor, engine, engine_with_files,
};

const RATE: f32 = 48_000.0;

static CAPTURE: Descriptor = Descriptor {
    id: "capture",
    name: "Capture",
    params: &[],
    create: |_| unreachable!(),
};
static KINDS: [FileKind; 2] = [
    FileKind {
        descriptor: &CAPTURE,
        rings_out: false,
        load,
    },
    FileKind {
        descriptor: &Descriptor {
            id: "room",
            ..CAPTURE
        },
        rings_out: true,
        load,
    },
];

/// The file's length decides the gain, so that every file sounds different.
struct Scale(f32);

impl Effect for Scale {
    fn set_param(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        left.iter_mut().chain(right).for_each(|x| *x *= self.0);
    }
}

fn load(path: &Path, _: f32) -> Result<Box<dyn Effect>, LoadError> {
    let length = path.metadata()?.len();
    Ok(Box::new(Scale(1.0 / (1.0 + length as f32 / 1e5))))
}

struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 20) as usize % limit
    }
}

fn play(processor: &mut Processor, samples: usize) -> Vec<f32> {
    let mut left: Vec<f32> = (0..samples)
        .map(|i| (i as f32 * 0.05).sin() * 0.3)
        .collect();
    processor.process(&mut left.clone(), &mut left);
    left
}

fn random_edit(c: &mut Controller, random: &mut Random, presets: &[Preset]) -> Result<(), Error> {
    let kinds = ["gain", "eq", "capture", "room"];
    let files = ["Cargo.toml", "src/lib.rs", "src/slot.rs", "missing"];
    let index = random.below(MAX_BLOCKS);
    let kind = kinds[random.below(4)];
    let Some(block) = c.blocks().get(index).cloned() else {
        return match random.below(8) {
            0 => c.load(&presets[random.below(presets.len())]),
            1 => c.set_output_gain(random.below(12) as f32 - 6.0),
            _ => c.insert(kind, index).map(drop),
        };
    };
    let id = block.id();
    match random.below(12) {
        0..3 => c.move_to(id, random.below(MAX_BLOCKS)),
        3..5 => c.remove(id),
        5..7 => c.set_bypassed(id, random.below(2) == 0),
        7 => c.replace(id, kind),
        8..10 if block.takes_file() => c.set_file(id, Path::new(files[random.below(4)])),
        _ => {
            let Some(spec) = block.effect().params.first() else {
                return Ok(());
            };
            c.set_param(
                id,
                spec.id,
                spec.from_travel(random.below(101) as f32 / 100.0),
            )
        }
    }
}

/// After any sequence of edits, at any moments, the processor must end up with
/// exactly the chain the player sees, and must sound like it.
#[test]
fn the_processor_always_catches_up_with_the_controller() {
    let presets = ["", "gain", "gain eq", "capture gain room"].map(|effects| {
        let (mut c, _p) = engine_with_files(RATE, 64, &KINDS);
        for effect in effects.split_whitespace() {
            let id = c.insert(effect, usize::MAX).unwrap();
            if effect == "capture" {
                c.set_file(id, Path::new("src/lib.rs")).unwrap();
            }
        }
        c.preset("x")
    });
    let mut audible = 0;
    for seed in 1..=60 {
        let mut random = Random(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
        let (mut c, mut p) = engine_with_files(RATE, 64, &KINDS);
        for _ in 0..random.below(300) {
            match random_edit(&mut c, &mut random, &presets) {
                Ok(()) | Err(Error::Busy) => {}
                Err(error) => panic!("seed {seed}: {error}"),
            }
            if random.below(3) == 0 {
                let samples = random.below(700);
                play(&mut p, samples);
            }
        }
        // Files may finish at any time, and need audio to be let in.
        while c.is_loading() {
            let _ = c.wait_for_files();
            play(&mut p, 64);
        }
        // Long enough for every fade and for removed blocks to fall silent.
        for _ in 0..5 {
            play(&mut p, RATE as usize);
        }
        c.collect();

        let seen: Vec<_> = (c.blocks().iter())
            .map(|block| (block.id(), block.is_bypassed()))
            .collect();
        let playing: Vec<_> = (p.slots.iter())
            .map(|slot| (slot.id, slot.is_bypassed()))
            .collect();
        assert_eq!(seen, playing, "seed {seed}");
        assert!(p.slots.iter().all(|slot| slot.is_settled()));
        assert_eq!(c.order.len(), seen.len(), "seed {seed}");
        assert_eq!(c.effects_alive, seen.len(), "seed {seed}");

        let (mut fresh, mut reference) = engine_with_files(RATE, 64, &KINDS);
        fresh.load(&c.preset("x")).unwrap();
        fresh.set_output_gain(c.output_gain()).unwrap();
        fresh.wait_for_files().unwrap();
        reference.settle();
        play(&mut reference, RATE as usize);
        let (heard, expected) = (play(&mut p, 9600), play(&mut reference, 9600));
        for (x, y) in heard.iter().zip(&expected).skip(4800) {
            assert!((x - y).abs() < 1e-4, "seed {seed}: {x} instead of {y}");
        }
        audible += usize::from(expected.iter().any(|x| x.abs() > 0.01));
    }
    assert!(audible > 20, "only {audible} chains could be compared");
}

/// The audio thread must never see part of a change: a new block would be heard
/// in the wrong place until its order arrived.
#[test]
fn changes_arrive_whole() {
    let block = "\n[[blocks]]\neffect = \"gain\"";
    let text = format!("version = 1\nname = \"x\"{}", block.repeat(MAX_BLOCKS));
    let preset = Preset::from_toml(&text).unwrap();
    for _ in 0..50 {
        let (mut c, mut p) = engine(RATE, 64);
        let start = &Barrier::new(2);
        let commands = &mut p.commands;
        let first_seen = std::thread::scope(|scope| {
            let watcher = scope.spawn(move || {
                start.wait();
                loop {
                    match commands.slots() {
                        0 => std::hint::spin_loop(),
                        arrived => break arrived,
                    }
                }
            });
            start.wait();
            c.load(&preset).unwrap();
            watcher.join().unwrap()
        });
        assert_eq!(first_seen, 2 + MAX_BLOCKS);
    }
}

#[test]
fn bypassing_during_a_replacement_finishes_it() {
    let (mut c, mut p) = engine(RATE, 64);
    let id = c.insert("gain", 0).unwrap();
    play(&mut p, 4800);
    c.replace(id, "eq").unwrap();
    play(&mut p, 64);
    c.set_bypassed(id, true).unwrap();
    play(&mut p, 4800);
    c.collect();
    assert!(p.slots[0].is_settled());
    assert_eq!(c.effects_alive, 1);
}

#[test]
fn leftover_tails_are_limited_and_always_end() {
    let (mut c, mut p) = engine_with_files(RATE, 64, &KINDS);
    for _ in 0..3 * MAX_SLOTS {
        let id = c.insert("room", 0).unwrap();
        play(&mut p, 4800);
        c.remove(id).unwrap();
        play(&mut p, 4800);
    }
    // Four may ring; a few more may still be fading out.
    assert!(p.slots.len() <= 10, "{}", p.slots.len());
    play(&mut p, 25 * RATE as usize);
    c.collect();
    assert!(p.slots.is_empty() && c.order.is_empty());
}

#[test]
fn a_full_queue_refuses_changes_whole() {
    let (mut c, mut p) = engine(RATE, 64);
    let id = c.insert("gain", 0).unwrap();
    while c.set_param(id, "gain", -6.0).is_ok() {}
    assert_eq!(c.insert("gain", 0), Err(Error::Busy));
    assert_eq!(c.set_bypassed(id, true), Err(Error::Busy));
    assert_eq!(c.blocks().len(), 1);
    assert!(!c.blocks()[0].is_bypassed());
    play(&mut p, 64);
    for _ in 0..2 * MAX_EFFECTS {
        if c.replace(id, "eq").is_err() {
            break;
        }
    }
    assert!(c.effects_alive <= MAX_EFFECTS);
    play(&mut p, 4800);
    assert!(c.insert("gain", 0).is_ok());
}

#[test]
fn every_ringing_effect_is_known_or_not_yet_written() {
    // Guards against renaming an effect without updating the list: anything
    // that looks like a delay or reverb must ring out.
    for effect in effects() {
        let ringing = effect.id.contains("delay") || effect.id.contains("reverb");
        assert_eq!(crate::rings_out(effect), ringing, "{}", effect.id);
    }
}

#[test]
fn file_status_reads_well() {
    let failed = FileStatus::Failed("bad header".to_owned());
    assert_eq!(failed.to_string(), "cannot load file: bad header");
}
