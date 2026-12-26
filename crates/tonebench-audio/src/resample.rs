//! Reads a signal between its samples, to play it at another rate.
//!
//! A windowed sinc, tabulated at fine steps between two samples and interpolated
//! linearly from there; see Smith, "Digital Audio Resampling Home Page", CCRMA.

use std::f64::consts::PI;

/// Tabulated positions between two samples.
const STEPS: usize = 256;
/// Samples used on either side at equal rates.
const REACH: f64 = 16.0;
/// Kaiser window shape, for about 80 dB of rejection.
const BETA: f64 = 8.0;
/// Share of the lower of both bandwidths that is kept.
const CUTOFF: f64 = 0.96;

pub(crate) struct Kernel {
    /// One row of `2 * reach` weights for each step, and one for the next sample.
    weights: Vec<f32>,
    reach: usize,
}

impl Kernel {
    /// For reading `ratio` input samples per output sample.
    pub(crate) fn new(ratio: f64) -> Self {
        // Going down, what the lower rate cannot hold has to be filtered out.
        let widen = ratio.max(1.0);
        let reach = (REACH * widen).ceil() as usize;
        let cutoff = CUTOFF / widen;
        let mut weights = Vec::with_capacity((STEPS + 1) * 2 * reach);
        for step in 0..=STEPS {
            let start = weights.len();
            let mut sum = 0.0;
            for tap in 0..2 * reach {
                let x = tap as f64 - (reach - 1) as f64 - step as f64 / STEPS as f64;
                let angle = PI * cutoff * x;
                let sinc = if angle == 0.0 {
                    1.0
                } else {
                    angle.sin() / angle
                };
                let edge = (1.0 - (x / reach as f64).powi(2)).max(0.0);
                let weight = sinc * bessel(BETA * edge.sqrt());
                sum += weight;
                weights.push(weight);
            }
            for weight in &mut weights[start..] {
                *weight /= sum;
            }
        }
        Self {
            weights: weights.into_iter().map(|weight| weight as f32).collect(),
            reach,
        }
    }

    /// Samples needed after a position, and one more than needed before it.
    pub(crate) fn reach(&self) -> usize {
        self.reach
    }

    /// The signal at a position, which must be `reach` away from both ends.
    pub(crate) fn read(&self, samples: &[f32], position: f64) -> f32 {
        let index = position as usize;
        let step = (position - index as f64) * STEPS as f64;
        let row = (step as usize).min(STEPS - 1);
        let between = (step - row as f64) as f32;
        let width = 2 * self.reach;
        let samples = &samples[index + 1 - self.reach..][..width];
        let (low, high) = self.weights[row * width..][..2 * width].split_at(width);
        let weights = low.iter().zip(high);
        weights
            .zip(samples)
            .map(|((low, high), sample)| (low + (high - low) * between) * sample)
            .sum()
    }
}

/// Modified Bessel function of the first kind and order zero.
fn bessel(x: f64) -> f64 {
    let mut term = 1.0;
    let mut sum = 1.0;
    for k in 1..40 {
        term *= (x / (2.0 * f64::from(k))).powi(2);
        sum += term;
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads a sine and returns the largest error against the ideal.
    fn error(frequency: f64, from: f64, to: f64) -> f64 {
        let ratio = from / to;
        let kernel = Kernel::new(ratio);
        let sine = |time: f64| (2.0 * PI * frequency * time).sin();
        let samples: Vec<f32> = (0..20_000)
            .map(|i| sine(f64::from(i) / from) as f32)
            .collect();
        let errors = (100..4000).map(|i| {
            let position = f64::from(i) * ratio * 1.0001;
            (f64::from(kernel.read(&samples, position)) - sine(position / from)).abs()
        });
        errors.fold(0.0, f64::max)
    }

    #[test]
    fn keeps_what_a_guitar_plays() {
        for (from, to) in [
            (48_000.0, 48_000.0),
            (44_100.0, 48_000.0),
            (48_000.0, 44_100.0),
            (16_000.0, 48_000.0),
            (192_000.0, 44_100.0),
        ] {
            for frequency in [82.4, 1000.0, 6000.0] {
                let error = error(frequency, from, to);
                assert!(error < 5e-4, "{frequency} Hz, {from} to {to}: {error}");
            }
        }
    }

    #[test]
    fn removes_what_the_lower_rate_cannot_hold() {
        let kernel = Kernel::new(2.0);
        let tone = |i: u32| (2.0 * PI * 0.35 * f64::from(i)).sin() as f32;
        let samples: Vec<f32> = (0..9000).map(tone).collect();
        for i in 50..4000 {
            let left = kernel.read(&samples, f64::from(i) * 2.0);
            assert!(left.abs() < 5e-4, "{left}");
        }
    }
}
