//! A test rig, and effects that are loaded from small text files.

#![allow(dead_code, clippy::unwrap_used)]

use std::{path::Path, path::PathBuf, time::Duration};

use assert_no_alloc::{AllocDisabler, assert_no_alloc};
use tonebench_dsp::{Descriptor, Effect, ParamSpec, Taper};
use tonebench_engine::{
    BlockId, Controller, FileKind, Lane, LoadError, Place, Processor, engine_with_files,
};

// Aborts the test if the closure given to `assert_no_alloc` allocates or frees.
#[global_allocator]
static ALLOCATOR: AllocDisabler = AllocDisabler;

pub const RATE: f32 = 48_000.0;
/// Time between the test echo's repeats.
pub const ECHO: usize = 4800;

const PARAMS: &[ParamSpec] = &[ParamSpec {
    id: "level",
    name: "Level",
    unit: "",
    min: 0.0,
    max: 1.0,
    default: 1.0,
    taper: Taper::Linear,
}];

static CAPTURE: Descriptor = Descriptor {
    id: "capture",
    name: "Capture",
    kind: tonebench_dsp::Kind::Utility,
    about: "",
    inspired_by: None,
    params: PARAMS,
    create: |_| unreachable!("blocks without a file must not call this"),
};
static ROOM: Descriptor = Descriptor {
    id: "room",
    ..CAPTURE
};

/// `capture` stops dead when bypassed, `room` rings out.
pub static KINDS: [FileKind; 2] = [
    FileKind {
        descriptor: &CAPTURE,
        rings_out: false,
        load,
    },
    FileKind {
        descriptor: &ROOM,
        rings_out: true,
        load,
    },
];

/// Understands `gain X`, `slow X`, `fuzz GAIN`, `echo FEEDBACK`, `lag SAMPLES`, `bomb` and `panic`.
fn load(path: &Path, _: f32) -> Result<Box<dyn Effect>, LoadError> {
    let text = std::fs::read_to_string(path)?;
    let (name, value) = text.split_once(' ').unwrap_or((&text, "0"));
    let value: f32 = value.parse()?;
    match name {
        "gain" => Ok(Box::new(Gain(value, 1.0))),
        "slow" => {
            std::thread::sleep(Duration::from_millis(150));
            Ok(Box::new(Gain(value, 1.0)))
        }
        "echo" => Ok(Box::new(Echo {
            feedback: value,
            memory: vec![[0.0; 2]; ECHO],
            position: 0,
        })),
        "lag" => Ok(Box::new(Lag(vec![[0.0; 2]; value as usize], 0))),
        "fuzz" => Ok(Box::new(Fuzz(value))),
        "bomb" => Ok(Box::new(Bomb(false))),
        "panic" => panic!("expected by a test"),
        _ => Err(format!("`{name}` is not a capture").into()),
    }
}

struct Gain(f32, f32);

impl Effect for Gain {
    fn set_param(&mut self, _: usize, value: f32) {
        self.1 = value;
    }
    fn reset(&mut self) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for x in left.iter_mut().chain(right) {
            *x *= self.0 * self.1;
        }
    }
}

struct Fuzz(f32);

impl Effect for Fuzz {
    fn set_param(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {}
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for x in left.iter_mut().chain(right) {
            *x = 0.25 * (*x * self.0).tanh();
        }
    }
}

struct Echo {
    feedback: f32,
    memory: Vec<[f32; 2]>,
    position: usize,
}

impl Effect for Echo {
    fn set_param(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {
        self.memory.fill([0.0; 2]);
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            let [el, er] = self.memory[self.position];
            self.memory[self.position] = [*l + el * self.feedback, *r + er * self.feedback];
            self.position = (self.position + 1) % ECHO;
            (*l, *r) = (*l + el, *r + er);
        }
    }
}

/// Delays, and reports it as latency.
struct Lag(Vec<[f32; 2]>, usize);

impl Effect for Lag {
    fn set_param(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {
        self.0.fill([0.0; 2]);
    }
    fn latency(&self) -> usize {
        self.0.len()
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            [*l, *r] = std::mem::replace(&mut self.0[self.1], [*l, *r]);
            self.1 = (self.1 + 1) % self.0.len();
        }
    }
}

/// Outputs invalid numbers from the first loud sample until it is reset.
struct Bomb(bool);

impl Effect for Bomb {
    fn set_param(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {
        self.0 = false;
    }
    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.0 |= left.iter().any(|x| x.abs() > 0.9);
        if self.0 {
            left.fill(f32::NAN);
            right.fill(f32::NAN);
        }
    }
}

/// Runs a low sine through the engine and records the output.
pub struct Rig {
    pub controller: Controller,
    pub processor: Processor,
    pub time: usize,
    /// Peak of the sine.
    pub amplitude: f32,
    pub output: Vec<f32>,
}

impl Rig {
    pub fn new() -> Self {
        let (controller, processor) = engine_with_files(RATE, 64, &KINDS);
        Self {
            controller,
            processor,
            time: 0,
            amplitude: 0.25,
            output: Vec::new(),
        }
    }

    pub fn run(&mut self, samples: usize) {
        for _ in 0..samples.div_ceil(100) {
            let mut left = [0.0; 100];
            for x in &mut left {
                *x = self.amplitude
                    * (std::f32::consts::TAU * 100.0 * self.time as f32 / RATE).sin();
                self.time = (self.time + 1) % RATE as usize;
            }
            let mut right = left;
            let processor = &mut self.processor;
            assert_no_alloc(|| processor.process(&mut left, &mut right));
            assert_eq!(left, right);
            self.output.extend_from_slice(&left);
        }
    }

    pub fn add(&mut self, effect: &str, params: &[(&str, f32)]) -> BlockId {
        self.add_to(Lane::Main, effect, params)
    }

    /// Adds a block at the end of a lane.
    pub fn add_to(&mut self, lane: Lane, effect: &str, params: &[(&str, f32)]) -> BlockId {
        let index = usize::MAX;
        let id = self
            .controller
            .insert(effect, Place { lane, index })
            .unwrap();
        for (param, value) in params {
            self.controller.set_param(id, param, *value).unwrap();
        }
        id
    }

    pub fn add_file(&mut self, effect: &str, path: &Path) -> BlockId {
        self.add_file_to(Lane::Main, effect, path)
    }

    pub fn add_file_to(&mut self, lane: Lane, effect: &str, path: &Path) -> BlockId {
        let id = self.add_to(lane, effect, &[]);
        self.controller.set_file(id, path).unwrap();
        self.controller.wait_for_files().unwrap();
        id
    }

    /// Largest jump between neighbouring samples since `from`.
    pub fn largest_step(&self, from: usize) -> f32 {
        self.output[from..]
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max)
    }

    /// Highest of the last samples.
    pub fn peak(&self, last: usize) -> f32 {
        self.output[self.output.len() - last..]
            .iter()
            .fold(0.0, |peak, x| peak.max(x.abs()))
    }
}

/// A new directory, removed when the test ends.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("tonebench-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }

    pub fn file(&self, name: &str, text: &str) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
