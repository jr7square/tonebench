//! Measurements shared by tests.

use std::f64::consts::TAU;

use crate::{Coefficients, Effect, Svf, find_effect};

pub(crate) fn db(ratio: f32) -> f32 {
    20.0 * ratio.max(1e-12).log10()
}

pub(crate) fn sine(hz: f32, amplitude: f32, rate: f32, len: usize) -> Vec<f32> {
    let step = TAU * f64::from(hz) / f64::from(rate);
    (0..len)
        .map(|n| (step * n as f64).sin() as f32 * amplitude)
        .collect()
}

/// White noise in `-amplitude..amplitude`.
pub(crate) fn noise(amplitude: f32, len: usize) -> Vec<f32> {
    let mut seed = 1_u32;
    (0..len)
        .map(|_| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((seed >> 16) as f32 / 32_768.0 - 1.0) * amplitude
        })
        .collect()
}

/// A plucked string: harmonics that die away faster the higher they are.
pub(crate) fn pluck(hz: f32, peak: f32, decay_seconds: f32, rate: f32, len: usize) -> Vec<f32> {
    let mut out = vec![0.0_f32; len];
    for h in 1..=12_u8 {
        let h = f32::from(h);
        if h * hz > rate * 0.45 {
            break;
        }
        // Amplitudes of a string plucked at about a fifth of its length.
        let amplitude = (h * 0.6).sin() / (h * h) * 3.0;
        let decay = (-(0.7 + 0.3 * h) / (decay_seconds * rate)).exp();
        let mut envelope = amplitude;
        for (out, s) in out.iter_mut().zip(sine(h * hz, 1.0, rate, len)) {
            *out += envelope * s;
            envelope *= decay;
        }
    }
    let max = out.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
    out.iter_mut().for_each(|x| *x *= peak / max);
    out
}

/// A strummed power chord at a typical instrument level, for loudness.
pub(crate) fn chord(peak: f32, rate: f32) -> Vec<f32> {
    let len = (rate * 1.5) as usize;
    let notes = [110.0, 164.8, 220.0].map(|hz| pluck(hz, peak / 2.0, 1.0, rate, len));
    (0..len).map(|i| notes.iter().map(|n| n[i]).sum()).collect()
}

/// How much louder an effect makes a guitar that is played normally, in dB. Real
/// notes, recorded straight from a guitar, are about this loud when their peaks are
/// between -9 and -16 dB (EGFxSet, zenodo.org/records/7044411). Distortion evens out
/// levels, so against a louder input a pedal would seem quieter than it is.
pub(crate) fn boost(id: &str, settings: &[(&str, f32)]) -> f32 {
    const RATE: f32 = 48_000.0;
    // A chord, then a tune further up, for pedals that favour some notes.
    let mut input = chord(0.13, RATE);
    for hz in [293.7, 392.0, 587.3, 659.3] {
        input.extend(pluck(hz, 0.13, 0.6, RATE, 16_000));
    }
    let output = run(&mut *effect(id, RATE, settings), &input);
    let change = loudness(&output, RATE) - loudness(&input, RATE);
    println!("{id}: {change:.1} dB");
    change
}

/// What [`boost`] may be at the default settings: the pedal can be heard, but does
/// not jump out.
pub(crate) const NORMAL: std::ops::Range<f32> = -2.5..4.0;

/// Creates an effect with parameters set by identifier, already settled.
pub(crate) fn effect(id: &str, rate: f32, settings: &[(&str, f32)]) -> Box<dyn Effect> {
    let descriptor = find_effect(id).expect("effect exists");
    let mut fx = (descriptor.create)(rate);
    for (name, value) in settings {
        let index = descriptor.params.iter().position(|p| p.id == *name);
        fx.set_param(index.expect("parameter exists"), *value);
    }
    fx.reset();
    fx
}

/// Left output for the same signal on both inputs.
pub(crate) fn run(fx: &mut dyn Effect, input: &[f32]) -> Vec<f32> {
    let (mut left, mut right) = (input.to_vec(), input.to_vec());
    fx.process(&mut left, &mut right);
    left
}

/// Blackman-Harris window; sidelobes are below -92 dB.
fn window(n: usize, len: usize) -> f64 {
    let t = TAU * n as f64 / len as f64;
    0.35875 - 0.48829 * t.cos() + 0.14128 * (2.0 * t).cos() - 0.01168 * (3.0 * t).cos()
}

/// Amplitude of one sine component, measured over the second half.
pub(crate) fn tone_level(signal: &[f32], hz: f32, rate: f32) -> f32 {
    let signal = &signal[signal.len() / 2..];
    let step = TAU * f64::from(hz) / f64::from(rate);
    let (mut re, mut im, mut sum) = (0.0, 0.0, 0.0);
    for (n, x) in signal.iter().enumerate() {
        let w = window(n, signal.len());
        let (s, c) = (step * n as f64).sin_cos();
        re += w * f64::from(*x) * c;
        im += w * f64::from(*x) * s;
        sum += w;
    }
    (2.0 * re.hypot(im) / sum) as f32
}

/// Level in dB, relative to the fundamental, of the strongest component up to
/// 20 kHz that is not a harmonic of `hz`. Uses the last 32768 samples.
pub(crate) fn alias_level(signal: &[f32], hz: f32, rate: f32) -> f32 {
    const LEN: usize = 32_768;
    let signal = &signal[signal.len() - LEN..];
    let mut bins: Vec<(f64, f64)> = signal
        .iter()
        .enumerate()
        .map(|(n, x)| (f64::from(*x) * window(n, LEN), 0.0))
        .collect();
    fft(&mut bins);
    let power = |i: usize| bins[i].0.powi(2) + bins[i].1.powi(2);
    let spacing = f64::from(hz) * LEN as f64 / f64::from(rate);
    let nearest = |i: usize| (i as f64 - (i as f64 / spacing).round() * spacing).abs();
    let limit = (20_000.0 / rate * LEN as f32) as usize;
    let fundamental = (0..limit)
        .filter(|i| (*i as f64 - spacing).abs() < 2.0)
        .map(power)
        .fold(0.0, f64::max);
    let alias = (0..limit)
        .filter(|i| nearest(*i) > 5.0)
        .map(power)
        .fold(0.0, f64::max);
    (10.0 * (alias / fundamental).log10()) as f32
}

/// In-place radix-2 transform.
fn fft(x: &mut [(f64, f64)]) {
    let len = x.len();
    let bits = len.trailing_zeros();
    for i in 0..len {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            x.swap(i, j);
        }
    }
    let mut size = 2;
    while size <= len {
        for k in 0..size / 2 {
            let (s, c) = (-TAU * k as f64 / size as f64).sin_cos();
            for a in (k..len).step_by(size) {
                let b = a + size / 2;
                let t = (x[b].0 * c - x[b].1 * s, x[b].0 * s + x[b].1 * c);
                x[b] = (x[a].0 - t.0, x[a].1 - t.1);
                x[a] = (x[a].0 + t.0, x[a].1 + t.1);
            }
        }
        size *= 2;
    }
}

/// Perceived level in dB: mean square after the K-weighting filters of ITU-R
/// BS.1770 (approximated with our own shelves).
pub(crate) fn loudness(signal: &[f32], rate: f32) -> f32 {
    let shelf = Coefficients::high_shelf(1680.0, 0.71, 4.0, rate);
    let cut = Coefficients::high_pass(38.0, 0.5, rate);
    let (mut a, mut b) = (Svf::default(), Svf::default());
    let sum: f32 = signal
        .iter()
        .map(|x| b.tick(&cut, a.tick(&shelf, *x)).powi(2))
        .sum();
    10.0 * (sum / signal.len() as f32).max(1e-20).log10()
}

/// Sweeps each parameter over its range in the coarse steps a mouse produces,
/// while a low note plays. Returns the worst level above about 3 kHz, where
/// zipper noise would be, in dB relative to the output.
pub(crate) fn roughness_while_moving(id: &str, amplitude: f32) -> f32 {
    let params = find_effect(id).expect("effect exists").params;
    (0..params.len())
        .map(|index| {
            let [treble, all] = treble_while(id, &[], index, amplitude, |step| step as f32 / 30.0);
            db(treble / all)
        })
        .fold(f32::MIN, f32::max)
}

/// The peak above about 3 kHz, and that of everything, while a low note plays and
/// a parameter goes where `travel` says, in forty steps.
pub(crate) fn treble_while(
    id: &str,
    settings: &[(&str, f32)],
    index: usize,
    amplitude: f32,
    travel: impl Fn(usize) -> f32,
) -> [f32; 2] {
    const STEP: usize = 800;
    let rate = 48_000.0;
    let param = &find_effect(id).expect("effect exists").params[index];
    let input = sine(220.0, amplitude, rate, 40 * STEP);
    let cut = Coefficients::high_pass(3000.0, 0.7, rate);
    let peak = |x: &[f32]| x.iter().fold(0.0_f32, |m, x| m.max(x.abs()));
    let start = (param.id, param.from_travel(travel(0)));
    let mut fx = effect(id, rate, &[settings, &[start]].concat());
    let mut output = Vec::new();
    for (i, block) in input.chunks(STEP).enumerate() {
        fx.set_param(index, param.from_travel(travel(i)));
        output.extend(run(&mut *fx, block));
    }
    let mut filters = [Svf::default(); 4];
    let treble: Vec<f32> = output
        .iter()
        .map(|x| filters.iter_mut().fold(*x, |x, f| f.tick(&cut, x)))
        .collect();
    // Skips the onset of the note itself.
    [peak(&treble[STEP..]), peak(&output)]
}
