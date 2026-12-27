//! Tremolo from a gentle sine to a chop, with a harmonic blend.
//!
//! Original design. The LFO sine `s` is squared off by the saturator
//! `k*s / sqrt(1 + (k*s)^2)`, scaled to reach full depth for every `k`. The
//! largest `k` is set by a minimum edge time rather than by the sine, so a full
//! chop is equally crisp at any rate and never clicks.
//!
//! Harmonic tremolo, known from early 1960s valve amplifiers, splits the signal
//! at a crossover and modulates lows and highs in opposite directions. Here the
//! first-order bands sum exactly to the input, and the Harmonic control blends
//! the highs from moving with the lows to moving against them.

use std::f32::consts::TAU;

use super::{Controls, OnePole, linear, log};
use crate::lfo::Lfo;
use crate::{Descriptor, Effect, Kind, ParamSpec};

const PARAMS: [ParamSpec; 5] = [
    log("rate", "Rate", "Hz", [0.5, 4.5, 12.0]),
    linear("depth", "Depth", "%", [0.0, 60.0, 100.0]),
    linear("shape", "Shape", "%", [0.0, 25.0, 100.0]),
    linear("harmonic", "Harmonic", "%", [0.0, 0.0, 100.0]),
    linear("spread", "Spread", "deg", [0.0, 90.0, 180.0]),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "tremolo",
    name: "Tremolo",
    kind: Kind::Tremolo,
    about: "Makes the volume pulse, from soft and round to choppy.",
    inspired_by: None,
    params: &PARAMS,
    create: |rate| Box::new(Tremolo::new(rate)),
};

const CROSSOVER_HZ: f32 = 700.0;
/// Time constant of the steepest edge.
const EDGE_SECONDS: f32 = 0.0015;
/// Saturator drive that leaves the LFO practically a sine.
const SMOOTH_DRIVE: f32 = 0.3;

#[derive(Debug)]
struct Tremolo {
    sample_rate: f32,
    controls: Controls<{ PARAMS.len() }>,
    lfo: Lfo,
    crossover: f32,
    low_bands: [OnePole; 2],
    rate: f32,
    drive: f32,
    /// Makes the shaped LFO peak at exactly one.
    normalize: f32,
    /// Average gain and swing around it, including make-up.
    middle: f32,
    swing: f32,
    /// Swing of the highs relative to the lows, from 1 to -1.
    high_direction: f32,
    /// Right LFO lead in cycles.
    spread: f32,
}

impl Tremolo {
    fn new(sample_rate: f32) -> Self {
        Self {
            sample_rate,
            controls: Controls::new(&PARAMS, sample_rate),
            lfo: Lfo::default(),
            crossover: OnePole::coefficient(CROSSOVER_HZ, sample_rate),
            low_bands: Default::default(),
            rate: 0.0,
            drive: 0.0,
            normalize: 0.0,
            middle: 1.0,
            swing: 0.0,
            high_direction: 1.0,
            spread: 0.0,
        }
    }

    fn update(&mut self, [rate, depth, shape, harmonic, spread]: [f32; PARAMS.len()]) {
        self.rate = rate;
        let max_drive = (TAU * rate * EDGE_SECONDS).recip();
        self.drive = SMOOTH_DRIVE * (max_drive / SMOOTH_DRIVE).powf(shape * 0.01);
        let square = self.drive * self.drive;
        self.normalize = (1.0 + square).sqrt() / self.drive;

        // The ear counts in decibels, and an amp evens out small changes. So half of
        // the depth takes away 12 dB, and all of it everything.
        let trough = (1.0 - depth * 0.01).powi(2);
        let half = 0.5 * (1.0 - trough);
        // Mean square of the shaped LFO, integrated over a cycle.
        let lfo_power = self.normalize * self.normalize * (1.0 - (1.0 + square).sqrt().recip());
        let power = (1.0 - half) * (1.0 - half) + half * half * lfo_power;
        // Loudness follows peaks as well as power, so make up most of the loss in dB.
        let make_up = power.powf(-0.35);
        self.middle = (1.0 - half) * make_up;
        self.swing = half * make_up;
        self.high_direction = 1.0 - harmonic * 0.02;
        self.spread = spread / 360.0;
    }
}

impl Effect for Tremolo {
    fn set_param(&mut self, index: usize, value: f32) {
        self.controls.set(index, value);
    }

    fn reset(&mut self) {
        self.controls.snap();
        self.lfo = Lfo::default();
        self.low_bands = Default::default();
    }

    fn is_whole_on_the_left(&self) -> bool {
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right) {
            if let Some(values) = self.controls.tick() {
                self.update(values);
            }
            self.lfo.tick(self.rate, self.sample_rate);
            for ((x, low_band), offset) in [l, r]
                .into_iter()
                .zip(&mut self.low_bands)
                .zip([0.0, self.spread])
            {
                let driven = self.drive * self.lfo.sine(offset);
                let lfo = self.normalize * driven / (1.0 + driven * driven).sqrt();
                let low = low_band.low_pass(self.crossover, *x);
                let high = *x - low;
                *x = self.middle * *x + self.swing * lfo * (low + self.high_direction * high);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PARAMS;
    use crate::modulation::testing::{RATE, build, run};

    /// Gain over time of the lowest and the highest frequencies.
    fn gains(settings: &[(&str, f32)]) -> (Vec<f32>, Vec<f32>) {
        let steady = vec![1.0; 96_000];
        let alternating: Vec<f32> = (0..96_000).map(|n| 1.0 - (n % 2) as f32 * 2.0).collect();
        let (low, _) = run(&mut *build("tremolo", settings), &steady);
        let (high, _) = run(&mut *build("tremolo", settings), &alternating);
        let high = high.iter().zip(&alternating).map(|(y, x)| y * x);
        // The first samples settle the crossover.
        (low[1000..].to_vec(), high.skip(1000).collect())
    }

    fn range(gain: &[f32]) -> (f32, f32) {
        let min = gain.iter().copied().fold(f32::MAX, f32::min);
        (min, gain.iter().copied().fold(f32::MIN, f32::max))
    }

    #[test]
    fn depth_sets_the_trough_for_every_shape() {
        for shape in [0.0, 50.0, 100.0] {
            let (gain, _) = gains(&[("depth", 100.0), ("shape", shape)]);
            assert!(range(&gain).0.abs() < 1e-3);
            let (gain, _) = gains(&[("depth", 50.0), ("shape", shape)]);
            let (min, max) = range(&gain);
            assert!((min / max - 0.25).abs() < 1e-3);
        }
    }

    #[test]
    fn full_chop_is_steep_but_never_a_click_at_any_rate() {
        for rate in [PARAMS[0].min, 4.0, PARAMS[0].max] {
            let (gain, _) = gains(&[("depth", 100.0), ("shape", 100.0), ("rate", rate)]);
            let (_, max) = range(&gain);
            let steepest = gain
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max);
            let milliseconds = max / steepest / RATE * 1000.0;
            assert!((2.5..4.0).contains(&milliseconds), "{rate}: {milliseconds}");
        }
    }

    #[test]
    fn harmonic_moves_highs_against_lows() {
        let correlation = |(low, high): (Vec<f32>, Vec<f32>)| {
            let (min, max) = range(&low);
            let middle = 0.5 * (min + max);
            let pairs = low.iter().zip(&high);
            pairs.map(|(l, h)| (l - middle) * (h - middle)).sum::<f32>()
        };
        assert!(correlation(gains(&[])) > 100.0);
        assert!(correlation(gains(&[("harmonic", 100.0)])) < -100.0);
    }
}
