//! Speaker cabinets as impulse responses.
//!
//! A mono response is applied to both sides; a stereo one filters each side
//! with its own channel. While left and right are identical, as they are after
//! a capture, a mono response is computed only once.

use std::{f32::consts::FRAC_1_SQRT_2, path::Path};

use tonebench_dsp::{
    Coefficients, Descriptor, Effect, Kind, ParamSpec, Ramp, Svf, Taper, db_to_gain,
};

use crate::{Error, PassThrough, check_rate, convolver::Convolver, read_file, wav};

const LEVEL: usize = 0;
const MIX: usize = 1;
const LOW_CUT: usize = 2;
const HIGH_CUT: usize = 3;

const PARAMS: [ParamSpec; 4] = [
    ParamSpec {
        id: "level",
        name: "Level",
        unit: "dB",
        min: -24.0,
        max: 24.0,
        default: 0.0,
        taper: Taper::Linear,
    },
    ParamSpec {
        id: "mix",
        name: "Mix",
        unit: "%",
        min: 0.0,
        max: 100.0,
        default: 100.0,
        taper: Taper::Linear,
    },
    ParamSpec {
        id: "low_cut",
        name: "Low Cut",
        unit: "Hz",
        min: 20.0,
        max: 500.0,
        default: 20.0,
        taper: Taper::Log,
    },
    ParamSpec {
        id: "high_cut",
        name: "High Cut",
        unit: "Hz",
        min: 1500.0,
        max: 20_000.0,
        default: 20_000.0,
        taper: Taper::Log,
    },
];

pub(crate) const DESCRIPTOR: Descriptor = Descriptor {
    id: "cab",
    name: "Cabinet IR",
    kind: Kind::Amp,
    about: "Plays the sound of a speaker cabinet and microphone from a .wav impulse response. Goes after an amp.",
    inspired_by: None,
    params: &PARAMS,
    create: |_| Box::new(PassThrough),
};

/// Largest slice processed at once.
const SLICE: usize = 64;
/// Samples between filter updates while a cut is moving.
const CONTROL_INTERVAL: u32 = 16;

/// Loads a WAV impulse response to run at `sample_rate`.
///
/// Only the first second is used. The level is normalised so that swapping
/// cabinets changes the tone and not the volume.
///
/// # Errors
///
/// Fails if the file is unreadable, silent, or not a mono or stereo WAV file.
pub fn load_cab(path: &Path, sample_rate: f32) -> Result<Box<dyn Effect>, Error> {
    let rate = check_rate(f64::from(sample_rate))?;
    let mut responses = wav::read(&read_file(path)?, rate)?;
    normalize(&mut responses, rate as f32);
    Ok(Box::new(Cab::new(&responses, rate as f32)))
}

/// Scales the response to unity average power gain from 80 Hz to 5 kHz, with
/// every octave counting equally. That is where a guitar cabinet lives, and
/// unlike a peak or energy measure it ignores the recording's sample rate and
/// bandwidth. Stereo channels keep their balance.
fn normalize(responses: &mut [Vec<f32>], rate: f32) {
    const POINTS: usize = 96;
    let count = responses.len() as f64;
    let mut power = 0.0;
    for ir in &*responses {
        for point in 0..POINTS {
            let hz = 80.0 * (5000.0_f64 / 80.0).powf(point as f64 / (POINTS - 1) as f64);
            power += power_at(ir, std::f64::consts::TAU * hz / f64::from(rate));
        }
    }
    let band = power / POINTS as f64 / count;
    let energy: f64 = responses
        .iter()
        .flatten()
        .map(|x| f64::from(*x).powi(2))
        .sum();
    // A response with next to nothing in that band is not boosted without limit.
    let gain = band.max(0.01 * energy / count).sqrt().recip() as f32;
    responses.iter_mut().flatten().for_each(|x| *x *= gain);
}

/// Squared magnitude of the frequency response at `w` radians per sample.
fn power_at(ir: &[f32], w: f64) -> f64 {
    let (sin, cos) = w.sin_cos();
    let (mut re, mut im) = (0.0, 0.0);
    // Horner's rule around the unit circle.
    for x in ir.iter().rev() {
        (re, im) = (re * cos + im * sin + f64::from(*x), im * cos - re * sin);
    }
    re * re + im * im
}

struct Cab {
    rate: f32,
    convolvers: [Convolver; 2],
    stereo: bool,
    /// Both sides have the same state, and only the first is kept up to date.
    linked: bool,
    /// Latest samples for which both sides had the same input.
    same: usize,
    level: Ramp,
    mix: Ramp,
    /// Low and high cut as natural logarithms of Hz.
    cuts: [Ramp; 2],
    filters: [Coefficients; 2],
    state: [[Svf; 2]; 2],
    until_update: u32,
}

impl Cab {
    fn new(responses: &[Vec<f32>], rate: f32) -> Self {
        let first = &responses[0];
        let second = responses.get(1).unwrap_or(first);
        let stereo = first != second;
        let samples = (rate * 0.02) as u32;
        let cut = |index: usize| Ramp::new(PARAMS[index].default.ln(), samples / CONTROL_INTERVAL);
        let mut cab = Self {
            rate,
            convolvers: [Convolver::new(first), Convolver::new(second)],
            stereo,
            linked: !stereo,
            same: 0,
            level: Ramp::new(1.0, samples),
            mix: Ramp::new(1.0, samples),
            cuts: [cut(LOW_CUT), cut(HIGH_CUT)],
            filters: Default::default(),
            state: Default::default(),
            until_update: 0,
        };
        cab.update_filters();
        cab
    }

    fn update_filters(&mut self) {
        let [low, high] = self.cuts.map(|cut| cut.value().exp());
        self.filters = [
            Coefficients::high_pass(low, FRAC_1_SQRT_2, self.rate),
            Coefficients::low_pass(high, FRAC_1_SQRT_2, self.rate),
        ];
    }

    fn convolve(&mut self, left: &mut [f32], right: &mut [f32]) {
        let same = !self.stereo && left == right;
        let [first, second] = &mut self.convolvers;
        if self.linked && !same {
            second.copy_state(first);
            self.linked = false;
        }
        first.process(left);
        if self.linked {
            right.copy_from_slice(left);
            return;
        }
        second.process(right);
        self.same = if same { self.same + left.len() } else { 0 };
        self.linked = self.same > first.memory();
    }
}

impl Effect for Cab {
    fn set_param(&mut self, index: usize, value: f32) {
        match index {
            LEVEL => self.level.set(db_to_gain(value)),
            MIX => self.mix.set(value / 100.0),
            LOW_CUT => self.cuts[0].set(value.ln()),
            HIGH_CUT => self.cuts[1].set(value.ln()),
            _ => {}
        }
    }

    fn reset(&mut self) {
        self.convolvers.iter_mut().for_each(Convolver::reset);
        self.linked = !self.stereo;
        self.same = 0;
        self.level.snap();
        self.mix.snap();
        self.cuts.iter_mut().for_each(Ramp::snap);
        self.state = Default::default();
        self.until_update = 0;
        self.update_filters();
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (left, right) in left.chunks_mut(SLICE).zip(right.chunks_mut(SLICE)) {
            let mut wet = [[0.0; SLICE]; 2];
            let [wet_left, wet_right] = &mut wet;
            let wet_left = &mut wet_left[..left.len()];
            let wet_right = &mut wet_right[..right.len()];
            wet_left.copy_from_slice(left);
            wet_right.copy_from_slice(right);
            self.convolve(wet_left, wet_right);

            for (i, (l, r)) in left.iter_mut().zip(right).enumerate() {
                if self.until_update == 0 {
                    self.until_update = CONTROL_INTERVAL;
                    if self.cuts.iter().any(|cut| !cut.is_settled()) {
                        self.cuts.iter_mut().for_each(|cut| {
                            cut.tick();
                        });
                        self.update_filters();
                    }
                }
                self.until_update -= 1;
                let (mix, level) = (self.mix.tick(), self.level.tick());
                for ((dry, wet), state) in [l, r].into_iter().zip(&wet).zip(&mut self.state) {
                    let [low, high] = state;
                    let wet = high.tick(&self.filters[1], low.tick(&self.filters[0], wet[i]));
                    *dry = level * (*dry + mix * (wet - *dry));
                }
            }
        }
    }
}
