//! Checks that need to see inside both halves.

use std::{path::Path, sync::Barrier};

use tonebench_dsp::{Descriptor, Effect, find_effect};

use crate::{
    Block, Controller, Error, FileKind, FileStatus, Lane, LoadError, MAX_BLOCKS, MAX_EFFECTS,
    MAX_SLOTS, Place, Preset, Processor, Side, engine, engine_with_files, slot::Slot,
};

const RATE: f32 = 48_000.0;

static CAPTURE: Descriptor = Descriptor {
    id: "capture",
    name: "Capture",
    kind: tonebench_dsp::Kind::Utility,
    about: "",
    inspired_by: None,
    params: &[],
    create: |_| unreachable!(),
};
static KINDS: [FileKind; 3] = [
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
    FileKind {
        descriptor: &Descriptor {
            id: "lag",
            ..CAPTURE
        },
        rings_out: false,
        load: load_lag,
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

/// Delays by a time that depends on the file's length, and says so.
struct Lag {
    memory: Vec<[f32; 2]>,
    position: usize,
}

impl Effect for Lag {
    fn set_param(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {
        self.memory.fill([0.0; 2]);
    }
    fn latency(&self) -> usize {
        self.memory.len()
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let late = std::mem::replace(&mut self.memory[self.position], [*l, *r]);
            [*l, *r] = late;
            self.position = (self.position + 1) % self.memory.len();
        }
    }
}

fn load_lag(path: &Path, _: f32) -> Result<Box<dyn Effect>, LoadError> {
    let length = path.metadata()?.len() as usize;
    Ok(Box::new(Lag {
        memory: vec![[0.0; 2]; 1 + length % 200],
        position: 0,
    }))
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

fn sine(sample: usize) -> f32 {
    (sample as f32 * 0.05).sin() * 0.3
}

fn play(processor: &mut Processor, samples: usize) -> Vec<f32> {
    let mut left: Vec<f32> = (0..samples).map(sine).collect();
    processor.process(&mut left.clone(), &mut left);
    left
}

fn random_place(c: &Controller, random: &mut Random) -> Place {
    let splits: Vec<_> = (c.blocks().iter())
        .filter(|block| block.effect().id == "split")
        .map(Block::id)
        .collect();
    let lane = match random.below(splits.len() + 1) {
        0 => Lane::Main,
        n => Lane::Branch(splits[n - 1], [Side::A, Side::B][random.below(2)]),
    };
    let index = random.below(6);
    Place { lane, index }
}

fn random_edit(c: &mut Controller, random: &mut Random, presets: &[Preset]) -> Result<(), Error> {
    let kinds = ["gain", "eq", "capture", "room", "split", "lag"];
    let files = ["Cargo.toml", "src/lib.rs", "src/slot.rs", "missing"];
    let index = random.below(16);
    let kind = kinds[random.below(6)];
    let Some(block) = c.blocks().get(index).cloned() else {
        return match random.below(8) {
            0 => c.load(&presets[random.below(presets.len())]),
            1 => c.set_output_gain(random.below(12) as f32 - 6.0),
            _ => c.insert(kind, random_place(c, random)).map(drop),
        };
    };
    let id = block.id();
    match random.below(13) {
        12 => c.set_stereo(id, random.below(2) == 0),
        0..3 => c.move_to(id, random_place(c, random)),
        3..5 => c.remove(id),
        5..7 => c.set_bypassed(id, random.below(2) == 0),
        7 => c.replace(id, kind),
        8..10 if block.takes_file() => c.set_file(id, Path::new(files[random.below(4)])),
        _ => {
            let params = block.effect().params;
            if params.is_empty() {
                return Ok(());
            }
            let spec = params[random.below(params.len())];
            let travel = random.below(101) as f32 / 100.0;
            c.set_param(id, spec.id, spec.from_travel(travel))
        }
    }
}

type Signal = [Vec<f32>; 2];

/// Plays the blocks of a lane the simplest way there is: each on its own, over
/// the whole signal. Returns how far the result lags behind.
fn play_lane(blocks: &[Block], lane: Lane, signal: &mut Signal) -> usize {
    let mut latency = 0;
    for block in blocks.iter().filter(|block| block.lane() == lane) {
        if block.effect().id == "split" {
            latency += play_split(blocks, block, signal);
            continue;
        }
        if !block.is_stereo() {
            join(signal);
        }
        if !block.is_bypassed() {
            let mut effect = match block.file().map(|file| (file.path(), file.status())) {
                Some((path, FileStatus::Ready)) if block.effect().id == "lag" => {
                    load_lag(path, RATE).unwrap()
                }
                Some((path, FileStatus::Ready)) => load(path, RATE).unwrap(),
                _ if block.takes_file() => continue,
                _ => (block.effect().create)(RATE),
            };
            for (index, value) in block.values().iter().enumerate() {
                effect.set_param(index, *value);
            }
            effect.reset();
            let [left, right] = signal;
            effect.process(left, right);
            latency += effect.latency();
            if !block.is_stereo() {
                join(signal);
            }
        }
    }
    latency
}

fn join([left, right]: &mut Signal) {
    for (l, r) in left.iter_mut().zip(right) {
        let mid = 0.5 * (*l + *r);
        (*l, *r) = (mid, mid);
    }
}

fn play_split(blocks: &[Block], split: &Block, signal: &mut Signal) -> usize {
    let mut other = signal.clone();
    let a = play_lane(blocks, Lane::Branch(split.id(), Side::A), signal);
    if split.is_bypassed() {
        return a;
    }
    let b = play_lane(blocks, Lane::Branch(split.id(), Side::B), &mut other);
    let &[level_a, level_b, pan_a, pan_b, invert_b] = split.values() else {
        panic!("a split has five parameters");
    };
    let gain = |level: f32, pan: f32, channel: usize| {
        let turned_away = if channel == 0 { pan } else { -pan };
        10.0_f32.powf(level / 20.0) * (1.0 - turned_away.max(0.0) / 100.0)
    };
    let sign = if invert_b < 0.5 { 1.0 } else { -1.0 };
    let latency = a.max(b);
    for (channel, (first, second)) in signal.iter_mut().zip(&other).enumerate() {
        let late = |x: &[f32], n: usize, lag| if n < lag { 0.0 } else { x[n - lag] };
        let mixed = (0..first.len()).map(|n| {
            gain(level_a, pan_a, channel) * late(first, n, latency - a)
                + sign * gain(level_b, pan_b, channel) * late(second, n, latency - b)
        });
        *first = mixed.collect();
    }
    latency
}

/// After any sequence of edits, at any moments, the processor must end up with
/// exactly the chain the player sees, and must sound like it.
#[test]
fn the_processor_always_catches_up_with_the_controller() {
    const DUAL: &str = "
        [[blocks]]
        effect = 'split'
        [[blocks.a]]
        effect = 'capture'
        file = { path = 'src/lib.rs' }
        [[blocks.b]]
        effect = 'split'
        [[blocks.b.a]]
        effect = 'lag'
        file = { path = 'src/slot.rs' }
        [[blocks.b.b]]
        effect = 'room'";
    let presets = ["", "[[blocks]]\neffect = 'gain'", DUAL]
        .map(|blocks| Preset::from_toml(&format!("version = 2\nname = 'x'\n{blocks}")).unwrap());
    let (mut audible, mut deep) = (0, 0);
    for seed in 1..=150 {
        let mut random = Random(0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed));
        let (mut c, mut p) = engine_with_files(RATE, 64, &KINDS);
        for _ in 0..random.below(300) {
            match random_edit(&mut c, &mut random, &presets) {
                Ok(())
                | Err(
                    Error::Busy
                    | Error::ChainFull
                    | Error::TooDeep
                    | Error::OwnLane
                    | Error::SplitReplaced,
                ) => {}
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
            .map(|block| {
                let is_stereo = block.is_stereo() || block.effect().id == "split";
                (block.id(), block.lane(), block.is_bypassed(), is_stereo)
            })
            .collect();
        let playing: Vec<_> = (p.slots.iter())
            .map(|slot| (slot.id, slot.lane, slot.is_bypassed(), slot.is_stereo()))
            .collect();

        assert_eq!(seen, playing, "seed {seed}");
        assert!(p.slots.iter().all(Slot::is_settled), "seed {seed}");
        assert_eq!(c.order.len(), seen.len(), "seed {seed}");
        assert_eq!(c.effects_alive, seen.len(), "seed {seed}");
        assert_eq!(c.orders_alive, 0, "seed {seed}");
        let split = |lane| {
            matches!(lane, Lane::Branch(id, _) if c.blocks().iter()
            .any(|b| b.id() == id && b.lane() != Lane::Main))
        };
        deep += usize::from(seen.iter().any(|(_, lane, ..)| split(*lane)));

        p.set_safety(false);
        let input: Vec<f32> = (0..2 * RATE as usize).map(sine).collect();
        let mut expected = [input.clone(), input.clone()];
        play_lane(c.blocks(), Lane::Main, &mut expected);
        let mut heard = [input.clone(), input];
        let [left, right] = &mut heard;
        p.process(left, right);
        let gain = 10.0_f32.powf(c.output_gain() / 20.0);
        let mut loudest = 0.0_f32;
        for (heard, expected) in heard.iter().zip(&expected) {
            for (x, y) in heard.iter().zip(expected).skip(RATE as usize) {
                let y = y * gain;
                assert!(
                    (x - y).abs() < 1e-4 * y.abs().max(1.0),
                    "seed {seed}: {x} instead of {y}"
                );
                loudest = loudest.max(y.abs());
            }
        }
        audible += usize::from(loudest > 0.01);
    }
    assert!(audible > 50, "only {audible} chains could be compared");
    assert!(deep > 30, "only {deep} chains had nested splits");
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
fn echoes_and_reverbs_ring_out_and_nothing_else_does() {
    let rings = |id| crate::rings_out(find_effect(id).unwrap());
    for id in ["delay", "ping_pong", "reverb", "hall", "parabola", "grotto"] {
        assert!(rings(id), "{id}");
    }
    for id in ["gain", "chorus", "cassette"] {
        assert!(!rings(id), "{id}");
    }
}

#[test]
fn file_status_reads_well() {
    let failed = FileStatus::Failed("bad header".to_owned());
    assert_eq!(failed.to_string(), "cannot load file: bad header");
}

#[test]
fn a_rotary_with_a_switch_gets_the_rate_it_had() {
    let text = "version = 3\nname = 'x'
        [[blocks]]
        effect = 'rotary'
        params = { fast = 1.0, depth = 40.0 }
        [[blocks]]
        effect = 'split'
        [[blocks.b]]
        effect = 'rotary'
        params = { fast = 0.0 }";
    let preset = Preset::from_toml(text).unwrap();
    let first = &preset.blocks[0].params;
    assert_eq!(first.get("fast"), None);
    assert_eq!([first["rate"], first["depth"]], [6.7, 40.0]);
    assert_eq!(preset.blocks[1].b[0].params["rate"], 0.8);
    // Its own rate is left alone.
    let again = Preset::from_toml(&preset.to_toml().unwrap()).unwrap();
    assert_eq!(again, preset);
}
