//! Signals and measurements shared by the modulation tests.

use std::f32::consts::TAU;

use crate::{Coefficients, Effect, Svf, find_effect};

pub(super) const RATE: f32 = 48_000.0;

/// Creates an effect with some parameters changed and nothing left to smooth.
pub(super) fn build(id: &str, settings: &[(&str, f32)]) -> Box<dyn Effect> {
    let mut fx = (find_effect(id).unwrap().create)(RATE);
    for &(param, value) in settings {
        fx.set_param(index(id, param), value);
    }
    fx.reset();
    fx
}

pub(super) fn index(id: &str, param: &str) -> usize {
    let params = find_effect(id).unwrap().params;
    params.iter().position(|p| p.id == param).unwrap()
}

/// Runs a mono signal through and returns both channels.
pub(super) fn run(fx: &mut dyn Effect, input: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    fx.process(&mut left, &mut right);
    (left, right)
}

pub(super) fn sine(hz: f32, samples: usize) -> Vec<f32> {
    (0..samples)
        .map(|n| (f64::from(hz) * n as f64 / f64::from(RATE)).fract() as f32)
        .map(|cycle| (TAU * cycle).sin())
        .collect()
}

/// Amplitude of the `hz` component, which needs a whole number of cycles.
pub(super) fn amplitude(signal: &[f32], hz: f32) -> f32 {
    let (mut re, mut im) = (0.0_f64, 0.0_f64);
    for (n, x) in signal.iter().enumerate() {
        let angle = std::f64::consts::TAU * f64::from(hz) * n as f64 / f64::from(RATE);
        re += f64::from(*x) * angle.cos();
        im += f64::from(*x) * angle.sin();
    }
    (re.hypot(im) * 2.0 / signal.len() as f64) as f32
}

/// Gain in dB of the left channel at `hz`, once settled.
pub(super) fn gain_db(fx: &mut dyn Effect, hz: f32) -> f32 {
    let (left, _) = run(fx, &sine(hz, 48_000));
    20.0 * amplitude(&left[24_000..], hz).max(1e-9).log10()
}

pub(super) fn rms_db(signal: &[f32]) -> f32 {
    let power: f64 = signal.iter().map(|x| f64::from(*x).powi(2)).sum();
    (10.0 * (power / signal.len() as f64).max(1e-30).log10()) as f32
}

/// Eight seconds of plucked open strings peaking near -12 dBFS (Karplus and
/// Strong, 1983).
pub(super) fn guitar() -> Vec<f32> {
    let mut output = vec![0.0; 8 * RATE as usize];
    let mut seed = 1_u32;
    for (note, hz) in [82.4, 110.0, 146.8, 196.0, 246.9, 329.6, 123.5, 164.8]
        .into_iter()
        .enumerate()
    {
        let mut string: Vec<f32> = (0..(RATE / hz) as usize)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 16) as f32 / 32_768.0 - 1.0
            })
            .collect();
        // A finger is softer than white noise.
        for _ in 0..4 {
            for i in 1..string.len() {
                string[i] = 0.5 * (string[i] + string[i - 1]);
            }
        }
        let start = note * RATE as usize;
        for (n, out) in output[start..].iter_mut().take(72_000).enumerate() {
            let i = n % string.len();
            *out += string[i] * 0.4;
            string[i] = 0.498 * (string[i] + string[(i + 1) % string.len()]);
        }
    }
    output
}

/// Average of two channels, as a mono speaker would play them.
pub(super) fn mono(left: &[f32], right: &[f32]) -> Vec<f32> {
    left.iter().zip(right).map(|(l, r)| 0.5 * (l + r)).collect()
}

/// Passes a signal through several copies of a filter, for a steep slope.
pub(super) fn filter(signal: &[f32], coefficients: &Coefficients, copies: usize) -> Vec<f32> {
    let mut states = vec![Svf::default(); copies];
    signal
        .iter()
        .map(|x| states.iter_mut().fold(*x, |x, s| s.tick(coefficients, x)))
        .collect()
}
