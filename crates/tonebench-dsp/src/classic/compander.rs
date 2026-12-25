//! What surrounds the chip of an analog echo: the compander and the chip's own
//! distortion.
//!
//! After C. Raffel and J. Smith, "Practical Modeling of Bucket-Brigade Device
//! Circuits", DAFx-10 (colinraffel.com/publications/dafx2010practical.pdf, read
//! in December 2026). Left out, as they suggest for clean versions: the chip's
//! noise, and aliases of its clock, which the filters of a pedal keep low. The
//! choruses and flangers need the clock, and have it in `bucket.rs`.

use crate::one_pole::OnePole;
use crate::oversample::{Frame, Oversampler};
use crate::shaper::{Shaper, ShaperState};

/// Level that the NE570 leaves alone, as the mean of a sine of 0.775 V.
const REFERENCE: f32 = 0.698;
/// Below this the compressor's gain rises no more.
const FLOOR: f32 = 0.004 * REFERENCE;

/// Half of an NE570: the mean of a rectified signal.
#[derive(Clone, Copy, Debug)]
pub(super) struct Averager {
    share: f32,
    mean: Frame,
}

impl Averager {
    /// The capacitor works with 10k inside the chip.
    pub(super) fn new(farads: f32, rate: f32) -> Self {
        Self {
            share: 1.0 - (-1.0 / (10e3 * farads * rate)).exp(),
            mean: [0.0; 2],
        }
    }

    pub(super) fn reset(&mut self) {
        self.mean = [0.0; 2];
    }

    #[inline]
    fn follow(&mut self, x: Frame) {
        for (mean, x) in self.mean.iter_mut().zip(x) {
            *mean += self.share * (x.abs() - *mean);
            if *mean < 1e-15 {
                *mean = 0.0;
            }
        }
    }

    /// Halves the range in decibels.
    #[inline]
    pub(super) fn compress(&mut self, x: Frame) -> Frame {
        self.compress_within(f32::INFINITY, x)
    }

    /// The same, from an output that swings only so many `volts` either way.
    #[inline]
    pub(super) fn compress_within(&mut self, volts: f32, x: Frame) -> Frame {
        let y = std::array::from_fn(|i| {
            (x[i] * REFERENCE / self.mean[i].max(FLOOR)).clamp(-volts, volts)
        });
        self.follow(y);
        y
    }

    /// Doubles it again.
    #[inline]
    pub(super) fn expand(&mut self, x: Frame) -> Frame {
        self.follow(x);
        std::array::from_fn(|i| x[i] * self.mean[i] / REFERENCE)
    }
}

/// Largest signal through a chip, in volts. Assumed: Raffel and Smith give the
/// curve only relative to it. The distortion at the compander's reference is then
/// the 1 % for every 1024 stages that they measured.
const FULL: f32 = 2.0;

/// The curve of a chip of 4096 stages.
#[inline]
pub(super) fn distort(x: Frame) -> Frame {
    x.map(|x| {
        let u = (x / FULL).clamp(-1.0, 1.0);
        FULL * (u - u * u / 8.0 - u * u * u / 18.0)
    })
}

/// A chip's loss of treble, which grows as its clock slows down: Raffel and Smith
/// give 4 to 6 dB at half the clock's rate. Coefficient of a [`OnePole`] for a delay
/// through so many buckets.
pub(super) fn chip_loss(buckets: f32, delay_ms: f32, rate: f32) -> f32 {
    let half_clock = buckets * 1000.0 / (4.0 * delay_ms);
    OnePole::coefficient(half_clock / 1.5, rate)
}

/// A stage that bends the signal, without aliases.
pub(super) struct Bend {
    oversampler: Oversampler,
    shaper: Shaper,
    state: ShaperState,
}

impl Bend {
    pub(super) fn new(rate: f32, range: f64, curve: impl Fn(f64) -> f64) -> Self {
        let shaper = Shaper::new(range, curve);
        Self {
            // Half the usual, on top of what the shaper does by itself.
            oversampler: Oversampler::new(2.0 * rate),
            state: shaper.state(0.0),
            shaper,
        }
    }

    /// For stages that are driven far beyond their limits: twice the oversampling.
    pub(super) fn fine(rate: f32, range: f64, curve: impl Fn(f64) -> f64) -> Self {
        Self {
            oversampler: Oversampler::new(rate),
            ..Self::new(rate, range, curve)
        }
    }

    #[inline]
    pub(super) fn tick(&mut self, x: Frame) -> Frame {
        let (shaper, state) = (&self.shaper, &mut self.state);
        self.oversampler.process(x, |x| {
            shaper.tick(state, x.map(f64::from)).map(|y| y as f32)
        })
    }

    pub(super) fn reset(&mut self) {
        self.oversampler.reset();
        self.state = self.shaper.state(0.0);
    }
}

/// An op-amp that clips `volts` from its resting point, with a slight knee.
pub(super) fn clip(volts: f64) -> impl Fn(f64) -> f64 {
    move |x| x / (1.0 + (x / volts).abs().powi(8)).powf(0.125)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::{db, sine, tone_level};

    #[test]
    fn the_compander_halves_and_restores_the_range() {
        let level = |amplitude: f32| {
            let mut halves = [Averager::new(1e-6, 48_000.0); 2];
            let mut pair = [Vec::new(), Vec::new()];
            for x in sine(500.0, amplitude, 48_000.0, 48_000) {
                let y = halves[0].compress([x; 2]);
                pair[0].push(y[0]);
                pair[1].push(halves[1].expand(y)[0]);
            }
            pair.map(|x| db(tone_level(&x, 500.0, 48_000.0)))
        };
        let ([a, c], [b, d]) = (level(1.0), level(0.01));
        assert!((a - b - 20.0).abs() < 0.3, "{a} {b}");
        assert!((c - d - 40.0).abs() < 0.3, "{c} {d}");
        assert!(c.abs() < 0.2, "{c}");
    }

    /// About 1 % for every 1024 stages.
    #[test]
    fn a_chip_distorts_as_much_as_was_measured() {
        let output: Vec<f32> = sine(200.0, 1.1, 48_000.0, 24_000)
            .iter()
            .map(|x| distort([*x; 2])[0])
            .collect();
        let level = |n: f32| tone_level(&output, 200.0 * n, 48_000.0);
        let thd = level(2.0).hypot(level(3.0)) / level(1.0);
        assert!((0.03..0.05).contains(&thd), "{thd}");
    }
}
